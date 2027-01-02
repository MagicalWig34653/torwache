#!/bin/sh
# Fetches the operating files for update.sh: branch deploy only, depth 1, without losing local work. Sourced.

INCOMING=refs/torwache/incoming

g() { git -C "$ROOT" -c core.fileMode=true "$@"; }

is_operating_checkout() {
    command -v git >/dev/null 2>&1 || return 1
    [ "$(g rev-parse --show-toplevel 2>/dev/null)" = "$(cd "$ROOT" && pwd -P)" ] || return 1
    [ "$(g symbolic-ref -q --short HEAD)" = deploy ]
}

# What of the operator's own lives in this git folder. Prints nothing if it holds published states only.
own_work() {
    if g rev-parse -q --verify refs/stash >/dev/null; then
        printf 'Stash: %s\n' "$(g stash list | head -n 3 | tr '\n' ' ')"
    fi
    if [ "$(g worktree list | wc -l)" -gt 1 ]; then
        printf 'Worktree: %s\n' "$(g worktree list | sed 1d | tr '\n' ' ')"
    fi
    if [ "$(g remote | tr '\n' ' ')" != "origin " ]; then
        printf 'weitere Remotes: %s\n' "$(g remote | tr '\n' ' ')"
    fi
    if ! g rev-parse -q --verify refs/stash >/dev/null; then own_commits | sed 's/^/eigener Commit: /'; fi
}
own_commits() {
    g log --format='%h %s' --all --reflog --not --remotes --glob="refs/torwache/*" 2>/dev/null | head -n 5
}

# Commits on the checked-out branch that the remote does not have.
branch_commits() {
    if g merge-base --is-ancestor HEAD refs/remotes/origin/deploy 2>/dev/null ||
        g merge-base --is-ancestor HEAD "$INCOMING" 2>/dev/null; then
        return 0
    fi
    # a shallow fetch cuts the connection between states: load the history of deploy alone and look again
    g fetch -q --depth 2147483647 --no-tags "$(g remote get-url origin)" "+refs/heads/deploy:$INCOMING" || return 1
    g merge-base --is-ancestor HEAD "$INCOMING" 2>/dev/null ||
        g log --format='%h %s' HEAD --not "$INCOMING" refs/remotes/origin/deploy | head -n 5
}

refresh_files() {
    if ! is_operating_checkout; then
        note "Kein Betriebs-Checkout (Branch deploy): Betriebsdateien bleiben, wie sie sind."
        return 0
    fi
    step "Betriebsdateien holen (Branch deploy)"
    # a file that was only rewritten must not count as changed later on
    g update-index -q --refresh >/dev/null || true
    url=$(g remote get-url origin) || fail "Kein Remote origin"
    OWN=$(own_work)
    depth=--depth=1
    [ -z "$OWN" ] || depth=--no-tags # never cut history that holds something of the operator
    # a dry run must not cut a full clone: the next run would take the cut-off commits for the operator's own
    if [ "$DRY" = 1 ] && [ "$(g rev-parse --is-shallow-repository)" = false ]; then depth=--no-tags; fi
    g fetch -q "$depth" --no-tags "$url" "+refs/heads/deploy:$INCOMING" ||
        fail "GitHub nicht erreichbar ($url). Nichts geändert. Netz prüfen und erneut ausführen; --redeploy und --rollback gehen ohne GitHub."

    mine=$(branch_commits) || fail "GitHub nicht erreichbar. Nichts geändert."
    if [ -n "$mine" ]; then
        printf '%s\n' "$mine" | sed 's/^/    /'
        fail "Im Branch deploy liegen eigene Commits (oben). Nichts geändert: erst anderswo sichern, dann git reset --keep origin/deploy."
    fi
    if [ "$(g rev-parse HEAD)" = "$(g rev-parse "$INCOMING")" ]; then
        note "Betriebsdateien sind aktuell."
    else
        apply_files
    fi
    shrink_checkout
}

blob_of() { g rev-parse -q --verify "$1:$2" 2>/dev/null || true; }          # REV PATH
blob_here() { if [ -f "$ROOT/$1" ]; then g hash-object "$ROOT/$1"; fi; } # PATH

apply_files() {
    work=$(mktemp -d)
    : >"$work/taken"
    : >"$work/merged"
    : >"$work/conflicts"
    g diff --name-only --no-renames HEAD "$INCOMING" >"$work/changed"
    note "Neu bei den Betriebsdateien:"
    g diff --stat=70 HEAD "$INCOMING" | sed 's/^/      /'
    while IFS= read -r file; do
        base=$(blob_of HEAD "$file")
        new=$(blob_of "$INCOMING" "$file")
        here=$(blob_here "$file")
        index=$(g ls-files -s -- "$file" | cut -d ' ' -f 2)
        if [ -n "$index" ] && [ "$index" != "$base" ] && [ "$index" != "$here" ] && [ "$index" != "$new" ]; then
            echo "$file (vorgemerkte Änderung)" >>"$work/conflicts"
        elif [ "$here" = "$base" ]; then
            continue
        elif [ "$here" = "$new" ]; then
            [ -z "$here" ] || echo "$file" >>"$work/taken" # deleted on both sides: nothing to set aside
        elif [ -z "$base" ] || [ -z "$here" ] || [ -z "$new" ]; then
            echo "$file" >>"$work/conflicts"
        else
            mkdir -p "$work/result/$(dirname "$file")"
            g cat-file blob "$base" >"$work/base"
            g cat-file blob "$new" >"$work/new"
            if git merge-file -p "$ROOT/$file" "$work/base" "$work/new" >"$work/result/$file" 2>/dev/null; then
                echo "$file" >>"$work/merged"
            else
                echo "$file" >>"$work/conflicts"
            fi
        fi
    done <"$work/changed"

    if [ -s "$work/conflicts" ]; then
        say "Hier und im neuen Stand geändert, das passt nicht zusammen:"
        sed 's/^/    /' "$work/conflicts"
        rm -rf "$work"
        fail "Nichts geändert. Eigene Änderung ansehen (git diff), anderswo sichern, Datei zurücksetzen (git checkout -- <Datei>), erneut ausführen."
    fi
    [ ! -s "$work/taken" ] || note "Schon wie im neuen Stand: $(tr '\n' ' ' <"$work/taken")"
    [ ! -s "$work/merged" ] || note "Eigene Änderungen bleiben und werden mit dem neuen Stand verbunden: $(tr '\n' ' ' <"$work/merged")"
    if [ "$DRY" = 1 ]; then
        would "diese Betriebsdateien übernehmen"
        rm -rf "$work"
        return 0
    fi

    # set the touched files aside, so that nothing of them can get lost
    cat "$work/taken" "$work/merged" >"$work/touched"
    if [ -s "$work/touched" ]; then
        keep="$ROOT/backups/local-changes-$(date +%Y%m%d-%H%M%S)"
        (
            umask 077
            mkdir -p "$keep"
        )
        while IFS= read -r file; do
            mkdir -p "$keep/$(dirname "$file")"
            cp "$ROOT/$file" "$keep/$file"
            if [ -n "$(blob_of HEAD "$file")" ]; then g checkout -q HEAD -- "$file"; else rm "$ROOT/$file"; fi
        done <"$work/touched"
    fi
    if ! g reset -q --keep "$INCOMING"; then
        while IFS= read -r file; do cp "$keep/$file" "$ROOT/$file"; done <"$work/touched"
        rm -rf "$work"
        fail "Betriebsdateien nicht übernommen (git status in $ROOT). Nichts verloren."
    fi
    while IFS= read -r file; do
        cat "$work/result/$file" >"$ROOT/$file" # keeps the file mode
    done <"$work/merged"
    g update-ref refs/remotes/origin/deploy "$INCOMING"
    rm -rf "$work"
    note "Betriebsdateien übernommen."
}

git_kib() { du -sk "$(g rev-parse --absolute-git-dir)" | cut -f 1; }
readable_kib() {
    if [ "$1" -ge 1024 ]; then echo "$(($1 / 1024)) MB"; else echo "$1 KB"; fi
}

# The server keeps the current operating files only: no other branches, tags or history.
shrink_checkout() {
    if [ -n "$OWN" ]; then
        note "Git-Ordner nicht verkleinert, weil er Eigenes enthält:"
        printf '%s\n' "$OWN" | sed 's/^/      /'
        return 0
    fi
    others=$(g for-each-ref --format='%(refname)' | grep -v -x -e refs/heads/deploy -e refs/remotes/origin/deploy -e "$INCOMING" -e refs/remotes/origin/HEAD || true)
    if [ -z "$others" ] && [ "$(g rev-list --count HEAD)" = 1 ]; then
        # already small; forget the previous state, or the next run would take it for the operator's own
        [ "$DRY" = 1 ] || { g update-ref -d "$INCOMING" && g reflog expire --expire=now --all; } 2>/dev/null || true
        return 0
    fi
    if [ "$DRY" = 1 ]; then would "Git-Ordner verkleinern ($(readable_kib "$(git_kib)"))"; return 0; fi
    before=$(git_kib)
    g config --replace-all remote.origin.fetch +refs/heads/deploy:refs/remotes/origin/deploy
    g config remote.origin.tagOpt --no-tags
    g update-ref refs/remotes/origin/deploy HEAD
    g symbolic-ref -d refs/remotes/origin/HEAD 2>/dev/null || true
    g for-each-ref --format='%(refname)' | while IFS= read -r ref; do
        case "$ref" in
            refs/heads/deploy | refs/remotes/origin/deploy) ;;
            *) g update-ref -d "$ref" ;;
        esac
    done
    gitdir=$(g rev-parse --absolute-git-dir)
    rm -f "$gitdir/FETCH_HEAD" "$gitdir/ORIG_HEAD" "$gitdir/packed-refs.lock"
    g rev-parse HEAD >"$gitdir/shallow"
    g reflog expire --expire=now --all
    g gc -q --prune=now
    note "Git-Ordner: $(readable_kib "$before") -> $(readable_kib "$(git_kib)") (nur noch der aktuelle Stand von deploy)"
}
