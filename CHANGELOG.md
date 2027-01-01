# Changelog

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## [0.5.0] - 2027-01-02

### Added

- Headphones have bass that listens, too. From bass 5 up the deepest notes are heard an octave higher as well, a kick's beater rises with it, and when there is no room left the bass gives way before voices do. Up to bass 4 headphones sound as before.

### Changed

- Film and Podcast are new on speakers and on headphones, chosen by ear on a Harman Kardon Onyx Studio 4 and on AirPods Pro. In films explosions are deep and round and dialogue stays clear; in podcasts voices are warmer. A sound that plays already keeps its settings: pick the preset again to hear the new one.
- The first time you open Boomlet with headphones that are set up already, the sound pauses for a moment while the new filters are loaded.

Music, and everything on the laptop's speaker, sound as before.

## [0.4.0] - 2027-01-01

### Added

- Bluetooth and other speakers have a bass of their own, which listens to the song. Notes too low for the speaker are played an octave up, a kick gets room in a loud song, a quiet song gets more bass, and voices stay in front.

### Changed

- Music on speakers is new, chosen by ear on a Harman Kardon Onyx Studio 4. A sound you set yourself keeps its settings, but it is played with the new bass.
- The first time you open Boomlet with a speaker that is set up already, the sound pauses for a moment while the new filters are loaded.

Headphones and the laptop's speaker sound as before.

## [0.3.2] - 2026-12-31

### Changed

- Film and Podcast on the laptop's speaker are chosen by ear now. In films explosions have weight and dialogue is clearer; in podcasts voices are warmer.

## [0.3.1] - 2026-12-31

The first published release.

### Fixed

- `boomlet status | head -1` ended with an error message.
- Bluetooth headphones get twelve seconds to come back with another codec before Boomlet says that they did not.

## [0.3.0] - 2026-12-31

### Added

- A menu under the name of the output, with the volume, the other outputs and the Bluetooth codec. It changes the same settings as the keyboard and the system settings do.
- `boomlet volume`, `boomlet output` and `boomlet codec`.

## [0.2.0] - 2026-12-31

### Added

- An equalizer for headphones, Bluetooth speakers and every other output, each with settings of its own. The window and the command follow the output that plays. A new output is left alone until you set it up, and starts flat.
- Space: on headphones the sound leaves your head and comes from in front of you, on speakers it gets wider.
- Music, Film and Podcast in a version for headphones and speakers.
- `boomlet setup`, `boomlet remove` and `boomlet space`.

### Changed

- On another computer Boomlet is now an equalizer for what is there, instead of refusing to work.
- An effect that is turned off stays off when the service that holds it starts again.

The sound of the laptop's speaker is the same, sample by sample.

## [0.1.4] - 2026-12-29

### Changed

- The wave glides instead of jumping. A kick used to lift it by up to half the graph in a single frame, which looked like a stutter at any frame rate.
- The edge of the wave is smooth on steep slopes, where it used to show small steps.
- The wave takes a fifth less processor time, and in GNOME's power saver mode it draws half as many frames.

## [0.1.3] - 2026-12-29

### Fixed

- Boomlet closed at once when it was opened while music was playing: the wave was worked out before the window had a size.

## [0.1.2] - 2026-12-29

### Added

- About Boomlet tells what the app does, how it works and what is new.

### Changed

- The wave follows the screen at up to 60 frames a second instead of 20, for the same processor time. The graphics card now draws it.

### Fixed

- The wave stuttered, because blocks of sound and frames on the screen did not keep the same pace.
- While the window could be seen, the speaker never went to sleep, which costs battery.
- The wave took seconds to appear when the app was opened or the window came back. It is now there almost at once.

## [0.1.1] - 2026-12-29

### Changed

- The wave needs about half the processor time.

### Fixed

- A click on the Effect switch could be lost while the window refreshed.
- A change made in the terminal right after one in the window did not show up in the window.
- Preset names with `&` or `<` broke the message that they were saved, and very long names pushed the window apart.
- A change that was cut off in the middle left two equalizer settings playing at once.
- The wave stayed still after the speaker went away and came back, as it does when WirePlumber restarts.
- Without PipeWire the window repeated the same message over and over.
- On another laptop, Ctrl+R and the terminal command could still write the effect's file.
- Undo could bring back a preset whose name was already in use again.

## [0.1.0] - 2026-12-28

### Added

- The window: presets, six equalizer bands on a graph with a live wave, kick, treble and bass, and a switch to compare with the original sound.
- Presets for this speaker: Music, Film, Podcast and Flat, and your own with undo after deleting.
- The `boomlet` command. `speaker-bass`, the command it replaces, still works.
- The sound engine in Rust. With the same settings it writes the same filter chain as the Python program it replaces.
- A second equalizer path, so moving a band does not click.
- English and Indonesian.
- A Debian package, and tests that install it, use it and measure its sound.
