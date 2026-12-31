#!/usr/bin/env bash
# Temporary: see diag.yml.
export DEBIAN_FRONTEND=noninteractive HOME=/root XDG_RUNTIME_DIR=/tmp
apt-get update -qq
apt-get install -y -qq /packages/*.deb > /dev/null 2>&1
apt-get install -y -qq --no-install-recommends imagemagick xdotool xvfb vulkan-tools x11-utils fonts-dejavu-core procps gdb > /dev/null 2>&1

screen() { # name, options of Xvfb
    name=$1
    shift
    [ -n "$xvfb" ] && kill $xvfb && wait $xvfb 2> /dev/null
    Xvfb :7 -screen 0 1440x900x24 "$@" > /tmp/xvfb.log 2>&1 &
    xvfb=$!
    sleep 2
    echo "######## screen: $name"
}
count() { import -window "$1" /tmp/p.png; echo "$(identify -format %k /tmp/p.png) colors, middle $(convert /tmp/p.png -crop 1x1+400+300 txt:- | tail -1 | awk '{print $3}')"; }
export DISPLAY=:7

app() { # name, variables
    name=$1
    shift
    env "$@" sleektwin > /tmp/app.log 2>&1 &
    app=$!
    sleep 6
    window=$(xdotool search --onlyvisible --name '^SleekTwin$' | head -1)
    echo "== $name: at first $(count root); depth $(xwininfo -id "$window" | awk '/Depth/{print $2}')"
    xdotool mousemove 60 400; sleep 1; xdotool mousemove 1300 40; sleep 1
    echo "   after the mouse: $(count root)"
    xdotool windowsize "$window" 1200 700; sleep 2
    echo "   after a new size: $(count root)"
    cat /proc/$app/stat | awk '{print "   processor " $14 "+" $15}'
    if [ -n "$STACKS" ]; then
        gdb -p $app -batch -ex 'thread apply all bt 12' 2> /dev/null | grep -E '^Thread|^#' | cut -c1-170 | head -90
    fi
    kill $app 2> /dev/null
    wait $app 2> /dev/null
}
cube() { # name, options
    name=$1
    shift
    vkcube "$@" > /tmp/cube.log 2>&1 &
    cube=$!
    sleep 5
    echo "== vkcube $name: $(count root)"
    head -3 /tmp/cube.log
    kill $cube 2> /dev/null
    wait $cube 2> /dev/null
}
screen 'as it is'
cube 'as it is'
STACKS=1 app 'as it is'
for extension in MIT-SHM Present DRI3 Composite; do
    screen "without $extension" -extension $extension
    cube "without $extension"
    app "without $extension"
done
exit 0
