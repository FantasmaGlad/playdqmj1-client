#!/usr/bin/env bash
set -euo pipefail

readonly HOST_KEY="codeberg.org ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIIVIC02vnjFyL+I4RHfvIGNtOgJMe769VTF1VR4EB3ZB"
readonly ATTEMPTS=5
remote=${1:-ssh://git@codeberg.org/$GITHUB_REPOSITORY.git}
pause=${2:-60}

if [ "$#" -eq 0 ]; then
  work=$(mktemp -d)
  trap 'ssh-agent -k > /dev/null; rm -rf "$work"' EXIT
  eval "$(ssh-agent -s)" > /dev/null
  ssh-add -q - <<< "${CODEBERG_KEY:?}"
  unset CODEBERG_KEY
  echo "$HOST_KEY" > "$work/known_hosts"
  export GIT_SSH_COMMAND="ssh -o UserKnownHostsFile=$work/known_hosts -o StrictHostKeyChecking=yes -o BatchMode=yes -o ConnectTimeout=20"
fi

for ((attempt = 1; attempt <= ATTEMPTS; attempt++)); do
  outcome=$(git push --porcelain "$remote" refs/remotes/origin/main:refs/heads/main 'refs/tags/v*:refs/tags/v*' 2>&1) && status=0 || status=$?
  echo "$outcome"
  if [ "$status" -eq 0 ]; then
    exit
  fi
  if grep -qF '[rejected]' <<< "$outcome"; then
    echo "ERROR: the copy holds a commit or a tag that this repository no longer has" >&2
    exit 1
  fi
  if [ "$attempt" -lt "$ATTEMPTS" ]; then
    sleep "$pause"
  fi
done
echo "ERROR: $remote did not take the copy after $ATTEMPTS attempts" >&2
exit 1
