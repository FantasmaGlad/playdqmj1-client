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

bytes() {
  if [ "$1" -eq 1 ]; then
    echo "1 byte"
  else
    echo "$1 bytes"
  fi
}

differing_bytes() {
  local code=0
  cmp -l "$1" "$2" || code=$?
  [ "$code" -le 1 ]
}

list_ranges() {
  awk -v listed="$LISTED" -v gap="$GAP" -v first="$1" -v second="$2" '
    function plural(number, word) {
      return sprintf("%d %s%s", number, word, number == 1 ? "" : "s")
    }
    function place(start, end) {
      return start == end ? sprintf("offset %d", start) : sprintf("offset %d to %d", start, end)
    }
    function show() {
      if (ranges <= listed) print "  " place(start, end) ": " plural(count, "byte") (count == 1 ? " differs" : " differ")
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
      if (ranges > listed) print "  and " plural(ranges - listed, "more range")
      shorter = first < second ? first : second
      longer = first < second ? second : first
      extra = longer - shorter
      if (extra > 0) print "  " place(shorter, longer - 1) ": " plural(extra, "byte") " only in the longer file"
      total = NR + extra
      print plural(total, "byte") (total == 1 ? " differs" : " differ") " in " plural(ranges + (extra > 0), "range")
    }'
}

file_offset() {
  local binary=$1 address=$2 header count entry start size raw
  header=$(number "$binary" 60 4)
  count=$(number "$binary" $((header + 6)) 2)
  entry=$((header + 24 + $(number "$binary" $((header + 20)) 2)))
  while [ "$count" -gt 0 ]; do
    start=$(number "$binary" $((entry + 12)) 4)
    size=$(number "$binary" $((entry + 16)) 4)
    if [ "$address" -ge "$start" ] && [ "$address" -lt $((start + size)) ]; then
      raw=$(number "$binary" $((entry + 20)) 4)
      echo $((address - start + raw))
      return
    fi
    entry=$((entry + 40))
    count=$((count - 1))
  done
  echo "ERROR: no section of $binary holds address $address" >&2
  return 1
}

describe_debug_entry() {
  local binary=$1 entry=$2 stamp kind size offset
  stamp=$(number "$binary" $((entry + 4)) 4)
  kind=$(number "$binary" $((entry + 12)) 4)
  size=$(number "$binary" $((entry + 16)) 4)
  offset=$(number "$binary" $((entry + 24)) 4)
  echo "  debug entry of type $kind at offset $offset, $(bytes "$size"), time stamp $stamp"
}

describe_pe() {
  local binary=$1 header stamp checksum directory size entry
  header=$(number "$binary" 60 4)
  stamp=$(number "$binary" $((header + 8)) 4)
  checksum=$(number "$binary" $((header + 88)) 4)
  echo "  header at offset $header, time stamp $stamp, checksum $checksum"
  directory=$(number "$binary" $((header + 184)) 4)
  size=$(number "$binary" $((header + 188)) 4)
  if [ "$size" -eq 0 ]; then
    echo "  no debug directory"
    return
  fi
  entry=$(file_offset "$binary" "$directory")
  echo "  debug directory at offset $entry"
  while [ "$size" -ge 28 ]; do
    describe_debug_entry "$binary" "$entry"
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

first_size=$(wc -c < "$1")
second_size=$(wc -c < "$2")
echo "$1: $(bytes $((first_size)))"
echo "$2: $(bytes $((second_size)))"
differing_bytes "$1" "$2" | list_ranges $((first_size)) $((second_size))
for binary in "$1" "$2"; do
  case "$target" in
    windows-*) echo "$binary:" && describe_pe "$binary" ;;
    macos-*) echo "$binary:" && describe_macho "$binary" ;;
  esac
done
