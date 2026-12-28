#!/bin/bash
# screen.sh COMMAND...: run a command on its own virtual screen, with a calm, known desktop. Use inside sandbox.sh.
set -eu
n=$(( 100 + RANDOM % 800 ))
Xvfb ":$n" -screen 0 "${SCREEN:-900x720}x24" >/dev/null 2>&1 & x=$!
trap 'kill $x 2>/dev/null' EXIT
sleep 1
mkdir -p "$XDG_CONFIG_HOME/gtk-4.0"
printf '[Settings]\ngtk-decoration-layout=close,minimize,maximize:\n%s\n' "${GTK_EXTRA:-}" > "$XDG_CONFIG_HOME/gtk-4.0/settings.ini"
export DISPLAY=":$n" GDK_BACKEND=x11 GSK_RENDERER=cairo GSETTINGS_BACKEND=memory GDK_DEBUG=no-portals ADW_DISABLE_PORTAL=1
export ADW_DEBUG_COLOR_SCHEME="${SCHEME:-prefer-dark}" GTK_A11Y=atspi
"$@"
