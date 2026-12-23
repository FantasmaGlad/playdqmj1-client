#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 3 ]; then
  echo "usage: try-linux.sh <directory of the packages> <version> <revision>" >&2
  exit 2
fi

scripts=$(dirname "$(realpath "$0")")
directory=$(realpath "$1")
version=$2
revision=$3
engine=$(command -v docker || command -v podman)
machine=$(uname -m)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

case "$machine" in
  x86_64) arch=arch architecture=amd64 ;;
  aarch64) arch=arch-arm architecture=arm64 ;;
  *) echo "ERROR: no package for $machine" >&2 && exit 1 ;;
esac
distributions=(debian ubuntu fedora opensuse "$arch" archive)

# shellcheck disable=SC2016
close_window='Xvfb "$DISPLAY" -screen 0 1280x800x24 -nolisten tcp -ac -noreset &
until xdotool getdisplaygeometry > /dev/null 2>&1; do sleep 0.1; done
openbox &
until xdotool get_num_desktops > /dev/null 2>&1; do sleep 0.1; done
touch /tmp/.X11-unix/ready
xdotool search --sync --onlyvisible --name "^PlayDQMJ1$"
touch /tmp/.X11-unix/window
while xdotool search --onlyvisible --name "^PlayDQMJ1$" windowquit; do sleep 1; done
wait'
screen=$("$engine" build --quiet --network host --target screen --file "$scripts/../../packaging/linux/Dockerfile" "$directory")

try() {
  local distribution=$1 image screens display
  image=$("$engine" build --quiet --network host --target "$distribution" --build-arg MACHINE="$machine" \
    --build-arg TARGETARCH="$architecture" --file "$scripts/../../packaging/linux/Dockerfile" "$directory")
  screens=$("$engine" volume create)
  display=$("$engine" run --detach --rm --network none --env DISPLAY=:0 \
    --volume "$screens:/tmp/.X11-unix" "$screen" bash -c "$close_window")
  # shellcheck disable=SC2064
  trap "'$engine' rm --force '$display' > /dev/null && '$engine' volume rm '$screens' > /dev/null" EXIT
  "$engine" run --rm --network none --volume "$scripts:/scripts:ro" \
    --env DISPLAY=:0 --volume "$screens:/tmp/.X11-unix" "$image" \
    /scripts/try-package.sh "$distribution" "$version" "$revision"
}

running=()
for distribution in "${distributions[@]}"; do
  try "$distribution" > "$work/$distribution" 2>&1 &
  running+=("$!")
done
failed=()
for index in "${!distributions[@]}"; do
  distribution=${distributions[index]}
  wait "${running[index]}" || failed+=("$distribution")
  sed "s/^/$distribution | /" "$work/$distribution"
done
if [ "${#failed[@]}" -gt 0 ]; then
  echo "ERROR: the package fails on ${failed[*]}" >&2
  exit 1
fi
