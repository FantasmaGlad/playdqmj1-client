#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 1 ]; then
  echo "usage: lint-packages.sh <directory of the x86_64 packages>" >&2
  exit 2
fi

scripts=$(dirname "$(realpath "$0")")
directory=$(realpath "$1")
engine=$(command -v docker || command -v podman)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/context"

lint() {
  local image
  image=$("$engine" build --quiet --network host --target "$1" --file "$scripts/../../packaging/linux/Dockerfile" "$work/context")
  "$engine" run --rm --network none --volume "$directory:/packages:ro" "$image" bash -euc "$2"
}

lint lintian '
  dpkg-deb --extract /packages/playdqmj1_amd64.deb /package
  desktop-file-validate /package/usr/share/applications/*.desktop
  appstreamcli validate --no-net /package/usr/share/metainfo/*.xml
  lintian --allow-root --fail-on error /packages/playdqmj1_amd64.deb' > "$work/lintian" 2>&1 &
running=("$!")
lint rpmlint 'rpmlint /packages/playdqmj1.x86_64.rpm' > "$work/rpmlint" 2>&1 &
running+=("$!")
# shellcheck disable=SC2016
lint namcap 'pacman --query --file /packages/playdqmj1-x86_64.pkg.tar.zst
  found=$(namcap /packages/playdqmj1-x86_64.pkg.tar.zst 2>&1)
  echo "$found"
  ! grep -qE "^Error: | E: " <<< "$found"' > "$work/namcap" 2>&1 &
running+=("$!")

failed=0
for tool in lintian rpmlint namcap; do
  wait "${running[0]}" || failed=1
  running=("${running[@]:1}")
  sed "s/^/$tool | /" "$work/$tool"
done
[ "$failed" -eq 0 ] || { echo "ERROR: a validator refuses a package" >&2; exit 1; }
