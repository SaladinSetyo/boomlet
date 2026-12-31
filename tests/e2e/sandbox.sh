#!/bin/bash
# sandbox.sh COMMAND...: run a command beside its own PipeWire, with stand-ins for the laptop's speaker and headphones.
# Nothing here can reach the real audio: the sockets, settings and session bus all live in a temporary folder.
set -euo pipefail
dir=$(mktemp -d "${TMPDIR:-/tmp}/boomlet-test.XXXXXX")
export XDG_RUNTIME_DIR=$dir/run XDG_CONFIG_HOME=$dir/config XDG_STATE_HOME=$dir/state XDG_CACHE_HOME=$dir/cache
export BOOMLET_SANDBOX=$dir
unset PIPEWIRE_REMOTE PIPEWIRE_RUNTIME_DIR PULSE_SERVER DBUS_SESSION_BUS_ADDRESS WAYLAND_DISPLAY
mkdir -p -m 700 "$XDG_RUNTIME_DIR"
mkdir -p "$XDG_CONFIG_HOME"/{pipewire/pipewire.conf.d,pipewire/filter-chain.conf.d,wireplumber/wireplumber.conf.d} "$XDG_STATE_HOME" "$XDG_CACHE_HOME"

card=alsa_output.pci-0000_00_1f.3-platform-sof_sdw.HiFi__
sink() {
    echo "{ factory = adapter args = { factory.name = support.null-audio-sink node.name = \"$card$1__sink\" node.description = \"$1\""
    echo "  media.class = Audio/Sink object.linger = true audio.position = [ FL FR ] priority.session = $2 } }"
}
# BOOMLET_SINKS=Headphones stands for a laptop with other hardware.
{ echo 'context.objects = ['; for s in ${BOOMLET_SINKS:-Speaker Headphones}; do sink "$s" "$([ "$s" = Speaker ] && echo 1000 || echo 900)"; done; echo ']'; } > "$XDG_CONFIG_HOME/pipewire/pipewire.conf.d/test.conf"
# No hardware: only the stand-ins exist.
cat > "$XDG_CONFIG_HOME/wireplumber/wireplumber.conf.d/test.conf" <<'CONF'
wireplumber.profiles = {
  main = {
    monitor.alsa = disabled
    monitor.alsa-midi = disabled
    monitor.bluez = disabled
    monitor.bluez-midi = disabled
    monitor.v4l2 = disabled
    monitor.libcamera = disabled
  }
}
CONF

# Stands in for systemd: starts the service that holds the effects again, and nothing else.
mkdir "$dir/bin"
cat > "$dir/bin/systemctl" <<'SH'
#!/bin/bash
[ "$*" = "--user restart filter-chain.service" ] || exit 0
[ -f "$BOOMLET_SANDBOX/effect.pid" ] && kill "$(cat "$BOOMLET_SANDBOX/effect.pid")" 2>/dev/null
pipewire -c filter-chain.conf >> "$BOOMLET_SANDBOX/effect.log" 2>&1 & echo $! > "$BOOMLET_SANDBOX/effect.pid"
SH
chmod +x "$dir/bin/systemctl"
export PATH=$dir/bin:$PATH

pids=()
# Everything started in here carries the name of this folder, whatever it is called and whoever started it: also players
# with a session of their own, and services that were started again. Nothing else does.
ours() { grep -lsz "^BOOMLET_SANDBOX=$dir$" /proc/[0-9]*/environ | cut -d/ -f3 || true; }
cleanup() {
    local left signal=TERM quiet=0
    trap '' TERM INT HUP PIPE                                 # nothing interrupts this
    export -n BOOMLET_SANDBOX                                # the tools used here are not what is being looked for
    kill "${pids[@]}" 2>/dev/null || true
    for round in $(seq 60); do
        left=$(ours)
        # Twice nothing: something may start another program just while it is being looked for.
        if [ -z "$left" ]; then quiet=$((quiet + 1)); [ $quiet = 2 ] && break; else quiet=0; fi
        # The accessibility bus does not stop when asked after its session is gone.
        [ "$round" = 20 ] && signal=KILL
        # shellcheck disable=SC2086
        [ -z "$left" ] || kill -$signal $left 2>/dev/null || true
        sleep 0.05
    done
    [ -n "${BOOMLET_KEEP:-}" ] && echo "kept $dir" || rm -rf "$dir"
}
trap cleanup EXIT
# A test that is cut off cleans up too.
trap 'exit 143' TERM INT HUP
start() { "$@" >>"$dir/$(basename "$1").log" 2>&1 & pids+=($!); echo $! > "$dir/$(basename "$1").pid"; }
start dbus-daemon --session --nofork --address="unix:path=$XDG_RUNTIME_DIR/bus"
export DBUS_SESSION_BUS_ADDRESS="unix:path=$XDG_RUNTIME_DIR/bus"
start pipewire
for _ in $(seq 50); do [ -S "$XDG_RUNTIME_DIR/pipewire-0" ] && break; sleep 0.1; done
start wireplumber
# The speaker is the usual output of a laptop with nothing plugged in. Boomlet works on the output that plays.
[ "${BOOMLET_SINKS:-Speaker}" = Headphones ] || for _ in $(seq 50); do pw-metadata -n default 0 default.audio.sink 2>/dev/null | grep -q Speaker__sink && break; sleep 0.1; done
# BOOMLET_BIN writes the effect's file and the effect starts, as at login. BOOMLET_CONF uses a ready file instead.
effect=$XDG_CONFIG_HOME/pipewire/filter-chain.conf.d/speaker-nendang.conf
if [ -n "${BOOMLET_CONF:-}" ]; then cp "$BOOMLET_CONF" "$effect"
elif [ -n "${BOOMLET_BIN:-}" ]; then "$BOOMLET_BIN" reset >/dev/null 2>&1 || true; fi
ready=__sink:playback_FL
if [ -f "$effect" ]; then
    main=$(cat "$dir/pipewire.pid")
    start pipewire -c filter-chain.conf
    mv "$dir/pipewire.pid" "$dir/effect.pid"; echo "$main" > "$dir/pipewire.pid"
    ready=speaker_nendang.input:playback_FL
fi
for _ in $(seq 50); do pw-link -i 2>/dev/null | grep -q "$ready" && break; sleep 0.1; done
sleep 0.5
"$@"
