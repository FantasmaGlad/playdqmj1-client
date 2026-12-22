#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 2 ]; then
  echo "usage: client-sbom.sh <checkout> <output directory>" >&2
  exit 2
fi

checkout=$(realpath "$1")
out=$(realpath "$2")
scripts=$(dirname "$(realpath "$0")")
revision=$(git -C "$checkout" rev-parse HEAD)
name=client.cdx
SOURCE_DATE_EPOCH=$(git -C "$checkout" log -1 --format=%ct)
export SOURCE_DATE_EPOCH
tools=$(mktemp -d)
trap 'rm -rf "$tools"; find "$checkout/crates" -name "$name.json" -delete' EXIT

describe() {
  local target=$1 triple=$2 file="$out/playdqmj1-$1.cdx.json"
  (cd "$checkout" && "$tools/cargo-cyclonedx" cyclonedx --quiet --format json --target "$triple" \
    --spec-version 1.5 --override-filename "$name")
  jq --arg root "path+file://$checkout" --arg revision "$revision" '
    walk(if type == "string" then split($root) | join("path+file:///build") else . end)
    | .metadata.component.purl = "pkg:github/fantasmaglad/playdqmj1-client@" + $revision
    | del(.metadata.component.components)
  ' "$checkout/crates/app-native/$name.json" > "$file"
  if grep -nF -e "$checkout" -e "$HOME" "$file"; then
    echo "ERROR: $file names a local path" >&2
    exit 1
  fi
  echo "$target: $(jq '.components | length' "$file") components"
}

"$scripts/install-cyclonedx.sh" "$tools"
for arch in x86_64 aarch64; do
  describe "linux-$arch" "$arch-unknown-linux-gnu"
  describe "windows-$arch" "$arch-pc-windows-msvc"
  describe "macos-$arch" "$arch-apple-darwin"
done
