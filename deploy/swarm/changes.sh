#!/usr/bin/env bash
# What is new: the CHANGELOG.md inside the image (docs/entscheidungen.md, 22.12.). Source this file.
# print_changes NEW_IMAGE CURRENT_IMAGE prints the entries the running image does not know yet (lib.sh in the root
# folder has the one implementation, shared with the Compose path; a subshell keeps its helpers apart).
print_changes() {
  # shellcheck source=deploy/lib.sh
  ( ROOT="$REPO_ROOT"; . "$ROOT/lib.sh"; whats_new "$1" "$2" )
}
