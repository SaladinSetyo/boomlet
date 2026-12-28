#!/bin/bash
# all.sh BOOMLET PICTURES: every sound and window test, each on a PipeWire of its own, side by side.
set -u
here=$(dirname "$(realpath "$0")")
export BOOMLET_BIN; BOOMLET_BIN=$(realpath "$1")
pictures=$(realpath -m "$2")
export BOOMLET_LOCALEDIR=${BOOMLET_LOCALEDIR:-$here/../../target/locale}
mkdir -p "$pictures"
names=() jobs=()
run() {
    local name=$1; shift
    timeout 170 "$@" > "$pictures/$name.log" 2>&1 &
    names+=("$name") jobs+=($!)
}
for test in baseline identical live switch; do
    run "sound-$test" "$here/sandbox.sh" python3 "$here/audio.py" "$BOOMLET_BIN" "$test"
done
run window "$here/sandbox.sh" "$here/screen.sh" python3 "$here/window.py" "$BOOMLET_BIN" "$pictures"
run edges "$here/edges.sh" "$BOOMLET_BIN" "$pictures"

failed=0
for i in "${!jobs[@]}"; do
    if wait "${jobs[$i]}"; then result=passed; else result=FAILED; failed=1; fi
    echo "== ${names[$i]}: $result"
    grep -v -e fusermount3 -e '^$' "$pictures/${names[$i]}.log"
done
exit $failed
