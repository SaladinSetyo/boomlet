#!/usr/bin/env python3
"""Pictures for the documentation, taken through the same controls window.py uses. See tools/screenshots.sh.

  screenshots.py BOOMLET FOLDER dark|light
"""
import subprocess
import sys
import time
import numpy as np
from scipy.io import wavfile
import window as w

style = sys.argv[3]
box = w.os.environ["BOOMLET_SANDBOX"]
here = w.os.path.dirname(w.os.path.abspath(__file__))
# The test song at its normal level, long enough for every picture.
subprocess.run([sys.executable, "-I", here + "/../../legacy/alat-uji/keras.py", "buat", box + "/all.wav"], check=True)
rate, song = wavfile.read(box + "/all.wav")
wavfile.write(box + "/song.wav", rate, np.concatenate([song[rate * 10:rate * 18] * 0.8] * 6))
subprocess.Popen(["pw-play", box + "/song.wav"])
app = subprocess.Popen([w.BOOMLET], stderr=subprocess.DEVNULL)


def shot(name, wait=1.2):
    time.sleep(wait)
    w.picture(f"{name}-{style}")


w.move(14, 760)                                             # where the pointer lights nothing up
w.until(lambda: "Shaping the laptop speaker" in w.texts(), 10)
shot("music", 2.5)
if style == "dark":
    w.press("Film")
    shot("film")
    w.press("Podcast")
    shot("podcast")
    w.press("Music")
    w.outputs.connect_with_codecs(w.outputs.PODS, "AirPods Pro", ["SBC-XQ", "SBC"])
    subprocess.run([w.BOOMLET, "volume", "62"])
    w.until(lambda: w.find("Set Up"), 6)
    w.press("Set Up")
    w.until(lambda: "AirPods Pro plays as it is" in w.texts(), 8)
    w.press("Film")
    shot("headphones", 1.5)
    w.press("Output: AirPods Pro")
    shot("output", 0.8)
    w.key("Escape")
    time.sleep(0.4)
    w.outputs.disconnect(w.outputs.PODS)
    w.output("Speaker")
    w.until(lambda: w.find("Output: Laptop Speaker"), 6)
    w.press("Film")
    time.sleep(2)
    for band, gain in (("60", "4"), ("150", "8.5"), ("1000", "-2.5"), ("2400", "3")):
        subprocess.run([w.BOOMLET, "band", band, gain], capture_output=True)
    w.until(lambda: "Your own sound, not saved as a preset yet" in w.texts())
    w.press("Save as Preset")
    w.until(lambda: w.find("Cancel"))
    time.sleep(0.4)
    w.write("Late Night")
    shot("save", 0.8)
    w.key("Return")
    time.sleep(5.5)                                         # until the message at the bottom is gone
    w.press("Late Night")
    shot("presets", 0.8)
    w.key("Escape")
    time.sleep(0.5)
    w.press("Main Menu")
    time.sleep(0.4)
    w.key("Return")
    shot("about", 1.2)
app.terminate()
app.wait()
