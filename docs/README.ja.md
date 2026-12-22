<p align="center">
  <img src="cover.png" width="240" alt="ドラゴンクエストモンスターズ ジョーカーのパッケージ画像">
</p>

<h1 align="center">playdqmj1-client</h1>

<p align="center">
  <a href="../README.md">English</a> · <a href="README.fr.md">Français</a> · <b>日本語</b>
</p>

<p align="center">
  ドラゴンクエストモンスターズ ジョーカーのモンスターと音楽を、ご自身の ROM から、パソコンとブラウザで再現します。
</p>

<p align="center">
  <a href="https://play.dqmj1.wiki"><b>遊ぶ</b></a> ·
  <a href="https://play.dqmj1.wiki/leaderboards">ランキング</a> ·
  <a href="https://play.dqmj1.wiki/status">稼働状況</a> ·
  <a href="https://security.dqmj1.wiki/ja/">セキュリティ</a>
</p>

<p align="center">
  <a href="https://codeberg.org/FantasmaGlad/playdqmj1-client"><picture><source media="(prefers-color-scheme: dark)" srcset="icons/codeberg-white.svg"><img src="icons/codeberg.svg" width="16" height="16" valign="middle" alt="Codeberg"></picture></a>&nbsp;バックアップ：<a href="https://codeberg.org/FantasmaGlad/playdqmj1-client">codeberg.org/FantasmaGlad/playdqmj1-client</a>
</p>

<p align="center">
  <a href="https://github.com/FantasmaGlad/playdqmj1-client/actions/workflows/ci.yml"><img src="https://github.com/FantasmaGlad/playdqmj1-client/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="../LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue" alt="ライセンス：MIT"></a>
</p>

## インストール

ブラウザ版は [play.dqmj1.wiki](https://play.dqmj1.wiki) で遊べます。デスクトップ版は [Rust](https://rustup.rs) でビルドします。

```sh
cargo install --locked --git \
  https://github.com/FantasmaGlad/playdqmj1-client \
  playdqmj1-native
playdqmj1-native --rom game.nds
```

Debian と Ubuntu では、先に `libasound2-dev` と `pkg-config` をインストールしてください。

ゲームのデータは含まれていません。ご自身が所有するゲームの ROM を用意してください。ROM が端末の外に出ることはありません。

## セキュリティ

脆弱性は非公開で報告してください：[報告ページ](https://security.dqmj1.wiki/ja/)

## 開発に参加する

はじめに[貢献ガイド](CONTRIBUTING.md)と[行動規範](CODE_OF_CONDUCT.md)（英語）をお読みください。

## 関連リポジトリ

| リポジトリ | 内容 |
| :--- | :--- |
| [playdqmj1-web](https://github.com/FantasmaGlad/playdqmj1-web) | [play.dqmj1.wiki](https://play.dqmj1.wiki) |
| [playdqmj1-server](https://github.com/FantasmaGlad/playdqmj1-server) | 対戦サーバーと公開 API |
| [playdqmj1-core](https://github.com/FantasmaGlad/playdqmj1-core) | データ形式、バトル、通信プロトコル |
| [playdqmj1-reverse](https://github.com/FantasmaGlad/playdqmj1-reverse) | ROM 用ツールと検証 |
| [playdqmj1-security](https://github.com/FantasmaGlad/playdqmj1-security) | 脆弱性の報告とリリース鍵 |
| [playdqmj1-wiki](https://github.com/FantasmaGlad/playdqmj1-wiki) | [dqmj1.wiki](https://dqmj1.wiki) |

## ライセンス

MIT：[LICENSE](../LICENSE)。パッケージ画像とゲーム『ドラゴンクエストモンスターズ ジョーカー』は、このライセンスの対象外です。その権利と音楽の権利は、すべて ARMOR PROJECT、BIRD STUDIO、SQUARE ENIX、SUGIYAMA KOBO に帰属します。PlayDQMJ1 はファンによる非公式のプロジェクトであり、SQUARE ENIX とは関係ありません。
