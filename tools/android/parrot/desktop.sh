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
export XDG_MENU_PREFIX=xfce-
export PRISMA_DESKTOP="${6:-xfce}"
if [ "$PRISMA_DESKTOP" = plasma ]; then
    export XDG_CONFIG_HOME=/root/.config/prisma-plasma XDG_CURRENT_DESKTOP=KDE
    export QT_QPA_PLATFORMTHEME=kde XDG_MENU_PREFIX=plasma- KDE_FULL_SESSION=true KDE_SESSION_VERSION=6 QT_QPA_PLATFORM=xcb
    export QT_X11_NO_MITSHM=1 QT_QUICK_BACKEND=software KWIN_COMPOSE=N
    mkdir -p "$XDG_CONFIG_HOME"
    if [ ! -f "$XDG_CONFIG_HOME/kwinrc" ]; then
        printf '%s\n' '[Compositing]' 'Enabled=false' >"$XDG_CONFIG_HOME/kwinrc"
    fi
    if [ ! -f "$XDG_CONFIG_HOME/kdeglobals" ]; then
        printf '%s\n' '[General]' 'ColorScheme=BreezeDark' '[Icons]' 'Theme=breeze-dark' >"$XDG_CONFIG_HOME/kdeglobals"
    fi
    # KColorScheme and the Qt palette must agree on foreground and background.
    colors=/usr/share/color-schemes/BreezeDark.colors
    globals="$XDG_CONFIG_HOME/kdeglobals"
    if [ -f "$colors" ] && grep -qx 'ColorScheme=BreezeDark' "$globals" &&
       ! grep -q '^\[Colors:' "$globals"; then
        {
            cat "$globals"
            echo
            sed '/^\[General\]/,$d' "$colors"
            sed -n '/^\[WM\]/,$p' "$colors"
        } >"$globals.new"
        mv "$globals.new" "$globals"
    fi
else
    panel="$XDG_CONFIG_HOME/xfce4/xfconf/xfce-perchannel-xml/xfce4-panel.xml"
    mkdir -p "$(dirname "$panel")"
    if [ ! -f "$panel" ]; then
        cp /etc/xdg/xfce4/panel/default.xml "$panel"
    fi
fi
mkdir -p "$XDG_RUNTIME_DIR" /tmp/.X11-unix
chmod 700 "$XDG_RUNTIME_DIR"
# A launcher inside this display can only request HTTPS navigation.
mkdir -p "$XDG_RUNTIME_DIR/bin" "$XDG_RUNTIME_DIR/share/xfce4/helpers" \
    "$XDG_RUNTIME_DIR/share/applications" "$XDG_CONFIG_HOME/xfce4"
export PATH="$XDG_RUNTIME_DIR/bin:$PATH"
export XDG_DATA_DIRS="$XDG_RUNTIME_DIR/share:/usr/local/share:/usr/share"
export BROWSER=prisma-web
cat >"$XDG_RUNTIME_DIR/bin/prisma-web" <<'WEB'
#!/usr/bin/python3
import os, sys, tempfile
from urllib.parse import urlsplit

url = sys.argv[1] if len(sys.argv)>1 else "https://www.google.com/"
if url.startswith("http://"):
    url = "https://" + url[7:]
try:
    parsed = urlsplit(url)
    if (len(url.encode()) > 4096 or parsed.scheme != "https" or not parsed.hostname
            or parsed.username is not None or parsed.port not in (None, 443)
            or any(ord(ch) < 33 or ch == chr(92) for ch in url)):
        sys.exit(1)
except ValueError:
    sys.exit(1)
directory = os.environ["XDG_RUNTIME_DIR"]
with tempfile.NamedTemporaryFile(dir=directory,delete=False) as output:
    output.write(url.encode())
os.replace(output.name, directory + "/web.request")
WEB
chmod 700 "$XDG_RUNTIME_DIR/bin/prisma-web"
cat >"$XDG_RUNTIME_DIR/share/xfce4/helpers/prisma-web.desktop" <<'HELPER'
[Desktop Entry]
Version=1.0
Type=X-XFCE-Helper
Name=Prisma Web
Icon=web-browser
X-XFCE-Binaries=prisma-web;
X-XFCE-Category=WebBrowser
X-XFCE-Commands=%B;
X-XFCE-CommandsWithParameter=%B "%s";
HELPER
cat >"$XDG_RUNTIME_DIR/share/applications/prisma-web.desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=Prisma Web
Icon=web-browser
Exec=prisma-web %u
Categories=Network;WebBrowser;
MimeType=x-scheme-handler/http;x-scheme-handler/https;
DESKTOP
if [ "$PRISMA_DESKTOP" = plasma ]; then
    sed -i 's/^Icon=web-browser$/Icon=internet-web-browser/' "$XDG_RUNTIME_DIR/share/applications/prisma-web.desktop"
fi
helpers="$XDG_CONFIG_HOME/xfce4/helpers.rc"
if ! grep -q '^WebBrowser=' "$helpers" 2>/dev/null; then
    echo 'WebBrowser=prisma-web' >>"$helpers"
fi
if [ ! -e "$XDG_CONFIG_HOME/mimeapps.list" ]; then
    printf '%s\n' '[Default Applications]' 'x-scheme-handler/http=prisma-web.desktop' \
        'x-scheme-handler/https=prisma-web.desktop' >"$XDG_CONFIG_HOME/mimeapps.list"
fi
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
    if [ "$width" -ge 2400 ]; then export GDK_SCALE=2 QT_SCALE_FACTOR=2; fi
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
gpu="$XDG_RUNTIME_DIR/gpu.txt"
rm -f "$gpu"
if [ "${7:-}" = virgl ]; then
    export VTEST_SOCKET_NAME="$XDG_RUNTIME_DIR/virgl.sock" GALLIUM_DRIVER=virpipe
    # GLX probes can fail X_GetImage on an unmapped window even with a
    # working renderer. Only accept a positive result on the X11 platform.
    if ! timeout -k 1 8 eglinfo -B -p x11 >"$gpu" 2>&1 ||
       ! grep -qi "^OpenGL .*renderer: virgl" "$gpu"; then
        unset VTEST_SOCKET_NAME GALLIUM_DRIVER
    else
        touch "$XDG_RUNTIME_DIR/virgl.ready"
    fi
fi
dbus-run-session -- bash -c '
set -eu
if [ "$PRISMA_DESKTOP" = plasma ]; then
    # This lightweight session has no startplasma helper to build KService.
    kbuildsycoca6 || true
    if [ ! -e "$XDG_CONFIG_HOME/.prisma-defaults" ]; then
        kwriteconfig6 --file kwinrc --group org.kde.kdecoration2 --key library org.kde.breeze
        kwriteconfig6 --file kdeglobals --group General --key BrowserApplication prisma-web.desktop
        kwriteconfig6 --file plasmarc --group Theme --key name breeze-dark
        touch "$XDG_CONFIG_HOME/.prisma-defaults"
    fi
    panel="$XDG_CONFIG_HOME/plasma-org.kde.plasma.desktop-appletsrc"
    if [ -e "$panel" ] && [ ! -e "$XDG_CONFIG_HOME/.prisma-panel" ]; then
        sed -i "s|^launchers=applications:systemsettings\.desktop,applications:org\.kde\.discover\.desktop$|launchers=applications:prisma-web.desktop,applications:org.kde.dolphin.desktop,applications:org.kde.konsole.desktop|" "$panel"
        touch "$XDG_CONFIG_HOME/.prisma-panel"
    fi
    /usr/lib/aarch64-linux-gnu/libexec/kglobalacceld &
    kwin_x11 --replace &
    wm=$!
    plasmashell &
    shell=$!
    sleep 1
    kill -0 "$shell"
    if [ -e /usr/share/backgrounds/echo.jpg ] && [ ! -e "$XDG_CONFIG_HOME/.echo" ]; then
        (
            for ((i=0;i<25;i++)); do
                if wmctrl -lx 2>/dev/null | grep -q plasmashell; then
                    if plasma-apply-wallpaperimage /usr/share/backgrounds/echo.jpg; then
                        touch "$XDG_CONFIG_HOME/.echo"
                        break
                    fi
                fi
                sleep 1
            done
        ) </dev/null &
    fi
    if ! kill -0 "$wm" 2>/dev/null; then xfwm4 --compositor=off & fi
else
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
fi
python3 -c "$PRISMA_INPUT" "$PRISMA_OPEN"
kill $(jobs -p) 2>/dev/null || true
wait || true
' <&0 &
session=$!
# A dead X server must not leave a responsive command pipe and frozen pixels.
wait -n "$session" "$server"
