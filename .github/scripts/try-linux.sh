#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 3 ]; then
  echo "usage: try-linux.sh <directory of the packages> <version> <revision>" >&2
  exit 2
fi

scripts=$(dirname "$(realpath "$0")")
directory=$(realpath "$1")
version=$2
revision=$3
engine=$(command -v docker || command -v podman)
machine=$(uname -m)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

case "$machine" in
  x86_64) arch=arch architecture=amd64 ;;
  aarch64) arch=arch-arm architecture=arm64 ;;
  *) echo "ERROR: no package for $machine" >&2 && exit 1 ;;
esac
distributions=(debian ubuntu fedora opensuse "$arch" archive)

try() {
  local distribution=$1 image
  image=$("$engine" build --quiet --network host --target "$distribution" --build-arg MACHINE="$machine" \
    --build-arg TARGETARCH="$architecture" --file "$scripts/../../packaging/linux/Dockerfile" "$directory")
  "$engine" run --rm --network none --volume "$scripts:/scripts:ro" "$image" \
    /scripts/try-package.sh "$distribution" "$version" "$revision"
}

running=()
for distribution in "${distributions[@]}"; do
  try "$distribution" > "$work/$distribution" 2>&1 &
  running+=("$!")
done
failed=()
for index in "${!distributions[@]}"; do
  distribution=${distributions[index]}
  wait "${running[index]}" || failed+=("$distribution")
  sed "s/^/$distribution | /" "$work/$distribution"
done
if [ "${#failed[@]}" -gt 0 ]; then
  echo "ERROR: the package fails on ${failed[*]}" >&2
  exit 1
fi
