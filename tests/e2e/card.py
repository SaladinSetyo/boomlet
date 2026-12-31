#!/usr/bin/env python3
"""Stands in for pw-dump and pw-cli while a make-believe Bluetooth device is connected. PipeWire has no way to make one
without a radio, so its card is added to what pw-dump says, in the words of a real one. A new codec makes the output go
away and come back, as it does in real life. outputs.py puts this in place; everything else goes to the real tools.
"""
import json
import os
import re
import subprocess
import sys
import time

CARD = os.environ["BOOMLET_SANDBOX"] + "/card.json"
ID = 9999
tool, args = sys.argv[1], sys.argv[2:]
card = json.load(open(CARD))

if tool == "pw-dump":
    objects = json.loads(subprocess.run(["/usr/bin/pw-dump", *args], capture_output=True, text=True).stdout)
    for o in objects:
        props = (o.get("info") or {}).get("props") or {}
        if props.get("node.name") == card["sink"]:
            props.update({"device.id": ID, "card.profile.device": 1})
    profiles = [{"index": 0, "name": "off", "description": "Off", "available": "yes"}]
    profiles += [{"index": 131073 + i, "name": "a2dp-sink-%d" % i, "description": f"High Fidelity Playback (A2DP Sink, codec {name})", "available": "yes"}
                 for i, name in enumerate(card["codecs"])]
    profiles.append({"index": 196867, "name": "headset-head-unit", "description": "Headset Head Unit (HSP/HFP, codec LC3-24kHz)", "available": "yes"})
    objects.append({"id": ID, "type": "PipeWire:Interface:Device", "info": {
        "props": {"media.class": "Audio/Device", "device.api": "bluez5", "device.name": "bluez_card.test"},
        "params": {"Profile": [{"index": card["active"]}], "EnumProfile": profiles}}})
    json.dump(objects, sys.stdout)
elif args[:3] == ["s", str(ID), "Profile"]:
    card["asked"] = args[3]
    card["active"] = int(re.search(r"index: (\d+)", args[3]).group(1))
    json.dump(card, open(CARD, "w"))
    import outputs
    outputs.disconnect(card["sink"])
    time.sleep(1)
    outputs.connect(card["sink"], card["description"])
else:
    os.execv("/usr/bin/pw-cli", ["pw-cli", *args])
