#!/usr/bin/env bash
set -euo pipefail

scripts=$(dirname "$(realpath "$0")")
# shellcheck source=.github/scripts/release-bench.sh
source "$scripts/release-bench.sh" playdqmj1-client
# shellcheck source=.github/scripts/checks.sh
source "$scripts/checks.sh"
printf '#!/bin/sh\n' > "$work/bin/docker"
chmod +x "$work/bin/docker"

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
  local run=("$scripts/verify-release.sh" "$work/dist" v1.0.0 "$commit")
  create_files
  accepts "the expected attested files" "${run[@]}"
  accepts_with "SHA256SUMS covers the thirty-eight files" "38" grep -c . "$work/dist/SHA256SUMS"
  refuses "SHA256SUMS already present" "not the expected ones" "${run[@]}"
  create_files
  rm "$work/dist/playdqmj1-macos-aarch64.dmg"
  refuses "an absent file" "not the expected ones" "${run[@]}"
  create_files
  echo altered >> "$work/dist/playdqmj1-linux-x86_64.tar.gz"
  refuses "a file altered after its attestation" "is not attested by $identity" "${run[@]}"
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
  accepts_with "the notes name the libraries of X11 that the packages require" "6" notes_name_the_libraries "$scripts/../release/notes.md"
}

check_draft() {
  local verified
  create_files
  "$scripts/verify-release.sh" "$work/dist" v1.0.0 "$commit" > /dev/null
  verified=$(sha256sum < "$work/dist/SHA256SUMS" | cut -d ' ' -f 1)
  : > "$work/releases"
  accepts_with "a first draft" "draft created" \
    "$scripts/draft-release.sh" "$work/dist" v1.0.0 "$scripts/../release/notes.md" "$verified"
  accepts "the notes name the version" grep -qxF "tag=v1.0.0" "$work/notes"
  accepts_with "the notes name every file to install" "12" notes_name_the_files
  accepts_with "every language of the readme links every file to install" "36" readmes_link_the_files
  accepts_with "each file is in the column of its processor" "18" readmes_sort_the_files
  accepts "every image of a readme is in the repository" readmes_hold_their_images
  echo altered >> "$work/dist/playdqmj1-linux-x86_64.tar.gz"
  refuses "a file altered before its trial" "the files changed after verification" \
    "$scripts/try-release.sh" "$work/dist" linux-x86_64 1.0.0 "$commit"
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

check_scoop
check_verification
check_notes
check_draft
[ "$failures" -eq 0 ]
