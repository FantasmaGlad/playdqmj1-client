#!/usr/bin/env bash
set -euo pipefail

scripts=$(dirname "$(realpath "$0")")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# shellcheck source=.github/scripts/checks.sh
source "$scripts/checks.sh"

holds_state() {
  local line text
  text=$(tr -s '[:space:]' ' ' < "$1")
  while IFS= read -r line; do
    grep -qF -- "$line" <<< "$text" || { echo "$1 does not say: $line"; return 1; }
  done <<< "$state"
}

give_state() {
  diff <(printf '%s\n' "${@:2}") <("$scripts/game-state.sh" "$1")
}

check_languages() {
  local root="$scripts/../.." entry="$scripts/../../packaging/linux/wiki.dqmj1.PlayDQMJ1.desktop"
  accepts "state: README.md gives it in English" give_state "$root/README.md" \
    "Works: opening your ROM, viewing its models, playing its music, changing the settings." \
    "Not yet: battles, exploration, saves." \
    "Planned: battles, the solo game, online matches, replays."
  accepts "state: README.fr.md gives it in French" give_state "$root/docs/README.fr.md" \
    "Fonctionne : ouvrir votre ROM, voir les modèles, écouter la musique, changer les réglages." \
    "Pas encore : combats, exploration, sauvegardes." \
    "Prévu : combats, jeu en solo, matchs en ligne, rediffusions."
  accepts "state: README.ja.md gives it in Japanese" give_state "$root/docs/README.ja.md" \
    "対応済み：お持ちの ROM の読み込み、モデル表示、音楽再生、設定。" \
    "未対応：バトル、探索、セーブ。" \
    "予定：バトル、シングルプレイ、オンライン対戦、リプレイ。"
  accepts "state: the desktop entry gives it in French" grep -qxF \
    "Comment[fr]=Visionneuse des modèles et de la musique de Dragon Quest Monsters Joker. Aucun combat n’est encore jouable." "$entry"
  accepts "state: the desktop entry gives it in Japanese" grep -qxF \
    "Comment[ja]=『ドラゴンクエストモンスターズ ジョーカー』のモデルと音楽のビューアです。バトルはまだ遊べません。" "$entry"
}

create_wine() {
  mkdir "$work/wine"
  # shellcheck disable=SC2016
  printf '#!/bin/sh\necho "$2"\n' > "$work/wine/winepath"
  cat > "$work/wine/wine" <<'STUB'
#!/usr/bin/env bash
set -euo pipefail
case "$1" in
  */makensis.exe) ;;
  */writer.exe) echo uninstaller > "$(dirname "$1")/uninstall.exe" && exit ;;
  *) exit 2 ;;
esac
for argument; do
  case "$argument" in
    -DOUTPUT=*) output=${argument#*=} ;;
    -DSTAGE=*) stage=${argument#*=} ;;
  esac
done
echo installer > "$output"
[ -z "${stage:-}" ] || cp "$stage/$(sed -n 's/^ *LicenseData "${STAGE}\\\(.*\)"$/\1/p' "${!#}")" "$output.page"
STUB
  chmod +x "$work/wine"/*
}

check_license_page() {
  local root file
  root=$(realpath "$scripts/../..")
  create_wine
  mkdir "$work/packager" "$work/notices"
  cp "$scripts"/{client-version,game-state,package-windows}.sh "$work/packager"
  for file in install-nsis remove-icon; do
    printf '#!/bin/sh\n' > "$work/packager/$file.sh"
    chmod +x "$work/packager/$file.sh"
  done
  touch "$work/notices/LICENSE.txt" "$work/notices/rust-standard-library.html" "$work/packaged.exe"
  accepts "state: the Windows installer is assembled" env "PATH=$work/wine:$PATH" "$work/packager/package-windows.sh" \
    "$root" "$work/packaged.exe" windows-x86_64 "$work/notices" "$work/setups"
  accepts "state: the page before the installation gives it, then the license" \
    diff <("$scripts/game-state.sh" "$root/README.md" && echo && cat "$root/LICENSE") "$work/setups/playdqmj1-windows-x86_64-setup.exe.page"
}

check_state() {
  local root="$scripts/../.." state short entry file
  state=$("$scripts/game-state.sh" "$root/README.md")
  for file in .github/release/notes.md packaging/linux/{control,playdqmj1.spec,wiki.dqmj1.PlayDQMJ1.metainfo.xml}; do
    accepts "state: $file repeats the README" holds_state "$root/$file"
  done
  entry="$root/packaging/linux/wiki.dqmj1.PlayDQMJ1.desktop"
  short=$(sed -n 's/^Comment=//p' "$entry")
  accepts "state: the desktop entry says that no battle can be played" grep -qF "No battle can be played yet." <<< "$short"
  for file in packaging/linux/PKGINFO .github/scripts/scoop-manifest.sh; do
    accepts "state: $file repeats the desktop entry" grep -qF -- "$short" "$root/$file"
  done
  for file in packaging/linux/{control,playdqmj1.spec,wiki.dqmj1.PlayDQMJ1.metainfo.xml}; do
    accepts "state: $file has the same summary" grep -qiF -- "${short%%. *}" "$root/$file"
  done
  sed '/<br>$/d' "$root/README.md" > "$work/README.md"
  refuses "state: a README without it" "does not give the state of the game" "$scripts/game-state.sh" "$work/README.md"
  { cat "$work/README.md" && echo && sed -n '/<br>$/,/^<\/p>$/p' "$root/README.md"; } > "$work/late.md"
  refuses "state: a README that gives it too late" "does not give the state of the game" "$scripts/game-state.sh" "$work/late.md"
}

check_languages
check_state
check_license_page
[ "$failures" -eq 0 ]
