#!/usr/bin/env bash

failures=0

check() {
  local verdict=$1 name=$2 expected=$3 outcome found=refused
  shift 3
  if outcome=$("$@" 2>&1); then
    found=accepted
  fi
  if [[ "$found" = "$verdict" && "$outcome" == *"$expected"* ]]; then
    echo "OK $name"
  else
    echo "ERROR $name: $found, $outcome, expected: $verdict, $expected"
    failures=$((failures + 1))
  fi
}

accepts() {
  check accepted "$1" "" "${@:2}"
}

accepts_with() {
  check accepted "$@"
}

refuses() {
  check refused "$@"
}

little_endian() {
  local value=$1 count=$2
  while [ "$count" -gt 0 ]; do
    printf '%b' "\\0$(printf '%o' $((value & 255)))"
    value=$((value >> 8))
    count=$((count - 1))
  done
}

zeros() {
  head -c "$1" /dev/zero
}
