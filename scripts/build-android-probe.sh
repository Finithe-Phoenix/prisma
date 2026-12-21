#!/usr/bin/env bash
# Invoke through scripts/prisma-local-run.sh in the native WSL checkout.
set -euo pipefail
umask 077
: "${ANDROID_HOME:?set ANDROID_HOME to the Linux SDK}"
fixture=${1:-$HOME/prisma-local-artifacts/oh-my-posh.exe}
fixtures=tools/windows-apps/oh-my-posh
python3 -B "$fixtures/validate_fixture.py" --require-artifact --artifact "$fixture"
stage=$(mktemp -d "$HOME/prisma-local-artifacts/android-probe.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
mkdir -p "$stage/assets" "$stage/jniLibs/arm64-v8a"
cp "$fixture" "$stage/assets/oh-my-posh.exe"
cp "$fixtures"/{COPYING,fixture.lock.json} "$stage/assets/"
ndk="$ANDROID_HOME/ndk/29.0.14206865/toolchains/llvm/prebuilt/linux-x86_64/bin"
export CC_aarch64_linux_android=$ndk/aarch64-linux-android29-clang
export CXX_aarch64_linux_android=$ndk/aarch64-linux-android29-clang++
export AR_aarch64_linux_android=$ndk/llvm-ar
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$CC_aarch64_linux_android
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
export CARGO_PROFILE_DEV_DEBUG=0
cargo +stable build --locked -j1 --manifest-path shell/Cargo.toml -p prisma-android --target aarch64-linux-android --lib
lib=lib/arm64-v8a/libprisma_android.so
cp shell/target/aarch64-linux-android/debug/libprisma_android.so "$stage/jniLibs/arm64-v8a/"
gradle -p android --no-daemon --max-workers=1 --console=plain \
    "-Dorg.gradle.jvmargs=-Xmx1280m -XX:MaxMetaspaceSize=512m -XX:ActiveProcessorCount=2 -Dfile.encoding=UTF-8" \
    -Pkotlin.compiler.execution.strategy=in-process -Pkotlin.incremental=false \
    "-PprismaProbeDir=$stage" :app:testDebugUnitTest :app:assembleDebug
bt="$ANDROID_HOME/build-tools/34.0.0"
apk=android/app/build/outputs/apk/debug/app-debug.apk
"$bt/apksigner" verify "$apk"
"$bt/aapt" dump badging "$apk" > "$stage/badging"
grep "^package: name='dev.prismaemu.app.probe'" "$stage/badging"
grep -E "^native-code: 'arm64-v8a' *$" "$stage/badging"
if grep -q 'android.permission.INTERNET' "$stage/badging"; then exit 1; fi
python3 - "$apk" "$stage" "$lib" <<'PYTHON'
from pathlib import Path
import struct
import sys
from zipfile import ZIP_STORED, ZipFile

apk, stage, lib = sys.argv[1:]
root = Path(stage)
with ZipFile(apk) as archive:
    if len(set(archive.namelist())) != len(archive.namelist()):
        raise SystemExit("duplicate APK entry")
    for item in ("oh-my-posh.exe", "COPYING", "fixture.lock.json"):
        if archive.read("assets/" + item) != (root / "assets" / item).read_bytes():
            raise SystemExit(f"unexpected APK asset {item}")
    with open(apk, "rb") as raw:
        for entry in archive.infolist():
            if not entry.filename.endswith(".so"):
                continue
            raw.seek(entry.header_offset + 26)
            offset = entry.header_offset + 30 + sum(struct.unpack("<HH", raw.read(4)))
            if entry.compress_type != ZIP_STORED or offset % 16384:
                raise SystemExit(f"unaligned native library {entry.filename}")
            data = archive.read(entry)
            if data[:6] != b"\x7fELF\x02\x01" or struct.unpack_from("<H", data, 18)[0] != 183:
                raise SystemExit("expected AArch64 ELF64")
            phoff = struct.unpack_from("<Q", data, 32)[0]
            size, count = struct.unpack_from("<HH", data, 54)
            loads = [struct.unpack_from("<IIQQQQQQ", data, phoff + i * size) for i in range(count)]
            alignment = [ph[-1] for ph in loads if ph[0] == 1]
            if not alignment or min(alignment) < 16384:
                raise SystemExit(f"unaligned ELF segment {entry.filename}")
    (root / "packed.so").write_bytes(archive.read(lib))
    print("Verified assets and 16 KiB APK/ELF alignment")
PYTHON
"$ndk/llvm-readelf" --dyn-syms --wide "$stage/packed.so" > "$stage/symbols"
for symbol in runExecutionProbe runPoshProbe; do
    grep "Java_dev_prismaemu_app_OrchestratorJni_$symbol$" "$stage/symbols"
done
out=android/app/build/outputs/apk/probe
mkdir -p "$out"
cp "$apk" "$out/prisma-arm64-probe.apk"
sha256sum "$out/prisma-arm64-probe.apk"
