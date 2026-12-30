#!/usr/bin/env bash
# Setup wizard for torwache on a production Docker Swarm: asks for (or reads) the settings, validates them,
# writes the env file (.env in the repository root, mode 600, gitignored) and the start file settings.local.toml,
# creates the Swarm secrets, deploys (scripts/swarm-deploy.sh) and checks health. Adapted from the Todolino template.
#
# Usage: deploy/swarm/setup.sh [options]
#   --env-file FILE      env file to write and, when it exists, to read as defaults (default: .env in the repository root)
#   --answers-file FILE  KEY=VALUE answers: HOST (website with the form), the names of the env file, and optionally the
#                        secret values TORWACHE_KEY, ADMIN_TOKEN, CONTACT_SECRET (or <NAME>_FILE; else from ./secrets/
#                        of an older installation or a backup, else random). Automation; the file is parsed, never executed
#   --non-interactive    never prompt; take answers (file, SETUP_<KEY> env vars, existing env file, defaults)
#   --reconfigure        prompt again for every value, existing env values are the defaults
#                        (without it an existing env file is reused as is: idempotent re-run)
#   --stack NAME         stack name (default: torwache)
#   --tag TAG            image tag instead of the newest sha- tag
#   --swarm-init         non-interactive: run `docker swarm init` when no swarm is active
#   --skip-checks        skip the check that the published port is free
#   --no-deploy          write env file, start file and secrets only
#   --dry-run            no docker calls, no secrets; shows the plan and writes the env file to a temp directory
#   --yes                do not ask for the final confirmation
# Secret values are never written to the env file; a newly generated admin token and contact secret are shown once.
# TLS and the reverse proxy are external: the proxy points at the published port of this node.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
ENV_FILE=""  # Standard: <Wurzel>/.env (siehe env_default_file)
ANSWERS_FILE=""
NONINTERACTIVE=0
RECONFIGURE=0
STACK_ARG=""
TAG_ARG=""
SWARM_INIT=0
SKIP_CHECKS=0
NO_DEPLOY=0
DRY=0
YES=0

# shellcheck source=deploy/swarm/secrets.sh
. "$SCRIPT_DIR/secrets.sh"

while [ $# -gt 0 ]; do
  case "$1" in
    --env-file) need_value "$@"; ENV_FILE="$2"; shift 2 ;;
    --answers-file) need_value "$@"; ANSWERS_FILE="$2"; shift 2 ;;
    --non-interactive) NONINTERACTIVE=1; shift ;;
    --reconfigure) RECONFIGURE=1; shift ;;
    --stack) need_value "$@"; STACK_ARG="$2"; shift 2 ;;
    --tag) need_value "$@"; TAG_ARG="$2"; shift 2 ;;
    --swarm-init) SWARM_INIT=1; shift ;;
    --skip-checks) SKIP_CHECKS=1; shift ;;
    --no-deploy) NO_DEPLOY=1; shift ;;
    --dry-run) DRY=1; shift ;;
    --yes|-y) YES=1; shift ;;
    -h|--help) sed -n '2,23p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "unbekannte Option: $1 (siehe --help)" >&2; exit 64 ;;
  esac
done
# Set by ./setup.sh --restore: the dry run reads what the real run would have copied from the backup before this wizard.
PREVIEW_BACKUP=""
[ "$DRY" = 0 ] || PREVIEW_BACKUP="${TORWACHE_PREVIEW_BACKUP:-}"
found() { # NAME -> the file here, else the one of the previewed backup
  if [ -e "$REPO_ROOT/$1" ] || [ -z "$PREVIEW_BACKUP" ]; then printf '%s' "$REPO_ROOT/$1"; else printf '%s' "$PREVIEW_BACKUP/$1"; fi
}
if [ -z "$ENV_FILE" ] && [ -n "$PREVIEW_BACKUP" ]; then ENV_FILE="$(found .env)"; fi
if [ -z "$ENV_FILE" ]; then ENV_FILE="$(env_default_file "$REPO_ROOT")"; env_default_note "$REPO_ROOT" "$ENV_FILE"; fi

START_TIME=$(date +%s)
elapsed() { local t=$(( $(date +%s) - START_TIME )); printf '%02d:%02d' $((t / 60)) $((t % 60)); }
say() { printf '[%s] %s\n' "$(elapsed)" "$*"; }
warn() { printf '[%s] WARNUNG: %s\n' "$(elapsed)" "$*" >&2; }
die() { echo "[$(elapsed)] Fehler: $*" >&2; exit 1; }
STEP=0
step() { STEP=$((STEP + 1)); printf '\n[%s] == Schritt %d: %s\n' "$(elapsed)" "$STEP" "$*"; }
need() { command -v "$1" >/dev/null 2>&1 || die "$1 wird benötigt, ist aber nicht installiert"; }
interactive() { [ "$NONINTERACTIVE" = 0 ] && [ -t 0 ]; }
if [ "$NONINTERACTIVE" = 0 ] && [ ! -t 0 ]; then
  die "keine Terminal-Eingabe: --non-interactive mit --answers-file verwenden"
fi

# shellcheck source=deploy/swarm/lib.sh
. "$SCRIPT_DIR/lib.sh"


# ---------------------------------------------------------------- answer sources
# Parsed KEY=VALUE files (never sourced): answers go to A_<KEY>, the existing env file to E_<KEY>.
parse_kv() { # file prefix
  local file="$1" prefix="$2" line key val
  while IFS= read -r line || [ -n "$line" ]; do
    line="${line%$'\r'}"
    case "$line" in ''|'#'*) continue ;; esac
    case "$line" in *=*) ;; *) continue ;; esac
    key="${line%%=*}"; val="${line#*=}"
    key="${key#"${key%%[![:space:]]*}"}"; key="${key%"${key##*[![:space:]]}"}"
    [[ "$key" =~ ^[A-Z][A-Z0-9_]*$ ]] || continue
    case "$val" in \"*\") val="${val#\"}"; val="${val%\"}" ;; \'*\') val="${val#\'}"; val="${val%\'}" ;; esac
    printf -v "${prefix}${key}" '%s' "$val"
  done < "$file"
}
HAVE_ENV=0
if [ -f "$ENV_FILE" ]; then HAVE_ENV=1; parse_kv "$ENV_FILE" E_; fi
if [ -n "$ANSWERS_FILE" ]; then
  [ -f "$ANSWERS_FILE" ] || die "Antwortdatei nicht gefunden: $ANSWERS_FILE"
  parse_kv "$ANSWERS_FILE" A_
fi
if [ "$HAVE_ENV" = 1 ]; then
  if ! incomplete_msg="$(env_incomplete_report "$ENV_FILE" 2>&1)"; then
    echo "$incomplete_msg"; echo "Das Skript übernimmt die vorhandenen Werte und fragt nur nach den fehlenden."
  fi
fi
REUSE=0
if [ "$HAVE_ENV" = 1 ] && [ "$RECONFIGURE" = 0 ]; then REUSE=1; fi

# Value precedence: answers file > SETUP_<KEY> environment > existing env file > default.
# Sets SRC to the origin ("answer", "env", "existing" or "default") and echoes the value.
SRC=default
LV=""
lookup() { # key default -> LV (value) and SRC; not for use inside $(...)
  local k="$1" d="$2" v
  v="A_$k"; if [ -n "${!v+x}" ]; then SRC=answer; LV="${!v}"; return 0; fi
  v="SETUP_$k"; if [ -n "${!v+x}" ]; then SRC="env"; LV="${!v}"; return 0; fi
  v="E_$k"; if [ -n "${!v+x}" ]; then SRC=existing; LV="${!v}"; return 0; fi
  SRC=default; LV="$d"
}
get() { lookup "$@"; printf '%s' "$LV"; } # value only (safe in $(...))
# valid_<name> functions return 0/1 and print a hint to stderr on failure.
ask() { # VAR "German prompt" default validator [explanation]
  local var="$1" prompt="$2" def="$3" validator="$4" help="${5:-}" cur val src
  lookup "$var" "$def"; cur="$LV"; src="$SRC"
  if [ "$NONINTERACTIVE" = 1 ] || { [ "$REUSE" = 1 ] && [ "$src" != default ]; } || [ "$src" = answer ] || [ "$src" = env ]; then
    if "$validator" "$cur" 2>/dev/null; then printf -v "$var" '%s' "$cur"; return 0; fi
    if [ "$NONINTERACTIVE" = 1 ] || [ "$src" = answer ] || [ "$src" = env ]; then
      "$validator" "$cur" || true
      die "ungültiger oder fehlender Wert für $var ('$cur', Quelle: $src)"
    fi
  fi
  [ -z "$help" ] || printf '\n%s\n' "$help"
  while :; do
    printf '%s [%s]: ' "$prompt" "$cur"
    IFS= read -r val || die "Eingabe abgebrochen"
    val="${val:-$cur}"
    if "$validator" "$val"; then printf -v "$var" '%s' "$val"; return 0; fi
  done
}
confirm() { # prompt default(y|n) -> 0 for yes
  local prompt="$1" def="$2" a hint='[j/N]'
  [ "$def" = y ] && hint='[J/n]'
  if ! interactive; then [ "$def" = y ]; return; fi
  printf '%s %s ' "$prompt" "$hint"
  IFS= read -r a || die "Eingabe abgebrochen"
  a="${a:-$def}"
  case "$a" in y|Y|j|J|ja|Ja|yes) return 0 ;; *) return 1 ;; esac
}

# ---------------------------------------------------------------- validators
bad() { echo "  ungültig: $*" >&2; return 1; }
valid_stack() { [[ "$1" =~ ^[a-z][a-z0-9-]{0,40}$ ]] || bad "Stack-Name: Kleinbuchstaben, Ziffern, '-', beginnt mit Buchstabe"; }
valid_tag() { [[ "$1" =~ ^[A-Za-z0-9_][A-Za-z0-9_.-]{0,127}$ ]] || bad "Image-Tag (z. B. sha-abc1234, 0.1.0, edge)"; }
valid_host() { [[ "$1" =~ ^[A-Za-z0-9_]([A-Za-z0-9_.-]*[A-Za-z0-9_])?$ ]] || bad "Hostname oder IPv4-Adresse"; }
valid_port() { { [[ "$1" =~ ^[0-9]{1,5}$ ]] && [ "$1" -ge 1 ] && [ "$1" -le 65535 ]; } || bad "Port 1-65535"; }
valid_cpu() { [[ "$1" =~ ^[0-9]+(\.[0-9]{1,2})?$ ]] || bad "CPU-Limit wie 1.5 (0 = unbegrenzt)"; }
valid_mem() { [[ "$1" =~ ^([0-9]+[bBkKmMgG]?)$ ]] || bad "Speicher-Limit wie 512M oder 1G (0 = unbegrenzt)"; }
valid_domain() { { valid_host "$1" 2>/dev/null && [ "$1" = "$(printf '%s' "$1" | tr '[:upper:]' '[:lower:]')" ]; } || bad "Adresse in Kleinbuchstaben ohne https://, Port oder Pfad, z. B. www.example.org"; }
valid_list() { [[ "$1" =~ ^[0-9A-Fa-f.:/,]*$ ]] || bad "IP-Adressen oder Netze, kommagetrennt (leer = keine)"; }
valid_optional_host() { [ -z "$1" ] || valid_host "$1"; }
valid_optional_url() { [ -z "$1" ] || [[ "$1" =~ ^(https://[a-z0-9.-]+|http://localhost)(:[0-9]{1,5})?$ ]] || bad "https://name, ohne Pfad (leer = keine)"; }

# ---------------------------------------------------------------- docker helpers
docker_ok() { [ "$DRY" = 1 ] && return 1; docker "$@" >/dev/null 2>&1; }
secret_exists() { docker_ok secret inspect "$1"; }

# Returns the secret value from the answers/environment: <KEY> or <KEY>_FILE (path); empty when none.
provided_secret() {
  local key="$1" v f
  f="$(get "${key}_FILE" '')"; if [ -n "$f" ]; then [ -r "$f" ] || die "${key}_FILE nicht lesbar: $f"; tr -d '\r\n' < "$f"; return; fi
  v="A_$key"; if [ -n "${!v-}" ]; then printf '%s' "${!v}"; return; fi
  v="SETUP_$key"; if [ -n "${!v-}" ]; then printf '%s' "${!v}"; return; fi
}

# ---------------------------------------------------------------- Step 1: preflight
step "Voraussetzungen prüfen"
need curl
need openssl
[ "$DRY" = 1 ] || need docker
SWARM_CREATED=0
if [ "$DRY" = 1 ]; then
  say "Trockenlauf: keine Docker-Aufrufe (Swarm-Status, Secrets und Verbindungstests entfallen)."
else
  docker info >/dev/null 2>&1 || die "Docker-Daemon nicht erreichbar (docker info schlägt fehl)"
  swarm_state="$(docker info --format '{{.Swarm.LocalNodeState}}')"
  case "$swarm_state" in
    active)
      [ "$(docker info --format '{{.Swarm.ControlAvailable}}')" = true ] || die "dieser Knoten ist ein Swarm-Worker; das Skript muss auf einem Manager laufen"
      say "Swarm aktiv, dieser Knoten ist Manager." ;;
    inactive)
      say "Docker Swarm ist auf diesem Host nicht aktiv."
      go=0
      if [ "$NONINTERACTIVE" = 1 ]; then
        [ "$SWARM_INIT" = 1 ] || die "kein aktiver Swarm; mit --swarm-init erlauben oder manuell 'docker swarm init' ausführen"
        go=1
      else
        confirm "'docker swarm init' jetzt ausführen (macht diesen Host zum Swarm-Manager)?" n && go=1
        [ "$go" = 1 ] || die "ohne Swarm kein Stack-Deploy; abgebrochen"
      fi
      adv="$(get SWARM_ADVERTISE_ADDR '')"
      if [ -z "$adv" ] && [ "$NONINTERACTIVE" = 0 ]; then
        printf 'Advertise-Adresse für den Swarm (IP oder Interface, leer = automatisch): '; IFS= read -r adv || die "Eingabe abgebrochen"
      fi
      if [ -n "$adv" ]; then docker swarm init --advertise-addr "$adv" >/dev/null; else docker swarm init >/dev/null; fi
      SWARM_CREATED=1
      say "Swarm initialisiert." ;;
    *) die "Swarm-Status '$swarm_state' wird nicht unterstützt (erwartet: active oder inactive)" ;;
  esac
fi

# ---------------------------------------------------------------- Step 2: stack and image
step "Stack und Image"
[ "$(get TORWACHE_MODE swarm)" = swarm ] || die "Die .env gehört zu einer Compose-Installation in diesem Ordner: ./update.sh"
STACK_DEFAULT="${STACK_ARG:-torwache}"
ask TORWACHE_STACK "Stack-Name" "$STACK_DEFAULT" valid_stack "Der Stack-Name bestimmt die Namen (<name>_torwache)."
[ -z "$STACK_ARG" ] || TORWACHE_STACK="$STACK_ARG"
valid_stack "$TORWACHE_STACK" || die "ungültiger Stack-Name"

IMAGE_BASE="$(stack_image_base)"; [ -n "$IMAGE_BASE" ] || die "Image-Name nicht aus stack.yaml lesbar"
REPO="${IMAGE_BASE#ghcr.io/}" # used by lib.sh
export REPO
IMAGE_REPO="${TORWACHE_IMAGE_REPO:-$(get TORWACHE_IMAGE_REPO "$IMAGE_BASE")}"
tag_default=""
if [ -n "$TAG_ARG" ]; then
  tag_default="$TAG_ARG"
else
  lookup TORWACHE_IMAGE_TAG ''; cur="$LV"
  if [ -n "$cur" ] && [ "$SRC" != default ] && { [ "$REUSE" = 1 ] || [ "$NONINTERACTIVE" = 1 ] || [ "$SRC" = answer ]; }; then
    tag_default="$cur"
  else
    say "Suche das neueste Image-Tag auf ghcr.io ..."
    found="$( (find_newest_sha_tag >&2 2>/dev/null; printf '%s' "$TAG") || true)"
    if [ -n "$found" ]; then
      tag_default="$found"
    else
      warn "neuestes Tag nicht ermittelbar (Registry nicht erreichbar?); Vorschlag: latest"
      tag_default="${cur:-latest}"
    fi
  fi
fi
ask TORWACHE_IMAGE_TAG "Image-Tag (${IMAGE_REPO})" "$tag_default" valid_tag "Empfohlen: ein festes sha-<commit>- oder Versions-Tag statt 'latest'."
[ -z "$TAG_ARG" ] || TORWACHE_IMAGE_TAG="$TAG_ARG"
[ "$TORWACHE_IMAGE_TAG" != latest ] || warn "'latest' folgt jedem Push auf main; für Produktion ein festes Tag wählen."

# ---------------------------------------------------------------- Step 3: website and public address
step "Website, Adresse und Port"
SETTINGS_FILE="$(found settings.local.toml)"
HOST=""
if [ -f "$SETTINGS_FILE" ]; then
  say "settings.local.toml ist vorhanden und bleibt unverändert (Änderungen: ./set-host.sh)."
else
  lookup HOST ''; HOST="$(printf '%s' "$LV" | tr '[:upper:]' '[:lower:]')"
  if [ -z "$HOST" ] && interactive; then ask HOST "Adresse der Website mit dem Formular (z. B. www.example.org)" "" valid_domain; fi
  valid_domain "$HOST" || die "HOST fehlt oder ist ungültig (die Website mit dem Formular)"
fi
ask TORWACHE_PORT "Port auf diesem Knoten (der Reverse Proxy zeigt hierauf)" "38090" valid_port
ask TORWACHE_PROXIES "Adresse oder Netz des Reverse Proxys, kommagetrennt (leer = später)" "" valid_list \
  "Nur von dort gilt X-Forwarded-For. Ohne Eintrag teilen sich alle Besucher hinter dem Proxy eine Rate."
ask TORWACHE_PUBLIC_HOST "Eigene öffentliche Adresse von Torwache für die Domain-Prüfung (leer = keine)" "" valid_optional_host
TORWACHE_PUBLIC_IPS="$(get TORWACHE_PUBLIC_IPS '')"
ask TORWACHE_ADMIN_ORIGIN "Adresse der Verwaltungsseite, z. B. https://verwaltung.example.org (leer = aus)" "" valid_optional_url \
  "Die Verwaltungsseite bekommt eine eigene Adresse; der Reverse Proxy erreicht sie im Stack-Netz auf torwache:8081."
TORWACHE_PUBLIC_URL="$(get TORWACHE_PUBLIC_URL '')"
if [ -n "$TORWACHE_ADMIN_ORIGIN" ]; then
  ask TORWACHE_PUBLIC_URL "Öffentliche Adresse von Torwache für die Einbau-Anleitung (leer = keine)" "$TORWACHE_PUBLIC_URL" valid_optional_url
fi

if [ "$DRY" = 0 ] && [ "$SKIP_CHECKS" = 0 ] && ! docker_ok service inspect "${TORWACHE_STACK}_torwache"; then
  if curl -s -o /dev/null -m 2 "http://127.0.0.1:${TORWACHE_PORT}"; then die "Port ${TORWACHE_PORT} ist schon belegt (anderen Port wählen oder --skip-checks)"; fi
fi

# ---------------------------------------------------------------- Step 4: secrets
step "Schlüssel (Swarm-Secrets)"
SECRETS="torwache_key:TORWACHE_KEY:TORWACHE_KEY_SECRET admin_token:ADMIN_TOKEN:ADMIN_TOKEN_SECRET contact_secret:CONTACT_SECRET:CONTACT_SECRET_SECRET"
for spec in $SECRETS; do
  IFS=: read -r file key var <<< "$spec"
  name="$(get "$var" "${TORWACHE_STACK}_${file}")"
  printf -v "$var" '%s' "$name"
  value=""; origin=random
  if secret_exists "$name"; then origin=exists
  else
    value="$(provided_secret "$key")"
    if [ -n "$value" ]; then origin=given
    elif [ -s "$(found "secrets/$file")" ]; then value="$(cat "$(found "secrets/$file")")"; origin="file"
    else value="$(sec_random_hex)"; fi
  fi
  printf -v "SV_$key" '%s' "$value"; printf -v "SS_$key" '%s' "$origin"
  case "$origin" in
    exists) say "Secret '$name' existiert und bleibt unverändert." ;;
    given) say "Secret '$name' wird aus deiner Eingabe angelegt." ;;
    file) say "Secret '$name' wird aus secrets/$file angelegt." ;;
    random) say "Secret '$name' wird zufällig erzeugt." ;;
  esac
done

# ---------------------------------------------------------------- Step 5: summary and confirmation
step "Zusammenfassung"
if [ "$DRY" = 1 ]; then OUT_ENV="$(mktemp -d)/.env"; else OUT_ENV="$ENV_FILE"; fi
cat <<EOF
Stack:             $TORWACHE_STACK (eine Instanz auf dem Knoten mit dem Label torwache=true)
Image:             ${IMAGE_REPO}:${TORWACHE_IMAGE_TAG}
Website:           ${HOST:-(aus settings.local.toml)}
Port:              $TORWACHE_PORT
Reverse Proxy:     ${TORWACHE_PROXIES:-(noch keiner eingetragen)}
Verwaltungsseite:  ${TORWACHE_ADMIN_ORIGIN:-(aus)}
Env-Datei:         $OUT_ENV (Modus 600)
EOF
if [ "$DRY" = 0 ] && [ "$YES" = 0 ] && [ "$NONINTERACTIVE" = 0 ]; then
  confirm "Mit diesen Einstellungen fortfahren?" n || die "abgebrochen; es wurde nichts geändert"
fi

# ---------------------------------------------------------------- Step 6: env and start file
step "Env-Datei und Startdatei schreiben"
write_env() {
  local target="$1" tmp
  mkdir -p "$(dirname "$target")"
  tmp="$(umask 077; mktemp "${target}.XXXXXX")"
  {
    echo "# Generated by deploy/swarm/setup.sh. No secret values in this file."
    echo "# Used by deploy/swarm/update.sh and scripts/swarm-deploy.sh. Re-run setup.sh --reconfigure to change values."
    echo "TORWACHE_STACK=$TORWACHE_STACK"
    echo "TORWACHE_MODE=swarm"
    echo "TORWACHE_IMAGE_TAG=$TORWACHE_IMAGE_TAG"
    [ "$IMAGE_REPO" = "$IMAGE_BASE" ] || echo "TORWACHE_IMAGE_REPO=$IMAGE_REPO"
    echo "TORWACHE_PORT=$TORWACHE_PORT"
    [ -z "$TORWACHE_PROXIES" ] || echo "TORWACHE_PROXIES=$TORWACHE_PROXIES"
    [ -z "$TORWACHE_PUBLIC_HOST" ] || echo "TORWACHE_PUBLIC_HOST=$TORWACHE_PUBLIC_HOST"
    [ -z "$TORWACHE_PUBLIC_IPS" ] || echo "TORWACHE_PUBLIC_IPS=$TORWACHE_PUBLIC_IPS"
    if [ -n "$TORWACHE_ADMIN_ORIGIN" ]; then
      echo "TORWACHE_ADMIN_ORIGIN=$TORWACHE_ADMIN_ORIGIN"
      # reachable inside the stack network only, never published on the node
      echo "TORWACHE_ADMIN_ADDRESS=0.0.0.0:8081"
    fi
    [ -z "$TORWACHE_PUBLIC_URL" ] || echo "TORWACHE_PUBLIC_URL=$TORWACHE_PUBLIC_URL"
    echo "TORWACHE_SETTINGS_FILE=./settings.local.toml"
    echo "TORWACHE_KEY_SECRET=$TORWACHE_KEY_SECRET"
    echo "ADMIN_TOKEN_SECRET=$ADMIN_TOKEN_SECRET"
    echo "CONTACT_SECRET_SECRET=$CONTACT_SECRET_SECRET"
  } > "$tmp"
  # every other line of the old env file is kept (other settings, comments); keys written above are not copied
  if [ -f "$ENV_FILE" ]; then
    local line key
    while IFS= read -r line || [ -n "$line" ]; do
      case "$line" in "# Generated by deploy/swarm/setup.sh"*|"# Used by deploy/swarm/update.sh"*) continue ;; esac
      if [[ "$line" =~ ^([A-Z][A-Z0-9_]*)= ]]; then
        key="${BASH_REMATCH[1]}"
        ! grep -q "^${key}=" "$tmp" || continue
        case "$key" in TORWACHE_IMAGE|TORWACHE_IMAGE_REPO|TORWACHE_PROXIES|TORWACHE_PUBLIC_HOST|TORWACHE_ADMIN_ORIGIN|TORWACHE_PUBLIC_URL) continue ;; esac
      fi
      printf '%s\n' "$line" >> "$tmp"
    done < "$ENV_FILE"
  fi
  chmod 600 "$tmp"
  if [ -f "$target" ]; then
    if cmp -s "$tmp" "$target"; then rm -f "$tmp"; say "Env-Datei unverändert: $target"; return; fi
    cp -p "$target" "${target}.bak"; chmod 600 "${target}.bak"
    say "Vorherige Version gesichert als ${target}.bak"
  fi
  mv "$tmp" "$target"; chmod 600 "$target"
  say "Env-Datei geschrieben: $target (Modus 600)"
}
write_env "$OUT_ENV"

if [ "$DRY" = 1 ]; then
  step "Trockenlauf: geplante Aktionen"
  for spec in $SECRETS; do
    IFS=: read -r _ key var <<< "$spec"
    status="SS_$key"; [ "${!status}" = exists ] || echo "  docker secret create ${!var} -   (Wert nicht angezeigt)"
  done
  echo "  scripts/swarm-deploy.sh   (STACK=$TORWACHE_STACK)"
  say "Trockenlauf beendet; es wurden keine Docker-Aufrufe ausgeführt."
  exit 0
fi

if [ ! -f "$SETTINGS_FILE" ]; then
  # read once by a new database; later changes go through the management (set-host.sh)
  sed "s/^hosts = .*/hosts = [\"$HOST\"]/" "$REPO_ROOT/torwache.toml" > "$SETTINGS_FILE"
  chmod 644 "$SETTINGS_FILE"
  say "settings.local.toml angelegt (Website $HOST)"
fi

# ---------------------------------------------------------------- Step 7: create secrets
step "Secrets anlegen"
SHOW=""
for spec in $SECRETS; do
  IFS=: read -r file key var <<< "$spec"
  name="${!var}"; status="SS_$key"; value="SV_$key"
  [ "${!status}" != exists ] || continue
  if secret_exists "$name"; then say "Secret '$name' wurde inzwischen angelegt, unverändert gelassen."; continue; fi
  printf '%s\n' "${!value}" | docker secret create "$name" - >/dev/null
  say "Secret '$name' angelegt."
  if [ "${!status}" = random ] && [ "$key" != TORWACHE_KEY ]; then SHOW="$SHOW  $key ($file): ${!value}"$'\n'; fi
done
if [ -n "$SHOW" ]; then
  cat <<EOF

  ======================================================================
  NUR JETZT SICHTBAR, jetzt sicher notieren (z. B. Passwortmanager):

$SHOW
  CONTACT_SECRET braucht der Server des Formulars, ADMIN_TOKEN die Verwaltung (API, MCP).
  ======================================================================
EOF
fi
for spec in $SECRETS; do IFS=: read -r _ key _ <<< "$spec"; printf -v "SV_$key" '%s' ''; done

if [ -z "$(docker node ls -q --filter node.label=torwache=true)" ]; then
  docker node update --label-add torwache=true "$(docker info -f '{{.Swarm.NodeID}}')" >/dev/null
  say "Dieser Knoten trägt jetzt das Label torwache=true (Daten liegen hier)."
fi
if [ "$NO_DEPLOY" = 1 ]; then
  say "--no-deploy: Env-Datei und Secrets sind bereit. Deploy später mit: $REPO_ROOT/scripts/swarm-deploy.sh"
  exit 0
fi

# ---------------------------------------------------------------- Step 8: deploy
step "Deploy"
ENV_FILE="$ENV_FILE" STACK="$TORWACHE_STACK" "$REPO_ROOT/scripts/swarm-deploy.sh"
step "Rollout abwarten"
wait_for_rollout "${TORWACHE_STACK}_torwache" 300

# ---------------------------------------------------------------- Step 9: verify
step "Prüfung: Health"
HEALTH_OK=0
if [ "$ENV_FILE" = "$REPO_ROOT/.env" ]; then
  if "$REPO_ROOT/healthcheck.sh"; then HEALTH_OK=1; fi
fi

echo
echo "Nächste Schritte"
echo "  1. Reverse Proxy (TLS) auf Port $TORWACHE_PORT dieses Knotens zeigen lassen${TORWACHE_PROXIES:+ (eingetragen: $TORWACHE_PROXIES)}."
[ -n "$TORWACHE_PROXIES" ] || echo "     Seine Adresse dann als TORWACHE_PROXIES eintragen: deploy/swarm/settings.sh"
echo "  2. In das Formular: sitekey sk_contact_0001 (Widget, siehe README auf main)"
echo "  3. Backups einrichten: ./backup.sh (Daten und Schlüssel), Rückweg: ./restore.sh"
echo "  4. Updates: deploy/swarm/update.sh"
if [ -n "$TORWACHE_ADMIN_ORIGIN" ]; then
  echo "  5. Verwaltungsseite: Reverse Proxy im Netz ${TORWACHE_STACK}_default: $TORWACHE_ADMIN_ORIGIN auf http://torwache:8081 leiten,"
  echo "     dann den Einrichtungslink öffnen: docker service logs ${TORWACHE_STACK}_torwache 2>&1 | grep 'setup link'"
fi
[ "$SWARM_CREATED" = 0 ] || echo "  Hinweis: Dieses Skript hat den Swarm initialisiert ('docker swarm leave --force' macht das rückgängig)."
if [ "$HEALTH_OK" = 0 ]; then
  echo "Health-Prüfung nicht erfolgreich: docker service ps ${TORWACHE_STACK}_torwache; docker service logs ${TORWACHE_STACK}_torwache" >&2
  exit 2
fi
say "Fertig nach $(elapsed)."
