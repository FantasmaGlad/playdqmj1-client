<p align="center">
  <img src="cover.png" width="240" alt="Jaquette de Dragon Quest Monsters Joker">
</p>

<h1 align="center">playdqmj1-client</h1>

<p align="center">
  <a href="../README.md">English</a> · <b>Français</b> · <a href="README.ja.md">日本語</a>
</p>

<p align="center">
  Dragon Quest Monsters Joker (Nintendo DS), dans un moteur natif écrit en Rust pour PC et navigateur. Aujourd'hui, une visionneuse de ses modèles et de sa musique, à partir de votre propre ROM.
</p>

<p align="center">
  Marche : ouvre votre ROM, montre ses modèles, joue sa musique, réglages.<br>
  Pas encore : combats, exploration, sauvegardes.<br>
  Prévu : combats, jeu en solo, matchs en ligne, rediffusions.
</p>

<p align="center">
  <a href="https://play.dqmj1.wiki/fr/"><b>Ouvrir la visionneuse</b></a> ·
  <a href="https://play.dqmj1.wiki/fr/leaderboards">Classements</a> ·
  <a href="https://play.dqmj1.wiki/fr/status">État</a> ·
  <a href="https://security.dqmj1.wiki/fr/">Sécurité</a>
</p>

<p align="center">
  <a href="https://codeberg.org/FantasmaGlad/playdqmj1-client"><picture><source media="(prefers-color-scheme: dark)" srcset="icons/codeberg-white.svg"><img src="icons/codeberg.svg" width="16" height="16" valign="middle" alt="Codeberg"></picture></a>&nbsp;Copie de secours :&nbsp;<a href="https://codeberg.org/FantasmaGlad/playdqmj1-client">codeberg.org/FantasmaGlad/playdqmj1-client</a>
</p>

<p align="center">
  <a href="https://github.com/FantasmaGlad/playdqmj1-client/actions/workflows/ci.yml"><img src="https://github.com/FantasmaGlad/playdqmj1-client/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="../LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue" alt="Licence : MIT"></a>
</p>

Aucune donnée du jeu n'est incluse : apportez la ROM de votre propre exemplaire, elle reste sur votre appareil.

## Télécharger

<table>
<tr><th align="left">Système</th><th align="left">x86_64</th><th align="left">ARM64</th></tr>
<tr><td><img src="icons/debian.svg" width="20" height="20" valign="middle" alt="Debian">&nbsp;<b>Debian,&nbsp;Ubuntu</b></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1_amd64.deb"><code>.deb</code></a></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1_arm64.deb"><code>.deb</code></a></td></tr>
<tr><td><img src="icons/fedora.svg" width="20" height="20" valign="middle" alt="Fedora">&nbsp;<b>Fedora,&nbsp;openSUSE</b></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1.x86_64.rpm"><code>.rpm</code></a></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1.aarch64.rpm"><code>.rpm</code></a></td></tr>
<tr><td><img src="icons/arch.svg" width="20" height="20" valign="middle" alt="Arch Linux">&nbsp;<b>Arch</b></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1-x86_64.pkg.tar.zst"><code>.pkg</code></a></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1-aarch64.pkg.tar.zst"><code>.pkg</code></a></td></tr>
<tr><td><img src="icons/gentoo.svg" width="20" height="20" valign="middle" alt="Gentoo">&nbsp;<b>Gentoo</b></td><td colspan="2" align="center"><a href="https://github.com/FantasmaGlad/playdqmj1-overlay">Portage</a></td></tr>
<tr><td><img src="icons/linux.svg" width="20" height="20" valign="middle" alt="Linux">&nbsp;<b>Tout&nbsp;Linux</b></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1-linux-x86_64.tar.gz"><code>.tar.gz</code></a></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1-linux-aarch64.tar.gz"><code>.tar.gz</code></a></td></tr>
<tr><td><img src="icons/windows.svg" width="20" height="20" valign="middle" alt="Windows">&nbsp;<b>Windows</b></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1-windows-x86_64-setup.exe"><code>.exe</code></a></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1-windows-aarch64-setup.exe"><code>.exe</code></a></td></tr>
<tr><td><img src="icons/apple.svg" width="20" height="20" valign="middle" alt="Apple">&nbsp;<b>macOS</b></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1-macos-x86_64.dmg"><code>.dmg</code></a></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1-macos-aarch64.dmg"><code>.dmg</code></a></td></tr>
<tr><td><b>Navigateur</b></td><td colspan="2" align="center"><a href="https://play.dqmj1.wiki/fr/">Ouvrir la visionneuse</a></td></tr>
</table>

[packages.dqmj1.wiki](https://packages.dqmj1.wiki/fr/) donne les commandes qui installent le client et le tiennent à jour, depuis des dépôts signés avec APT, DNF, Zypper et pacman, et avec Portage, Homebrew et Scoop.

Linux demande glibc&nbsp;2.34 ou plus récente et un pilote Vulkan ou OpenGL, Windows demande Windows&nbsp;10 ou plus récent, macOS demande macOS&nbsp;14.2 ou plus récent. Les notes de chaque [version](https://github.com/FantasmaGlad/playdqmj1-client/releases/latest) donnent les commandes qui contrôlent un fichier avec la [clé des versions](https://security.dqmj1.wiki/fr/).

## Contribuer

Lisez d'abord le [guide de contribution](CONTRIBUTING.md) et le [code de conduite](CODE_OF_CONDUCT.md), en anglais.

## Autres dépôts

| Dépôt | Contenu |
| :--- | :--- |
| [playdqmj1-web](https://github.com/FantasmaGlad/playdqmj1-web) | [play.dqmj1.wiki](https://play.dqmj1.wiki/fr/) |
| [playdqmj1-server](https://github.com/FantasmaGlad/playdqmj1-server) | Serveur PvP et API publique |
| [playdqmj1-core](https://github.com/FantasmaGlad/playdqmj1-core) | Formats, combats et protocole |
| [playdqmj1-reverse](https://github.com/FantasmaGlad/playdqmj1-reverse) | Outils pour la ROM et vérification |
| [playdqmj1-decomp](https://github.com/FantasmaGlad/playdqmj1-decomp) | [reverse.dqmj1.wiki](https://reverse.dqmj1.wiki/fr/) |
| [playdqmj1-music](https://github.com/FantasmaGlad/playdqmj1-music) | [music.dqmj1.wiki](https://music.dqmj1.wiki/fr/) |
| [playdqmj1-packages](https://github.com/FantasmaGlad/playdqmj1-packages) | [packages.dqmj1.wiki](https://packages.dqmj1.wiki/fr/) |
| [playdqmj1-security](https://github.com/FantasmaGlad/playdqmj1-security) | Signalement des failles et clés des versions |
| [playdqmj1-wiki](https://github.com/FantasmaGlad/playdqmj1-wiki) | [dqmj1.wiki](https://dqmj1.wiki/fr/) |

## Licence

MIT : [LICENSE](../LICENSE). Elle ne couvre ni la jaquette, ni le jeu Dragon Quest Monsters Joker. Tous les droits sur les deux, et sur la musique, appartiennent à ARMOR PROJECT, BIRD STUDIO, SQUARE ENIX et SUGIYAMA KOBO. PlayDQMJ1 est un projet de fans non officiel, sans lien avec SQUARE ENIX. Les logos appartiennent à leurs propriétaires.
