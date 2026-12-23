#!/usr/bin/env bash
set -Eeuo pipefail
trap 'echo "ERROR: $0, line $LINENO: $BASH_COMMAND ends with code $?" >&2' ERR
shopt -s nocaseglob nullglob

if [ "$#" -ne 3 ]; then
  echo "usage: licenses.sh <checkout> <target triple> <output directory>" >&2
  exit 2
fi

checkout=$1
triple=$2
out=$3
package=playdqmj1-native
standard=$(cd "$checkout" && rustc --print sysroot)/share/doc/rust
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export LC_ALL=C

fail() {
  echo "ERROR: $1" >&2
  exit 1
}

linked_crates() {
  (cd "$checkout" && cargo tree --locked --package "$package" --target "$triple" --edges normal,no-proc-macro \
    --prefix none --format '{p}') | tr -d '\r' | awk 'NF {print $1 "\t" substr($2, 2)}' | sort -u
}

described_crates() {
  (cd "$checkout" && cargo metadata --locked --format-version 1 --filter-platform "$triple") \
    | jq -r '.packages[] | [.name, .version, .license // "none", .source // "path",
        (.manifest_path | gsub("\\\\"; "/") | rtrimstr("/Cargo.toml")), (.authors | join(", "))] | join("\t")' \
    | tr -d '\r' | sort
}

root_of() {
  local source=$1 directory=$2
  if [[ "$source" != registry+* ]]; then
    while [ ! -e "$directory/Cargo.lock" ] && [ "$directory" != "${directory%/*}" ]; do
      directory=${directory%/*}
    done
  fi
  echo "$directory"
}

common_text() {
  local license=" ${1//\// OR } " directory texts
  case "$license" in
    *" Apache-2.0 "*) echo "$standard/licenses/Apache-2.0.txt" ;;
    *" MIT "*) echo "$standard/licenses/MIT.txt" ;;
    *)
      while IFS= read -r directory; do
        texts=("$directory"/licen[sc]e*)
        [ "${#texts[@]}" -eq 0 ] || { echo "${texts[0]}" && return; }
      done < <(awk -F '\t' -v license="$1" '$3 == license {print $5}' <<< "$described")
      ;;
  esac
}

record_crate() {
  local name=$1 version=$2 license=$3 source=$4 directory=$5 authors=$6 recorded=no file texts
  texts=("$directory"/licen[sc]e* "$directory"/copying* "$directory"/copyright* "$directory"/notice* "$directory"/unlicense*)
  if [ "${#texts[@]}" -eq 0 ]; then
    texts=("$(common_text "$license")")
    [ -n "${texts[0]}" ] || fail "$name $version ships no license text and $license has no common one"
    license="$license, by ${authors:-its contributors}"
  fi
  for file in "${texts[@]}"; do
    if [ -f "$file" ]; then
      printf '%s %s (%s)\t%s\n' "$name" "$version" "$license" "$file" >> "$work/entries"
      recorded=yes
    fi
  done
  [ "$recorded" = yes ] || fail "$name $version: no license text in ${texts[*]}"
}

group_texts() {
  cut -f 2 "$work/entries" | git hash-object --no-filters --stdin-paths > "$work/hashes"
  paste "$work/hashes" "$work/entries" | awk -F '\t' '
    !($1 in crates) {order[++count] = $1; text[$1] = $3}
    {crates[$1] = crates[$1] $2 "\n"}
    END {
      for (i = 1; i <= count; i++) {
        printf "\n%s\n\n%s\n", "----------------------------------------------------------------", crates[order[i]]
        while ((getline line < text[order[i]]) > 0) {
          sub(/\r$/, "", line)
          print line
        }
        close(text[order[i]])
      }
    }'
}

linked=$(linked_crates)
described=$(described_crates)
while IFS=$'\t' read -r name version; do
  row=$(awk -F '\t' -v name="$name" -v version="$version" '$1 == name && $2 == version' <<< "$described")
  [ "$(grep -c . <<< "$row")" -eq 1 ] || fail "cargo metadata does not describe $name $version exactly once"
  IFS=$'\t' read -r _ _ license source directory authors <<< "$row"
  record_crate "$name" "$version" "$license" "$source" "$(root_of "$source" "$directory")" "$authors"
done <<< "$linked"

mkdir -p "$out"
{
  echo "PlayDQMJ1 is made of the software listed below. Each group names the crates that carry the same license text."
  echo "The notices of the Rust standard library are in rust-standard-library.html."
  group_texts
} > "$out/LICENSE.txt"
cp "$standard/COPYRIGHT-library.html" "$out/rust-standard-library.html"
echo "licenses of $(grep -c . <<< "$linked") crates and of the Rust standard library"
