#!/usr/bin/env bash
# Build only Wine's Unix server and ntdll plus the two-process launcher.
set -euo pipefail
umask 077
[[ $# == 3 && $1 =~ ^/data/local/tmp/prisma\.[[:alnum:]]{8}$ ]] || {
    echo "usage: $0 device-workdir wine-artifact glibc-libdir" >&2
    exit 64
}
device=$1
wine=$(realpath "$2")/opt/prisma-wine
lib=$(realpath "$3")
dir=$(dirname "$(realpath "$0")")
src=$PWD/third_party/wine
[[ $(git -C "$src" rev-parse HEAD) == 1012f3d99507b80d4869eabf0853567660a7ecbb ]]
git -C "$src" diff --quiet HEAD --
python3 -B scripts/wine_artifact.py "$2"
: "${CC_ARM64:=aarch64-linux-gnu-gcc}"
: "${LIBGCC_ARM64:?provide the path to ARM64 libgcc_s.so.1}"
mkdir -p shell/target
build=$(mktemp -d "$PWD/shell/target/tablet-wine.XXXXXXXX")
echo "work=$build"
mkdir -p "$build"/{host,target,patch/server,patch/dlls/ntdll/unix}
cp "$src"/server/{request.h,request.c,main.c} "$build/patch/server/"
cp "$src/dlls/ntdll/unix/virtual.c" "$build/patch/dlls/ntdll/unix/"
patch --batch --fuzz=0 -d "$build/patch" -p1 < "$dir/private.patch"
options=(--without-x --disable-tests --without-freetype --without-vulkan --without-wayland --without-alsa --without-gnutls)
cd "$build/host"
"$src/configure" --enable-win64 --without-mingw "${options[@]}" CFLAGS="-O1 -g0"
make -j1 tools/makedep tools/widl/widl
cd "$build/target"
"$src/configure" --host=aarch64-linux-gnu --enable-archs=aarch64,arm64ec,x86_64 \
    --with-mingw=clang "${options[@]}" --with-wine-tools="$build/host" \
    --disable-winebrowser CC="$CC_ARM64" CFLAGS="-O1 -g0" --prefix=/opt/prisma-wine
sed -e "s|$src/server/main.c|$build/patch/server/main.c|g" \
    -e "s|$src/server/request.c|$build/patch/server/request.c|g" \
    -e "s|$src/server/request.h|$build/patch/server/request.h|g" \
    -e "s|$src/dlls/ntdll/unix/virtual.c|$build/patch/dlls/ntdll/unix/virtual.c|g" \
    Makefile > Private.mk
make -j1 -f Private.mk server/wineserver CFLAGS="-O1 -g0 -DPRISMA_PRIVATE_SERVER"
make -j1 -f Private.mk dlls/ntdll/ntdll.so CFLAGS="-O1 -g0 -I$src/dlls/ntdll/unix"
"$CC_ARM64" -Wall -Wextra -Werror -O1 -g0 -static "$dir/launch.c" -o launch

stage=$build/stage
mkdir -p "$stage"/{bin,lib/wine/aarch64-unix,glibc}
cp "$lib"/{ld-linux-aarch64.so.1,libc.so.6,libm.so.6,libdl.so.2,libpthread.so.0,libresolv.so.2} "$stage/glibc/"
cp "$LIBGCC_ARM64" "$stage/glibc/libgcc_s.so.1"
cp "$dir/cycles.sh" "$stage/android-cycles.sh"
cp launch "$dir"/{session,recovery}.sh "$stage/"
cp server/wineserver "$stage/bin/private-server"
cp "$wine/bin/wine" "$stage/bin/"
cp "$wine/lib/wine/aarch64-unix/"{*.so,wine} "$stage/lib/wine/aarch64-unix/"
cp dlls/ntdll/ntdll.so "$stage/lib/wine/aarch64-unix/"
cd "$stage"
for file in bin/private-server bin/wine lib/wine/aarch64-unix/wine; do
    patchelf --set-interpreter "$device/glibc/ld-linux-aarch64.so.1" "$file"
    test "$(patchelf --print-interpreter "$file")" = "$device/glibc/ld-linux-aarch64.so.1"
done
strings bin/private-server | grep -F 'Unexpected private Wine launcher'
sha256sum launch session.sh android-cycles.sh recovery.sh bin/* lib/wine/aarch64-unix/* glibc/* > overlay.sha256
tar cf "$build/overlay.tar" bin glibc lib launch session.sh android-cycles.sh recovery.sh overlay.sha256
sha256sum "$build/overlay.tar"
