#!/usr/bin/env bash
# Opt-in download. Keep the Debian guest input outside the checkout.
set -euo pipefail
umask 077
if [[ $# != 1 || -z $1 ]]; then
    echo 'usage: bash fetch-debian-lab.sh NEW_DIRECTORY' >&2
    exit 64
fi
manifest="$(dirname "$0")/debian-amd64.tsv"
echo "161ca66bd50450801fc5b1b35bafab24fb0b8735b7d54408fc49c6a1629d911c  $manifest" | sha256sum -c -
mkdir -- "$1"
# One connection, serial transfers. Only the committed manifest controls paths.
args=()
while IFS=$'\t' read -r name version arch size sha path; do
    args+=(--output "$1/$name.deb" --url "https://deb.debian.org/debian/$path")
done < "$manifest"
curl -q -fsS --proto '=https' --fail-early --max-filesize 16777216 \
    --retry 2 --connect-timeout 10 --max-time 60 "${args[@]}"
while IFS=$'\t' read -r name version arch size sha path; do
    file="$1/$name.deb"
    test "$(stat -c %s -- "$file")" = "$size"
    echo "$sha  $file" | sha256sum -c -
done < "$manifest"
