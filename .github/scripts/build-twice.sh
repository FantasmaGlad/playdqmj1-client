#!/usr/bin/env bash
set -euo pipefail
shopt -s dotglob nullglob

if [ "$#" -ne 2 ]; then
  echo "usage: build-twice.sh <target> <output directory>" >&2
  exit 2
fi

scripts=$(dirname "$(realpath "$0")")
repository=$(git -C "$scripts" rev-parse --show-toplevel)
revision=$(git -C "$repository" rev-parse HEAD)
target=$1
out=$2
kept="$out-differs"
client=playdqmj1
if [[ "$target" = windows-* ]]; then
  client=playdqmj1.exe
fi
if [ -e "$kept" ]; then
  echo "ERROR: $kept already exists, remove it first" >&2
  exit 1
fi
temporary=${RUNNER_TEMP:-/tmp}
if command -v cygpath > /dev/null; then
  temporary=$(cygpath --unix "$temporary")
fi
mkdir -p "$temporary"
work=$(mktemp -d "$temporary/release.XXXXXX")
trap 'rm -rf "$work"' EXIT

in_place() {
  local checkout=$1
  shift
  case "$target" in
    linux-*) "$checkout/.github/scripts/debian.sh" "$checkout" "$work" "$@" ;;
    *) "$@" ;;
  esac
}

build() {
  local checkout=$1 result=$2
  mkdir -p "$(dirname "$checkout")"
  git -c advice.detachedHead=false -c core.autocrlf=false clone --quiet --no-local "$repository" "$checkout"
  git -C "$checkout" -c advice.detachedHead=false -c core.autocrlf=false checkout --quiet --detach "$revision"
  in_place "$checkout" "$checkout/.github/scripts/build-release.sh" "$checkout" "$checkout-target" "$target" "$result"
  if [ "$target" != materials ]; then
    mkdir "$result-client"
    cp "$checkout-target"/*/release/"$client" "$result-client/"
  fi
  rm -rf "$checkout-target"
}

same_contents() {
  local first second
  first=$("$scripts/dmg-contents.sh" "$1") || return 2
  second=$("$scripts/dmg-contents.sh" "$2") || return 2
  diff <(echo "$first") <(echo "$second")
}

compare() {
  local name=$1 first="$work/first/$1" second="$work/second/$1" code=0 found="in two directories differ on"
  cmp "$first" "$second" || code=$?
  if [[ "$code" -eq 1 && "$name" = *.dmg ]]; then
    code=0
    found="hold different files in"
    same_contents "$first" "$second" || code=$?
    [ "$code" -ne 0 ] || echo "$name: same files, the disk image itself differs"
  fi
  case "$code" in
    0) return ;;
    1) echo "ERROR: two builds of $revision $found $name" >&2 ;;
    *) echo "ERROR: two builds of $revision cannot be compared on $name" >&2 ;;
  esac
  differing+=("$name")
}

compare_all() {
  local file name
  for file in "$work/first"/*; do
    name=$(basename "$file")
    if [ -e "$work/second/$name" ]; then
      compare "$name"
    else
      echo "ERROR: only the first build of $revision holds $name" >&2
      differing+=("$name")
    fi
  done
  for file in "$work/second"/*; do
    name=$(basename "$file")
    if [ ! -e "$work/first/$name" ]; then
      echo "ERROR: only the second build of $revision holds $name" >&2
      differing+=("$name")
    fi
  done
}

keep_differences() {
  local side name
  for side in first second; do
    mkdir -p "$kept/$side"
    for name in "${differing[@]}"; do
      if [ -e "$work/$side/$name" ]; then
        cp "$work/$side/$name" "$kept/$side/"
      fi
    done
    if [ "$target" != materials ]; then
      cp "$work/$side-client/$client" "$kept/$side/"
    fi
  done
  if [ "$target" != materials ]; then
    "$scripts/describe-difference.sh" "$kept/first/$client" "$kept/second/$client" "$target"
  fi
}

build "$work/a" "$work/first"
build "$work/another/directory/b" "$work/second"

files=("$work/first"/* "$work/second"/*)
if [ "${#files[@]}" -eq 0 ]; then
  echo "ERROR: the builds of $revision hold no file" >&2
  exit 1
fi
differing=()
compare_all
if [ "${#differing[@]}" -gt 0 ]; then
  keep_differences
  exit 1
fi
mkdir -p "$out"
cp "$work/first"/* "$out/"
ls -lA "$out"
