<p align="center">
  <img src="cover.png" width="240" alt="Jaquette de Dragon Quest Monsters: Joker">
</p>

<h1 align="center">playdqmj1-client</h1>

<p align="center">
  <a href="../README.md">English</a> · <b>Français</b> · <a href="README.ja.md">日本語</a>
</p>

<p align="center">
  Les monstres et la musique de Dragon Quest Monsters: Joker, sur ordinateur et dans le navigateur, à partir de votre propre ROM.
</p>

<p align="center">
  <a href="https://play.dqmj1.wiki"><b>Jouer</b></a> ·
  <a href="https://play.dqmj1.wiki/leaderboards">Classements</a> ·
  <a href="https://play.dqmj1.wiki/status">État</a> ·
  <a href="https://security.dqmj1.wiki/fr/">Sécurité</a>
</p>

<p align="center">
  <a href="https://codeberg.org/FantasmaGlad/playdqmj1-client"><picture><source media="(prefers-color-scheme: dark)" srcset="icons/codeberg-white.svg"><img src="icons/codeberg.svg" width="16" height="16" valign="middle" alt="Codeberg"></picture></a>&nbsp;Copie de secours :&nbsp;<a href="https://codeberg.org/FantasmaGlad/playdqmj1-client">codeberg.org/FantasmaGlad/playdqmj1-client</a>
</p>

<p align="center">
  <a href="https://github.com/FantasmaGlad/playdqmj1-client/actions/workflows/ci.yml"><img src="https://github.com/FantasmaGlad/playdqmj1-client/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="../LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue" alt="Licence : MIT"></a>
</p>

## Installer

Jouez dans le navigateur sur [play.dqmj1.wiki](https://play.dqmj1.wiki), ou construisez le client pour ordinateur avec [Rust](https://rustup.rs) :

```sh
cargo install --locked --git \
  https://github.com/FantasmaGlad/playdqmj1-client \
  playdqmj1-native
playdqmj1-native --rom game.nds
```

Sous Debian et Ubuntu, installez d'abord `libasound2-dev` et `pkg-config`.

Aucune donnée du jeu n'est incluse. Apportez la ROM de votre propre exemplaire : elle reste sur votre appareil.

## Sécurité

Signaler une faille en privé : [page de signalement](https://security.dqmj1.wiki/fr/).

## Contribuer

Lisez d'abord le [guide de contribution](CONTRIBUTING.md) et le [code de conduite](CODE_OF_CONDUCT.md), en anglais.

## Autres dépôts

| Dépôt | Contenu |
| :--- | :--- |
| [playdqmj1-web](https://github.com/FantasmaGlad/playdqmj1-web) | [play.dqmj1.wiki](https://play.dqmj1.wiki) |
| [playdqmj1-server](https://github.com/FantasmaGlad/playdqmj1-server) | Serveur PvP et API publique |
| [playdqmj1-core](https://github.com/FantasmaGlad/playdqmj1-core) | Formats, combats et protocole |
| [playdqmj1-reverse](https://github.com/FantasmaGlad/playdqmj1-reverse) | Outils pour la ROM et vérification |
| [playdqmj1-security](https://github.com/FantasmaGlad/playdqmj1-security) | Signalement des failles et clés des versions |
| [playdqmj1-wiki](https://github.com/FantasmaGlad/playdqmj1-wiki) | [dqmj1.wiki](https://dqmj1.wiki) |

## Licence

MIT : [LICENSE](../LICENSE). Elle ne couvre ni la jaquette, ni le jeu Dragon Quest Monsters: Joker : tous les droits sur les deux, et sur la musique, appartiennent à ARMOR PROJECT, BIRD STUDIO, SQUARE ENIX et SUGIYAMA KOBO. PlayDQMJ1 est un projet de fans non officiel, sans lien avec SQUARE ENIX.
