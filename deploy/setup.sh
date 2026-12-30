#!/bin/sh
# Erste Einrichtung in einem leeren Betriebsordner (Branch deploy): Schlüssel, Website-Adresse, Start, Prüfung.
# Vorhandene Schlüssel, .env und settings.local.toml werden nie überschrieben.
#
# Aufruf: ./setup.sh [Optionen]
#   --host NAME          Adresse der Website mit dem Formular, z. B. www.example.org (Pflicht, sonst Frage)
#   --mode compose|swarm Betriebsart (Standard: compose)
#   --stack NAME         Stack-Name im Swarm (Standard: guard)
#   --proxies LISTE      Adressen oder Netze des Reverse Proxys (TORWACHE_PROXIES), kommagetrennt
#   --admin-url URL      Verwaltungsseite einschalten, z. B. https://verwaltung.example.org (genau wie im Browser)
#   --public-url URL     öffentliche Adresse des Dienstes für die Einbau-Anleitung
#   --public-host NAME   öffentlicher Name des Servers für eigene Domains (CNAME-Ziel)
#   --public-ips LISTE   öffentliche IP-Adressen des Servers für eigene Domains, kommagetrennt
#   --tag TAG            Stand des Images (Standard: latest)
#   --restore ORDNER     neuer Server: Schlüssel und Daten aus einer Sicherung (backup.sh) übernehmen
#   --no-pull            Image nicht laden (lokal gebaut)
#   --dry-run            nur zeigen
#   --yes                nicht nachfragen
set -eu
ROOT=$(cd "$(dirname "$0")" && pwd)
cd "$ROOT"
# shellcheck source=deploy/lib.sh
. "$ROOT/lib.sh"

HOST='' MODE_ARG='' STACK_ARG='' PROXIES='' ADMIN_URL='' PUBLIC_URL='' PUBLIC_HOST='' PUBLIC_IPS='' TAG=latest RESTORE='' NO_PULL=0
while [ $# -gt 0 ]; do
    case "$1" in
        --host | --mode | --stack | --proxies | --admin-url | --public-url | --public-host | --public-ips | --tag | --restore)
            [ $# -ge 2 ] || fail "Wert fehlt für $1"
            case "$1" in
                --host) HOST=$2 ;;
                --mode) MODE_ARG=$2 ;;
                --stack) STACK_ARG=$2 ;;
                --proxies) PROXIES=$2 ;;
                --admin-url) ADMIN_URL=${2%/} ;;
                --public-url) PUBLIC_URL=${2%/} ;;
                --public-host) PUBLIC_HOST=$2 ;;
                --public-ips) PUBLIC_IPS=$2 ;;
                --tag) TAG=$2 ;;
                --restore) RESTORE=$2 ;;
            esac
            shift 2
            ;;
        --no-pull) NO_PULL=1; shift ;;
        --dry-run) DRY=1; shift ;;
        --yes) YES=1; shift ;;
        -h | --help) sed -n '2,/^set -eu/{/^#/p;}' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) fail "unbekannte Option $1 (--help)" ;;
    esac
done

load_env
installed && fail "Hier ist Torwache schon eingerichtet. Neue Versionen holt ./update.sh, den Zustand zeigt ./healthcheck.sh"
if [ -n "$RESTORE" ]; then
    [ -f "$RESTORE/data.tar.gz" ] || fail "$RESTORE ist keine Sicherung von backup.sh"
    RESTORE=$(cd "$RESTORE" && pwd)
    MODE_ARG=${MODE_ARG:-$(sed -n 's/^TORWACHE_MODE=//p' "$RESTORE/.env")}
    STACK_ARG=${STACK_ARG:-$(sed -n 's/^TORWACHE_STACK=//p' "$RESTORE/.env")}
    PROXIES=${PROXIES:-$(sed -n 's/^TORWACHE_PROXIES=//p' "$RESTORE/.env")}
fi
MODE=${MODE_ARG:-compose}
STACK=${STACK_ARG:-$STACK}
# A Swarm dry run is the preview of deploy/swarm/setup.sh: it needs neither Docker nor a manager.
if [ "$MODE" != swarm ] || [ "$DRY" = 0 ]; then need_docker; fi
case "$MODE" in
    compose) need_compose ;;
    swarm) [ "$DRY" = 1 ] || need_manager ;;
    *) fail "--mode ist compose oder swarm" ;;
esac
case "$STACK" in *[!A-Za-z0-9_-]* | '') fail "Stack-Name nur aus Buchstaben, Ziffern, - und _" ;; esac
# Swarm is set up the way every server project is (deploy/swarm/setup.sh); --mode swarm leads there.
if [ "$MODE" = swarm ]; then
    # a dry run copies nothing: the wizard reads the backup where it is
    export TORWACHE_PREVIEW_BACKUP="$RESTORE"
    if [ -n "$RESTORE" ] && [ "$DRY" = 0 ]; then
        # keys and settings of the old server, before the wizard reads them
        (umask 077; mkdir -p secrets)
        for file in "$RESTORE"/secrets/*; do
            [ ! -f "$file" ] || [ -e "secrets/${file##*/}" ] || cp "$file" secrets/
        done
        for file in .env settings.local.toml stack.override.yml; do
            [ ! -f "$RESTORE/$file" ] || [ -e "$file" ] || cp "$RESTORE/$file" "$file"
        done
    fi
    set --
    [ -z "$STACK_ARG" ] || set -- "$@" --stack "$STACK_ARG"
    [ "$TAG" = latest ] || set -- "$@" --tag "$TAG"
    [ "$YES" = 0 ] || set -- "$@" --non-interactive --yes
    [ "$DRY" = 0 ] || set -- "$@" --dry-run
    [ -z "$HOST" ] || export SETUP_HOST="$HOST"
    [ -z "$PROXIES" ] || export SETUP_TORWACHE_PROXIES="$PROXIES"
    [ -z "$ADMIN_URL" ] || export SETUP_TORWACHE_ADMIN_ORIGIN="$ADMIN_URL"
    [ -z "$PUBLIC_URL" ] || export SETUP_TORWACHE_PUBLIC_URL="$PUBLIC_URL"
    [ -z "$PUBLIC_HOST" ] || export SETUP_TORWACHE_PUBLIC_HOST="$PUBLIC_HOST"
    [ -z "$PUBLIC_IPS" ] || export SETUP_TORWACHE_PUBLIC_IPS="$PUBLIC_IPS"
    bash "$ROOT/deploy/swarm/setup.sh" "$@" || exit
    if [ -n "$RESTORE" ] && [ "$DRY" = 0 ]; then "$ROOT/restore.sh" "$RESTORE" --yes --skip-backup; fi
    exit 0
fi
# An installation from before these scripts is taken over by update.sh, never set up a second time.
[ -z "$(TORWACHE_IMAGE=unused compose ps -a -q torwache 2>/dev/null)" ] ||
    fail "Zu diesem Ordner gibt es schon Container: ./update.sh übernimmt sie"

if [ -z "$RESTORE" ] && [ ! -f settings.local.toml ]; then
    if [ -z "$HOST" ]; then
        [ -t 0 ] || fail "--host fehlt"
        printf 'Adresse der Website mit dem Formular (z. B. www.example.org): '
        read -r HOST
    fi
    HOST=$(printf '%s' "$HOST" | tr '[:upper:]' '[:lower:]')
    printf '%s\n' "$HOST" | grep -Eq '^[a-z0-9-]+(\.[a-z0-9-]+)*$' ||
        fail "Nur den Namen angeben, ohne https://, Port oder Pfad: www.example.org"
fi

case "$TAG" in *[!A-Za-z0-9_.-]* | '') fail "ungültiger Tag $TAG" ;; esac
TARGET="$(image_repo):$TAG"
step "Einrichtung: $MODE, Image $TARGET"
if [ "$DRY" = 1 ]; then
    would "secrets/ mit drei Schlüsseln anlegen (vorhandene bleiben)"
    would "settings.local.toml und .env schreiben, Image laden, Dienst starten, Gesundheit prüfen"
    exit 0
fi
confirm "Jetzt einrichten und starten?"

step "Schlüssel"
(
    umask 077
    mkdir -p secrets
)
chmod 700 secrets
for name in torwache_key admin_token contact_secret; do
    if [ -s "secrets/$name" ]; then
        note "secrets/$name ist schon da"
        continue
    fi
    if [ -n "$RESTORE" ]; then
        cp "$RESTORE/secrets/$name" "secrets/$name" || fail "$name fehlt in der Sicherung"
    else
        (
            umask 077
            od -An -tx1 -N32 /dev/urandom | tr -d ' \n' >"secrets/$name"
            echo >>"secrets/$name"
        )
    fi
    chmod 444 "secrets/$name" # readable for the container user; the folder keeps others out
    note "secrets/$name angelegt"
done
if [ -n "$RESTORE" ]; then
    for file in "$RESTORE"/secrets/*; do
        [ -e "secrets/${file##*/}" ] || cp "$file" secrets/
    done
    for file in settings.local.toml stack.override.yml; do
        if [ -f "$RESTORE/$file" ] && [ ! -e "$file" ]; then cp "$RESTORE/$file" "$file"; fi
    done
fi
if [ ! -f settings.local.toml ]; then
    # read once by a new database; later changes go through the management (set-host.sh)
    sed "s/^hosts = .*/hosts = [\"$HOST\"]/" torwache.toml >settings.local.toml
    note "settings.local.toml angelegt (Website $HOST)"
fi
chmod 644 settings.local.toml

env_set TORWACHE_MODE "$MODE"
env_set TORWACHE_SETTINGS_FILE ./settings.local.toml
[ -z "$PROXIES" ] || env_set TORWACHE_PROXIES "$PROXIES"
if [ -n "$RESTORE" ]; then
    # further values of the old server, such as list sources and the management address
    grep -E '^TORWACHE_(LIST_[A-Z_]+|ADMIN_ADDRESS|ADMIN_ORIGIN|PUBLIC_URL|PUBLIC_HOST|PUBLIC_IPS|DNS_SERVER)=' "$RESTORE/.env" >"$ENV_FILE.kept" 2>/dev/null || true
    while IFS= read -r line; do env_set "${line%%=*}" "${line#*=}"; done <"$ENV_FILE.kept"
    rm -f "$ENV_FILE.kept"
fi
if [ -n "$ADMIN_URL" ]; then
    env_set TORWACHE_ADMIN_ORIGIN "$ADMIN_URL"
    # reachable for the reverse proxy inside the Docker network, never published on the host
    env_set TORWACHE_ADMIN_ADDRESS 0.0.0.0:8081
fi
[ -z "$PUBLIC_URL" ] || env_set TORWACHE_PUBLIC_URL "$PUBLIC_URL"
[ -z "$PUBLIC_HOST" ] || env_set TORWACHE_PUBLIC_HOST "$PUBLIC_HOST"
[ -z "$PUBLIC_IPS" ] || env_set TORWACHE_PUBLIC_IPS "$PUBLIC_IPS"
repo_setting=$(image_repo)
[ "$repo_setting" = "$DEFAULT_REPO" ] || env_set TORWACHE_IMAGE_REPO "$repo_setting"

step "Image"
if [ "$NO_PULL" = 0 ]; then docker pull -q "$TARGET" >/dev/null || fail "Image $TARGET nicht ladbar"; fi
have_image "$TARGET" || fail "Image $TARGET fehlt auf diesem Rechner"
TARGET=$(pin_image "$TARGET")
env_set TORWACHE_IMAGE "$TARGET"

step "Start"
if ! deploy_service; then
    show_logs
    fail "Der Dienst meldet sich nicht gesund (Log oben). Nach dem Beheben: ./update.sh --redeploy"
fi
if [ -n "$RESTORE" ]; then "$ROOT/restore.sh" "$RESTORE" --yes --skip-backup; fi

step "Prüfung"
health_report || fail "Nicht alles in Ordnung (siehe oben)"

step "Fertig. Jetzt noch:"
note "1. Reverse Proxy (TLS) auf http://torwache:8080 leiten, seine Adresse in TORWACHE_PROXIES (.env), dann ./update.sh --redeploy"
note "2. In das Formular: sitekey sk_contact_0001 (Widget, siehe README auf main)"
note "3. Dem Formularserver sicher übergeben: $ROOT/secrets/contact_secret"
if [ -n "$(env_get TORWACHE_ADMIN_ORIGIN)" ]; then
    note "4. Reverse Proxy: $(env_get TORWACHE_ADMIN_ORIGIN) auf http://torwache:8081 leiten, dann den Einrichtungslink aus dem Log öffnen:"
    if [ "$MODE" = swarm ]; then note "   docker service logs $(service_name) 2>&1 | grep 'setup link'"
    else note "   docker compose -f stack.yml logs torwache | grep 'setup link'"; fi
fi
note "Nie weitergeben: secrets/torwache_key und secrets/admin_token. Diesen Ordner nicht löschen."
