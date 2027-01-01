<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="design/logo/boomlet-mark-dark.svg">
    <img src="design/logo/boomlet-mark.svg" width="104" alt="Boomlet logo: one boom and its echo, cut out of a circle">
  </picture>
</p>

# Boomlet

[![CI](https://github.com/SaladinSetyo/boomlet/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/SaladinSetyo/boomlet/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/SaladinSetyo/boomlet)](https://github.com/SaladinSetyo/boomlet/releases)
[![License](https://img.shields.io/github/license/SaladinSetyo/boomlet)](LICENSE)

**An equalizer that listens to the song.** Boomlet makes the speaker of the MSI Prestige 16 AI+ sound rounder and clearer on Linux, and gives every Bluetooth speaker and pair of headphones a sound of its own. It hears a kick coming and makes room for it, and fills in the bass while a song is quiet. It works on every app, with PipeWire's own filters and no program of its own in the background. The window is a native GNOME app written in Rust with GTK 4 and libadwaita.

> **Status: 0.5.0.** Every feature below is built and tested automatically. The tuning of the laptop's speaker is made for this one model on purpose. On another computer Boomlet is an equalizer for whatever plays, and starts flat.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/music-dark.png">
    <img src="docs/screenshots/music-light.png" width="760" alt="Boomlet's window: three presets, the equalizer line with six handles above a live wave, and sliders for kick, treble and bass">
  </picture>
</p>

## It changes with the music

An ordinary equalizer adds the same 5 dB to every song. Boomlet follows what is playing, from one kick to the next:

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/figures/listens-dark.svg">
    <img src="docs/figures/listens-light.svg" width="830" alt="Three graphs comparing the original with Boomlet. A 39 Hz note is also heard at 78 Hz. The kick rises 3.5 dB above a held bass note that stays level. Bass gains 4.5 dB in the quiet part of a song and nothing in the loud part.">
  </picture>
</p>

| By itself, while you listen | Bluetooth speaker | Laptop | Headphones |
|---|:-:|:-:|:-:|
| **Kicks** are found 10 ms before you hear them, and land harder | ✓ | ✓ | ✓ |
| **Snares and hi-hats** start sharper | ✓ | ✓ | ✓ |
| **Loud moments** are held before they break up | ✓ | ✓ | ✓ |
| **The deepest bass** is heard in higher notes, where speaker and ear are stronger | ✓ | ✓ | ✓* |
| **Held bass** steps back, so it does not cover the rest | ✓ | ✓ | |
| **The beater of a kick** rises with it | ✓ | | ✓* |
| **A kick** hits and does not swell | ✓ | | |
| **Quiet songs** get more bass, and lose it again when they get loud | ✓ | | |
| **Voices come first** when there is no room left | ✓ | | ✓* |

<sub>* On headphones from bass 5 up. Film has it, Music and Podcast do not need it.</sub>

A speaker or headphones you connect start flat, and a preset like Music brings all this in. The equalizer, treble and space stay where you put them. How it works, with the numbers and their limits, is in [docs/sound-engine.md](docs/sound-engine.md#bass-for-a-speaker-in-a-box).

<sub>The graphs show the Music preset on a speaker, recorded at its output by <code>tools/figures.sh</code>. The songs in them are made by a program.</sub>

## A look around

| | |
|---|---|
| <img src="docs/screenshots/film-dark.png" alt="The Film preset with a live wave under the equalizer line"> | <img src="docs/screenshots/podcast-dark.png" alt="The Podcast preset: less bass and kick, clear voices"> |
| **Film**: clear dialogue, and big scenes stay big | **Podcast**: voices up front, without the boom |
| <img src="docs/screenshots/save-dark.png" alt="A dialog that saves the current sound under the name Late Night"> | <img src="docs/screenshots/presets-dark.png" alt="The list of presets with Flat and the saved Late Night"> |
| **Save as Preset**: keep a sound you made | **My Presets**: yours, and Flat |
| <img src="docs/screenshots/headphones-dark.png" alt="AirPods Pro with their own Film preset and a fourth level called Space"> | <img src="docs/screenshots/music-light.png" alt="The Music preset in the light style"> |
| **Headphones and speakers**: a sound of their own, with Space | **Light and dark**: follows the desktop |
| <img src="docs/screenshots/output-dark.png" alt="The menu under the name of the output: volume, outputs and Bluetooth codecs"> | <img src="docs/screenshots/about-dark.png" alt="About Boomlet with what is new, details, credits and the license"> |
| **Output**: volume, where the sound goes, and the Bluetooth codec | **About**: what it does, how it works and what is new |

<sub>Real windows with a real wave, taken by <code>tools/screenshots.sh</code>.</sub>

## Why

On this laptop the speaker sounds thin under Linux. A measurement with the laptop's own microphone puts the bass about 30 dB below the midrange, and the amplifier's tuning file for this model is not available to the Linux driver. Boomlet makes up for part of that in software. The numbers and their limits are in [docs/speaker.md](docs/speaker.md).

## Features

- **Sound that [changes with the music](#it-changes-with-the-music)**, on every output.
- **Presets.** Music, Film and Podcast, a Flat one, and your own. They were chosen by ear on the laptop and on a Bluetooth speaker, Film and Podcast on AirPods Pro too.
- **An equalizer you can see.** Six handles on the graph, from -12 to 12 dB. The line shows what they do together.
- **A live wave.** It shows how loud each frequency is right now and never rises above the line. It reads what goes to the speaker, not the microphone, and keeps nothing.
- **Kick, treble and bass** from 0 to 10, on top of the equalizer.
- **A sound for every output.** The window follows what plays: the laptop, headphones, a Bluetooth speaker, a screen. Each keeps its own settings and gets them back when it is connected again. Until you set one up, it plays exactly as before.
- **Space**, for headphones and speakers. On headphones the sound leaves your head and comes from in front of you; on speakers it gets wider than the box.
- **Volume, output and Bluetooth codec** in one menu, under the name of what plays. It is the same volume the keyboard changes, and only outputs that are plugged in are listed.
- **Changes without a click or a gap**, while the music plays.
- **One switch** to compare with the original sound.
- **One set of settings** for the window and the terminal command, kept for the next login.
- English and Indonesian, light and dark.

## Install

You need Kali Rolling or Debian testing, with PipeWire and WirePlumber (both are the default on GNOME).

Add Boomlet's own package repository once, and it stays up to date with the rest of the system:

```bash
sudo curl -fsSLo /usr/share/keyrings/boomlet.gpg https://saladinsetyo.github.io/boomlet/boomlet.gpg
```

```bash
sudo curl -fsSLo /etc/apt/sources.list.d/boomlet.sources https://saladinsetyo.github.io/boomlet/boomlet.sources
```

```bash
sudo apt update && sudo apt install boomlet
```

Or download the `.deb` from the [releases](https://github.com/SaladinSetyo/boomlet/releases), or build it as described [below](#build-and-test), and install it with `sudo apt install ./boomlet_*_amd64.deb`.

Open **Boomlet** from the app grid. The first time, press **Start Effect**. When you connect headphones or a speaker, press **Set Up** once; sound pauses for about a second.

How the repository is built and signed is in [docs/releasing.md](docs/releasing.md).

## Use

| In the window | In the terminal |
|---|---|
| Choose a preset | `boomlet preset film` |
| Drag a handle, or use the arrow keys on it | `boomlet band 150 6.5` |
| Move Kick, Treble, Bass or Space | `boomlet kick 8` |
| Turn **Effect** off and on | `boomlet off`, `boomlet on` |
| **Reset to Music**, or **to Flat** on other outputs (Ctrl+R) | `boomlet reset` |
| Click the name of the output: volume, outputs, codec | `boomlet volume 60`, `boomlet output airpods`, `boomlet codec sbc-xq` |
| **Set Up** a new output | `boomlet setup` |
| Click the name of the output, then **Stop Shaping** | `boomlet remove` |
| **Save as Preset** (Ctrl+S) | |
| | `boomlet status` |

Everything is about the output that plays now. `boomlet --help` lists all commands. The effect keeps working when the window is closed, and is always on again after a login.

## Remove

```bash
sudo apt remove boomlet
```

To unsubscribe from updates as well:

```bash
sudo rm /etc/apt/sources.list.d/boomlet.sources /usr/share/keyrings/boomlet.gpg
```

The effects themselves are files in your home folder, which packages may not touch. To remove them too, and your presets:

```bash
rm -f ~/.config/pipewire/filter-chain.conf.d/speaker-nendang.conf ~/.config/pipewire/filter-chain.conf.d/boomlet_*.conf ~/.config/boomlet/presets.json
```

```bash
systemctl --user restart filter-chain
```

## Build and test

```bash
sudo apt build-dep ./
```

```bash
make            # build target/release/boomlet
make check      # unit tests, and the comparison with the original sound engine
make lint       # rustfmt, clippy, translations
make e2e        # sound and window tests on a PipeWire of their own; nothing is heard
tools/build-deb.sh      # the package, in dist/
tools/screenshots.sh    # the pictures of the window on this page
tools/figures.sh        # the graphs, measured again
```

## Documentation

| | |
|---|---|
| [docs/architecture.md](docs/architecture.md) | How the parts fit together, and why |
| [docs/sound-engine.md](docs/sound-engine.md) | The filter chain, the presets and the approved sound |
| [docs/speaker.md](docs/speaker.md) | What the speaker can do: measurements and sources |
| [docs/testing.md](docs/testing.md) | What each test proves, and what only a person can check |
| [docs/releasing.md](docs/releasing.md) | Releases, signing and the APT repository |
| [CHANGELOG.md](CHANGELOG.md) | What changed in each version |

## Contributing

Bug reports, translations and fixes are welcome; [CONTRIBUTING.md](CONTRIBUTING.md) tells how. Please report security problems [in private](SECURITY.md). Everyone here follows the [code of conduct](CODE_OF_CONDUCT.md).

## License

GPL-3.0-or-later, see [LICENSE](LICENSE). The dragon in the title bar on Kali Linux is drawn by Kali's own libadwaita and is not part of Boomlet.
