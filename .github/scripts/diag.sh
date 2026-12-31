#!/usr/bin/env bash
# Temporary: see diag.yml.
export DEBIAN_FRONTEND=noninteractive HOME=/root
apt-get update -qq
apt-get install -y -qq /packages/*.deb > /dev/null 2>&1
apt-get install -y -qq --no-install-recommends imagemagick xdotool xvfb openbox vulkan-tools mesa-utils x11-utils fonts-dejavu-core > /dev/null 2>&1
dpkg -l | grep -E 'mesa-vulkan|libgl1-mesa-dri|xvfb|libvulkan1|libllvm' | awk '{print $2, $3}'
Xvfb :7 -screen 0 1440x900x24 > /tmp/xvfb.log 2>&1 &
export DISPLAY=:7
sleep 2
vulkaninfo --summary 2>&1 | grep -E 'deviceName|driverInfo|apiVersion|ERROR' | head
glxinfo -B 2>&1 | grep -E 'renderer|version' | head -4

try() {
    name=$1
    shift
    env "$@" sleektwin > /tmp/app.log 2>&1 &
    app=$!
    sleep 12
    window=$(xdotool search --onlyvisible --name '^SleekTwin$' | head -1)
    import -window root /tmp/root.png
    [ -n "$window" ] && import -window "$window" /tmp/window.png
    echo "== $name: window '$window', screen $(identify -format %k /tmp/root.png) colors, window $(identify -format %k /tmp/window.png 2>/dev/null) colors, processor $(ps -o time= -p $app)"
    grep -oE '[^/]*(lvp|gallium|swrast|vulkan|EGL_mesa|GLX_mesa)[^/]*\.so[^ ]*' /proc/$app/maps | sort -u | tr '\n' ' '
    echo
    [ -n "$window" ] && xwininfo -id "$window" | grep -E 'Depth|Map State|Visual Class|geometry' | tr '\n' ' '
    echo
    head -c 700 /tmp/app.log
    kill $app 2> /dev/null
    wait $app 2> /dev/null
    rm -f /tmp/window.png
}
try 'as it is' A=1
try 'as it is, again' A=1
try 'without Vulkan' VK_ICD_FILENAMES=/none VK_DRIVER_FILES=/none
try 'with a folder for the session' XDG_RUNTIME_DIR=/tmp
openbox > /dev/null 2>&1 &
sleep 2
try 'with a window manager' A=1
try 'with a window manager, without Vulkan' VK_ICD_FILENAMES=/none VK_DRIVER_FILES=/none
exit 0
