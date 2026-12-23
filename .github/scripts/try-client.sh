#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 3 ]; then
  echo "usage: try-client.sh <command> <version> <revision>" >&2
  exit 2
fi

scripts=$(dirname "$(realpath "$0")")
client=$1
version=$2
revision=$3
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

fail() {
  echo "ERROR: $client: $1" >&2
  exit 1
}

zeros() {
  head -c "$1" /dev/zero
}

empty_cartridge() {
  zeros 12
  printf 'AJRP'
  zeros 48
  printf '\0\2\0\0\11\0\0\0'
  zeros 276
  printf '\125\341\330\334'
  zeros 160
  printf '\10\0\0\0\0\0\1\0\0'
}

check_exit() {
  local expected=$1 code=0
  shift
  (cd "$work" && "$client" "$@") > "$work/output" 2>&1 || code=$?
  [ "$code" -eq "$expected" ] || fail "$* ends with code $code, expected $expected: $(cat "$work/output")"
}

"$scripts/check-version.sh" "$client" "$version" "$revision"
check_exit 2 --unknown
empty_cartridge > "$work/cartridge.nds"
check_exit 0 --probe cartridge.nds
grep -qF '"rom_region":"eur"' "$work/output" || fail "--probe does not recognize the cartridge: $(cat "$work/output")"
zeros 521 > "$work/zeros.nds"
check_exit 1 --probe zeros.nds
echo "$client: version, exit codes and probe are the expected ones"
