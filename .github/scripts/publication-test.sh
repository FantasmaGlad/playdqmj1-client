#!/usr/bin/env bash
set -euo pipefail

scripts=$(dirname "$(realpath "$0")")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export WORK="$work" GITHUB_REPOSITORY=owner/playdqmj1-client PATH="$work/bin:$PATH"
identity=https://github.com/owner/playdqmj1-client/.github/workflows/release.yml@refs/tags/v1.0.0
commit=0123456789abcdef0123456789abcdef01234567
failures=0

check() {
  local name=$1 expected=$2 outcome
  shift 2
  if outcome=$("$@" 2>&1); then
    outcome="accepted $outcome"
  fi
  if [[ "$outcome" == *"$expected"* ]]; then
    echo "OK $name"
  else
    echo "ERROR $name: $outcome, expected $expected"
    failures=$((failures + 1))
  fi
}

create_gh() {
  mkdir "$work/bin"
  cat > "$work/bin/gh" <<'STUB'
#!/usr/bin/env bash
set -euo pipefail
echo "$*" >> "$WORK/calls"
case "$1 $2" in
  "attestation verify")
    [ "$6" = --repo ] && [ "$8" = --cert-identity ] && [ "${10}" = --source-ref ] && [ "${12}" = --source-digest ]
    [ "${14}" = --deny-self-hosted-runners ]
    [ "$(cat "$5")" = "$7 $9 ${11} ${13} $(sha256sum "$3" | cut -d ' ' -f 1)" ]
    ;;
  "release create") cp "${11}" "$WORK/notes" ;;
  "api --paginate") cat "$WORK/releases" ;;
  "api --method")
    case "$3 $4" in
      DELETE*) ;;
      POST*) echo "## Generated list" ;;
      GET*) cat "$WORK/runs" ;;
    esac
    ;;
esac
STUB
  chmod +x "$work/bin/gh"
}

attest() {
  echo "owner/playdqmj1-client ${2:-$identity} refs/tags/v1.0.0 $commit $(sha256sum "$1" | cut -d ' ' -f 1)" > "$1.sigstore.json"
}

create_files() {
  local arch file
  rm -rf "$work/dist"
  mkdir "$work/dist"
  touch "$work/dist"/playdqmj1_{amd64,arm64}.deb
  for arch in x86_64 aarch64; do
    touch "$work/dist"/playdqmj1{".$arch.rpm","-$arch.pkg.tar.zst"} \
      "$work/dist"/playdqmj1-{"linux-$arch.tar.gz","windows-$arch-setup.exe","macos-$arch.dmg"} \
      "$work/dist"/playdqmj1-{linux,windows,macos}-"$arch.cdx.json"
  done
  for file in "$work/dist"/*; do
    echo "${file##*/}" > "$file"
    attest "$file"
  done
}

check_verification() {
  local archive="$work/dist/playdqmj1-linux-x86_64.tar.gz"
  local run=("$scripts/verify-release.sh" "$work/dist" v1.0.0 "$commit")
  create_files
  check "the expected attested files" accepted "${run[@]}"
  check "SHA256SUMS covers the thirty-six files" "accepted 36" grep -c . "$work/dist/SHA256SUMS"
  check "SHA256SUMS already present" "not the expected ones" "${run[@]}"
  create_files
  rm "$work/dist/playdqmj1-macos-aarch64.dmg"
  check "an absent file" "not the expected ones" "${run[@]}"
  create_files
  touch "$work/dist/extra"
  check "an extra file" "not the expected ones" "${run[@]}"
  create_files
  : > "$archive"
  check "an empty file" "empty or not a regular file" "${run[@]}"
  create_files
  mv "$archive" "$work/moved"
  ln -s "$work/moved" "$archive"
  check "a link" "empty or not a regular file" "${run[@]}"
  create_files
  echo altered >> "$archive"
  check "a file altered after its attestation" "is not attested by $identity" "${run[@]}"
  create_files
  attest "$archive" "${identity/release.yml/ci.yml}"
  check "an attestation of another workflow" "is not attested by $identity" "${run[@]}"
  attest "$archive" "${identity/v1.0.0/v0.9.0}"
  check "an attestation of another tag" "is not attested by $identity" "${run[@]}"
}

check_notes() {
  local notes="$scripts/../release/notes.md" fingerprint
  fingerprint=$(gpg --batch --quiet --show-keys --with-colons "$scripts/../release/playdqmj1-release-key.asc" | awk -F: '$1 == "fpr" {print $10; exit}')
  check "the notes give the fingerprint of the release key" accepted grep -qxF "\`$fingerprint\`" <(tr -d ' ' < "$notes")
  check "the notes accept a signature of this key only" accepted grep -qF 'gpgv --keyring ./release.gpg SHA256SUMS.asc SHA256SUMS &&' "$notes"
}

check_draft() {
  local run verified
  create_files
  "$scripts/verify-release.sh" "$work/dist" v1.0.0 "$commit" > /dev/null
  verified=$(sha256sum < "$work/dist/SHA256SUMS" | cut -d ' ' -f 1)
  run=("$scripts/draft-release.sh" "$work/dist" v1.0.0 "$scripts/../release/notes.md" "$verified")
  : > "$work/calls"
  : > "$work/releases"
  check "a first draft" "draft created" "${run[@]}"
  check "the release is only a draft" accepted grep -E '^release create v1\.0\.0 .*--draft --verify-tag ' "$work/calls"
  check "nothing publishes the release" accepted test -z "$(grep -E 'release edit|--draft=false|PATCH' "$work/calls" || true)"
  echo "41 true" > "$work/releases"
  check "a former draft is replaced" "removed the former draft 41" "${run[@]}"
  echo "42 false" > "$work/releases"
  : > "$work/calls"
  check "a published release" "already published" "${run[@]}"
  check "a published release is left alone" accepted test -z "$(grep -E 'DELETE|release create' "$work/calls" || true)"
  check "the notes name the version" "accepted" grep -qxF "tag=v1.0.0" "$work/notes"
  check "the notes name every file to install" "accepted 12" notes_name_the_files
  echo extra > "$work/dist/extra"
  check "a file added after verification" "the files to publish are not the verified ones" "${run[@]}"
  rm "$work/dist/extra"
  echo altered >> "$work/dist/playdqmj1-linux-x86_64.tar.gz"
  check "a file altered after verification" "the files changed after verification" "${run[@]}"
  check "a file altered before its trial" "the files changed after verification" \
    "$scripts/try-release.sh" "$work/dist" linux-x86_64 1.0.0 "$commit"
  verified=$(cd "$work/dist" && find . -type f ! -name SHA256SUMS -printf '%P\n' | sort | xargs sha256sum --)
  echo "$verified" > "$work/dist/SHA256SUMS"
  check "a file altered with its checksum" "is not the one that the verification wrote" "${run[@]}"
}

notes_name_the_files() {
  local file count=0
  for file in "$work/dist"/*{deb,rpm,pkg.tar.zst,tar.gz,exe,dmg}; do
    grep -qF "\`$(basename "$file")\`" "$work/notes" || { echo "absent: $file" && return 1; }
    count=$((count + 1))
  done
  echo "$count"
}

runs() {
  jq -n --arg commit "$commit" --argjson app "$2" --arg status "$3" --arg conclusion "$4" --argjson count "$1" \
    '{check_runs: [range($count) | {head_sha: $commit, app: {id: $app}, status: $status, conclusion: $conclusion, html_url: "url"}]}' \
    > "$work/runs"
}

check_ci() {
  local run=("$scripts/require-ci.sh" "$commit")
  runs 2 15368 completed success
  check "a commit whose checks succeeded" "accepted \"ci result\" succeeded" "${run[@]}"
  runs 0 15368 completed success
  check "a commit without check" "did not succeed" "${run[@]}"
  runs 1 15368 completed failure
  check "a failed check" "did not succeed" "${run[@]}"
  runs 1 15368 in_progress ""
  check "a check that is not finished" "did not succeed" "${run[@]}"
  runs 1 99 completed success
  check "a check written by another application" "did not succeed" "${run[@]}"
  commit=${commit//0/f} runs 1 15368 completed success
  check "a check of another commit" "did not succeed" "${run[@]}"
}

create_gh
check_verification
check_notes
check_draft
check_ci
[ "$failures" -eq 0 ]
