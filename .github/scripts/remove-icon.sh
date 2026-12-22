#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 1 ]; then
  echo "usage: remove-icon.sh <NSIS installer>" >&2
  exit 2
fi

installer=$1
readonly GROUP_ICON=14 UNCHECKED=512

fail() {
  echo "ERROR: $installer: $1" >&2
  exit 1
}

number() {
  od -An -v -t "u$2" -j "$1" -N "$2" "$installer" | tr -d ' \r\n'
}

checksum() {
  tail -c "+$((UNCHECKED + 1))" "$installer" | head -c "$((size - UNCHECKED - 4))" | gzip -1 -n | tail -c 8 | head -c 4
}

overwrite() {
  dd of="$installer" bs=1 seek="$1" conv=notrunc status=none
}

resource_directory() {
  local header entry count
  header=$(number 60 4)
  count=$(number $((header + 6)) 2)
  entry=$((header + 24 + $(number $((header + 20)) 2)))
  while [ "$count" -gt 0 ]; do
    if [ "$(tail -c "+$((entry + 1))" "$installer" | head -c 5)" = .rsrc ]; then
      number $((entry + 20)) 4
      return
    fi
    entry=$((entry + 40))
    count=$((count - 1))
  done
}

icon_entry() {
  local entry=$(($1 + 16)) count
  count=$(($(number $(($1 + 12)) 2) + $(number $(($1 + 14)) 2)))
  while [ "$count" -gt 0 ]; do
    if [ "$(number "$entry" 4)" = "$GROUP_ICON" ]; then
      echo "$entry"
      return
    fi
    entry=$((entry + 8))
    count=$((count - 1))
  done
}

size=$(wc -c < "$installer" | tr -d ' ')
cmp <(checksum) <(tail -c 4 "$installer") || fail "the checksum is not where NSIS puts it"
directory=$(resource_directory)
[ -n "$directory" ] || fail "no resource section"
entry=$(icon_entry "$directory")
[ -n "$entry" ] || fail "no icon to remove"
printf '\17' | overwrite "$entry"
checksum | overwrite $((size - 4))
