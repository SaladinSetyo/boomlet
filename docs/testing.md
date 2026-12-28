# Testing

| Command | What it proves |
|---|---|
| `make check` | Settings, presets, the graph and the wave behave. The Rust engine writes the same bytes as the Python one for all 2,662 combinations of kick, treble, bass and equalizer on or off |
| `make lint` | Formatting, clippy without warnings, and every text translated |
| `make e2e` | The built program works, by sound and by window |
| `tools/ci/install-test.sh` | The package installs with `apt` on a clean system, passes `make e2e` as a normal user, and leaves nothing behind when removed. Run it in a container |

## A PipeWire of its own

`tests/e2e/sandbox.sh` starts PipeWire, WirePlumber and a session bus in a temporary folder, with stand-ins that carry the names of the laptop's speaker and headphones. The effect, the routing and the window are the real ones. Nothing reaches the real speaker or the real settings, so the tests are safe to run while music plays.

- **`audio.py`** records what the stand-in speaker receives. It checks the approved sound within 0.5 dB, that the two-path chain is identical to the original at rest, that moving a control neither clicks nor leaves a gap, that off means untouched, and that headphones are never affected.
- **`window.py`** uses the window through the accessibility tree and a virtual pointer. After each step it asks the settings file and PipeWire whether it worked, not the window. It takes a picture of each step.
- **`trouble.py`** is what goes wrong in real life: a screen that is slow while music plays, odd and very long names, a change that is cut off in the middle, a speaker or PipeWire that goes away and comes back, and files that are broken or cannot be written.
- **`edges.sh`** covers another laptop, the first start, Indonesian and the light style.

`all.sh` runs them side by side, or one after another on a computer with fewer than eight processors. The sound is compared sample by sample, so a recording that loses a block looks like a different sound; this has been seen on GitHub's virtual machines. That is why a sound test that fails is measured up to three times. A real difference is there every time, and the log says when more than one attempt was needed.

## Only a person can check

Before a release that touches sound, on the laptop itself:

- [ ] Music sounds as before; Film and Podcast sound right with a film and a podcast.
- [ ] Plug in headphones while a song plays: the sound moves there unchanged. Unplug them: the effect is back.
- [ ] Restart the laptop: the effect and the settings are there after login.
- [ ] Suspend and wake: the same.
- [ ] Drag a handle while a song plays: no clicks.
