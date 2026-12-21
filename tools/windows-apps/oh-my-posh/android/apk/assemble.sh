#!/usr/bin/env bash
# Repackage the local debug build without loading the Windows image into Gradle.
set -euo pipefail
umask 077
a=$(realpath "$1")
bt="$ANDROID_HOME/build-tools/34.0.0"
key="$HOME/.android/debug.keystore"
if [[ -f android/prisma-debug.keystore ]]; then key=android/prisma-debug.keystore; fi
tmp=$(mktemp -d "$a/assemble.XXXXXXXX")
trap 'rm -f -- "$tmp"/{aligned,combined,signed}.apk "$tmp/signed.apk.idsig"; rmdir "$tmp"' EXIT
base=android/app/build/outputs/apk/debug/app-debug.apk
"$bt/aapt" dump badging "$base" > "$a/badging"
grep -F "package: name='dev.prismaemu.app.wine'" "$a/badging"
grep -F "launchable-activity: name='dev.prismaemu.app.WineActivity'" "$a/badging"
if grep -F android.permission.INTERNET "$a/badging"; then exit 1; fi
python3 - "$base" "$a/wine.zip" "$tmp/combined.apk" <<'PY'
import hashlib
import shutil
import sys
import zipfile

with zipfile.ZipFile(sys.argv[1]) as base, zipfile.ZipFile(sys.argv[3], "w", allowZip64=False) as out:
    with open(sys.argv[2], "rb") as payload:
        digest = hashlib.sha256()
        for block in iter(lambda: payload.read(1024 * 1024), b""):
            digest.update(block)
        if digest.hexdigest() != base.read("assets/wine-id.txt").decode().strip():
            raise SystemExit("Incorrect Wine archive")
    for info in base.infolist():
        if info.filename.startswith("META-INF/") and info.filename.endswith((".MF", ".RSA", ".SF")):
            continue
        with base.open(info) as src, out.open(info, "w") as dst:
            shutil.copyfileobj(src, dst, 1024 * 1024)
    out.write(sys.argv[2], "assets/wine.zip", compress_type=zipfile.ZIP_STORED)
PY
"$bt/zipalign" -f 4 "$tmp/combined.apk" "$tmp/aligned.apk"
"$bt/apksigner" sign --ks "$key" --ks-key-alias androiddebugkey --ks-pass pass:android \
    --key-pass pass:android --out "$tmp/signed.apk" "$tmp/aligned.apk"
"$bt/apksigner" verify "$tmp/signed.apk"
"$bt/zipalign" -c 4 "$tmp/signed.apk"
mv "$tmp/signed.apk" "$a/prisma-wine.apk"
sha256sum "$a/prisma-wine.apk"
