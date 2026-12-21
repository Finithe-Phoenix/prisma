#!/usr/bin/env bash
# Run one command from the native WSL checkout and retain each attempt.
set -euo pipefail
umask 077
if (( $# < 2 )) || [[ ! $1 =~ ^[a-zA-Z0-9_-]+$ ]]; then
  echo "usage: $0 label command [args...]" >&2
  exit 64
fi
label=$1
shift
cd "$HOME/prisma"
if [[ $(pwd -P) != "$HOME/prisma" || ${WSL_DISTRO_NAME:-} != Ubuntu-22.04 ]]; then
  echo 'Expected ~/prisma in Ubuntu-22.04 WSL' >&2
  exit 64
fi
mkdir -p "$HOME/prisma-local-artifacts" "$HOME/prisma-logs"
exec 9>>"$HOME/prisma-local-artifacts/build.lock"
if ! flock -n 9; then
  echo "Prisma local build lock busy" >&2
  exit 75
fi
out=$(mktemp -d "$HOME/prisma-logs/$label.XXXXXXXX")
echo "log=$out"
# WSL wall time can jump after the host resumes. Keep both readings so
# interrupted cycles cannot be mistaken for slow guest execution.
record_exit() {
  local rc=$? finished=$EPOCHSECONDS uptime_end
  printf '%s\n' "$rc" >"$out/exit"
  if read -r uptime_end _ < /proc/uptime; then
    LC_ALL=C awk -v start="$uptime_start" -v end="$uptime_end" \
      -v wall="$((finished - started))" 'BEGIN {
        elapsed = end - start
        delta = wall - elapsed
        printf "uptime_seconds=%.2f\nwall_seconds=%d\n", elapsed, wall
        printf "clock_jump=%d\n", (delta > 2 || delta < -2)
      }' >"$out/timing"
  fi
  return "$rc"
}
started=$EPOCHSECONDS
read -r uptime_start _ < /proc/uptime
trap record_exit EXIT
# A disconnected shell may otherwise report the last successful setup step.
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
# Query host commit, not WSL MemFree or the guest commit limit.
if ! commit=$(timeout 15s powershell.exe -NoProfile -NonInteractive -Command \
  '(Get-CimInstance Win32_PerfFormattedData_PerfOS_Memory -ErrorAction Stop).PercentCommittedBytesInUse' \
  </dev/null 2>"$out/host.stderr" | tr -d '\r'); then
  echo "Cannot read host commit (see $out/host.stderr)" >&2
  exit 75
fi
printf 'Windows commit %s%%\n' "$commit" | tee "$out/memory"
if [[ ! $commit =~ ^[0-9]{1,3}$ ]] || (( 10#$commit > 85 )); then
  echo 'Invalid host reading or Windows commit above 85%' >&2
  exit 75
fi
unset CCACHE_PREFIX DISTCC_HOSTS RUSTC_WRAPPER CARGO_BUILD_RUSTC_WRAPPER
export CARGO_BUILD_JOBS=1 CMAKE_BUILD_PARALLEL_LEVEL=1 CTEST_PARALLEL_LEVEL=1
export RUST_TEST_THREADS=1
set +e
"$@" 2>&1 | tee "$out/output.log"
status=("${PIPESTATUS[@]}")
if (( status[0] != 0 )); then exit "${status[0]}"; fi
exit "${status[1]}"
