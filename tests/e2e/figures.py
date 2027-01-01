#!/usr/bin/env python3
"""The figure in the README: what a speaker gets, recorded inside sandbox.sh and drawn. See tools/figures.sh.

  figures.py BOOMLET FOLDER
"""
import os
import subprocess
import sys
import time
import warnings
import numpy as np
import matplotlib
matplotlib.use("svg")
import matplotlib.pyplot as plt
from scipy.io import wavfile
from scipy.signal import butter, correlate, sosfiltfilt
from outputs import BOX, connect

warnings.filterwarnings("ignore", category=wavfile.WavFileWarning)
BOOMLET, FOLDER, SR, TMP = os.path.abspath(sys.argv[1]), sys.argv[2], 48000, os.environ["BOOMLET_SANDBOX"]
BEAT = 60 / 98


def through(x):
    """What comes out at the speaker, in step with what went in."""
    wavfile.write(TMP + "/in.wav", SR, np.stack([x, x], 1).astype("f4"))
    rec = subprocess.Popen(["pw-record", "--target", "0", "-P", "{ node.name = figure }", "--rate", str(SR), "--channels", "2", "--format", "f32", TMP + "/out.wav"])
    for side in ("FL", "FR"):
        for _ in range(50):
            if subprocess.run(["pw-link", f"{BOX}:monitor_{side}", f"figure:input_{side}"], capture_output=True).returncode == 0:
                break
            time.sleep(0.1)
    subprocess.run(["pw-play", TMP + "/in.wav"], check=True)
    time.sleep(0.4)
    rec.send_signal(2)
    rec.wait()
    y = wavfile.read(TMP + "/out.wav")[1].astype(float)[:, 0]
    start = int(np.argmax(correlate(y[:SR * 4], x[:SR], "valid", method="fft")))
    return np.pad(y, (0, SR))[start:start + len(x)]


def song(notes, note, level):
    """A bass line with a kick on each of its notes, and noise in the place of everything else, as dense as records are."""
    t, rng = np.arange(int(SR * notes * 2 * BEAT)) / SR, np.random.default_rng(3)
    since = t % (2 * BEAT)
    bass = np.tanh(1.3 * np.sin(2 * np.pi * note * since)) * np.exp(-0.9 * since)
    kick = np.sin(2 * np.pi * (58 * since + 1.6 * (1 - np.exp(-since * 60)))) * np.exp(-since * 22)
    rest = sosfiltfilt(butter(2, [250, 5000], "band", fs=SR, output="sos"), rng.standard_normal(len(t)))
    x = 0.6 * bass + 0.5 * kick + 0.35 * rest
    for _ in range(12):
        x *= (level / x.std()) ** 0.5
        x /= (1 + abs(x) ** 8) ** (1 / 8)
    return x


def db(x):
    return 20 * np.log10(np.maximum(x, 1e-6))


def loudness(x, low, high, smooth):
    """The level of a range over time."""
    part = sosfiltfilt(butter(3, [low, high], "band", fs=SR, output="sos"), x)
    return np.sqrt(np.maximum(sosfiltfilt(butter(2, smooth, "low", fs=SR, output="sos"), part ** 2), 1e-12))


def measure():
    connect(BOX, "Box")
    time.sleep(0.5)
    for words in (["setup"], ["preset", "music"]):
        subprocess.run([BOOMLET, *words], capture_output=True, check=True)
        time.sleep(0.5)
    low = 0.5 * np.sin(2 * np.pi * 39 * np.arange(SR * 4) / SR)
    dense = song(5, 55, 0.4)
    change = song(12, 62, 0.4) * np.repeat([0.12, 1], int(SR * 12 * BEAT))[:int(SR * 24 * BEAT)]
    return [(x, through(x)) for x in (low, dense, change)]


def draw(data, style):
    dark = style == "dark"
    ink, soft, line = ("#e6edf3", "#9198a1", "#30363d") if dark else ("#1f2328", "#59636e", "#d1d9e0")
    ours, theirs = ("#5e98d4", "#7d858d") if dark else ("#2f5f8f", "#8a8f94")
    plt.rcParams.update({"svg.fonttype": "path", "font.family": "Adwaita Sans", "font.size": 10.5, "text.color": ink, "axes.edgecolor": line,
                         "axes.labelcolor": soft, "xtick.color": soft, "ytick.color": soft, "svg.hashsalt": "boomlet"})
    figure, panels = plt.subplots(1, 3, figsize=(10.4, 3.7), gridspec_kw={"wspace": 0.24, "left": 0.05, "right": 0.985, "top": 0.72, "bottom": 0.11})
    both = [(theirs, 1.6), (ours, 2)]
    (note, dense, quiet) = data

    # A short window, so that a tone is a hill and not a needle.
    window, hz = np.hanning(SR // 5), np.arange(121)
    spectrum = [db(4 * abs(np.fft.rfft(x[SR * 2:SR * 2 + SR // 5] * window, SR))[hz] / (SR // 5)) for x in note]
    panels[0].fill_between(hz, spectrum[0], -60, color=theirs, alpha=0.25, lw=0)
    for level, (color, width) in zip(spectrum, both):
        panels[0].plot(hz, level, color=color, lw=width, solid_joinstyle="round")
    panels[0].set(xlim=(20, 110), ylim=(-34, 4), xticks=[39, 78], xticklabels=["39 Hz", "78 Hz"], yticks=[-30, -20, -10, 0])
    panels[0].annotate("one octave up", (78, spectrum[1][78]), (0, 13), textcoords="offset points", ha="center", color=ink)

    # Two notes, each with its kick. Both lines are at 0 while the note is held, so what stands out is the kick.
    first, held = int(SR * 4 * BEAT), slice(int(SR * 0.25), int(SR * 0.6))
    for x, (color, width) in zip(dense, both):
        level = db(loudness(x, 45, 200, 14))[first - SR // 20:first + int(SR * 4 * BEAT)]
        level -= level[SR // 20:][held].mean()
        panels[1].plot(((np.arange(len(level)) - SR // 20) / SR)[::200], level[::200], color=color, lw=width)
    panels[1].set(xlim=(-0.05, 4 * BEAT - 0.06), ylim=(-6, 9), xticks=[0, 1, 2], xticklabels=["0 s", "1 s", "2 s"], yticks=[-5, 0, 5])

    def each_note(x):
        part = sosfiltfilt(butter(3, [50, 75], "band", fs=SR, output="sos"), x)
        return np.array([(note ** 2).mean() for note in np.array_split(part, 12)])
    gain = 10 * np.log10(each_note(quiet[1]) / each_note(quiet[0]))
    panels[2].plot(np.arange(1, 12), gain[1:], color=ours, lw=2, marker="o", ms=7, mec="#0d1117" if dark else "#ffffff", mew=1.5)
    panels[2].set(xlim=(0.5, 11.5), ylim=(-2, 7), xticks=[], yticks=[0, 3, 6])
    panels[2].axvline(5.5, color=soft, lw=1.5, dashes=(4, 3))
    panels[2].text(3, -2.95, "quiet part", ha="center", color=soft)
    panels[2].text(8.5, -2.95, "loud part", ha="center", color=soft)

    for panel, title, below in zip(panels, ("A note too low for the box moves up", "The kick stands out from the bass", "A quiet song gets more bass"),
                                   ("Level of each frequency, dB", "Bass compared with the held note, dB", "Bass added to each note, dB")):
        panel.set_title(title, loc="left", fontsize=12, fontweight="bold", color=ink, pad=24)
        panel.text(0, 1.045, below, transform=panel.transAxes, color=soft)
        panel.set_facecolor("none")
        panel.grid(axis="y", color=line, lw=1)
        panel.set_axisbelow(True)
        panel.tick_params(length=0, pad=6)
        for side in ("top", "right", "left"):
            panel.spines[side].set_visible(False)
    keys = [plt.Line2D([], [], color=color, lw=width, label=name) for (color, width), name in zip(both, ("Original", "Boomlet"))]
    figure.legend(handles=keys, loc="upper left", bbox_to_anchor=(0.037, 1.0), ncols=2, frameon=False, handlelength=1.4, columnspacing=1.6)
    figure.savefig(f"{FOLDER}/listens-{style}.svg", transparent=True, metadata={"Date": None})
    figure.savefig(f"{TMP}/{style}.png", dpi=110, facecolor="#0d1117" if dark else "#ffffff")
    if os.environ.get("LOOK"):
        subprocess.run(["cp", f"{TMP}/{style}.png", os.environ["LOOK"]])


measured = measure()
if os.environ.get("LOOK"):
    np.savez(os.environ["LOOK"] + "/figure.npz", *[a for pair in measured for a in pair])
for style in ("light", "dark"):
    draw(measured, style)
