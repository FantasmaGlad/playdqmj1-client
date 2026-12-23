#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 3 ]; then
  echo "usage: describe-difference.sh <first binary> <second binary> <target>" >&2
  exit 2
fi

target=$3
readonly LISTED=20 GAP=16
export LC_ALL=C

number() {
  od -An -v -t "u$3" -j "$2" -N "$3" "$1" | tr -d ' \r\n'
}

differing_bytes() {
  local code=0
  cmp -l "$1" "$2" || code=$?
  [ "$code" -le 1 ]
}

list_ranges() {
  awk -v listed="$LISTED" -v gap="$GAP" '
    function show() {
      if (ranges <= listed) printf "  offset %d to %d: %d bytes differ\n", start, end, count
    }
    {
      offset = $1 - 1
      if (NR == 1 || offset - end > gap) {
        if (NR > 1) show()
        ranges++
        start = offset
        count = 0
      }
      end = offset
      count++
    }
    END {
      if (NR > 0) show()
      if (ranges > listed) printf "  and %d more ranges\n", ranges - listed
      printf "%d bytes differ in %d ranges\n", NR, ranges
    }'
}

file_offset() {
  local binary=$1 address=$2 header count entry start size
  header=$(number "$binary" 60 4)
  count=$(number "$binary" $((header + 6)) 2)
  entry=$((header + 24 + $(number "$binary" $((header + 20)) 2)))
  while [ "$count" -gt 0 ]; do
    start=$(number "$binary" $((entry + 12)) 4)
    size=$(number "$binary" $((entry + 16)) 4)
    if [ "$address" -ge "$start" ] && [ "$address" -lt $((start + size)) ]; then
      echo $((address - start + $(number "$binary" $((entry + 20)) 4)))
      return
    fi
    entry=$((entry + 40))
    count=$((count - 1))
  done
  echo "ERROR: no section of $binary holds address $address" >&2
  return 1
}

describe_pe() {
  local binary=$1 header directory size entry
  header=$(number "$binary" 60 4)
  echo "  header at offset $header, time stamp $(number "$binary" $((header + 8)) 4), checksum $(number "$binary" $((header + 88)) 4)"
  directory=$(number "$binary" $((header + 184)) 4)
  size=$(number "$binary" $((header + 188)) 4)
  if [ "$size" -eq 0 ]; then
    echo "  no debug directory"
    return
  fi
  entry=$(file_offset "$binary" "$directory")
  echo "  debug directory at offset $entry"
  while [ "$size" -ge 28 ]; do
    echo "  debug entry of type $(number "$binary" $((entry + 12)) 4) at offset $(number "$binary" $((entry + 24)) 4)," \
      "$(number "$binary" $((entry + 16)) 4) bytes, time stamp $(number "$binary" $((entry + 4)) 4)"
    entry=$((entry + 28))
    size=$((size - 28))
  done
}

describe_macho() {
  otool -l "$1" | awk '
    $1 == "cmd" {command = $2}
    command == "LC_UUID" && $1 == "uuid" {print "  LC_UUID " $2; found = 1}
    command == "LC_CODE_SIGNATURE" && $1 == "dataoff" {print "  signature at offset " $2}
    END {if (!found) print "  no LC_UUID"}'
}

for binary in "$1" "$2"; do
  size=$(wc -c < "$binary")
  echo "$binary: $((size)) bytes"
  case "$target" in
    windows-*) describe_pe "$binary" ;;
    macos-*) describe_macho "$binary" ;;
  esac
done
differing_bytes "$1" "$2" | list_ranges
