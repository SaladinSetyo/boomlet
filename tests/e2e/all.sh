#!/bin/bash
# all.sh BOOMLET PICTURES: every sound and window test, each on a PipeWire of its own, side by side.
set -u
here=$(dirname "$(realpath "$0")")
export BOOMLET_BIN; BOOMLET_BIN=$(realpath "$1")
pictures=$(realpath -m "$2")
export BOOMLET_LOCALEDIR=${BOOMLET_LOCALEDIR:-$here/../../target/locale}
mkdir -p "$pictures"
failed=0 names=() jobs=()
run() {
    local name=$1; shift
    timeout 400 "$@" > "$pictures/$name.log" 2>&1 &
    names+=("$name") jobs+=($!)
}
finish() {                                                   # wait for everything started so far, and tell what it said
    for i in "${!jobs[@]}"; do
        if wait "${jobs[$i]}"; then result=passed; else result=FAILED; failed=1; fi
        echo "== ${names[$i]}: $result"
        grep -v -e fusermount3 -e '^$' "$pictures/${names[$i]}.log"
    done
    names=() jobs=()
}
# The sound tests compare sample by sample and need an even flow. On a small computer they run one after another, before
# the window tests, which keep a processor busy with drawing.
small=$([ "$(nproc)" -lt 8 ] && echo yes || true)
for test in baseline identical live switch outside box moving; do
    run "sound-$test" "$here/sandbox.sh" python3 "$here/audio.py" "$BOOMLET_BIN" "$test"
    [ -n "$small" ] && finish
done
run window "$here/sandbox.sh" "$here/screen.sh" python3 "$here/window.py" "$BOOMLET_BIN" "$pictures"
[ -n "$small" ] && finish
run menu "$here/sandbox.sh" "$here/screen.sh" python3 "$here/menu.py" "$BOOMLET_BIN" "$pictures"
[ -n "$small" ] && finish
run trouble "$here/sandbox.sh" "$here/screen.sh" python3 "$here/trouble.py" "$BOOMLET_BIN" "$pictures"
[ -n "$small" ] && finish
run older "$here/sandbox.sh" "$here/screen.sh" python3 "$here/older.py" "$BOOMLET_BIN" "$pictures"
[ -n "$small" ] && finish
run edges "$here/edges.sh" "$BOOMLET_BIN" "$pictures"
finish
exit $failed
