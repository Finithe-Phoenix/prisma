#!/usr/bin/env bash
# Only the third early newc archive in the pinned Parrot Security 7.5 amd64 initrd.
set -euo pipefail
umask 077
if [[ $# != 2 || ! -f $1 || -z $2 ]]; then
    echo 'usage: bash extract-disk-modules.sh live/initrd.img NEW_DIRECTORY' >&2
    exit 64
fi
hash=afd3add7e806b7828bcc9ba228e59eac377560fdca6a2e0f7330c835d4fc9eac
actual=$(sha256sum < "$1")
if [[ ${actual%% *} != "$hash" ]]; then
    echo 'unexpected initrd' >&2
    exit 1
fi
mkdir -- "$2"
base=usr/lib/modules/7.2.11+parrot7.1-amd64/kernel
for path in drivers/block/virtio_blk lib/crc/crc16 fs/mbcache fs/jbd2/jbd2 fs/ext4/ext4; do
    # Never materialize paths from the archive or inflate the live system.
    dd if="$1" bs=1M iflag=skip_bytes,count_bytes skip=15254528 count=57600512 \
        status=none |
        cpio --quiet -i --to-stdout "$base/$path.ko.xz" |
        xz -dc --memlimit=64MiB > "$2/${path##*/}.ko"
done
sha256sum -- "$2"/*.ko
