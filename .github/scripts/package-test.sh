#!/usr/bin/env bash
set -euo pipefail

scripts=$(dirname "$(realpath "$0")")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export LD_LIBRARY_PATH="$work"
commit=0123456789abcdef0123456789abcdef01234567
binary="$work/playdqmj1"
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

little_endian() {
  local value=$1 count=$2
  while [ "$count" -gt 0 ]; do
    printf '%b' "\\0$(printf '%o' $((value & 255)))"
    value=$((value >> 8))
    count=$((count - 1))
  done
}

zeros() {
  head -c "$1" /dev/zero
}

compile() {
  gcc "$work/client.c" -o "$binary" "-L$work" -Wl,--no-as-needed "${libraries[@]}" "$@"
}

check_linux() {
  local run=("$scripts/check-binary.sh" "$binary" linux-x86_64 1.0.0 "$commit" /nonexistent/checkout)
  local hardened=(-fPIE -pie "-Wl,-z,relro,-z,now" "-Wl,-z,noexecstack") names=(-DPATH='"/build"' -DREVISION='"0123456"')
  local libraries=(-lasound -lgcc_s -lm)
  : > "$work/empty.c"
  gcc -shared -Wl,-soname,libasound.so.2 -o "$work/libasound.so" "$work/empty.c"
  cp "$work/libasound.so" "$work/libasound.so.2"
  # shellcheck disable=SC2016
  printf '#include <stdio.h>\nconst char *path = PATH;\nint main(void) { puts("playdqmj1 1.0.0+" REVISION); return path[0] == 0; }\n' > "$work/client.c"
  compile "${hardened[@]}" "${names[@]}"
  check "Linux: a hardened binary" accepted "${run[@]}"
  check "Linux: another version" "expected version 1.0.1" "${run[@]:0:3}" 1.0.1 "$commit"
  compile "${names[@]}" -no-pie -fno-pie -Wl,-z,relro,-z,now
  check "Linux: a fixed address" "not a position independent executable" "${run[@]}"
  compile "${names[@]}" -fPIE -pie -Wl,-z,relro,-z,lazy
  check "Linux: lazy binding" "RELRO is partial" "${run[@]}"
  compile "${names[@]}" -fPIE -pie -Wl,-z,norelro,-z,now
  check "Linux: no RELRO" "no RELRO segment" "${run[@]}"
  compile "${names[@]}" "${hardened[@]}" -Wl,-z,execstack
  check "Linux: an executable stack" "the stack is executable" "${run[@]}"
  compile "${names[@]}" "${hardened[@]}" -Wl,-rpath,/opt/lib
  check "Linux: a library search path" "carries a library search path" "${run[@]}"
  compile "${hardened[@]}" -DPATH='"/nonexistent/checkout/src/main.rs"' -DREVISION='"0123456"'
  check "Linux: a build path" "names the build path /nonexistent/checkout" "${run[@]}"
  compile "${hardened[@]}" -DPATH='"/build"' -DREVISION='"fedcba9"'
  check "Linux: another revision" "prints revision fedcba9" "${run[@]}"
  libraries=(-lasound -lgcc_s)
  compile "${hardened[@]}" "${names[@]}"
  check "Linux: a library the packages do not expect" "it links libasound.so.2 libc.so.6 libgcc_s.so.1, the packages declare" "${run[@]}"
  libraries=(-lasound -lgcc_s -lm)
  compile "${hardened[@]}" "${names[@]}"
  check "Linux: the notes name the glibc of the ceiling" accepted \
    grep -qF "glibc $(sed -n 's/^GLIBC_CEILING=//p' "$scripts/check-binary.sh") or later" "$scripts/../release/notes.md"
  mkdir "$work/old"
  sed 's/^GLIBC_CEILING=.*/GLIBC_CEILING=2.1/' "$scripts/check-binary.sh" > "$work/old/check-binary.sh"
  chmod +x "$work/old/check-binary.sh"
  check "Linux: a glibc above the ceiling" "the ceiling is 2.1" "$work/old/check-binary.sh" "${run[@]:1}"
}

create_pe() {
  local machine=$1 subsystem=$2 characteristics=$3 text=${4:-}
  {
    printf 'MZ=0\necho "playdqmj1 1.0.0+0123456"; exit\n%18s' ''
    little_endian 128 4
    zeros 64
    printf 'PE\0\0'
    little_endian "$machine" 2
    zeros 86
    little_endian "$subsystem" 2
    little_endian "$characteristics" 2
    printf '%s' "$text"
  } > "$binary"
  chmod +x "$binary"
}

check_windows() {
  local run=("$scripts/check-binary.sh" "$binary" windows-x86_64 1.0.0 "$commit" 'D:\a\checkout')
  create_pe 34404 2 $((32 + 64 + 256 + 16384))
  check "Windows: a hardened binary" accepted "${run[@]}"
  check "Windows: a binary of another machine" "machine 34404 is not windows-aarch64" \
    "$scripts/check-binary.sh" "$binary" windows-aarch64 1.0.0 "$commit"
  create_pe 43620 2 $((32 + 64 + 256 + 16384))
  check "Windows: an ARM64 binary" accepted "$scripts/check-binary.sh" "$binary" windows-aarch64 1.0.0 "$commit"
  create_pe 34404 3 $((32 + 64 + 256 + 16384))
  check "Windows: a console application" "not a windowed application" "${run[@]}"
  create_pe 34404 2 $((64 + 256 + 16384))
  check "Windows: no high entropy ASLR" "high entropy ASLR is absent" "${run[@]}"
  create_pe 34404 2 $((32 + 256 + 16384))
  check "Windows: no ASLR" ": ASLR is absent" "${run[@]}"
  create_pe 34404 2 $((32 + 64 + 16384))
  check "Windows: no DEP" "DEP is absent" "${run[@]}"
  create_pe 34404 2 $((32 + 64 + 256))
  check "Windows: no Control Flow Guard" "Control Flow Guard is absent" "${run[@]}"
  create_pe 34404 2 $((32 + 64 + 256 + 16384)) VCRUNTIME140.dll
  check "Windows: a dynamic C runtime" "needs the Visual C++ runtime" "${run[@]}"
  create_pe 34404 2 $((32 + 64 + 256 + 16384)) 'D:\a\checkout\src\main.rs'
  check "Windows: a build path" 'names the build path D:\a\checkout' "${run[@]}"
  zeros 300 > "$binary"
  check "Windows: a file without PE header" "no PE header" "${run[@]}"
}

create_macho() {
  printf '#!/bin/sh\necho "playdqmj1 1.0.0+0123456"\n' > "$binary"
  cat > "$work/bin/otool" <<STUB
#!/bin/sh
case "\$1" in
  -hv) echo "MH_MAGIC_64 ARM64 ALL 0x00 EXECUTE 19 1728 NOUNDEFS DYLDLINK TWOLEVEL $1" ;;
  -l) printf 'Load command 9\n      cmd LC_BUILD_VERSION\n  cmdsize 32\n platform 1\n    minos $2\n      sdk 26.4\n$3' ;;
  -L) printf '%s:\n\t/usr/lib/libSystem.B.dylib (compatibility version 1.0.0, current version 1.0.0)\n$4' "\$2" ;;
esac
STUB
  chmod +x "$work/bin/otool" "$binary"
}

check_macos() {
  local run=(env "PATH=$work/bin:$PATH" "$scripts/check-binary.sh" "$binary" macos-aarch64 1.0.0 "$commit") minimum
  minimum=$("$scripts/macos-minimum.sh" "$scripts/../..")
  mkdir "$work/bin"
  create_macho PIE "$minimum" "" ""
  check "macOS: the expected binary" accepted "${run[@]}"
  create_macho MH_NOTHING "$minimum" "" ""
  check "macOS: a fixed address" "not a position independent executable" "${run[@]}"
  create_macho PIE 11.0 "" ""
  check "macOS: another minimum version" "targets macOS 11.0, Info.plist declares $minimum" "${run[@]}"
  create_macho PIE "$minimum" 'Load command 10\n      cmd LC_RPATH\n' ""
  check "macOS: a library search path" "carries a library search path" "${run[@]}"
  create_macho PIE "$minimum" "" '\t/opt/homebrew/lib/libfoo.dylib (compatibility version 1.0.0, current version 1.0.0)\n'
  check "macOS: a library outside the system" "it links /opt/homebrew/lib/libfoo.dylib" "${run[@]}"
}

create_client() {
  cat > "$work/client" <<STUB
#!/bin/sh
case "\$1" in
  --version) echo "playdqmj1 $1" ;;
  --unknown) exit $2 ;;
  --probe)
    [ "\$(head -c 16 "\$2" | tail -c 4)" = AJRP ] || exit $3
    echo '{"rom_region":"$4"}'
    ;;
esac
STUB
  chmod +x "$work/client"
}

check_trial() {
  local run=("$scripts/try-client.sh" "$work/client" 1.0.0 "$commit")
  create_client 1.0.0+0123456 2 1 eur
  check "trial: the expected client" accepted "${run[@]}"
  create_client 1.0.1+0123456 2 1 eur
  check "trial: another version" "expected version 1.0.0" "${run[@]}"
  create_client 1.0.0+dev 2 1 eur
  check "trial: a build without revision" "prints revision dev" "${run[@]}"
  create_client 1.0.0+0123456 0 1 eur
  check "trial: an accepted unknown option" "--unknown ends with code 0, expected 2" "${run[@]}"
  create_client 1.0.0+0123456 2 0 eur
  check "trial: an accepted wrong image" "--probe zeros.nds ends with code 0, expected 1" "${run[@]}"
  create_client 1.0.0+0123456 2 1 usa
  check "trial: a cartridge that is not recognized" "--probe does not recognize the cartridge" "${run[@]}"
}

create_installer() {
  local kind=$1 section=$2
  {
    zeros 60
    little_endian 128 4
    zeros 70
    little_endian 1 2
    zeros 16
    printf '%s' "$section"
    zeros $((20 - ${#section}))
    little_endian 600 4
    zeros 438
    little_endian 2 2
    little_endian 3 8
    little_endian "$kind" 8
  } > "$work/unsealed"
  tail -c +513 "$work/unsealed" | gzip -1 -n | tail -c 8 | head -c 4 > "$work/checksum"
  cat "$work/unsealed" "$work/checksum" > "$work/setup.exe"
}

check_icon() {
  local run=("$scripts/remove-icon.sh" "$work/setup.exe")
  create_installer 14 .rsrc
  check "icon: an installer with an icon" accepted "${run[@]}"
  check "icon: the icon is no longer found" "no icon to remove" "${run[@]}"
  create_installer 24 .rsrc
  check "icon: an installer without icon" "no icon to remove" "${run[@]}"
  create_installer 14 .data
  check "icon: an installer without resources" "no resource section" "${run[@]}"
  create_installer 14 .rsrc
  printf 'altered' >> "$work/setup.exe"
  check "icon: an altered installer" "the checksum is not where NSIS puts it" "${run[@]}"
}

check_declared_version() {
  mkdir "$work/version"
  printf '[workspace.package]\r\nversion = "1.2.3"\r\n' > "$work/version/Cargo.toml"
  check "version: a manifest with Windows line endings" "accepted 1.2.3" "$scripts/client-version.sh" "$work/version"
  printf '[package]\nname = "client"\n' > "$work/version/Cargo.toml"
  check "version: a manifest without version" "declares version nothing" "$scripts/client-version.sh" "$work/version"
}

create_repository() {
  local repository="$work/repository/.github/scripts"
  rm -rf "$work/repository"
  mkdir -p "$repository"
  cp "$scripts/build-twice.sh" "$scripts/build-release.sh" "$scripts/client-version.sh" "$repository/"
  # shellcheck disable=SC2016
  printf '#!/bin/sh\necho "%s" > "$2/%s"\n' "$2" "$1" > "$repository/client-sbom.sh"
  printf '#!/bin/sh\necho "%s"\n' "$3" > "$repository/dmg-contents.sh"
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
  check "builds: two identical files" accepted "${run[@]}"
  create_repository client.cdx.json "$checkout" ""
  check "builds: a file that names its directory" "in two directories differ on client.cdx.json" "${run[@]}"
  create_repository client.dmg "$checkout" "same contents"
  check "builds: two disk images with the same contents" "same files, the disk image itself differs" "${run[@]}"
  create_repository client.dmg "$checkout" "$contents"
  check "builds: two disk images with other contents" "hold different files in client.dmg" "${run[@]}"
  touch "$work/repository/extra"
  check "builds: a checkout with an untracked file" "differs from its commit" \
    "$work/repository/.github/scripts/build-release.sh" "$work/repository" "$work/target" materials "$work/dist"
  rm "$work/repository/extra"
  check "builds: an unknown target" "unknown target plan9-mips" \
    "$work/repository/.github/scripts/build-release.sh" "$work/repository" "$work/target" plan9-mips "$work/dist"
}

check_declared_version
check_linux
check_windows
check_macos
check_trial
check_icon
check_builds
[ "$failures" -eq 0 ]
