#!/system/bin/sh
set -eu
. ./session.sh
for i in 1 2 3; do
    new_prefix "$out/$i.before"
    cp guest.exe "$prefix/drive_c/oh-my-posh.exe"
    status=0
    WINEPREFIX="$prefix" WINEDEBUG=err+all timeout -k 10s 150s ./launch init \
        > "$out/$i.init.stdout" 2> "$out/$i.init.stderr" || status=$?
    echo "$status" > "$out/$i.init.exit"
    echo "cycle=$i init=$status"
    [ "$status" = 0 ] || exit "$status"
    grep -Fxq 'session guest=0 server=0' "$out/$i.init.stderr"
    cmp xtajit64.dll "$dll"
    cmp guest.exe "$prefix/drive_c/oh-my-posh.exe"
    cut -d' ' -f1 /proc/uptime > "$out/$i.start"
    WINEPREFIX="$prefix" WINEDLLOVERRIDES=xtajit64=n WINEDEBUG=err+all,warn+all,trace+loaddll \
        timeout -k 10s 450s ./launch version > "$out/$i.stdout" 2> "$out/$i.stderr" || status=$?
    cut -d' ' -f1 /proc/uptime > "$out/$i.end"
    echo "$status" > "$out/$i.launch.exit"
    echo "cycle=$i launch=$status"
    [ "$status" = 0 ] || exit "$status"
    grep -Fxq 'session guest=0 server=0' "$out/$i.stderr"
    cmp "$out/expected" "$out/$i.stdout"
    grep -iE 'trace:loaddll:.*loaded.*xtajit64\.dll".*: native[[:space:]]*$' "$out/$i.stderr" > "$out/$i.load"
    bad=0
    grep -iEq 'prisma-(error:|trace:|progress|failure)|fatal error:|panic:|:err:|wine client error|must be installed' "$out/$i.stderr" || bad=$?
    [ "$bad" = 1 ]
    cmp xtajit64.dll "$dll"
    sha256sum "$dll" | cut -d' ' -f1 > "$out/$i.provider"
    # launch waits for the guest and the foreground server. Verify lock release separately.
    WINEPREFIX="$prefix" timeout -k 2s 10s bin/private-server -w || status=$?
    echo "$status" > "$out/$i.wait.exit"
    [ "$status" = 0 ] || exit "$status"
    idle > "$out/$i.after"
    sha256sum -c "$out/runtime.sha256" > "$out/$i.runtime"
    echo "cycle=$i clean"
    rm -rf -- "$prefix"
done
sha256sum -c inputs.sha256 > "$out/verified.after"
