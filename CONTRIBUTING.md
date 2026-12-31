# Contributing

Thank you for looking into Boomlet. Bug reports, translations, fixes and ideas are all welcome.

Boomlet is tuned for the speaker of one laptop, and an equalizer for everything else. What fits that is easy to say yes to. For something larger, please open an issue first, so nobody works in vain.

## Report a problem

Use the [bug report form](https://github.com/SaladinSetyo/boomlet/issues/new/choose). `boomlet status` and the output you were listening on help most. Security problems go to a private place instead: see [SECURITY.md](SECURITY.md).

## Set up

You need Kali Rolling or Debian testing.

```bash
sudo apt build-dep ./
```

```bash
make check lint
```

```bash
make e2e
```

`make e2e` starts a PipeWire of its own with make-believe outputs. Nothing is heard, and your settings stay as they are. [docs/testing.md](docs/testing.md) says what each test proves, and [docs/architecture.md](docs/architecture.md) how the parts fit together.

## Make a change

1. Fork the repository and make a branch from `main`.
2. Keep one pull request to one thing, with a test that fails without it.
3. Run `make check lint e2e`.
4. Say what a user notices in [CHANGELOG.md](CHANGELOG.md), under `## [Unreleased]`.
5. Open a pull request. `main` is protected: the three checks have to pass, and the changes go in as one commit.

What to keep in mind:

- **Sound is decided by ear.** The Music preset of the laptop's speaker and the chain behind it are approved, and a test compares them sample by sample. A change to any preset or filter needs to say what was listened to, on what.
- **No clicks.** Whatever moves while sound plays has to move smoothly. The end-to-end tests measure it.
- **Everything slow stays off the window's thread.** That is what `src/ui/worker.rs` is for.
- **Texts are plain and translated.** After changing one, run `po/update.sh` and fill in `po/id.po`. If you do not speak Indonesian, say so in the pull request.
- **New dependencies need a reason.** Every one of them ends up in a package that people install.

## Translate

Copy `po/boomlet.pot` to `po/LANGUAGE.po`, translate it with a tool such as Poedit, and open a pull request. `boomlet status` with `LANGUAGE=xx` shows the result.

## Rules for living together

Everyone here follows the [code of conduct](CODE_OF_CONDUCT.md). By contributing you agree that your work is published under the [GPL-3.0-or-later](LICENSE).
