#!/usr/bin/env bash
# Run via scripts/prisma-local-run.sh in the native WSL checkout.
set -euo pipefail
umask 077
if (( $# != 6 )); then
    echo "usage: $0 tablet-build wine-artifact guest.exe xtajit64.dll libprisma_android.so output" >&2
    exit 64
fi
dir=$(dirname "$(realpath "$0")")
b=$(realpath "$1")
art=$(realpath "$2")
a=$(realpath -m "$6")
test "$(git -C third_party/wine rev-parse HEAD)" = 1012f3d99507b80d4869eabf0853567660a7ecbb
git -C third_party/wine diff --quiet HEAD --
python3 -B scripts/wine_artifact.py "$art"
test "$(llvm-readobj-17 --coff-exports "$4" | grep -c '^Export {')" = 20
python3 -B "$dir/test_apk.py"
bash "$dir/native.sh" "$b" "$a/stage"
bash "$dir/test-guest.sh" "$a/stage"
bash "$dir/window-guest.sh" "$a/stage"
cp "$5" "$a/stage/jniLibs/arm64-v8a/libprisma_android.so"
python3 -B "$dir/pack.py" "$art/opt/prisma-wine" "$3" "$4" "$a/wine.zip"
sha256sum "$a/wine.zip" | cut -d' ' -f1 > "$a/stage/assets/wine-id.txt"
(
    cd android
    gradle --offline --no-daemon --max-workers=1 --console=plain -I "$dir/offline.gradle" \
        "-Dorg.gradle.jvmargs=-Xmx1280m -XX:MaxMetaspaceSize=512m -XX:ActiveProcessorCount=2 -Dfile.encoding=UTF-8" \
        -Pkotlin.compiler.execution.strategy=in-process -Pkotlin.incremental=false \
        "-PprismaWineDir=$a/stage" :app:assembleDebug :app:testDebugUnitTest :app:assembleDebugAndroidTest
)
bash "$dir/assemble.sh" "$a"
cp android/app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk "$a/tests.apk"
