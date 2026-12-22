#!/usr/bin/env bash
# Prepare a fresh, unmounted ext4 volume for the Rust block_lab example.
set -euo pipefail
umask 077
if [[ $# != 1 || -z $1 ]]; then
    echo 'usage: bash make-block-lab.sh NEW_DIRECTORY' >&2
    exit 64
fi
mkdir -- "$1"
cd -- "$1"
mkdir root
printf 'Prisma ext4 round trip\n' > root/proof.txt
mke2fs -q -t ext4 -b 4096 -d root -L PRISMA source.ext4 16M
e2fsck -fn source.ext4
debugfs -R 'cat /proof.txt' source.ext4 | cmp root/proof.txt -
sha256sum source.ext4
