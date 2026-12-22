#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -lt 3 ]; then
  echo "usage: debian.sh <checkout> <directory to write> <command> [<argument>...]" >&2
  exit 2
fi

checkout=$(realpath "$1")
mkdir -p "$2"
writable=$(realpath "$2")
shift 2
engine=$(command -v docker || command -v podman)
cargo_home=$(realpath "${CARGO_HOME:-$HOME/.cargo}")
sysroot=$(cd "$checkout" && rustc --print sysroot)
context=$(mktemp -d)
trap 'rm -rf "$context"' EXIT

# shellcheck disable=SC2016
as_owner='exec setpriv --reuid="$(stat -c %u .)" --regid="$(stat -c %g .)" --clear-groups "$@"'
image=$("$engine" build --quiet --network host --target build --file "$checkout/packaging/linux/Dockerfile" "$context")
"$engine" run --rm --network host --workdir "$checkout" \
  --volume "$checkout:$checkout" --volume "$writable:$writable" \
  --volume "$cargo_home:$cargo_home" --volume "$sysroot:$sysroot:ro" \
  --env CARGO_HOME="$cargo_home" --env HOME=/nonexistent --env PATH="$sysroot/bin:/usr/bin:/bin" \
  "$image" bash -euc "$as_owner" command "$@"
