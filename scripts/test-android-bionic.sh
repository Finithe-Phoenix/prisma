#!/usr/bin/env bash
# Exercise the Android-target CLI under user-mode QEMU without a system image.
# This cannot test ART, JNI, Android permissions or a physical device.
set -euo pipefail
umask 077
ulimit -c 0
: "${ANDROID_HOME:?set ANDROID_HOME to the Linux SDK}"
qemu=${QEMU_AARCH64:-qemu-aarch64-static}
command -v "$qemu" >/dev/null
apk=${1:-android/app/build/outputs/apk/probe/prisma-arm64-probe.apk}
stage=$(mktemp -d "$HOME/prisma-local-artifacts/bionic.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
fixture="$stage/oh-my-posh.exe"
"$ANDROID_HOME/build-tools/34.0.0/apksigner" verify "$apk"
python3 - "$apk" "$fixture" <<'PY'
from pathlib import Path
import sys
from zipfile import ZipFile

with ZipFile(sys.argv[1]) as archive:
    exe = archive.getinfo("assets/oh-my-posh.exe")
    if exe.file_size != 14_691_080:
        raise SystemExit("wrong fixture size")
    Path(sys.argv[2]).write_bytes(archive.read(exe))
PY
python3 -B tools/windows-apps/oh-my-posh/validate_fixture.py --require-artifact --artifact "$fixture"
# The CLI never calls Android framework APIs. Drop unused shared libraries only
# for this executable. Any live dependency on them must fail at link time.
cat > "$stage/link-static" <<'LINK'
#!/usr/bin/env bash
set -eu
args=()
for arg in "$@"; do
    case "$arg" in
        -Wl,-Bdynamic|-landroid|-llog|-no-pie) continue ;;
    esac
    args+=("$arg")
done
exec "$CC_aarch64_linux_android" -static "${args[@]}"
LINK
chmod +x "$stage/link-static"
ndk="$ANDROID_HOME/ndk/29.0.14206865/toolchains/llvm/prebuilt/linux-x86_64/bin"
export CC_aarch64_linux_android=$ndk/aarch64-linux-android29-clang
export CXX_aarch64_linux_android=$ndk/aarch64-linux-android29-clang++
export AR_aarch64_linux_android=$ndk/llvm-ar
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$CC_aarch64_linux_android
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
export CARGO_PROFILE_DEV_DEBUG=0
cargo +stable rustc --locked -j1 --manifest-path shell/Cargo.toml -p prisma-android \
    --target aarch64-linux-android --bin prisma-arm64-probe -- \
    -C linker="$stage/link-static" -C relocation-model=static
bin=shell/target/aarch64-linux-android/debug/prisma-arm64-probe
"$ndk/llvm-readelf" -d "$bin" > "$stage/dynamic"
if grep NEEDED "$stage/dynamic"; then exit 1; fi
for cycle in 1 2 3; do
    echo "source=qemu-bionic cycle=$cycle"
    timeout 90s "$qemu" "$bin" > "$stage/control"
    grep -Ex 'REAL\|guest=x86_64-pe\|host=aarch64\|entry=0x140001000\|guest_bytes=12\|arm64_bytes=[1-9][0-9]*\|exit=42\|sha256=25963fe7e707ad83baf3f51a98c1564361fd0518e742c415c9f71a9a971ae6c7' "$stage/control"
    timeout 90s "$qemu" "$bin" --posh "$fixture" > "$stage/posh"
    grep -Fx 'BOOTSTRAP|host=aarch64|instructions=18|stop=before-cpuid|sha256=770c11d133ce635f2412aeb0c1cdd6dd679021eda68beb51213848d8a5c863f6' "$stage/posh"
done
# Corrupt only the private copy. Keep its exact length and PE header intact.
python3 - "$fixture" <<'PY'
import sys
with open(sys.argv[1], "r+b") as f:
    f.seek(-1, 2)
    value = f.read(1)[0]
    f.seek(-1, 2)
    f.write(bytes([value ^ 1]))
PY
status=0
timeout 90s "$qemu" "$bin" --posh "$fixture" > "$stage/invalid" || status=$?
[[ $status == 1 ]]
grep -Fxq 'FAILED|stage=fixture' "$stage/invalid"
echo 'PASS 3 QEMU/Bionic cycles and altered fixture rejection'
