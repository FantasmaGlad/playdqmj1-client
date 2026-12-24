#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 1 ]; then
  echo "usage: game-state.sh <README>" >&2
  exit 2
fi

state=$(tr -d '\r' < "$1" | sed '/play\.dqmj1\.wiki/,$d' | sed -n '/<br>$/,/^<\/p>$/{/^<\/p>$/!p}' | sed -e 's/^ *//' -e 's/<br>$//')
if [ "$(grep -c . <<< "$state")" -ne 3 ]; then
  echo "ERROR: $1 does not give the state of the game in three lines before its first link to the viewer" >&2
  exit 1
fi
echo "$state"
