#!/usr/bin/env bash
# Export the pinned local BuildKit result into a private WSL staging directory.
set -euo pipefail
umask 077
cd "$HOME/prisma"
[[ $(pwd -P) == "$HOME/prisma" && $WSL_DISTRO_NAME == Ubuntu-22.04 ]]
if [[ $# != 0 && ( $# != 1 || $1 != --build ) ]]; then
  echo "usage: $0 [--build]" >&2
  exit 64
fi
if [[ ! -e /proc/$$/fd/9 || ! /proc/$$/fd/9 -ef "$HOME/prisma-local-artifacts/build.lock" ]]; then
  exec scripts/prisma-local-run.sh wine-export bash scripts/export-wine-arm64.sh "$@"
fi
docker_cli=(docker.exe --host npipe:////./pipe/dockerDesktopLinuxEngine)
args=(--progress=rawjson --build-arg WINE_JOBS=4)
wrapper=(python3 -B scripts/wine_cache_export.py)
if [[ $# == 1 ]]; then
  available=$(powershell.exe -NoProfile -NonInteractive -Command \
    '(Get-CimInstance Win32_OperatingSystem -ErrorAction Stop).FreePhysicalMemory' </dev/null | tr -d '\r')
  if [[ ! $available =~ ^[0-9]+$ ]] || (( available < 6 * 1024 * 1024 )); then
    echo 'Insufficient physical RAM for a fresh Wine build' >&2
    exit 75
  fi
  args=(--progress=plain --build-arg WINE_JOBS=1)
  wrapper=()
else
  # Only replay the existing four-job build graph when its final layers exist.
  cache=$("${docker_cli[@]}" buildx du --format '{{.Description}}' </dev/null)
  grep -Fq '[artifact 1/1] COPY --from=build /staging/ /' <<<"$cache"
  grep -Fq '/tmp/wine-build.log' <<<"$cache"
  grep -Fq '/tmp/rtl-user-thread-start.disasm' <<<"$cache"
fi
wine=third_party/wine
file=docker/Dockerfile.wine-arm64
patch=third_party/wine-prisma/patches/0001-prisma-no-preload-reserve.patch
revision=$(git rev-parse HEAD:third_party/wine)
[[ $(git -C "$wine" rev-parse HEAD) == "$revision" ]]
git diff --quiet HEAD -- "$file" "$patch" "$wine"
git -C "$wine" apply --check "$PWD/$patch"
version=$(git -C "$wine" show HEAD:VERSION | sed 's/^Wine version //')
[[ $version == 11.14 ]]
base="$HOME/prisma-local-artifacts"
stage=$(mktemp -d "$base/.wine-export.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
ctx="$stage/context"
out="$stage/output"
mkdir "$ctx" "$out"
# Preserve the modes of the Docker context used by the pinned build.
(
  umask 022
  git -C "$wine" archive --format=tar.gz "$revision" >"$ctx/wine-source.tar.gz"
  git -C "$wine" grep --threads=1 -Il -e . HEAD -- | cut -d: -f2- >"$ctx/wine-text-files.txt"
  git show "HEAD:$file" >"$ctx/Dockerfile"
  git show "HEAD:$patch" >"$ctx/wine-prisma-no-preload-reserve.patch"
)
sha256sum "$ctx/"*
tar -C "$ctx" -cf - . | timeout -k 15s 5400s "${wrapper[@]}" "${docker_cli[@]}" buildx build \
  --platform linux/arm64 --build-arg WINE_VERSION="$version" \
  "${args[@]}" --output type=tar,dest=- - | tar --no-same-owner -C "$out" -xf -
cmp "$ctx/Dockerfile" "$file"
cmp "$ctx/wine-prisma-no-preload-reserve.patch" "$patch"
[[ $(git rev-parse HEAD:third_party/wine) == "$revision" ]]
# Only a fresh, successfully exported tree may receive a manifest.
PYTHONPATH=scripts python3 -B - "$out" <<'PY'
import json
import sys
from pathlib import Path
from wine_artifact import MANIFEST, inspect_baseline

root = Path(sys.argv[1])
baseline = inspect_baseline(root)
with (root / MANIFEST).open("x", encoding="utf-8") as stream:
    json.dump(baseline, stream, indent=2)
    stream.write("\n")
PY
python3 -B scripts/wine_artifact.py "$out"
dest="$base/wine-$version-${stage##*.}"
mv -Tn "$out" "$dest"
[[ ! -e $out ]]
echo "artifact=$dest"
