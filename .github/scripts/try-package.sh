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
  debian | ubuntu-*) remove=(apt-get remove --yes playdqmj1) ;;
  fedora | opensuse) remove=(rpm --erase playdqmj1) ;;
  arch | arch-arm) remove=(pacman --remove --noconfirm playdqmj1) ;;
  archive)
    prefix=$(echo /opt/playdqmj1-linux-*)
    client="$prefix/bin/playdqmj1"
    remove=(rm --recursive "$prefix")
    ;;
  *) echo "ERROR: unknown distribution $distribution" >&2 && exit 2 ;;
esac

if [[ "$distribution" = ubuntu-* ]]; then
  installed=$(sed -n 's/^VERSION_ID="\(.*\)"$/ubuntu-\1/p' /etc/os-release)
  [ "$installed" = "$distribution" ] || { echo "ERROR: $distribution is tried on $installed" >&2; exit 1; }
fi
for file in bin/playdqmj1 share/applications/wiki.dqmj1.PlayDQMJ1.desktop share/metainfo/wiki.dqmj1.PlayDQMJ1.metainfo.xml; do
  [ -s "$prefix/$file" ] || { echo "ERROR: $prefix/$file is absent" >&2; exit 1; }
done
grep -qE "<release version=\"${2//./\\.}\" date=\"[0-9]{4}-[0-9]{2}-[0-9]{2}\">" "$prefix/share/metainfo/wiki.dqmj1.PlayDQMJ1.metainfo.xml" \
  || { echo "ERROR: the metadata do not name version $2 with its date" >&2; exit 1; }
"$scripts/try-client.sh" "$client" "$2" "$3"
case "$distribution" in
  arch-arm | archive) ;;
  *)
    "$scripts/check-libraries.sh" "$prefix/bin/playdqmj1"
    "$scripts/check-window.sh" "$client" /tmp/.X11-unix
    ;;
esac
"${remove[@]}"
left=(/{etc,home,opt,root,srv,usr,var}/**/*dqmj1*)
[ "${#left[@]}" -eq 0 ] || { echo "ERROR: the removal leaves ${left[*]}" >&2; exit 1; }
echo "$distribution: installed, tried and removed"
