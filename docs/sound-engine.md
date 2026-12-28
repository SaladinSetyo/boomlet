# Sound engine

Two channels at 48 kHz, about 3% of one CPU core. The chain was first written in Python and tuned by ear; that program is kept in [`legacy/`](../legacy) as the reference.

## The chain

0. **Equalizer.** A turn-down, then six bands. Frequency and Q are fixed; only the gains move.

   | Band | Type | Hz | Q | Music |
   |---|---|---|---|---|
   | Deep | low shelf | 56.4 | 1.124 | +6.7 dB |
   | Body | peaking | 150.6 | 0.74 | +9.72 dB |
   | Warmth | peaking | 405.5 | 0.924 | +5.67 dB |
   | Voice | peaking | 1062.4 | 0.512 | -1.25 dB |
   | Clarity | peaking | 2370.4 | 0.864 | +4.55 dB |
   | Air | high shelf | 15240.1 | 0.789 | +6.89 dB |

   The Music curve was measured from the Spotify equalizer it replaces (mean error 0.18 dB).
1. **High-pass at 65 Hz**, and a 10 ms delay so hits are detected before they are heard.
2. **Three ranges**: below 200 Hz, the middle, and above 2200 Hz.
3. **Kick**: held bass is turned down slowly, hits are turned up.
4. **Treble**: presence at 3600 Hz, air above 7000 Hz, and sharper onsets.
5. **Bass you hear without hearing it**: 30 to 105 Hz becomes harmonics between 95 and 380 Hz, which a small speaker can play.
6. **Sum**: 3 dB less at 380 Hz, a limiter shared by both sides, then a soft ceiling, `y = x / (1 + x^4)^(1/4)`.

## Controls

| Setting | What it changes |
|---|---|
| Kick `k` | `kickgain:Min = 1 - 0.07k`, `kickgain:Max = 1 + 0.08k` |
| Treble `t` | `air:Gain = 1.1t` dB |
| Kick and treble | `snapgain:Max = 1 + 0.05k + 0.05t`, `pres:Gain = 0.35k + 0.25t` dB |
| Bass `b` | low range `1.2 (b - 5) + 1.2` dB, harmonics `0.2b` |
| Highest band `g` | turn-down `-3.6 g / 9.72` dB, so presets do not jump in volume |

Bass 4 leaves the low range as it is. That is why Flat uses 4 and not 0.

## Presets

| | 60 | 150 | 400 | 1k | 2.4k | 15k | Kick | Treble | Bass |
|---|---|---|---|---|---|---|---|---|---|
| Music | 6.7 | 9.72 | 5.67 | -1.25 | 4.55 | 6.89 | 7 | 4 | 5 |
| Film | 5 | 7.5 | 4 | -1 | 5 | 5.5 | 5 | 4 | 5 |
| Podcast | 0 | 6 | 3.5 | -0.5 | 4.5 | 3 | 1 | 3 | 4 |
| Flat | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 4 |

Music is approved by ear and does not change without a new listening test. Film and Podcast are starting points, balanced on test signals; on speech all three are within 1.4 dB of each other in loudness.

## Changing without a click

PipeWire's biquads forget their past when their gain changes. On a band with a high gain that is a loud click: -6 dB above 3 kHz when the 150 Hz band moved by 0.1 dB. So the equalizer exists twice. A change goes to the copy that is not heard, which gets 60 ms to settle, and the sound then fades over in 16 steps. The click is now at -52 dB.

At rest one copy counts for 1 and the other for 0. Compared with the original chain, sample by sample, there is no difference.

## The approved sound

Music, measured with `legacy/alat-uji/keras.py`. `make e2e` fails when a number moves by more than 0.5 dB.

| Test song | In (rms) | Out (rms) | Peak |
|---|---|---|---|
| quiet | -24.4 dB | -20.2 dB | -0.4 dB |
| normal | -15.3 dB | -13.7 dB | -0.3 dB |
| very dense | -7.8 dB | -10.6 dB | -0.3 dB |

## Lessons

- One limiter for the whole range fails: heavy bass then pushes kick and treble down. The ranges have their own.
- Better numbers are not always better sound. Presets are decided by ear.
- Keep only one equalizer on. Spotify's own, and its volume normalization, work against this one.
