#!/usr/bin/env python3
"""Uses the window as a person does, inside sandbox.sh: real pointer and keys on a virtual screen, and after each step
the settings file and PipeWire itself are asked whether it worked.

  window.py BOOMLET PICTURES [language]
"""
import ctypes, json, os, re, subprocess, sys, time
import gi
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi
BOOMLET, PICTURES = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
CONFIG = os.environ["XDG_CONFIG_HOME"]
EFFECT = CONFIG + "/pipewire/filter-chain.conf.d/speaker-nendang.conf"
PRESETS = CONFIG + "/boomlet/presets.json"
CARD = "alsa_output.pci-0000_00_1f.3-platform-sof_sdw.HiFi__"
failures = []
os.makedirs(PICTURES, exist_ok=True)


def check(ok, text):
    print(("ok    " if ok else "FAIL  ") + text, flush=True)
    if not ok:
        failures.append(text)
        picture("fail-%d" % len(failures))


def until(test, seconds=4):
    end = time.time() + seconds
    while time.time() < end:
        value = test()
        if value:
            return value
        time.sleep(0.05)
    return test()


# ----- pointer and keys -----
X, T = ctypes.CDLL("libX11.so.6"), ctypes.CDLL("libXtst.so.6")
X.XOpenDisplay.restype = ctypes.c_void_p
for f in (X.XFlush, X.XKeysymToKeycode, X.XCloseDisplay):
    f.argtypes = [ctypes.c_void_p] + ([ctypes.c_ulong] if f is X.XKeysymToKeycode else [])
T.XTestFakeMotionEvent.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_ulong]
T.XTestFakeButtonEvent.argtypes = T.XTestFakeKeyEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_int, ctypes.c_ulong]
screen = X.XOpenDisplay(None)
KEYS = {"Return": 0xff0d, "Tab": 0xff09, "Up": 0xff52, "Down": 0xff54, "Right": 0xff53, "Left": 0xff51, "Escape": 0xff1b, "Control": 0xffe3, "Shift": 0xffe1}


def move(x, y):
    T.XTestFakeMotionEvent(screen, -1, int(x), int(y), 0)
    X.XFlush(screen)
    time.sleep(0.02)


def button(down):
    T.XTestFakeButtonEvent(screen, 1, int(down), 0)
    X.XFlush(screen)
    time.sleep(0.04)


def drag(x, y, x2, y2, steps=20):
    move(x, y)
    button(True)
    for i in range(1, steps + 1):
        move(x + (x2 - x) * i / steps, y + (y2 - y) * i / steps)
    button(False)


def key(*names):
    codes = [X.XKeysymToKeycode(screen, KEYS.get(n) or ord(n)) for n in names]
    for code in codes:
        T.XTestFakeKeyEvent(screen, code, 1, 0)
    for code in reversed(codes):
        T.XTestFakeKeyEvent(screen, code, 0, 0)
    X.XFlush(screen)
    time.sleep(0.05)


def write(text):
    for c in text:
        key(*(["Shift"] if c.isupper() else []), c.lower())


def picture(name):
    subprocess.run(["import", "-window", "root", f"{PICTURES}/{name}.png"], stderr=subprocess.DEVNULL)


# ----- what the window tells a screen reader -----
def app():
    desktop = Atspi.get_desktop(0)
    for i in range(desktop.get_child_count()):
        child = desktop.get_child_at_index(i)
        if child and (child.get_name() or "").lower() == "boomlet":
            return child


def everything(node=None, depth=0):
    node = node or app()
    if node is None or depth > 40:
        return
    yield node
    for i in range(node.get_child_count()):
        child = node.get_child_at_index(i)
        if child:
            yield from everything(child, depth + 1)


def find(name, role=None, visible=True):
    for node in everything():
        try:
            if (node.get_name() or "") == name and (role is None or node.get_role_name() == role):
                if not visible or node.get_state_set().contains(Atspi.StateType.SHOWING):
                    return node
        except Exception:
            continue


def centre(node):
    box = node.get_extents(Atspi.CoordType.WINDOW)
    return box.x + box.width / 2, box.y + box.height / 2


def press(name, kind=("button", "radio button", "toggle button", "switch")):
    """Presses a control the way a screen reader does. (GTK reports positions without the padding around a control, too
    far off for the pointer to hit small ones; the bands are large enough to drag.)"""
    def control():
        for node in everything():
            text = node.get_name() or ""
            named = text == name or (node.get_role_name() == "radio button" and text.startswith(name + " "))
            states = node.get_state_set()
            if named and node.get_role_name() in kind and states.contains(Atspi.StateType.SHOWING) and states.contains(Atspi.StateType.FOCUSABLE):
                return node
    node = until(control)
    if not node:
        check(False, f"there is a control called {name}")
        return
    node.get_action_iface().do_action(0)
    time.sleep(0.2)


def focus(name, role="slider"):
    """Tabs to a control, as someone without a pointer would."""
    for _ in range(40):
        if any(n.get_state_set().contains(Atspi.StateType.FOCUSED) and n.get_name() == name and role in (None, n.get_role_name()) for n in everything()):
            return
        key("Tab")
    check(False, f"Tab reaches {name}")


def texts():
    return [n.get_name() for n in everything() if n.get_state_set().contains(Atspi.StateType.SHOWING) and n.get_name()]


def written():
    """What stands in text boxes, which do not carry their text as a name."""
    boxes = [n.get_text_iface() for n in everything() if n.get_text_iface() and n.get_state_set().contains(Atspi.StateType.SHOWING)]
    return [Atspi.Text.get_text(b, 0, Atspi.Text.get_character_count(b)) for b in boxes]


# ----- the truth: the file and PipeWire -----
def saved():
    line = re.search(r"^# setelan: (.*)$", open(EFFECT).read(), re.M)
    return json.loads(line.group(1))


def effect():
    """The controls of the running effect, and whether it is switched off."""
    controls, off, node = {}, False, None
    dump = json.loads(subprocess.run(["pw-dump"], capture_output=True, text=True).stdout)
    for o in dump:
        info = o.get("info") or {}
        if (info.get("props") or {}).get("node.name") == "speaker_nendang.input":
            node = o["id"]
            for group in info["params"].get("Props", []):
                p = group.get("params") or []
                controls.update(zip(p[::2], p[1::2]))
    for o in dump:
        if (o.get("props") or {}).get("metadata.name") == "filters":
            off = any(m["subject"] == node and m["key"] == "filter.smart.disabled" and str(m["value"]).lower() == "true" for m in o["metadata"])
    return controls, off


def heard(band):
    c, _ = effect()
    return round(c[f"eq{band}L" + (":Gain" if c["swapL:Gain 1"] > 0.5 else "b:Gain")], 2)


def output(name):
    dump = json.loads(subprocess.run(["pw-dump"], capture_output=True, text=True).stdout)
    node = next(o["id"] for o in dump if ((o.get("info") or {}).get("props") or {}).get("node.name") == f"{CARD}{name}__sink")
    subprocess.run(["wpctl", "set-default", str(node)], check=True)


def main():
    log = open(os.environ["BOOMLET_SANDBOX"] + "/window.log", "w+")
    window = subprocess.Popen([BOOMLET], stdout=log, stderr=log)
    check(until(lambda: find("Equalizer"), 10), "the window opens and names its parts for screen readers")
    check(until(lambda: "Shaping the laptop speaker" in texts()), "it says it is shaping the speaker")
    time.sleep(0.5)
    picture("1-music")

    press("Film")
    check(until(lambda: saved().get("bands", [0, 0])[1] == 7.5 and heard(2) == 7.5), "Film: saved, and playing in PipeWire")
    press("Podcast")
    check(until(lambda: saved()["kick"] == 1 and heard(2) == 6), "Podcast: saved, and playing in PipeWire")
    picture("2-podcast")
    press("Music")
    check(until(lambda: saved() == {"kick": 7, "treble": 4, "bass": 5, "eq": True} and heard(2) == 9.72), "Music: back to the original sound")

    band = find("Body, 150 Hz", "slider")
    x, y = centre(band)
    top = band.get_extents(Atspi.CoordType.WINDOW).y
    tall = band.get_extents(Atspi.CoordType.WINDOW).height
    at = lambda db: top + 16 + (tall - 32) * (12 - db) / 24
    drag(x, at(9.72), x, at(3))
    check(until(lambda: abs(saved().get("bands", [0, 0])[1] - 3) < 0.35 and abs(heard(2) - 3) < 0.35), f"dragging Body to 3 dB: saved as {saved().get('bands', [0, 0])[1]} dB and heard")
    check(until(lambda: "Your own sound, not saved as a preset yet" in texts()), "it says the sound is not saved as a preset")
    now = saved()["bands"][1]
    key("Up")
    check(until(lambda: round(saved()["bands"][1] - now, 2) == 0.5), "the arrow key moves the same band by 0.5 dB")
    picture("3-dragged")

    focus("Kick")
    for _ in range(4):
        key("Left")
    check(until(lambda: saved()["kick"] == 3 and abs(effect()[0]["kickgain:Max"] - 1.24) < 1e-3), "Kick from 7 to 3: saved and heard")

    mine = saved()
    press("Save as Preset")
    until(lambda: find("Cancel"))
    write("music")
    check(until(lambda: "That name belongs to a built-in preset." in texts()), "a built-in name cannot be taken")
    for _ in range(5):
        T.XTestFakeKeyEvent(screen, X.XKeysymToKeycode(screen, 0xff08), 1, 0)
        T.XTestFakeKeyEvent(screen, X.XKeysymToKeycode(screen, 0xff08), 0, 0)
    write("Late Night")
    time.sleep(0.3)
    picture("4-save")
    key("Return")
    check(until(lambda: os.path.exists(PRESETS) and [p["name"] for p in json.load(open(PRESETS))["presets"]] == ["Late Night"]), "the preset is saved under its name")
    time.sleep(0.4)
    press("Late Night")                                     # the button now carries the name of what plays
    check(until(lambda: find("Flat")), "the list shows Flat and the saved preset")
    time.sleep(0.4)
    picture("5-presets")
    press("Flat")
    check(until(lambda: saved()["bands"] == [0] * 6 and heard(2) == 0), "Flat: every band at 0")
    time.sleep(0.4)
    press("Flat")
    time.sleep(0.4)
    press("Late Night")
    check(until(lambda: saved() == mine), "the saved preset brings back exactly what was saved")
    time.sleep(0.4)
    press("Late Night")
    time.sleep(0.4)
    press("Delete Late Night")
    check(until(lambda: json.load(open(PRESETS))["presets"] == []), "deleting removes it")
    press("Undo")
    check(until(lambda: len(json.load(open(PRESETS))["presets"]) == 1), "Undo brings it back")

    press("Effect")
    check(until(lambda: effect()[1]), "the switch turns the effect off in PipeWire")
    check(until(lambda: "Off: this is the original sound" in texts()), "it says this is the original sound")
    time.sleep(0.3)
    picture("6-off")
    press("Effect")
    check(until(lambda: not effect()[1]), "and on again")
    # The window looks at PipeWire every two seconds. A look in the middle of the switch's slide used to lose the click,
    # so these clicks come right when the next look is due.
    lost = 0
    for i in range(8):
        time.sleep(1.4 + 0.04 * i)
        wanted = not effect()[1]
        press("Effect")
        lost += not until(lambda: effect()[1] == wanted, 1.2)
    check(lost == 0, f"8 clicks on the switch while the window looks at PipeWire: {lost} lost")

    output("Headphones")
    check(until(lambda: any(t.startswith("Sound goes to Headphones") for t in texts()), 6), "with headphones it says it is paused")
    time.sleep(0.5)
    picture("7-headphones")
    output("Speaker")
    check(until(lambda: not any(t.startswith("Sound goes to") for t in texts()), 6), "back on the speaker the message goes away")

    press("Reset to Music")
    check(until(lambda: saved() == {"kick": 7, "treble": 4, "bass": 5, "eq": True}), "Reset to Music restores everything")
    time.sleep(2)
    subprocess.run([BOOMLET, "preset", "podcast"], capture_output=True)
    level = lambda: find("Kick", "slider").get_value_iface() and Atspi.Value.get_current_value(find("Kick", "slider"))
    check(until(lambda: level() == 1), "a change in the terminal shows up in the window")
    press("Music")
    time.sleep(0.6)
    subprocess.run([BOOMLET, "kick", "9"], capture_output=True)
    check(until(lambda: level() == 9), "also right after a change in the window")

    os.kill(int(open(os.environ["BOOMLET_SANDBOX"] + "/effect.pid").read()), 15)
    check(until(lambda: find("Start Effect"), 6), "when the effect stops, the window says so and offers to start it")
    picture("8-stopped")

    press("Main Menu")
    time.sleep(0.4)
    key("Return")                                            # the first entry is chosen already
    check(until(lambda: find("What’s New") and find("Details")), "About has a page on what is new and one with details")
    time.sleep(0.6)
    picture("15-about")
    for page, text in (("Details", "Boomlet shapes everything"), ("What’s New", "Version ")):
        focus(page, None)
        key("Return")
        check(until(lambda: any(text in t for t in texts() + written())), f"the page {page} opens")
        time.sleep(0.6)
        picture("16-about-" + page.split()[0].lower().strip("’s"))
        key("Escape")
        time.sleep(0.6)
    key("Escape")
    time.sleep(0.5)

    key("Control", "q")
    try:
        code = window.wait(5)
    except subprocess.TimeoutExpired:
        code = None
        window.kill()
    check(code == 0, f"Ctrl+Q closes it cleanly ({code})")
    log.seek(0)
    bad = [l for l in log.read().splitlines() if re.search(r"CRITICAL|WARNING \*\*|panicked", l) and "DRI3" not in l and "gdk_frame_timings" not in l]
    check(not bad, "no warnings from GTK" + "".join("\n      " + l for l in bad[:8]))
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()
