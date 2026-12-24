#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 5 ]; then
  echo "usage: package-windows.sh <checkout> <binary> <target> <licenses directory> <output directory>" >&2
  exit 2
fi

scripts=$(dirname "$(realpath "$0")")
checkout=$1
binary=$2
target=$3
licenses=$4
arch=${target#windows-}
setup="$5/playdqmj1-$target-setup.exe"
version=$("$scripts/client-version.sh" "$checkout")
SOURCE_DATE_EPOCH=$(git -C "$checkout" log -1 --format=%ct)
export SOURCE_DATE_EPOCH
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
stage="$work/stage"

if command -v cygpath > /dev/null; then
  windows() { MSYS_NO_PATHCONV=1 "$@"; }
  native() { cygpath --windows "$1"; }
else
  windows() { wine "$@"; }
  native() { winepath --windows "$1" 2> /dev/null; }
fi

compile() {
  local arch=$1 output=$2
  shift 2
  windows "$work/tools/nsis-3.13/makensis.exe" -V2 -WX -INPUTCHARSET UTF8 "-DVERSION=$version" "-DARCH=$arch" \
    "-DOUTPUT=$(native "$output")" "$@" "$(native "$checkout/packaging/windows/setup.nsi")"
}

check_other_machine() {
  local other=x86_64 code=0
  [ "$arch" != x86_64 ] || other=aarch64
  mkdir "$work/other"
  for file in playdqmj1.exe uninstall.exe LICENSE.txt rust-standard-library.html MIT.txt; do
    cp "$checkout/LICENSE" "$work/other/$file"
  done
  compile "$other" "$work/other.exe" "-DSTAGE=$(native "$work/other")" -DINSTALLED_KIB=1
  windows "$work/other.exe" /S || code=$?
  [ "$code" -eq 2 ] || { echo "ERROR: the installer for $other ends with code $code on $arch, expected 2" >&2; exit 1; }
}

mkdir -p "$stage" "$5"
cp "$binary" "$stage/playdqmj1.exe"
cp "$licenses/LICENSE.txt" "$licenses/rust-standard-library.html" "$stage/"
"$scripts/install-nsis.sh" "$work/tools"

compile "$arch" "$stage/writer.exe" -DUNINSTALLER
windows "$stage/writer.exe"
"$scripts/remove-icon.sh" "$stage/uninstall.exe"
rm "$stage/writer.exe"

installed=$(cat "$stage"/* | wc -c)
"$scripts/game-state.sh" "$checkout/README.md" > "$stage/MIT.txt"
{ echo && cat "$checkout/LICENSE"; } >> "$stage/MIT.txt"
compile "$arch" "$setup" "-DSTAGE=$(native "$stage")" "-DINSTALLED_KIB=$(((installed + 1023) / 1024))"
"$scripts/remove-icon.sh" "$setup"
check_other_machine
