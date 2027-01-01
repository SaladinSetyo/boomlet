#!/usr/bin/env python3
"""After an update: headphones and speakers whose effect was written by an older Boomlet get the new filters, with the same
settings, inside sandbox.sh and screen.sh.

  older.py BOOMLET PICTURES
"""
import glob
import os
import subprocess
import time
import window as w
from outputs import BOX, PODS, choose, connect, effect_of
from window import check, until

FOLDER = os.path.dirname(w.EFFECT)


def boomlet(*words):
    return subprocess.run([w.BOOMLET, *words], capture_output=True, text=True).stdout


def file_of(sink):
    return next(f for f in glob.glob(FOLDER + "/boomlet_*.conf") if sink in open(f).read())


def go_back(sink, called):
    """What an older version wrote is known by a control that is missing. Here it has another name."""
    path = file_of(sink)
    new = open(path).read()
    old = new.replace(" name = deep ", " name = before ").replace('"deep:', '"before:')
    assert old != new
    with open(path, "w") as f:
        f.write(old)
    subprocess.run(["systemctl", "--user", "restart", "filter-chain.service"])
    until(lambda: effect_of(called) and not is_new(called))


def is_new(called):
    return "deep:Add" in (effect_of(called) or {})


def service():
    return open(os.environ["BOOMLET_SANDBOX"] + "/effect.pid").read()


for sink, called in ((PODS, "AirPods Pro"), (BOX, "Box")):
    connect(sink, called)
    time.sleep(0.5)
    boomlet("setup")
    boomlet("preset", "podcast")
    boomlet("space", "4")

kick = {"AirPods Pro": "kick 1  treble 3  bass 1  space 4", "Box": "kick 0  treble 1  bass 2  space 4"}
for sink, called, other in ((PODS, "AirPods Pro", BOX), (BOX, "Box", PODS)):
    print(f"{called}:")
    choose(sink)
    time.sleep(0.5)
    untouched = open(file_of(other)).read()

    go_back(sink, called)
    check(not is_new(called) and "space 4" in boomlet("status") and not is_new(called), "(a file from an older version is loaded, and looking changes nothing)")
    boomlet("kick", "5")
    check(is_new(called) and "kick 5" + kick[called][6:] in boomlet("status"), "a change in the terminal brings the new filters, and the other settings stay")
    boomlet("kick", kick[called][5])

    go_back(sink, called)
    window = subprocess.Popen([w.BOOMLET], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    check(until(lambda: is_new(called), 12), "so does opening the window")
    check(kick[called] in boomlet("status"), "with the settings that were there")
    began = service()
    time.sleep(3)
    check(began == service(), "once, and not again")
    window.terminate()
    window.wait()

    go_back(sink, called)
    boomlet("setup")
    check(until(lambda: is_new(called)), "and so does setting it up again")
    check(open(file_of(other)).read() == untouched, "the file of the other output was not touched")
raise SystemExit(1 if w.failures else 0)
