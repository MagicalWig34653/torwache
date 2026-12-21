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
for attempt in $(seq 1 30); do
    if inside docker info >/dev/null 2>&1; then break; fi
    sleep 1
done
image=${TORWACHE_IMAGE:-torwache:local}
docker image save --platform "linux/$(docker version -f '{{.Server.Arch}}')" "$image" | inside docker load
inside docker tag "$image" torwache:local
deploy/branch/export.sh "$dir/export"
docker cp "$dir/export/." "$daemon:/"
inside sh -es <<'SCRIPT'
mkdir -m 700 /secrets
for name in torwache_key admin_token contact_secret; do
    head -c 32 /dev/urandom | base64 > "/secrets/$name"
done
docker swarm init --advertise-addr eth0 >/dev/null
docker node update --label-add torwache=true "$(docker info -f '{{.Swarm.NodeID}}')"
docker stack deploy --resolve-image never -c /stack.yml guard
for attempt in $(seq 1 60); do
    id=$(docker ps -q --filter label=com.docker.swarm.service.name=guard_torwache --filter health=healthy)
    if [ -n "$id" ]; then
        docker stack services guard
        docker ps --format '{{.Image}} {{.Status}}'
        docker exec "$id" wget -qO- http://127.0.0.1:8080/healthz | grep '"contact":"ok"'
        docker exec "$id" sh -ec 'wget -qO- \
            --header="Authorization: Bearer $(cat /run/secrets/admin_token)" \
            http://127.0.0.1:8081/admin/v1/integrations' | grep -q '"name":"contact"'
        docker exec -i "$id" sh -s -- forms.example.org < /set-host.sh
        docker exec "$id" sh -ec 'wget -qO- \
            --header="Authorization: Bearer $(cat /run/secrets/admin_token)" \
            http://127.0.0.1:8081/admin/v1/integrations/contact' | grep -q 'forms.example.org'
        echo "Host changed to forms.example.org"
        docker exec "$id" wget -qO- http://127.0.0.1:8080/healthz | grep '"contact":"ok"'
        exit 0
    fi
    sleep 1
done
docker stack ps --no-trunc guard
docker service logs guard_torwache
exit 1
SCRIPT
