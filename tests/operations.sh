#!/bin/sh
# Operator scripts end to end with Docker Compose against a local "GitHub" and a local registry:
# empty folder -> setup -> accepted check -> update -> rollback -> backup/restore -> old full clone ->
# local changes -> today's deploy state ->
# deletion on both sides. Run from the repository root with a locally built torwache:local.
set -eu
source_dir=$(pwd)
root=$(mktemp -d "$HOME/torwache-ops.XXXXXXXX")
registry=
cleanup() {
    status=$?
    for dir in "$root"/install*; do
        [ -f "$dir/stack.yml" ] || continue
        docker compose -f "$dir/stack.yml" down -v >/dev/null 2>&1 || true
    done
    [ -z "$registry" ] || docker rm -fv "$registry" >/dev/null
    if [ "$status" -ne 0 ]; then echo "FAILED (status $status), logs in $root" >&2; else rm -rf "$root"; fi
}
trap cleanup EXIT
unset TORWACHE_IMAGE COMPOSE_PROJECT_NAME || true
export GIT_AUTHOR_NAME=test GIT_AUTHOR_EMAIL=test@example.org GIT_COMMITTER_NAME=test GIT_COMMITTER_EMAIL=test@example.org

say() { printf '\n### %s\n' "$*"; }
die() { echo "ASSERT: $*" >&2; exit 1; }
has() { grep -q -- "$2" "$1" || { cat "$1" >&2; die "expected '$2' in $1"; }; }
lacks() { ! grep -q -- "$2" "$1" || { cat "$1" >&2; die "unexpected '$2' in $1"; }; }

# ---- two published versions of the image in a local registry
registry=$(docker run -d -p 127.0.0.1::5000 registry:2)
repo="127.0.0.1:$(docker port "$registry" 5000/tcp | head -1 | sed 's/.*://')/torwache"
export TORWACHE_IMAGE_REPO="$repo"
context="$root/image"
mkdir "$context"
# the image itself carries the release notes that update.sh shows
docker run --rm --entrypoint cat "${TORWACHE_TEST_IMAGE:-torwache:local}" /usr/share/torwache/CHANGELOG.md |
    cmp - "$source_dir/CHANGELOG.md" || die "image without the changelog"
publish() { # TAG...: a new image (label differs) becomes :TAG and :latest
    { echo "- Release $1"; cat "$context/CHANGELOG.md" 2>/dev/null || true; } >"$context/next" && mv "$context/next" "$context/CHANGELOG.md"
    printf 'FROM %s\nLABEL test.version="%s"\nCOPY CHANGELOG.md /usr/share/torwache/\n' "${TORWACHE_TEST_IMAGE:-torwache:local}" "$1" >"$context/Dockerfile"
    docker build -q -t "$repo:$1" "$context" >/dev/null
    docker tag "$repo:$1" "$repo:latest"
    for _ in 1 2 3 4 5; do docker push -q "$repo:$1" >/dev/null && break; sleep 1; done
    docker push -q "$repo:latest" >/dev/null
    docker image rm "$repo:$1" "$repo:latest" >/dev/null
}

# ---- "GitHub": main with a big file and tags, deploy with the operating files
git init -q --bare "$root/github.git"
git init -q -b main "$root/publisher"
pub="$root/publisher"
(
    cd "$pub"
    head -c 3000000 /dev/urandom >big.bin
    mkdir deploy && echo "source of the operating files" >deploy/stack.yml
    git add . && git commit -qm "Source with pictures" && git tag v0.0.1
    git checkout -q --orphan deploy && git rm -rqf . && rm -rf big.bin deploy && git commit -q --allow-empty -m Start
)
"$source_dir/deploy/branch/export.sh" "$root/export"
publish_files() { # MESSAGE: what the export folder holds becomes the next deploy commit
    (cd "$pub" && git checkout -q deploy && cp -R "$root/export/." . && git add -A &&
        git commit -qm "$1" && git push -q "$root/github.git" main deploy --tags)
}
publish_files "Deployment files 1"
git -C "$root/github.git" symbolic-ref HEAD refs/heads/main
url="file://$root/github.git"

publish v1

say "1 fresh folder: clone, setup, first accepted check"
install="$root/install1"
git clone -q --depth 1 --single-branch --branch deploy "$url" "$install"
cd "$install"
./setup.sh --host forms.example.org --mode compose --yes >"$root/setup.log" 2>&1 || { cat "$root/setup.log"; die setup; }
test -f .env && test -d secrets && test -f settings.local.toml
test "$(git status --porcelain)" = "" || die "setup left untracked or changed files: $(git status --porcelain)"
grep -q "^TORWACHE_IMAGE=$repo@sha256:" .env || die "image not pinned: $(cat .env)"
accept() { python3 -I "$source_dir/tests/accept.py" "$1" -- docker compose -f stack.yml exec -T torwache; }
# the operator reads this: no Docker chatter, no English state words
lacks "$root/setup.log" 'level=warning'
lacks "$root/setup.log" 'healthy'
has "$root/setup.log" 'Dienst: läuft'
./restore.sh >"$root/no-backup.log" 2>&1 && die "restore without a backup folder"
has "$root/no-backup.log" 'noch keine Sicherung'
lacks "$root/no-backup.log" '[*]'
accept forms.example.org
./healthcheck.sh >"$root/health.log"
has "$root/health.log" 'contact'
./setup.sh --host other.example.org --mode compose --yes >"$root/setup2.log" 2>&1 && die "setup ran twice"
has "$root/setup2.log" 'update.sh'
accept forms.example.org
v1=$(sed -n 's/^TORWACHE_IMAGE=//p' .env)

say "2 update: dry run changes nothing, update restarts itself once, backup taken"
publish v2
printf '\n# new hint in the operating files\n' >>"$root/export/update.sh"
echo "Release note 2" >>"$root/export/README.md"
publish_files "Deployment files 2"
before=$(git rev-parse HEAD)
./update.sh --dry-run >"$root/dry.log" 2>&1
has "$root/dry.log" 'README.md'
test "$(git rev-parse HEAD)" = "$before" || die "dry run moved the checkout"
test "$(sed -n 's/^TORWACHE_IMAGE=//p' .env)" = "$v1" || die "dry run changed .env"
test ! -d backups || die "dry run wrote a backup"
./update.sh --yes >"$root/update.log" 2>&1 || { cat "$root/update.log"; die update; }
test "$(git rev-parse HEAD)" = "$(git -C "$pub" rev-parse deploy)" || die "files not updated"
test "$(grep -c 'starte update.sh neu' "$root/update.log")" = 1 || die "expected exactly one restart"
v2=$(sed -n 's/^TORWACHE_IMAGE=//p' .env)
has "$root/update.log" 'Was ist neu'
has "$root/update.log" 'Release v2'
lacks "$root/update.log" 'Release v1'
test "$v2" != "$v1" || die "image not updated"
test "$(sed -n 's/^TORWACHE_IMAGE_PREVIOUS=//p' .env)" = "$v1" || die "previous image not recorded"
ls backups/torwache-*/data.tar.gz >/dev/null
accept forms.example.org
./update.sh --yes >"$root/noop.log" 2>&1
has "$root/noop.log" 'nichts zu tun'

say "3 rollback, redeploy, --tag"
./update.sh --rollback --yes >"$root/rollback.log" 2>&1 || { cat "$root/rollback.log"; die rollback; }
test "$(sed -n 's/^TORWACHE_IMAGE=//p' .env)" = "$v1" || die "rollback did not restore v1"
accept forms.example.org
started() { docker inspect -f '{{.State.StartedAt}}' "$(docker compose -f stack.yml ps -q torwache)"; }
at=$(started)
./update.sh --redeploy --skip-backup --yes >"$root/redeploy.log" 2>&1
test "$(started)" != "$at" || die "redeploy did not restart"
./update.sh --tag v2 --yes >"$root/tag.log" 2>&1
has .env "TORWACHE_IMAGE=$repo:v2"
accept forms.example.org

say "3b rollback across a database change points to the backup from before the update"
# a "newer" image: while it stops, it marks the database (SQLite user_version) as written by a newer version
cat >"$context/newer.sh" <<'NEWER'
#!/bin/sh
torwache &
pid=$!
trap 'kill $pid; wait $pid; printf "\000\000\003\347" | dd of=/var/lib/torwache/torwache.db bs=1 seek=60 conv=notrunc 2>/dev/null; exit 0' TERM
wait $pid
NEWER
printf 'FROM %s:v2\nCOPY --chmod=755 newer.sh /newer.sh\nENTRYPOINT ["/newer.sh"]\n' "$repo" >"$context/Dockerfile"
docker build -q -t "$repo:newer" "$context" >/dev/null
docker push -q "$repo:newer" >/dev/null
./update.sh --tag newer --yes >"$root/newer.log" 2>&1 || { cat "$root/newer.log"; die "update to the newer image"; }
before_update=$(sed -n 's/^Sicherung: //p; s/^    Sicherung: //p' "$root/newer.log")
./update.sh --rollback --yes >"$root/too-old.log" 2>&1 && die "the older image must refuse the newer database"
has "$root/too-old.log" "./restore.sh $before_update"
lacks "$root/too-old.log" 'update.sh --rollback'
./restore.sh "$before_update" --yes >"$root/back.log" 2>&1 || { cat "$root/back.log"; die "restore after rollback"; }
accept forms.example.org
for tag in v1 v2; do ./update.sh --tag "$tag" --yes >/dev/null 2>&1 || die "back to $tag"; done
accept forms.example.org

say "4 GitHub unreachable: readable message, nothing changed; rollback still works"
git remote set-url origin "file://$root/nowhere.git"
./update.sh --yes >"$root/offline.log" 2>&1 && die "update without GitHub must stop"
has "$root/offline.log" 'GitHub nicht erreichbar'
has .env "TORWACHE_IMAGE=$repo:v2"
./update.sh --rollback --yes >"$root/offline-rollback.log" 2>&1
git remote set-url origin "$url"

say "5 backup and restore"
host() { docker compose -f stack.yml exec -T torwache sh -s -- "$1" <set-host.sh; }
host one.example.org
./backup.sh >"$root/backup.log" 2>&1
backup=$(sed -n 's/^Sicherung: //p' "$root/backup.log")
test -f "$backup/data.tar.gz" && test -f "$backup/secrets/torwache_key"
host two.example.org
accept two.example.org
./restore.sh "$backup" --yes >"$root/restore.log" 2>&1 || { cat "$root/restore.log"; die restore; }
accept one.example.org
accept two.example.org >/dev/null 2>&1 && die "restore did not restore the database"
secret=$(cat secrets/contact_secret)
./restore.sh "$backup" --yes >/dev/null 2>&1
test "$(cat secrets/contact_secret)" = "$secret"

say "5b stopped and removed containers: update still backs up the data; a new server takes over a backup"
docker compose -f stack.yml down >/dev/null 2>&1
set -- backups/torwache-*
count=$#
./update.sh --yes >"$root/after-down.log" 2>&1 || { cat "$root/after-down.log"; die "update after down"; }
set -- backups/torwache-*
test "$#" -gt "$count" || die "no backup of the data volume"
accept one.example.org
printf 'TORWACHE_LIST_TOR=off\nTORWACHE_ADMIN_ADDRESS=127.0.0.1:8081\n' >>.env
./backup.sh >"$root/backup2.log" 2>&1
backup=$(sed -n 's/^Sicherung: //p' "$root/backup2.log")
docker compose -f stack.yml down -v >/dev/null 2>&1
git clone -q --depth 1 --single-branch --branch deploy "$url" "$root/install5"
cd "$root/install5"
./setup.sh --restore "$backup" --yes >"$root/newserver.log" 2>&1 || { cat "$root/newserver.log"; die "restore on a new server"; }
accept one.example.org
has .env 'TORWACHE_LIST_TOR=off'
has .env 'TORWACHE_ADMIN_ADDRESS=127.0.0.1:8081'
cmp secrets/torwache_key "$install/secrets/torwache_key" || die "keys not taken over"
docker compose -f stack.yml down -v >/dev/null 2>&1
cd "$install"
./update.sh --redeploy --yes >/dev/null 2>&1 || die "first folder again"
host one.example.org

say "6 local changes: identical and mergeable are kept, conflict stops before anything changes"
printf '\n# operator note at the end\n' >>stack.yml
printf '\n# same line upstream and here\n' >>set-host.sh
sed -i.bak 's/^# Torwache betreiben/# Torwache bei uns/' README.md && rm README.md.bak
grep -q '^# Torwache bei uns' README.md || die "test did not change README.md"
# rewritten with the same content: must not count as a change
sleep 1 && cp docs/deployment.md "$root/same" && cp "$root/same" docs/deployment.md
echo "Release note 3b" >>"$root/export/docs/deployment.md"
printf '\n# same line upstream and here\n' >>"$root/export/set-host.sh"
sed -i.bak 's/^Release note 2/Release note 3/' "$root/export/README.md" && rm "$root/export/README.md.bak"
sed -i.bak 's/^version: "3.8"/version: "3.9"/' "$root/export/stack.yml" && rm "$root/export/stack.yml.bak"
publish_files "Deployment files 3"
./update.sh --yes >"$root/merge.log" 2>&1 || { cat "$root/merge.log"; die "mergeable changes must not stop"; }
has stack.yml 'operator note'
has stack.yml 'version: "3.9"'
has README.md 'Torwache bei uns'
has README.md 'Release note 3'
has docs/deployment.md 'Release note 3b'
test "$(git diff --name-only | sort | tr '\n' ' ')" = "README.md stack.yml " || die "unexpected diff: $(git diff --name-only)"
accept one.example.org
sed -i.bak 's/^version: "3.9"/version: "3.7"/' stack.yml && rm stack.yml.bak
sed -i.bak 's/^version: "3.9"/version: "3.6"/' "$root/export/stack.yml" && rm "$root/export/stack.yml.bak"
echo "Release note 4" >>"$root/export/docs/deployment.md"
publish_files "Deployment files 4"
before=$(git rev-parse HEAD)
cp stack.yml "$root/stack.local"
cp .env "$root/env.before"
./update.sh --yes >"$root/conflict.log" 2>&1 && die "conflict must stop"
has "$root/conflict.log" 'stack.yml'
test "$(git rev-parse HEAD)" = "$before" || die "conflict moved the checkout"
cmp stack.yml "$root/stack.local" || die "conflict changed stack.yml"
cmp .env "$root/env.before" || die "conflict changed .env"
lacks docs/deployment.md 'Release note 4'
git checkout -q stack.yml README.md

say "7 own commit: named, not moved"
echo "# mine" >>README.md && git commit -qam "Own change"
mine=$(git rev-parse HEAD)
./update.sh --yes >"$root/own.log" 2>&1 && die "own commit must stop"
has "$root/own.log" 'Own change'
test "$(git rev-parse HEAD)" = "$mine"
git reset -q --hard HEAD^
docker compose -f stack.yml down -v >/dev/null 2>&1

say "8 old full clone becomes small; untracked operator files stay"
full="$root/install2"
git clone -q "$url" "$full"
cd "$full"
test "$(git branch --show-current)" = main || die "old clone is not on main"
# exactly the commands the guide gives for such a clone
awk '/ausgechecktem `main`/ { found = 1 } found && /```sh/ { block = 1; next } block && /```/ { exit } block' \
    "$source_dir/docs/deployment.md" | grep -v 'update.sh' >"$root/switch.sh"
sh -eu "$root/switch.sh" >"$root/switch.log" 2>&1 || { cat "$root/switch.log"; die "the documented switch from main fails"; }
test "$(git branch --show-current)" = deploy && test -x update.sh || die "switch from main did not reach deploy"
git reset -q --hard "$(git -C "$pub" rev-parse deploy~2)"
./setup.sh --host forms.example.org --mode compose --yes >"$root/setup-full.log" 2>&1 || { cat "$root/setup-full.log"; die "setup on full clone"; }
printf 'services: {}\n' >stack.override.yml
mkdir -p backups && echo keep >backups/keep
size_before=$(du -sk .git | cut -f1)
# looking first must not make published commits look like the operator's own
./update.sh --dry-run >"$root/full-dry.log" 2>&1 || { cat "$root/full-dry.log"; die "dry run of full clone"; }
./update.sh --yes >"$root/full.log" 2>&1 || { cat "$root/full.log"; die "update of full clone"; }
size_after=$(du -sk .git | cut -f1)
has "$root/full.log" 'Git-Ordner'
test "$size_after" -lt 1000 || die "git folder still $size_after KiB (before $size_before)"
test "$(git for-each-ref --format='%(refname)' | tr '\n' ' ')" = "refs/heads/deploy refs/remotes/origin/deploy " ||
    die "foreign refs left: $(git for-each-ref --format='%(refname)')"
test "$(git rev-list --count HEAD)" = 1 || die "history not shallow"
test -f .env && test -f backups/keep && test -f stack.override.yml && test -f secrets/torwache_key
accept forms.example.org
echo "Release note 5" >>"$root/export/README.md"
publish_files "Deployment files 5"
./update.sh --yes >"$root/shallow-again.log" 2>&1 || { cat "$root/shallow-again.log"; die "second update of shallow checkout"; }
has README.md 'Release note 5'
echo "Release note 5b" >>"$root/export/README.md"
publish_files "Deployment files 5b"
./update.sh --yes >"$root/third.log" 2>&1 || { cat "$root/third.log"; die "third update of shallow checkout"; }
has README.md 'Release note 5b'
lacks "$root/third.log" 'nicht verkleinert'
test "$(git rev-list --count HEAD)" = 1 || die "history grows again"

say "9 stash and worktree prevent shrinking and are named"
rich="$root/install3"
git clone -q "$url" "$rich"
cd "$rich"
git switch -q deploy
echo "# wip" >>README.md && git stash -q
git worktree add -q "$root/side" main
cp "$full/.env" . && cp -R "$full/secrets" . && cp "$full/settings.local.toml" .
echo "Release note 6" >>"$root/export/README.md"
publish_files "Deployment files 6"
COMPOSE_PROJECT_NAME=install2 ./update.sh --yes >"$root/rich.log" 2>&1 || { cat "$root/rich.log"; die "update with stash"; }
has "$root/rich.log" 'Stash'
has "$root/rich.log" 'Worktree'
has README.md 'Release note 6'
git rev-parse -q --verify refs/stash >/dev/null || die "stash lost"
git rev-parse -q --verify refs/tags/v0.0.1 >/dev/null || die "shrunk despite stash"
test "$(git rev-list --count HEAD)" -gt 1 || die "history cut despite stash"
docker compose -f "$full/stack.yml" down -v >/dev/null 2>&1

say "10 today's deploy state (no scripts, hand-made secrets) is taken over by update.sh"
old="$root/install4"
git -C "$pub" checkout -q --orphan old-deploy
git -C "$pub" rm -rqf .
for file in .gitignore stack.yml torwache.toml set-host.sh README.md docs/deployment.md; do
    mkdir -p "$pub/$(dirname "$file")"
    cp "$root/export/$file" "$pub/$file"
done
# the stack file as published before this change
# shellcheck disable=SC2016
sed -i.bak 's|file: \${TORWACHE_SETTINGS_FILE:-./torwache.toml}|file: ./torwache.toml|; s/^version: "3.6"/version: "3.8"/' "$pub/stack.yml" && rm "$pub/stack.yml.bak"
printf '/secrets/\n' >"$pub/.gitignore"
git -C "$pub" add -A
git -C "$pub" commit -qm "Today"
git -C "$pub" push -qf "$root/github.git" old-deploy:deploy
git clone -q --single-branch --branch deploy "$url" "$old"
cd "$old"
mkdir -m 700 secrets
for name in torwache_key admin_token contact_secret; do
    openssl rand -hex 32 >"secrets/$name" && chmod 444 "secrets/$name"
done
TORWACHE_IMAGE="$repo:latest" docker compose -f stack.yml up -d --wait >/dev/null 2>&1
host old.example.org
accept old.example.org
git -C "$pub" checkout -q deploy
git -C "$pub" commit -q --allow-empty -m "Scripts arrive"
today=$(git -C "$pub" rev-parse old-deploy)
next=$(git -C "$pub" commit-tree "deploy^{tree}" -p "$today" -m "Deployment files with scripts")
git -C "$pub" push -qf "$root/github.git" "$next:refs/heads/deploy"
git pull -q --ff-only
./update.sh --dry-run >"$root/adopt-dry.log" 2>&1 || { cat "$root/adopt-dry.log"; die "dry run of the takeover"; }
has "$root/adopt-dry.log" 'Betriebsdateien'
has "$root/adopt-dry.log" 'Image '
test ! -f .env && test ! -d backups || die "dry run of the takeover wrote something"
./update.sh --yes >"$root/adopt.log" 2>&1 || { cat "$root/adopt.log"; die "takeover"; }
has .env 'TORWACHE_MODE=compose'
has "$root/adopt.log" 'Gleiches Image'
accept old.example.org
publish v3
./update.sh --yes >"$root/adopt-update.log" 2>&1 || { cat "$root/adopt-update.log"; die "update after takeover"; }
accept old.example.org

say "11 a file deleted here and in the new state does not stop the update"
# today's deploy state runs the script as published before the fix
git -C "$pub" fetch -q "$root/github.git" deploy
git -C "$pub" checkout -q -B deploy FETCH_HEAD
git -C "$source_dir" show c83d2aa:deploy/files.sh >"$root/export/files.sh" || die "needs the full git history"
echo old >"$root/export/obsolete.txt"
echo old >"$root/export/obsolete-staged.txt"
publish_files "Deployment files with the old script"
./update.sh --yes >"$root/old-script.log" 2>&1 || { cat "$root/old-script.log"; die "update to the state with the old script"; }
cp "$source_dir/deploy/files.sh" "$root/export/files.sh"
echo "Release note 7" >>"$root/export/README.md"
publish_files "Deployment files with the current script"
./update.sh --yes >"$root/from-old.log" 2>&1 || { cat "$root/from-old.log"; die "update run by the old script"; }
cmp files.sh "$source_dir/deploy/files.sh" || die "current script did not arrive"
rm obsolete.txt
git rm -q obsolete-staged.txt
git -C "$pub" rm -q obsolete.txt obsolete-staged.txt
rm "$root/export/obsolete.txt" "$root/export/obsolete-staged.txt"
publish_files "Deployment files without the obsolete ones"
./update.sh --yes >"$root/gone.log" 2>&1 || { cat "$root/gone.log"; die "file deleted on both sides stops the update"; }
test "$(git rev-parse HEAD)" = "$(git -C "$pub" rev-parse deploy)" || die "checkout did not reach the new state"
test ! -e obsolete.txt && test ! -e obsolete-staged.txt && test -z "$(git status --porcelain)" || die "deleted files left traces"
./update.sh --yes >"$root/gone-again.log" 2>&1 || { cat "$root/gone-again.log"; die "second update after the deletion"; }
has "$root/gone-again.log" 'nichts zu tun'
accept old.example.org

# the operator never sees Compose's notes about the stack file
! grep -l 'level=warning' "$root"/*.log || die "Docker warnings in the logs above"

printf '\nAll operator scenarios passed.\n'
