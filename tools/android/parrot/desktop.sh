#!/bin/bash
# Input is a tiny line protocol. Only fixed commands can start a program.
set -eu
umask 077
if locale -a | grep -qi '^es_MX'; then export LANG=es_MX.UTF-8; fi
export DISPLAY=:41 XDG_CURRENT_DESKTOP=XFCE XDG_SESSION_TYPE=x11
export XDG_RUNTIME_DIR=/tmp/prisma-ui
export XAUTHORITY="$XDG_RUNTIME_DIR/auth"
export GDK_BACKEND=x11 NO_AT_BRIDGE=1
export XDG_CONFIG_HOME=/root/.config/prisma-xfce LANGUAGE=es
panel="$XDG_CONFIG_HOME/xfce4/xfconf/xfce-perchannel-xml/xfce4-panel.xml"
mkdir -p "$(dirname "$panel")"
if [ ! -f "$panel" ]; then
    cp /etc/xdg/xfce4/panel/default.xml "$panel"
fi
mkdir -p "$XDG_RUNTIME_DIR" /tmp/.X11-unix
chmod 700 "$XDG_RUNTIME_DIR"
touch "$XAUTHORITY"
xauth add "$DISPLAY" . "$(mcookie)"
Xvfb "$DISPLAY" -screen 0 1280x800x24 -nolisten tcp -auth "$XAUTHORITY" \
  -noreset -fbdir "$XDG_RUNTIME_DIR" -extension MIT-SHM &
server=$!
cleanup() {
    kill "$server" 2>/dev/null || true
    wait "$server" 2>/dev/null || true
}
trap cleanup EXIT
for ((i=0;i<80;i++)); do
    kill -0 "$server" || exit 2
    xdpyinfo >/dev/null 2>&1 && break
    sleep .15
done
xdpyinfo >/dev/null
dbus-run-session -- bash -c '
xfwm4 --compositor=off &
xfsettingsd --no-daemon &
xfdesktop &
(
    sleep 2
    props=$(xfconf-query -c xfce4-desktop -l | grep /last-image$ || true)
    if [ ! -f "$XDG_CONFIG_HOME/.background" ]; then
        for prop in ${props:-/backdrop/screen0/monitorscreen/workspace0/last-image}; do
            xfconf-query -c xfce4-desktop -p "$prop" -n -t string -s /usr/share/backgrounds/xfce/xfce-blue.jpg
        done
        touch "$XDG_CONFIG_HOME/.background"
    fi
) &
xfce4-panel --disable-wm-check &
thunar /root &
while IFS= read -r event; do
    IFS=" " read -r action a b <<< "$event"
    case "$action" in
        tap) xdotool mousemove "$a" "$b" click 1 ;;
        menu) xdotool mousemove "$a" "$b" click 3 ;;
        down) xdotool mousemove "$a" "$b" mousedown 1 ;;
        up) xdotool mousemove "$a" "$b" mouseup 1 ;;
        wheel) xdotool click "$a" ;;
        text) xdotool type --delay 1 -- "${event#text }" ;;
        key) xdotool key "$a" ;;
        term) xfce4-terminal --disable-server & ;;
        files) thunar /root & ;;
        shared) thunar /root/Compartido & ;;
        editor) mousepad & ;;
        close) break ;;
    esac
done
kill $(jobs -p) 2>/dev/null || true
'
