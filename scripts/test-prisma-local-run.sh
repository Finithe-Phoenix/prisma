#!/usr/bin/env bash
set -euo pipefail
runner=$(realpath "$(dirname "$0")/prisma-local-run.sh")
test_home=$(mktemp -d)
trap 'rm -rf -- "$test_home"' EXIT
export HOME=$test_home WSL_DISTRO_NAME=Ubuntu-22.04 PATH="$test_home:$PATH"
mkdir "$HOME/prisma"
cat >"$HOME/powershell.exe" <<'MOCK'
#!/usr/bin/env bash
printf "%s\r\n" "$READING"
exit "${QUERY_RC:-0}"
MOCK
chmod +x "$HOME/powershell.exe"
expect_exit() {
  local expected=$1 rc=0
  shift
  "$runner" check "$@" >"$HOME/result" 2>&1 || rc=$?
  [[ $rc == "$expected" ]] || { cat "$HOME/result"; exit 1; }
}
export READING=85
expect_exit 17 bash -c 'echo saved; exit 17'
first=$(sed -n 's/^log=//p' "$HOME/result")
[[ $(cat "$first/exit") == 17 ]]
grep -qx saved "$first/output.log"
check_timing() {
  grep -Eq '^uptime_seconds=[0-9]+[.][0-9]{2}$' "$1/timing"
  grep -Eq '^wall_seconds=-?[0-9]+$' "$1/timing"
  grep -Eq '^clock_jump=[01]$' "$1/timing"
}
check_timing "$first"
expect_exit 0 bash -c '[[ $PWD == "$HOME/prisma" && $CARGO_BUILD_JOBS == 1 && $CMAKE_BUILD_PARALLEL_LEVEL == 1 && $RUST_TEST_THREADS == 1 ]]'
[[ $(cat "$first/exit") == 17 ]]
# Simulate a host resume without altering either system clock.
cat >"$HOME/clock-mock" <<'MOCK'
unset EPOCHSECONDS
EPOCHSECONDS=100
read() {
  builtin read "$@" || return 1
  if [[ $2 == uptime_start ]]; then
    EPOCHSECONDS=3700
  fi
}
MOCK
BASH_ENV="$HOME/clock-mock" expect_exit 0 true
jump=$(sed -n 's/^log=//p' "$HOME/result")
grep -qx 'wall_seconds=3600' "$jump/timing"
grep -qx 'clock_jump=1' "$jump/timing"
[[ $(cat "$jump/exit") == 0 ]]
expect_exit 129 bash -c 'kill -HUP "$PPID"'
interrupted=$(sed -n 's/^log=//p' "$HOME/result")
[[ $(cat "$interrupted/exit") == 129 ]]
check_timing "$interrupted"
READING=86 expect_exit 75 touch "$HOME/started"
blocked=$(sed -n 's/^log=//p' "$HOME/result")
[[ $(cat "$blocked/exit") == 75 ]]
check_timing "$blocked"
READING=unknown expect_exit 75 touch "$HOME/started"
QUERY_RC=1 expect_exit 75 touch "$HOME/started"
WSL_DISTRO_NAME=other expect_exit 64 touch "$HOME/started"
(
  exec 8>>"$HOME/prisma-local-artifacts/build.lock"
  flock -n 8
  expect_exit 75 touch "$HOME/started"
)
[[ ! -e $HOME/started ]]
echo 'Local runner tests passed'
