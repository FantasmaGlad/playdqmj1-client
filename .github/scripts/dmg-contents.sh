#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 1 ]; then
  echo "usage: dmg-contents.sh <disk image>" >&2
  exit 2
fi

point=$(mktemp -d)
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$point" "$1"
trap 'hdiutil detach -quiet "$point"; rmdir "$point"' EXIT

(cd "$point" && find . -path './.*' -prune -o -print | LC_ALL=C sort | while IFS= read -r entry; do
  if [ -L "$entry" ]; then
    echo "$(stat -f %Sp "$entry") $entry -> $(readlink "$entry")"
  elif [ -f "$entry" ]; then
    echo "$(stat -f %Sp "$entry") $entry $(shasum -a 256 < "$entry")"
  else
    echo "$(stat -f %Sp "$entry") $entry"
  fi
done)
