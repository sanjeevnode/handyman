#!/usr/bin/env bash
# Prints the version the next release from main gets.
#
# The base is the version in app/tauri.conf.json. If no release is that high yet, the
# next release is the base itself; otherwise it is one patch past the highest release.
# So with base 0.2.0 and v0.2.0 released, the next is 0.2.1, then 0.2.2. Setting the
# base to 0.3.0 makes the next one 0.3.0.
#
# Releases are read from the repository's v1.2.3 tags, so they must be fetched first.
set -euo pipefail

base=$(node -p "require('./app/tauri.conf.json').version")
if ! [[ $base =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "app/tauri.conf.json has version \"$base\"; it must look like 1.2.3." >&2
  exit 1
fi

latest=$(git tag --list 'v*' | sed 's/^v//' | grep -E '^[0-9]+\.[0-9]+\.[0-9]+$' | sort -V | tail -n 1 || true)

if [ -z "$latest" ]; then
  echo "$base"
elif [ "$base" != "$latest" ] && [ "$(printf '%s\n%s\n' "$base" "$latest" | sort -V | tail -n 1)" = "$base" ]; then
  echo "$base"
else
  IFS=. read -r major minor patch <<< "$latest"
  echo "$major.$minor.$((patch + 1))"
fi
