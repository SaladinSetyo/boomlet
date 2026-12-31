#!/usr/bin/env python3
"""What goes wrong in real life, inside sandbox.sh and screen.sh: odd names, a sound system that restarts, a change cut
off in the middle, files that are broken or cannot be written.

  trouble.py BOOMLET PICTURES
"""
import json
import os
import re
import signal
import subprocess
import time
import window as w
from window import check, until

BOX = os.environ["BOOMLET_SANDBOX"]
MONITOR = w.CARD + "Speaker__sink:monitor_FL"
mine = []


def start(*command):
    log = open(BOX + "/again.log", "a")
    mine.append(subprocess.Popen(command, stdout=log, stderr=log))


def stop(name):
    os.kill(int(open(f"{BOX}/{name}.pid").read()), 15)


def notices():
    """Everything the window says that is not one of its fixed texts."""
    return sorted({t for t in w.texts() if re.search(r"pw-|Error|error|PipeWire|failed", t)})


def meter_linked():
    links = subprocess.run(["pw-link", "-l"], capture_output=True, text=True).stdout
    return any(re.match(r"boomlet_meter_\d+:input_FL", a) and MONITOR in b for a, b in zip(links.splitlines(), links.splitlines()[1:]))


def wave_moves():
    """Two pictures of the graph a moment apart: with a song playing they differ in many places."""
    for name in ("a", "b"):
        subprocess.run(["import", "-window", "root", "-crop", "760x150+50+310", f"{BOX}/{name}.png"], stderr=subprocess.DEVNULL)
        time.sleep(0.15)
    said = subprocess.run(["compare", "-metric", "AE", "-fuzz", "2%", f"{BOX}/a.png", f"{BOX}/b.png", "null:"], capture_output=True, text=True).stderr
    return float((said.split() or ["0"])[0]) > 400


def play():
    """The test song, over and over, until it is stopped."""
    return subprocess.Popen(["sh", "-c", 'while [ -f "$0" ]; do pw-play "$0"; done', BOX + "/loop.wav"], start_new_session=True)


def silence(song):
    os.killpg(song.pid, 15)
    song.wait()


def opens_on_a_slow_screen():
    """Opens the app while a song plays and the screen stands still at different moments, so sound arrives before the
    window has a size. With a real graphics card that is the usual order."""
    screen, closed = int(open(BOX + "/xvfb.pid").read()), []
    for i in range(12):
        app = subprocess.Popen([w.BOOMLET], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        time.sleep(0.10 + 0.02 * i)
        os.kill(screen, signal.SIGSTOP)
        time.sleep(0.6)
        os.kill(screen, signal.SIGCONT)
        time.sleep(0.7)
        if app.poll() is not None:
            closed.append(i)
        app.terminate()
        app.wait()
    return closed


def save_as(name):
    w.press("Save as Preset")
    until(lambda: w.find("Cancel"))
    time.sleep(0.4)
    entry = until(lambda: [n for n in w.everything() if n.get_role_name() in ("text", "entry", "text box") and n.get_editable_text_iface()])
    entry[0].get_editable_text_iface().set_text_contents(name)
    time.sleep(0.3)
    w.key("Return")
    time.sleep(0.5)


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    subprocess.run(["python3", "-I", here + "/../../legacy/alat-uji/keras.py", "buat", BOX + "/song.wav"])
    subprocess.run(["python3", "-I", "-W", "ignore", "-c", "import sys; from scipy.io import wavfile as w; r, x = w.read(sys.argv[1]); "
                    "w.write(sys.argv[2], r, x[r * 10:r * 18])", BOX + "/song.wav", BOX + "/loop.wav"])
    song = play()
    time.sleep(1)
    closed = opens_on_a_slow_screen()
    check(not closed, f"it opens 12 times out of 12 while a song plays on a slow screen (closed by itself: {len(closed)})")
    log = open(BOX + "/trouble-window.log", "w+")
    window = subprocess.Popen([w.BOOMLET], stdout=log, stderr=log)
    # Only what happens after the window is drawn counts; its appearance is a change in the picture too.
    until(lambda: w.find("Equalizer"), 10)
    time.sleep(0.3)
    began = time.time()
    check(until(wave_moves, 10) and time.time() - began < 1, f"the wave moves as soon as the window is there ({time.time() - began:.1f} s)")
    until(lambda: "Shaping the laptop speaker" in w.texts(), 10)
    silence(song)
    check(until(lambda: not wave_moves(), 5), "it rests when the song stops")

    subprocess.run([w.BOOMLET, "kick", "3"], capture_output=True)
    until(lambda: "Your own sound, not saved as a preset yet" in w.texts())
    save_as("R&B <loud>")
    check(until(lambda: "Saved R&B <loud>" in w.texts()), "a name with & and < is shown as it was typed")
    subprocess.run([w.BOOMLET, "kick", "2"], capture_output=True)
    until(lambda: "Your own sound, not saved as a preset yet" in w.texts())
    save_as("A very long name for a preset that someone typed without thinking about how wide a window is " * 2)
    long_name = json.load(open(w.PRESETS))["presets"][-1]["name"]
    time.sleep(0.5)
    width = max((n.get_extents(w.Atspi.CoordType.WINDOW).x + n.get_extents(w.Atspi.CoordType.WINDOW).width for n in w.everything()
                 if n.get_role_name() == "switch"), default=0)
    check(0 < width <= 900, f"a long name does not push the window apart (the switch ends at {width})")
    w.picture("13-names")

    # A change that is cut off halfway leaves both equalizer paths half open.
    node = next(o["id"] for o in json.loads(subprocess.run(["pw-dump"], capture_output=True, text=True).stdout)
                if ((o.get("info") or {}).get("props") or {}).get("node.name") == "speaker_nendang.input")
    subprocess.run([w.BOOMLET, "reset"], capture_output=True)
    half = " ".join(f'"swap{c}:Gain {i}" 0.5' for c in "LR" for i in (1, 2))
    subprocess.run(["pw-cli", "s", str(node), "Props", "{ params = [ %s ] }" % half], capture_output=True)
    subprocess.run([w.BOOMLET, "reset"], capture_output=True)
    gains = sorted(round(w.effect()[0][f"swapL:Gain {i}"], 3) for i in (1, 2))
    check(gains == [0, 1], f"a change that was cut off is put right by the next one: {gains}")

    w.press("My Presets")
    time.sleep(0.4)
    w.press("Delete " + long_name)
    until(lambda: w.find("Undo"))
    subprocess.run([w.BOOMLET, "kick", "1"], capture_output=True)
    until(lambda: "Your own sound, not saved as a preset yet" in w.texts())
    save_as(long_name)
    w.press("Undo")
    time.sleep(0.6)
    names = [p["name"] for p in json.load(open(w.PRESETS))["presets"]]
    check(len(names) == len(set(names)) == 2, f"Undo does not bring back a name that is in use again: {len(names)} presets")

    check(until(meter_linked), "the wave listens to the speaker")

    def speaker_is():
        dump = json.loads(subprocess.run(["pw-dump"], capture_output=True, text=True).stdout)
        return next(o["info"]["state"] for o in dump if ((o.get("info") or {}).get("props") or {}).get("node.name") == w.CARD + "Speaker__sink")
    song = play()
    check(until(lambda: speaker_is() == "running") and until(wave_moves), "a song wakes the speaker and the wave")
    silence(song)
    check(until(lambda: speaker_is() == "suspended", 12), "and with the window open it goes to sleep again when the song stops")
    # When WirePlumber restarts, or the laptop wakes up, the speaker is a new one with the old name.
    dump = json.loads(subprocess.run(["pw-dump"], capture_output=True, text=True).stdout)
    speaker = next(o["id"] for o in dump if ((o.get("info") or {}).get("props") or {}).get("node.name") == w.CARD + "Speaker__sink")
    subprocess.run(["pw-cli", "destroy", str(speaker)], capture_output=True)
    time.sleep(1)
    check(not meter_linked(), "(the speaker is gone for a moment)")
    subprocess.run(["pw-cli", "create-node", "adapter", '{ factory.name = support.null-audio-sink node.name = "%sSpeaker__sink" node.description = Speaker '
                    'media.class = Audio/Sink object.linger = true audio.position = [ FL FR ] priority.session = 1000 }' % w.CARD], capture_output=True)
    check(until(meter_linked, 12), "the wave listens to the new speaker")
    song = play()
    check(until(wave_moves), "and moves with it")
    silence(song)

    stop("effect")
    stop("wireplumber")
    stop("pipewire")
    time.sleep(13)
    said = notices()
    check(len(said) == 1 and "PipeWire is not running" in said[0], f"without PipeWire the window says so: {said}")
    w.picture("14-no-pipewire")
    start("pipewire")
    until(lambda: os.path.exists(os.environ["XDG_RUNTIME_DIR"] + "/pipewire-0"))
    time.sleep(1)
    start("wireplumber")
    start("pipewire", "-c", "filter-chain.conf")
    check(until(lambda: "Shaping the laptop speaker" in w.texts(), 12), "it recovers by itself when PipeWire is back")
    time.sleep(1)
    check(not notices(), f"and no old messages are left to read: {notices()}")
    song = play()
    check(until(wave_moves, 12), "the wave comes back too")
    silence(song)

    # Files that cannot be used.
    with open(w.PRESETS, "w") as f:
        f.write("{ this is not json")
    folder = os.path.dirname(w.EFFECT)
    os.chmod(folder, 0o500)
    w.press("Film")
    told = until(lambda: any("speaker-nendang.conf" in t for t in w.texts()), 4)
    check(told or os.geteuid() == 0, "when the settings cannot be saved, the window says so")
    os.chmod(folder, 0o700)
    time.sleep(0.5)
    w.press("Podcast")
    check(until(lambda: w.saved()["kick"] == 1), "and saves again once it can")

    w.key("Control", "q")
    code = until(lambda: window.poll() is not None and [window.returncode], 5)
    check(code == [0], f"it still closes cleanly ({code})")
    second = subprocess.Popen([w.BOOMLET], stdout=log, stderr=log)
    check(until(lambda: w.find("Equalizer"), 10), "it opens with a preset file that is broken")
    second.terminate()
    second.wait()
    log.seek(0)
    bad = [l for l in log.read().splitlines() if re.search(r"CRITICAL|WARNING \*\*|panicked", l) and "DRI3" not in l and "gdk_frame_timings" not in l]
    check(not bad, "no warnings from GTK" + "".join("\n      " + l for l in bad[:8]))
    for p in reversed(mine):
        p.terminate()
    raise SystemExit(1 if w.failures else 0)


main()
