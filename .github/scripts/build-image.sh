#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -lt 2 ]; then
  echo "usage: build-image.sh <target> <context> [build option]..." >&2
  exit 2
fi

attempts=3
scripts=$(dirname "$(realpath "$0")")
target=$1
context=$2
shift 2
engine=$(command -v docker || command -v podman)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

for ((attempt = 1; attempt <= attempts; attempt++)); do
  if "$engine" build --network host --iidfile "$work/image" --target "$target" "$@" \
    --file "$scripts/../../packaging/linux/Dockerfile" "$context" > "$work/output" 2>&1; then
    cat "$work/image"
    exit 0
  fi
  cat "$work/output" >&2
  echo "ERROR: the image $target is not built, attempt $attempt of $attempts" >&2
  [ "$attempt" -eq "$attempts" ] || sleep $((attempt * 10))
done
exit 1
