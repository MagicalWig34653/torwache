#!/bin/sh
# Run from the repository root with a locally loaded image.
set -eu
root=$(mktemp -d "$HOME/torwache-test.XXXXXXXX")
dir="$root/export"
export COMPOSE_PROJECT_NAME=torwache-test-$$
compose() { docker compose -f "$dir/stack.yml" "$@"; }
cleanup() {
    if [ "$?" -ne 0 ]; then compose logs || true; fi
    compose down -v || true
    rm -rf "$root"
}
trap cleanup EXIT
deploy/branch/export.sh "$dir"
mkdir -m 700 "$dir/secrets"
for name in torwache_key admin_token contact_secret; do
    openssl rand -hex 32 > "$dir/secrets/$name"
    chmod 444 "$dir/secrets/$name"
done
docker stack config -c "$dir/stack.yml" >/dev/null
# A truncated site secret must prevent startup.
chmod 644 "$dir/secrets/contact_secret"
echo short > "$dir/secrets/contact_secret"
# the address makes sure that this run ends, whatever it says about the secret
if compose run --pull never --rm -T -e TORWACHE_ADDRESS=nowhere torwache > "$dir/start.log" 2>&1; then
    echo "Unexpected start with a short site secret" >&2
    exit 1
fi
grep 'fewer than 16 characters' "$dir/start.log"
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
# shellcheck disable=SC2016
compose exec -T torwache sh -ec '
    test "$(id -u)" != 0
    test -w /var/lib/torwache
    wget -qO- http://127.0.0.1:8080/healthz | grep "\"contact\":\"ok\""
    wget -qO /dev/null http://127.0.0.1:8080/turnstile/v0/api.js
    wget -qO- --header="Origin: https://www.example.org" --header="Content-Type: application/json" \
      --post-data="{\"sitekey\":\"sk_contact_0001\",\"action\":\"contact\",\"automation\":false}" \
      http://127.0.0.1:8080/v1/challenge | grep -q challenge
'
# Management over MCP and the API inside the container; both survive a restart on the volume.
# shellcheck disable=SC2016
admin() {
    compose exec -T torwache sh -ec '
        auth="Authorization: Bearer $(cat /run/secrets/admin_token)"
        if [ -n "$2" ]; then
            wget -qO- --header="$auth" --header="Content-Type: application/json" \
              --post-data="$2" "http://127.0.0.1:8081$1"
        else
            wget -qO- --header="$auth" "http://127.0.0.1:8081$1"
        fi
    ' sh "$@"
}
tool() {
    admin /mcp "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"$1\",\"arguments\":$2}}"
}
if compose exec -T torwache wget -qO- http://127.0.0.1:8081/admin/v1/integrations; then
    echo "Management answered without the admin token" >&2
    exit 1
fi
admin /admin/v1/stats '' | grep '"challenge":1'
tool set_integration '{"name":"contact","settings":{"pow":{"bits":17}}}' | grep -q '"saved":true'
compose exec -T torwache sh -s -- forms.example.org < "$dir/set-host.sh"
compose restart torwache
compose up -d --pull never --wait --wait-timeout 60
admin /admin/v1/integrations/contact '' | grep -q '"bits":{"from":"integration","value":17}'
admin /admin/v1/stats '' | grep '"challenge":1'
admin /admin/v1/integrations/contact '' | grep -q 'forms.example.org'
echo "Management and statistics survive a restart"
