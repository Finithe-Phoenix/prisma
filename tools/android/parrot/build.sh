#!/usr/bin/env bash
# Local Linux companion for tests on Android ARM64. Never include the Wine profile.
set -euo pipefail
umask 077
out=$(realpath "$1")
src=$(dirname "$(realpath "$0")")
sdk="$ANDROID_HOME/platforms/android-35/android.jar"
bt="$ANDROID_HOME/build-tools/34.0.0"
work=$(mktemp -d "$out/linux.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
t="$out/term/data/data/com.termux/files/usr"
shell=$(realpath "$src/../../../shell")
ndk="$ANDROID_HOME/ndk/29.0.14206865/toolchains/llvm/prebuilt/linux-x86_64"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$ndk/bin/aarch64-linux-android29-clang"
export CC_aarch64_linux_android="$CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER"
export AR_aarch64_linux_android="$ndk/bin/llvm-ar"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}"
target="${CARGO_TARGET_DIR:-$shell/target}"
cargo +stable build --locked --manifest-path "$shell/Cargo.toml" --target-dir "$target" \
    --target aarch64-linux-android --release -p prisma-system
"$ndk/bin/llvm-strip" --strip-debug -o "$work/libprisma_system.so" \
    "$target/aarch64-linux-android/release/libprisma_system.so"
cd "$work"
mkdir -p classes lib/arm64-v8a
mkdir assets
mv libprisma_system.so lib/arm64-v8a/
cp "$out/parrot.tar.gz" assets/parrot.bin
cp "$src/desktop.sh" "$src/bridge.py" "$src/browser.py" assets/
cp "$t/libexec/virglrenderer/virgl_test_server" lib/arm64-v8a/libpr_virgl.so
cp "$t/libexec/virglrenderer/libvirglrenderer.so" lib/arm64-v8a/
cp "$t/share/doc/virglrenderer"/COPYING-* assets/
cp "$t/bin/proot" lib/arm64-v8a/libpr_launcher.so
cp "$t/libexec/proot/loader" lib/arm64-v8a/libpr_loader.so
cp -L "$t/lib/libandroid-shmem.so" "$t/lib/libtalloc.so" lib/arm64-v8a/
javac -encoding UTF-8 -source 8 -target 8 -bootclasspath "$sdk:$bt/core-lambda-stubs.jar" -d classes "$src"/*.java
"$bt/d8" --min-api 29 --lib "$sdk" --output . classes/dev/prismaemu/linux/*.class
"$bt/aapt" package -f -S "$src/res" -M "$src/AndroidManifest.xml" -I "$sdk" -F base.apk
"$bt/aapt" add base.apk assets/parrot.bin assets/desktop.sh assets/bridge.py assets/browser.py assets/COPYING-* classes.dex lib/arm64-v8a/*.so
python3 - "$out/parrot.tar.gz" <<'CHECK'
from hashlib import sha256
from zipfile import ZipFile
import sys
def digest(stream):
    h = sha256()
    while chunk := stream.read(1024*1024):
        h.update(chunk)
    return h.digest()
with ZipFile("base.apk") as apk, apk.open("assets/parrot.bin") as data, open(sys.argv[1], "rb") as src:
    if digest(data) != digest(src):
        raise SystemExit("Linux image changed in APK")
CHECK
"$bt/zipalign" -f 4 base.apk aligned.apk
"$bt/apksigner" sign --ks "$HOME/.android/debug.keystore" --ks-key-alias androiddebugkey --ks-pass pass:android --key-pass pass:android --out "$out/linux.apk" aligned.apk
"$bt/apksigner" verify "$out/linux.apk"
sha256sum "$out/linux.apk"
