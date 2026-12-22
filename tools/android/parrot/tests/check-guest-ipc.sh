#!/usr/bin/env bash
# Emit a serial transcript for the stock diagnostic initramfs. No adb or network.
set -euo pipefail
umask 077
cd "$(dirname "$0")"
work=$(mktemp -d)
trap 'rm -f -- "$work"/{ipc,ipc.gz,ipc.b64,copy.gz,copy}; rmdir -- "$work"' EXIT
rustfmt +stable --edition 2024 --check guest_ipc.rs
rustc +stable --edition 2024 -D warnings -C panic=abort -C opt-level=z \
    -C relocation-model=static -C link-arg=-nostdlib -C link-arg=-static \
    -C link-arg=-Wl,--build-id=none -C strip=symbols guest_ipc.rs -o "$work/ipc"
cd "$work"
timeout 5s ./ipc
gzip -n -9 -c ipc > ipc.gz
busybox uuencode -m ipc.gz ipc.gz > ipc.b64
busybox uudecode -o copy.gz ipc.b64
busybox gunzip -c copy.gz >copy
cmp ipc copy
sha256sum ipc >&2

# Enter one line at a time in a fresh guest. Check the hash before chmod.
echo 'mkdir /tmp/ipc && cd /tmp/ipc'
echo 'echo begin-base64 600 ipc.gz >data'
sed '1d;$d' ipc.b64 | tr -d '\n' | fold -w 180 | sed 's/^/echo /;s/$/ >>data/'
echo
echo 'echo ==== >>data'
echo 'busybox uudecode data && busybox gunzip ipc.gz'
echo 'busybox sha256sum ipc'
echo 'busybox chmod 700 ipc && ./ipc; echo ipc=$?'
