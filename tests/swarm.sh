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
daemon=$(docker run -d --privileged --network "$network" docker:29-dind)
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
# reach the running service from outside, for the check of a visitor
# shellcheck disable=SC2016
printf '%s\n' '#!/bin/sh' \
    'exec docker exec -i "$(docker ps -q --filter label=com.docker.swarm.service.name=guard_torwache --filter health=healthy | head -n 1)" "$@"' |
    inside sh -c 'cat >/usr/local/bin/in-service && chmod +x /usr/local/bin/in-service'
accept() { python3 -I tests/accept.py "$1" -- docker exec -i "$daemon" in-service; }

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
grep -x 'TORWACHE_IMAGE=torwache:next' .env
./update.sh --rollback --yes
grep -x 'TORWACHE_IMAGE=torwache:local' .env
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
grep -x 'TORWACHE_IMAGE=torwache:local' .env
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

# 4: empty server
inside sh -es <<'SCRIPT'
cd /op
docker stack rm guard >/dev/null
until [ -z "$(docker ps -aq)" ] && ! docker network inspect guard_default >/dev/null 2>&1; do sleep 1; done
docker volume rm guard_data >/dev/null
mkdir /fresh
cp -a stack.yml torwache.toml ./*.sh /fresh/
cd /fresh
TORWACHE_IMAGE_REPO=torwache ./setup.sh --mode swarm --host fresh.example.org \
    --admin-url https://admin.example.org --public-url https://check.example.org --public-host check.example.org --tag local --no-pull --yes
id=$(docker ps -q --filter label=com.docker.swarm.service.name=guard_torwache)
# the page is on for the reverse proxy, without editing anything by hand
docker exec "$id" wget -qO- http://torwache:8081/admin/v1/auth/info | grep '"password_login":false'
# the documented way back after a lost passkey, as written in README.md and docs/deployment.md
docker exec "$(docker ps -q --filter label=com.docker.swarm.service.name=guard_torwache)" torwache recovery-link |
    grep '^https://admin.example.org/'
grep '^TORWACHE_PUBLIC_HOST=check.example.org$' .env
SCRIPT
accept fresh.example.org
echo "Swarm: takeover, backup, restore, update, rollback, failed rollback and fresh setup passed"
