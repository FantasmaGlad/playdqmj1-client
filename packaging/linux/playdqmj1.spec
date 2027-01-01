Name: playdqmj1
Version: %{client_version}
Release: 1
Summary: Viewer for the models and the music of Dragon Quest Monsters Joker
License: MIT
URL: https://play.dqmj1.wiki
Requires: libEGL.so.1()(64bit)
Requires: libX11-xcb.so.1()(64bit)
Requires: libX11.so.6()(64bit)
Requires: libXcursor.so.1()(64bit)
Requires: libXi.so.6()(64bit)
Requires: libvulkan.so.1()(64bit)
Requires: libwayland-client.so.0()(64bit)
Requires: libwayland-egl.so.1()(64bit)
Requires: libxkbcommon-x11.so.0()(64bit)
Requires: libxkbcommon.so.0()(64bit)
Requires: (mesa-vulkan-drivers or libvulkan_lvp or mesa-dri-drivers or Mesa-dri)
Recommends: (mesa-vulkan-drivers or libvulkan_lvp)
Recommends: libdbus-1.so.3()(64bit)
Recommends: xdg-desktop-portal
Recommends: zenity

%description
PlayDQMJ1 renders the models and synthesizes the music of
Dragon Quest Monsters Joker from a ROM file that you own.
No game data is included.

Works: opening your ROM, viewing its models, playing its music, changing the
settings.
Not yet: battles, exploration, saves.
Planned: battles, the solo game, online matches, replays.

%install
cp --archive %{client_stage}/. %{buildroot}/

%files
%attr(0755, root, root) /usr/bin/playdqmj1
%attr(0644, root, root) /usr/share/applications/wiki.dqmj1.PlayDQMJ1.desktop
%attr(0644, root, root) /usr/share/metainfo/wiki.dqmj1.PlayDQMJ1.metainfo.xml
%dir %attr(0755, root, root) /usr/share/licenses/playdqmj1
%license %attr(0644, root, root) /usr/share/licenses/playdqmj1/LICENSE.txt
%license %attr(0644, root, root) /usr/share/licenses/playdqmj1/rust-standard-library.html

%changelog
* %{client_date} FantasmaGlad <193235053+FantasmaGlad@users.noreply.github.com> - %{client_version}-1
- Changes: https://github.com/FantasmaGlad/playdqmj1-client/releases/tag/v%{client_version}
