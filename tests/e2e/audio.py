#!/usr/bin/env python3
"""Sound tests, run inside sandbox.sh: what the speaker stand-in receives is measured, not assumed.

  audio.py BOOMLET [baseline|identical|live|switch|outside|box|moving ...]
"""
import json, os, subprocess, sys, tempfile, time, warnings
import numpy as np
from scipy.io import wavfile
from scipy.signal import butter, correlate, sosfiltfilt
from outputs import BOX, PHONES, PODS, SPEAKER, choose, connect, disconnect, effect_of
warnings.filterwarnings("ignore")
HERE = os.path.dirname(os.path.abspath(__file__))
KERAS = os.path.join(HERE, "../../legacy/alat-uji/keras.py")
SR = 48000
BOOMLET = os.path.abspath(sys.argv[1])
EFFECT = os.environ["XDG_CONFIG_HOME"] + "/pipewire/filter-chain.conf.d/speaker-nendang.conf"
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


def write(name, x, right=None):
    path = os.path.join(TMP, name + ".wav")
    wavfile.write(path, SR, np.stack([x, x if right is None else right], 1).astype("f4"))
    return path


def db(v):
    return 20 * np.log10(max(float(v), 1e-9))


def tone(y, hz, seconds=(1.5, 3.5)):
    """Loudness of one tone, in dB."""
    part = y[int(SR * seconds[0]):int(SR * seconds[1])]
    return db(2 * abs((part * np.hanning(len(part)) * 2 * np.exp(-2j * np.pi * hz * np.arange(len(part)) / SR)).mean()))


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
    """Off means untouched, and headphones that are not set up never pass through an effect."""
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
    choose(PHONES)
    time.sleep(0.5)
    check("not set up | Headphones" in sh(BOOMLET, "status"), "with headphones the status says where the sound goes")
    before = open(EFFECT).read()
    sh(BOOMLET, "kick", "9", want=1)
    check(open(EFFECT).read() == before, "and a change is refused: it does not reach the speaker behind your back")
    _, gain = play_to(PHONES, "rec_phones")
    check(abs(gain) < 0.01, f"headphones: the sound is untouched ({gain:+.3f} dB)")
    # Back to the speaker in the middle of a song.
    rec, play = Recorder(SPEAKER, "rec_back"), subprocess.Popen(["pw-play", src])
    time.sleep(1.5)
    choose(SPEAKER)
    play.wait()
    y = rec.stop()[:, 0]
    on = np.flatnonzero(abs(y) > 0.001)
    check(len(on) > SR and "Headphones" not in sh(BOOMLET, "status"), "back on the speaker, the song goes on through the effect")


def outside():
    """Headphones and speakers: flat is untouched, bass and space do what they say, loud sound stays whole."""
    choose(PHONES)
    time.sleep(0.5)
    sh(BOOMLET, "setup")
    check("on | Headphones | Flat" in sh(BOOMLET, "status"), "headphones: set up, and flat to begin with")

    def play(left, right, name):
        src = write(name, left, right)
        rec = Recorder(PHONES, f"rec_{name}{len(os.listdir(TMP))}")
        sh("pw-play", src)
        return rec.stop()
    noise = np.random.default_rng(1).standard_normal((SR * 4, 2)) * 0.25
    noise[[0, -1]] = 0.5                                     # marks both ends
    loud = np.clip(noise * 3, -1, 1)

    def difference():
        y = play(loud[:, 0], loud[:, 1], "loud")
        a, b = align(loud[:, 0], y[:, 0])
        end = len(a) - SR // 20                              # the effect is 10 ms late, and the recording ends with the song
        return db(abs(a - b)[:end].max()) if end > SR * 3 else 0.0
    off, tries = steady(difference, lambda off: off < -100)
    check(off < -100, f"flat: full-scale noise comes out as it went in, the largest difference is {off:.0f} dB{tries}")

    def level(y, low, high):
        """Loudness of a range, in dB, for each side."""
        on = np.flatnonzero(abs(y).max(1) > 1e-4)[0]
        band = sosfiltfilt(butter(4, [low, high], "band", fs=SR, output="sos"), y[on + SR // 2:on + SR * 3], axis=0)
        return [db(np.sqrt((side ** 2).mean())) for side in band.T]
    quiet = noise * 0.3
    silence = np.zeros(len(quiet))
    plain = level(play(quiet[:, 0], quiet[:, 1], "plain"), 50, 100)
    sh(BOOMLET, "bass", "5")
    more = level(play(quiet[:, 0], quiet[:, 1], "bass"), 50, 100)[0] - plain[0]
    # 4 dB more deep bass, less the 1.2 dB everything is turned down to make room for it.
    check(1.5 < more < 3.5, f"bass 5 adds {more:.1f} dB below 100 Hz")
    sh(BOOMLET, "reset")

    # Only the left side plays. On headphones the right ear hears its bass a little later; on speakers it gets the
    # opposite, which is what makes the sound wider.
    sh(BOOMLET, "space", "6")
    y = play(quiet[:, 0], silence, "cross")
    low, high = level(y, 100, 400), level(y, 5000, 12000)
    check(6 < low[0] - low[1] < 14, f"headphones, space 6: the bass of one side reaches the other ear {low[0] - low[1]:.0f} dB quieter")
    check(high[0] - high[1] > 20, f"and the treble stays where it is ({high[0] - high[1]:.0f} dB apart)")
    same = [level(play(quiet[:, 0], quiet[:, 0], n), 60, 180)[0] for n in ("mid",)][0]
    sh(BOOMLET, "space", "0")
    off = same - level(play(quiet[:, 0], quiet[:, 0], "mid0"), 60, 180)[0]
    check(abs(off) < 1, f"a voice in the middle keeps its body ({off:+.1f} dB)")

    # A rumble too low to hear much of, alone and as loud as an explosion, with someone talking over it.
    t = np.arange(SR * 4) / SR
    talk, rumble = 0.05 * np.sin(2 * np.pi * 1000 * t), np.sin(2 * np.pi * 32 * t)

    def heard(x, name):
        y = play(x, x, name)[:, 0]
        return y[np.flatnonzero(abs(y) > 1e-4)[0]:]
    sh(BOOMLET, "preset", "music")
    octave = tone(heard(0.5 * rumble, "deep"), 64)
    check(octave < -50, f"Music: a 32 Hz note stays at its pitch ({octave:.0f} dB an octave up)")
    sh(BOOMLET, "preset", "film")
    alone, y = tone(heard(talk, "talk"), 1000), heard(talk + 0.9 * rumble, "scene")
    check(tone(y, 64) > -18, f"Film: a 32 Hz rumble is heard at 64 Hz as well ({tone(y, 64):.0f} dB)")
    check(abs(tone(y, 1000) - alone) < 2, f"Film: a voice over a rumble as loud as it gets keeps its level ({tone(y, 1000) - alone:+.1f} dB)")

    # Everything at the top, and a song as loud as they come: no sample may leave the range.
    for control in ("kick", "treble", "bass", "space"):
        sh(BOOMLET, control, "10")
    sh(BOOMLET, "band", "60", "12")
    y = play(loud[:, 0], loud[:, 1], "most")
    check(abs(y).max() <= 1, f"everything turned up: the loudest sample is {db(abs(y).max()):.1f} dB")

    # From flat, where sound goes around the filters, to other sounds and back. The song here is one low tone, so
    # whatever is bright is a click.
    src = write("tone", 0.3 * np.sin(2 * np.pi * 110 * np.arange(SR * 4) / SR))

    def click():
        sh(BOOMLET, "preset", "flat")
        rec, p = Recorder(PHONES, f"rec_tone{len(os.listdir(TMP))}"), subprocess.Popen(["pw-play", src])
        time.sleep(1)
        for step in (["band", "150", "3"], ["preset", "flat"], ["preset", "film"], ["preset", "music"], ["preset", "flat"]):
            sh(BOOMLET, *step)
            time.sleep(0.1)
        p.wait()
        y = rec.stop()[:, 0]
        on = np.flatnonzero(abs(y) > 1e-3)
        bright = sosfiltfilt(butter(4, 3000, "high", fs=SR, output="sos"), y)
        return db(abs(bright[on[0] + SR // 4:on[-1] - SR // 4]).max())
    peak, tries = steady(click, lambda peak: peak < -45)
    check(peak < -45, f"from flat to other sounds and back: the sharpest click is {peak:.0f} dB{tries}")


def box():
    """A speaker in a box: bass it cannot play is heard an octave up, and loud bass does not push a voice away."""
    connect(BOX, "Box")
    time.sleep(0.5)
    sh(BOOMLET, "setup")
    check("on | Box | Flat" in sh(BOOMLET, "status"), "a speaker: set up, and flat to begin with")
    t = np.arange(SR * 4) / SR

    def play(x, name):
        src = write(name, x)
        rec = Recorder(BOX, f"rec_{name}{len(os.listdir(TMP))}")
        sh("pw-play", src)
        y = rec.stop()[:, 0]
        return y[np.flatnonzero(abs(y) > 1e-4)[0]:]

    noise = np.clip(np.random.default_rng(1).standard_normal(SR * 4) * 0.75, -1, 1)

    def difference():
        a, b = align(noise, play(noise, "flat"))
        end = len(a) - SR // 20
        return db(abs(a - b)[:end].max()) if end > SR * 3 else 0.0
    off, tries = steady(difference, lambda off: off < -100)
    check(off < -100, f"flat: full-scale noise comes out as it went in, the largest difference is {off:.0f} dB{tries}")

    sh(BOOMLET, "preset", "music")
    deep = 0.5 * np.sin(2 * np.pi * 39 * t)
    y = play(deep, "deep")
    check(tone(y, 78) > -18 and tone(y, 78) > tone(y, 156) + 10, f"Music: a 39 Hz note is heard at 78 Hz ({tone(y, 78):.0f} dB), with little above it ({tone(y, 156):.0f} dB)")
    y = play(0.5 * np.sin(2 * np.pi * 110 * t), "high")
    check(tone(y, 220) < -40, f"a note it can play is left at its pitch ({tone(y, 220):.0f} dB an octave up)")

    # A voice alone, and the same voice under bass hits as loud as they come.
    voice = 0.15 * np.sin(2 * np.pi * 1000 * t)
    hits = 0.8 * np.sin(2 * np.pi * 52 * t) * np.exp(-5 * ((t * 2) % 1))
    alone, under = tone(play(voice, "voice"), 1000), tone(play(voice + hits, "under"), 1000)
    check(abs(alone - under) < 1.5, f"a voice under loud bass keeps its level ({under - alone:+.1f} dB)")

    # The same bass in a quiet and in a loud song.
    low = np.sin(2 * np.pi * 62 * t)
    quiet, loud = (tone(play(level * low, name), 62) - db(level) for name, level in (("soft", 0.05), ("full", 0.5)))
    check(1 < quiet - loud < 8, f"a quiet song gets {quiet - loud:.1f} dB more bass than a loud one")

    # A rumble lower than the box can play, with someone talking over it.
    sh(BOOMLET, "preset", "film")
    talk = 0.05 * np.sin(2 * np.pi * 1000 * t)
    alone, y = tone(play(talk, "talk"), 1000), play(talk + 0.5 * np.sin(2 * np.pi * 32 * t), "scene")
    check(tone(y, 64) > -18, f"Film: a 32 Hz rumble is heard at 64 Hz ({tone(y, 64):.0f} dB)")
    check(abs(tone(y, 1000) - alone) < 1, f"Film: a voice over that rumble keeps its level ({tone(y, 1000) - alone:+.1f} dB)")

    for control in ("kick", "treble", "bass", "space"):
        sh(BOOMLET, control, "10")
    sh(BOOMLET, "band", "60", "12")
    y = play(np.clip(noise + deep * 2, -1, 1), "most")
    check(abs(y).max() <= 1, f"everything turned up: the loudest sample is {db(abs(y).max()):.1f} dB")

    src = write("steady", 0.3 * np.sin(2 * np.pi * 110 * t))

    def click():
        sh(BOOMLET, "preset", "flat")
        rec, p = Recorder(BOX, f"rec_steady{len(os.listdir(TMP))}"), subprocess.Popen(["pw-play", src])
        time.sleep(1)
        for step in (["preset", "music"], ["bass", "2"], ["preset", "film"], ["preset", "flat"], ["preset", "music"]):
            sh(BOOMLET, *step)
            time.sleep(0.1)
        p.wait()
        y = rec.stop()[:, 0]
        on = np.flatnonzero(abs(y) > 1e-3)
        bright = sosfiltfilt(butter(4, 3000, "high", fs=SR, output="sos"), y)
        return db(abs(bright[on[0] + SR // 4:on[-1] - SR // 4]).max())
    peak, tries = steady(click, lambda peak: peak < -45)
    check(peak < -45, f"from one sound to another and back: the sharpest click is {peak:.0f} dB{tries}")


def moving():
    """Outputs that come and go in the middle of a song, each with its own sound."""
    subprocess.run([sys.executable, "-I", KERAS, "buat", os.path.join(TMP, "song.wav")], check=True)
    sh(BOOMLET, "preset", "film")
    laptop = open(EFFECT).read()
    player = subprocess.Popen(["sh", "-c", 'while [ -f "$0" ]; do pw-play "$0"; done', os.path.join(TMP, "song.wav")], start_new_session=True)

    def shaped_by():
        """Which effect the song goes through, read from the links."""
        lines, to = sh("pw-link", "-l").splitlines(), []
        for i, line in enumerate(lines):
            if line.strip() == "pw-play:output_FL":
                for link in lines[i + 1:]:
                    if "|->" not in link:
                        break
                    to.append(link.split("|->")[1].strip().split(":playback")[0])
        return to
    time.sleep(1)
    check(shaped_by() == ["speaker_nendang.input"], "on the laptop the song goes through the laptop's effect")
    for name, called, setup in ((PODS, "AirPods Pro", ["preset", "music"]), (BOX, 'Box \\"4\\"', ["bass", "3"])):
        plain = called.replace("\\", "")
        connect(name, called)
        time.sleep(1)
        check(shaped_by() == [name], f"{plain} connected: the song goes straight to it")
        sh(BOOMLET, "setup")
        sh(BOOMLET, *setup)
        time.sleep(1)
        check(len(shaped_by()) == 1 and shaped_by()[0].startswith("boomlet_"), f"{plain} set up: the song goes through an effect of its own")
    pods, box = effect_of("AirPods Pro"), effect_of('Box "4"')
    check(pods and box and pods["eq1L:Gain"] + pods.get("eq1Lb:Gain", 0) != 0 and 2.4 in (round(box["fullL:Gain"], 2), round(box["fullLb:Gain"], 2)), "both effects are loaded, each with its own settings")
    check("speakers" in "".join(l for l in sh("cat", *conf_files()).splitlines(True) if "setelan" in l), "a Bluetooth speaker is known as a speaker")
    choose(PODS)
    time.sleep(1)
    check("on | AirPods Pro | Music" in sh(BOOMLET, "status"), "back on the AirPods: their sound is as it was left")
    sh(BOOMLET, "off")
    sh(BOOMLET, "setup")
    check("off" in sh(BOOMLET, "status"), "an effect that is off stays off when the service starts again")
    sh(BOOMLET, "on")
    disconnect(PODS)
    choose(SPEAKER)
    time.sleep(1.5)
    check(shaped_by() == ["speaker_nendang.input"] and "Film" in sh(BOOMLET, "status"), "the AirPods are gone: the laptop plays with its own sound")
    connect(PODS, "AirPods Pro")
    time.sleep(1.5)
    check(shaped_by()[0].startswith("boomlet_"), "the AirPods are back: they go through their effect by themselves")
    sh(BOOMLET, "remove")
    time.sleep(0.5)
    check(shaped_by() == [PODS] and "not set up" in sh(BOOMLET, "status"), "removed: the song goes straight to them again")
    check(open(EFFECT).read() == laptop, "none of this touched the laptop's own file")
    os.killpg(player.pid, 15)
    player.wait()


def conf_files():
    folder = os.path.dirname(EFFECT)
    return [os.path.join(folder, f) for f in os.listdir(folder) if f.startswith("boomlet_")]


for name in sys.argv[2:] or ["baseline", "identical", "live", "switch", "outside", "box", "moving"]:
    globals()[name]()
sys.exit(1 if failures else 0)
