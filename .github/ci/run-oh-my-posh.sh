#!/usr/bin/env bash
set -euo pipefail

# Count only live processes carrying the unique prefix of this invocation.
# Process lists may be restricted on Android. Only report visible processes.
posh_resources() {
  local prefix=$1 proc key pid maps=0 count=0 fds=0
  local -a handles
  for proc in /proc/[0-9]*; do
    [[ -r $proc/comm && -r $proc/environ ]] || continue
    read -r key <"$proc/comm" 2>/dev/null || continue
    case $key in wine*|*.exe|*.exe.so) ;; *) continue ;; esac
    grep -Fzxq "WINEPREFIX=$prefix" "$proc/environ" 2>/dev/null || continue
    pid=${proc##*/}
    [[ $pid != "$BASHPID" ]] || continue
    count=$((count + 1))
    handles=("$proc"/fd/*)
    if [[ -e ${handles[0]} || -L ${handles[0]} ]]; then fds=$((fds + ${#handles[@]})); fi
    if [[ -r $proc/maps ]]; then
      maps=$((maps + $(wc -l <"$proc/maps")))
    fi
  done
  printf 'processes=%s fds=%s maps=%s\n' "$count" "$fds" "$maps"
  ((count == 0))
}

run_posh_cycles() (
  set -euo pipefail
  umask 077
  local fixture=$2 runtime_dir cycle status check evidence
  local wine="$1/bin/wine" server="$1/bin/wineserver"
  local provider=${3:-"$1/lib/wine/aarch64-windows/xtajit64.dll"}
  runtime_dir=$(mktemp -d /tmp/prisma-phase1.XXXXXX)
  evidence=${4:-"$runtime_dir"}
  export WINEPREFIX=""
  cleanup_prefix() {
    [[ -n "$WINEPREFIX" ]] || return 0
    local stop=0 wait_status=0 remaining=0
    timeout -k 2s 10s "$server" -k || stop=$?
    timeout -k 2s 10s "$server" -w || wait_status=$?
    printf '%s\n' "$stop" >"$evidence/$cycle.stop.exit"
    printf '%s\n' "$wait_status" >"$evidence/$cycle.wait.exit"
    posh_resources "$WINEPREFIX" >"$evidence/$cycle.after" || remaining=$?
    WINEPREFIX=""
    if ((stop)); then return "$stop"; fi
    if ((wait_status)); then return "$wait_status"; fi
    return "$remaining"
  }
  cleanup_runtime() {
    local result=$? cleanup_status=0
    cleanup_prefix || cleanup_status=$?
    if ((result == 0)); then result=$cleanup_status; fi
    rm -rf -- "$runtime_dir" || result=1
    if [[ $evidence != "$runtime_dir" ]]; then
      printf '%s\n' "$result" >"$evidence/result.exit"
    fi
    exit "$result"
  }
  trap cleanup_runtime EXIT
  trap 'exit 129' HUP
  trap 'exit 130' INT
  trap 'exit 143' TERM
  printf '30.6.3\n' >"$runtime_dir/expected.stdout"
  for cycle in 1 2 3; do
    WINEPREFIX="$runtime_dir/prefix-$cycle"
    local system32="$WINEPREFIX/drive_c/windows/system32"
    mkdir -p "$system32"
    posh_resources "$WINEPREFIX" >"$evidence/$cycle.before"
    cp "$provider" "$system32/xtajit64.dll"
    status=0
    WINEDEBUG=-all timeout --kill-after=10s 150s "$wine" wineboot.exe --init \
      >"$evidence/$cycle.init.stdout" 2>"$evidence/$cycle.init.stderr" || status=$?
    printf '%s\n' "$status" >"$evidence/$cycle.init.exit"
    if ((status)); then exit "$status"; fi
    cmp "$provider" "$system32/xtajit64.dll"

    local stdout_file="$evidence/$cycle.stdout"
    local stderr_file="$evidence/$cycle.stderr"
    status=0
    cut -d' ' -f1 /proc/uptime >"$evidence/$cycle.start"
    WINEDEBUG=err+all,warn+all,trace+loaddll WINEDLLOVERRIDES=xtajit64=n \
      timeout --kill-after=10s 900s "$wine" "$fixture" version \
      >"$stdout_file" 2>"$stderr_file" || status=$?
    cut -d' ' -f1 /proc/uptime >"$evidence/$cycle.end"
    printf '%s\n' "$status" >"$evidence/$cycle.launch.exit"
    printf 'cycle=%s exit=%s\n' "$cycle" "$status"
    check=0
    grep -aiEq 'prisma-(trace:|progress|failure)' "$stderr_file" || check=$?
    if ((check != 1)); then
      echo 'Unexpected provider trace or unreadable stderr. Output withheld.' >&2
      exit 1
    fi
    if ((status)); then exit "$status"; fi
    cmp "$runtime_dir/expected.stdout" "$stdout_file"
    check=0
    grep -aiEq 'prisma-error:|fatal error:|panic:|:err:' "$stderr_file" || check=$?
    if ((check != 1)); then exit 1; fi
    grep -aiEq 'trace:loaddll:.*loaded.*[\\/]xtajit64\.dll".*: native[[:space:]]*$' "$stderr_file"
    cmp "$provider" "$system32/xtajit64.dll"
    sha256sum "$system32/xtajit64.dll" | cut -d' ' -f1 >"$evidence/$cycle.provider"
    if [[ $evidence == "$runtime_dir" ]]; then
      printf 'cycle=%s stdout-begin\n' "$cycle"
      cat "$stdout_file"
      printf 'cycle=%s stdout-end\n' "$cycle"
      printf 'cycle=%s stderr-begin\n' "$cycle"
      cat "$stderr_file"
      printf 'cycle=%s stderr-end\n' "$cycle"
    fi
    cleanup_prefix
    rm -rf -- "$runtime_dir/prefix-$cycle"
    printf 'cycle=%s clean\n' "$cycle"
  done
)

if [[ ${BASH_SOURCE[0]} == "$0" ]]; then
  test "${WINEPREFIX:?WINEPREFIX must be set}" = /tmp/prisma-prefix
  run_posh_cycles /opt/prisma-wine /opt/prisma-fixtures/oh-my-posh.exe
fi
