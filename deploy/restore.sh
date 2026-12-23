#!/bin/sh
# Spielt eine Sicherung zurück: ERSETZT die Datenbank (Websites, Zahlen, verbrauchte Tokens) durch den Stand
# der Sicherung. Schlüssel werden nur ergänzt, nie überschrieben.
#
# Aufruf: ./restore.sh backups/torwache-… [--yes] [--skip-backup]
#   --skip-backup   den jetzigen Stand nicht vorher sichern
# Neuer Server ohne Einrichtung: ./setup.sh --restore ORDNER
set -eu
ROOT=$(cd "$(dirname "$0")" && pwd)
cd "$ROOT"
# shellcheck source=deploy/lib.sh
. "$ROOT/lib.sh"
FROM='' SKIP_BACKUP=0
while [ $# -gt 0 ]; do
    case "$1" in
        --yes) YES=1 ;;
        --skip-backup) SKIP_BACKUP=1 ;;
        -h | --help) sed -n '2,/^set -eu/{/^#/p;}' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        -*) fail "unbekannte Option $1 (--help)" ;;
        *) FROM=$1 ;;
    esac
    shift
done
if [ -z "$FROM" ]; then
    set -- backups/torwache-*
    [ -d "$1" ] || fail "Hier gibt es noch keine Sicherung. Zuerst ./backup.sh, oder den Sicherungsordner angeben: ./restore.sh <Ordner>"
    fail "Welche Sicherung? ./restore.sh <Ordner>, vorhanden: $*"
fi
[ -f "$FROM/data.tar.gz" ] || fail "$FROM ist keine Sicherung von backup.sh"
tar -tzf "$FROM/data.tar.gz" >/dev/null || fail "$FROM/data.tar.gz ist beschädigt"
FROM=$(cd "$FROM" && pwd)
need_docker
load_env
installed || fail "Hier ist noch nichts eingerichtet: ./setup.sh --restore $FROM"
volume_here
confirm "Datenbank durch den Stand aus ${FROM##*/} ERSETZEN?"
if [ "$SKIP_BACKUP" = 0 ]; then
    # keep every earlier backup here, so that the one being restored cannot be pruned
    make_backup 1000
    note "Jetziger Stand vorher gesichert: $BACKUP"
fi
step "Zurückspielen"
stop_service || fail "Dienst nicht angehalten; nichts geändert"
docker run --rm -i --user 0 --network none -v "$(data_volume):/data" --entrypoint sh "$IMAGE" -c \
    'find /data -mindepth 1 -delete && tar -C /data -xzf -' <"$FROM/data.tar.gz" ||
    fail "Zurückspielen gescheitert; Dienst bleibt angehalten. Erneut ausführen."
# an installation of deploy/swarm/setup.sh has no secrets/ yet
[ -d secrets ] || (umask 077; mkdir secrets)
for file in "$FROM"/secrets/*; do
    [ -f "$file" ] || continue
    name=${file##*/}
    if [ ! -e "secrets/$name" ]; then
        cp "$file" "secrets/$name"
        note "secrets/$name aus der Sicherung ergänzt"
    elif ! cmp -s "$file" "secrets/$name"; then
        note "secrets/$name ist anders als in der Sicherung und bleibt, wie es ist"
    fi
done
if [ "$MODE" = swarm ]; then
    # deploy, not only scale up: after a failed update Swarm has gone back to another image than .env names
    deploy_service || { show_logs; fail "Der Dienst meldet sich nicht gesund (Log oben)"; }
else
    start_service || fail "Dienst nicht gestartet"
fi
wait_healthy || { show_logs; fail "Der Dienst meldet sich nicht gesund (Log oben)"; }
health_report || warn "Der Dienst läuft, aber nicht alles ist in Ordnung."
step "Zurückgespielt"
