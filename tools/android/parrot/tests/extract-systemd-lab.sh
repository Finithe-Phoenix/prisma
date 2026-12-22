#!/usr/bin/env bash
# From a previously verified Parrot Security 7.5 amd64 ISO, without mounting it.
set -euo pipefail
umask 077
if [[ $# != 2 || ! -f $1 || -z $2 ]]; then
    echo 'usage: bash extract-systemd-lab.sh VERIFIED_ISO NEW_DIRECTORY' >&2
    exit 64
fi
manifest="$(dirname "$0")/../../../../shell/prisma-system/src/linux/systemd-amd64.tsv"
test "$(stat -Lc %s -- "$1")" = 7772276736
mkdir -- "$2"
while IFS=$'\t' read -r path bytes hash; do
    file="$2/${path##*/}"
    test ! -e "$file"
    # The two ISO9660 extents of live/filesystem.squashfs are contiguous.
    unsquashfs -p 1 -o 18188288 -cat -follow "$1" "$path" > "$file"
    test "$(stat -c %s -- "$file")" = "$bytes"
    actual=$(sha256sum < "$file")
    test "${actual%% *}" = "$hash"
    printf '%s %s\n' "$hash" "$path"
done < "$manifest"
