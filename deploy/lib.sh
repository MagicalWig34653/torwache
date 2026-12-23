#!/bin/sh
# Shared parts of setup.sh, update.sh, backup.sh, restore.sh and healthcheck.sh. Sourced, not started.
# Expects ROOT (the operating folder) and runs from there.
# shellcheck disable=SC2034  # variables are read by the sourcing scripts

ENV_FILE="$ROOT/.env"
DEFAULT_REPO=ghcr.io/magicalwig34653/torwache
DRY=0
YES=0

say() { printf '%s\n' "$*"; }
step() { printf '\n==> %s\n' "$*"; }
note() { printf '    %s\n' "$*"; }
warn() { printf 'Achtung: %s\n' "$*" >&2; }
fail() { printf 'Fehler: %s\n' "$*" >&2; exit 1; }
would() { printf '    würde: %s\n' "$*"; }

confirm() { # QUESTION
    [ "$YES" = 0 ] && [ "$DRY" = 0 ] || return 0
    [ -t 0 ] || fail "Rückfrage ohne Terminal: mit --yes aufrufen"
    printf '%s [j/N] ' "$1"
    read -r reply
    case "$reply" in j | J | y | Y | ja | Ja) ;; *) fail "abgebrochen" ;; esac
}

# ---------------------------------------------------------------- .env (never sourced, only read line by line)
env_get() { # KEY
    [ -f "$ENV_FILE" ] || return 0
    sed -n "s/^$1=//p" "$ENV_FILE" | tail -n 1
}
env_set() { # KEY VALUE: other lines stay as they are
    (
        umask 077
        { [ ! -f "$ENV_FILE" ] || grep -v "^$1=" "$ENV_FILE" || true; printf '%s=%s\n' "$1" "$2"; } >"$ENV_FILE.new"
    )
    mv "$ENV_FILE.new" "$ENV_FILE"
}
load_env() { # .env wins over values left in the shell
    unset TORWACHE_IMAGE TORWACHE_SETTINGS_FILE || true
    if [ -f "$ENV_FILE" ]; then
        while IFS= read -r line || [ -n "$line" ]; do
            case "$line" in TORWACHE_[A-Z_]*=*) export "${line?}" ;; esac
        done <"$ENV_FILE"
    fi
    MODE=$(env_get TORWACHE_MODE)
    STACK=$(env_get TORWACHE_STACK)
    STACK=${STACK:-guard}
    IMAGE=$(env_get TORWACHE_IMAGE)
    # an env file of deploy/swarm/setup.sh names the tag only
    tag=$(env_get TORWACHE_IMAGE_TAG)
    if [ -z "$IMAGE" ] && [ -n "$tag" ]; then
        IMAGE="$(image_repo):$tag"
        MODE=${MODE:-swarm}
    fi
}
image_repo() {
    repo=${TORWACHE_IMAGE_REPO:-$(env_get TORWACHE_IMAGE_REPO)}
    printf '%s' "${repo:-$DEFAULT_REPO}"
}
installed() { [ -n "$MODE" ] && [ -n "$IMAGE" ]; }
need_installed() { installed || fail "Hier ist noch nichts eingerichtet: zuerst ./setup.sh (heutiger Stand ohne .env: ./update.sh)"; }

# ---------------------------------------------------------------- Docker
need_docker() {
    command -v docker >/dev/null 2>&1 || fail "Docker fehlt"
    docker info >/dev/null 2>&1 || fail "Docker antwortet nicht (läuft der Dienst, darf dieser Benutzer ihn nutzen?)"
}
need_compose() { docker compose version >/dev/null 2>&1 || fail "Docker Compose v2 oder neuer fehlt"; }
need_manager() {
    [ "$(docker info -f '{{.Swarm.ControlAvailable}}')" = true ] ||
        fail "Dieser Rechner ist kein Swarm-Manager (für einen einzelnen Server: docker swarm init)"
}
compose() {
    if [ -f "$ROOT/stack.override.yml" ]; then
        docker compose -f "$ROOT/stack.yml" -f "$ROOT/stack.override.yml" "$@"
    else
        docker compose -f "$ROOT/stack.yml" "$@"
    fi
}
quiet() { # COMMAND...: Docker's progress and notes only matter when it fails
    out=$("$@" 2>&1) || { printf '%s\n' "$out" | grep -v 'level=warning' >&2 || true; return 1; }
}
stack_deploy() { # the one way a Swarm stack is deployed
    STACK="$STACK" TORWACHE_IMAGE="$IMAGE" ENV_FILE="$ENV_FILE" "$ROOT/scripts/swarm-deploy.sh"
}
service_name() { printf '%s_torwache' "$STACK"; }
container_id() { # the running container on this host, or nothing
    if [ "$MODE" = swarm ]; then
        docker ps -q --filter "label=com.docker.swarm.service.name=$(service_name)" | head -n 1
    else
        compose ps -q torwache 2>/dev/null | head -n 1
    fi
}
container_state() { # ID -> healthy, starting, unhealthy
    docker inspect -f '{{if .State.Health}}{{.State.Health.Status}}{{else}}{{.State.Status}}{{end}}' "$1" 2>/dev/null
}
in_service() { # COMMAND... inside the running container
    id=$(container_id)
    [ -n "$id" ] || fail "Der Dienst läuft auf diesem Rechner nicht"
    docker exec -i "$id" "$@"
}
wait_healthy() { # waits for a healthy container with the wanted image
    n=0
    while [ "$n" -lt 90 ]; do
        state=
        if [ "$MODE" = swarm ]; then
            state=$(docker service inspect -f '{{if .UpdateStatus}}{{.UpdateStatus.State}}{{end}}' "$(service_name)")
            case "$state" in paused | rollback*) return 1 ;; esac
        fi
        id=$(container_id)
        if [ "$state" != updating ] && [ -n "$id" ] && [ "$(container_state "$id")" = healthy ] &&
            [ "$(docker inspect -f '{{.Config.Image}}' "$id")" = "$IMAGE" ]; then
            return 0
        fi
        n=$((n + 1))
        sleep 2
    done
    return 1
}
# Starts or replaces the service with TORWACHE_IMAGE and the values from .env. FORCE restarts an unchanged one.
deploy_service() { # [force]
    load_env
    if [ "$MODE" = swarm ]; then
        quiet stack_deploy || return 1
        if [ "${1:-}" = force ]; then quiet docker service update -q --detach --force "$(service_name)" || return 1; fi
        sleep 3
    elif [ "${1:-}" = force ]; then
        quiet compose up -d --pull never --force-recreate || return 1
    else
        quiet compose up -d --pull never || return 1
    fi
    wait_healthy || return 1
    env_set TORWACHE_DEPLOYED "$(files_fingerprint)"
}
show_logs() {
    if [ "$MODE" = swarm ]; then docker service logs --tail 30 "$(service_name)" 2>&1 || true
    else compose logs --tail 30 torwache 2>&1 | grep -v 'level=warning' || true; fi
}
# What a deploy reads besides the image: a change here means "deploy again".
files_fingerprint() {
    {
        for f in stack.yml stack.override.yml deploy/swarm/stack.yaml deploy/swarm/stack.port.yaml scripts/swarm-deploy.sh; do
            if [ -f "$ROOT/$f" ]; then cat "$ROOT/$f"; fi
        done
        [ ! -f "$ENV_FILE" ] || grep -v '^TORWACHE_\(IMAGE\|DEPLOYED\|LAST_BACKUP\)' "$ENV_FILE" || true
    } | cksum | tr ' ' '-'
}

# ---------------------------------------------------------------- images
have_image() { docker image inspect "$1" >/dev/null 2>&1; }
# With the containerd image store a digest is forgotten once its tag moves on, unless it was pulled by name.
keep_image() { docker pull -q "$1" >/dev/null 2>&1 || true; }
# A reference that keeps meaning the same image: a digest, or a tag other than latest.
pin_image() { # REF
    case "$1" in *@sha256:*) printf '%s' "$1"; return 0 ;; esac
    name=${1##*/}
    case "$name" in
        *:latest) ;;
        *:*) printf '%s' "$1"; return 0 ;;
    esac
    repo=${1%:latest}
    digest=$(docker image inspect -f '{{range .RepoDigests}}{{println .}}{{end}}' "$1" | grep "^$repo@" | head -n 1)
    if [ -n "$digest" ]; then
        keep_image "$digest"
        printf '%s' "$digest"
    else
        # built here, never pushed: keep it under a name of its own
        id=$(docker image inspect -f '{{.Id}}' "$1")
        id=${id#sha256:}
        local_tag="torwache:kept-$(printf '%.12s' "$id")"
        docker tag "$1" "$local_tag"
        printf '%s' "$local_tag"
    fi
}
short_image() { # for messages
    case "$1" in
        *@sha256:*) d=${1##*@sha256:}; printf '%s@sha256:%.12s…' "${1%@*}" "$d" ;;
        *) printf '%s' "$1" ;;
    esac
}

CHANGELOG=/usr/share/torwache/CHANGELOG.md
changelog_of() { # IMAGE FILE: the release notes the image carries, or an empty file
    : >"$2"
    have_image "$1" || docker pull -q "$1" >/dev/null 2>&1 || return 0
    id=$(docker create "$1" 2>/dev/null) || return 0
    docker cp "$id:$CHANGELOG" "$2" >/dev/null 2>&1 || true
    docker rm "$id" >/dev/null
}
whats_new() { # NEW_IMAGE CURRENT_IMAGE: entries the running version does not know yet
    notes=$(mktemp -d)
    changelog_of "$1" "$notes/new"
    changelog_of "$2" "$notes/current"
    echo '#' >>"$notes/current" # BusyBox grep drops every line when the pattern file is empty
    grep '^- ' "$notes/new" | grep -v -x -F -f "$notes/current" >"$notes/added" || true
    if [ -s "$notes/added" ]; then
        say "Was ist neu:"
        head -n 12 "$notes/added" | sed 's/^/    /'
        [ "$(wc -l <"$notes/added")" -le 12 ] || say "    … und ältere Einträge"
    else
        note "Was ist neu: keine neuen Einträge in der Änderungsliste."
    fi
    rm -rf "$notes"
}

# ---------------------------------------------------------------- healthcheck
# Plain words for what /healthz answers; returns 1 if a website is not served.
health_report() {
    id=$(container_id)
    [ -n "$id" ] || { say "Der Dienst läuft auf diesem Rechner nicht."; return 1; }
    state=$(container_state "$id")
    case "$state" in
        healthy) words='läuft' ;;
        starting) words='startet noch' ;;
        *) words='meldet sich nicht gesund' ;;
    esac
    say "Dienst: $words ($(short_image "$(docker inspect -f '{{.Config.Image}}' "$id")"))"
    [ "$state" = healthy ] || return 1
    json=$(docker exec "$id" wget -qO- http://127.0.0.1:8080/healthz) || { say "/healthz antwortet nicht."; return 1; }
    bad=0
    # integrations are the plain "name":"state" pairs before the IP lists
    for pair in $(printf '%s' "$json" | sed 's/"ip_lists".*//; s/[{}]//g; s/,/ /g'); do
        name=$(printf '%s' "$pair" | cut -d '"' -f 2)
        value=$(printf '%s' "$pair" | cut -d '"' -f 4)
        case "$value" in
            ok) say "Website $name: in Ordnung" ;;
            off) say "Website $name: ausgeschaltet (keine Prüfung)" ;;
            weakened) say "Website $name: läuft mit abgeschalteten Schutzteilen" ;;
            secret_missing) say "Website $name: Secret-Datei fehlt, Prüfungen scheitern"; bad=1 ;;
            restricted) say "Website $name: ein gespeicherter Wert ist falsch (./healthcheck.sh --details)"; bad=1 ;;
            *) say "Website $name: unbekannter Zustand $value"; bad=1 ;;
        esac
    done
    return "$bad"
}

# ---------------------------------------------------------------- backup
data_volume() {
    if [ "$MODE" = swarm ]; then
        printf '%s_data' "$STACK"
    else
        id=$(compose ps -a -q torwache 2>/dev/null | head -n 1)
        if [ -z "$id" ]; then
            # containers removed (compose down): the volume keeps its name
            name=$(compose config 2>/dev/null | sed -n 's/^name: //p')
            [ -z "$name" ] || printf '%s_data' "$name"
            return 0
        fi
        docker inspect -f '{{range .Mounts}}{{if eq .Destination "/var/lib/torwache"}}{{.Name}}{{end}}{{end}}' "$id"
    fi
}
stop_service() {
    if [ "$MODE" = swarm ]; then
        quiet docker service scale "$(service_name)=0" || return 1
        n=0
        while [ -n "$(container_id)" ]; do
            n=$((n + 1))
            [ "$n" -lt 60 ] || return 1
            sleep 1
        done
    else
        compose stop torwache >/dev/null 2>&1
    fi
}
start_service() {
    # --detach: Docker would otherwise wait without end for an image that cannot start (wait_healthy has a limit)
    if [ "$MODE" = swarm ]; then quiet docker service scale --detach "$(service_name)=1"
    else compose start torwache >/dev/null 2>&1; fi
}
have_data() {
    volume=$(data_volume)
    [ -n "$volume" ] && docker volume inspect "$volume" >/dev/null 2>&1
}
volume_here() {
    have_data || fail "Das Datenvolume liegt nicht auf diesem Rechner (im Swarm: auf dem Knoten mit dem Label torwache=true ausführen)"
}
# Stops the service, packs data volume, secrets and local settings into backups/, starts it again.
make_backup() { # KEEP -> BACKUP
    volume_here
    have_image "$IMAGE" || docker pull -q "$IMAGE" >/dev/null 2>&1 || fail "Image $IMAGE fehlt auf diesem Rechner"
    BACKUP="$ROOT/backups/torwache-$(date +%Y%m%d-%H%M%S)"
    while [ -e "$BACKUP" ]; do BACKUP="${BACKUP}x"; done
    (
        umask 077
        mkdir -p "$ROOT/backups" "$BACKUP.partial/secrets"
    )
    chmod 700 "$ROOT/backups"
    # an installation of deploy/swarm/setup.sh keeps its keys only as Swarm secrets: read them while the service runs
    if [ "$MODE" = swarm ]; then
        id=$(container_id)
        for name in torwache_key admin_token contact_secret; do
            [ -f "$ROOT/secrets/$name" ] && continue
            [ -n "$id" ] && (umask 077; docker exec "$id" cat "/run/secrets/$name" >"$BACKUP.partial/secrets/$name" 2>/dev/null) && continue
            rm -f "$BACKUP.partial/secrets/$name"
            warn "Schlüssel $name nicht lesbar (Dienst läuft nicht): er fehlt in dieser Sicherung."
        done
    fi
    stop_service || fail "Dienst für die Sicherung nicht angehalten"
    ok=1
    (
        umask 077
        docker run --rm --user 0 --network none -v "$volume:/data:ro" --entrypoint tar "$IMAGE" \
            -C /data -czf - . >"$BACKUP.partial/data.tar.gz"
    ) || ok=0
    start_service || warn "Dienst nach der Sicherung nicht gestartet"
    if [ "$ok" = 0 ] || ! tar -tzf "$BACKUP.partial/data.tar.gz" >/dev/null; then fail "Sicherung der Daten gescheitert"; fi
    for file in "$ROOT"/secrets/*; do
        if [ -f "$file" ]; then cp "$file" "$BACKUP.partial/secrets/"; fi
    done
    for file in .env settings.local.toml stack.override.yml; do
        if [ -f "$ROOT/$file" ]; then cp "$ROOT/$file" "$BACKUP.partial/"; fi
    done
    mv "$BACKUP.partial" "$BACKUP"
    env_set TORWACHE_LAST_BACKUP "$BACKUP"
    prune_backups "${1:-14}"
}
prune_backups() { # KEEP
    # names carry date and time, so the shell's sorted expansion is oldest first
    set -- "$1" "$ROOT"/backups/torwache-????????-??????*
    keep=$1
    shift
    [ -d "${1:-}" ] || return 0
    while [ "$#" -gt "$keep" ]; do
        case "$1" in *.partial) ;; *) rm -rf "$1" ;; esac
        shift
    done
}
