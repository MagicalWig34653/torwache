#!/bin/sh
# Build the next deploy commit without touching either checkout.
set -eu
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
deploy/branch/export.sh "$dir/export"
git fetch origin refs/heads/deploy
parent=$(git rev-parse FETCH_HEAD)
tree=$(
    export GIT_INDEX_FILE="$dir/index"
    git --work-tree="$dir/export" add -f -A -- .
    git write-tree
)
if [ "$tree" = "$(git rev-parse "$parent^{tree}")" ]; then
    echo "Deployment files unchanged"
    exit 0
fi
next=$(git commit-tree "$tree" -p "$parent" -m "Update deployment files from $(git rev-parse HEAD)")
tests/deploy-branch.sh "$next"
git push origin "$next:refs/heads/deploy"
