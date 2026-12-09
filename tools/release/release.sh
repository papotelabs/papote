#!/usr/bin/env bash
# A production release in one command (tools/release/README.md, "A release in one command"):
# build, publish, upload and status --remote, one after another.
#
#   tools/release/release.sh                 the version in Cargo.toml, notes from
#                                            $LOCALAPPDATA/papote-release/notes-<version>.md
#   tools/release/release.sh --server-setup  then update the server's timestamp job
#                                            (needed after crates/papote-artifacts changes)
#   tools/release/release.sh --skip-build    publish and upload an installer already built
#
# It asks for the update key's password once, hidden. The password stays in this script's own
# environment for the build only. It is never written or printed, and it is cleared right after.
set -euo pipefail
# rust-toolchain.toml pins the Rust the release is built with: an inherited override would replace it.
unset RUSTUP_TOOLCHAIN
cd "$(dirname "$0")/../.."

server_setup=0
skip_build=0
for arg in "$@"; do
  case "$arg" in
    --server-setup) server_setup=1 ;;
    --skip-build) skip_build=1 ;;
    *) echo "Unknown option: $arg" >&2; exit 2 ;;
  esac
done

version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
release_dir="${PAPOTE_RELEASE_DIR:-$LOCALAPPDATA/papote-release}"
notes="$release_dir/notes-$version.md"
step() { printf '\n\033[1m== %s ==\033[0m\n' "$*"; }

[ -n "$version" ] || { echo "No version under [workspace.package] in Cargo.toml." >&2; exit 1; }
[ -f "$notes" ] || { echo "No release notes at $notes: write them first." >&2; exit 1; }
if [ -n "$(git status --porcelain --untracked-files=all)" ]; then
  echo "The checkout has uncommitted changes or untracked files: commit or remove them first, so the release is a commit." >&2
  git status --short >&2; exit 1
fi

echo "Releasing Papote $version (stable), notes: $notes"
read -rp "Go on? [y/N] " ok
[ "$ok" = y ] || [ "$ok" = Y ] || { echo "Stopped."; exit 1; }

if [ "$skip_build" = 0 ]; then
  read -rsp 'Update key password: ' TAURI_SIGNING_PRIVATE_KEY_PASSWORD; echo
  export TAURI_SIGNING_PRIVATE_KEY_PASSWORD
  step "build (15 to 30 minutes)"
  node tools/release/release.mjs build
  unset TAURI_SIGNING_PRIVATE_KEY_PASSWORD
fi

step "publish"
node tools/release/release.mjs publish --notes-file "$notes"
step "upload"
node tools/release/release.mjs upload
step "status --remote"
node tools/release/release.mjs status --remote

if [ "$server_setup" = 1 ]; then
  step "server-setup"
  node tools/release/release.mjs server-setup
fi

step "Papote $version is published"
