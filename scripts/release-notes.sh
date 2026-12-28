#!/usr/bin/env bash
# Prints the CHANGELOG section of a tag; fails if the tag, version and CHANGELOG disagree.
set -euo pipefail

cd "$(dirname "$0")/.."
tag="$1"
version="${tag#v}"
repo="https://github.com/${GITHUB_REPOSITORY:-Xerxes-2/overtick}"

declared="$(git show "$tag:Cargo.toml" |
  awk -F'"' '/^\[/ { on = $0 == "[workspace.package]" } on && /^version *=/ { print $2 }')"
if [ "$declared" != "$version" ]; then
  echo "$tag holds version $declared" >&2
  exit 1
fi

# A release page keeps line breaks and has no base for relative links, unlike a file.
notes="$(git show "$tag:CHANGELOG.md" |
  awk -v version="$version" '
    /^## / { on = $2 == version && $4 ~ /^[0-9]+-[0-9]+-[0-9]+$/; next }
    !on { next }
    /^$/ || /^- / || /^\*\*/ { if (line != "") print line; line = $0; if ($0 == "") print ""; next }
    { sub(/^ +/, ""); line = line == "" ? $0 : line " " $0 }
    END { if (line != "") print line }' |
  sed -E "s#\]\(([^):]+)\)#](${repo}/blob/${tag}/\1)#g")"
if [ -z "$notes" ]; then
  echo "CHANGELOG.md has no dated section for $version" >&2
  exit 1
fi
printf '%s\n' "$notes"
