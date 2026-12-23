FROM docker.io/library/debian:12@sha256:b67460dbc208490b4a9bc304fbf64bdbba683ac535343686e2fe5639eeffd9e6 AS build
RUN sed -i -E -e '/^URIs:/d' -e 's|^# (http://snapshot\.debian\.org/.+)$|URIs: \1|' \
    /etc/apt/sources.list.d/debian.sources \
  && apt-get -o Acquire::Check-Valid-Until=false -o Acquire::Retries=5 update \
  && apt-get -o Acquire::Retries=5 install --yes --no-install-recommends \
    ca-certificates dpkg-dev gcc git jq libarchive-tools libasound2-dev libc6-dev pkg-config rpm zstd

FROM docker.io/library/debian:13@sha256:db311a288aef4e4e0a3c2c1de9a948150774c7a16ac449fc117c899faff8902c AS debian
ARG TARGETARCH
COPY playdqmj1_$TARGETARCH.deb /packages/
RUN apt-get update && apt-get install --yes --no-install-recommends /packages/*.deb

FROM docker.io/library/ubuntu:24.04@sha256:541f4bc68ba6724c7bbf055e3f8e9fd1be134f690a5521a22e7904249ed82f09 AS ubuntu-24.04
ARG TARGETARCH
COPY playdqmj1_$TARGETARCH.deb /packages/
RUN apt-get update && apt-get install --yes --no-install-recommends /packages/*.deb

FROM docker.io/library/ubuntu:26.04@sha256:a8417def3fc37c2d8cf513fe69ef871d415a45a27847779fae461c5047710edd AS ubuntu-26.04
ARG TARGETARCH
COPY playdqmj1_$TARGETARCH.deb /packages/
RUN apt-get update && apt-get install --yes --no-install-recommends /packages/*.deb

FROM docker.io/library/fedora:45@sha256:a7d72ba2745b100a3351087472e5ee7b2450af7cf331e7673007e3817612839c AS fedora
ARG MACHINE
COPY playdqmj1.$MACHINE.rpm /packages/
RUN dnf install --assumeyes --setopt=install_weak_deps=False /packages/*.rpm

FROM docker.io/opensuse/leap:16.0@sha256:4aabe81160354b70500ec91944ae99f8cbc6686a1846b58691e10995baeda9f8 AS opensuse
ARG MACHINE
COPY playdqmj1.$MACHINE.rpm /packages/
RUN zypper --non-interactive install --no-recommends --allow-unsigned-rpm /packages/*.rpm

FROM docker.io/library/archlinux:base-20261220.0.641360@sha256:ff915a70e9b20e35d4bd0b596df4d5955ad252c3df03b9fcc8f71890ea5ae334 AS arch-snapshot
RUN . /etc/os-release && day=${VERSION_ID%%.*} && year=${day%????} && rest=${day#????} \
  && echo "Server = https://archive.archlinux.org/repos/$year/${rest%??}/${rest#??}/\$repo/os/\$arch" \
    > /etc/pacman.d/mirrorlist

FROM arch-snapshot AS arch
COPY playdqmj1-x86_64.pkg.tar.zst /packages/
RUN pacman --sync --refresh --noconfirm && pacman --upgrade --noconfirm /packages/*.pkg.tar.zst

FROM docker.io/library/debian:13@sha256:db311a288aef4e4e0a3c2c1de9a948150774c7a16ac449fc117c899faff8902c AS arch-arm
COPY playdqmj1-aarch64.pkg.tar.zst /packages/
RUN apt-get update && apt-get install --yes --no-install-recommends libasound2t64 pacman-package-manager \
  && ln -s /proc/self/mounts /etc/mtab \
  && pacman --upgrade --noconfirm --nodeps --nodeps /packages/*.pkg.tar.zst

FROM docker.io/library/debian:13@sha256:db311a288aef4e4e0a3c2c1de9a948150774c7a16ac449fc117c899faff8902c AS archive
ARG MACHINE
COPY playdqmj1-linux-$MACHINE.tar.gz /packages/
RUN apt-get update && apt-get install --yes --no-install-recommends libasound2t64 \
  && tar --extract --gzip --file /packages/playdqmj1-linux-*.tar.gz --directory /opt

FROM docker.io/library/debian:13@sha256:db311a288aef4e4e0a3c2c1de9a948150774c7a16ac449fc117c899faff8902c AS lintian
RUN apt-get update && apt-get install --yes --no-install-recommends appstream desktop-file-utils lintian

FROM docker.io/library/fedora:45@sha256:a7d72ba2745b100a3351087472e5ee7b2450af7cf331e7673007e3817612839c AS rpmlint
RUN dnf install --assumeyes --setopt=install_weak_deps=False rpmlint

FROM docker.io/library/fedora:45@sha256:a7d72ba2745b100a3351087472e5ee7b2450af7cf331e7673007e3817612839c AS screen
RUN dnf install --assumeyes --setopt=install_weak_deps=False openbox xdotool xorg-x11-server-Xvfb

FROM arch-snapshot AS namcap
RUN pacman --sync --refresh --noconfirm namcap
