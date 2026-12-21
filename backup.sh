#!/bin/sh
# Sicherung nach backups/torwache-JJJJMMTT-HHMMSS: Datenbank, Schlüssel und eigene Einstellungen.
# Der Dienst steht dabei für wenige Sekunden. Die Sicherung enthält Schlüssel: wie secrets/ behandeln.
#
# Aufruf: ./backup.sh [--keep N]   (die letzten N Sicherungen behalten, Standard 14)
set -eu
ROOT=$(cd "$(dirname "$0")" && pwd)
cd "$ROOT"
# shellcheck source=deploy/lib.sh
. "$ROOT/lib.sh"
KEEP=14
case "${1:-}" in
    '') ;;
    --keep) KEEP=${2:?Wert fehlt für --keep} ;;
    -h | --help) sed -n '2,/^set -eu/{/^#/p;}' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) fail "unbekannte Option $1 (--help)" ;;
esac
case "$KEEP" in *[!0-9]* | 0) fail "--keep braucht eine Zahl ab 1" ;; esac
need_docker
load_env
need_installed
make_backup "$KEEP"
say "Sicherung: $BACKUP"
wait_healthy || fail "Gesichert, aber der Dienst meldet sich nicht gesund: ./healthcheck.sh"
