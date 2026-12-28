#!/bin/bash
# apt-repo.sh FOLDER PACKAGE.deb...: add packages to the APT repository in FOLDER and sign it.
# The key is GPG_KEY in the current GnuPG home. Without it the repository is left unsigned, which only tests may use.
set -euo pipefail
folder=$(realpath -m "$1"); shift
mkdir -p "$folder/pool"
for package in "$@"; do cp "$package" "$folder/pool/"; done
cd "$folder"
for arch in amd64; do
    mkdir -p "dists/stable/main/binary-$arch"
    apt-ftparchive --arch "$arch" packages pool > "dists/stable/main/binary-$arch/Packages"
    gzip -9kf "dists/stable/main/binary-$arch/Packages"
done
apt-ftparchive -o APT::FTPArchive::Release::Origin=Boomlet -o APT::FTPArchive::Release::Label=Boomlet \
    -o APT::FTPArchive::Release::Suite=stable -o APT::FTPArchive::Release::Codename=stable \
    -o APT::FTPArchive::Release::Architectures=amd64 -o APT::FTPArchive::Release::Components=main \
    release dists/stable > Release.new
mv Release.new dists/stable/Release
if [ -n "${GPG_KEY:-}" ]; then
    gpg --batch --yes --local-user "$GPG_KEY" --clearsign --output dists/stable/InRelease dists/stable/Release
    gpg --batch --yes --local-user "$GPG_KEY" --armor --detach-sign --output dists/stable/Release.gpg dists/stable/Release
    gpg --batch --yes --export "$GPG_KEY" > boomlet.gpg
    printf '%s\n' 'Types: deb' "URIs: ${REPO_URL:?the address the repository is served from}" 'Suites: stable' 'Components: main' \
        'Architectures: amd64' 'Signed-By: /usr/share/keyrings/boomlet.gpg' > boomlet.sources
fi
grep -c '^Package: ' dists/stable/main/binary-amd64/Packages | sed 's/$/ package(s) in the repository/'
