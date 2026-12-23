#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 2 ]; then
  echo "usage: try-build.sh <directory> <target>" >&2
  exit 2
fi

scripts=$(dirname "$(realpath "$0")")
checkout="$scripts/../.."
version=$("$scripts/client-version.sh" "$checkout")
sum=(sha256sum)
if command -v shasum > /dev/null; then
  sum=(shasum --algorithm 256)
fi
rm -f "$1/SHA256SUMS"
(cd "$1" && "${sum[@]}" -- * > SHA256SUMS)
"$scripts/try-release.sh" "$1" "$2" "$version" "$(git -C "$checkout" rev-parse HEAD)"
