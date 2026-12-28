<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="design/logo/boomlet-mark-dark.svg">
    <img src="design/logo/boomlet-mark.svg" width="104" alt="Boomlet logo: one boom and its echo, cut out of a circle">
  </picture>
</p>

# Boomlet

Boomlet makes the speaker of the MSI Prestige 16 AI+ sound rounder and clearer on Linux. It shapes the sound of every app with PipeWire's own filters, and leaves headphones and other outputs alone. The window is a native GNOME app written in Rust with GTK 4 and libadwaita.

> **Status: 0.1.4, before the first release.** Every feature below is built and tested automatically. It is made for one laptop on purpose: on any other computer it says so and changes nothing.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/music-dark.png">
    <img src="docs/screenshots/music-light.png" width="760" alt="Boomlet's window: three presets, the equalizer line with six handles above a live wave, and sliders for kick, treble and bass">
  </picture>
</p>

| | |
|---|---|
| <img src="docs/screenshots/film-dark.png" alt="The Film preset with a live wave under the equalizer line"> | <img src="docs/screenshots/podcast-dark.png" alt="The Podcast preset: less bass and kick, clear voices"> |
| **Film**: clear dialogue, and big scenes stay big | **Podcast**: voices up front, without the boom |
| <img src="docs/screenshots/save-dark.png" alt="A dialog that saves the current sound under the name Late Night"> | <img src="docs/screenshots/presets-dark.png" alt="The list of presets with Flat and the saved Late Night"> |
| **Save as Preset**: keep a sound you made | **My Presets**: yours, and Flat |
| <img src="docs/screenshots/headphones-dark.png" alt="A bar that says sound goes to headphones and Boomlet is paused"> | <img src="docs/screenshots/music-light.png" alt="The Music preset in the light style"> |
| **Headphones**: left alone, and the window says so | **Light and dark**: follows the desktop |
| <img src="docs/screenshots/about-dark.png" alt="About Boomlet with what is new, details, credits and the license"> | |
| **About**: what it does, how it works and what is new | |

<sub>Real windows with a real wave, taken by <code>tools/screenshots.sh</code>.</sub>

## Why

On this laptop the speaker sounds thin under Linux. A measurement with the laptop's own microphone puts the bass about 30 dB below the midrange, and the amplifier's tuning file for this model is not available to the Linux driver. Boomlet makes up for part of that in software. The numbers and their limits are in [docs/speaker.md](docs/speaker.md).

## Features

- **Presets made for this speaker.** Music, Film and Podcast, a Flat one, and your own.
- **An equalizer you can see.** Six handles on the graph, from -12 to 12 dB. The line shows what they do together.
- **A live wave.** It shows how loud each frequency is right now and never rises above the line. It reads what goes to the speaker, not the microphone, and keeps nothing.
- **Kick, treble and bass** from 0 to 10, on top of the equalizer.
- **Changes without a click or a gap**, while the music plays.
- **One switch** to compare with the original sound.
- **One set of settings** for the window and the terminal command, kept for the next login.
- English and Indonesian, light and dark.

## Install

You need Kali Rolling or Debian testing, with PipeWire and WirePlumber (both are the default on GNOME).

Download the `.deb` from the [releases](https://github.com/SaladinSetyo/boomlet/releases), or build it as described [below](#build-and-test), then:

```bash
sudo apt install ./boomlet_*_amd64.deb
```

Open **Boomlet** from the app grid. The first time, press **Start Effect**.

Updates through `apt` come from the project's own signed repository once it is switched on; see [docs/releasing.md](docs/releasing.md).

## Use

| In the window | In the terminal |
|---|---|
| Choose a preset | `boomlet preset film` |
| Drag a handle, or use the arrow keys on it | `boomlet band 150 6.5` |
| Move Kick, Treble or Bass | `boomlet kick 8` |
| Turn **Effect** off and on | `boomlet off`, `boomlet on` |
| **Reset to Music** (Ctrl+R) | `boomlet reset` |
| **Save as Preset** (Ctrl+S) | |
| | `boomlet status` |

`boomlet --help` lists everything. The effect keeps working when the window is closed, and is always on again after a login.

## Remove

```bash
sudo apt remove boomlet
```

The effect itself is a file in your home folder, which packages may not touch. To remove it too, and your presets:

```bash
rm ~/.config/pipewire/filter-chain.conf.d/speaker-nendang.conf ~/.config/boomlet/presets.json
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
tools/screenshots.sh    # the pictures on this page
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

## License

GPL-3.0-or-later, see [LICENSE](LICENSE). The dragon in the title bar on Kali Linux is drawn by Kali's own libadwaita and is not part of Boomlet.
