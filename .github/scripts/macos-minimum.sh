#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 1 ]; then
  echo "usage: macos-minimum.sh <checkout>" >&2
  exit 2
fi

plist="$1/packaging/macos/Info.plist"
minimum=$(sed -n '/<key>LSMinimumSystemVersion<\/key>/{n;s/^ *<string>\([0-9.]*\)<\/string>$/\1/p;}' "$plist")
[ -n "$minimum" ] || { echo "ERROR: $plist declares no LSMinimumSystemVersion" >&2; exit 1; }
echo "$minimum"
