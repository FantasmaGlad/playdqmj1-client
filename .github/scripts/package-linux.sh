#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 5 ]; then
  echo "usage: package-linux.sh <checkout> <binary> <target> <licenses directory> <output directory>" >&2
  exit 2
fi

checkout=$1
binary=$2
arch=${3#linux-}
licenses=$4
out=$(realpath "$5")
model="$checkout/packaging/linux"
version=$("$checkout/.github/scripts/client-version.sh" "$checkout")
SOURCE_DATE_EPOCH=$(git -C "$checkout" log -1 --format=%ct)
export SOURCE_DATE_EPOCH LC_ALL=C
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

case "$arch" in
  x86_64) debian=amd64 ;;
  aarch64) debian=arm64 ;;
  *) echo "ERROR: no Linux package for $arch" >&2 && exit 1 ;;
esac

stage() {
  local prefix=$1 documents=$2
  install -D -m 0755 "$binary" "$prefix/bin/playdqmj1"
  install -D -m 0644 -t "$prefix/share/applications" "$model/wiki.dqmj1.PlayDQMJ1.desktop"
  install -D -m 0644 -t "$prefix/share/metainfo" "$model/wiki.dqmj1.PlayDQMJ1.metainfo.xml"
  sed --in-place -e "s/@VERSION@/$version/" -e "s/@DATE@/$(date --utc --date="@$SOURCE_DATE_EPOCH" +%F)/" \
    "$prefix/share/metainfo/wiki.dqmj1.PlayDQMJ1.metainfo.xml"
  install -D -m 0644 -t "$prefix/share/$documents" "$licenses/LICENSE.txt" "$licenses/rust-standard-library.html"
  chmod -R u=rwX,go=rX "$prefix"
}

deterministic_tar() {
  local directory=$1
  shift
  (cd "$directory" && find "$@" -print0 | sort -z | tar --create --no-recursion --null --files-from=- \
    --format=ustar --owner=root:0 --group=root:0 --mtime="@$SOURCE_DATE_EPOCH")
}

copyright() {
  printf 'PlayDQMJ1, https://github.com/FantasmaGlad/playdqmj1-client\n\n'
  cat "$checkout/LICENSE"
  printf '\nLICENSE.txt and rust-standard-library.html hold the licenses of the software it is made of.\n'
}

changelog() {
  printf 'playdqmj1 (%s-1) stable; urgency=medium\n\n' "$version"
  printf '  * https://github.com/FantasmaGlad/playdqmj1-client/releases/tag/v%s\n\n' "$version"
  printf ' -- FantasmaGlad <193235053+FantasmaGlad@users.noreply.github.com>  %s\n' \
    "$(date --utc --rfc-email --date="@$SOURCE_DATE_EPOCH")"
}

package_archive() {
  local name="playdqmj1-linux-$arch"
  stage "$work/archive/$name" doc/playdqmj1
  deterministic_tar "$work/archive" "$name" | gzip -9 -n > "$out/$name.tar.gz"
}

package_deb() {
  local root="$work/deb" documents="$work/deb/usr/share/doc/playdqmj1" linked
  stage "$root/usr" doc/playdqmj1
  copyright > "$documents/copyright"
  changelog | gzip -9 -n > "$documents/changelog.Debian.gz"
  mkdir -p "$work/source/debian" "$root/DEBIAN"
  printf 'Source: playdqmj1\n\nPackage: playdqmj1\nArchitecture: any\n' > "$work/source/debian/control"
  linked=$(cd "$work/source" && dpkg-shlibdeps -O -e"$root/usr/bin/playdqmj1" | sed -n 's/^shlibs:Depends=//p')
  (cd "$root" && find usr -type f -print0 | sort -z | xargs -0 md5sum) > "$root/DEBIAN/md5sums"
  sed -e "s/@VERSION@/$version/" -e "s/@ARCHITECTURE@/$debian/" -e "s/@LINKED@/$linked/" \
    -e "s/@KIB@/$(du --summarize --apparent-size --block-size=1K "$root/usr" | cut -f 1)/" "$model/control" > "$root/DEBIAN/control"
  chmod 0644 "$root/DEBIAN"/* "$documents"/*
  dpkg-deb --root-owner-group -Zxz --build "$root" "$out/playdqmj1_$debian.deb" > /dev/null
}

package_rpm() {
  stage "$work/rpm/stage/usr" licenses/playdqmj1
  rpmbuild --quiet -bb --target "$arch-linux" --define "_topdir $work/rpm/build" --define "_buildhost localhost" \
    --define "client_version $version" --define "client_stage $work/rpm/stage" --define "debug_package %{nil}" \
    --define "client_date $(date --utc --date="@$SOURCE_DATE_EPOCH" '+%a %b %d %Y')" \
    --define "__os_install_post %{nil}" --define "_build_id_links none" --define "_binary_payload w9.xzdio" \
    --define "use_source_date_epoch_as_buildtime 1" --define "clamp_mtime_to_source_date_epoch 1" "$model/playdqmj1.spec"
  mv "$work/rpm/build/RPMS/$arch/playdqmj1-$version-1.$arch.rpm" "$out/playdqmj1.$arch.rpm"
}

package_arch() {
  local root="$work/arch"
  stage "$root/usr" licenses/playdqmj1
  sed -e "s/@VERSION@/$version/" -e "s/@ARCHITECTURE@/$arch/" -e "s/@DATE@/$SOURCE_DATE_EPOCH/" \
    -e "s/@BYTES@/$(du --summarize --apparent-size --bytes "$root/usr" | cut -f 1)/" "$model/PKGINFO" > "$root/.PKGINFO"
  chmod 0644 "$root/.PKGINFO"
  find "$root" -exec touch --no-dereference --date="@$SOURCE_DATE_EPOCH" {} +
  (cd "$root" && find .PKGINFO usr -print0 | sort -z | bsdtar --create --no-recursion --null --files-from - --file - \
    --format mtree --options '!all,use-set,type,uid,gid,mode,time,size,sha256,link' --uid 0 --gid 0 | gzip -9 -n > .MTREE)
  deterministic_tar "$root" .MTREE .PKGINFO usr | zstd -19 --quiet --threads=1 > "$out/playdqmj1-$arch.pkg.tar.zst"
}

package_archive
package_deb
package_rpm
package_arch
