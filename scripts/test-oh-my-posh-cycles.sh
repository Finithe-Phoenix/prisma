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
  wineerr) echo '01ac:err:module:missing entry' >&2 ;;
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
check_case wineerr 1 1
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
printf 'Prisma provider' >"$tmp/provider.dll"
for mode in success both boot; do
  evidence="$tmp/$mode"
  mkdir "$evidence"
  result=0
  MODE="$mode" bash -c 'source "$1"; run_posh_cycles "$2" fixture.exe "$2/provider.dll" "$3"' \
    bash "$runner" "$tmp" "$evidence" >"$tmp/output" 2>&1 || result=$?
  [[ $result == "$(cat "$evidence/result.exit")" ]]
  case $mode in
    success)
      [[ $result == 0 ]]
      for i in 1 2 3; do
        for f in init launch stop wait; do grep -qx 0 "$evidence/$i.$f.exit"; done
        printf '30.6.3\n' | cmp - "$evidence/$i.stdout"
        grep -q ': native' "$evidence/$i.stderr"
        grep -qx 'processes=0 fds=0 maps=0' "$evidence/$i.after"
        cmp "$evidence/$i.before" "$evidence/$i.after"
        sha256sum "$tmp/provider.dll" | cut -d' ' -f1 | cmp - "$evidence/$i.provider"
      done ;;
    both) [[ $result == 187 && $(cat "$evidence/1.wait.exit") == 9 && ! -f $evidence/2.before ]] ;;
    boot) [[ $result == 8 && ! -f $evidence/1.launch.exit ]] ;;
  esac
done
checker=$(realpath "$(dirname "$0")/check-wine-results.sh")
evidence="$tmp/success"
printf '0\n' >"$evidence/kit.exit"
(cd "$tmp" && cp provider.dll xtajit64.dll && sha256sum xtajit64.dll > inputs.sha256)
echo '{}' >"$tmp/prisma-wine-build.json"
cp "$tmp/inputs.sha256" "$tmp/prisma-wine-build.json" "$evidence/"
bash "$checker" "$tmp" "$evidence"
for field in 1.provider 2.launch.exit 3.stdout 3.stderr 1.after 1.start kit.exit inputs.sha256; do
  cp "$evidence/$field" "$tmp/original"
  echo 'corrupt' >"$evidence/$field"
  if bash "$checker" "$tmp" "$evidence" >"$tmp/output" 2>&1; then
    echo "accepted invalid evidence for $field" >&2
    exit 1
  fi
  cp "$tmp/original" "$evidence/$field"
done
echo 'Wine cycle runner tests passed'
