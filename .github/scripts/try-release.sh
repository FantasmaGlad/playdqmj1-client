#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 4 ]; then
  echo "usage: try-release.sh <directory> <target> <version> <revision>" >&2
  exit 2
fi

scripts=$(dirname "$(realpath "$0")")
directory=$1
target=$2
shift 2

sum=(sha256sum)
if command -v shasum > /dev/null; then
  sum=(shasum --algorithm 256)
fi

(cd "$directory" && "${sum[@]}" --check --status SHA256SUMS) \
  || { echo "ERROR: the files changed after verification" >&2; exit 1; }
case "$target" in
  linux-*) "$scripts/try-linux.sh" "$directory" "$@" ;;
  windows-*) "$scripts/try-windows.sh" "$directory/playdqmj1-$target-setup.exe" "$@" ;;
  macos-*) "$scripts/try-macos.sh" "$directory/playdqmj1-$target.dmg" "$@" ;;
  *) echo "ERROR: unknown target $target" >&2 && exit 1 ;;
esac
