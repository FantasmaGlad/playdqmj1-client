#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 5 ]; then
  echo "usage: package-macos.sh <checkout> <binary> <target> <licenses directory> <output directory>" >&2
  exit 2
fi

checkout=$1
binary=$2
licenses=$4
image="$5/playdqmj1-$3.dmg"
version=$("$checkout/.github/scripts/client-version.sh" "$checkout")
export TZ=UTC
date=$(git -C "$checkout" log -1 --format=%cd --date=format-local:%Y%m%d%H%M.%S)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
volume="$work/PlayDQMJ1"
contents="$volume/PlayDQMJ1.app/Contents"

create_image() {
  local attempt
  for attempt in 1 2 3; do
    if hdiutil create -quiet -ov -volname PlayDQMJ1 -srcfolder "$volume" -fs HFS+ -format UDZO "$image"; then
      return
    fi
    echo "hdiutil create failed, attempt $attempt of 3" >&2
    sleep 10
  done
  return 1
}

mkdir -p "$contents/MacOS" "$contents/Resources" "$5"
install -m 0755 "$binary" "$contents/MacOS/playdqmj1"
install -m 0644 "$licenses/LICENSE.txt" "$licenses/rust-standard-library.html" "$contents/Resources/"
sed "s/@VERSION@/$version/" "$checkout/packaging/macos/Info.plist" > "$contents/Info.plist"
plutil -lint "$contents/Info.plist"
codesign --force --sign - --timestamp=none "$volume/PlayDQMJ1.app"
codesign --verify --deep --strict "$volume/PlayDQMJ1.app"
ln -s /Applications "$volume/Applications"
find "$volume" -exec touch -h -t "$date" {} +
create_image
hdiutil verify -quiet "$image"
