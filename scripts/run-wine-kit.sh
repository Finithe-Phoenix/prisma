#!/usr/bin/env bash
# Run inside a private ARM64 glibc userland. The host identifies the device.
set -euo pipefail
umask 077
cd "$(dirname "$0")"
[[ $(uname -m) == aarch64 && -x /lib/ld-linux-aarch64.so.1 && -w /tmp ]] || {
  echo 'Expected AArch64 glibc userland and writable /tmp' >&2
  exit 69
}
export LC_ALL=C
for tool in timeout sha256sum cmp grep cut wc mktemp; do command -v "$tool" >/dev/null; done
out=$(mktemp -d "$PWD/results.XXXXXXXX")
printf 'evidence=%s\n' "$out"
trap 'rc=$?; printf "%s\n" "$rc" >"$out/kit.exit"' EXIT
sha256sum -c --strict --quiet files.sha256
cp inputs.sha256 prisma-wine-build.json "$out/"
uname -smr >"$out/kernel"
getconf PAGESIZE >"$out/pagesize"
export LD_LIBRARY_PATH="$PWD/opt/prisma-wine/lib"
export WINELOADERNOEXEC=1 PRISMA_WINE_NO_PRELOAD_RESERVE=1
export GOMAXPROCS=1 GODEBUG=asyncpreemptoff=1
export HOME="$out/home"
mkdir -m 700 "$HOME"
source ./cycles.sh
run_posh_cycles "$PWD/opt/prisma-wine" "$PWD/guest.exe" "$PWD/xtajit64.dll" "$out"
sha256sum -c --strict --quiet inputs.sha256
printf 'Three Wine cycles passed. Verify host identity separately.\n'
