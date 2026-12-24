#!/usr/bin/env bash
set -euo pipefail

scripts=$(dirname "$(realpath "$0")")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export WORK="$work" GITHUB_REPOSITORY=owner/playdqmj1-client PATH="$work/bin:$PATH"
identity=https://github.com/owner/playdqmj1-client/.github/workflows/release.yml@refs/tags/v1.0.0
commit=0123456789abcdef0123456789abcdef01234567
# shellcheck source=.github/scripts/checks.sh
source "$scripts/checks.sh"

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
  printf '#!/bin/sh\n' > "$work/bin/docker"
  chmod +x "$work/bin/gh" "$work/bin/docker"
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
  done
  "$scripts/scoop-manifest.sh" "$work/dist" v1.0.0 > "$work/dist/playdqmj1.json"
  for file in "$work/dist"/*; do
    attest "$file"
  done
}

scoop_reads() {
  jq -r --arg key "$1" '.architecture[$key] | "\(.hash)  \(.url)"' "$work/dist/playdqmj1.json"
}

check_scoop() {
  local run=("$scripts/scoop-manifest.sh" "$work/dist") verify=("$scripts/verify-release.sh" "$work/dist" v1.0.0 "$commit")
  local base=https://github.com/owner/playdqmj1-client/releases/download/v1.0.0 key arch setup
  create_files
  for key in 64bit:x86_64 arm64:aarch64; do
    arch=${key#*:}
    setup="playdqmj1-windows-$arch-setup.exe"
    accepts_with "Scoop: the installer for $arch and its checksum" \
      "$(sha256sum < "$work/dist/$setup" | cut -d ' ' -f 1)  $base/$setup#/dl.7z" scoop_reads "${key%:*}"
  done
  # shellcheck disable=SC2016
  accepts "Scoop: the version, the files removed, the command and the shortcut" jq -e '[.version, .pre_install, .bin, .shortcuts] ==
    ["1.0.0", "Remove-Item \"$dir\\uninstall.exe\", \"$dir\\`$PLUGINSDIR\" -Recurse -Force", "playdqmj1.exe", [["playdqmj1.exe", "PlayDQMJ1"]]]' \
    "$work/dist/playdqmj1.json"
  accepts "Scoop: the release notes name the manifest" grep -qF "\`playdqmj1.json\`" "$scripts/../release/notes.md"
  refuses "Scoop: a tag that is not a version" "not a tag vX.Y.Z" "${run[@]}" v1.0
  "${run[@]}" v1.0.1 > "$work/dist/playdqmj1.json"
  attest "$work/dist/playdqmj1.json"
  refuses "Scoop: the manifest of another version" "does not describe the installers of v1.0.0" "${verify[@]}"
  create_files
  echo altered >> "$work/dist/$setup"
  attest "$work/dist/$setup"
  refuses "Scoop: the manifest of another installer" "does not describe the installers of v1.0.0" "${verify[@]}"
  : > "$work/dist/$setup"
  refuses "Scoop: an empty installer" "$setup is absent or empty" "${run[@]}" v1.0.0
  rm "$work/dist/$setup"
  refuses "Scoop: an absent installer" "$setup is absent or empty" "${run[@]}" v1.0.0
}

check_verification() {
  local archive="$work/dist/playdqmj1-linux-x86_64.tar.gz"
  local run=("$scripts/verify-release.sh" "$work/dist" v1.0.0 "$commit")
  create_files
  accepts "the expected attested files" "${run[@]}"
  accepts_with "SHA256SUMS covers the thirty-eight files" "38" grep -c . "$work/dist/SHA256SUMS"
  refuses "SHA256SUMS already present" "not the expected ones" "${run[@]}"
  create_files
  rm "$work/dist/playdqmj1-macos-aarch64.dmg"
  refuses "an absent file" "not the expected ones" "${run[@]}"
  create_files
  touch "$work/dist/extra"
  refuses "an extra file" "not the expected ones" "${run[@]}"
  create_files
  : > "$archive"
  refuses "an empty file" "empty or not a regular file" "${run[@]}"
  create_files
  mv "$archive" "$work/moved"
  ln -s "$work/moved" "$archive"
  refuses "a link" "empty or not a regular file" "${run[@]}"
  create_files
  echo altered >> "$archive"
  refuses "a file altered after its attestation" "is not attested by $identity" "${run[@]}"
  create_files
  attest "$archive" "${identity/release.yml/ci.yml}"
  refuses "an attestation of another workflow" "is not attested by $identity" "${run[@]}"
  attest "$archive" "${identity/v1.0.0/v0.9.0}"
  refuses "an attestation of another tag" "is not attested by $identity" "${run[@]}"
}

notes_name_the_libraries() {
  local library count=0
  while read -r library; do
    grep -qE "(^|[^A-Za-z0-9-])$library([^A-Za-z0-9-]|$)" "$1" || { echo "absent: $library" && return 1; }
    count=$((count + 1))
  done < <(sed -nE 's/^Requires: (lib(X|xkb)[A-Za-z0-9-]*)\.so.*/\1/p' "$scripts/../../packaging/linux/playdqmj1.spec")
  echo "$count"
}

check_notes() {
  local notes="$scripts/../release/notes.md" fingerprint
  accepts_with "the notes name the libraries of X11 that the packages require" "6" notes_name_the_libraries "$notes"
  fingerprint=$(gpg --batch --quiet --show-keys --with-colons "$scripts/../release/playdqmj1-release-key.asc" | awk -F: '$1 == "fpr" {print $10; exit}')
  accepts "the notes give the fingerprint of the release key" grep -qxF "\`$fingerprint\`" <(tr -d ' ' < "$notes")
  accepts "the notes accept a signature of this key only" grep -qF 'gpgv --keyring ./release.gpg SHA256SUMS.asc SHA256SUMS &&' "$notes"
}

check_draft() {
  local run verified
  create_files
  "$scripts/verify-release.sh" "$work/dist" v1.0.0 "$commit" > /dev/null
  verified=$(sha256sum < "$work/dist/SHA256SUMS" | cut -d ' ' -f 1)
  run=("$scripts/draft-release.sh" "$work/dist" v1.0.0 "$scripts/../release/notes.md" "$verified")
  : > "$work/calls"
  : > "$work/releases"
  accepts_with "a first draft" "draft created" "${run[@]}"
  accepts "the release is only a draft" grep -E '^release create v1\.0\.0 .*--draft --verify-tag ' "$work/calls"
  accepts "nothing publishes the release" test -z "$(grep -E 'release edit|--draft=false|PATCH' "$work/calls" || true)"
  echo "41 true" > "$work/releases"
  accepts_with "a former draft is replaced" "removed the former draft 41" "${run[@]}"
  echo "42 false" > "$work/releases"
  : > "$work/calls"
  refuses "a published release" "already published" "${run[@]}"
  accepts "a published release is left alone" test -z "$(grep -E 'DELETE|release create' "$work/calls" || true)"
  accepts "the notes name the version" grep -qxF "tag=v1.0.0" "$work/notes"
  accepts_with "the notes name every file to install" "12" notes_name_the_files
  accepts_with "every language of the readme links every file to install" "36" readmes_link_the_files
  accepts_with "each file is in the column of its processor" "18" readmes_sort_the_files
  accepts "every image of a readme is in the repository" readmes_hold_their_images
  echo extra > "$work/dist/extra"
  refuses "a file added after verification" "the files to publish are not the verified ones" "${run[@]}"
  rm "$work/dist/extra"
  echo altered >> "$work/dist/playdqmj1-linux-x86_64.tar.gz"
  refuses "a file altered after verification" "the files changed after verification" "${run[@]}"
  refuses "a file altered before its trial" "the files changed after verification" \
    "$scripts/try-release.sh" "$work/dist" linux-x86_64 1.0.0 "$commit"
  verified=$(cd "$work/dist" && find . -type f ! -name SHA256SUMS -printf '%P\n' | sort | xargs sha256sum --)
  echo "$verified" > "$work/dist/SHA256SUMS"
  refuses "a file altered with its checksum" "is not the one that the verification wrote" "${run[@]}"
}

notes_name_the_files() {
  local file count=0
  for file in "$work/dist"/*{deb,rpm,pkg.tar.zst,tar.gz,exe,dmg}; do
    grep -qF "\`$(basename "$file")\`" "$work/notes" || { echo "absent: $file" && return 1; }
    count=$((count + 1))
  done
  echo "$count"
}

readmes_link_the_files() {
  local root="$scripts/../.." page file count=0
  for page in README.md docs/README.fr.md docs/README.ja.md; do
    for file in "$work/dist"/*{deb,rpm,pkg.tar.zst,tar.gz,exe,dmg}; do
      grep -qF "/playdqmj1-client/releases/latest/download/$(basename "$file")\"" "$root/$page" \
        || { echo "absent from $page: $file" && return 1; }
      count=$((count + 1))
    done
  done
  echo "$count"
}

readmes_sort_the_files() {
  local root="$scripts/../.."
  awk -F '</td>' '
    !/\/releases\/latest\/download\// {next}
    $2 !~ /(amd64|x86_64)/ || $2 ~ /(arm64|aarch64)/ || $3 !~ /(arm64|aarch64)/ || $3 ~ /(amd64|x86_64)/ {print FILENAME ": " $1; bad = 1}
    {rows++}
    END {if (!bad) print rows; exit bad}
  ' "$root"/README.md "$root"/docs/README.{fr,ja}.md
}

readmes_hold_their_images() {
  local root="$scripts/../.." page image images
  for page in README.md docs/README.fr.md docs/README.ja.md; do
    images=$(grep -oE '(src|srcset)="[^":]+"' "$root/$page" | cut -d '"' -f 2 | sort -u)
    [ -n "$images" ] || { echo "no image: $page" && return 1; }
    while read -r image; do
      [ -f "$(dirname "$root/$page")/$image" ] || { echo "absent from $page: $image" && return 1; }
    done <<< "$images"
  done
}

runs() {
  jq -n --arg commit "$commit" --argjson app "$2" --arg status "$3" --arg conclusion "$4" --argjson count "$1" \
    '{check_runs: [range($count) | {head_sha: $commit, app: {id: $app}, status: $status, conclusion: $conclusion, html_url: "url"}]}' \
    > "$work/runs"
}

check_ci() {
  local run=("$scripts/require-ci.sh" "$commit")
  runs 2 15368 completed success
  accepts_with "a commit whose checks succeeded" "\"ci result\" succeeded" "${run[@]}"
  runs 0 15368 completed success
  refuses "a commit without check" "did not succeed" "${run[@]}"
  runs 1 15368 completed failure
  refuses "a failed check" "did not succeed" "${run[@]}"
  runs 1 15368 in_progress ""
  refuses "a check that is not finished" "did not succeed" "${run[@]}"
  runs 1 99 completed success
  refuses "a check written by another application" "did not succeed" "${run[@]}"
  commit=${commit//0/f} runs 1 15368 completed success
  refuses "a check of another commit" "did not succeed" "${run[@]}"
}

create_gh
check_scoop
check_verification
check_notes
check_draft
check_ci
[ "$failures" -eq 0 ]
