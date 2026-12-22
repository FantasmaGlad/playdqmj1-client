<p align="center">
  <img src="docs/cover.png" width="240" alt="Cover art of Dragon Quest Monsters: Joker">
</p>

<h1 align="center">playdqmj1-client</h1>

<p align="center">
  <b>English</b> · <a href="docs/README.fr.md">Français</a> · <a href="docs/README.ja.md">日本語</a>
</p>

<p align="center">
  The monsters and the music of Dragon Quest Monsters: Joker, on the desktop and in the browser, from your own ROM.
</p>

<p align="center">
  <a href="https://play.dqmj1.wiki"><b>Play</b></a> ·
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

## Install

Play in the browser at [play.dqmj1.wiki](https://play.dqmj1.wiki), or build the desktop client with [Rust](https://rustup.rs):

```sh
cargo install --locked --git \
  https://github.com/FantasmaGlad/playdqmj1-client \
  playdqmj1-native
playdqmj1-native --rom game.nds
```

On Debian and Ubuntu, install `libasound2-dev` and `pkg-config` first.

No game data is included. Bring a ROM of your own copy: it stays on your device.

## Security

Report a vulnerability privately: [security policy](docs/SECURITY.md).

## Contributing

Read the [contributing guide](docs/CONTRIBUTING.md) and the [code of conduct](docs/CODE_OF_CONDUCT.md) first.

## Related

| Repository | Content |
| :--- | :--- |
| [playdqmj1-web](https://github.com/FantasmaGlad/playdqmj1-web) | [play.dqmj1.wiki](https://play.dqmj1.wiki) |
| [playdqmj1-server](https://github.com/FantasmaGlad/playdqmj1-server) | PvP server and public API |
| [playdqmj1-core](https://github.com/FantasmaGlad/playdqmj1-core) | Formats, battles and protocol |
| [playdqmj1-reverse](https://github.com/FantasmaGlad/playdqmj1-reverse) | ROM tools and verification |
| [playdqmj1-security](https://github.com/FantasmaGlad/playdqmj1-security) | Vulnerability reports and release keys |
| [playdqmj1-wiki](https://github.com/FantasmaGlad/playdqmj1-wiki) | [dqmj1.wiki](https://dqmj1.wiki) |

## License

MIT: [LICENSE](LICENSE). It covers neither the cover art nor the game Dragon Quest Monsters: Joker: all rights to both, and to the music, belong to ARMOR PROJECT, BIRD STUDIO, SQUARE ENIX and SUGIYAMA KOBO. PlayDQMJ1 is an unofficial fan project, not affiliated with SQUARE ENIX.
