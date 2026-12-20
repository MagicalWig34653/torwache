#!/bin/sh
# Export only operator files, never a local secrets directory.
set -eu
mkdir "$1"
mkdir "$1/docs"
cp deploy/.gitignore deploy/stack.yml deploy/torwache.toml deploy/set-host.sh deploy/branch/README.md "$1/"
cp docs/deployment.md "$1/docs/"
