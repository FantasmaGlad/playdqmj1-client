<p align="center">
  <img src="docs/cover.png" width="240" alt="Cover art of Dragon Quest Monsters Joker">
</p>

<h1 align="center">playdqmj1-client</h1>

<p align="center">
  <b>English</b> · <a href="docs/README.fr.md">Français</a> · <a href="docs/README.ja.md">日本語</a>
</p>

<p align="center">
  Dragon Quest Monsters Joker (Nintendo DS), in a native engine written in Rust for PC and browser. Today, a viewer for its models and its music, from your own ROM.
</p>

<p align="center">
  Works: opens your ROM, shows its models, plays its music, settings.<br>
  Not yet: battles, exploration, saves.<br>
  Planned: battles, the solo game, online matches, replays.
</p>

<p align="center">
  <a href="https://play.dqmj1.wiki"><b>Open the viewer</b></a> ·
  <a href="https://play.dqmj1.wiki/leaderboards">Leaderboards</a> ·
  <a href="https://play.dqmj1.wiki/status">Status</a> ·
  <a href="docs/SECURITY.md">Security</a>
</p>

<p align="center">
  <a href="https://codeberg.org/FantasmaGlad/playdqmj1-client"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/icons/codeberg-white.svg"><img src="docs/icons/codeberg.svg" width="16" height="16" valign="middle" alt="Codeberg"></picture></a>&nbsp;Backup copy:&nbsp;<a href="https://codeberg.org/FantasmaGlad/playdqmj1-client">codeberg.org/FantasmaGlad/playdqmj1-client</a>
</p>

<p align="center">
  <a href="https://github.com/FantasmaGlad/playdqmj1-client/actions/workflows/ci.yml"><img src="https://github.com/FantasmaGlad/playdqmj1-client/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue" alt="License: MIT"></a>
</p>

No game data is included: bring a ROM of your own copy, it stays on your device.

## Download

<table>
<tr><th align="left">System</th><th align="left">x86_64</th><th align="left">ARM64</th></tr>
<tr><td><img src="docs/icons/debian.svg" width="20" height="20" valign="middle" alt="Debian">&nbsp;<b>Debian,&nbsp;Ubuntu</b></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1_amd64.deb"><code>.deb</code></a></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1_arm64.deb"><code>.deb</code></a></td></tr>
<tr><td><img src="docs/icons/fedora.svg" width="20" height="20" valign="middle" alt="Fedora">&nbsp;<b>Fedora,&nbsp;openSUSE</b></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1.x86_64.rpm"><code>.rpm</code></a></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1.aarch64.rpm"><code>.rpm</code></a></td></tr>
<tr><td><img src="docs/icons/arch.svg" width="20" height="20" valign="middle" alt="Arch Linux">&nbsp;<b>Arch</b></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1-x86_64.pkg.tar.zst"><code>.pkg</code></a></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1-aarch64.pkg.tar.zst"><code>.pkg</code></a></td></tr>
<tr><td><img src="docs/icons/gentoo.svg" width="20" height="20" valign="middle" alt="Gentoo">&nbsp;<b>Gentoo</b></td><td colspan="2" align="center"><a href="https://github.com/FantasmaGlad/playdqmj1-overlay">Portage</a></td></tr>
<tr><td><img src="docs/icons/linux.svg" width="20" height="20" valign="middle" alt="Linux">&nbsp;<b>Any&nbsp;Linux</b></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1-linux-x86_64.tar.gz"><code>.tar.gz</code></a></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1-linux-aarch64.tar.gz"><code>.tar.gz</code></a></td></tr>
<tr><td><img src="docs/icons/windows.svg" width="20" height="20" valign="middle" alt="Windows">&nbsp;<b>Windows</b></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1-windows-x86_64-setup.exe"><code>.exe</code></a></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1-windows-aarch64-setup.exe"><code>.exe</code></a></td></tr>
<tr><td><img src="docs/icons/apple.svg" width="20" height="20" valign="middle" alt="Apple">&nbsp;<b>macOS</b></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1-macos-x86_64.dmg"><code>.dmg</code></a></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1-macos-aarch64.dmg"><code>.dmg</code></a></td></tr>
<tr><td><b>Browser</b></td><td colspan="2" align="center"><a href="https://play.dqmj1.wiki">Open the viewer</a></td></tr>
</table>

[packages.dqmj1.wiki](https://packages.dqmj1.wiki) gives the commands that install the client and keep it up to date, from signed repositories with APT, DNF, Zypper and pacman, and with Portage, Homebrew and Scoop.

Linux needs glibc&nbsp;2.34 or later and a Vulkan or OpenGL driver, Windows needs Windows&nbsp;10 or later, macOS needs macOS&nbsp;14.2 or later. The notes of each [release](https://github.com/FantasmaGlad/playdqmj1-client/releases/latest) give the commands that check a file with the [release key](https://security.dqmj1.wiki).

## Contributing

Read the [contributing guide](docs/CONTRIBUTING.md) and the [code of conduct](docs/CODE_OF_CONDUCT.md) first.

## Related

| Repository | Content |
| :--- | :--- |
| [playdqmj1-web](https://github.com/FantasmaGlad/playdqmj1-web) | [play.dqmj1.wiki](https://play.dqmj1.wiki) |
| [playdqmj1-server](https://github.com/FantasmaGlad/playdqmj1-server) | PvP server and public API |
| [playdqmj1-core](https://github.com/FantasmaGlad/playdqmj1-core) | Formats, battles and protocol |
| [playdqmj1-reverse](https://github.com/FantasmaGlad/playdqmj1-reverse) | ROM tools and verification |
| [playdqmj1-decomp](https://github.com/FantasmaGlad/playdqmj1-decomp) | [reverse.dqmj1.wiki](https://reverse.dqmj1.wiki) |
| [playdqmj1-music](https://github.com/FantasmaGlad/playdqmj1-music) | [music.dqmj1.wiki](https://music.dqmj1.wiki) |
| [playdqmj1-packages](https://github.com/FantasmaGlad/playdqmj1-packages) | [packages.dqmj1.wiki](https://packages.dqmj1.wiki) |
| [playdqmj1-security](https://github.com/FantasmaGlad/playdqmj1-security) | Vulnerability reports and release keys |
| [playdqmj1-wiki](https://github.com/FantasmaGlad/playdqmj1-wiki) | [dqmj1.wiki](https://dqmj1.wiki) |

## License

MIT: [LICENSE](LICENSE). It covers neither the cover art nor the game Dragon Quest Monsters Joker. All rights to both, and to the music, belong to ARMOR PROJECT, BIRD STUDIO, SQUARE ENIX and SUGIYAMA KOBO. PlayDQMJ1 is an unofficial fan project, not affiliated with SQUARE ENIX. The logos belong to their owners.
