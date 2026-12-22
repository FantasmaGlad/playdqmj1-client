#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 3 ]; then
  echo "usage: try-macos.sh <disk image> <version> <revision>" >&2
  exit 2
fi

scripts=$(dirname "$(realpath "$0")")
image=$1
app="$HOME/Applications/PlayDQMJ1.app"
settings="$HOME/Library/Application Support/wiki.dqmj1.PlayDQMJ1"
work=$(mktemp -d)

fail() {
  echo "ERROR: $image: $1" >&2
  exit 1
}

leave() {
  if [ -e "$work/volume/PlayDQMJ1.app" ]; then
    hdiutil detach -quiet "$work/volume"
  fi
  rm -rf "$work"
}

plist() {
  plutil -extract "$1" raw -o - "$app/Contents/Info.plist"
}

trap leave EXIT
[ ! -e "$app" ] || fail "$app exists before the test"
mkdir -p "$work/volume" "$HOME/Applications"
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$work/volume" "$image"
found=$(cd "$work/volume" && find . -mindepth 1 -maxdepth 1 ! -name '.*' | LC_ALL=C sort | paste -s -d ' ' -)
[ "$found" = "./Applications ./PlayDQMJ1.app" ] || fail "it holds $found"
[ "$(readlink "$work/volume/Applications")" = /Applications ] || fail "its shortcut does not lead to /Applications"
cp -R "$work/volume/PlayDQMJ1.app" "$app"

codesign --verify --deep --strict "$app" || fail "the signature of the application is broken"
[ "$(lipo -archs "$app/Contents/MacOS/playdqmj1")" = "$(uname -m)" ] || fail "it is not made for $(uname -m)"
[ "$(plist CFBundleShortVersionString)" = "$2" ] || fail "it declares version $(plist CFBundleShortVersionString)"
"$scripts/try-client.sh" "$app/Contents/MacOS/playdqmj1" "$2" "$3"
rm -r "$app"
[ ! -e "$settings" ] || fail "the trial leaves $settings"
echo "$(basename "$image"): installed, tried and removed"
