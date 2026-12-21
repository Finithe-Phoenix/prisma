#!/system/bin/sh
set -eu
. ./session.sh
new_prefix "$out/before"
attempt() {
    local name=$1 limit=$2 operation=$3 status=0
    WINEPREFIX="$prefix" WINEDEBUG=err+all,trace+loaddll WINEDLLOVERRIDES=xtajit64=n \
        timeout -k 5s "$limit" ./launch "$operation" > "$out/$name.stdout" 2> "$out/$name.stderr" || status=$?
    echo "$status" > "$out/$name.exit"
    echo "$name=$status"
    WINEPREFIX="$prefix" timeout -k 2s 15s bin/private-server -w
    idle > "$out/$name.after"
    cmp xtajit64.dll "$dll"
}
attempt init 150s init
test "$(cat "$out/init.exit")" = 0
test ! -e "$prefix/drive_c/oh-my-posh.exe"
attempt missing 60s version
grep -Eq '^session guest=[1-9][0-9]* server=0$' "$out/missing.stderr"
test "$(cat "$out/missing.exit")" != 0
test ! -s "$out/missing.stdout"
cp guest.exe "$prefix/drive_c/oh-my-posh.exe"
attempt cancel 4s version
test "$(cat "$out/cancel.exit")" = 124
test ! -s "$out/cancel.stdout"
attempt recovery 450s version
test "$(cat "$out/recovery.exit")" = 0
cmp "$out/expected" "$out/recovery.stdout"
grep -Fxq 'session guest=0 server=0' "$out/recovery.stderr"
grep -iE 'trace:loaddll:.*loaded.*xtajit64\.dll".*: native[[:space:]]*$' "$out/recovery.stderr" > "$out/recovery.load"
bad=0
grep -iEq 'prisma-(error:|trace:|progress|failure)|fatal error:|panic:|:err:|wine client error|must be installed' "$out/recovery.stderr" || bad=$?
[ "$bad" = 1 ]
rm -rf -- "$prefix"
echo 'recovery clean'
