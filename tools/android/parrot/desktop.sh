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
# Debian's oosplash requires procfs entries unavailable to the app UID.
# Use the office binary and honor its initial-profile restart once.
if [ -x /usr/lib/libreoffice/program/soffice.bin ]; then
    mkdir -p "$XDG_RUNTIME_DIR/bin"
    cat >"$XDG_RUNTIME_DIR/bin/libreoffice" <<'OFFICE'
#!/bin/sh
office=/usr/lib/libreoffice/program/soffice.bin
"$office" "$@"
rc=$?
if [ "$rc" = 81 ]; then exec "$office" "$@"; fi
exit "$rc"
OFFICE
    chmod 700 "$XDG_RUNTIME_DIR/bin/libreoffice"
    export PATH="$XDG_RUNTIME_DIR/bin:$PATH"
fi
touch "$XAUTHORITY"
xauth add "$DISPLAY" . "$(mcookie)"
width=${2:-1280}
height=${3:-800}
geometry="${width}x${height}x24"
dpi=96
export PRISMA_EDGE=0
if [ "$width" = "$height" ]; then
    export PRISMA_EDGE="$width"
    if [ "$width" -ge 2400 ]; then export GDK_SCALE=2; fi
elif [ "$width" = 1920 ]; then
    dpi=144
fi
Xvfb "$DISPLAY" -screen 0 "$geometry" -dpi "$dpi" -nolisten tcp -auth "$XAUTHORITY" \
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
export PRISMA_OPEN="${1:-}"
export PRISMA_INPUT="$(cat <<'PYTHON'
##BRIDGE##
PYTHON
)"
if [ "$PRISMA_EDGE" != 0 ]; then
    python3 -c "$PRISMA_INPUT" --resize "$4" "$5"
fi
dbus-run-session -- bash -c '
set -eu
setprop() { xfconf-query -c "$1" -p "$2" -n -t "$3" -s "$4"; }
if [ -f /usr/share/themes/Echo/xfwm4/themerc ] && [ ! -e "$XDG_CONFIG_HOME/.echo" ]; then
    setprop xsettings /Net/ThemeName string Echo
    setprop xsettings /Net/IconThemeName string Flat-Remix-Green-Dark
    setprop xsettings /Gtk/FontName string "Cantarell 11"
    setprop xsettings /Gtk/EnableAnimations bool false
    setprop xfwm4 /general/theme string Echo
    setprop xfwm4 /general/title_font string "Cantarell Bold 11"
    setprop xfce4-panel /panels/panel-1/size uint 38
    setprop xfce4-panel /panels/panel-1/icon-size uint 22
    setprop xfce4-panel /panels/panel-2/autohide-behavior uint 0
    setprop xfce4-panel /panels/panel-2/size uint 50
    if [ -f /usr/share/xfce4/panel/plugins/whiskermenu.desktop ]; then
        setprop xfce4-panel /plugins/plugin-1 string whiskermenu
    fi
    if [ -f /usr/share/backgrounds/echo.jpg ]; then
        setprop xfce4-desktop /backdrop/screen0/monitorscreen/workspace0/last-image string /usr/share/backgrounds/echo.jpg
    fi
    touch "$XDG_CONFIG_HOME/.echo"
fi
if [ ! -e "$XDG_CONFIG_HOME/.finder" ]; then
    if [ ! -d "$XDG_CONFIG_HOME/xfce4/panel/launcher-16" ]; then
        shortcut=org.xfce.mousepad.desktop
        if [ -f /usr/share/applications/xfce4-appfinder.desktop ]; then shortcut=xfce4-appfinder.desktop; fi
        xfconf-query -c xfce4-panel -p /plugins/plugin-16/items -n -a -t string -s "$shortcut" || true
    fi
    touch "$XDG_CONFIG_HOME/.finder"
fi
if [ -e "$XDG_CONFIG_HOME/.echo" ]; then
    decoration=Echo
    if [ "${GDK_SCALE:-1}" = 2 ]; then decoration=Echo-hdpi; fi
    current=$(xfconf-query -c xfwm4 -p /general/theme || true)
    case "$current" in
        Echo|Echo-hdpi) setprop xfwm4 /general/theme string "$decoration" ;;
    esac
fi
xfwm4 --compositor=off &
xfsettingsd --no-daemon &
xfdesktop &
xfce4-panel --disable-wm-check &
python3 -c "$PRISMA_INPUT" "$PRISMA_OPEN"
kill $(jobs -p) 2>/dev/null || true
'
