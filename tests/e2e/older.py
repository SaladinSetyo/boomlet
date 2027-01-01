#!/usr/bin/env python3
"""After an update: a speaker whose effect was written by an older Boomlet gets the new filters, with the same settings,
inside sandbox.sh and screen.sh.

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


def go_back():
    """Until 0.3.2 a speaker had the filters that headphones have. So the headphones' file is made into the speaker's."""
    ours, theirs = file_of(BOX), file_of(PODS)
    name = lambda path: os.path.basename(path)[:-len(".conf")]
    old = open(theirs).read().replace(PODS, BOX).replace("AirPods Pro", "Box").replace(name(theirs), name(ours)).replace('"headphones"', '"speakers"')
    with open(ours, "w") as f:
        f.write(old)
    subprocess.run(["systemctl", "--user", "restart", "filter-chain.service"])
    until(lambda: effect_of("Box") and "deep:Add" not in effect_of("Box"))


def is_new():
    return "deep:Add" in (effect_of("Box") or {})


for sink, called in ((PODS, "AirPods Pro"), (BOX, "Box")):
    connect(sink, called)
    time.sleep(0.5)
    boomlet("setup")
choose(PODS)
time.sleep(0.5)
boomlet("preset", "film")
boomlet("space", "4")
pods = open(file_of(PODS)).read()
choose(BOX)
time.sleep(0.5)

go_back()
check(not is_new() and "space 4" in boomlet("status") and not is_new(), "(a file from an older version is loaded, and looking changes nothing)")
boomlet("kick", "5")
check(is_new() and "kick 5  treble 2  bass 4  space 4" in boomlet("status"), "a change in the terminal brings the new filters, and the other settings stay")

go_back()
window = subprocess.Popen([w.BOOMLET], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
check(until(is_new, 12), "so does opening the window")
check("kick 2  treble 2  bass 4  space 4" in boomlet("status"), "with the settings that were there")
began = subprocess.run(["sh", "-c", "cat $BOOMLET_SANDBOX/effect.pid"], capture_output=True, text=True).stdout
time.sleep(5)
check(began == subprocess.run(["sh", "-c", "cat $BOOMLET_SANDBOX/effect.pid"], capture_output=True, text=True).stdout, "once, and not again")
window.terminate()
window.wait()

go_back()
boomlet("setup")
check(until(is_new), "and so does setting it up again")
check(open(file_of(PODS)).read() == pods, "the headphones' own file was not touched")
raise SystemExit(1 if w.failures else 0)
