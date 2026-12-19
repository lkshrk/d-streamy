#!/usr/bin/env bash
# Usage: changed-paths.sh NAME=PATTERN[,PATTERN...]...
# Writes NAME=true or NAME=false to $GITHUB_OUTPUT: true when the pull request changes a file matching one of
# NAME's shell patterns (a * also matches /), and always true outside pull requests.
set -euo pipefail

[ $# -gt 0 ] || { echo "usage: changed-paths.sh NAME=PATTERN[,PATTERN...]..." >&2; exit 1; }

files=()
if [ "${GITHUB_EVENT_NAME:?}" = pull_request ]; then
  pr=$(jq -r .pull_request.number "${GITHUB_EVENT_PATH:?}")
  mapfile -t files < <(gh api --paginate "repos/${GITHUB_REPOSITORY:?}/pulls/$pr/files" \
    --jq '.[] | .filename, (.previous_filename // empty)')
  printf 'changed: %s\n' "${files[@]}"
fi

for spec in "$@"; do
  name=${spec%%=*}
  IFS=, read -r -a patterns <<<"${spec#*=}"
  hit=false
  if [ "$GITHUB_EVENT_NAME" != pull_request ]; then
    hit=true
  else
    for file in "${files[@]}"; do
      for pattern in "${patterns[@]}"; do
        # shellcheck disable=SC2053
        [[ $file == $pattern ]] && { hit=true; break 2; }
      done
    done
  fi
  echo "$name=$hit"
  echo "$name=$hit" >> "${GITHUB_OUTPUT:?}"
done
