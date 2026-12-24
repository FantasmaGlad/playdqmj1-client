#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 2 ]; then
  echo "usage: scoop-manifest.sh <directory of the Windows installers> <tag>" >&2
  exit 2
fi

directory=$1
tag=$2

fail() {
  echo "ERROR: $1" >&2
  exit 1
}

digest() {
  local installer="$directory/playdqmj1-windows-$1-setup.exe"
  [ -s "$installer" ] || fail "$installer is absent or empty"
  sha256sum < "$installer" | cut -d ' ' -f 1
}

[[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "$tag is not a tag vX.Y.Z"
x86_64=$(digest x86_64)
aarch64=$(digest aarch64)
jq -n --arg version "${tag#v}" --arg base "https://github.com/$GITHUB_REPOSITORY/releases/download/$tag" \
  --arg x86_64 "$x86_64" --arg aarch64 "$aarch64" '
  def installer($arch; $hash): {url: "\($base)/playdqmj1-windows-\($arch)-setup.exe#/dl.7z", $hash};
  {
    $version,
    description: "Viewer for the models and the music of Dragon Quest Monsters: Joker. No battle can be played yet.",
    homepage: "https://play.dqmj1.wiki",
    license: "MIT",
    notes: "The settings are in %APPDATA%\\PlayDQMJ1, an uninstallation keeps them.",
    architecture: {"64bit": installer("x86_64"; $x86_64), arm64: installer("aarch64"; $aarch64)},
    pre_install: "Remove-Item \"$dir\\uninstall.exe\", \"$dir\\`$PLUGINSDIR\" -Recurse -Force",
    bin: "playdqmj1.exe",
    shortcuts: [["playdqmj1.exe", "PlayDQMJ1"]]
  }'
