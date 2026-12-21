#!/system/bin/sh
# Takes hashes provided by the host, only on a new ADB staging directory.
set -eu
umask 077
root=$(pwd -P)
echo "$root" | grep -Eq '^/data/local/tmp/prisma\.[a-zA-Z0-9]{8}$'
test "$(id -u)" = 2000
test "$(uname -m)" = aarch64
test ! -e opt && test ! -e bin && test ! -e lib || exit 64
test "$#" = 2
for hash in "$1" "$2"; do echo "$hash" | grep -Eq '^[0-9a-f]{64}$'; done
printf '%s  kit.tar.gz\n%s  overlay.tar\n' "$1" "$2" | sha256sum -c -
tar xzf kit.tar.gz
sha256sum -c files.sha256 > base-verified.log
tar xf overlay.tar
sha256sum -c overlay.sha256 > overlay-verified.log
test "$(head -c 4 launch | od -An -tx1 | tr -d ' ')" = 7f454c46
chmod 700 launch bin/wine bin/private-server glibc/ld-linux-aarch64.so.1 lib/wine/aarch64-unix/wine
mkdir home
cp -R opt/prisma-wine/share share
sed '/^winebth.inf,/d' opt/prisma-wine/share/wine/wine.inf > share/wine/wine.inf
for arch in aarch64-windows x86_64-windows; do
    ln -s "$root/opt/prisma-wine/lib/wine/$arch" "lib/wine/$arch"
done
HOME="$root/home" LD_LIBRARY_PATH="$root/glibc" "$root/bin/wine" --version
HOME="$root/home" LD_LIBRARY_PATH="$root/glibc" "$root/bin/private-server" --version
