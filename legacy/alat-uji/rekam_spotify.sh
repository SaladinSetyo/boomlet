#!/bin/bash
# rekam_spotify.sh <track id> <detik mulai> <durasi> <out.wav>: putar lagu acuan, rekam, lalu kembalikan lagu semula
M="gdbus call --session --dest org.mpris.MediaPlayer2.spotify --object-path /org/mpris/MediaPlayer2 --method"
G() { $M org.freedesktop.DBus.Properties.Get org.mpris.MediaPlayer2.Player "$1" 2>&1; }
trk() { G Metadata | grep -oE "/com/spotify/track/[A-Za-z0-9]+" | sed 's/.*\///'; }
pos() { G Position | grep -oE '[0-9]{3,}'; }
P=org.mpris.MediaPlayer2.Player
old=$(trk); oldpos=$(pos); echo "lagu semula $old @ ${oldpos}us"
buka() { $M $P.OpenUri "spotify:track:$1" >/dev/null; for _ in $(seq 20); do sleep 0.5; [ "$(trk)" = "$1" ] && break; done; sleep 1; $M $P.SetPosition "/com/spotify/track/$1" "$2" >/dev/null; sleep 1.5; echo "kini $(trk) @ $(pos)us $(G PlaybackStatus)"; }
buka "$1" "${2}000000"
if [ "$(trk)" = "$1" ]; then
  ser=$(pw-dump | python3 -I -c '
import json,sys
for o in json.load(sys.stdin):
    p=(o.get("info") or {}).get("props") or {}
    if p.get("media.class")=="Stream/Output/Audio" and p.get("node.name")=="spotify" and o["info"].get("state")=="running": print(p["object.serial"]); break')
  [ -n "$ser" ] && timeout "$3" pw-record --target "$ser" -P '{ stream.capture.sink=true }' --rate 48000 --channels 2 --format f32 "$4"
fi
[ -n "$old" ] && [ "$old" != "$1" ] && buka "$old" "$oldpos"
