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
