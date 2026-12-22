#!/usr/bin/env bash
set -euo pipefail

mirror=$(dirname "$(realpath "$0")")/mirror.sh
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export HOME="$work" GIT_CONFIG_NOSYSTEM=1
export GIT_AUTHOR_NAME=test GIT_AUTHOR_EMAIL=test@example.org GIT_COMMITTER_NAME=test GIT_COMMITTER_EMAIL=test@example.org
failures=0

check() {
  local name=$1
  shift
  if "$@"; then
    echo "OK $name"
  else
    echo "ERROR $name"
    failures=$((failures + 1))
  fi
}

commit() {
  git -C "$work/source" commit --quiet --allow-empty --message "$1"
}

run() {
  git -C "$work/clone" fetch --quiet --tags --force --prune origin '+refs/heads/*:refs/remotes/origin/*'
  output=$(cd "$work/clone" && "$mirror" "$@" 2>&1) && status=0 || status=$?
}

copied() {
  run "$work/copy" 0
  [ "$status" = 0 ] && [ "$(at copy "$1")" = "$(at source "$1")" ]
}

refused() {
  [ "$status" = 1 ] && [[ "$output" == *"$1"* ]]
}

at() {
  git -C "$work/$1" rev-parse --verify --quiet "$2"
}

git init --quiet --initial-branch=main "$work/source"
git init --quiet --initial-branch=main --bare "$work/copy"
git -C "$work/copy" config receive.denyDeleteCurrent true
commit first
git clone --quiet "$work/source" "$work/clone"
check "a repository without a version is copied" copied refs/heads/main
commit second
git -C "$work/source" tag v1.0.0
git -C "$work/source" tag draft
git -C "$work/source" branch topic
check "a new commit is copied" copied refs/heads/main
check "a version is copied" copied refs/tags/v1.0.0
check "other tags and branches stay out" test "$(git -C "$work/copy" for-each-ref --format='%(refname)' | paste -sd ' ')" = "refs/heads/main refs/tags/v1.0.0"
check "a copy that is up to date stays as it is" copied refs/heads/main

git -C "$work/copy" tag v0.9.0 main
check "a version removed from the source stays in the copy" copied refs/heads/main
check "it is still there" test -n "$(at copy refs/tags/v0.9.0)"

commit third
git -C "$work/source" tag --force v1.0.0 > /dev/null
before=$(at copy refs/tags/v1.0.0)
run "$work/copy" 0
check "a moved version is refused" refused "no longer has"
check "the copy keeps the first one" test "$(at copy refs/tags/v1.0.0)" = "$before"
check "the commits are copied all the same" test "$(at copy main)" = "$(at source main)"
git -C "$work/source" tag --force v1.0.0 "$before" > /dev/null

before=$(at copy main)
git -C "$work/source" reset --quiet --hard HEAD~1
commit rewritten
run "$work/copy" 0
check "a rewritten history is refused" refused "no longer has"
check "the copy keeps the history" test "$(at copy main)" = "$before"

git -C "$work/source" reset --quiet --hard "$before"
commit fourth
count="$work/attempts"
cat > "$work/copy/hooks/pre-receive" <<HOOK
#!/usr/bin/env bash
echo >> "$count"
[ "\$(wc -l < "$count")" -ge 3 ]
HOOK
chmod +x "$work/copy/hooks/pre-receive"
check "a copy that fails twice is tried again" copied refs/heads/main
check "it took three attempts" test "$(wc -l < "$count")" = 3
run "$work/absent" 0
check "a copy that does not answer is reported" refused "did not take the copy after 5 attempts"

if [ -n "${GITHUB_REPOSITORY:-}" ]; then
  output=$(env -u CODEBERG_KEY "$mirror" 2>&1) && status=0 || status=$?
  check "nothing is sent without the key" refused CODEBERG_KEY
fi
check "the key of Codeberg is the published one" test \
  "$(sed -n 's/^readonly HOST_KEY="\(.*\)"$/\1/p' "$mirror" | ssh-keygen -lf - | cut -d ' ' -f 2)" = SHA256:mIlxA9k46MmM6qdJOdMnAQpzGxF4WIVVL+fj+wZbw0g
[ "$failures" -eq 0 ]
