#!/bin/bash
# release-notes.sh VERSION: print that version's part of CHANGELOG.md, after checking the version is the same everywhere.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$1
fail() { echo "$1" >&2; exit 1; }
grep -q "^version = \"$version\"$" Cargo.toml || fail "Cargo.toml is not at $version"
grep -A1 '^name = "boomlet"$' Cargo.lock | grep -q "^version = \"$version\"$" || fail "Cargo.lock is not at $version"
head -1 debian/changelog | grep -q "^boomlet ($version) " || fail "debian/changelog is not at $version"
grep -q "<release version=\"$version\"" data/*.metainfo.xml || fail "the metainfo file has no release $version"
notes=$(awk -v v="## [$version]" 'index($0, "## [") == 1 { on = index($0, v) == 1; next } on' CHANGELOG.md)
[ -n "${notes//[[:space:]]/}" ] || fail "CHANGELOG.md has no notes for $version"
printf '%s\n' "$notes"
