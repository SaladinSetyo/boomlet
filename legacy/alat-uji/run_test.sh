#!/bin/bash
# run_test.sh <in.wav> <out.wav>: putar lewat filter ke output virtual (tidak terdengar), rekam hasilnya
S=$(dirname "$(readlink -f "$0")"); cd "$S"
mkdir -p xdg/pipewire/filter-chain.conf.d; cp test.conf xdg/pipewire/filter-chain.conf.d/
MOD=$(pactl load-module module-null-sink sink_name=uji_null rate=48000 channels=2 sink_properties='priority.session=0 priority.driver=2000')
trap 'kill $FP $RP 2>/dev/null; pactl unload-module $MOD' EXIT
sleep 1; XDG_CONFIG_HOME=$S/xdg pipewire -c filter-chain.conf > fc.log 2>&1 & FP=$!
sleep 2
pw-record --target 0 -P '{ node.name=uji_rec }' --rate 48000 --channels 2 --format f32 "$2" & RP=$!
sleep 1; pw-link uji_null:monitor_FL uji_rec:input_FL; pw-link uji_null:monitor_FR uji_rec:input_FR
sleep 0.5; pw-play --target uji_null "$1" & PP=$!
sleep 2; pw-link -l | grep -A2 'uji_rec:input'; echo "== default: $(pactl get-default-sink)"
echo "== cpu filter 5 dtk"; a=$(awk '{print $14+$15}' /proc/$FP/stat); sleep 5; b=$(awk '{print $14+$15}' /proc/$FP/stat); echo "$(( (b-a)*100/500 ))% dari 1 core"
wait $PP; sleep 0.5; cat fc.log
