#!/bin/sh
set -eu
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
deploy/branch/export.sh "$dir/export"
test -s "$dir/export/README.md"
test -x "$dir/export/set-host.sh"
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
