#!/bin/sh
set -eu
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
deploy/branch/export.sh "$dir/export"
test -s "$dir/export/README.md"
for script in set-host setup update backup restore healthcheck; do
    test -x "$dir/export/$script.sh"
done
for script in deploy/swarm/setup deploy/swarm/update deploy/swarm/settings scripts/swarm-deploy; do
    test -x "$dir/export/$script.sh"
done
for file in deploy/swarm/* scripts/swarm-deploy.sh .env.example docs/BETRIEB.md; do
    cmp "$file" "$dir/export/$file"
done
for file in deploy/* deploy/.gitignore; do
    [ -f "$file" ] || continue
    cmp "$file" "$dir/export/${file##*/}"
done
cmp docs/deployment.md "$dir/export/docs/deployment.md"
if [ "$#" -gt 0 ]; then
    mkdir "$dir/actual"
    git archive "$1" > "$dir/tree.tar"
    tar -xf "$dir/tree.tar" -C "$dir/actual"
    diff -ru "$dir/export" "$dir/actual"
fi
