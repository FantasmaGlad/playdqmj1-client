<p align="center">
  <img src="cover.png" width="240" alt="ドラゴンクエストモンスターズ ジョーカーのパッケージ画像">
</p>

<h1 align="center">playdqmj1-client</h1>

<p align="center">
  <a href="../README.md">English</a> · <a href="README.fr.md">Français</a> · <b>日本語</b>
</p>

<p align="center">
  『ドラゴンクエストモンスターズ ジョーカー』（DQMJ1、ニンテンドーDS）のための、PC とブラウザで動く Rust 製のエンジンです。現在は、ゲームのモデルと音楽のビューアとして使えます。
</p>

<p align="center">
  対応済み：お持ちの ROM の読み込み、モデル表示、音楽再生、設定。<br>
  未対応：バトル、探索、セーブ。<br>
  予定：バトル、シングルプレイ、オンライン対戦、リプレイ。
</p>

<p align="center">
  <a href="https://play.dqmj1.wiki/ja/"><b>ビューアを開く</b></a> ·
  <a href="https://play.dqmj1.wiki/ja/leaderboards">ランキング</a> ·
  <a href="https://play.dqmj1.wiki/ja/status">稼働状況</a> ·
  <a href="https://security.dqmj1.wiki/ja/">セキュリティ</a>
</p>

<p align="center">
  <a href="https://codeberg.org/FantasmaGlad/playdqmj1-client"><picture><source media="(prefers-color-scheme: dark)" srcset="icons/codeberg-white.svg"><img src="icons/codeberg.svg" width="16" height="16" valign="middle" alt="Codeberg"></picture></a>&nbsp;バックアップ：<a href="https://codeberg.org/FantasmaGlad/playdqmj1-client">codeberg.org/FantasmaGlad/playdqmj1-client</a>
</p>

<p align="center">
  <a href="https://github.com/FantasmaGlad/playdqmj1-client/actions/workflows/ci.yml"><img src="https://github.com/FantasmaGlad/playdqmj1-client/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="../LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue" alt="ライセンス：MIT"></a>
</p>

ゲームのデータは含まれていません。ご自身が所有するゲームの ROM を用意してください。ROM が端末の外に出ることはありません。

## ダウンロード

<table>
<tr><th align="left">システム</th><th align="left">x86_64</th><th align="left">ARM64</th></tr>
<tr><td><img src="icons/debian.svg" width="20" height="20" valign="middle" alt="Debian">&nbsp;<b>Debian、Ubuntu</b></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1_amd64.deb"><code>.deb</code></a></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1_arm64.deb"><code>.deb</code></a></td></tr>
<tr><td><img src="icons/fedora.svg" width="20" height="20" valign="middle" alt="Fedora">&nbsp;<b>Fedora、openSUSE</b></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1.x86_64.rpm"><code>.rpm</code></a></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1.aarch64.rpm"><code>.rpm</code></a></td></tr>
<tr><td><img src="icons/arch.svg" width="20" height="20" valign="middle" alt="Arch Linux">&nbsp;<b>Arch</b></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1-x86_64.pkg.tar.zst"><code>.pkg</code></a></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1-aarch64.pkg.tar.zst"><code>.pkg</code></a></td></tr>
<tr><td><img src="icons/gentoo.svg" width="20" height="20" valign="middle" alt="Gentoo">&nbsp;<b>Gentoo</b></td><td colspan="2" align="center"><a href="https://github.com/FantasmaGlad/playdqmj1-overlay">Portage</a></td></tr>
<tr><td><img src="icons/linux.svg" width="20" height="20" valign="middle" alt="Linux">&nbsp;<b>すべての&nbsp;Linux</b></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1-linux-x86_64.tar.gz"><code>.tar.gz</code></a></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1-linux-aarch64.tar.gz"><code>.tar.gz</code></a></td></tr>
<tr><td><img src="icons/windows.svg" width="20" height="20" valign="middle" alt="Windows">&nbsp;<b>Windows</b></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1-windows-x86_64-setup.exe"><code>.exe</code></a></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1-windows-aarch64-setup.exe"><code>.exe</code></a></td></tr>
<tr><td><img src="icons/apple.svg" width="20" height="20" valign="middle" alt="Apple">&nbsp;<b>macOS</b></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1-macos-x86_64.dmg"><code>.dmg</code></a></td><td><a href="https://github.com/FantasmaGlad/playdqmj1-client/releases/latest/download/playdqmj1-macos-aarch64.dmg"><code>.dmg</code></a></td></tr>
<tr><td><b>ブラウザ</b></td><td colspan="2" align="center"><a href="https://play.dqmj1.wiki/ja/">ビューアを開く</a></td></tr>
</table>

[packages.dqmj1.wiki](https://packages.dqmj1.wiki/ja/) には、クライアントをインストールし、最新に保つコマンドがあります。APT、DNF、Zypper、pacman は署名付きリポジトリを使い、Portage、Homebrew、Scoop にも対応しています。

動作環境：Linux は glibc&nbsp;2.34 以降と Vulkan または OpenGL のドライバー、Windows は Windows&nbsp;10 以降、macOS は macOS&nbsp;14.2 以降。[リリース鍵](https://security.dqmj1.wiki/ja/)でファイルを確認するコマンドは、各[リリース](https://github.com/FantasmaGlad/playdqmj1-client/releases/latest)のノートにあります。

## 開発に参加する

はじめに[貢献ガイド](CONTRIBUTING.md)と[行動規範](CODE_OF_CONDUCT.md)（英語）をお読みください。

## 関連リポジトリ

| リポジトリ | 内容 |
| :--- | :--- |
| [playdqmj1-web](https://github.com/FantasmaGlad/playdqmj1-web) | [play.dqmj1.wiki](https://play.dqmj1.wiki/ja/) |
| [playdqmj1-server](https://github.com/FantasmaGlad/playdqmj1-server) | 対戦サーバーと公開 API |
| [playdqmj1-core](https://github.com/FantasmaGlad/playdqmj1-core) | データ形式、バトル、通信プロトコル |
| [playdqmj1-reverse](https://github.com/FantasmaGlad/playdqmj1-reverse) | ROM 用ツールと検証 |
| [playdqmj1-decomp](https://github.com/FantasmaGlad/playdqmj1-decomp) | [reverse.dqmj1.wiki](https://reverse.dqmj1.wiki/ja/) |
| [playdqmj1-music](https://github.com/FantasmaGlad/playdqmj1-music) | [music.dqmj1.wiki](https://music.dqmj1.wiki/ja/) |
| [playdqmj1-packages](https://github.com/FantasmaGlad/playdqmj1-packages) | [packages.dqmj1.wiki](https://packages.dqmj1.wiki/ja/) |
| [playdqmj1-security](https://github.com/FantasmaGlad/playdqmj1-security) | 脆弱性の報告とリリース鍵 |
| [playdqmj1-wiki](https://github.com/FantasmaGlad/playdqmj1-wiki) | [dqmj1.wiki](https://dqmj1.wiki/ja/) |

## ライセンス

MIT：[LICENSE](../LICENSE)。パッケージ画像とゲーム『ドラゴンクエストモンスターズ ジョーカー』は、このライセンスの対象外です。その権利と音楽の権利は、すべて ARMOR PROJECT、BIRD STUDIO、SQUARE ENIX、SUGIYAMA KOBO に帰属します。PlayDQMJ1 はファンによる非公式のプロジェクトであり、SQUARE ENIX とは関係ありません。各ロゴの権利は、それぞれの所有者に帰属します。
