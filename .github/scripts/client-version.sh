#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 1 ]; then
  echo "usage: client-version.sh <checkout>" >&2
  exit 2
fi

version=$(tr -d '\r' < "$1/Cargo.toml" | sed -n 's/^version = "\([0-9.]*\)"$/\1/p')
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "ERROR: $1/Cargo.toml declares version ${version:-nothing}" >&2; exit 1; }
echo "$version"
