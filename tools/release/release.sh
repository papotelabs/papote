#!/usr/bin/env bash
# A production release in one command (tools/release/RELEASING.md): from the prepared, pushed
# commit to the release live on GitHub Releases and GitHub Pages, then read back.
#
#   tools/release/release.sh                   build, publish, github, pages (+ status --remote), verify
#   tools/release/release.sh --from <step>     start at a step (after fixing what stopped a run)
#   tools/release/release.sh --only <step>     run one step
#   tools/release/release.sh --skip-build      the same as --from publish
#
# The channel comes from the version in Cargo.toml, which is printed: x.y.z-beta.N (0.2.0-beta.1)
# is a beta, built from `dev` (HEAD must be on origin/dev); x.y.z (0.2.0) is stable, built from
# `main` (HEAD must be on origin/main: merge dev into main by a pull request first). Any other
# version is refused. Stable, the main channel every install follows, needs a y on its own
# question. A beta is published on updater/beta/latest.json (only installs following beta are
# offered it, stable installs are not) and is a GitHub pre-release, never the latest release, so
# papotelabs.com/download does not offer it. A resumed run (--from, --only) derives the same channel.
#
# Steps: build, publish, github, pages, verify. Each can be run again. github comes before pages:
# the installer must be on GitHub Releases before the feed that names it goes live.
#
# Run by the person in Git Bash, never by an agent. It asks for the update key's password (build)
# and the GitHub token (github), each hidden, once. Each stays in this script's own environment for
# its step only, is never written or printed, and is cleared right after.
#
# Defaults: PAPOTE_RELEASE_KEYS=C:/projects/keys/release, PAPOTE_RELEASE_PAGES=C:/projects/papotelabs-releases
# (the clone of papotelabs/releases). A Git Bash path (/c/...) in a path variable is turned into a
# Windows one (C:/...), which Node can read.
set -euo pipefail
# rust-toolchain.toml pins the Rust the release is built with: an inherited override would replace it.
unset RUSTUP_TOOLCHAIN
trap 'unset TAURI_SIGNING_PRIVATE_KEY_PASSWORD PAPOTE_GITHUB_TOKEN GITHUB_TOKEN' EXIT
cd "$(dirname "$0")/../.."

STEPS="build publish github pages verify"
REPO_PAGE="https://github.com/papotelabs/papote/releases"
die() { echo "release.sh: $*" >&2; exit 1; }
step() { printf '\n\033[1m== %s ==\033[0m\n' "$*"; }
is_step() { case " $STEPS " in *" $1 "*) return 0 ;; *) return 1 ;; esac; }

from=build
only=
while [ $# -gt 0 ]; do
  case "$1" in
    --from) [ $# -ge 2 ] || die "--from needs a step ($STEPS)"; from=$2; shift ;;
    --from=*) from=${1#--from=} ;;
    --only) [ $# -ge 2 ] || die "--only needs a step ($STEPS)"; only=$2; shift ;;
    --only=*) only=${1#--only=} ;;
    --skip-build) from=publish ;;
    -h|--help) sed -n '2,${/^#/!q;p}' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "Unknown option: $1" >&2; exit 2 ;;
  esac
  shift
done
is_step "$from" || die "--from $from: one of $STEPS"
[ -z "$only" ] || is_step "$only" || die "--only $only: one of $STEPS"

# The steps to run, in order.
selected=
started=0
for s in $STEPS; do
  [ "$s" = "$from" ] && started=1
  if [ -n "$only" ]; then [ "$s" = "$only" ] && selected="$selected $s"
  elif [ "$started" = 1 ]; then selected="$selected $s"; fi
done
runs() { case " $selected " in *" $1 "*) return 0 ;; *) return 1 ;; esac; }

# A path Node on Windows can read: Git Bash converts paths in arguments, not in variables.
winpath() { case "$1" in /*) cygpath -m "$1" ;; *) printf '%s' "$1" ;; esac; }
for v in PAPOTE_RELEASE_DIR TAURI_SIGNING_PRIVATE_KEY PAPOTE_UPDATE_PUBKEY \
  PAPOTE_TUF_ROOT_KEY PAPOTE_TUF_TARGETS_KEY PAPOTE_TUF_SNAPSHOT_KEY PAPOTE_TUF_TIMESTAMP_KEY; do
  if [ -n "${!v:-}" ]; then export "$v=$(winpath "${!v}")"; fi
done
PAPOTE_RELEASE_KEYS=$(winpath "${PAPOTE_RELEASE_KEYS:-C:/projects/keys/release}")
PAPOTE_RELEASE_PAGES=$(winpath "${PAPOTE_RELEASE_PAGES:-C:/projects/papotelabs-releases}")
export PAPOTE_RELEASE_KEYS PAPOTE_RELEASE_PAGES

# cargo off PATH (a shell rustup never added it to): rustup's own folder, $CARGO_HOME/bin, else
# ~/.cargo/bin, goes first on PATH for every step. An absolute folder only.
if ! command -v cargo >/dev/null 2>&1; then
  cargo_bin="${CARGO_HOME:-$HOME/.cargo}/bin"
  case "$cargo_bin" in [A-Za-z]:*) cargo_bin=$(cygpath -u "$cargo_bin") ;; esac
  case "$cargo_bin" in
    /*) if [ -x "$cargo_bin/cargo" ] || [ -x "$cargo_bin/cargo.exe" ]; then
          export PATH="$cargo_bin:$PATH"
          echo "cargo is not on PATH: using $cargo_bin"
        fi ;;
  esac
fi

version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml | tr -d '\r')
release_dir=$(winpath "${PAPOTE_RELEASE_DIR:-$LOCALAPPDATA/papote-release}")
notes="$release_dir/notes-$version.md"

# ---- Checks, before anything starts ----
[ -n "$version" ] || die "no version under [workspace.package] in Cargo.toml"
# The channel and the branch it is released from, both from the version: nothing is asked.
if [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+-beta\.[1-9][0-9]*$ ]]; then
  channel=beta; branch=dev
elif [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  channel=stable; branch=main
else
  die "Cargo.toml's version $version is neither x.y.z (stable) nor x.y.z-beta.N (beta)"
fi
echo "Papote $version is on the $channel channel (released from $branch)"
if runs build; then
  command -v cargo >/dev/null 2>&1 || die "cargo is not on PATH, nor in \$CARGO_HOME/bin or ~/.cargo/bin: install Rust with rustup, or add cargo's folder to PATH"
fi
if runs publish; then [ -f "$notes" ] || die "no release notes at $notes: write them first (RELEASING.md, step 0)"; fi
if [ -n "$(git status --porcelain --untracked-files=all)" ]; then
  git status --short | head -20 >&2
  dirty_count=$(git status --porcelain --untracked-files=all | wc -l)
  die "the checkout has $dirty_count uncommitted changes or untracked files: commit or remove them first, so the release is a commit. If they are another conversation's work, have it committed there or wait for it; never stash or discard work that is not yours"
fi
if runs build || runs github; then
  git fetch -q origin "$branch" || die "git fetch origin $branch failed: is the network up?"
  if ! git merge-base --is-ancestor HEAD "origin/$branch"; then
    if [ "$channel" = stable ]; then
      die "HEAD ($(git rev-parse --short HEAD)) is not on origin/main: a stable release is built from main. Merge dev into main by a pull request, then git checkout main and git pull"
    fi
    die "HEAD ($(git rev-parse --short HEAD)) is not on origin/dev: a beta is built from dev. git checkout dev and git push origin dev first"
  fi
fi
if runs build || runs publish; then
  [ -d "$PAPOTE_RELEASE_KEYS" ] || die "no keys' folder at $PAPOTE_RELEASE_KEYS: set PAPOTE_RELEASE_KEYS (a Windows path, C:/...)"
  for f in papote-update.key papote-update.key.pub tuf-root.der tuf-targets.der tuf-snapshot.der tuf-timestamp.der; do
    [ -f "$PAPOTE_RELEASE_KEYS/$f" ] || die "$PAPOTE_RELEASE_KEYS has no $f"
  done
fi
if runs publish || runs pages; then
  pages_setup="make it once (tools/release/README.md, The Pages repository), or set PAPOTE_RELEASE_PAGES"
  [ -d "$PAPOTE_RELEASE_PAGES/.git" ] || die "no clone of papotelabs/releases at $PAPOTE_RELEASE_PAGES: $pages_setup"
  [ -z "$(git -C "$PAPOTE_RELEASE_PAGES" status --porcelain --untracked-files=all)" ] \
    || die "$PAPOTE_RELEASE_PAGES has uncommitted changes: only the release script writes there. Look at them, then remove them"
  git -C "$PAPOTE_RELEASE_PAGES" ls-remote -q --exit-code origin main >/dev/null \
    || die "git ls-remote origin main failed in $PAPOTE_RELEASE_PAGES: reaching papotelabs/releases must work without a question ($pages_setup)"
fi

# Stable needs its own y.
if [ "$channel" = stable ]; then
  read -rp "Release Papote $version on stable, the main channel every installed Papote follows? [y/N] " ok
  [ "$ok" = y ] || [ "$ok" = Y ] || { echo "Stopped: nothing released on stable."; exit 1; }
fi

echo "Releasing Papote $version ($channel) from $(git rev-parse --short HEAD)"
echo "  steps:$selected"
echo "  notes: $notes"
echo "  keys:  $PAPOTE_RELEASE_KEYS    Pages clone: $PAPOTE_RELEASE_PAGES    release folder: $release_dir"
read -rp "Go on? [y/N] " ok
[ "$ok" = y ] || [ "$ok" = Y ] || { echo "Stopped."; exit 1; }

r() { node tools/release/release.mjs "$@"; }
# Tells how to resume when a step fails.
current=
trap 'code=$?; unset TAURI_SIGNING_PRIVATE_KEY_PASSWORD PAPOTE_GITHUB_TOKEN GITHUB_TOKEN; if [ $code -ne 0 ] && [ -n "$current" ]; then echo; echo "Stopped at $current. Fix the cause, then: tools/release/release.sh --from $current" >&2; fi' EXIT

if runs build; then
  current=build
  read -rsp 'Update key password: ' TAURI_SIGNING_PRIVATE_KEY_PASSWORD; echo
  export TAURI_SIGNING_PRIVATE_KEY_PASSWORD
  step "build (15 to 30 minutes)"
  r build
  unset TAURI_SIGNING_PRIVATE_KEY_PASSWORD
fi

if runs publish; then
  current=publish
  step "publish"
  r publish --channel "$channel" --notes-file "$notes"
fi

if runs github; then
  current=github
  step "github"
  echo "A fine-grained token: owner papotelabs, repository papotelabs/papote only, Contents: read and write."
  read -rsp 'GitHub token: ' PAPOTE_GITHUB_TOKEN; echo
  [ -n "$PAPOTE_GITHUB_TOKEN" ] || die "no token given"
  export PAPOTE_GITHUB_TOKEN
  # --version: without it github takes the newest published release, a beta above a stable patch.
  r github --version "$version" --channel "$channel" --draft
  echo
  echo "Check the draft on $REPO_PAGE: its title, notes and three assets (installer, .sig, SHA256SUMS)."
  if [ "$channel" = beta ]; then publish_what="a pre-release, not the latest"; else publish_what="made the latest release"; fi
  read -rp "Publish it (tag v$version, $publish_what)? [y/N] " ok
  if [ "$ok" != y ] && [ "$ok" != Y ]; then
    unset PAPOTE_GITHUB_TOKEN
    die "the draft stays a draft. To publish it later: tools/release/release.sh --from github"
  fi
  r github --version "$version" --channel "$channel"
  unset PAPOTE_GITHUB_TOKEN
fi

if runs pages; then
  current=pages
  if [ "$channel" = beta ]; then who="every installed Papote that follows beta is"; else who="every installed Papote is"; fi
  step "pages: from here, $who offered $version"
  r pages
  step "status --remote"
  r status --remote
fi

if runs verify; then
  current=verify
  step "verify"
  r verify --channel "$channel"
fi
current=

step "Papote $version ($channel): done ($selected )"
if [ "$channel" = beta ]; then
  cat <<EOF
Live: https://papotelabs.github.io/releases/updater/beta/latest.json and
$REPO_PAGE/tag/v$version (a pre-release, not the latest: papotelabs.com/download/ does not offer it).
Left to check by hand: an installed earlier Papote that follows beta updates itself
(Settings > General > Check now, or wait for its own check), and the new version starts.
EOF
else
  cat <<EOF
Live: https://papotelabs.github.io/releases/updater/stable/latest.json and
$REPO_PAGE/tag/v$version (papotelabs.com/download/ takes GitHub's latest release).
Left to check by hand: an installed earlier Papote updates itself
(Settings > General > Check now, or wait for its own check), and the new version starts.
EOF
fi
