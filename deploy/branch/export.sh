#!/bin/sh
# Export only operator files, never a local secrets directory.
set -eu
mkdir "$1"
mkdir "$1/docs"
cp -p deploy/.gitignore deploy/stack.yml deploy/torwache.toml deploy/*.sh deploy/branch/README.md "$1/"
cp docs/deployment.md docs/BETRIEB.md "$1/docs/"
# Swarm as in every server project (Todolino template): deploy/swarm, scripts, .env.example
mkdir "$1/deploy" "$1/deploy/swarm" "$1/scripts"
cp -p deploy/swarm/* "$1/deploy/swarm/"
cp -p scripts/swarm-deploy.sh "$1/scripts/"
cp -p .env.example "$1/"
