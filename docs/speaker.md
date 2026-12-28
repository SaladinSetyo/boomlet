# The speaker

The MSI Prestige 16 AI+ (C3MG) has four drivers: two woofers and two tweeters of 2 W each, facing down, behind two Realtek RT1320 amplifiers.

## Measured on the laptop

28 December 2026, kernel 7.2.15, volume 42%, recorded with the laptop's own microphone. Average level compared with the midrange (400 to 2000 Hz):

| | Without Boomlet | With Music |
|---|---|---|
| Bass, 100 to 315 Hz | -30 dB | -22 dB |
| Treble, 2 to 10 kHz | -6 dB | -4 dB |

Single tones show where the speaker stops being useful: 83 Hz is not played at all, 104 Hz has 19% distortion, and 128 Hz has 6 to 8%.

**Limits of this measurement.** The microphone is not calibrated and sits in the same case as the speaker, so read these as rough values. With Music, only 7 of the 10 bass points were clear of the room's noise. The microphone's own compressor and beamformer have to be off, or the result means nothing: the first attempt failed for that reason. The method, the tones and the raw result are in [`research/speaker`](../research/speaker).

## Compared with a MacBook Pro

Notebookcheck measures every laptop the same way. It tested the C3MTG, a close relative of this model.

| | [Prestige 16 AI+ C3MTG](https://www.notebookcheck.net/Prestige-16-AI-C3MTG-Review-New-MSI-logo-is-looking-sleek.1287148.0.html) | [MacBook Pro 16, M5 Pro](https://www.notebookcheck.net/Apple-MacBook-Pro-16-2026-Review-M5-Pro-makes-one-of-the-best-multimedia-laptops-even-better.1245523.0.html) |
|---|---|---|
| Bass, 100 to 315 Hz | 11.2% below the median | 4.9% from it |
| Mids | 5.9% above | 1% from it |
| Highs | 3.3% from it | 2.7% from it |
| Loudness | 83.5 dB | 84.7 dB |

Loudness is not what is missing. Bass and an even midrange are.

## Why it is worse under Linux

The amplifiers have a sound processor that needs a tuning file for each laptop model. The Linux driver looks for `realtek/rt1320/rt1320_RAE_<vendor>_<product>_<sku>.dat`. For this laptop there is no such file, and the kernel reports that it uses a generic configuration. This is the most likely reason, not a proven one.

Boomlet does not touch the amplifiers' controls. Without the maker's tuning it is not clear what still protects the speaker.
