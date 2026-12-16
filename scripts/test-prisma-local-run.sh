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
expect_exit 0 bash -c '[[ $PWD == "$HOME/prisma" && $CARGO_BUILD_JOBS == 1 && $CMAKE_BUILD_PARALLEL_LEVEL == 1 && $RUST_TEST_THREADS == 1 ]]'
[[ $(cat "$first/exit") == 17 ]]
READING=86 expect_exit 75 touch "$HOME/started"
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
