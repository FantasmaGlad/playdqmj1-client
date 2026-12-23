#!/usr/bin/env bash
set -euo pipefail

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
  first=$("$scripts/dmg-contents.sh" "$1") || exit 1
  second=$("$scripts/dmg-contents.sh" "$2") || exit 1
  diff <(echo "$first") <(echo "$second")
}

compare() {
  local name=$1 first="$work/first/$1" second="$work/second/$1"
  if cmp "$first" "$second"; then
    return
  fi
  case "$name" in
    *.dmg)
      if same_contents "$first" "$second"; then
        echo "$name: same files, the disk image itself differs"
        return
      fi
      echo "ERROR: two builds of $revision hold different files in $name" >&2
      ;;
    *) echo "ERROR: two builds of $revision in two directories differ on $name" >&2 ;;
  esac
  differing+=("$name")
}

keep_differences() {
  local side name
  for side in first second; do
    mkdir -p "$kept/$side"
    for name in "${differing[@]}"; do
      cp "$work/$side/$name" "$kept/$side/"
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
diff <(ls "$work/first") <(ls "$work/second")

differing=()
for file in "$work/first"/*; do
  compare "$(basename "$file")"
done
if [ "${#differing[@]}" -gt 0 ]; then
  keep_differences
  exit 1
fi
mkdir -p "$out"
cp "$work/first"/* "$out/"
ls -l "$out"
