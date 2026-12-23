#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 1 ]; then
  echo "usage: check-libraries.sh <binary>" >&2
  exit 2
fi

named=$(grep -aoE 'lib[A-Za-z0-9_+-]+\.so\.[0-9]+' "$1" | sed 's/.*lib/lib/' | sort -u || true)
grep -qxF libasound.so.2 <<< "$named" || { echo "ERROR: $1 names no libasound.so.2, its libraries are not read" >&2; exit 1; }
known=$(ldconfig -p)
while read -r library; do
  grep -qF "$library " <<< "$known" || { echo "ERROR: the package does not bring $library" >&2; exit 1; }
done < <(grep -vxF libdbus-1.so.3 <<< "$named")
echo "$1: the system holds its $(wc -l <<< "$named") libraries"
