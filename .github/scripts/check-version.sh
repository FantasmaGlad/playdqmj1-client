#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 3 ]; then
  echo "usage: check-version.sh <command> <version> <revision>" >&2
  exit 2
fi

client=$1
version=$2
revision=$3

fail() {
  echo "ERROR: $client: $1" >&2
  exit 1
}

shown=$("$client" --version | tr -d '\r') || fail "--version failed"
short=${shown#"playdqmj1 $version+"}
[ "$short" != "$shown" ] || fail "--version prints \"$shown\", expected version $version"
[[ "${#short}" -ge 7 && "$revision" = "$short"* ]] || fail "--version prints revision $short, expected $revision"
echo "$shown"
