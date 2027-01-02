#!/usr/bin/env bash
# Runs test scripts at the same time; every line of the output names its script. Fails if one of them fails.
# Usage: tests/side-by-side.sh SCRIPT...
set -euo pipefail
named() { "$1" 2>&1 | sed -u "s|^|[$(basename "$1" .sh)] |"; }
pids=()
for script in "$@"; do
    named "$script" &
    pids+=("$!")
done
failed=0
for pid in "${pids[@]}"; do wait "$pid" || failed=1; done
exit "$failed"
