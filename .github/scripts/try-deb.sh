#!/usr/bin/env bash
# Installs the .deb on a new system, opens the app, then removes it. Fails if any of it goes wrong.
# It runs as the administrator of a container: see ci.yml.
#
#   try-deb.sh /packages /pictures
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive HOME=/root

. /etc/os-release
echo "On $PRETTY_NAME"
apt-get update -qq
apt-get install -y -qq "$1"/*.deb > /dev/null
sleektwin-cli --version
# There is no real screen here.
apt-get install -y -qq --no-install-recommends desktop-file-utils imagemagick xdotool xvfb > /dev/null
desktop-file-validate /usr/share/applications/sleektwin.desktop

Xvfb :7 -screen 0 1440x900x24 > /dev/null 2>&1 &
export DISPLAY=:7
sleep 2
sleektwin &
app=$!
for _ in $(seq 60); do
    window=$(xdotool search --onlyvisible --name '^SleekTwin$' | head -1 || true)
    [ -n "$window" ] && break
    sleep 0.5
done
[ -n "$window" ] || { echo "::error::The app has no window."; exit 1; }
# An empty window has very few colors. The picture is the one of the window: the screen has another format here.
for _ in $(seq 30); do
    sleep 1
    import -window "$window" "$2/window.png"
    colors=$(identify -format %k "$2/window.png")
    [ "$colors" -gt 100 ] && break
done
kill -0 "$app" || { echo "::error::The app has stopped by itself."; exit 1; }
[ "$colors" -gt 100 ] || { echo "::error::The window is empty: $colors colors."; exit 1; }
cat "$HOME/.cache/sleektwin/last-version.json"
kill "$app"

apt-get remove -y -qq sleektwin > /dev/null
[ ! -e /usr/bin/sleektwin ] && [ ! -e /usr/share/applications/sleektwin.desktop ]
[ -e "$HOME/.cache/sleektwin/last-version.json" ]
echo "::notice title=Package::Installed, opened and removed on $PRETTY_NAME, with $colors colors on screen."
