#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 3 ]; then
  echo "usage: try-windows.sh <installer> <version> <revision>" >&2
  exit 2
fi

scripts=$(dirname "$(realpath "$0")")
setup=$(realpath "$1")
version=$2
revision=$3
key='HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\PlayDQMJ1'
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

if command -v cygpath > /dev/null; then
  windows() { MSYS_NO_PATHCONV=1 "$@"; }
  native() { cygpath --windows "$1"; }
  folder_of() { cygpath --unix "$(printenv "$1")"; }
else
  windows() { wine "$@" 2> /dev/null; }
  native() { winepath --windows "$1" 2> /dev/null; }
  folder_of() { winepath --unix "$(wine cmd /c "echo %$1%" 2> /dev/null | tr -d '\r')" 2> /dev/null; }
fi

folder="$(folder_of LOCALAPPDATA)/Programs/PlayDQMJ1"
roaming=$(folder_of APPDATA)
shortcut="$roaming/Microsoft/Windows/Start Menu/Programs/PlayDQMJ1.lnk"
settings="$roaming/PlayDQMJ1/file-of-the-user"

fail() {
  echo "ERROR: $setup: $1" >&2
  exit 1
}

check_exit() {
  local name=$1 expected=$2 code=0
  shift 2
  windows "$@" > "$work/output" 2>&1 || code=$?
  [ "$code" -eq "$expected" ] || fail "$name ends with code $code, expected $expected: $(cat "$work/output")"
  echo "$name: code $code"
}

check_extraction() {
  local found name
  mkdir "$work/extracted"
  (cd "$work/extracted" && 7z x -y -bso0 "$setup") || fail "7-Zip does not read it, Scoop needs it"
  found=$(find "$work/extracted" -mindepth 1 -maxdepth 1 -printf '%P\n' | LC_ALL=C sort | paste -s -d ' ' -)
  [ "$found" = "\$PLUGINSDIR LICENSE.txt playdqmj1.exe rust-standard-library.html uninstall.exe" ] || fail "7-Zip extracts $found"
  for name in playdqmj1.exe LICENSE.txt rust-standard-library.html; do
    cmp "$work/extracted/$name" "$folder/$name" || fail "7-Zip extracts another $name than the one that is installed"
  done
  echo "an extraction by 7-Zip: same files"
}

check_installed() {
  local found
  found=$(find "$folder" -mindepth 1 -printf '%P\n' | LC_ALL=C sort | paste -s -d ' ' -)
  [ "$found" = "LICENSE.txt playdqmj1.exe rust-standard-library.html uninstall.exe" ] || fail "$folder holds $found"
  [ -f "$shortcut" ] || fail "no shortcut in the Start menu"
  windows reg query "$key" /v DisplayVersion | grep -qF "$version" || fail "the uninstall entry does not show $version"
}

check_removed() {
  local attempt=0
  while [ -e "$folder" ] && [ "$attempt" -lt 60 ]; do
    attempt=$((attempt + 1))
    sleep 0.5
  done
  [ ! -e "$folder" ] || fail "$folder still holds $(ls "$folder")"
  [ ! -e "$shortcut" ] || fail "the shortcut is still in the Start menu"
  if windows reg query "$key" > /dev/null; then
    fail "the uninstall entry is still in the registry"
  fi
  [ "$(cat "$settings")" = kept ] || fail "the settings of the user are lost"
}

create_client() {
  if command -v cygpath > /dev/null; then
    client="$folder/playdqmj1.exe"
  else
    client="$work/playdqmj1"
    printf '#!/bin/sh\nexec wine "%s" "$@" 2> /dev/null\n' "$folder/playdqmj1.exe" > "$client"
    chmod +x "$client"
  fi
}

check_running() {
  windows "$folder/playdqmj1.exe" > /dev/null 2>&1 &
  sleep 5
  check_exit "an installation while the application runs" 2 "$setup" /S
  check_exit "a removal while the application runs" 2 "$folder/uninstall.exe" /S "_?=$(native "$folder")"
  check_installed
  check_exit "the same removal, which does not wait" 0 "$folder/uninstall.exe" /S
  sleep 5
  check_installed
  check_exit "the end of the application" 0 taskkill /F /IM playdqmj1.exe
  wait || true
}

check_foreign_file() {
  cp "$folder/uninstall.exe" "$work/uninstall.exe"
  printf kept > "$folder/file-of-the-user"
  check_exit "a removal beside a file of the user" 0 "$work/uninstall.exe" /S "_?=$(native "$folder")"
  [ "$(ls -A "$folder")" = file-of-the-user ] || fail "$folder holds $(ls -A "$folder")"
  rm "$folder/file-of-the-user"
  check_exit "an installation after a removal" 0 "$setup" /S
  check_installed
}

check_absent_entry() {
  cp "$folder/uninstall.exe" "$work/uninstall.exe"
  check_exit "the loss of the uninstall entry" 0 reg delete "$key" /f
  check_exit "a removal without its uninstall entry" 0 "$work/uninstall.exe" /S "_?=$(native "$folder")"
  check_removed
  check_exit "an installation without a former entry" 0 "$setup" /S
  check_installed
}

hold() {
  local file
  file=$(native "$1")
  printf '@ping -n %d 127.0.0.1 < "%s" > nul\r\n' "$(($2 + 1))" "$file" > "$work/hold.bat"
  printf '@del "%s" 2> nul\r\n' "$file" > "$work/delete.bat"
  windows cmd /c "$(native "$work/hold.bat")" &
  sleep 1
  windows cmd /c "$(native "$work/delete.bat")" > /dev/null || true
  [ -e "$1" ] || fail "nothing holds $1, the trial proves nothing"
}

check_held_file() {
  local name
  name=$(basename "$1")
  hold "$1" 5
  check_exit "a removal while another program reads $name" 0 "$folder/uninstall.exe" /S
  check_removed
  wait
  check_exit "an installation after the removal that waited for $name" 0 "$setup" /S
  check_installed
}

check_file_never_released() {
  local name
  name=$(basename "$1")
  cp "$folder/uninstall.exe" "$work/uninstall.exe"
  hold "$1" 25
  check_exit "a removal while another program keeps $name" 2 "$work/uninstall.exe" /S "_?=$(native "$folder")"
  windows reg query "$key" > /dev/null || fail "the uninstall entry is gone and $name stays"
  wait
  check_exit "the same removal, once $name is released" 0 "$folder/uninstall.exe" /S
  check_removed
  check_exit "an installation after the removal of $name" 0 "$setup" /S
  check_installed
}

[ ! -e "$folder" ] || fail "$folder exists before the test"
mkdir -p "$(dirname "$settings")"
printf kept > "$settings"
check_exit "a silent installation" 0 "$setup" /S
check_installed
create_client
"$scripts/try-client.sh" "$client" "$version" "$revision"
check_extraction
check_exit "an installation over the same version" 0 "$setup" /S
check_running
check_foreign_file
check_absent_entry
check_held_file "$folder/uninstall.exe"
check_held_file "$folder/LICENSE.txt"
check_file_never_released "$shortcut"
check_exit "a silent removal" 0 "$folder/uninstall.exe" /S
check_removed
rm -r "$(dirname "$settings")"
echo "$(basename "$setup"): installed, tried and removed"
