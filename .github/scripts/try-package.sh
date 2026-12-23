#!/usr/bin/env bash
set -euo pipefail
shopt -s dotglob globstar nocaseglob nullglob

if [ "$#" -ne 3 ]; then
  echo "usage: try-package.sh <distribution> <version> <revision>" >&2
  exit 2
fi

scripts=$(dirname "$(realpath "$0")")
distribution=$1
prefix=/usr
client=playdqmj1

case "$distribution" in
  debian | ubuntu) remove=(apt-get remove --yes playdqmj1) ;;
  fedora | opensuse) remove=(rpm --erase playdqmj1) ;;
  arch | arch-arm) remove=(pacman --remove --noconfirm playdqmj1) ;;
  archive)
    prefix=$(echo /opt/playdqmj1-linux-*)
    client="$prefix/bin/playdqmj1"
    remove=(rm --recursive "$prefix")
    ;;
  *) echo "ERROR: unknown distribution $distribution" >&2 && exit 2 ;;
esac

check_libraries() {
  local known library
  known=$(ldconfig -p)
  while read -r library; do
    grep -qF "$library " <<< "$known" || { echo "ERROR: the package does not bring $library" >&2; exit 1; }
  done < <(grep -aoE 'lib[A-Za-z0-9_+-]+\.so\.[0-9]+' "$prefix/bin/playdqmj1" | sed 's/.*lib/lib/' | sort -u \
    | grep -vxF libdbus-1.so.3)
}

check_window() {
  local home code=0
  home=$(mktemp -d)
  timeout 60 bash -c 'until [ -S /tmp/.X11-unix/X0 ]; do sleep 0.1; done'
  HOME="$home" timeout 60 "$client" > "$home/output" 2>&1 || code=$?
  [ "$code" -eq 0 ] || { echo "ERROR: the window ends with code $code: $(cat "$home/output")" >&2; exit 1; }
  echo "$client: its window opens and closes"
}

for file in bin/playdqmj1 share/applications/wiki.dqmj1.PlayDQMJ1.desktop share/metainfo/wiki.dqmj1.PlayDQMJ1.metainfo.xml; do
  [ -s "$prefix/$file" ] || { echo "ERROR: $prefix/$file is absent" >&2; exit 1; }
done
"$scripts/try-client.sh" "$client" "$2" "$3"
case "$distribution" in
  arch-arm | archive) ;;
  *)
    check_libraries
    check_window
    ;;
esac
"${remove[@]}"
left=(/{etc,home,opt,root,srv,usr,var}/**/*dqmj1*)
[ "${#left[@]}" -eq 0 ] || { echo "ERROR: the removal leaves ${left[*]}" >&2; exit 1; }
echo "$distribution: installed, tried and removed"
