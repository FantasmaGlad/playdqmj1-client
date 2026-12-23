#!/usr/bin/env bash
set -euo pipefail

scripts=$(dirname "$(realpath "$0")")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# shellcheck source=.github/scripts/checks.sh
source "$scripts/checks.sh"

create_linked_pe() {
  local stamp=$1 text=$2
  zeros 60
  little_endian 128 4
  zeros 64
  printf 'PE\0\0'
  little_endian 34404 2
  little_endian 1 2
  little_endian "$stamp" 4
  zeros 8
  little_endian 240 2
  zeros 162
  little_endian 4096 4
  little_endian 28 4
  zeros 80
  little_endian 28 4
  little_endian 4096 4
  little_endian 512 4
  little_endian 512 4
  zeros 100
  little_endian "$stamp" 4
  zeros 4
  little_endian 2 4
  little_endian "${#text}" 4
  little_endian 4124 4
  little_endian 540 4
  printf '%s' "$text"
}

check_differences() {
  local run=("$scripts/describe-difference.sh" "$work/first.exe" "$work/second.exe" windows-x86_64)
  create_linked_pe 7 RSDSa > "$work/first.exe"
  cp "$work/first.exe" "$work/second.exe"
  accepts_with "difference: two identical files" "0 bytes differ in 0 ranges" "${run[@]}"
  create_linked_pe 65545 RSDSb > "$work/second.exe"
  accepts_with "difference: the number of bytes" "5 bytes differ in 3 ranges" "${run[@]}"
  accepts_with "difference: the first positions" "offset 516 to 518: 2 bytes differ" "${run[@]}"
  accepts_with "difference: the time stamp of Windows" "header at offset 128, time stamp 65545, checksum 0" "${run[@]}"
  accepts_with "difference: the debug entry of Windows" "type 2 at offset 540, 5 bytes, time stamp 65545" "${run[@]}"
  mkdir "$work/bin"
  printf '#!/bin/sh\nprintf "Load command 10\\n     cmd LC_UUID\\n cmdsize 24\\n    uuid 0A1B\\n"\n' > "$work/bin/otool"
  chmod +x "$work/bin/otool"
  accepts_with "difference: the identifier of macOS" "LC_UUID 0A1B" env "PATH=$work/bin:$PATH" "${run[@]:0:3}" macos-aarch64
  printf 'RSDSa' >> "$work/first.exe"
  accepts_with "difference: a longer first file" "offset 545 to 549: 5 bytes only in the longer file" "${run[@]}"
  accepts_with "difference: the bytes of the longer file count" "10 bytes differ in 4 ranges" "${run[@]}"
  printf 'RSDS' > "$work/second.exe"
  printf 'RSDSa' > "$work/first.exe"
  accepts_with "difference: one more byte" "offset 4: 1 byte only in the longer file" "${run[@]:0:3}" linux-x86_64
  accepts_with "difference: a single byte" "1 byte differs in 1 range" "${run[@]:0:3}" linux-x86_64
  refuses "difference: the bytes come before a format that is not read" "1 byte differs in 1 range" "${run[@]}"
  create_linked_pe 7 RSDSa > "$work/first.exe"
  truncate --size 530 "$work/first.exe"
  cp "$work/first.exe" "$work/second.exe"
  refuses "difference: a debug entry that is cut" "debug directory at offset 512" "${run[@]}"
  rm "$work/second.exe"
  refuses "difference: an absent file" "second.exe: No such file" "${run[@]}"
}

create_disk_tools() {
  mkdir "$work/disk" "$work/image"
  echo client > "$work/image/client"
  ln -s /Applications "$work/image/Applications"
  cat > "$work/disk/hdiutil" <<'STUB'
#!/usr/bin/env bash
if [ "$1" = attach ]; then
  exec cp -R "${*: -1}/." "${*: -2:1}/"
fi
echo detach >> "$ATTEMPTS"
[ "$(wc -l < "$ATTEMPTS")" -gt "${BUSY:-0}" ] || exit 16
find "${*: -1}" -mindepth 1 -delete
STUB
  # shellcheck disable=SC2016
  printf '#!/bin/sh\n[ -z "${NO_MODE:-}" ] || exit 1\necho mode\n' > "$work/disk/stat"
  # shellcheck disable=SC2016
  printf '#!/bin/sh\n[ -z "${NO_SUM:-}" ] || exit 1\nsha256sum\n' > "$work/disk/shasum"
  printf '#!/bin/sh\n' > "$work/disk/sleep"
  chmod +x "$work/disk"/*
}

check_disk_images() {
  local tools=(env "PATH=$work/disk:$PATH" "ATTEMPTS=$work/detached" "TMPDIR=$work/points")
  local run=("$scripts/dmg-contents.sh" "$work/image") sum
  create_disk_tools
  mkdir "$work/points"
  sum=$(sha256sum < "$work/image/client")
  accepts_with "image: a file and its checksum" "mode ./client $sum" "${tools[@]}" "${run[@]}"
  accepts_with "image: a link and its destination" "mode ./Applications -> /Applications" "${tools[@]}" "${run[@]}"
  refuses "image: a checksum that fails" "image cannot be read" "${tools[@]}" NO_SUM=1 "${run[@]}"
  refuses "image: a mode that fails" "image cannot be read" "${tools[@]}" NO_MODE=1 "${run[@]}"
  refuses "image: an absent image" "absent cannot be mounted" "${tools[@]}" "${run[0]}" "$work/absent"
  accepts "image: nothing stays mounted" rmdir "$work/points"
  mkdir -p "$work/points"
  rm "$work/detached"
  accepts_with "image: a volume that is busy twice" "mode ./client $sum" "${tools[@]}" BUSY=2 "${run[@]}"
  accepts_with "image: the attempts to detach it" 3 grep -c detach "$work/detached"
  rm "$work/detached"
  accepts_with "image: a volume that stays busy has its own code" "code 3" \
    bash -c '"$@" || echo "code $?"' bash "${tools[@]}" BUSY=99 "${run[@]}"
  accepts_with "image: the attempts end" 5 grep -c detach "$work/detached"
  refuses "image: a volume that stays busy" "image stays mounted on $work/points" "${tools[@]}" BUSY=99 "${run[@]}"
}

create_repository() {
  local repository="$work/repository/.github/scripts"
  rm -rf "$work/repository" "$work/dist-differs" "$work/clients-differs"
  mkdir -p "$repository"
  cp "$scripts/build-twice.sh" "$scripts/build-release.sh" "$scripts/client-version.sh" \
    "$scripts/describe-difference.sh" "$repository/"
  # shellcheck disable=SC2016
  printf '#!/bin/sh\necho "%s" > "$2/%s"\n' "$2" "$1" > "$repository/client-sbom.sh"
  printf '#!/bin/sh\necho "%s"\n' "$3" > "$repository/dmg-contents.sh"
  create_linked_pe 7 RSDS > "$repository/client.exe"
  # shellcheck disable=SC2016
  printf '#!/bin/sh\nmkdir -p "$2/$3/release"\ncat "$1/.github/scripts/client.exe" - > "$2/$3/release/playdqmj1.exe" <<END\n%s\nEND\n' \
    "$2" > "$repository/build-client.sh"
  # shellcheck disable=SC2016
  printf '#!/bin/sh\ncp "$2" "$5/setup.exe"\n' > "$repository/package-windows.sh"
  printf '#!/bin/sh\n' | tee "$repository/check-binary.sh" > "$repository/licenses.sh"
  chmod +x "$repository"/*.sh
  printf 'version = "1.0.0"\n' > "$work/repository/Cargo.toml"
  git -C "$work/repository" init --quiet --initial-branch=main
  git -C "$work/repository" add --all
  git -C "$work/repository" -c user.name=Test -c user.email=test@example.invalid commit --quiet -m "$1"
}

check_builds() {
  local run=("$work/repository/.github/scripts/build-twice.sh" materials "$work/dist")
  # shellcheck disable=SC2016
  local checkout='$1' contents='$(cat $1)'
  create_repository client.cdx.json same ""
  accepts "builds: two identical files" "${run[@]}"
  create_repository client.cdx.json "$checkout" ""
  refuses "builds: a file that names its directory" "in two directories differ on client.cdx.json" "${run[@]}"
  create_repository client.dmg "$checkout" "same contents"
  accepts_with "builds: two disk images with the same contents" "same files, the disk image itself differs" "${run[@]}"
  create_repository client.dmg "$checkout" "$contents"
  refuses "builds: two disk images with other contents" "hold different files in client.dmg" "${run[@]}"
  # shellcheck disable=SC2016
  create_repository client.dmg "$checkout" '"; case $1 in */first/*) echo unreadable >&2; exit 1 ;; esac #'
  refuses "builds: a first disk image that cannot be read" "cannot be compared on client.dmg" "${run[@]}"
  # shellcheck disable=SC2016
  create_repository client.dmg "$checkout" '"; case $1 in */second/*) echo unreadable >&2; exit 1 ;; esac #'
  refuses "builds: a second disk image that cannot be read" "cannot be compared on client.dmg" "${run[@]}"
  accepts "builds: the disk images that are not compared are kept" test -s "$work/dist-differs/first/client.dmg" \
    -a -s "$work/dist-differs/second/client.dmg"
  create_repository client.dmg "$checkout" 'unreadable" >&2; exit 1 #'
  refuses "builds: two disk images that cannot be read" "cannot be compared on client.dmg" "${run[@]}"
}

check_file_lists() {
  local run=("$work/repository/.github/scripts/build-twice.sh" materials "$work/dist")
  rm -rf "$work/dist"
  # shellcheck disable=SC2016
  create_repository common 'same"; [ "$(basename $1)" = b ] || echo "x" > "$2/alone"; echo "same' ""
  refuses "files: one that the first build alone holds" "only the first build of" "${run[@]}"
  accepts "files: the one of the first build is kept" test -s "$work/dist-differs/first/alone" -a ! -e "$work/dist-differs/second/alone"
  # shellcheck disable=SC2016
  create_repository common 'same"; [ "$(basename $1)" = a ] || echo "x" > "$2/.alone"; echo "same' ""
  refuses "files: a hidden one that the second build alone holds" "holds .alone" "${run[@]}"
  accepts "files: the hidden one is kept" test -s "$work/dist-differs/second/.alone"
  refuses "files: a former difference" "dist-differs already exists" "${run[@]}"
  accepts "files: no output after a difference" test ! -e "$work/dist"
  create_repository .hidden same ""
  accepts "files: a hidden one on both sides" "${run[@]}"
  accepts "files: the hidden one is part of the output" test -s "$work/dist/.hidden"
  create_repository common same ""
  mkdir "$work/broken"
  printf '#!/bin/sh\nexit 2\n' > "$work/broken/cmp"
  chmod +x "$work/broken/cmp"
  refuses "files: a comparison that fails" "cannot be compared on common" env "PATH=$work/broken:$PATH" "${run[@]}"
  create_repository common same ""
  printf '#!/bin/sh\n' > "$work/repository/.github/scripts/client-sbom.sh"
  git -C "$work/repository" -c user.name=Test -c user.email=test@example.invalid commit --quiet --all -m empty
  refuses "files: two builds without a file" "hold no file" "${run[@]}"
}

check_clients() {
  local run=("$work/repository/.github/scripts/build-twice.sh" windows-x86_64 "$work/clients")
  create_repository client.cdx.json same ""
  accepts "clients: two identical ones" "${run[@]}"
  accepts "clients: the output" test -s "$work/clients/setup.exe" -a ! -e "$work/clients-differs"
  rm -r "$work/clients"
  # shellcheck disable=SC2016
  create_repository client.cdx.json '$(basename $1)' ""
  refuses "clients: two that differ" "in two directories differ on setup.exe" "${run[@]}"
  accepts "clients: those that differ are kept" test -s "$work/clients-differs/first/playdqmj1.exe" \
    -a -s "$work/clients-differs/second/playdqmj1.exe" -a -s "$work/clients-differs/second/setup.exe"
  accepts "clients: no output after a difference" test ! -e "$work/clients"
  rm -r "$work/clients-differs"
  refuses "clients: their difference" "offset 544: 1 byte differs" "${run[@]}"
}

check_release() {
  local run=("$work/repository/.github/scripts/build-release.sh" "$work/repository" "$work/target")
  create_repository client.cdx.json same ""
  touch "$work/repository/extra"
  refuses "release: a checkout with an untracked file" "differs from its commit" "${run[@]}" materials "$work/dist"
  rm "$work/repository/extra"
  refuses "release: an unknown target" "unknown target plan9-mips" "${run[@]}" plan9-mips "$work/dist"
}

check_flags() {
  local run=(env "PATH=$work/toolchain:$PATH" "$scripts/build-client.sh" "$(realpath "$scripts/../..")" "$work/target")
  mkdir "$work/toolchain"
  printf '#!/bin/sh\necho /sysroot\n' > "$work/toolchain/rustc"
  cat > "$work/toolchain/cargo" <<'STUB'
#!/bin/sh
printf '%s\n' "$CARGO_ENCODED_RUSTFLAGS" | tr '\037' '\n' | grep -v '^--remap-path-prefix=' | paste -s -d ' ' - | sed 's/.*/flags [&]/'
STUB
  chmod +x "$work/toolchain"/*
  accepts_with "flags: macOS" "flags [-Clink-arg=-Wl,-S]" "${run[@]}" aarch64-apple-darwin
  accepts_with "flags: Windows" "flags [-Ctarget-feature=+crt-static -Ccontrol-flow-guard=yes -Clink-arg=-Brepro]" \
    "${run[@]}" x86_64-pc-windows-msvc
  accepts_with "flags: Linux" "flags []" "${run[@]}" x86_64-unknown-linux-gnu
}

check_differences
check_disk_images
check_builds
check_file_lists
check_clients
check_release
check_flags
[ "$failures" -eq 0 ]
