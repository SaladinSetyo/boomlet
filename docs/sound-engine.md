# Sound engine

There are two chains: one for the laptop's speaker, and one for [everything else](#headphones-and-speakers). On speakers the second one has [a bass of its own](#bass-for-a-speaker-in-a-box).

## The chain of the laptop's speaker

Two channels at 48 kHz, about 3% of one CPU core. It was first written in Python and tuned by ear; that program is kept in [`legacy/`](../legacy) as the reference.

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
| Film | 11 | 11 | 4 | -0.5 | 6 | 7 | 9 | 6 | 7 |
| Podcast | 3 | 9 | 4.5 | 0 | 5 | 4 | 2 | 4 | 5 |
| Flat | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 4 |

Music is approved by ear and does not change without a new listening test. Film and Podcast were each chosen by ear from three versions, with a film and a podcast playing. On speech all three are within 1.1 dB of each other in loudness.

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

## Headphones and speakers

Other outputs have bass and treble of their own, so their chain has none of what only a laptop needs. What it has:

1. **The same six bands**, then bass (a shelf below 130 Hz), presence at 3600 Hz and air above 7000 Hz. All of it exists twice, as on the laptop, so every tone control changes without a click.
2. **Kick and onsets**, found 10 ms ahead in the same way, but gentler.
3. **Space**, made only from what differs between left and right, so a voice in the middle keeps its tone.
   - *Headphones*: below 700 Hz a part of each side reaches the other ear 0.3 ms later, as it does from speakers in a room, with two quiet reflections for each ear (14 to 29 ms).
   - *Speakers*: the difference is turned up above 250 Hz, up to twice. The bass stays in the middle, where a small box has its power.
4. **A limiter** for both sides, and a softer ceiling than the laptop's, `y = x / (1 + x^8)^(1/8)`. Before it, the sound is turned down by 0.6 dB for each dB of the highest band and 0.24 dB for each step of bass.

| Setting | What it changes |
|---|---|
| Kick `k` | hits by `0.1k` of what is found, at most +60% at 10; presence `0.15k` dB |
| Treble `t` | air `0.8t` dB, presence `0.2t` dB; onsets with kick, `0.05 (k + t)` |
| Bass `b` | `0.8b` dB; on speakers also the octave `0.37b` and the lift of quiet songs `0.05b`; on headphones the octave `0.9 (b - 4)` from 5 up |
| Space `s` | headphones: crossfeed `0.045s`, reflections `0.02s`; speakers: difference `0.05s` |

It takes about half again as much processor time as the laptop's chain, whatever the settings, and none while nothing plays.

**Flat is untouched.** With everything at 0, sound goes around the filters and the limiter, and comes out as it went in, 10 ms later. `make e2e` compares full-scale noise sample by sample: the largest difference is -151 dB.

**Gains that glide.** On the laptop a change fades over in steps, because the approved chain stays as it is. Here a gain is a slow signal inside the chain itself, which moves to its new value in about 20 ms. Going from Flat to a preset, where the two sounds differ in phase, was -28 dB of click in steps and is -70 dB now. It also takes one message to PipeWire instead of sixteen.

| | 60 | 150 | 400 | 1k | 2.4k | 15k | Kick | Treble | Bass | Space |
|---|---|---|---|---|---|---|---|---|---|---|
| Music, speakers | 3.3 | 5.6 | -1 | 0.5 | 1.5 | 2 | 10 | 6 | 7 | 3 |
| Film, speakers | 4.5 | 2 | -1.5 | 1 | 3 | 0.5 | 8 | 2 | 7 | 8 |
| Podcast, speakers | -1.5 | 2 | 0 | 0.5 | 2 | 0 | 0 | 1 | 2 | 1 |
| Music, headphones | 2 | 1 | -0.5 | 0 | 1 | 2 | 3 | 2 | 3 | 3 |
| Film, headphones | 6 | 4 | -1.5 | 1.5 | 3.5 | 3.5 | 10 | 6 | 9 | 10 |
| Podcast, headphones | -1 | 0.5 | 0.5 | 1 | 2.5 | 1 | 1 | 3 | 1 | 6 |
| Flat | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |

The three for speakers were chosen by ear on a Harman Kardon Onyx Studio 4: Music with hip-hop, R&B, soul, pop and dance music, Film and Podcast from three versions each, with a film and a podcast playing. Film and Podcast for headphones were chosen the same way on AirPods Pro. Music for headphones is a starting point, made with test signals and not yet by ear. Presets you save on headphones can be used on speakers and the other way round, but not on the laptop, and the laptop's not on them: what makes the laptop full would overwhelm anything else.

### Bass for a speaker in a box

A box with two 75 mm woofers plays down to about 50 Hz. Much of today's music has its bass below that: the strongest notes of "ZEZE" are at 38 to 40 Hz. And it is so loud already that an equalizer has no room: on a song as dense as that, kick 10 and bass 7 came out no louder than the original, because the limiter took away what the equalizer added. So on speakers everything below 200 Hz goes its own way, and it listens to the song:

1. **Out with what cannot be heard.** Below 42 Hz the sound is cut. It moved the woofers and filled up the limiter, and nobody heard it.
2. **An octave up.** What is between 26 and 50 Hz becomes the same note an octave higher, where the box is strong. It follows the note's own loudness and the kick, and stops at a limit, so a song with only low notes does not get twice the bass of another.
3. **A kick that hits and does not swell.** The kick is turned up around 60 Hz, not around 145 Hz, and there is less of that range whenever it is loud already. The beater, above 2200 Hz, gets louder with its kick.
4. **Room for the next kick.** Held bass above half of full scale is turned down, slowly enough that the start of a note gets through.
5. **More while a song is quiet.** Below an average level of 0.15 the bass rises, by up to 35% at bass 7, and goes back by itself when the song gets loud.
6. **The voice comes first.** When the limiter has to act, it turns the bass down in full and everything else by less than a third of that.

| Like "Heart & Mind", compared with the original | Only an octave up | All six |
|---|---|---|
| Bass against the voice | +10.1 dB | +7.6 dB |
| Kick from 105 to 220 Hz | +7.0 dB | +4.8 dB |
| Voice while a kick plays | -3.4 dB | +0.9 dB |

The songs in these numbers are made by a program, with the bass notes and density measured from the real ones, and the speaker is a model of a box that plays from 50 Hz. The decisions were made by ear on the real one.

Film uses the same bass for the low end of an explosion, and Podcast hardly any of it. Each number is the change from the original, after the speech is brought back to its own loudness:

| On speakers | Explosion, 50 to 110 Hz | Speech, 1 to 4 kHz | Chest of a low voice, 90 to 250 Hz |
|---|---|---|---|
| Film | +9.2 dB | +1.3 dB | +2.5 dB |
| Film until 0.4.0 | +5.2 dB | +0.9 dB | +1.2 dB |
| Podcast | +1.9 dB | -0.2 dB | +1.0 dB |
| Podcast until 0.4.0 | -0.8 dB | +2.4 dB | -1.2 dB |

The voices come from a speech program and are shaped to the average spectrum of human speech. The explosion is a 32 Hz tone under noise.

### Bass on headphones

Headphones play the lowest notes themselves, so they had none of this until 0.4.0. Then Film was compared on both, with the same explosion, and the headphones had less punch and sounded less round. The numbers said why. What was added to the bass was paid for by turning everything down, and when the explosion came the limiter pushed the treble and the voices down with it. So from bass 5 up, and fully from bass 8, headphones have three of the six:

1. **An octave up**, as above. An ear hears 64 Hz far better than 32 Hz. In exchange there is less below 42 Hz, which took up most of the room.
2. **The beater** of a kick or a blow gets louder with it.
3. **The voice comes first.** When the limiter has to act, everything but the bass gives way by a fifth of what the bass does.

| Film, compared with the original | Explosion, 52 to 110 Hz | Explosion, above 6 kHz | First 30 ms of a blow, 1.5 to 8 kHz | Speech, 1 to 4 kHz |
|---|---|---|---|---|
| On a speaker | +9.2 dB | +4.5 dB | +4.0 dB | +1.3 dB |
| On headphones, equalizer alone | +2.4 dB | -0.4 dB | +1.5 dB | +1.2 dB |
| On headphones | +10.7 dB | +4.2 dB | +6.2 dB | +1.7 dB |

Up to bass 4 nothing of this is heard: Music and Podcast differ from 0.4.0 by less than -140 dB.

An effect that an older Boomlet wrote does not have these filters. Opening the window or changing something in the terminal writes it again with the same settings, and the sound pauses once.

## Lessons

- A slow filter is not what it says. PipeWire counts with 32 bits, and a biquad at 2.5 Hz is off by almost half. The kick of the laptop and of headphones was tuned with that, so it stays; the one for speakers uses two filters of one step each, which are exact.
- To make room for bass, do not turn everything down. That was louder on paper and sounded buried.

- One limiter for the whole range fails: heavy bass then pushes kick and treble down. The ranges have their own.
- Better numbers are not always better sound. Presets are decided by ear.
- Keep only one equalizer on. Spotify's own, and its volume normalization, work against this one.
