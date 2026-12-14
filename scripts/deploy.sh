#!/usr/bin/env bash
# Build the application and publish the build to the gh-pages branch, from
# which GitHub Pages serves it at https://autos.openmobilitydata.ca
#
#   scripts/deploy.sh             build, check, commit the build on gh-pages,
#                                 ask, then push
#   scripts/deploy.sh --dry-run   build and check only: it runs NO git command
#                                 and makes no network call (the build is told
#                                 to stay offline), and leaves the build in
#                                 dist-pub/ to look at
#
# The build published is made on this machine, by this script: no build
# service is involved.
#
# What it does, in order:
#   1. (not in a dry run) refuses to go on if the working tree has changes
#      that are not committed, and notes the source commit;
#   2. builds with `trunk build --release` for a site at the root of its
#      address (public URL "/"), into dist-pub/ (not dist/: a `trunk serve`
#      of the same folder writes to dist/);
#   3. adds to the build the empty file .nojekyll (it tells GitHub Pages to
#      serve the files as they are, without its site builder) and checks the
#      build: the CNAME file holds the site's address; .nojekyll, the icon
#      files and the preview picture of shared links are there, and the page
#      names them; no file is over 50 MB; no file holds a path of the machine
#      that built it;
#   4. prints the build's total size and the size of the first load;
#   5. (not in a dry run) copies the build into a temporary worktree of the
#      gh-pages branch, commits it with a message that names the source
#      commit, asks for confirmation, and pushes.
#
# Plain bash (the version macOS ships is enough).
set -euo pipefail

SITE="autos.openmobilitydata.ca"
DIST="dist-pub"
BRANCH="gh-pages"
REMOTE="origin"
MAX_FILE_MB=50

dry_run=0
case "${1:-}" in
    --dry-run) dry_run=1 ;;
    "") ;;
    *)
        echo "Unknown option: $1 (the only option is --dry-run)" >&2
        exit 2
        ;;
esac

cd "$(dirname "$0")/.."
ROOT="$(pwd -P)"

# cargo and trunk, when the script is started from a shell that has not
# loaded them (rustup's own file, then Homebrew's rustup if it is there)
# shellcheck disable=SC1091
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -d /opt/homebrew/opt/rustup/bin ] && PATH="/opt/homebrew/opt/rustup/bin:$PATH"
for tool in trunk cargo gzip find grep; do
    command -v "$tool" >/dev/null || { echo "Not found: $tool" >&2; exit 1; }
done

# ---- 1. the source commit (a real run only)
source_commit="(dry run: no git command was run)"
if [ "$dry_run" -eq 0 ]; then
    command -v git >/dev/null || { echo "Not found: git" >&2; exit 1; }
    command -v rsync >/dev/null || { echo "Not found: rsync" >&2; exit 1; }
    if [ -n "$(git status --porcelain)" ]; then
        echo "The working tree has changes that are not committed: commit them first," >&2
        echo "so that the build published is the build of a commit." >&2
        exit 1
    fi
    source_commit="$(git rev-parse HEAD)"
    if [ -z "$(git branch -r --contains "$source_commit" 2>/dev/null)" ]; then
        echo "Note: commit $source_commit is on no branch of a remote yet (it has not been pushed)."
    fi
fi

# ---- 2. the build
# The compiler writes the paths of the source files it compiled into the
# program (for its error messages): the home folder, this folder and the
# build folder would be readable in the published file. They are replaced
# here by short names. (The separator is the one cargo asks for in
# CARGO_ENCODED_RUSTFLAGS, so that a path with a space in it stays whole.)
# These flags differ from an ordinary build's, so this build has a folder of
# its own inside the usual build folder and does not disturb it.
target_base="${CARGO_TARGET_DIR:-$ROOT/target}"
export CARGO_TARGET_DIR="$target_base/deploy"
sep="$(printf '\037')"
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=~${sep}--remap-path-prefix=$ROOT=.${sep}--remap-path-prefix=$CARGO_TARGET_DIR=target"

rm -rf "$DIST"
if [ "$dry_run" -eq 1 ]; then
    # Offline, the build tool does not fetch its two helper programs
    # (wasm-bindgen, wasm-opt) and looks for them on the PATH only: the copies
    # it downloaded for an earlier build are put there (its cache folder on
    # macOS, then on Linux).
    for cache in "$HOME/Library/Caches/dev.trunkrs.trunk" "${XDG_CACHE_HOME:-$HOME/.cache}/trunk"; do
        for helper in "$cache"/wasm-bindgen-* "$cache"/wasm-opt-*/bin; do
            if [ -d "$helper" ]; then PATH="$helper:$PATH"; fi
        done
    done
    trunk --skip-version-check build --release --offline --public-url / --dist "$DIST"
else
    trunk build --release --public-url / --dist "$DIST"
fi

# ---- 3. the file for GitHub Pages, and the checks
# tells GitHub Pages to serve the files as they are, without its site builder
: > "$DIST/.nojekyll"
# the build tool's own lock file is not part of the site
rm -f "$DIST/.trunk-lock"

fail=0

if [ ! -f "$DIST/index.html" ]; then
    echo "CHECK FAILED: $DIST/index.html is missing" >&2
    fail=1
fi

if [ ! -f "$DIST/CNAME" ] || [ "$(tr -d '[:space:]' < "$DIST/CNAME")" != "$SITE" ]; then
    echo "CHECK FAILED: $DIST/CNAME is missing or does not hold $SITE" >&2
    fail=1
fi

if [ ! -f "$DIST/.nojekyll" ]; then
    echo "CHECK FAILED: $DIST/.nojekyll is missing" >&2
    fail=1
fi

# the icon of the tab, the icon of a phone's home screen, the picture shown
# with a link to the page on a social network: each is in the build, is not
# empty, and is named by the page
for extra in favicon.svg apple-touch-icon.png preview.png; do
    if [ ! -s "$DIST/$extra" ]; then
        echo "CHECK FAILED: $DIST/$extra is missing or empty" >&2
        fail=1
    elif [ -f "$DIST/index.html" ] && ! grep -q -F "$extra" "$DIST/index.html"; then
        echo "CHECK FAILED: the page does not name $extra" >&2
        fail=1
    fi
done

too_big="$(find "$DIST" -type f -size +"${MAX_FILE_MB}"M)"
if [ -n "$too_big" ]; then
    echo "CHECK FAILED: files over ${MAX_FILE_MB} MB:" >&2
    echo "$too_big" >&2
    fail=1
fi

# a path of the machine that built it: the usual roots of home folders and of
# disks on macOS, then this machine's own home folder and account name
# (the account name only if it is long enough not to turn up by chance)
with_paths="$(grep -r -a -l -E '/(Users|Volumes)/' "$DIST" || true)"
with_home="$(grep -r -a -l -F -e "$HOME" "$DIST" || true)"
account="$(id -un)"
with_account=""
if [ "${#account}" -ge 5 ]; then
    with_account="$(grep -r -a -l -F -e "$account" "$DIST" || true)"
fi
if [ -n "$with_paths$with_home$with_account" ]; then
    echo "CHECK FAILED: a path of this machine, or its account name, is in:" >&2
    printf '%s\n' "$with_paths" "$with_home" "$with_account" | sort -u | sed '/^$/d' >&2
    fail=1
fi

if [ "$fail" -ne 0 ]; then
    echo "Nothing was published." >&2
    exit 1
fi
echo "Checks passed: CNAME holds $SITE; .nojekyll, the icon files and the preview picture are in the build;"
echo "no file over ${MAX_FILE_MB} MB; no path of this machine in the build."

# ---- 4. the sizes
bytes_of() { wc -c < "$1" | tr -d ' '; }
gzip_of() { gzip -9 -c "$1" | wc -c | tr -d ' '; }

total_kb="$(du -sk "$DIST" | cut -f1)"
files="$(find "$DIST" -type f | wc -l | tr -d ' ')"
echo
echo "The build: $files files, $total_kb KB in all."
echo
echo "The first load (the page, its icon, the program, the style sheet, and the four data"
echo "files read before the first picture); 'compressed' is gzip -9 here, the"
echo "host's own compression may differ a little:"
first_raw=0
first_gz=0
for f in "$DIST"/index.html "$DIST"/favicon.svg "$DIST"/*.js "$DIST"/*.wasm "$DIST"/*.css \
         "$DIST"/data/values.json "$DIST"/data/markers.json \
         "$DIST"/data/highways.json "$DIST"/data/outlines.json; do
    [ -f "$f" ] || { echo "CHECK FAILED: a file of the first load is missing: $f" >&2; exit 1; }
    raw="$(bytes_of "$f")"
    gz="$(gzip_of "$f")"
    first_raw=$((first_raw + raw))
    first_gz=$((first_gz + gz))
    printf '  %10s bytes  %9s compressed  %s\n' "$raw" "$gz" "${f#"$DIST"/}"
done
printf '  %10s bytes  %9s compressed  in all\n' "$first_raw" "$first_gz"
echo

if [ "$dry_run" -eq 1 ]; then
    echo "Dry run: stopped here. No git command was run and nothing was published."
    echo "The build is in $DIST/."
    exit 0
fi

# ---- 5. publish to the gh-pages branch, by a temporary worktree
work="$(mktemp -d)"
cleanup() {
    git worktree remove --force "$work" >/dev/null 2>&1 || true
    rm -rf "$work"
}
trap cleanup EXIT

# the branch as the remote has it, if it has it
git fetch "$REMOTE" "$BRANCH" >/dev/null 2>&1 || true
if git show-ref --verify --quiet "refs/remotes/$REMOTE/$BRANCH"; then
    git worktree add -B "$BRANCH" "$work" "$REMOTE/$BRANCH"
elif git show-ref --verify --quiet "refs/heads/$BRANCH"; then
    git worktree add "$work" "$BRANCH"
else
    # the first time: a branch with no history and no file
    git worktree add --detach "$work"
    git -C "$work" checkout --orphan "$BRANCH"
    git -C "$work" rm -r -f --quiet . >/dev/null 2>&1 || true
fi

# the branch holds the build and nothing else (the worktree's own .git entry is kept)
# (.nojekyll is in the build: it is copied with the rest)
rsync -a --delete --exclude='/.git' "$DIST"/ "$work"/

git -C "$work" add -A
if git -C "$work" diff --cached --quiet; then
    echo "The build is identical to what the $BRANCH branch already holds: nothing to publish."
    exit 0
fi
git -C "$work" commit --quiet -m "Publish the build of source commit $source_commit"
echo "Committed on the local $BRANCH branch:"
git -C "$work" log -1 --stat --format='%h %s' | tail -n 15
echo

answer=""
printf 'Push the %s branch to %s (this publishes the site at https://%s)? Type yes: ' "$BRANCH" "$REMOTE" "$SITE"
read -r answer || true
if [ "$answer" = "yes" ]; then
    git -C "$work" push "$REMOTE" "$BRANCH"
    echo "Pushed. Source commit: $source_commit"
else
    echo "Not pushed. The commit stays on the local $BRANCH branch; nothing was published."
fi
