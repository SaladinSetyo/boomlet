#!/usr/bin/env python3
"""The menu under the name of the output: volume, outputs and codec. Everything is checked with WirePlumber, which the
menu shares with the desktop's own sound settings. Runs inside sandbox.sh and screen.sh.

  menu.py BOOMLET PICTURES
"""
import os
import re
import subprocess
import time
import outputs
from window import BOOMLET, Atspi, check, everything, failures, find, focus, key, picture, press, texts, until


def main():
    log = open(os.environ["BOOMLET_SANDBOX"] + "/menu.log", "w+")
    window = subprocess.Popen([BOOMLET], stdout=log, stderr=log)
    until(lambda: "Shaping the laptop speaker" in texts(), 10)
    run = lambda *words: subprocess.run([BOOMLET, *words], capture_output=True, text=True, env={**os.environ, "LC_ALL": "C.UTF-8"})
    slider = lambda: Atspi.Value.get_current_value(find("Volume", "slider"))
    press("Output: Laptop Speaker")
    check(until(lambda: find("Volume", "slider") and find("Headphones", "radio button")), "the menu has the volume and the outputs")
    focus("Volume")
    for _ in range(10):
        key("Left")
    check(until(lambda: outputs.volume(outputs.SPEAKER) == (90, False)), f"the volume goes from 100 to 90: {outputs.volume(outputs.SPEAKER)}")
    press("Mute")
    check(until(lambda: outputs.volume(outputs.SPEAKER) == (90, True) and find("Unmute")), "Mute silences it and keeps the volume")
    time.sleep(1)
    picture("18-menu")
    focus("Volume")
    key("Right")
    check(until(lambda: outputs.volume(outputs.SPEAKER) == (91, False)), "moving the volume brings the sound back")
    subprocess.run(["wpctl", "set-volume", str(outputs.nodes()[outputs.SPEAKER]["id"]), "40%"])
    check(until(lambda: slider() == 40, 3), "the volume keys of the laptop move it too")
    press("Headphones")
    check(until(lambda: outputs.default() == outputs.PHONES and find("Output: Headphones"), 5), "another output: the sound goes there and the window with it")

    outputs.connect_with_codecs(outputs.PODS, "AirPods Pro", ["AAC", "SBC-XQ", "SBC"])
    until(lambda: find("Output: AirPods Pro"), 6)
    time.sleep(0.5)
    press("Output: AirPods Pro")
    check(until(lambda: find("SBC-XQ", "radio button") and find("AAC", "radio button")), "Bluetooth: the menu lists the codecs")
    check(not find("LC3-24kHz"), "but not those for calls")
    time.sleep(0.3)
    picture("19-codec")
    press("SBC-XQ")
    check(until(lambda: "index: 131074" in outputs.card().get("asked", "") and "save: true" in outputs.card()["asked"]), "SBC-XQ: the device is asked for it, and to remember it")
    active = lambda: [n.get_name() for n in everything() if n.get_role_name() == "radio button" and n.get_state_set().contains(Atspi.StateType.CHECKED)]
    until(lambda: outputs.default() == outputs.PODS, 8)
    time.sleep(1)
    if not find("SBC-XQ"):
        press("Output: AirPods Pro")
    check(until(lambda: "SBC-XQ" in active() and "AirPods Pro" in active(), 6), "the AirPods come back with it, and the window is still theirs")
    key("Escape")
    time.sleep(0.4)

    check(run("codec").stdout == "  AAC\n* SBC-XQ\n  SBC\n", "the command lists the same codecs")
    check(run("codec", "aac").returncode == 0 and "* AAC" in run("codec").stdout, "and changes them")
    closed, end = os.pipe()
    os.close(closed)
    said = subprocess.run([BOOMLET, "codec"], stdout=end, stderr=subprocess.PIPE, text=True)
    os.close(end)
    check((said.returncode, said.stderr) == (0, ""), "it does not mind when nobody reads the list to the end, as with head")
    check(run("volume", "55").returncode == 0 and run("volume").stdout == "55%\n" and outputs.volume(outputs.PODS)[0] == 55, "the command sets the volume")
    check([run("volume", w).returncode for w in ("101", "-1", "x")] == [2, 2, 2] and run("output", "radio").returncode == 2, "and refuses what makes no sense")
    check(run("output", "laptop").returncode == 0 and until(lambda: outputs.default() == outputs.SPEAKER), "and goes back to the laptop")
    check("no codec" in run("codec").stderr, "which has no codec")
    outputs.disconnect(outputs.PODS)
    os.remove(os.environ["BOOMLET_SANDBOX"] + "/card.json")
    run("volume", "100")
    check(until(lambda: find("Output: Laptop Speaker"), 6), "the window is the laptop's again")
    key("Control", "q")
    check(until(lambda: window.poll() is not None and [window.returncode], 5) == [0], "it closes cleanly")
    log.seek(0)
    bad = [l for l in log.read().splitlines() if re.search(r"CRITICAL|WARNING \*\*|panicked", l) and "DRI3" not in l and "gdk_frame_timings" not in l]
    check(not bad, "no warnings from GTK" + "".join("\n      " + l for l in bad[:8]))
    raise SystemExit(1 if failures else 0)


main()
