# Measuring the speaker

What the speaker of this laptop really plays, recorded with its own microphone. The findings are in [docs/speaker.md](../../docs/speaker.md).

| File | What it is |
|---|---|
| `measure.py` | Makes the test signals (`buat`) and reads the recordings (`hasil`) |
| `record.sh` | Plays a file to one output and records one input at the same time |
| `result-2026-12-28.json` | The result, with the signal-to-noise ratio of every point |

Many tones sound at once and are averaged over several seconds. Room noise averages out and the tones do not, so the bass can be measured in a normal room. Points less than 12 dB above the noise do not count.

**Before measuring**, turn off the microphone's compressor and beamformer (`Microphone Capture DRC switch` and `Microphone Capture TDFB beam switch` in `amixer`), and turn them on again afterwards. With them on, a sound that is 12 dB louder is recorded only about 3 dB louder.

The recordings themselves are not kept, because they contain the room.
