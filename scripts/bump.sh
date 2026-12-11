#!/usr/bin/env bash
# Bumps the crate version by a semver level and prints the new version.
# Usage: scripts/bump.sh <patch|minor|major> [repo-root]
# Source of truth: the first `version = "..."` in Cargo.toml ([package]).
# Updates Cargo.toml, anda-derive/Cargo.toml and the anda-derive dependency pin.
set -euo pipefail

level="${1:?usage: bump.sh <patch|minor|major> [repo-root]}"
root="${2:-.}"

current=$(perl -ne 'if (/^version = "([^"]*)"/) { print $1; exit }' "$root/Cargo.toml")
if [[ ! "$current" =~ ^([0-9]+)\.([0-9]+)\.([0-9]+)$ ]]; then
  echo "Invalid version: '$current'" >&2
  exit 1
fi
major=${BASH_REMATCH[1]} minor=${BASH_REMATCH[2]} patch=${BASH_REMATCH[3]}

case "$level" in
  major) next="$((major + 1)).0.0" ;;
  minor) next="$major.$((minor + 1)).0" ;;
  patch) next="$major.$minor.$((patch + 1))" ;;
  *) echo "Invalid level: '$level'" >&2; exit 1 ;;
esac

perl -0pi -e "s/^version = \"[^\"]*\"/version = \"$next\"/m" "$root/Cargo.toml" "$root/anda-derive/Cargo.toml"
perl -pi -e "s/^(anda-derive = \{[^}]*version = )\"[^\"]*\"/\$1\"$next\"/" "$root/Cargo.toml"
echo "$next"
