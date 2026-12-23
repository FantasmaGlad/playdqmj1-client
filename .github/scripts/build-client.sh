#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 3 ]; then
  echo "usage: build-client.sh <checkout> <target directory> <target triple>" >&2
  exit 2
fi

checkout=$1
target_directory=$2
triple=$3
cargo_home=${CARGO_HOME:-$HOME/.cargo}
sysroot=$(cd "$checkout" && rustc --print sysroot)

native() {
  if command -v cygpath > /dev/null; then
    cygpath --windows "$1"
  else
    echo "$1"
  fi
}

flags=(
  "--remap-path-prefix=$(native "$checkout")=build"
  "--remap-path-prefix=$(native "$target_directory")=target"
  "--remap-path-prefix=$(native "$cargo_home")=cargo"
  "--remap-path-prefix=$(native "$sysroot")=rust"
)
case "$triple" in
  *-windows-msvc)
    flags+=(-Ctarget-feature=+crt-static -Ccontrol-flow-guard=yes -Clink-arg=-Brepro)
    export MSYS2_ENV_CONV_EXCL=CARGO_ENCODED_RUSTFLAGS
    ;;
  *-apple-darwin)
    flags+=("-Clink-arg=-Wl,-S")
    MACOSX_DEPLOYMENT_TARGET=$("$checkout/.github/scripts/macos-minimum.sh" "$checkout")
    export MACOSX_DEPLOYMENT_TARGET
    ;;
esac

unset RUSTFLAGS CARGO_BUILD_RUSTFLAGS
export RUSTC_WRAPPER='' RUSTC_WORKSPACE_WRAPPER=''
CARGO_ENCODED_RUSTFLAGS=$(IFS=$'\x1f' && echo "${flags[*]}")
SOURCE_DATE_EPOCH=$(git -C "$checkout" log -1 --format=%ct)
export CARGO_ENCODED_RUSTFLAGS SOURCE_DATE_EPOCH CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_STRIP=symbols

(cd "$checkout" && cargo build --release --locked --package playdqmj1-native --bin playdqmj1 \
  --target "$triple" --target-dir "$target_directory")
