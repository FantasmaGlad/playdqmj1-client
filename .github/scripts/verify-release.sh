#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 3 ]; then
  echo "usage: verify-release.sh <directory> <tag> <commit>" >&2
  exit 2
fi

scripts=$(dirname "$(realpath "$0")")
directory=$1
tag=$2
export LC_ALL=C
files=(playdqmj1_{amd64,arm64}.deb playdqmj1.json playdqmj1.{aarch64,x86_64}.rpm playdqmj1-{aarch64,x86_64}.pkg.tar.zst
  playdqmj1-linux-{aarch64,x86_64}.tar.gz playdqmj1-windows-{aarch64,x86_64}-setup.exe playdqmj1-macos-{aarch64,x86_64}.dmg
  playdqmj1-{linux,windows,macos}-{aarch64,x86_64}.cdx.json)

"$scripts/verify-files.sh" "$@" "${files[@]}"
if ! diff <("$scripts/scoop-manifest.sh" "$directory" "$tag") "$directory/playdqmj1.json" >&2; then
  echo "ERROR: playdqmj1.json does not describe the installers of $tag" >&2
  exit 1
fi
sums=$(cd "$directory" && sha256sum -- *)
tee "$directory/SHA256SUMS" <<< "$sums"
