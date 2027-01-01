# Testing

| Command | What it proves |
|---|---|
| `make check` | Settings, presets, the graph and the wave behave. The Rust engine writes the same bytes as the Python one for all 2,662 combinations of kick, treble, bass and equalizer on or off |
| `make lint` | Formatting, clippy without warnings, and every text translated |
| `make e2e` | The built program works, by sound and by window |
| `tools/ci/install-test.sh` | The package installs with `apt` on a clean system, passes `make e2e` as a normal user, and leaves nothing behind when removed. Run it in a container |

## A PipeWire of its own

`tests/e2e/sandbox.sh` starts PipeWire, WirePlumber and a session bus in a temporary folder, with stand-ins that carry the names of the laptop's speaker and headphones. Bluetooth stand-ins (`outputs.py`) come and go during a test. The effect, the routing and the window are the real ones. Nothing reaches the real speaker or the real settings, so the tests are safe to run while music plays.

- **`audio.py`** records what the stand-in speaker receives. It checks the approved sound within 0.5 dB, that the two-path chain is identical to the original at rest, that moving a control neither clicks nor leaves a gap, that off means untouched, and that headphones are left alone until they are set up. For other outputs it checks that flat gives back the very samples, what bass and space do to each ear, that nothing gets too loud, that Film on headphones makes a 32 Hz rumble heard at 64 Hz without covering a voice, and that AirPods and a speaker that come and go in the middle of a song each go through their own effect. On a speaker it checks that a 39 Hz note is heard at 78 Hz, that a voice keeps its level under loud bass and under the rumble of a film, and that a quiet song gets more bass than a loud one.
- **`window.py`** uses the window through the accessibility tree and a virtual pointer. After each step it asks the settings file and PipeWire whether it worked, not the window. It takes a picture of each step.
- **`menu.py`** uses the menu of the output and the commands for it, and asks WirePlumber whether volume, output and codec really changed. There is no Bluetooth without a radio, so `card.py` adds a card, in the words of a real one, to what `pw-dump` says, and makes the output go away and come back when the codec changes.
- **`trouble.py`** is what goes wrong in real life: a screen that is slow while music plays, odd and very long names, a change that is cut off in the middle, a speaker or PipeWire that goes away and comes back, and files that are broken or cannot be written.
- **`older.py`** loads effects that an older version wrote, for headphones and for a speaker, and checks that the window and the command bring it up to date once, with the same settings.
- **`edges.sh`** covers another laptop, the first start, Indonesian and the light style.

`all.sh` runs them side by side, or one after another on a computer with fewer than eight processors. The sound is compared sample by sample, so a recording that loses a block looks like a different sound; this has been seen on GitHub's virtual machines. That is why a sound test that fails is measured up to three times. A real difference is there every time, and the log says when more than one attempt was needed.

## Only a person can check

Before a release that touches sound, on the laptop itself:

- [ ] Music sounds as before; Film and Podcast sound right with a film and a podcast.
- [ ] Plug in headphones while a song plays: the sound moves there. Unplug them: the laptop's effect is back.
- [ ] Connect Bluetooth headphones and a speaker, set them up, and connect them again: each has its own sound. Music, Film, Podcast and Space sound right on both.
- [ ] Change the codec of Bluetooth headphones in the menu while a song plays: it comes back by itself, with its effect.
- [ ] Restart the laptop: the effect and the settings are there after login.
- [ ] Suspend and wake: the same.
- [ ] Drag a handle while a song plays: no clicks.
