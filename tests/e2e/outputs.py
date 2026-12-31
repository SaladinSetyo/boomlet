"""Stand-ins for outputs that come and go, inside sandbox.sh."""
import json
import os
import subprocess
import time

CARD = "alsa_output.pci-0000_00_1f.3-platform-sof_sdw.HiFi__"
SPEAKER, PHONES = CARD + "Speaker__sink", CARD + "Headphones__sink"
PODS, BOX = "bluez_output.00_00_00_00_00_01.1", "bluez_output.00_00_00_00_00_02.1"


def dump():
    return json.loads(subprocess.run(["pw-dump"], capture_output=True, text=True).stdout)


def nodes():
    return {o["info"]["props"]["node.name"]: o for o in dump() if "node.name" in ((o.get("info") or {}).get("props") or {})}


def choose(name):
    """Picks an output, as the sound settings do."""
    subprocess.run(["wpctl", "set-default", str(nodes()[name]["id"])], check=True)


def connect(name, description):
    """A Bluetooth output appears and is picked, as GNOME does with one it knows."""
    subprocess.run(["pw-cli", "create-node", "adapter", '{ factory.name = support.null-audio-sink node.name = "%s" node.description = "%s" '
                    'media.class = Audio/Sink object.linger = true audio.position = [ FL FR ] priority.session = 1010 }' % (name, description)],
                   capture_output=True, check=True)
    for _ in range(50):
        if name in nodes():
            break
        time.sleep(0.1)
    choose(name)


def connect_with_codecs(name, description, codecs):
    """The same with a choice of codecs; the first one plays. See card.py."""
    box = os.environ["BOOMLET_SANDBOX"]
    with open(box + "/card.json", "w") as f:
        json.dump({"sink": name, "description": description, "codecs": codecs, "active": 131073}, f)
    here = os.path.dirname(os.path.abspath(__file__))
    for tool in ("pw-dump", "pw-cli"):
        if not os.path.exists(f"{box}/bin/{tool}"):
            with open(f"{box}/bin/{tool}", "w") as f:
                f.write(f'#!/bin/bash\n[ -f "$BOOMLET_SANDBOX/card.json" ] && exec python3 -B "{here}/card.py" {tool} "$@"\nexec /usr/bin/{tool} "$@"\n')
            os.chmod(f"{box}/bin/{tool}", 0o755)
    connect(name, description)


def card():
    return json.load(open(os.environ["BOOMLET_SANDBOX"] + "/card.json"))


def volume(name):
    """The volume of an output as WirePlumber tells it: percent, and whether it is muted."""
    said = subprocess.run(["wpctl", "get-volume", str(nodes()[name]["id"])], capture_output=True, text=True).stdout
    return round(float(said.split()[1]) * 100), "MUTED" in said


def default():
    for o in dump():
        if (o.get("props") or {}).get("metadata.name") == "default":
            return next((m["value"]["name"] for m in o["metadata"] if m["key"] == "default.audio.sink"), None)


def disconnect(name):
    subprocess.run(["pw-cli", "destroy", str(nodes()[name]["id"])], capture_output=True)


def effect_of(description):
    """The controls of the running effect of an output, found by the name it carries."""
    for o in nodes().values():
        props = o["info"]["props"]
        if props.get("node.description") == f"Boomlet ({description})" and props.get("media.class") == "Audio/Sink":
            controls = {}
            for group in o["info"]["params"].get("Props", []):
                p = group.get("params") or []
                controls.update(zip(p[::2], p[1::2]))
            return controls
