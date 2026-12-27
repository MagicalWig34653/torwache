#!/bin/sh
# Use a disposable, isolated daemon. Never initialize Swarm on the host.
set -eu
network=$(docker network create --internal torwache-swarm-$$)
cleanup() {
    if [ -n "${daemon:-}" ]; then docker rm -fv "$daemon" >/dev/null; fi
    rm -rf "${dir:-}"
    docker network rm "$network" >/dev/null
}
trap cleanup EXIT
dir=$(mktemp -d)
# the scripts of deploy/swarm need bash and curl, as every server has them; the test daemon has no internet
printf 'FROM docker:29-dind\nRUN apk add --no-cache bash curl util-linux\n' | docker build -q -t torwache-swarm-test - >/dev/null
daemon=$(docker run -d --privileged --network "$network" torwache-swarm-test)
inside() { docker exec -i "$daemon" "$@"; }
for _ in $(seq 1 30); do
    if inside docker info >/dev/null 2>&1; then break; fi
    sleep 1
done
image=${TORWACHE_IMAGE:-torwache:local}
docker image save --platform "linux/$(docker version -f '{{.Server.Arch}}')" "$image" | inside docker load
inside docker tag "$image" torwache:local
deploy/branch/export.sh "$dir/export"
docker cp "$dir/export/." "$daemon:/op"
# Swarm watches every rollout and every scale for `monitor` (30 s as shipped), and this test runs about twenty of them.
# The copy under test watches shorter; section 3, where an update has to fail, keeps the shipped value.
monitor() { # SECONDS DIR
    inside sed -i "s/monitor: [0-9]*s/monitor: $1s/" "$2/deploy/swarm/stack.yaml"
    inside grep -q "monitor: $1s" "$2/deploy/swarm/stack.yaml"
}
monitor 10 /op
# reach the running service from outside, for the check of a visitor
# shellcheck disable=SC2016
printf '%s\n' '#!/bin/sh' \
    'exec docker exec -i "$(docker ps -q --filter label=com.docker.swarm.service.name=${STACK_NAME:-guard}_torwache --filter health=healthy | head -n 1)" "$@"' |
    inside sh -c 'cat >/usr/local/bin/in-service && chmod +x /usr/local/bin/in-service'
accept() { python3 -I tests/accept.py "$1" -- docker exec -i -e STACK_NAME="${STACK_NAME:-guard}" "$daemon" in-service; }

# 1: today's state, set up with the documented commands
inside sh -es <<'SCRIPT'
cd /op
mkdir -m 700 secrets
for name in torwache_key admin_token contact_secret; do
    head -c 32 /dev/urandom | base64 > "secrets/$name"
done
docker swarm init --advertise-addr eth0 >/dev/null
docker node update --label-add torwache=true "$(docker info -f '{{.Swarm.NodeID}}')"
TORWACHE_ADMIN_ORIGIN=https://admin.example.org TORWACHE_PUBLIC_URL=https://check.example.org \
    docker stack deploy --resolve-image never -c stack.yml guard
for attempt in $(seq 1 60); do
    id=$(docker ps -q --filter label=com.docker.swarm.service.name=guard_torwache --filter health=healthy)
    if [ -n "$id" ]; then
        docker stack services guard
        docker ps --format '{{.Image}} {{.Status}}'
        docker exec "$id" wget -qO- http://127.0.0.1:8080/healthz | grep '"contact":"ok"'
        docker exec -i "$id" sh -s -- forms.example.org < set-host.sh
        exit 0
    fi
    sleep 1
done
docker stack ps --no-trunc guard
docker service logs guard_torwache
exit 1
SCRIPT
accept forms.example.org

# 2: update.sh takes it over; backup, restore, another tag, rollback, redeploy
inside sh -es <<'SCRIPT'
cd /op
export TORWACHE_IMAGE_REPO=torwache
docker tag torwache:local torwache:next
./update.sh --tag local --no-pull --yes
grep -x 'TORWACHE_MODE=swarm' .env
grep -x 'TORWACHE_STACK=guard' .env
grep -x 'TORWACHE_ADMIN_ORIGIN=https://admin.example.org' .env
grep -x 'TORWACHE_PUBLIC_URL=https://check.example.org' .env
./backup.sh
id=$(docker ps -q --filter label=com.docker.swarm.service.name=guard_torwache --filter health=healthy)
docker exec -i "$id" sh -s -- changed.example.org < set-host.sh
SCRIPT
accept changed.example.org
inside sh -es <<'SCRIPT'
cd /op
export TORWACHE_IMAGE_REPO=torwache
./restore.sh "$(sed -n 's/^TORWACHE_LAST_BACKUP=//p' .env)" --yes
./update.sh --tag next --no-pull --yes
grep -x 'TORWACHE_IMAGE_TAG=next' .env
./update.sh --rollback --yes
grep -x 'TORWACHE_IMAGE_TAG=local' .env
./update.sh --redeploy --skip-backup --yes
./healthcheck.sh
SCRIPT
accept forms.example.org

# "Was ist neu" with BusyBox tools, coming from an image without release notes
inside sh -es <<'SCRIPT'
cd /op
printf 'FROM torwache:local\nUSER 0\nRUN rm /usr/share/torwache/CHANGELOG.md\n' | docker build -q -t torwache:nolog - >/dev/null
ROOT=/op
. ./lib.sh
whats_new torwache:local torwache:nolog | tee /new.log
grep -x 'Was ist neu:' /new.log
SCRIPT

monitor 30 /op
# 3: rollback across a database change. The older image refuses the newer database and crash-loops;
# the two commands named for that case must finish, so every one runs under a time limit.
inside sh -es <<'SCRIPT'
cd /op
export TORWACHE_IMAGE_REPO=torwache
# a "newer" image: while it stops, it marks the database (SQLite user_version) as written by a newer version
mkdir /newer
cd /newer
cat >newer.sh <<'NEWER'
#!/bin/sh
# it reads its own database: put the real version back while it runs
db=/var/lib/torwache/torwache.db
own=/var/lib/torwache/newer.version
[ ! -f "$own" ] || dd if="$own" of="$db" bs=1 seek=60 conv=notrunc 2>/dev/null
torwache &
pid=$!
trap 'kill $pid; wait $pid; dd if=$db of=$own bs=1 skip=60 count=4 2>/dev/null; printf "\000\000\003\347" | dd of=$db bs=1 seek=60 conv=notrunc 2>/dev/null; exit 0' TERM
wait $pid
NEWER
printf 'FROM torwache:local\nCOPY --chmod=755 newer.sh /newer.sh\nENTRYPOINT ["/newer.sh"]\n' >Dockerfile
docker build -q -t torwache:newer . >/dev/null
docker tag torwache:newer torwache:latest
cd /op
broken_rollback() {
    timeout 150 ./update.sh --tag newer --no-pull --yes
    before=$(sed -n 's/^TORWACHE_LAST_BACKUP=//p' .env)
    if timeout 150 ./update.sh --rollback --yes >/rollback.log 2>&1; then
        echo "the older image must refuse the newer database"
        exit 1
    fi
    cat /rollback.log
    grep -F "./restore.sh $before" /rollback.log
}
finished() { # COMMAND...
    timeout 150 "$@" || { echo "did not finish after a failed rollback: $* (status $?)"; docker service ps guard_torwache; exit 1; }
}
broken_rollback
finished ./restore.sh "$before" --yes
grep -x 'TORWACHE_IMAGE_TAG=local' .env
./healthcheck.sh
# the second way the message names: forward again
broken_rollback
finished ./update.sh --no-pull --yes
./healthcheck.sh
# and a plain restart of the broken image reports instead of waiting for it forever
if timeout 150 ./update.sh --rollback --yes >/rollback.log 2>&1; then exit 1; fi
if timeout 150 ./update.sh --redeploy --skip-backup --yes >/redeploy.log 2>&1; then exit 1; else test $? = 1; fi
finished ./restore.sh "$before" --yes
./healthcheck.sh
SCRIPT
accept forms.example.org

# 4: empty server, set up like every other server project (deploy/swarm from the Todolino template)
inside sh -es <<'SCRIPT'
cd /op
docker stack rm guard >/dev/null
until [ -z "$(docker ps -aq)" ] && ! docker network inspect guard_default >/dev/null 2>&1; do sleep 1; done
docker volume rm guard_data >/dev/null
for name in guard_torwache_key guard_admin_token guard_contact_secret; do docker secret rm "$name" >/dev/null 2>&1 || true; done
mkdir /fresh
cp -a . /fresh/
sed -i 's/monitor: 30s/monitor: 10s/' /fresh/deploy/swarm/stack.yaml
grep -q 'monitor: 10s' /fresh/deploy/swarm/stack.yaml
cd /fresh
rm -rf .env secrets backups settings.local.toml
export TORWACHE_IMAGE_REPO=torwache
# typed at a terminal as a person does it: stack, tag, website, port, proxy, own address, management page,
# address for the embed code, confirmation
# (stdin stays open for a moment: at its end script would close the terminal)
{ printf '\n\nfresh.example.org\n38095\n\n\nhttps://admin.example.org\nhttps://check.example.org\nj\n'; sleep 20; } |
    timeout 300 script -qec 'deploy/swarm/setup.sh --tag local --skip-checks' /setup.log
grep -F 'Fertig nach' /setup.log
test "$(stat -c %a .env)" = 600
grep -x 'TORWACHE_STACK=torwache' .env
grep -x 'TORWACHE_IMAGE_TAG=local' .env
if grep -E '(KEY|TOKEN|SECRET)=[0-9a-f]{16}' .env; then exit 1; fi
for name in torwache_torwache_key torwache_admin_token torwache_contact_secret; do docker secret inspect "$name" >/dev/null; done
# the management page is on for a reverse proxy on the stack network, without editing anything by hand
id=$(docker ps -q --filter label=com.docker.swarm.service.name=torwache_torwache)
docker exec "$id" wget -qO- http://torwache:8081/admin/v1/auth/info | grep '"password_login":false'
# the documented way back after a lost passkey, as written in README.md and docs/deployment.md
docker exec "$id" torwache recovery-link | grep '^https://admin.example.org/'
# the root script hands the same answers to the Swarm wizard (in an empty folder: it refuses an installed one)
mkdir /dryrun
cp -a . /dryrun/
cd /dryrun
rm -rf .env secrets backups settings.local.toml
./setup.sh --mode swarm --admin-url https://admin.example.org/ --public-host check.example.org \
    --stack other --tag local --host other.example.org --dry-run --yes >/dry.log 2>&1 || { cat /dry.log; exit 1; }
env_file=$(sed -n 's/^Env-Datei: *\([^ ]*\) .*/\1/p' /dry.log)
grep -x 'TORWACHE_PUBLIC_HOST=check.example.org' "$env_file"
grep -x 'TORWACHE_ADMIN_ORIGIN=https://admin.example.org' "$env_file"
grep -x 'TORWACHE_ADMIN_ADDRESS=0.0.0.0:8081' "$env_file"
cd /fresh
deploy/swarm/settings.sh --check
deploy/swarm/settings.sh --set TORWACHE_PROXIES=10.0.0.5
deploy/swarm/update.sh --tag next --no-pull --yes
grep -x 'TORWACHE_IMAGE_TAG=next' .env
wget -qO- http://127.0.0.1:38095/healthz | grep '"contact":"ok"'
deploy/swarm/update.sh --rollback --yes
grep -x 'TORWACHE_IMAGE_TAG=local' .env
./backup.sh
backup=$(sed -n 's/^TORWACHE_LAST_BACKUP=//p' .env)
test -s "$backup/secrets/torwache_key"
./restore.sh "$backup" --yes
./healthcheck.sh
SCRIPT
STACK_NAME=torwache accept fresh.example.org
echo "Swarm: takeover, backup, restore, update, rollback, failed rollback and template setup passed"
