#!/bin/bash
# build-deb.sh [FOLDER]: build the Debian package into FOLDER (default: dist), leaving nothing else behind.
# dpkg-buildpackage writes next to the source folder, so it works on a copy; Cargo's cache for it stays in target/deb.
set -euo pipefail
source=$(realpath "$(dirname "$0")/..")
out=$(realpath -m "${1:-$source/dist}")
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT
mkdir -p "$out" "$source/target/deb" "$work/boomlet"
tar -C "$source" --exclude=./target --exclude=./dist --exclude=./.git -cf - . | tar -C "$work/boomlet" -xf -
ln -s "$source/target/deb" "$work/boomlet/target"
cd "$work/boomlet"
export CARGO_HOME="$source/target/deb/cargo-home"            # a fixed place, so libraries are not built again
dpkg-buildpackage --build=binary --unsigned-changes --unsigned-buildinfo "${@:2}"
cp "$work"/*.deb "$out/"
ls -la "$out"/*.deb
