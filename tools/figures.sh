#!/bin/bash
# figures.sh: measure and draw the pictures in docs/figures again, from the built program (run make first).
# What they show is recorded at the output of a real PipeWire of its own; nothing is heard. Needs python3-matplotlib.
set -euo pipefail
cd "$(dirname "$0")/.."
export BOOMLET_BIN=$PWD/target/release/boomlet
mkdir -p docs/figures
tests/e2e/sandbox.sh python3 tests/e2e/figures.py "$BOOMLET_BIN" docs/figures
ls docs/figures
