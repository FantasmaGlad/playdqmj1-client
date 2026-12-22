#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 4 ]; then
  echo "usage: build-release.sh <checkout> <target directory> <target> <output directory>" >&2
  exit 2
fi

mkdir -p "$2" "$4"
checkout=$(realpath "$1")
target_directory=$(realpath "$2")
target=$3
out=$(realpath "$4")
scripts="$checkout/.github/scripts"
version=$("$scripts/client-version.sh" "$checkout")
suffix=

changes=$(git -C "$checkout" status --porcelain --untracked-files=all)
if [ -n "$changes" ]; then
  echo "ERROR: $checkout differs from its commit, a release is built from a commit only:" >&2
  echo "$changes" >&2
  exit 1
fi

case "$target" in
  linux-*) triple="${target#linux-}-unknown-linux-gnu" ;;
  windows-*) triple="${target#windows-}-pc-windows-msvc" suffix=.exe ;;
  macos-*) triple="${target#macos-}-apple-darwin" ;;
  materials)
    "$scripts/client-sbom.sh" "$checkout" "$out"
    exit
    ;;
  *) echo "ERROR: unknown target $target" >&2 && exit 1 ;;
esac

binary="$target_directory/$triple/release/playdqmj1$suffix"
"$scripts/build-client.sh" "$checkout" "$target_directory" "$triple"
"$scripts/check-binary.sh" "$binary" "$target" "$version" "$(git -C "$checkout" rev-parse HEAD)" \
  "$checkout" "$target_directory" "${CARGO_HOME:-$HOME/.cargo}"
licenses=$(mktemp -d)
trap 'rm -rf "$licenses"' EXIT
"$scripts/licenses.sh" "$checkout" "$triple" "$licenses"
"$scripts/package-${target%%-*}.sh" "$checkout" "$binary" "$target" "$licenses" "$out"
