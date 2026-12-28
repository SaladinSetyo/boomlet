#!/bin/bash
# screenshots.sh: take the pictures in docs/screenshots again, from the built program (run make first).
# They are real windows with a real wave, on a virtual screen and a PipeWire of their own; nothing is heard.
set -euo pipefail
cd "$(dirname "$0")/.."
export BOOMLET_BIN=$PWD/target/release/boomlet BOOMLET_LOCALEDIR=$PWD/target/locale
export SCREEN=1800x1440 GDK_SCALE=2 GTK_EXTRA='gtk-font-name=Cantarell 11'
for style in dark light; do
    SCHEME=prefer-$style tests/e2e/sandbox.sh tests/e2e/screen.sh \
        python3 tests/e2e/screenshots.py "$BOOMLET_BIN" "docs/screenshots" "$style" 2>&1 | grep -v fusermount3 &
done
wait
ls docs/screenshots
