#!/usr/bin/env bash
# Produce a private runtime archive. Leave the baseline provider unmodified.
set -euo pipefail
umask 077
if (($# != 3)); then echo "usage: $0 artifact-root prisma-provider guest" >&2; exit 64; fi
root=$(realpath "$1")
provider=$(realpath "$2")
guest=$(realpath "$3")
cd "$(dirname "$0")/.."
python3 -B scripts/wine_artifact.py "$root"
python3 -B tools/windows-apps/oh-my-posh/validate_fixture.py --require-artifact --artifact "$guest"
PYTHONPATH=scripts python3 -B - "$provider" "$root" <<'PY'
import sys
from pathlib import Path
from wine_artifact import DLL, digest, provider_machine

provider = Path(sys.argv[1])
base = Path(sys.argv[2]) / "opt/prisma-wine" / DLL / "xtajit64.dll"
if digest(provider) == digest(base):
    raise SystemExit("Wine baseline cannot serve as the Prisma provider")
print(provider_machine(provider), "20 exports", digest(provider))
PY
if grep -aqE 'prisma-(trace:|progress|failure)' "$provider"; then
  echo 'Rejecting a diagnostic provider' >&2
  exit 1
fi
dir=$(mktemp -d "$HOME/prisma-local-artifacts/posh-kit.XXXXXXXX")
stage="$dir/stage"
mkdir "$stage"
trap 'rm -rf -- "$stage"; rm -f -- "$dir/kit.tmp"' EXIT
cp "$guest" "$stage/guest.exe"
cp "$provider" "$stage/xtajit64.dll"
cp "$root/prisma-wine-build.json" "$stage/"
cp tools/windows-apps/oh-my-posh/{COPYING,fixture.lock.json} "$stage/"
cp .github/ci/run-oh-my-posh.sh "$stage/cycles.sh"
cp scripts/run-wine-kit.sh "$stage/run.sh"
wine=opt/prisma-wine
paths=("$wine"/{bin,lib,share})
(
  cd "$stage"
  sha256sum guest.exe xtajit64.dll cycles.sh run.sh prisma-wine-build.json
  cd "$root"
  sha256sum "$wine"/bin/{wine,wineserver} "$wine"/lib/wine/aarch64-unix/{ntdll.so,wine} \
    "$wine"/lib/wine/aarch64-windows/{ntdll.dll,kernel32.dll,xtajit64.dll}
) >"$stage/inputs.sha256"
(
  cd "$stage"
  sha256sum guest.exe xtajit64.dll cycles.sh run.sh prisma-wine-build.json inputs.sha256 COPYING fixture.lock.json
  cd "$root"
  find "${paths[@]}" -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum
) >"$stage/files.sha256"
cp "$stage/"{inputs.sha256,files.sha256,prisma-wine-build.json} "$dir/"
tar -cf - -C "$stage" . -C "$root" "${paths[@]}" | gzip -1 >"$dir/kit.tmp"
mv "$dir/kit.tmp" "$dir/kit.tar.gz"
(cd "$dir" && sha256sum kit.tar.gz >kit.sha256 && cat kit.sha256)
printf 'kit=%s\n' "$dir"
