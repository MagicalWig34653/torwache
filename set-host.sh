#!/bin/sh
# Run inside the service container. Keep the token out of the host shell.
set -eu
case "${1:-}" in
    ''|*[!A-Za-z0-9.-]*) echo "Expected a hostname without scheme or path" >&2; exit 1 ;;
esac
body=$(printf '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"set_integration","arguments":{"name":"contact","settings":{"hosts":["%s"]}}}}' "$1")
reply=$(wget -qO- --header="Authorization: Bearer $(cat /run/secrets/admin_token)" \
    --header="Content-Type: application/json" --post-data="$body" http://127.0.0.1:8081/mcp)
if ! printf '%s\n' "$reply" | grep -q '"saved":true'; then
    echo "Host update failed. Check the hostname and the contact integration." >&2
    exit 1
fi
echo "Saved contact host: $1"
