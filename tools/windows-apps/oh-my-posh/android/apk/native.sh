#!/usr/bin/env bash
# Extend an Android private-server build. Only the copied sources are changed.
set -euo pipefail
umask 077
dir=$(dirname "$(realpath "$0")")
src=$PWD/third_party/wine
b=$(realpath "$1")
out=$(realpath -m "$2")
dest="$out/jniLibs/arm64-v8a"
test -f "$b/target/Private.mk"
(cd "$b/stage" && sha256sum --quiet -c overlay.sha256)
mkdir -p "$b/apk-src/"{loader,server,dlls/ntdll/unix,dlls/nsiproxy.sys,dlls/win32u} "$dest" "$out/assets"
for f in loader/main.c server/unicode.c dlls/ntdll/unix/loader.c dlls/nsiproxy.sys/{nsi,ndis}.c dlls/win32u/{driver,dce,message}.c; do
    cp "$src/$f" "$b/apk-src/$f"
done
patch --batch --fuzz=0 -d "$b/apk-src" -p1 < "$dir/runtime.patch"
cp "$dir/prisma_display.h" "$b/apk-src/dlls/win32u/"
patch --batch --fuzz=0 -d "$b/apk-src" -p1 < "$dir/display.patch"
cd "$b/target"
sed -e "s|$src/loader/main.c|$b/apk-src/loader/main.c|g" \
    -e "s|$src/server/unicode.c|$b/apk-src/server/unicode.c|g" \
    -e "s|$src/dlls/ntdll/unix/loader.c|$b/apk-src/dlls/ntdll/unix/loader.c|g" \
    -e "s|$src/dlls/nsiproxy.sys/nsi.c|$b/apk-src/dlls/nsiproxy.sys/nsi.c|g" \
    -e "s|$src/dlls/nsiproxy.sys/ndis.c|$b/apk-src/dlls/nsiproxy.sys/ndis.c|g" \
    -e "s|$src/dlls/win32u/driver.c|$b/apk-src/dlls/win32u/driver.c|g" \
    -e "s|$src/dlls/win32u/dce.c|$b/apk-src/dlls/win32u/dce.c|g" \
    -e "s|$src/dlls/win32u/message.c|$b/apk-src/dlls/win32u/message.c|g" \
    Private.mk > Apk.mk
make -j1 -f Apk.mk server/wineserver loader/wine dlls/ntdll/ntdll.so dlls/nsiproxy.sys/nsiproxy.so dlls/win32u/win32u.so \
    CFLAGS="-O1 -g0 -DPRISMA_PRIVATE_SERVER -I$src/dlls/ntdll/unix -I$src/dlls/nsiproxy.sys -I$src/dlls/win32u"
cp server/wineserver "$dest/libpw_server.so"
cp loader/wine "$dest/libpw_wine.so"
cp dlls/ntdll/ntdll.so "$dest/libpw_ntdll.so"
cp "$b/stage/glibc/ld-linux-aarch64.so.1" "$dest/libpw_ld.so"
ndk="$ANDROID_HOME/ndk/29.0.14206865/toolchains/llvm/prebuilt/linux-x86_64/bin"
"$ndk/aarch64-linux-android29-clang" -DPRISMA_APK -Wall -Wextra -Werror -O2 -fPIE -pie \
    -Wl,-z,max-page-size=16384 "$dir/../launch.c" -o "$dest/libpw_launch.so"
: > "$out/assets/wine-libs.txt"
for f in "$b/stage"/{glibc/lib*,lib/wine/aarch64-unix/*.so}; do
    name=$(basename "$f")
    if [[ "$f" == */glibc/* ]]; then sub=glibc; else sub=lib/wine/aarch64-unix; fi
    file="libpw_${name//./_}.so"
    if [[ $name == ntdll.so ]]; then file=libpw_ntdll.so; else cp "$f" "$dest/$file"; fi
    echo "$sub/$name $file" >> "$out/assets/wine-libs.txt"
done
strings "$dest/libpw_ntdll.so" | grep -Fx PRISMA_ROOT
strings "$dest/libpw_server.so" | grep -Fx PRISMA_NLS
strings "$dest/libpw_wine.so" | grep -Fx libpw_ntdll.so
cp dlls/nsiproxy.sys/nsiproxy.so "$dest/libpw_nsiproxy_so.so"
python3 -B "$dir/android_libc.py" "$dest"
cp "$src/COPYING.LIB" "$out/assets/Wine-LGPL.txt"
cp dlls/win32u/win32u.so "$dest/libpw_win32u_so.so"
