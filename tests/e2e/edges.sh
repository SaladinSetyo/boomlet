#!/bin/bash
# edges.sh BOOMLET PICTURES: another laptop, a first start, the Indonesian window and the light style.
set -u
here=$(dirname "$(realpath "$0")")
boomlet=$(realpath "$1")
pictures=$(realpath -m "$2")
failed=0

# look NAME TEXT VAR=VALUE...: opens the window, waits for TEXT, takes a picture and tells whether the effect's file is there.
look() {
    local name=$1 text=$2; shift 2
    env HERE="$here" TEXT="$text" "$@" "$here/sandbox.sh" "$here/screen.sh" bash -c '
        "$0" > "$BOOMLET_SANDBOX/app.log" 2>&1 & app=$!
        python3 "$HERE/says.py" "$TEXT"
        sleep 0.5
        [ -n "${KEYS:-}" ] && python3 "$HERE/keys.py" Control r
        [ -n "${KEYS:-}" ] && "$0" kick 8 >/dev/null 2>&1 && echo "the command did not refuse"
        import -window root "$1"
        ls "$XDG_CONFIG_HOME"/pipewire/filter-chain.conf.d/*.conf >/dev/null 2>&1 && echo "file: written" || echo "file: none"
        kill $app; wait $app 2>/dev/null
        grep -E "CRITICAL|WARNING \*\*|panicked" "$BOOMLET_SANDBOX/app.log" | grep -v -e DRI3 -e gdk_frame_timings
        true' "$boomlet" "$pictures/$name.png" 2>&1 | grep -v fusermount3
}
expect() {
    if [ "$2" = "$3" ]; then echo "ok    $1"; else echo "FAIL  $1: $2"; failed=1; fi
}

unset BOOMLET_BIN BOOMLET_CONF
expect "another laptop: it offers to shape what is there, and neither keys nor the command change anything before that" \
    "$(look 9-other-laptop 'does not shape Headphones yet' BOOMLET_SINKS=Headphones KEYS=1)" "file: none"
expect "first start: it offers to start, and writes nothing until you ask" "$(look 10-first-start 'Start Effect' A=1)" "file: none"
# Any real locale will do; LANGUAGE picks the translation. The plain C locale never translates.
locale=$(locale -a | grep -i -m1 -E '^(id_ID|en_US)\.utf-?8$')
expect "Indonesian: the window is translated" \
    "$(look 11-indonesian 'Sedang mengatur speaker laptop' BOOMLET_BIN="$boomlet" LANGUAGE=id LC_ALL="$locale")" "file: written"
expect "light style: no warnings" "$(look 12-light 'Shaping the laptop speaker' BOOMLET_BIN="$boomlet" SCHEME=prefer-light)" "file: written"
exit $failed
