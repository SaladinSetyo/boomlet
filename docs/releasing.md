# Releasing

1. Set the new version in `Cargo.toml`, `debian/changelog`, the metainfo file and `CHANGELOG.md`, and run `cargo check` so `Cargo.lock` follows.
2. Check that they agree: `tools/release-notes.sh 0.2.0`.
3. Go through the list for a person in [testing.md](testing.md#only-a-person-can-check).
4. Merge it through a pull request; `main` takes nothing else. Then tag the merged commit: `git switch main && git pull && git tag -a v0.2.0 -m "Boomlet 0.2.0" && git push origin v0.2.0`. A tag that is pushed cannot be moved or deleted.

GitHub Actions then runs everything CI runs, and publishes a GitHub Release with the `.deb` and `SHA256SUMS`.

## The APT repository

With a signing key, each release also updates an APT repository on GitHub Pages, and `sudo apt upgrade` installs new versions. This is set up once:

1. Create a key that is used for nothing else, without a passphrase:

   ```bash
   gpg --batch --passphrase '' --quick-gen-key "Boomlet releases" ed25519 sign never
   ```

2. Give it to GitHub Actions as the secret `RELEASE_SIGNING_KEY`. It goes straight there, without a file in between:

   ```bash
   gpg --armor --export-secret-keys "Boomlet releases" | gh secret set RELEASE_SIGNING_KEY -R SaladinSetyo/boomlet
   ```

3. Keep a copy somewhere safe and offline. Whoever has it can sign updates; if it is lost, everyone has to install a new key.

   ```bash
   gpg --armor --export-secret-keys "Boomlet releases" > boomlet-signing-key.asc
   ```

4. In the repository's settings, under **Pages**, choose **GitHub Actions** as the source. On GitHub's free plan the repository has to be public. Under **Environments**, `github-pages` has to allow tags that start with `v`.

After the next release, a computer is subscribed with:

```bash
sudo curl -fsSLo /usr/share/keyrings/boomlet.gpg https://saladinsetyo.github.io/boomlet/boomlet.gpg
```

```bash
sudo curl -fsSLo /etc/apt/sources.list.d/boomlet.sources https://saladinsetyo.github.io/boomlet/boomlet.sources
```

```bash
sudo apt update && sudo apt install boomlet
```

Without the secret, releases still work; they are only not signed, and the repository is not updated.
