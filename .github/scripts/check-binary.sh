#!/usr/bin/env bash
set -euo pipefail

GLIBC_CEILING=2.36
LINUX_LIBRARIES="libasound.so.2 libc.so.6 libgcc_s.so.1 libm.so.6"
WINDOWS_RUNTIME='(vcruntime|msvcp|concrt|ucrtbase|api-ms-win-crt)[a-z0-9_.-]*\.dll'

if [ "$#" -lt 4 ]; then
  echo "usage: check-binary.sh <binary> <target> <version> <revision> [<path that must not appear>...]" >&2
  exit 2
fi

binary=$(realpath "$1")
target=$2
version=$3
revision=$4
shift 4
scripts=$(dirname "$(realpath "$0")")
export LC_ALL=C

fail() {
  echo "ERROR: $binary: $1" >&2
  exit 1
}

check_elf() {
  local header segments dynamic stack libraries
  header=$(readelf -hW "$binary")
  segments=$(readelf -lW "$binary")
  dynamic=$(readelf -dW "$binary")
  grep -qE 'Type:[[:space:]]+DYN' <<< "$header" || fail "not a position independent executable"
  grep -qE 'FLAGS_1\).*\bPIE\b' <<< "$dynamic" || fail "the PIE flag is absent"
  grep -qF GNU_RELRO <<< "$segments" || fail "no RELRO segment"
  grep -qE 'BIND_NOW|FLAGS_1\).*\bNOW\b' <<< "$dynamic" || fail "symbols are not bound at load time, RELRO is partial"
  stack=$(awk '$1 == "GNU_STACK" {print $(NF - 1)}' <<< "$segments")
  [ "$stack" = RW ] || fail "the stack is executable or unspecified (GNU_STACK ${stack:-absent})"
  if grep -qE '\((RPATH|RUNPATH)\)' <<< "$dynamic"; then
    fail "it carries a library search path"
  fi
  libraries=$(sed -n 's/.*(NEEDED).*\[\(.*\)\]$/\1/p' <<< "$dynamic" | grep -v '^ld-linux-' | sort | paste -s -d ' ' -)
  [ "$libraries" = "$LINUX_LIBRARIES" ] || fail "it links $libraries, the packages declare $LINUX_LIBRARIES"
  check_glibc
}

check_glibc() {
  local highest
  highest=$(objdump -T "$binary" | grep -oE 'GLIBC_[0-9.]+' | sort -uV | tail -n 1)
  highest=${highest#GLIBC_}
  [ -n "$highest" ] || fail "no glibc symbol version found"
  [ "$(printf '%s\n%s\n' "$highest" "$GLIBC_CEILING" | sort -V | tail -n 1)" = "$GLIBC_CEILING" ] \
    || fail "it needs glibc $highest, the ceiling is $GLIBC_CEILING"
  echo "highest glibc symbol version: $highest"
}

number() {
  od -An -v -t "u$2" -j "$1" -N "$2" "$binary" | tr -d ' \r\n'
}

check_pe() {
  local header optional machine flags entry
  header=$(number 60 4)
  [ "$(number "$header" 4)" = 17744 ] || fail "no PE header"
  machine=$(number $((header + 4)) 2)
  case "$target:$machine" in
    windows-x86_64:34404 | windows-aarch64:43620) ;;
    *) fail "machine $machine is not $target" ;;
  esac
  optional=$((header + 24))
  [ "$(number $((optional + 68)) 2)" = 2 ] || fail "not a windowed application"
  flags=$(number $((optional + 70)) 2)
  for entry in "32 high entropy ASLR" "64 ASLR" "256 DEP" "16384 Control Flow Guard"; do
    [ $((flags & ${entry%% *})) -ne 0 ] || fail "${entry#* } is absent"
  done
  if grep -qaiE "$WINDOWS_RUNTIME" "$binary"; then
    fail "it needs the Visual C++ runtime"
  fi
}

check_macho() {
  local commands declared minimum foreign
  commands=$(otool -l "$binary")
  declared=$("$scripts/macos-minimum.sh" "$scripts/../..")
  otool -hv "$binary" | grep -qw PIE || fail "not a position independent executable"
  minimum=$(awk '$1 == "cmd" {build = $2 == "LC_BUILD_VERSION"} build && $1 == "minos" {print $2}' <<< "$commands")
  [ "$minimum" = "$declared" ] || fail "it targets macOS ${minimum:-unknown}, Info.plist declares $declared"
  if grep -qw LC_RPATH <<< "$commands"; then
    fail "it carries a library search path"
  fi
  foreign=$(otool -L "$binary" | sed -n 's/^[[:space:]]\{1,\}\(.*\) (compatibility.*/\1/p' \
    | grep -vE '^(/usr/lib/|/System/Library/)' || true)
  [ -z "$foreign" ] || fail "it links $foreign"
}

check_paths() {
  local path paths=("$HOME" /home/ /root/ /Users/ "\\Users\\" "$@")
  if command -v cygpath > /dev/null; then
    for path in "$@"; do
      paths+=("$(cygpath --windows "$path")" "$(cygpath --mixed "$path")")
    done
  fi
  for path in "${paths[@]}"; do
    if grep -qaF -- "$path" "$binary"; then
      fail "it names the build path $path"
    fi
  done
}

check_version() {
  local shown short
  shown=$("$binary" --version | tr -d '\r') || fail "--version failed"
  short=${shown#"playdqmj1 $version+"}
  [ "$short" != "$shown" ] || fail "--version prints \"$shown\", expected version $version"
  [[ "${#short}" -ge 7 && "$revision" = "$short"* ]] || fail "--version prints revision $short, expected $revision"
  echo "$shown"
}

case "$target" in
  linux-*) check_elf ;;
  windows-*) check_pe ;;
  macos-*) check_macho ;;
  *) fail "no control for $target" ;;
esac
check_paths "$@"
check_version
