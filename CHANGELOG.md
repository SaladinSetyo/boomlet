# Changelog

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## [0.1.0] - 2026-12-28

### Added

- The window: presets, six equalizer bands on a graph with a live wave, kick, treble and bass, and a switch to compare with the original sound.
- Presets for this speaker: Music, Film, Podcast and Flat, and your own with undo after deleting.
- The `boomlet` command. `speaker-bass`, the command it replaces, still works.
- The sound engine in Rust. With the same settings it writes the same filter chain as the Python program it replaces.
- A second equalizer path, so moving a band does not click.
- English and Indonesian.
- A Debian package, and tests that install it, use it and measure its sound.
