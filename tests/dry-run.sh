#!/bin/sh
# `./setup.sh --mode swarm --dry-run` previews without Docker and leaves the operating folder untouched,
# also with a backup to restore. Needs no Docker: `docker` and `curl` on PATH only record that they were called.
set -eu
cd "$(dirname "$0")/.."
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
export TMPDIR="$root/tmp"
mkdir "$TMPDIR" "$root/bin"
for tool in docker curl; do
    printf '#!/bin/sh\necho "%s $*" >>"%s/calls.log"\nexit 1\n' "$tool" "$root" >"$root/bin/$tool"
    chmod +x "$root/bin/$tool"
done
PATH="$root/bin:$PATH"
deploy/branch/export.sh "$root/op"

die() {
    echo "FAILED: $*" >&2
    cat "$root/dry.log" >&2
    exit 1
}
snapshot() { (cd "$1" && find . -exec ls -ld {} + | awk '{print $1, $5, $NF}'); }
has() { grep -qF -- "$2" "$1" || die "$1 lacks: $2"; }
dry_run() { # setup.sh arguments
    before=$(snapshot "$root/op")
    "$root/op/setup.sh" --mode swarm "$@" --dry-run --yes >"$root/dry.log" 2>&1 || die "dry run $* failed"
    [ "$(snapshot "$root/op")" = "$before" ] || die "dry run $* changed the operating folder"
    [ ! -e "$root/calls.log" ] || die "dry run called: $(cat "$root/calls.log")"
    plan=$(sed -n 's/^Env-Datei: *\([^ ]*\) .*/\1/p' "$root/dry.log")
    case "$plan" in "$root/op"/*) die "plan written into the operating folder" ;; esac
    test -f "$plan" || die "no plan env file"
}

# without a backup
dry_run --host www.example.org --stack fresh --tag local \
    --admin-url https://admin.example.org/ --public-url https://check.example.org
has "$root/dry.log" 'Website:           www.example.org'
has "$plan" 'TORWACHE_STACK=fresh'
has "$plan" 'TORWACHE_ADMIN_ORIGIN=https://admin.example.org'
has "$plan" 'TORWACHE_PUBLIC_URL=https://check.example.org'

# with a backup of another server: everything comes from the backup
mkdir -p "$root/backup/secrets"
: >"$root/backup/data.tar.gz"
for name in torwache_key admin_token contact_secret; do
    echo "synthetic-test-value-$name" >"$root/backup/secrets/$name"
done
printf '%s\n' TORWACHE_MODE=swarm TORWACHE_STACK=restored TORWACHE_IMAGE_TAG=local TORWACHE_PORT=38123 \
    TORWACHE_PROXIES=10.0.0.5 TORWACHE_ADMIN_ORIGIN=https://admin.example.org \
    TORWACHE_PUBLIC_URL=https://check.example.org >"$root/backup/.env"
echo 'hosts = ["forms.example.org"]' >"$root/backup/settings.local.toml"
echo 'services: {}' >"$root/backup/stack.override.yml"
kept=$(snapshot "$root/backup")
dry_run --restore "$root/backup"
for line in TORWACHE_STACK=restored TORWACHE_IMAGE_TAG=local TORWACHE_PORT=38123 TORWACHE_PROXIES=10.0.0.5 \
    TORWACHE_ADMIN_ORIGIN=https://admin.example.org TORWACHE_PUBLIC_URL=https://check.example.org; do
    has "$plan" "$line"
done
has "$root/dry.log" "Secret 'restored_torwache_key' wird aus secrets/torwache_key angelegt."
has "$root/dry.log" 'STACK=restored'
if grep -q 'synthetic-test-value' "$root/dry.log" "$plan"; then die "a secret value appears in the preview"; fi
[ "$(snapshot "$root/backup")" = "$kept" ] || die "dry run changed the backup"

echo "Dry run: passed"
