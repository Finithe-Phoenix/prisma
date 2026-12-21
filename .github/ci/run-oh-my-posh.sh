#!/usr/bin/env bash
set -euo pipefail

# Keep each prefix inside our own temporary directory. Never remove an
# inherited prefix or reuse a server left over from a previous run.
run_posh_cycles() (
  set -euo pipefail
  local fixture=$2 runtime_dir cycle status check
  local wine="$1/bin/wine" server="$1/bin/wineserver"
  local provider="$1/lib/wine/aarch64-windows/xtajit64.dll"
  runtime_dir=$(mktemp -d /tmp/prisma-phase1.XXXXXX)
  export WINEPREFIX=""
  cleanup_prefix() {
    [[ -n "$WINEPREFIX" ]] || return 0
    local result=0
    timeout -k 2s 10s "$server" -k || result=$?
    timeout -k 2s 10s "$server" -w || result=$?
    WINEPREFIX=""
    return "$result"
  }
  cleanup_runtime() {
    local result=$?
    local cleanup_status=0
    cleanup_prefix || cleanup_status=$?
    if ((result == 0)); then result=$cleanup_status; fi
    rm -rf -- "$runtime_dir"
    exit "$result"
  }
  trap cleanup_runtime EXIT
  printf '30.6.3\n' >"$runtime_dir/expected.stdout"
  for cycle in 1 2 3; do
    WINEPREFIX="$runtime_dir/prefix-$cycle"
    local system32="$WINEPREFIX/drive_c/windows/system32"
    mkdir -p "$system32"
    cp "$provider" "$system32/xtajit64.dll"
    timeout --kill-after=10s 150s "$wine" wineboot.exe --init
    cmp "$provider" "$system32/xtajit64.dll"

    local stdout_file="$runtime_dir/cycle-$cycle.stdout"
    local stderr_file="$runtime_dir/cycle-$cycle.stderr"
    # The pinned guest took over 350 s on two virtual CPUs under QEMU.
    status=0
    WINEDEBUG=err+all,warn+all,trace+loaddll WINEDLLOVERRIDES=xtajit64=n \
      timeout --kill-after=10s 900s \
      "$wine" "$fixture" version >"$stdout_file" 2>"$stderr_file" || status=$?

    printf 'cycle=%s exit=%s\n' "$cycle" "$status"
    printf 'cycle=%s stdout-begin\n' "$cycle"
    cat "$stdout_file"
    printf 'cycle=%s stdout-end\n' "$cycle"
    check=0
    grep -aEq 'prisma-(trace:|progress|failure)' "$stderr_file" || check=$?
    if ((check != 1)); then
      echo 'Unexpected provider trace or unreadable stderr. Output withheld.' >&2
      exit 1
    fi
    printf 'cycle=%s stderr-begin\n' "$cycle"
    cat "$stderr_file"
    printf 'cycle=%s stderr-end\n' "$cycle"
    if ((status != 0)); then exit "$status"; fi
    cmp "$runtime_dir/expected.stdout" "$stdout_file"
    check=0
    grep -aiEq 'prisma-error:|fatal error:|panic:' "$stderr_file" || check=$?
    if ((check != 1)); then exit 1; fi
    # A correct version alone cannot establish which provider ran.
    grep -aiEq 'trace:loaddll:.*loaded.*[\\/]xtajit64\.dll".*: native[[:space:]]*$' "$stderr_file"
    cmp "$provider" "$system32/xtajit64.dll"
    cleanup_prefix
  done
)

if [[ ${BASH_SOURCE[0]} == "$0" ]]; then
  test "${WINEPREFIX:?WINEPREFIX must be set}" = /tmp/prisma-prefix
  run_posh_cycles /opt/prisma-wine /opt/prisma-fixtures/oh-my-posh.exe
fi
