#!/usr/bin/env bash
# Tests scripts/bump.sh against a temporary copy of the manifests.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
repo="$here/.."
fail=0

check() { # level start expected
  local tmp; tmp=$(mktemp -d)
  mkdir "$tmp/anda-derive"
  cp "$repo/Cargo.toml" "$tmp/Cargo.toml"
  cp "$repo/anda-derive/Cargo.toml" "$tmp/anda-derive/Cargo.toml"
  perl -0pi -e "s/^version = \"[^\"]*\"/version = \"$2\"/m" "$tmp/Cargo.toml" "$tmp/anda-derive/Cargo.toml"
  perl -pi -e "s/^(anda-derive = \{[^}]*version = )\"[^\"]*\"/\$1\"$2\"/" "$tmp/Cargo.toml"
  local got; got=$("$here/bump.sh" "$1" "$tmp")
  local pin; pin=$(grep '^anda-derive = ' "$tmp/Cargo.toml" | grep -o 'version = "[^"]*"')
  local dv; dv=$(perl -ne 'if (/^version = "([^"]*)"/) { print $1; exit }' "$tmp/anda-derive/Cargo.toml")
  if [[ "$got" == "$3" && "$pin" == "version = \"$3\"" && "$dv" == "$3" ]]; then
    echo "ok   $1 $2 -> $3"
  else
    echo "FAIL $1 $2 -> got '$got' pin '$pin' derive '$dv', want $3"; fail=1
  fi
  rm -rf "$tmp"
}

check patch 1.2.3 1.2.4
check minor 1.2.3 1.3.0
check major 1.2.3 2.0.0
check major 0.1.0 1.0.0

if "$here/bump.sh" huge "$repo" >/dev/null 2>&1; then echo "FAIL bad level accepted"; fail=1; else echo "ok   bad level rejected"; fi
exit $fail
