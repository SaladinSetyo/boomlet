#!/bin/bash
# install-test.sh PACKAGE.deb PICTURES: install the package with apt on a clean system, use it as a normal user, remove it.
# Run as root in a container, from the source folder.
set -euo pipefail
package=$(realpath "$1")
pictures=$(realpath -m "$2")
export DEBIAN_FRONTEND=noninteractive
# A mirror can be down, and apt-get update only warns; so a failed download is an error here, tried three times.
for try in 1 2 3; do
    apt-get update -q --error-on=any && apt-get install -y -q --no-install-recommends "$package" && break
    [ $try = 3 ] && exit 1; echo "apt failed, try $try of 3"; sleep 20
done >/dev/null
# What the tests need on top; the package itself has to work with only what it depends on.
ldd /usr/bin/boomlet | grep 'not found' && exit 1
test "$(boomlet --version)" = "boomlet $(dpkg-query -W -f '${Version}' boomlet)"
apt-get install -y -q --no-install-recommends xvfb imagemagick dbus dbus-daemon at-spi2-core gir1.2-atspi-2.0 python3-gi \
    python3-numpy python3-scipy libxtst6 locales fonts-cantarell adwaita-icon-theme >/dev/null
sed -i 's/^# *en_US.UTF-8/en_US.UTF-8/' /etc/locale.gen && locale-gen >/dev/null

id tester >/dev/null 2>&1 || useradd -m tester
mkdir -p "$pictures" /home/tester/source
cp -r tests legacy /home/tester/source/
chown -R tester /home/tester/source "$pictures"
status=0
su tester -c "cd ~/source && BOOMLET_LOCALEDIR=/usr/share/locale tests/e2e/all.sh /usr/bin/boomlet '$pictures'" || status=1

apt-get purge -y -q boomlet >/dev/null
left=$(find /usr -iname '*boomlet*' -not -path '*/source/*'; ls /usr/bin/speaker-bass 2>/dev/null || true)
[ -z "$left" ] && echo "ok    removing the package leaves nothing behind" || { echo "FAIL  left behind: $left"; status=1; }
exit $status
