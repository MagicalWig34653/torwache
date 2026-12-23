#!/usr/bin/env bash
# The one way the swarm stack is deployed (setup.sh, update.sh, settings.sh and the root scripts all come here):
# read the .env, take the cross-host deployment lock (deploy/swarm/lock.sh), `docker stack deploy`.
# Adapted from the Todolino template; torwache has no database server and therefore no migration job.
# ENV_FILE and STACK come from the environment; STACK_EXTRA_FILES may name further stack files.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
SWARM_DIR="$REPO_ROOT/deploy/swarm"
ENV_FILE="${ENV_FILE:-$REPO_ROOT/.env}"
die() { echo "Fehler: $*" >&2; exit 1; }

given_image="${TORWACHE_IMAGE:-}"
if [ -f "$ENV_FILE" ]; then
  while IFS= read -r line || [ -n "$line" ]; do
    case "$line" in [A-Z]*=*) export "${line%%=*}=${line#*=}" ;; esac
  done < "$ENV_FILE"
fi
STACK="${STACK:-${TORWACHE_STACK:-torwache}}"
repo="${TORWACHE_IMAGE_REPO:-ghcr.io/magicalwig34653/torwache}"
if [ -n "$given_image" ]; then export TORWACHE_IMAGE="$given_image"
elif [ -z "${TORWACHE_IMAGE:-}" ]; then export TORWACHE_IMAGE="$repo:${TORWACHE_IMAGE_TAG:-latest}"; fi
# Secret names follow the stack name (installations before this layout created them that way).
export TORWACHE_KEY_SECRET="${TORWACHE_KEY_SECRET:-${STACK}_torwache_key}"
export ADMIN_TOKEN_SECRET="${ADMIN_TOKEN_SECRET:-${STACK}_admin_token}"
export CONTACT_SECRET_SECRET="${CONTACT_SECRET_SECRET:-${STACK}_contact_secret}"
# The settings file is named relative to the repository root.
settings="${TORWACHE_SETTINGS_FILE:-./settings.local.toml}"
case "$settings" in /*) ;; *) settings="$REPO_ROOT/${settings#./}" ;; esac
[ -f "$settings" ] || die "Startdatei $settings fehlt (setup.sh legt sie an)"
export TORWACHE_SETTINGS_FILE="$settings"

say() { echo "$*"; }
# shellcheck source=deploy/swarm/lock.sh
. "$SWARM_DIR/lock.sh"
if [ -n "${TORWACHE_DEPLOY_LOCK_TOKEN:-}" ]; then LOCK_TOKEN="$TORWACHE_DEPLOY_LOCK_TOKEN"
else lock_acquire swarm-deploy.sh "${TORWACHE_IMAGE_TAG:-}" || die "Die Deploy-Sperre $(lock_name) ist belegt oder nicht anlegbar: ${LOCK_ERR:-}"; fi
trap 'lock_release_own || true' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

args=(-c "$SWARM_DIR/stack.yaml")
[ -z "${TORWACHE_PORT:-}" ] || args+=(-c "$SWARM_DIR/stack.port.yaml")
for file in "$REPO_ROOT/stack.override.yml" ${STACK_EXTRA_FILES:-}; do
  [ ! -f "$file" ] || args+=(-c "$file")
done
docker stack deploy --resolve-image never "${args[@]}" "$STACK"
