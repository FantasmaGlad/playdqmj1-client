#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 3 ]; then
  echo "usage: verify-release.sh <directory> <tag> <commit>" >&2
  exit 2
fi

scripts=$(dirname "$(realpath "$0")")
directory=$1
tag=$2
commit=$3
export LC_ALL=C
identity="https://github.com/$GITHUB_REPOSITORY/.github/workflows/release.yml@refs/tags/$tag"
subjects=(playdqmj1_amd64.deb playdqmj1_arm64.deb playdqmj1.json)
for arch in aarch64 x86_64; do
  subjects+=("playdqmj1.$arch.rpm" "playdqmj1-$arch.pkg.tar.zst" "playdqmj1-linux-$arch.tar.gz"
    "playdqmj1-windows-$arch-setup.exe" "playdqmj1-macos-$arch.dmg"
    "playdqmj1-linux-$arch.cdx.json" "playdqmj1-windows-$arch.cdx.json" "playdqmj1-macos-$arch.cdx.json")
done

fail() {
  echo "ERROR: $1" >&2
  exit 1
}

check_list() {
  local expected found
  expected=$(printf '%s\n' "${subjects[@]}" "${subjects[@]/%/.sigstore.json}" | sort)
  found=$(find "$directory" -mindepth 1 -printf '%P\n' | sort)
  diff <(echo "$expected") <(echo "$found") >&2 || fail "the files to publish are not the expected ones"
  [ -z "$(find "$directory" -mindepth 1 \( ! -type f -o -empty \))" ] || fail "an entry is empty or not a regular file"
}

check_manifest() {
  local expected
  expected=$("$scripts/scoop-manifest.sh" "$directory" "$tag")
  diff <(echo "$expected") "$directory/playdqmj1.json" >&2 || fail "playdqmj1.json does not describe the installers of $tag"
}

check_attestation() {
  gh attestation verify "$directory/$1" --bundle "$directory/$1.sigstore.json" --repo "$GITHUB_REPOSITORY" \
    --cert-identity "$identity" --source-ref "refs/tags/$tag" --source-digest "$commit" \
    --deny-self-hosted-runners > /dev/null || fail "$1 is not attested by $identity"
  echo "$1: attested by $identity"
}

check_list
check_manifest
for subject in "${subjects[@]}"; do
  check_attestation "$subject"
done
sums=$(cd "$directory" && sha256sum -- *)
tee "$directory/SHA256SUMS" <<< "$sums"
