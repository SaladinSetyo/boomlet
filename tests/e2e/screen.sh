#!/bin/bash
# screen.sh COMMAND...: run a command on its own virtual screen, with a calm, known desktop. Use inside sandbox.sh.
set -eu
# Xvfb picks a free number and tells it; a number picked here could belong to a test that runs at the same time.
Xvfb -displayfd 3 -screen 0 "${SCREEN:-900x720}x24" 3> "$BOOMLET_SANDBOX/display" >/dev/null 2>&1 & x=$!
echo $x > "$BOOMLET_SANDBOX/xvfb.pid"
trap 'kill $x 2>/dev/null' EXIT
for _ in $(seq 100); do [ -s "$BOOMLET_SANDBOX/display" ] && break; sleep 0.1; done
n=$(cat "$BOOMLET_SANDBOX/display")
mkdir -p "$XDG_CONFIG_HOME/gtk-4.0"
printf '[Settings]\ngtk-decoration-layout=close,minimize,maximize:\n%s\n' "${GTK_EXTRA:-}" > "$XDG_CONFIG_HOME/gtk-4.0/settings.ini"
export DISPLAY=":$n" GDK_BACKEND=x11 GSK_RENDERER=cairo GSETTINGS_BACKEND=memory GDK_DEBUG=no-portals ADW_DISABLE_PORTAL=1
export ADW_DEBUG_COLOR_SCHEME="${SCHEME:-prefer-dark}" GTK_A11Y=atspi
# Services the session bus starts later need to know this screen; the accessibility registry hangs without it.
dbus-update-activation-environment DISPLAY GDK_BACKEND 2>/dev/null || true
# An app that starts before the accessibility bus is up is never listed on it.
gdbus call --session --timeout 20 --dest org.a11y.Bus --object-path /org/a11y/bus --method org.a11y.Bus.GetAddress >/dev/null 2>&1 || true
"$@"
