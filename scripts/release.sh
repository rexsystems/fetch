#!/usr/bin/env bash
# Sends one file to Fetch as a new version. Used by action.yml, and works in any CI with bash, curl and jq:
#   PROJECT=my-plugin FILE='build/libs/*.jar' KEY=$FETCH_KEY bash release.sh
# Optional: NUMBER, CHANNEL, CHANGELOG, LOADERS, GAMES, NAME, PUBLISH (true or false), SITE.
set -euo pipefail
: "${PROJECT:?Set PROJECT to the slug or id of the project}" "${FILE:?Set FILE to the file to upload}" "${KEY:?Set KEY to an API key from Settings, Keys}"
SITE=${SITE:-https://fetch.rexsystems.me}
SITE=${SITE%/}
shopt -s nullglob
matches=()
for f in $FILE; do case "$f" in *-sources.jar|*-javadoc.jar|*-dev.jar|*-plain.jar) ;; *) [ -f "$f" ] && matches+=("$f") ;; esac; done
if [ ${#matches[@]} -eq 0 ]; then echo "::error::No file matches $FILE. Did the build run first?"; exit 1; fi
if [ ${#matches[@]} -gt 1 ]; then echo "::error::More than one file matches $FILE: ${matches[*]}. Make the pattern narrower."; exit 1; fi
file=${matches[0]}

# What GitHub knows about this run fills in what wasn't given.
event=${GITHUB_EVENT_PATH:-}
if [ -z "${NUMBER:-}" ] && [ "${GITHUB_REF_TYPE:-}" = "tag" ]; then NUMBER=${GITHUB_REF_NAME#v}; fi
if [ -z "${NUMBER:-}" ] && [ -n "$event" ] && [ -f "$event" ]; then tag=$(jq -r '.release.tag_name // empty' "$event"); NUMBER=${tag#v}; fi
if [ -z "${CHANGELOG:-}" ] && [ -n "$event" ] && [ -f "$event" ]; then CHANGELOG=$(jq -r '.release.body // empty' "$event"); fi
if [ -z "${CHANNEL:-}" ] && [ -n "$event" ] && [ -f "$event" ] && [ "$(jq -r '.release.prerelease // false' "$event")" = "true" ]; then CHANNEL=beta; fi

enc() { jq -rn --arg v "$1" '$v|@uri'; }
query="name=$(enc "${NAME:-$(basename "$file")}")"
[ -n "${NUMBER:-}" ] && query+="&number=$(enc "$NUMBER")"
[ -n "${CHANNEL:-}" ] && query+="&channel=$(enc "$CHANNEL")"
[ -n "${LOADERS:-}" ] && query+="&loaders=$(enc "$LOADERS")"
[ -n "${GAMES:-}" ] && query+="&versions=$(enc "$GAMES")"
[ -n "${CHANGELOG:-}" ] && query+="&changelog=$(enc "$CHANGELOG")"
[ "${PUBLISH:-true}" = "true" ] && query+="&publish=1"

echo "Sending $file to $SITE as ${NUMBER:-the version the file says}"
body=$(mktemp)
code=$(curl -sS -o "$body" -w '%{http_code}' -T "$file" -H "Authorization: Bearer $KEY" -H "User-Agent: fetch-release (github.com/rexsystems/fetch)" "$SITE/api/v1/project/$(enc "$PROJECT")/release?$query")
if [ "$code" != "201" ]; then echo "::error::Fetch said $code: $(jq -r '.error // .' "$body" 2>/dev/null || cat "$body")"; exit 1; fi

status=$(jq -r '.status' "$body"); check=$(jq -r '.check' "$body")
echo "Version $(jq -r '.version.number' "$body") is $status. The file check says $check."
jq -r '.findings[]? | "- \(.text)"' "$body"
if [ -n "${GITHUB_OUTPUT:-}" ]; then
  { echo "version-id=$(jq -r '.version.id' "$body")"; echo "status=$status"; echo "check=$check"; echo "edit-url=$(jq -r '.edit' "$body")"; } >> "$GITHUB_OUTPUT"
fi
if [ "$check" = "blocked" ]; then echo "::error::The file check blocked this file. Open $(jq -r '.edit' "$body") to see why."; exit 1; fi
