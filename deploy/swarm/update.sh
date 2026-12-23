#!/usr/bin/env bash
# shellcheck disable=SC2030,SC2031  # root_lib runs in a subshell on purpose
# Update a running Swarm stack to the newest published image: find the newest `sha-<commit>` tag on GHCR, show what is
# new (change list in the image, see changes.sh), take the deployment lock (lock.sh), back up data and keys (backup.sh),
# write the tag into the env file (TORWACHE_IMAGE_TAG), deploy (scripts/swarm-deploy.sh, which takes the lock over), then
# wait for the healthy service. Adapted from the Todolino template; torwache has no migration job.
# If swarm-deploy.sh fails, the env file is restored from its .bak copy.
#
# Usage: deploy/swarm/update.sh [options]
#   --env-file FILE   stack variables (default: .env in the repository root)
#   --tag TAG         use this tag (e.g. sha-6c074f7 or 0.1.0) instead of looking up the newest sha- tag
#   --stack NAME      stack name (default: torwache)
#   --rollback        back to the image that ran before (needs no registry lookup)
#   --force           also redeploy when the tag did not change (--redeploy is the same)
#   --skip-backup     without backup
#   --no-pull         do not pull the image (built or loaded on this node)
#   --dry-run         only show what would happen (no file change, no docker calls)
#   --yes             do not ask for confirmation
#
# How the newest tag is found: the Docker workflow pushes `latest` (newest main build) together with `sha-<commit>`
# on every push to main, after the container tests of both architectures. The sha- tag whose digest equals `latest`
# is the newest build (found through the image label org.opencontainers.image.revision). Needs curl and docker.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
STACK=torwache
STACK_SET=0
ENV_FILE=""
TAG=""
DRY=0
FORCE=0
YES=0
ROLLBACK=0
SKIP_BACKUP=0
NO_PULL=0
FOLLOW_TAG=latest

# shellcheck source=deploy/swarm/secrets.sh
. "$SCRIPT_DIR/secrets.sh"

while [ $# -gt 0 ]; do
  case "$1" in
    --env-file) need_value "$@"; ENV_FILE="$2"; shift 2 ;;
    --tag) need_value "$@"; TAG="$2"; shift 2 ;;
    --stack) need_value "$@"; STACK="$2"; STACK_SET=1; shift 2 ;;
    --dry-run) DRY=1; shift ;;
    --force|--redeploy) FORCE=1; shift ;;
    --rollback) ROLLBACK=1; shift ;;
    --skip-backup) SKIP_BACKUP=1; shift ;;
    --no-pull) NO_PULL=1; shift ;;
    --yes|-y) YES=1; shift ;;
    -h|--help) sed -n '3,19p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "Unbekannte Option: $1 (siehe --help)" >&2; exit 64 ;;
  esac
done
[[ "$STACK" =~ ^[a-z][a-z0-9-]*$ ]] || { echo "Ungültiger Stack-Name: $STACK" >&2; exit 64; }

START_TIME=$(date +%s)
elapsed() { local t=$(( $(date +%s) - START_TIME )); printf '%02d:%02d' $((t / 60)) $((t % 60)); }
say() { printf '[%s] %s\n' "$(elapsed)" "$*"; }
STEP=0; STEPS=4
step() { STEP=$((STEP + 1)); printf '\n[%s] == Schritt %d/%d: %s\n' "$(elapsed)" "$STEP" "$STEPS" "$*"; }
die() { echo "[$(elapsed)] Fehler: $*" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || die "$1 wird benötigt"; }
need curl
[ "$DRY" = 1 ] || need docker

if [ -z "$ENV_FILE" ]; then
  ENV_FILE="$(env_default_file "$REPO_ROOT")"; env_default_note "$REPO_ROOT" "$ENV_FILE"
fi
[ -f "$ENV_FILE" ] || die "Einrichtung unvollständig (Env-Datei $ENV_FILE fehlt): zuerst deploy/swarm/setup.sh ausführen, es legt die .env an"
[ "$ROLLBACK" = 0 ] || [ -z "$TAG" ] || die "--tag nicht zusammen mit --rollback"
if [ "$STACK_SET" = 0 ]; then
  env_stack="$(sed -n 's/^TODO_STACK=//p' "$ENV_FILE" | tail -n 1 | tr -d "\"'")"
  if [ -n "$env_stack" ]; then STACK="$env_stack"; fi
  [[ "$STACK" =~ ^[a-z][a-z0-9-]*$ ]] || die "Ungültiger Stack-Name: $STACK"
fi

# Image repository: ghcr.io/magicalwig34653/todo-backend (the same name as in stack.yaml).
# shellcheck source=deploy/swarm/lib.sh
. "$SCRIPT_DIR/lib.sh"
# shellcheck source=deploy/swarm/changes.sh
env_line() { sed -n "s/^$1=//p" "$ENV_FILE" | tail -n 1 | tr -d "\"'"; }
# KEY VALUE; an empty value removes the line. Other lines stay as they are.
env_write() {
  local tmp
  tmp="$(umask 077; mktemp "${ENV_FILE}.XXXXXX")"
  awk -v key="$1" -v value="$2" 'index($0, key "=") == 1 { if (value != "" && !done) print key "=" value; done=1; next } {print}
    END { if (!done && value != "") print key "=" value }' "$ENV_FILE" > "$tmp"
  cat "$tmp" > "$ENV_FILE"; rm -f "$tmp"
}
# Functions of the root scripts (backup, health), in a subshell: their names overlap with the ones here.
root_lib() (
  set -eu
  ROOT="$REPO_ROOT"; cd "$ROOT"
  env_path="$ENV_FILE" # lib.sh sets its own
  # shellcheck source=/dev/null
  . "$ROOT/lib.sh"
  ENV_FILE="$env_path"
  load_env
  "$@"
)

# Image repository: ghcr.io/magicalwig34653/torwache (as in stack.yaml), or TORWACHE_IMAGE_REPO (e.g. built here).
# shellcheck source=deploy/swarm/lib.sh
. "$SCRIPT_DIR/lib.sh"
# shellcheck source=deploy/swarm/changes.sh
. "$SCRIPT_DIR/changes.sh"
# shellcheck source=deploy/swarm/lock.sh
. "$SCRIPT_DIR/lock.sh"
IMAGE_BASE="$(stack_image_base)"
[ -n "$IMAGE_BASE" ] || die "Der ghcr.io-Image-Name lässt sich aus stack.yaml nicht lesen"
REPO="${IMAGE_BASE#ghcr.io/}"
export REPO
IMAGE_REPO="${TORWACHE_IMAGE_REPO:-$(env_line TORWACHE_IMAGE_REPO)}"
IMAGE_REPO="${IMAGE_REPO:-$IMAGE_BASE}"
CURRENT_TAG="$(env_line TORWACHE_IMAGE_TAG)"
CURRENT_IMAGE="$(env_line TORWACHE_IMAGE)" # a pinned digest of an older installation
CURRENT_IMAGE="${CURRENT_IMAGE:-$IMAGE_REPO:${CURRENT_TAG:-latest}}"
SERVICE="${STACK}_torwache"

step "Image bestimmen"
NEW_TAG=""
if [ "$ROLLBACK" = 1 ]; then
  NEW_IMAGE="$(env_line TORWACHE_IMAGE_PREVIOUS)"
  [ -n "$NEW_IMAGE" ] || die "Kein voriger Stand bekannt: gezielt mit --tag"
elif [ -n "$TAG" ]; then
  say "Der Tag stammt aus --tag: ${TAG}"
  NEW_IMAGE="${IMAGE_REPO}:${TAG}"
elif [ "$FORCE" = 1 ]; then
  NEW_IMAGE="$CURRENT_IMAGE"
elif [ "$IMAGE_REPO" = "$IMAGE_BASE" ]; then
  find_newest_sha_tag
  NEW_IMAGE="${IMAGE_REPO}:${TAG}"
else
  NEW_IMAGE="${IMAGE_REPO}:${FOLLOW_TAG}"
fi
case "$NEW_IMAGE" in "$IMAGE_REPO":*) case "${NEW_IMAGE#"$IMAGE_REPO":}" in *[!A-Za-z0-9_.-]*) die "ungültiger Tag" ;; *) NEW_TAG="${NEW_IMAGE#"$IMAGE_REPO":}" ;; esac ;; esac
echo "Stack:     ${STACK}"
echo "Env-Datei: ${ENV_FILE}"
echo "Aktuell:   ${CURRENT_IMAGE}"
echo "Neu:       ${NEW_IMAGE}"

if [ "$DRY" = 1 ]; then
  echo "Trockenlauf: würde ${NEW_IMAGE} eintragen, sichern und ${SERVICE} ausrollen."
  exit 0
fi

# same image, same operating files and values: nothing to do
if [ "$NEW_IMAGE" = "$CURRENT_IMAGE" ] && [ "$FORCE" = 0 ] && [ "$ROLLBACK" = 0 ] &&
  [ "$(env_line TORWACHE_DEPLOYED)" = "$(root_lib files_fingerprint)" ] && [ -n "$(running_service_tag "$SERVICE")" ]; then
  echo "Image und Betriebsdateien sind schon aktiv: nichts zu tun (mit --force trotzdem ausrollen)."
  exit 0
fi


# Deployment lock: an existing one is explained; an orphaned one can be released after typing "freigeben" (never with
# --yes). Returns only when the lock was released, otherwise the run ends here, before anything is changed.
handle_existing_lock() {
  local answer
  lock_report update
  if [ "$LOCK_STATE" = orphan ]; then
    if [ "$YES" = 1 ]; then
      echo "Mit --yes wird keine Sperre freigegeben. Nach Prüfung: docker config rm ${LOCK_ID} (oder update.sh ohne --yes starten)."
    else
      printf 'Verwaiste Sperre %s jetzt freigeben? Zum Freigeben „freigeben“ eintippen, alles andere bricht ab: ' "$LOCK_ID"
      read -r answer || answer=""
      if [ "$answer" = freigeben ]; then
        # Removed by id: if the lock was replaced meanwhile, the new one stays.
        docker config rm "$LOCK_ID" >/dev/null || die "Freigabe fehlgeschlagen; die Sperre wurde inzwischen ersetzt oder entfernt. update.sh neu starten."
        say "Sperre ${LOCK_ID} freigegeben."
        return 0
      fi
    fi
  fi
  echo "Abgebrochen."
  exit 1
}
LOCK_HELD=0; LOCK_HANDED=0; TAG_WRITTEN=0; DEPLOYED=0
on_exit() {
  if [ "$TAG_WRITTEN" = 1 ] && [ "$DEPLOYED" = 0 ] && [ -f "${ENV_FILE}.bak" ]; then
    cat "${ENV_FILE}.bak" > "$ENV_FILE"
    echo "[$(elapsed)] Env-Datei aus ${ENV_FILE}.bak zurückgespielt ($(env_line TORWACHE_IMAGE_TAG)); das Update ist nicht durchgelaufen. Ursache steht oben; nach der Korrektur update.sh erneut starten." >&2
  fi
  if [ "$LOCK_HELD" = 1 ] && [ "$LOCK_HANDED" = 0 ]; then lock_release_own || true; fi
}
trap on_exit EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
if lock_read; then handle_existing_lock; fi

if [ "$NO_PULL" = 0 ]; then
  # an update fetches the tag anew; rollback and redeploy need the registry only when the image is missing
  if { [ "$ROLLBACK" = 0 ] && [ "$FORCE" = 0 ]; } || ! docker image inspect "$NEW_IMAGE" >/dev/null 2>&1; then
    docker pull -q "$NEW_IMAGE" >/dev/null || die "Image $NEW_IMAGE nicht ladbar; nichts geändert"
  fi
fi
docker image inspect "$NEW_IMAGE" >/dev/null 2>&1 || die "Image $NEW_IMAGE fehlt auf diesem Rechner"
if [ "$ROLLBACK" = 0 ] && [ "$NEW_IMAGE" != "$CURRENT_IMAGE" ]; then
  echo
  print_changes "$NEW_IMAGE" "$CURRENT_IMAGE" || true
  echo
fi

step "Bestätigen"
if [ "$YES" = 0 ]; then
  [ -t 0 ] || die "Rückfrage ohne Terminal: mit --yes aufrufen"
  printf 'Ausführen (der Dienst ist kurz nicht erreichbar)? [j/N] '
  read -r answer
  case "$answer" in y|Y|yes|j|J|ja) ;; *) echo "Abgebrochen."; exit 1 ;; esac
else
  say "Bestätigung übersprungen (--yes)."
fi

step "Deploy-Sperre nehmen, sichern, ausrollen"
if ! lock_acquire update.sh "$NEW_TAG"; then
  lock_read || die "Die Deploy-Sperre $(lock_name) ließ sich nicht anlegen: ${LOCK_ERR}"
  handle_existing_lock
  lock_acquire update.sh "$NEW_TAG" || die "Die Deploy-Sperre $(lock_name) ließ sich nach der Freigabe nicht anlegen: ${LOCK_ERR}"
fi
LOCK_HELD=1
say "Deploy-Sperre $(lock_name) gehalten."
[ "$(env_line TORWACHE_IMAGE_TAG)" = "$CURRENT_TAG" ] || die "Die Env-Datei wurde während der Bestätigung geändert. Nichts geändert; update.sh neu starten."

# The image to go back to: a moving tag is pinned to what really runs.
PREVIOUS="$CURRENT_IMAGE"
case "$PREVIOUS" in
  *:latest)
    digest="$(docker image inspect -f '{{range .RepoDigests}}{{println .}}{{end}}' "$PREVIOUS" 2>/dev/null | grep "^${PREVIOUS%:latest}@" | head -n 1 || true)"
    [ -z "$digest" ] || PREVIOUS="$digest" ;;
esac
# a setup that never started has nothing to back up
if [ "$SKIP_BACKUP" = 0 ] && ! docker service inspect "$SERVICE" >/dev/null 2>&1 && ! docker volume inspect "${STACK}_data" >/dev/null 2>&1; then
  say "Noch keine Daten: keine Sicherung."
  SKIP_BACKUP=1
fi
if [ "$SKIP_BACKUP" = 0 ]; then
  "$REPO_ROOT/backup.sh" || die "Sicherung gescheitert; nichts geändert."
fi
# a failed rollback needs the data as it was before the update, not the backup made just now
if [ "$ROLLBACK" = 0 ] && [ "$NEW_IMAGE" != "$CURRENT_IMAGE" ]; then
  if [ "$SKIP_BACKUP" = 0 ]; then env_write TORWACHE_LAST_BACKUP_UPDATE "$(env_line TORWACHE_LAST_BACKUP)"
  else env_write TORWACHE_LAST_BACKUP_UPDATE ''; fi
fi

cp -p "$ENV_FILE" "${ENV_FILE}.bak"
TAG_WRITTEN=1
if [ -n "$NEW_TAG" ]; then env_write TORWACHE_IMAGE_TAG "$NEW_TAG"; env_write TORWACHE_IMAGE ''
else env_write TORWACHE_IMAGE "$NEW_IMAGE"; fi
[ "$NEW_IMAGE" = "$CURRENT_IMAGE" ] || env_write TORWACHE_IMAGE_PREVIOUS "$PREVIOUS"

# swarm-deploy.sh takes the lock over (same token) and releases it.
LOCK_HANDED=1
TORWACHE_DEPLOY_LOCK_TOKEN="$LOCK_TOKEN" TORWACHE_IMAGE="$NEW_IMAGE" STACK="$STACK" ENV_FILE="$ENV_FILE" \
  "$SCRIPT_DIR/../../scripts/swarm-deploy.sh" || die "scripts/swarm-deploy.sh ist gescheitert."
DEPLOYED=1
[ "$FORCE" = 0 ] || docker service update -q --detach --force "$SERVICE" >/dev/null

step "Rollout abwarten und Ergebnis prüfen"
sleep 3
if ! root_lib wait_healthy; then
  root_lib show_logs
  echo "Achtung: Der Dienst meldet sich nicht gesund (Log oben)." >&2
  before="$(env_line TORWACHE_LAST_BACKUP_UPDATE)"
  if [ "$ROLLBACK" = 1 ]; then
    if [ -n "$before" ]; then
      echo "    Steht im Log \"written by a newer version\", ist die Datenbank neuer als dieses Image."
      echo "    Stand von vor dem Update zurückholen (Änderungen seitdem gehen verloren): ./restore.sh $before"
    fi
    echo "    Oder wieder auf das neue Image: deploy/swarm/update.sh"
  else
    echo "    Zurück auf den vorigen Stand: deploy/swarm/update.sh --rollback"
    [ -z "$before" ] || echo "    Meldet er dann eine neuere Datenbank: ./restore.sh $before"
  fi
  exit 1
fi
env_write TORWACHE_DEPLOYED "$(root_lib files_fingerprint)"
# Rotierte Secrets: die alten erst jetzt entfernen, nachdem das Rollout geklappt hat (settings.sh hat sie vorgemerkt).
sec_retire_run "$ENV_FILE" "$STACK"
docker service ps "$SERVICE" --filter desired-state=running --format 'table {{.Name}}\t{{.Node}}\t{{.Image}}\t{{.CurrentState}}'
root_lib health_report || echo "Achtung: Der Dienst läuft, aber nicht alles ist in Ordnung." >&2
say "Fertig nach $(elapsed)."
