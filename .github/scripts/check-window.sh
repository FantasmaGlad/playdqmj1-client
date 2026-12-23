#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 2 ]; then
  echo "usage: check-window.sh <client> <directory of the screen>" >&2
  exit 2
fi

client=$1
screen=$2
home=$(mktemp -d)
: > "$home/output"
code=0

fail() {
  echo "ERROR: $client: $1: $(cat "$home/output")" >&2
  exit 1
}

# shellcheck disable=SC2016
timeout 60 bash -c 'until [ -e "$0/ready" ]; do sleep 0.1; done' "$screen" || fail "the screen is not ready after 60 seconds"
HOME="$home" timeout 60 "$client" > "$home/output" 2>&1 || code=$?
[ "$code" -eq 0 ] || fail "the window ends with code $code"
[ -e "$screen/window" ] || fail "the screen has seen no window"
echo "$client: its window opens and closes"
