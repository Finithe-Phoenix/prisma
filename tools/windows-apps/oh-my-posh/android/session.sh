#!/system/bin/sh
# Run inside a fresh mktemp directory with the verified kit and the private server.
set -eu
umask 077
root=$(pwd -P)
echo "$root" | grep -Eq '^/data/local/tmp/prisma\.[a-zA-Z0-9]{8}$' || exit 64
[ "$(uname -m)" = aarch64 ] && [ "$(id -u)" = 2000 ] || exit 69
out=$(mktemp -d "$root/results.XXXXXXXX")
echo "evidence=$out"
trap 'echo $? > "$out/result.exit"' EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
sha256sum -c inputs.sha256 > "$out/verified"
cp inputs.sha256 prisma-wine-build.json "$out/"
getprop ro.product.model > "$out/model"
getprop ro.build.version.sdk > "$out/api"
getconf PAGE_SIZE > "$out/pagesize"
uname -smr > "$out/kernel"
printf '30.6.3\n' > "$out/expected"
# The private console profile omits the Wine Bluetooth driver (no BlueZ).
grep -iq '^winebth.inf,' opt/prisma-wine/share/wine/wine.inf
sed '/^winebth.inf,/d' opt/prisma-wine/share/wine/wine.inf > "$out/console.inf"
cmp share/wine/wine.inf "$out/console.inf"
sha256sum share/wine/wine.inf launch bin/private-server bin/wine lib/wine/aarch64-unix/* glibc/* > "$out/runtime.sha256"
export HOME="$root/home" USER=prisma LOGNAME=prisma LC_ALL=C
export WINELOADERNOEXEC=1 PRISMA_WINE_NO_PRELOAD_RESERVE=1 GOMAXPROCS=1 GODEBUG=asyncpreemptoff=1
export LD_LIBRARY_PATH="$root/glibc:$root/lib/wine/aarch64-unix"
# Restrict inspection to processes owned by this shell UID and this prefix.
idle() {
    local f proc name
    for f in /proc/[0-9]*/environ; do
        proc=${f%/environ}
        [ -r "$proc/comm" ] || continue
        read -r name < "$proc/comm" 2>/dev/null || continue
        case "$name" in wine*|*.exe*|private-server|launch|*oh-my-posh*) ;; *) continue ;; esac
        [ -r "$f" ] || continue
        case "${f%/environ}" in "/proc/$$") continue ;; esac
        if grep -Fzxq "WINEPREFIX=$prefix" "$f" 2>/dev/null; then
            echo "live process in $prefix" >&2
            return 1
        fi
    done
    echo 'processes=0 fds=0 maps=0'
}

new_prefix() {
    prefix=$(mktemp -d "$root/prefix.XXXXXXXX")
    dll=$prefix/drive_c/windows/system32/xtajit64.dll
    idle > "$1"
    mkdir -p "$prefix/drive_c/windows/system32" "$prefix/dosdevices"
    ln -s ../drive_c "$prefix/dosdevices/c:"
    ln -s "$root" "$prefix/dosdevices/z:"
    cp xtajit64.dll "$dll"
}
