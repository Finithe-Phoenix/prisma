#!/usr/bin/env bash
# Regression tests on a private copy of a recorded device run.
set -euo pipefail
kit=$(realpath "$1")
evidence=$(realpath "$2")
check=$(dirname "$(realpath "$0")")/check.sh
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cp -R "$evidence/." "$work/"
bash "$check" "$kit" "$work"
reject() {
    local file=$1 value=$2
    printf '%s\n' "$value" > "$work/$file"
    if bash "$check" "$kit" "$work" > /dev/null 2>&1; then
        echo "Unexpected acceptance of $file" >&2
        exit 1
    fi
    cp "$evidence/$file" "$work/$file"
}
reject 1.stdout '30.6.2'
reject 1.launch.exit 139
reject 1.init.exit 1
reject 2.wait.exit 1
reject 2.after 'processes=1 fds=4 maps=20'
reject 2.provider 'wrong'
reject 3.stderr 'session guest=0 server=0'
reject 3.start '0.0'
reject 3.runtime 'changed'
reject kernel 'Linux 6.0 x86_64'
reject result.exit 124
reject 3.stderr "$(cat "$evidence/3.stderr")
0024:err:unexpected"
echo '12 invalid records rejected'
