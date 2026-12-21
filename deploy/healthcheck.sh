#!/bin/sh
# Zeigt, ob Torwache läuft und jede Website bedient. Ändert nichts. Rückgabe 0 = in Ordnung.
#
# Aufruf: ./healthcheck.sh [--details]   (--details: Einstellungen aus der Verwaltung dazu)
set -eu
ROOT=$(cd "$(dirname "$0")" && pwd)
cd "$ROOT"
# shellcheck source=deploy/lib.sh
. "$ROOT/lib.sh"
DETAILS=0
case "${1:-}" in
    '') ;;
    --details) DETAILS=1 ;;
    -h | --help) sed -n '2,/^set -eu/{/^#/p;}' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) fail "unbekannte Option $1 (--help)" ;;
esac
need_docker
load_env
need_installed
result=0
health_report || result=1
if [ "$DETAILS" = 1 ]; then
    # the token stays inside the container
    # shellcheck disable=SC2016
    in_service sh -c 'wget -qO- --header="Authorization: Bearer $(cat /run/secrets/admin_token)" \
        http://127.0.0.1:8081/admin/v1/integrations'
    echo
fi
exit "$result"
