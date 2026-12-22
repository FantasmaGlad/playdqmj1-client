#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 1 ]; then
  echo "usage: install-nsis.sh <directory>" >&2
  exit 2
fi

digest=ba63dffc4410ee89193e1cb5a41989991bd77c61068da17e3156d136b7b0b3d8
download=$(mktemp)
trap 'rm -f "$download"' EXIT
curl --fail --silent --show-error --location --proto '=https' --retry 5 \
  https://downloads.sourceforge.net/project/nsis/NSIS%203/3.13/nsis-3.13.zip -o "$download"
printf '%s  %s\n' "$digest" "$download" | sha256sum --check --quiet -
mkdir -p "$1"
if command -v cygpath > /dev/null; then
  "$(cygpath "$SYSTEMROOT")/System32/tar.exe" -xf "$(cygpath --windows "$download")" -C "$(cygpath --windows "$1")"
else
  unzip -q "$download" -d "$1"
fi
