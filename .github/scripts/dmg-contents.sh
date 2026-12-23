#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 1 ]; then
  echo "usage: dmg-contents.sh <disk image>" >&2
  exit 2
fi

image=$1
attempts=5
step="mounted"
point=$(mktemp -d)

detach() {
  local attempt
  for ((attempt = 1; attempt <= attempts; attempt++)); do
    if hdiutil detach -quiet "$point"; then
      return 0
    fi
    echo "hdiutil detach failed, attempt $attempt of $attempts" >&2
    [ "$attempt" -eq "$attempts" ] || sleep $((attempt * 2))
  done
  return 1
}

leave() {
  local code=$?
  if [ "$code" -ne 0 ]; then
    echo "ERROR: $image cannot be $step" >&2
  fi
  if [ "$step" != mounted ] && ! detach; then
    echo "ERROR: $image stays mounted on $point" >&2
    exit 3
  fi
  rmdir "$point"
  exit "$code"
}

describe() {
  local entry=$1 mode detail=
  mode=$(stat -f %Sp "$entry")
  if [ -L "$entry" ]; then
    detail=$(readlink "$entry")
    detail=" -> $detail"
  elif [ -f "$entry" ]; then
    detail=$(shasum -a 256 < "$entry")
    detail=" $detail"
  fi
  echo "$mode $entry$detail"
}

trap leave EXIT
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$point" "$image"
step="read"
(cd "$point" && find . -path './.*' -prune -o -print | LC_ALL=C sort | while IFS= read -r entry; do
  describe "$entry"
done)
