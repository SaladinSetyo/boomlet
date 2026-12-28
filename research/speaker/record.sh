#!/bin/bash
# ukur.sh <berkas.wav> <node tujuan> <node perekam> <awalan port rekam> <out.wav>
cd "$(dirname "$(readlink -f "$0")")"; d=$(python3 -I -c "from scipy.io import wavfile as w;import sys;r,x=w.read(sys.argv[1]);print(int(len(x)/r)+3)" "$1")
timeout $((d+6)) pw-record --target 0 -P '{ node.name=ukur_rec }' --rate 48000 --channels 2 --format f32 "$5" & R=$!
timeout $((d+6)) pw-play --target 0 -P '{ node.name=ukur_main }' "$1" & M=$!
for i in $(seq 40); do pw-link -o 2>/dev/null | grep -q '^ukur_main' && pw-link -i 2>/dev/null | grep -q '^ukur_rec' && break; sleep 0.1; done
pw-link "$3:$4_FL" ukur_rec:input_FL; pw-link "$3:$4_FR" ukur_rec:input_FR; sleep 0.4
pw-link ukur_main:output_FL "$2:playback_FL"; pw-link ukur_main:output_FR "$2:playback_FR"
wait $M; sleep 0.4; kill -INT $R; wait $R 2>/dev/null; ls -la "$5"
