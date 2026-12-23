#!/bin/sh
# Exercise the workflow against a local remote, including an unchanged rerun.
set -eu
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT

# a failed Docker command shows its output, without Compose's English notes
# shellcheck disable=SC1091,SC2016
out=$(ROOT=deploy sh -c '. deploy/lib.sh; quiet sh -c "echo level=warning msg=remove it; echo real error; exit 1"' 2>&1) && exit 1
test "$out" = "real error"
git init -q --bare "$dir/remote"
git init -q -b main "$dir/main"
git archive "$(git write-tree)" deploy docs scripts tests .env.example > "$dir/source.tar"
tar -xf "$dir/source.tar" -C "$dir/main"
cd "$dir/main"
git config user.name "Deployment test"
git config user.email "test@example.org"
git remote add origin "$dir/remote"
git add .
git commit -qm "Test source"
parent=$(git commit-tree "$(git mktree </dev/null)" -m "Initial deployment")
git push origin "$parent:refs/heads/deploy"
deploy/branch/update.sh
deploy/branch/update.sh
git fetch origin deploy
test "$(git rev-parse FETCH_HEAD^)" = "$parent"
tests/deploy-branch.sh FETCH_HEAD
