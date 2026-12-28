#!/usr/bin/env python3
"""Sound tests, run inside sandbox.sh: what the speaker stand-in receives is measured, not assumed.

  audio.py BOOMLET [baseline|identical|live|switch ...]
"""
import json, os, subprocess, sys, tempfile, time, warnings
import numpy as np
from scipy.io import wavfile
from scipy.signal import butter, correlate, sosfiltfilt
warnings.filterwarnings("ignore")
HERE = os.path.dirname(os.path.abspath(__file__))
KERAS = os.path.join(HERE, "../../legacy/alat-uji/keras.py")
CARD = "alsa_output.pci-0000_00_1f.3-platform-sof_sdw.HiFi__"
SPEAKER, PHONES, SR = CARD + "Speaker__sink", CARD + "Headphones__sink", 48000
BOOMLET = os.path.abspath(sys.argv[1])
TMP = tempfile.mkdtemp(dir=os.environ["BOOMLET_SANDBOX"])
failures = []


def check(ok, text):
    print(("ok    " if ok else "FAIL  ") + text, flush=True)
    if not ok:
        failures.append(text)


def sh(*args, want=0):
    p = subprocess.run(args, capture_output=True, text=True)
    if want is not None and p.returncode != want:
        check(False, f"{' '.join(args)[:80]} ended with {p.returncode}: {p.stderr.strip()[:200]}")
    return p.stdout


def steady(measure, good):
    """Measures up to three times, until the value is good. A real difference in the sound is there every time. A block
    that a virtual machine lost while recording is not, and it looks just as bad."""
    for attempt in range(1, 4):
        value = measure()
        if good(value):
            break
    return value, "" if attempt == 1 else f" (attempt {attempt})"


class Recorder:
    """Records an output's monitor through a link made by hand, so the effect is not bypassed or doubled."""
    def __init__(self, sink, name):
        self.path = os.path.join(TMP, name + ".wav")
        self.p = subprocess.Popen(["pw-record", "--target", "0", "-P", "{ node.name = %s }" % name, "--rate", str(SR), "--channels", "2",
                                   "--format", "f32", self.path])
        for side in ("FL", "FR"):
            for _ in range(50):
                if subprocess.run(["pw-link", f"{sink}:monitor_{side}", f"{name}:input_{side}"], capture_output=True).returncode == 0:
                    break
                time.sleep(0.1)

    def stop(self):
        time.sleep(0.4)
        self.p.send_signal(2)
        self.p.wait()
        return wavfile.read(self.path)[1].astype(float)


def write(name, x):
    path = os.path.join(TMP, name + ".wav")
    wavfile.write(path, SR, np.stack([x, x], 1).astype("f4"))
    return path


def db(v):
    return 20 * np.log10(max(float(v), 1e-9))


def baseline():
    """Music sounds as it did when it was approved: the table in docs/sound-engine.md, within 0.5 dB."""
    want = {"pelan": (-20.2, -0.4), "normal": (-13.7, -0.3), "sangat padat": (-10.6, -0.3)}
    sh(BOOMLET, "reset")
    src = os.path.join(TMP, "keras.wav")
    sh(sys.executable, "-I", KERAS, "buat", src)
    rec = Recorder(SPEAKER, "rec_baseline")
    time.sleep(float(os.environ.get("SLOW", 0)))             # a slow computer, to test this test
    sh("pw-play", src)
    y = rec.stop()
    # keras.py finds the song only when it starts within three seconds of the recording, and a slow computer takes
    # longer. So the recording is cut to start one and a half seconds before the first sound.
    lead, first = SR * 3 // 2, int(np.flatnonzero(abs(y[:, 0]) > 1e-3)[0])
    y = np.concatenate([np.zeros((max(0, lead - first), 2)), y[max(0, first - lead):]])
    wavfile.write(rec.path, SR, y.astype("f4"))
    for line in sh(sys.executable, "-I", KERAS, "ukur", src, rec.path).splitlines():
        name = line[:13].strip()
        out = line.split("keluar rms")[1].split()
        rms, peak = float(out[0]), float(out[2])
        off = max(abs(rms - want[name][0]), abs(peak - want[name][1]))
        check(off <= 0.5, f"Music, {name}: {rms} dB rms, {peak} dB peak, {off:.1f} dB from the approved sound")


def song():
    """Four seconds of the test song: kick, bass, pad and hi-hat."""
    path = os.path.join(TMP, "song.wav")
    sh(sys.executable, "-I", KERAS, "buat", path)
    return wavfile.read(path)[1][SR * 10:SR * 16, 0].astype(float) * 0.5


def align(a, b):
    """The same stretch of two recordings of the same sound."""
    start = np.flatnonzero(abs(a) > 1e-3)[0] + SR // 2
    c = correlate(b, a[start:start + SR], "valid", method="fft")
    d = int(np.argmax(c))
    n = min(len(a) - start, len(b) - d, int(SR * 4.8))
    return a[start:start + n], b[d:d + n]


def identical():
    """At rest the two-path chain gives the very samples of the original one, whichever path is heard."""
    folder = os.path.join(TMP, "legacy")
    os.makedirs(folder + "/pipewire/filter-chain.conf.d")
    level = {"kick": 7, "treble": 4, "bass": 5, "eq": True}
    sh(sys.executable, "-I", "-B", os.path.join(HERE, "../../legacy/speaker-bass"), "--uji",
       folder + "/pipewire/filter-chain.conf.d/legacy.conf", PHONES, json.dumps(level))
    old = subprocess.Popen(["pipewire", "-c", "filter-chain.conf"], env={**os.environ, "XDG_CONFIG_HOME": folder},
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    src = write("song_a", song())
    time.sleep(1.5)

    def through(sink, name):
        rec = Recorder(sink, name)
        sh("pw-play", "--target", sink, src)
        return rec.stop()[:, 0]
    for name, steps in (("first path", [["reset"]]), ("second path", [["preset", "flat"], ["reset"], ["band", "60", "1"], ["reset"]])):
        for step in steps:
            sh(BOOMLET, *step)

        def difference():
            a, b = align(through(PHONES, "rec_original"), through(SPEAKER, "rec_" + name[:3]))
            return db(abs(a - b).max()) if len(a) > SR * 3 else 0.0
        off, tries = steady(difference, lambda off: off < -100)
        check(off < -100, f"{name}: the largest difference from the original chain is {off:.0f} dB{tries}")
    old.terminate()
    old.wait()


def live():
    """Moving a control while a song plays: no gap, and nothing sharper than the change itself."""
    x = song()
    src = write("song_l", x)

    def play(steps, pause):
        sh(BOOMLET, "reset")
        rec, p = Recorder(SPEAKER, f"rec_live{len(os.listdir(TMP))}"), subprocess.Popen(["pw-play", src])
        time.sleep(1.2)
        for step in steps:
            sh(BOOMLET, *step)
            time.sleep(pause)
        p.wait()
        return rec.stop()[:, 0]
    # A click is short and bright. Moving the 150 Hz band by 0.1 dB should add nothing above 3 kHz, so what shows up
    # there is the click. (Without the second path it is -6 dB.)
    drag = [["band", "150", str(9.72 - 0.1 * ((i + 1) % 2))] for i in range(10)]
    bright = butter(4, 3000, "high", fs=SR, output="sos")
    for name, steps, pause, limit in (("dragging the 150 Hz band", drag, 0.05, -45), ("kick from 7 to 6 and back", [["kick", "6"], ["kick", "7"]] * 4, 0.2, -30)):
        def click():
            a, b = align(play([], 0), play(steps, pause))
            return db(abs(sosfiltfilt(bright, b - a)).max()) if len(a) > SR * 3 else 0.0
        peak, tries = steady(click, lambda peak: peak < limit)
        check(peak < limit, f"{name}: the sharpest click is {peak:.0f} dB{tries}")

    def quietest():
        y = play([["preset", p] for p in ("film", "podcast", "flat", "music")], 0.3)
        y = y[np.flatnonzero(abs(y) > 1e-3)[0]:][:int(SR * 5)]
        return db(min(np.sqrt((m ** 2).mean()) for m in y[:len(y) // 4800 * 4800].reshape(-1, 4800)))
    level, tries = steady(quietest, lambda level: level > -45)
    check(level > -45, f"changing presets never silences the song: the quietest 0.1 s is {level:.0f} dB{tries}")


def switch():
    """Off means untouched, and headphones never pass through the effect."""
    t = np.arange(SR * 4) / SR
    x = 0.1 * np.sin(2 * np.pi * 150 * t)
    src = write("low", x)

    def play_to(sink, name):
        rec = Recorder(sink, name)
        sh("pw-play", src)
        y = rec.stop()[:, 0]
        on = np.flatnonzero(abs(y) > 0.001)
        if not len(on):
            return None, 0.0
        y = y[on[0]:]
        return y, db(np.sqrt((y[SR:3 * SR] ** 2).mean()) / np.sqrt((x[SR:3 * SR] ** 2).mean()))
    sh(BOOMLET, "reset")
    _, gain = play_to(SPEAKER, "rec_on")
    check(abs(gain) > 1, f"on: 150 Hz changes by {gain:+.1f} dB")
    check("off" in sh(BOOMLET, "off"), "the command says the effect is off")
    y, gain = play_to(SPEAKER, "rec_off")
    # y starts at the first sample that is not zero, which is the second sample of the sine.
    first = int(np.flatnonzero(abs(x) > 0.001)[0])
    check(abs(y[:2 * SR] - x[first:first + 2 * SR]).max() < 1e-6, f"off: the sound is untouched ({gain:+.3f} dB)")
    sh(BOOMLET, "on")
    ids = {(o.get("info") or {}).get("props", {}).get("node.name"): o["id"] for o in json.loads(sh("pw-dump")) if o.get("info")}
    sh("wpctl", "set-default", str(ids[PHONES]))
    time.sleep(0.5)
    check("Headphones" in sh(BOOMLET, "status"), "with headphones the status says where the sound goes")
    _, gain = play_to(PHONES, "rec_phones")
    check(abs(gain) < 0.01, f"headphones: the sound is untouched ({gain:+.3f} dB)")
    # Back to the speaker in the middle of a song.
    rec, play = Recorder(SPEAKER, "rec_back"), subprocess.Popen(["pw-play", src])
    time.sleep(1.5)
    sh("wpctl", "set-default", str(ids[SPEAKER]))
    play.wait()
    y = rec.stop()[:, 0]
    on = np.flatnonzero(abs(y) > 0.001)
    check(len(on) > SR and "Headphones" not in sh(BOOMLET, "status"), "back on the speaker, the song goes on through the effect")


for name in sys.argv[2:] or ["baseline", "identical", "live", "switch"]:
    globals()[name]()
sys.exit(1 if failures else 0)
