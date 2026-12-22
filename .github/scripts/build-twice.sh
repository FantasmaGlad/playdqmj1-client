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
  rm -rf "$checkout-target"
}

compare() {
  local name=$1 first="$work/first/$1" second="$work/second/$1"
  if cmp "$first" "$second"; then
    return
  fi
  case "$name" in
    *.dmg)
      diff <("$scripts/dmg-contents.sh" "$first") <("$scripts/dmg-contents.sh" "$second") \
        || { echo "ERROR: two builds of $revision hold different files in $name" >&2; exit 1; }
      echo "$name: same files, the disk image itself differs"
      ;;
    *)
      echo "ERROR: two builds of $revision in two directories differ on $name" >&2
      exit 1
      ;;
  esac
}

build "$work/a" "$work/first"
build "$work/another/directory/b" "$work/second"
diff <(ls "$work/first") <(ls "$work/second")

mkdir -p "$out"
for file in "$work/first"/*; do
  compare "$(basename "$file")"
  cp "$file" "$out/"
done
ls -l "$out"
