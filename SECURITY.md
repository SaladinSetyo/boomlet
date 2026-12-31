# Security

## Supported versions

Only the newest release gets fixes. With Boomlet's package repository, `sudo apt update && sudo apt upgrade` brings it.

## Report a vulnerability

Please do not open a public issue. Use [Report a vulnerability](https://github.com/SaladinSetyo/boomlet/security/advisories/new), which only the maintainer can read.

Say what an attacker could do, and how to see it happen. You will get an answer within a week. Once a fix is released, the report is published with your name, or without it if you prefer.

## What to expect of Boomlet

- It runs as you, never as root, and needs no network.
- It reads what goes to the output to draw the wave. It never opens a microphone, and keeps nothing.
- It writes to `~/.config/boomlet` and to its own files in `~/.config/pipewire/filter-chain.conf.d`.

## Check a download

Releases and the package repository are signed with this key:

```text
A2D3 A346 75C8 1094 AFFB  4532 D5BF F508 FD82 3763
```

`apt` checks it by itself. For a file from the releases page:

```bash
curl -fsSL https://saladinsetyo.github.io/boomlet/boomlet.gpg | gpg --import
```

```bash
gpg --verify SHA256SUMS.asc SHA256SUMS && sha256sum -c SHA256SUMS
```
