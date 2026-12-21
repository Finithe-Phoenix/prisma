#!/usr/bin/env bash
set -euo pipefail
runner=$(realpath "$(dirname "$0")/../.github/ci/run-oh-my-posh.sh")
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
export EVENTS="$tmp/events"
mkdir -p "$tmp/bin" "$tmp/lib/wine/aarch64-windows"
printf 'test provider' >"$tmp/lib/wine/aarch64-windows/xtajit64.dll"
cat >"$tmp/bin/wine" <<'MOCK'
#!/usr/bin/env bash
set -euo pipefail
if [[ $1 == wineboot.exe ]]; then
  printf 'boot %s\n' "$WINEPREFIX" >>"$EVENTS"
  [[ $MODE != boot ]] || exit 8
  exit 0
fi
[[ $2 == version && $WINEDLLOVERRIDES == xtajit64=n && $WINEDEBUG == *trace+loaddll* ]]
case $MODE in
  missing) ;;
  builtin) echo '0174:trace:loaddll:build_module Loaded L"C:\\windows\\system32\\xtajit64.dll" at 0000: builtin' >&2 ;;
  *) echo '0174:trace:loaddll:build_module Loaded L"C:\\windows\\system32\\xtajit64.dll" at 0000: native' >&2 ;;
esac
printf 'version\n' >>"$EVENTS"
case $MODE in
  panic) echo 'panic: invalid state' >&2 ;;
  fatal) echo 'fatal error: invalid state' >&2 ;;
  error) echo 'prisma-error: translation-decode' >&2 ;;
  trace) echo 'prisma-trace: morestack-rip=private-test-value' >&2 ;;
  version) echo '30.6.4'; exit 0 ;;
  failed|both) exit 187 ;;
  replaced) echo 'changed' >"$WINEPREFIX/drive_c/windows/system32/xtajit64.dll" ;;
esac
printf '30.6.3\n'
MOCK
cat >"$tmp/bin/wineserver" <<'MOCK'
#!/usr/bin/env bash
set -euo pipefail
printf 'server %s\n' "$1" >>"$EVENTS"
if [[ $MODE == stop && $1 == -k ]]; then exit 7; fi
if [[ ( $MODE == wait || $MODE == both ) && $1 == -w ]]; then exit 9; fi
MOCK
chmod +x "$tmp/bin/wine" "$tmp/bin/wineserver"
check_case() {
  local mode=$1 expected=$2 count=$3 result=0
  : >"$EVENTS"
  MODE="$mode" bash -c 'source "$1"; run_posh_cycles "$2" fixture.exe' \
    bash "$runner" "$tmp" >"$tmp/output" 2>&1 || result=$?
  if [[ $result != "$expected" ]]; then
    echo "$mode expected $expected got $result" >&2
    exit 1
  fi
  [[ $(grep -c '^server -k$' "$EVENTS") == "$count" ]]
  [[ $(grep -c '^server -w$' "$EVENTS") == "$count" ]]
  [[ $(grep '^boot ' "$EVENTS" | sort -u | wc -l) == "$count" ]]
  while read -r event prefix; do
    if [[ $event == boot ]]; then [[ ! -e $prefix ]]; fi
  done <"$EVENTS"
  if grep -Fq 'private-test-value' "$tmp/output"; then exit 1; fi
}
check_case success 0 3
check_case missing 1 1
check_case builtin 1 1
check_case panic 1 1
check_case fatal 1 1
check_case stop 7 1
check_case trace 1 1
check_case error 1 1
check_case version 1 1
check_case failed 187 1
check_case both 187 1
check_case boot 8 1
check_case replaced 1 1
check_case wait 9 1
echo 'Wine cycle runner tests passed'
