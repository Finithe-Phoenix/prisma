#!/usr/bin/env bash
# Host-side check for the private Android session format (not a Linux kit run).
set -euo pipefail
[[ $# == 2 ]] || { echo "usage: $0 kit-directory results-directory" >&2; exit 64; }
kit=$(realpath "$1")
cd "$2"
cmp "$kit/inputs.sha256" inputs.sha256
cmp "$kit/prisma-wine-build.json" prisma-wine-build.json
cmp verified verified.after
grep -Fxq '770c11d133ce635f2412aeb0c1cdd6dd679021eda68beb51213848d8a5c863f6  guest.exe' inputs.sha256
provider=$(awk '$2=="xtajit64.dll" {print $1}' inputs.sha256)
[[ $provider =~ ^[a-f0-9]{64}$ ]]
grep -Eq '^Linux [^ ]+ aarch64$' kernel
grep -Eq '^(4096|16384)$' pagesize
test "$(cat api)" -ge 29
test -s model
for f in launch bin/private-server glibc/libgcc_s.so.1 glibc/libc.so.6 lib/wine/aarch64-unix/ntdll.so; do
    awk -v f="$f" '$2 == f && length($1) == 64 {n++} END {exit n != 1}' runtime.sha256
done
printf '0\n' | cmp - result.exit
previous=0
for i in 1 2 3; do
    for op in init launch wait; do printf '0\n' | cmp - "$i.$op.exit"; done
    for stage in before after; do
        printf 'processes=0 fds=0 maps=0\n' | cmp - "$i.$stage"
    done
    printf '30.6.3\n' | cmp - "$i.stdout"
    printf '%s\n' "$provider" | cmp - "$i.provider"
    for log in "$i.init.stderr" "$i.stderr"; do
        [[ $(grep -acx 'session guest=0 server=0' "$log") == 1 ]]
        rc=0
        grep -aiEq 'prisma-(error:|trace:|progress|failure)|fatal error:|panic:|wine client error|must be installed|:err:seh:' "$log" || rc=$?
        [[ $rc == 1 ]]
    done
    grep -aiEq 'trace:loaddll:.*loaded.*[\\/]xtajit64\.dll".*: native[[:space:]]*$' "$i.stderr"
    rc=0
    grep -aiq ':err:' "$i.stderr" || rc=$?
    [[ $rc == 1 ]]
    awk '{print $2": OK"}' runtime.sha256 | cmp - "$i.runtime"
    begin=$(cat "$i.start")
    end=$(cat "$i.end")
    [[ $begin =~ ^[0-9]+[.][0-9]+$ && $end =~ ^[0-9]+[.][0-9]+$ ]]
    LC_ALL=C awk -v n="$i" -v a="$begin" -v b="$end" -v p="$previous" 'BEGIN {
        if (a < p || b <= a) exit 1
        printf "cycle=%d version_seconds=%.2f\n", n, b-a
    }'
    previous=$end
done
echo "Verified three Android shell cycles. APK integration requires a separate test."
