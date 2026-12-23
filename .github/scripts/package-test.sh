#!/usr/bin/env bash
set -euo pipefail

scripts=$(dirname "$(realpath "$0")")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export LD_LIBRARY_PATH="$work"
commit=0123456789abcdef0123456789abcdef01234567
binary="$work/playdqmj1"
# shellcheck source=.github/scripts/checks.sh
source "$scripts/checks.sh"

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
  accepts "Linux: a hardened binary" "${run[@]}"
  refuses "Linux: another version" "expected version 1.0.1" "${run[@]:0:3}" 1.0.1 "$commit"
  compile "${names[@]}" -no-pie -fno-pie -Wl,-z,relro,-z,now
  refuses "Linux: a fixed address" "not a position independent executable" "${run[@]}"
  compile "${names[@]}" -fPIE -pie -Wl,-z,relro,-z,lazy
  refuses "Linux: lazy binding" "RELRO is partial" "${run[@]}"
  compile "${names[@]}" -fPIE -pie -Wl,-z,norelro,-z,now
  refuses "Linux: no RELRO" "no RELRO segment" "${run[@]}"
  compile "${names[@]}" "${hardened[@]}" -Wl,-z,execstack
  refuses "Linux: an executable stack" "the stack is executable" "${run[@]}"
  compile "${names[@]}" "${hardened[@]}" -Wl,-rpath,/opt/lib
  refuses "Linux: a library search path" "carries a library search path" "${run[@]}"
  compile "${hardened[@]}" -DPATH='"/nonexistent/checkout/src/main.rs"' -DREVISION='"0123456"'
  refuses "Linux: a build path" "names the build path /nonexistent/checkout" "${run[@]}"
  compile "${hardened[@]}" -DPATH='"/build"' -DREVISION='"fedcba9"'
  refuses "Linux: another revision" "prints revision fedcba9" "${run[@]}"
  libraries=(-lasound -lgcc_s)
  compile "${hardened[@]}" "${names[@]}"
  refuses "Linux: a library the packages do not expect" "it links libasound.so.2 libc.so.6 libgcc_s.so.1, the packages declare" "${run[@]}"
  libraries=(-lasound -lgcc_s -lm)
  compile "${hardened[@]}" "${names[@]}"
  accepts "Linux: the notes name the glibc of the ceiling" \
    grep -qF "glibc $(sed -n 's/^GLIBC_CEILING=//p' "$scripts/check-binary.sh") or later" "$scripts/../release/notes.md"
  mkdir "$work/old"
  sed 's/^GLIBC_CEILING=.*/GLIBC_CEILING=2.1/' "$scripts/check-binary.sh" > "$work/old/check-binary.sh"
  chmod +x "$work/old/check-binary.sh"
  refuses "Linux: a glibc above the ceiling" "the ceiling is 2.1" "$work/old/check-binary.sh" "${run[@]:1}"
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
  accepts "Windows: a hardened binary" "${run[@]}"
  refuses "Windows: a binary of another machine" "machine 34404 is not windows-aarch64" \
    "$scripts/check-binary.sh" "$binary" windows-aarch64 1.0.0 "$commit"
  create_pe 43620 2 $((32 + 64 + 256 + 16384))
  accepts "Windows: an ARM64 binary" "$scripts/check-binary.sh" "$binary" windows-aarch64 1.0.0 "$commit"
  create_pe 34404 3 $((32 + 64 + 256 + 16384))
  refuses "Windows: a console application" "not a windowed application" "${run[@]}"
  create_pe 34404 2 $((64 + 256 + 16384))
  refuses "Windows: no high entropy ASLR" "high entropy ASLR is absent" "${run[@]}"
  create_pe 34404 2 $((32 + 256 + 16384))
  refuses "Windows: no ASLR" ": ASLR is absent" "${run[@]}"
  create_pe 34404 2 $((32 + 64 + 16384))
  refuses "Windows: no DEP" "DEP is absent" "${run[@]}"
  create_pe 34404 2 $((32 + 64 + 256))
  refuses "Windows: no Control Flow Guard" "Control Flow Guard is absent" "${run[@]}"
  create_pe 34404 2 $((32 + 64 + 256 + 16384)) VCRUNTIME140.dll
  refuses "Windows: a dynamic C runtime" "needs the Visual C++ runtime" "${run[@]}"
  create_pe 34404 2 $((32 + 64 + 256 + 16384)) 'D:\a\checkout\src\main.rs'
  refuses "Windows: a build path" 'names the build path D:\a\checkout' "${run[@]}"
  zeros 300 > "$binary"
  refuses "Windows: a file without PE header" "no PE header" "${run[@]}"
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
  accepts "macOS: the expected binary" "${run[@]}"
  create_macho MH_NOTHING "$minimum" "" ""
  refuses "macOS: a fixed address" "not a position independent executable" "${run[@]}"
  create_macho PIE 11.0 "" ""
  refuses "macOS: another minimum version" "targets macOS 11.0, Info.plist declares $minimum" "${run[@]}"
  create_macho PIE "$minimum" 'Load command 10\n      cmd LC_RPATH\n' ""
  refuses "macOS: a library search path" "carries a library search path" "${run[@]}"
  create_macho PIE "$minimum" "" '\t/opt/homebrew/lib/libfoo.dylib (compatibility version 1.0.0, current version 1.0.0)\n'
  refuses "macOS: a library outside the system" "it links /opt/homebrew/lib/libfoo.dylib" "${run[@]}"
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
  accepts "trial: the expected client" "${run[@]}"
  create_client 1.0.1+0123456 2 1 eur
  refuses "trial: another version" "expected version 1.0.0" "${run[@]}"
  create_client 1.0.0+ 2 1 eur
  refuses "trial: a build with an empty revision" "prints revision , expected $commit" "${run[@]}"
  create_client 1.0.0+dev 2 1 eur
  refuses "trial: a build without revision" "prints revision dev" "${run[@]}"
  create_client 1.0.0+0123456 0 1 eur
  refuses "trial: an accepted unknown option" "--unknown ends with code 0, expected 2" "${run[@]}"
  create_client 1.0.0+0123456 2 0 eur
  refuses "trial: an accepted wrong image" "--probe zeros.nds ends with code 0, expected 1" "${run[@]}"
  create_client 1.0.0+0123456 2 1 usa
  refuses "trial: a cartridge that is not recognized" "--probe does not recognize the cartridge" "${run[@]}"
}

check_installed() {
  local libraries=("$scripts/check-libraries.sh" "$work/installed") window=("$scripts/check-window.sh" "$work/shown" "$work/screen")
  mkdir "$work/system" "$work/screen"
  printf '#!/bin/sh\necho "libasound.so.2 (libc6,x86-64) => /lib/libasound.so.2"\necho "libX11.so.6 (libc6,x86-64) => /lib/libX11.so.6"\n' > "$work/system/ldconfig"
  chmod +x "$work/system/ldconfig"
  libraries=(env "PATH=$work/system:$PATH" "${libraries[@]}")
  printf 'a\0libasound.so.2\0libX11.so.6\0libdbus-1.so.3\0' > "$work/installed"
  accepts_with "installed: every library but the optional one" "holds its 3 libraries" "${libraries[@]}"
  printf 'a\0libasound.so.2\0libXi.so.6\0' > "$work/installed"
  refuses "installed: a library that the package does not bring" "does not bring libXi.so.6" "${libraries[@]}"
  : > "$work/installed"
  refuses "installed: a binary whose libraries are not read" "names no libasound.so.2" "${libraries[@]}"
  touch "$work/screen/X0"
  printf '#!/bin/sh\nexit 124\n' > "$work/system/timeout"
  chmod +x "$work/system/timeout"
  refuses "installed: a screen that is never ready" "the screen is not ready after 60 seconds" env "PATH=$work/system:$PATH" "${window[@]}"
  (sleep 0.5 && touch "$work/screen/ready") &
  printf '#!/bin/sh\n[ -e "%s" ] && touch "%s"\n' "$work/screen/ready" "$work/screen/window" > "$work/shown"
  chmod +x "$work/shown"
  accepts "installed: a window that opens and closes" "${window[@]}"
  rm "$work/screen/window"
  printf '#!/bin/sh\necho nothing to show\n' > "$work/shown"
  refuses "installed: a client that ends without a window" "has seen no window: nothing to show" "${window[@]}"
  printf '#!/bin/sh\ntouch "%s"\necho no device\nexit 3\n' "$work/screen/window" > "$work/shown"
  refuses "installed: a window that fails" "the window ends with code 3: no device" "${window[@]}"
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
  accepts "icon: an installer with an icon" "${run[@]}"
  refuses "icon: the icon is no longer found" "no icon to remove" "${run[@]}"
  create_installer 24 .rsrc
  refuses "icon: an installer without icon" "no icon to remove" "${run[@]}"
  create_installer 14 .data
  refuses "icon: an installer without resources" "no resource section" "${run[@]}"
  create_installer 14 .rsrc
  printf 'altered' >> "$work/setup.exe"
  refuses "icon: an altered installer" "the checksum is not where NSIS puts it" "${run[@]}"
}

check_declared_version() {
  mkdir "$work/version"
  printf '[workspace.package]\r\nversion = "1.2.3"\r\n' > "$work/version/Cargo.toml"
  accepts_with "version: a manifest with Windows line endings" "1.2.3" "$scripts/client-version.sh" "$work/version"
  printf '[package]\nname = "client"\n' > "$work/version/Cargo.toml"
  refuses "version: a manifest without version" "declares version nothing" "$scripts/client-version.sh" "$work/version"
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
  accepts "builds: two identical files" "${run[@]}"
  create_repository client.cdx.json "$checkout" ""
  refuses "builds: a file that names its directory" "in two directories differ on client.cdx.json" "${run[@]}"
  create_repository client.dmg "$checkout" "same contents"
  accepts_with "builds: two disk images with the same contents" "same files, the disk image itself differs" "${run[@]}"
  create_repository client.dmg "$checkout" "$contents"
  refuses "builds: two disk images with other contents" "hold different files in client.dmg" "${run[@]}"
  touch "$work/repository/extra"
  refuses "builds: a checkout with an untracked file" "differs from its commit" \
    "$work/repository/.github/scripts/build-release.sh" "$work/repository" "$work/target" materials "$work/dist"
  rm "$work/repository/extra"
  refuses "builds: an unknown target" "unknown target plan9-mips" \
    "$work/repository/.github/scripts/build-release.sh" "$work/repository" "$work/target" plan9-mips "$work/dist"
}

create_engine() {
  mkdir "$work/engine"
  cat > "$work/engine/docker" <<'STUB'
#!/usr/bin/env bash
set -euo pipefail
if [ "$1" = build ]; then
  echo attempt >> "${ATTEMPTS:-/dev/null}"
  [ "$(wc -l < "${ATTEMPTS:-/dev/null}")" -ge "${BUILT_AT:-0}" ] || { echo "download failed" >&2 && exit 1; }
  while [ "$#" -gt 1 ] && [ "$1" != --iidfile ]; do shift; done
  [ "$1" != --iidfile ] || echo image > "$2"
  echo image
  exit
fi
while [ "$1" != bash ]; do
  if [ "$1" = --volume ] && [ -e "${2%%:*}/config.toml" ]; then
    echo "the container reads ${2%%:*}/config.toml" >&2
    exit 1
  fi
  shift
done
[ -z "${LINTED:-}" ] || exec "$@"
STUB
  chmod +x "$work/engine/docker"
}

check_container() {
  local run=(env "PATH=$work/engine:$work/toolchain:$PATH" "CARGO_HOME=$work/cargo-home" "$scripts/debian.sh" "$scripts/../.." "$work/written" true)
  mkdir "$work/cargo-home"
  echo 'build.rustc-wrapper = "absent"' > "$work/cargo-home/config.toml"
  accepts "container: the configuration of cargo stays outside" "${run[@]}"
}

check_image() {
  local run=("PATH=$work/patient:$work/engine:$PATH" "ATTEMPTS=$work/attempts" "$scripts/build-image.sh" arch "$work")
  mkdir "$work/patient"
  printf '#!/bin/sh\n' > "$work/patient/sleep"
  chmod +x "$work/patient/sleep"
  accepts_with "image: a download that fails twice" "image" env BUILT_AT=3 "${run[@]}"
  : > "$work/attempts"
  refuses "image: the output of a download that always fails" "download failed" env BUILT_AT=9 "${run[@]}"
  accepts_with "image: the attempts end" 3 grep -c attempt "$work/attempts"
}

create_linters() {
  local tool
  for tool in dpkg-deb desktop-file-validate appstreamcli lintian rpmlint pacman namcap; do
    printf '#!/bin/sh\n' > "$work/engine/$tool"
    chmod +x "$work/engine/$tool"
  done
}

check_lint() {
  local tool run=(env LINTED=yes "PATH=$work/engine:$PATH" "$scripts/lint-packages.sh" "$work")
  create_linters
  accepts "lint: packages without a fault" "${run[@]}"
  for tool in dpkg-deb desktop-file-validate appstreamcli lintian rpmlint pacman namcap; do
    printf '#!/bin/sh\necho "%s fails" >&2\nexit 1\n' "$tool" > "$work/engine/$tool"
    refuses "lint: a failure of $tool" "a validator refuses a package" "${run[@]}"
    create_linters
  done
  printf '#!/bin/sh\necho "Error: package.tar not package or PKGBUILD" >&2\n' > "$work/engine/namcap"
  refuses "lint: a package that namcap cannot read" "a validator refuses a package" "${run[@]}"
  printf '#!/bin/sh\necho "playdqmj1 E: a fault"\n' > "$work/engine/namcap"
  refuses "lint: a fault found by namcap" "a validator refuses a package" "${run[@]}"
  printf '#!/bin/sh\necho "playdqmj1 W: a remark"\n' > "$work/engine/namcap"
  accepts "lint: a remark of namcap" "${run[@]}"
}

create_toolchain() {
  local texts="$work/sysroot/share/doc/rust"
  mkdir -p "$work/toolchain" "$texts/licenses" "$work/crates/bare" "$work/crates/whole"
  echo notices > "$texts/COPYRIGHT-library.html"
  echo "the MIT text" > "$texts/licenses/MIT.txt"
  echo "the own text" > "$work/crates/whole/LICENSE"
  printf '#!/bin/sh\necho "%s"\n' "$work/sysroot" > "$work/toolchain/rustc"
  cat > "$work/toolchain/cargo" <<STUB
#!/bin/sh
case "\$1" in
  tree) printf 'bare v1.0.0\nwhole v2.0.0\n' ;;
  metadata) cat "$work/metadata" ;;
esac
STUB
  chmod +x "$work/toolchain"/*
  jq -n --arg crates "$work/crates" '{packages: [["bare", "1.0.0"], ["whole", "2.0.0"] | {name: .[0], version: .[1],
    license: "MIT", source: "registry+index", manifest_path: "\($crates)/\(.[0])/Cargo.toml", authors: []}]}' > "$work/metadata"
}

check_licenses() {
  local run=(env "PATH=$work/toolchain:$PATH" "$scripts/licenses.sh" "$work" x86_64-unknown-linux-gnu "$work/licenses")
  accepts "licenses: the text of a crate and the common one" "${run[@]}"
  accepts_with "licenses: the file holds both" 2 grep -cE '^the (MIT|own) text$' "$work/licenses/LICENSE.txt"
  rm "$work/sysroot/share/doc/rust/licenses/MIT.txt"
  refuses "licenses: a common text that is absent" "bare 1.0.0: no license text in" "${run[@]}"
  mkdir "$work/failing"
  printf '#!/bin/sh\nexit 9\n' > "$work/failing/rustc"
  chmod +x "$work/failing/rustc"
  refuses "licenses: the command that fails is named" "rustc --print sysroot ends with code 9" env "PATH=$work/failing:$PATH" "${run[@]:2}"
}

check_trials() {
  local run=("$scripts/try-build.sh" "$work/tried" plan9-mips)
  mkdir "$work/tried"
  echo client > "$work/tried/client"
  refuses "builds: files tried once" "unknown target plan9-mips" "${run[@]}"
  refuses "builds: the same files tried again" "unknown target plan9-mips" "${run[@]}"
}

check_declared_version
create_engine
create_toolchain
check_container
check_image
check_lint
check_licenses
check_trials
check_linux
check_windows
check_macos
check_trial
check_installed
check_icon
check_builds
[ "$failures" -eq 0 ]
