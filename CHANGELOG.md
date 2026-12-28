# Changelog

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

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
