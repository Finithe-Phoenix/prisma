#!/usr/bin/env bash
# Build an unconfigured Debian amd64 filesystem without installing or running its packages.
set -euo pipefail
umask 077
if [[ $# != 2 || ! -d $1 || -z $2 ]]; then
    echo 'usage: fakeroot bash make-debian-lab.sh PACKAGE_DIRECTORY NEW_DIRECTORY' >&2
    exit 64
fi
[[ -n ${FAKEROOTKEY:-} ]] || { echo 'run under fakeroot for guest ownership' >&2; exit 1; }
manifest="$(dirname "$0")/debian-amd64.tsv"
echo "161ca66bd50450801fc5b1b35bafab24fb0b8735b7d54408fc49c6a1629d911c  $manifest" | sha256sum -c -
mkdir -- "$2"
mkdir -- "$2/root"
while read -r name version arch size sha path; do
    file="$1/$name.deb"
    test -f "$file" && test ! -L "$file"
    test "$(stat -c %s -- "$file")" = "$size"
    echo "$sha  $file" | sha256sum -c -
    dpkg-deb -x "$file" "$2/root"
done < "$manifest"
cd -- "$2"
grep -qx 'ID=debian' root/usr/lib/os-release
test "$(readlink root/usr/bin/sh)" = dash
test "$(readlink root/bin)" = usr/bin
for name in dash uname dpkg cat cp mv rm mkdir sync mount grep readlink sleep; do
    test -x "root/usr/bin/$name"
    LC_ALL=C readelf -h "root/usr/bin/$name" | grep -q 'Advanced Micro Devices X86-64'
done
cat >root/prisma-init <<'INIT'
#!/bin/sh
set -eu
export PATH=/usr/bin:/usr/sbin LC_ALL=C
trap 'echo PRISMA_DEBIAN_FAILED' EXIT
test "$$" = 1
test "$(readlink /proc/1/exe)" = /usr/bin/dash
grep -q '^/dev/vda / ext4 rw,' /proc/mounts
grep -qx ID=debian /etc/os-release
test "$(uname -m)" = x86_64
test "$(dpkg --print-architecture)" = amd64
cat /etc/os-release
cat /proc/mounts
echo PRISMA_DEBIAN_ROOT
mkdir /root/prisma
cd /root/prisma
printf '%s\n' 'Debian amd64 on Prisma' >source
cp source copy
mv copy saved
rm source
test ! -e source
test ! -e copy
test "$(cat saved)" = 'Debian amd64 on Prisma'
sync
cd /
mount -i -n -o remount,ro /dev/vda /
grep -q '^/dev/vda / ext4 ro,' /proc/mounts
trap - EXIT
echo PRISMA_DEBIAN_SAVED_RO
exec sleep 60
INIT
chmod 755 root/prisma-init
mke2fs -q -t ext4 -b 4096 -d root -L PRISMA_DEBIAN source.ext4 192M
e2fsck -fn source.ext4
debugfs -R 'cat /prisma-init' source.ext4 | cmp root/prisma-init -
sha256sum source.ext4
