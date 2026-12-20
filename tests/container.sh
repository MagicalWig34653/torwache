#!/bin/sh
# Run from the repository root with a locally loaded image.
set -eu
dir=$(mktemp -d "$HOME/torwache-test.XXXXXXXX")
export COMPOSE_PROJECT_NAME=torwache-test-$$
compose() { docker compose -f "$dir/stack.yml" "$@"; }
cleanup() {
    if [ "$?" -ne 0 ]; then compose logs || true; fi
    compose down -v || true
    rm -rf "$dir"
}
trap cleanup EXIT
cp deploy/stack.yml deploy/torwache.toml "$dir/"
mkdir -m 700 "$dir/secrets"
for name in torwache_key contact_secret; do
    openssl rand -hex 32 > "$dir/secrets/$name"
    chmod 444 "$dir/secrets/$name"
done
docker stack config -c "$dir/stack.yml" >/dev/null
# A truncated site secret must prevent startup.
chmod 644 "$dir/secrets/contact_secret"
echo short > "$dir/secrets/contact_secret"
if compose run --pull never --rm -T torwache check /etc/torwache/torwache.toml > "$dir/check.log" 2>&1; then
    echo "Unexpected acceptance of a short site secret" >&2
    exit 1
fi
grep 'fewer than 16 characters' "$dir/check.log"
openssl rand -hex 32 > "$dir/secrets/contact_secret"
chmod 444 "$dir/secrets/contact_secret"
compose up -d --pull never --wait --wait-timeout 60
compose ps
arch=$(compose exec -T torwache uname -m)
echo "Container architecture: $arch"
case "${DOCKER_DEFAULT_PLATFORM:-}:$arch" in
    :*|linux/arm64:aarch64|linux/amd64:x86_64) ;;
    *) exit 1 ;;
esac
compose exec -T torwache sh -ec '
    test "$(id -u)" != 0
    test -w /var/lib/torwache
    wget -qO- http://127.0.0.1:8080/healthz | grep "\"contact\":\"ok\""
    wget -qO /dev/null http://127.0.0.1:8080/turnstile/v0/api.js
    wget -qO- --header="Origin: https://www.example.org" --header="Content-Type: application/json" \
      --post-data="{\"sitekey\":\"sk_contact_0001\",\"action\":\"contact\",\"automation\":false}" \
      http://127.0.0.1:8080/v1/challenge | grep -q challenge
'
