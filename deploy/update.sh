#!/bin/sh
# Update: holt zuerst die Betriebsdateien (nur Branch deploy, flach), dann das Image; sichert, ersetzt, prüft.
# .env, secrets/, settings.local.toml, stack.override.yml, backups/ und die Daten fasst es beim Holen nie an.
#
# Aufruf: ./update.sh [Optionen]
#   --tag TAG       bestimmter Stand des Images, z. B. 6ca3f8d (Standard: latest)
#   --rollback      zurück auf das vorige Image
#   --redeploy      gleichen Stand mit den aktuellen Werten aus .env neu starten
#   --skip-backup   ohne Sicherung
#   --no-pull       Image nicht laden (lokal gebaut)
#   --dry-run       nur zeigen, nichts ändern
#   --yes           nicht nachfragen
#
# --rollback und --redeploy brauchen GitHub nicht.
set -eu
ROOT=$(cd "$(dirname "$0")" && pwd)
cd "$ROOT"
# shellcheck source=deploy/lib.sh
. "$ROOT/lib.sh"
# shellcheck source=deploy/files.sh
. "$ROOT/files.sh"

# the whole run is one function: the shell has read it completely before the file on disk changes
main() {
    TAG='' ROLLBACK=0 REDEPLOY=0 SKIP_BACKUP=0 NO_PULL=0
    while [ $# -gt 0 ]; do
        case "$1" in
            --tag) [ $# -ge 2 ] || fail "Wert fehlt für --tag"; TAG=$2; shift 2 ;;
            --rollback) ROLLBACK=1; shift ;;
            --redeploy) REDEPLOY=1; shift ;;
            --skip-backup) SKIP_BACKUP=1; shift ;;
            --no-pull) NO_PULL=1; shift ;;
            --dry-run) DRY=1; shift ;;
            --yes) YES=1; shift ;;
            -h | --help) sed -n '2,/^set -eu/{/^#/p;}' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
            *) fail "unbekannte Option $1 (--help)" ;;
        esac
    done
    [ $((ROLLBACK + REDEPLOY)) -lt 2 ] || fail "--rollback und --redeploy schließen sich aus"
    [ -z "$TAG" ] || [ $((ROLLBACK + REDEPLOY)) = 0 ] || fail "--tag nicht zusammen mit --rollback oder --redeploy"
    case "$TAG" in *[!A-Za-z0-9_.-]*) fail "ungültiger Tag $TAG" ;; esac

    need_docker
    load_env
    ADOPTING=0
    installed || take_over

    if [ $((ROLLBACK + REDEPLOY)) = 0 ] && [ -z "${TORWACHE_UPDATE_RESTARTED:-}" ]; then
        before=$(cat update.sh lib.sh files.sh | cksum)
        refresh_files
        if [ "$DRY" = 0 ] && [ "$(cat update.sh lib.sh files.sh | cksum)" != "$before" ]; then
            step "Neues Skript: starte update.sh neu"
            set -- --yes
            [ "$YES" = 1 ] || set --
            [ -z "$TAG" ] || set -- "$@" --tag "$TAG"
            [ "$SKIP_BACKUP" = 0 ] || set -- "$@" --skip-backup
            [ "$NO_PULL" = 0 ] || set -- "$@" --no-pull
            TORWACHE_UPDATE_RESTARTED=1 exec sh "$ROOT/update.sh" "$@"
        fi
    fi
    [ "$ADOPTING" = 1 ] || load_env
    if [ "$MODE" = swarm ]; then
        need_manager
        # a Swarm installation is updated the way every server project is: deploy/swarm/update.sh
        if [ "$ADOPTING" = 0 ]; then
            set --
            [ -z "$TAG" ] || set -- "$@" --tag "$TAG"
            [ "$ROLLBACK" = 0 ] || set -- "$@" --rollback
            [ "$REDEPLOY" = 0 ] || set -- "$@" --redeploy
            [ "$SKIP_BACKUP" = 0 ] || set -- "$@" --skip-backup
            [ "$NO_PULL" = 0 ] || set -- "$@" --no-pull
            [ "$DRY" = 0 ] || set -- "$@" --dry-run
            [ "$YES" = 0 ] || set -- "$@" --yes
            exec "$ROOT/deploy/swarm/update.sh" "$@"
        fi
    else
        need_compose
    fi

    CURRENT=$IMAGE
    PREVIOUS=$(env_get TORWACHE_IMAGE_PREVIOUS)
    if [ "$REDEPLOY" = 1 ]; then
        step "Neu starten: $(short_image "$CURRENT") mit den Werten aus .env"
        if [ "$DRY" = 1 ]; then would "Dienst neu starten"; return 0; fi
        confirm "Dienst jetzt neu starten (kurz nicht erreichbar)?"
        have_image "$CURRENT" || docker pull -q "$CURRENT" >/dev/null || fail "Image nicht ladbar"
        deploy_service force || unhealthy
        finish "Neu gestartet"
        return 0
    fi

    if [ "$ROLLBACK" = 1 ]; then
        [ -n "$PREVIOUS" ] || fail "Kein voriger Stand bekannt: gezielt mit --tag"
        TARGET=$PREVIOUS
        step "Zurück: $(short_image "$CURRENT") -> $(short_image "$TARGET")"
    else
        wanted="$(image_repo):${TAG:-latest}"
        step "Image $wanted"
        if [ "$DRY" = 1 ]; then
            would "Image laden; ist es neu gegenüber $(short_image "$CURRENT"), \"Was ist neu\" zeigen, sichern und den Dienst ersetzen"
            return 0
        fi
        if [ "$NO_PULL" = 0 ]; then
            docker pull -q "$wanted" >/dev/null || fail "Image $wanted nicht ladbar; nichts geändert"
        fi
        have_image "$wanted" || fail "Image $wanted fehlt auf diesem Rechner"
        TARGET=$(pin_image "$wanted")
        if [ "$TARGET" = "$CURRENT" ] && [ "$(env_get TORWACHE_DEPLOYED)" = "$(files_fingerprint)" ] &&
            [ -n "$(container_id)" ]; then
            say "Image und Betriebsdateien sind schon aktiv: nichts zu tun."
            return 0
        fi
        if [ "$TARGET" = "$CURRENT" ]; then
            step "Gleiches Image, Dienst mit den aktuellen Betriebsdateien und Werten neu anwenden"
        else
            step "Update: $(short_image "$CURRENT") -> $(short_image "$TARGET")"
            whats_new "$TARGET" "$CURRENT"
        fi
    fi
    if [ "$DRY" = 1 ]; then would "sichern und den Dienst mit $TARGET starten"; return 0; fi
    confirm "Ausführen (kurz nicht erreichbar)?"
    have_image "$TARGET" || docker pull -q "$TARGET" >/dev/null || fail "Image $TARGET nicht ladbar; nichts geändert"

    # a setup that never started has nothing to back up
    if [ "$SKIP_BACKUP" = 0 ] && ! have_data && { [ "$MODE" != swarm ] || ! docker service inspect "$(service_name)" >/dev/null 2>&1; }; then
        note "Noch keine Daten: keine Sicherung."
        SKIP_BACKUP=1
    fi
    if [ "$SKIP_BACKUP" = 0 ]; then
        step "Sicherung"
        make_backup 14
        note "Sicherung: $BACKUP"
    fi
    # a failed rollback needs the data as it was before this update, not the backup made just now
    if [ "$ROLLBACK" = 0 ] && [ "$TARGET" != "$CURRENT" ]; then
        if [ "$SKIP_BACKUP" = 0 ]; then env_set TORWACHE_LAST_BACKUP_UPDATE "$BACKUP"
        else env_set TORWACHE_LAST_BACKUP_UPDATE ''; fi
    fi
    env_set TORWACHE_IMAGE "$TARGET"
    [ "$TARGET" = "$CURRENT" ] || env_set TORWACHE_IMAGE_PREVIOUS "$CURRENT"
    step "Dienst ersetzen"
    deploy_service || unhealthy
    finish "Fertig"
}

unhealthy() {
    show_logs
    warn "Der Dienst meldet sich nicht gesund (Log oben)."
    before_update=$(env_get TORWACHE_LAST_BACKUP_UPDATE)
    if [ "$ROLLBACK" = 1 ]; then
        if [ -n "$before_update" ]; then
            note "Steht im Log \"written by a newer version\", ist die Datenbank neuer als dieses Image."
            note "Stand von vor dem Update zurückholen (Änderungen seitdem gehen verloren): ./restore.sh $before_update"
        fi
        note "Oder wieder auf das neue Image: ./update.sh"
    else
        note "Zurück auf den vorigen Stand: ./update.sh --rollback"
        [ -z "$before_update" ] || note "Meldet er dann eine neuere Datenbank: ./restore.sh $before_update"
    fi
    exit 1
}

finish() {
    health_report || warn "Der Dienst läuft, aber nicht alles ist in Ordnung."
    step "$1"
}

# An installation from before these scripts (documented commands, no .env): record what is running.
take_over() {
    found=
    if [ -z "$(TORWACHE_IMAGE=${TORWACHE_IMAGE:-unused} compose ps -q torwache 2>/dev/null)" ] &&
        [ "$(docker info -f '{{.Swarm.ControlAvailable}}')" = true ]; then
        found=$(docker service ls --format '{{.Name}}' | grep '_torwache$' || true)
    fi
    if [ -n "$found" ]; then
        [ "$(printf '%s\n' "$found" | wc -l)" -eq 1 ] ||
            fail "Mehrere Torwache-Stacks: den richtigen als TORWACHE_STACK=<Name> und TORWACHE_MODE=swarm in .env eintragen"
        MODE=swarm STACK=${found%_torwache}
    else
        MODE=compose
    fi
    id=$(TORWACHE_IMAGE=${TORWACHE_IMAGE:-unused} container_id)
    [ -n "$id" ] || fail "Hier läuft kein Torwache aus diesem Ordner. Neu einrichten: ./setup.sh"
    step "Bestehenden Betrieb übernehmen ($MODE)"
    running=$(docker inspect -f '{{.Config.Image}}' "$id")
    case "${running##*/}" in
        *:latest)
            # the tag may have moved since the start: take the image the container really runs
            image_id=$(docker inspect -f '{{.Image}}' "$id")
            digest=$(docker image inspect -f '{{range .RepoDigests}}{{println .}}{{end}}' "$image_id" | grep "^${running%:latest}@" | head -n 1 || true)
            if [ -n "$digest" ]; then
                [ "$DRY" = 1 ] || keep_image "$digest"
                running=$digest
            else
                running="torwache:kept-$(printf '%.12s' "${image_id#sha256:}")"
                [ "$DRY" = 1 ] || docker tag "$image_id" "$running"
            fi
            ;;
    esac
    note "Läuft: $(short_image "$running")"
    if [ "$DRY" = 1 ]; then
        would ".env und settings.local.toml anlegen"
        # nothing is written: the rest of the dry run works with these values
        IMAGE=$running ADOPTING=1
        return 0
    fi
    [ -f settings.local.toml ] || cp torwache.toml settings.local.toml
    env_set TORWACHE_MODE "$MODE"
    [ "$MODE" != swarm ] || env_set TORWACHE_STACK "$STACK"
    env_set TORWACHE_SETTINGS_FILE ./settings.local.toml
    env_set TORWACHE_IMAGE "$running"
    docker inspect -f '{{range .Config.Env}}{{println .}}{{end}}' "$id" | while IFS= read -r line; do
        case "$line" in
            TORWACHE_LIST_*=off | TORWACHE_PROXIES= | TORWACHE_ADMIN_ADDRESS=127.0.0.1:8081) ;;
            TORWACHE_PUBLIC_HOST= | TORWACHE_PUBLIC_IPS= | TORWACHE_DNS_SERVER=) ;;
            TORWACHE_ADMIN_ORIGIN= | TORWACHE_PUBLIC_URL=) ;;
            TORWACHE_PUBLIC_HOST=* | TORWACHE_PUBLIC_IPS=* | TORWACHE_DNS_SERVER=* | TORWACHE_ADMIN_ORIGIN=* | TORWACHE_PUBLIC_URL=* | TORWACHE_PROXIES=* | TORWACHE_ADMIN_ADDRESS=* | TORWACHE_LIST_*=*) env_set "${line%%=*}" "${line#*=}" ;;
        esac
    done
    load_env
}

main "$@"
