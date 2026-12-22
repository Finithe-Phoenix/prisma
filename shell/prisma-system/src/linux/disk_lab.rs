//! Headless, opt-in disk experiment. The ordinary console has no PCI functions.
use super::{
    initramfs,
    lab::{invalid, read, run_serial},
    load, sha256, to_hex, Error, LENGTH,
};
use crate::{block::Disk, virtio::Device};
use std::{io, path::Path};
const MODULES: [(&str, usize, &str); 5] = [
    (
        "virtio_blk.ko",
        113751,
        "dd0747d48ce6fc80116f78645ae873385b167ed6c8c9abd58f0aad290b52c30c",
    ),
    (
        "crc16.ko",
        30280,
        "681a38655328cc242a6939fa34a01edc9b701e469993d0c02be859d9cfbaa33d",
    ),
    (
        "mbcache.ko",
        55303,
        "a3fc5b038e2dabe2676646a1246167fe3812c1b283d9203d6de4edeade36d2e7",
    ),
    (
        "jbd2.ko",
        528447,
        "cbe051928762c1f42a374d25426b0d094797ba9695dbd2f9017ad83e6abec894",
    ),
    (
        "ext4.ko",
        2890007,
        "ea65c5652f0dc19aaa4ce54c09766cf214cb4ea4dd5d072011e18dadaab1c475",
    ),
];

const INIT: &[u8] = br#"#!/bin/sh
export PATH=/bin
set -e
trap 'echo PRISMA_DISK_FAILED' EXIT
mount -t devtmpfs devtmpfs /dev
mount -t proc proc /proc
mount -t sysfs sysfs /sys
uname -a
cat /proc/bus/pci/devices
for name in virtio_blk crc16 mbcache jbd2 ext4; do
    echo "Loading $name"
    busybox insmod "/$name.ko"
done
cat /proc/partitions
mkdir /mnt
mount -t ext4 -o nodev,nosuid,noexec /dev/vda /mnt
cat /proc/mounts
test "$(cat /mnt/proof.txt)" = 'Prisma ext4 round trip'
if test -e /mnt/guest.txt; then
    test "$(cat /mnt/guest.txt)" = 'Prisma amd64 persisted'
    result=PRISMA_DISK_REOPENED
else
    echo 'Prisma amd64 persisted' > /mnt/guest.txt
    sync
    result=PRISMA_DISK_WRITTEN
fi
busybox umount /mnt
trap - EXIT
echo "$result"
while true; do sleep 60; done
"#;

fn install(m: &mut super::Machine, dir: &Path, init: &[u8], bytes: u64) -> io::Result<()> {
    let mut extra = Vec::new();
    for (name, size, hash) in MODULES {
        let data = read(dir, name, size)?;
        if to_hex(sha256(&data)) != hash {
            return Err(invalid(Error::Image));
        }
        extra.push((name, data));
    }
    let busybox = read(dir, "busybox", initramfs::BUSYBOX_SIZE)?;
    let (base, len) = initramfs::install_with(m, &busybox, init, &extra).map_err(invalid)?;
    drop(extra);
    drop(busybox);
    let disk = Disk::reopen(dir, bytes)?;
    let sectors = bytes / crate::block::SECTOR_SIZE as u64;
    if disk.sectors() != sectors {
        return Err(invalid(Error::Image));
    }
    m.pci.disk = Some(Device::new(disk));
    println!("initramfs={base:#x}+{len} sectors={sectors}");
    Ok(())
}

/// Boot a fixed 16 MiB lab volume and verify a complete write or recovery line on COM1.
pub fn run(dir: &Path, reopen: bool) -> io::Result<()> {
    let mut m = load(&read(dir, "vmlinuz", LENGTH)?).map_err(invalid)?;
    install(&mut m, dir, INIT, 16 << 20)?;
    let expected = if reopen {
        "PRISMA_DISK_REOPENED"
    } else {
        "PRISMA_DISK_WRITTEN"
    };
    let report = run_serial(m, |tx| {
        tx.split_inclusive(|&c| c == b'\n')
            .any(|l| l.starts_with(b"PRISMA_DISK_") && l.ends_with(b"\n"))
    });
    if report.reason != Error::Cancelled
        || report.dropped != 0
        || !report.serial.lines().any(|l| l.trim_end() == expected)
    {
        return Err(io::Error::other("guest disk proof missing"));
    }
    Ok(())
}
const DEBIAN_INIT: &[u8] = br#"#!/bin/sh
export PATH=/bin
set -e
trap 'echo PRISMA_DEBIAN_FAILED' EXIT
mount -t devtmpfs devtmpfs /dev
mount -t proc proc /proc
mount -t sysfs sysfs /sys
for name in virtio_blk crc16 mbcache jbd2 ext4; do
    busybox insmod "/$name.ko"
done
mkdir /mnt
mount -t ext4 -o nodev,nosuid /dev/vda /mnt
test -x /mnt/usr/bin/dash
test -f /mnt/prisma-init
for name in dev proc sys; do
    mount --move "/$name" "/mnt/$name"
done
echo PRISMA_DEBIAN_SWITCH
exec busybox switch_root /mnt /bin/dash /prisma-init
"#;

pub const DEBIAN_BYTES: u64 = 192 << 20;

fn debian_complete(serial: &str, reason: Error, dropped: usize) -> bool {
    if reason != Error::Cancelled || dropped != 0 || serial.contains("PRISMA_DEBIAN_FAILED") {
        return false;
    }
    let mut lines = serial.lines().map(str::trim_end);
    [
        "PRISMA_DEBIAN_SWITCH",
        "PRISMA_DEBIAN_ROOT",
        "PRISMA_DEBIAN_SAVED_RO",
    ]
    .into_iter()
    .all(|marker| lines.any(|line| line == marker))
}

/// Start only a disposable, host-verified copy of the Debian lab image.
pub fn debian(dir: &Path) -> io::Result<()> {
    let mut m = super::load_with_ram(&read(dir, "vmlinuz", LENGTH)?, 160 << 20).map_err(invalid)?;
    m.baseline = true;
    install(&mut m, dir, DEBIAN_INIT, DEBIAN_BYTES)?;
    let report = run_serial(m, |tx| {
        tx.split_inclusive(|&c| c == b'\n').any(|line| {
            matches!(
                line,
                b"PRISMA_DEBIAN_FAILED\r\n"
                    | b"PRISMA_DEBIAN_FAILED\n"
                    | b"PRISMA_DEBIAN_SAVED_RO\r\n"
                    | b"PRISMA_DEBIAN_SAVED_RO\n"
            )
        })
    });
    if !debian_complete(&report.serial, report.reason, report.dropped) {
        return Err(io::Error::other("Debian guest file proof missing"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn debian_requires_new_root_file_result_and_read_only_remount_in_order() {
        let ok = "PRISMA_DEBIAN_SWITCH\r\nPRISMA_DEBIAN_ROOT\r\nPRISMA_DEBIAN_SAVED_RO\r\n";
        assert!(debian_complete(ok, Error::Cancelled, 0));
        assert!(!debian_complete(ok, Error::GuestPanic, 0));
        assert!(!debian_complete(ok, Error::Cancelled, 1));
        for bad in [
            ok.replace("_SWITCH", "_OTHER"),
            ok.replace("_ROOT", "_FAILED"),
            ok.replace("_RO\r", "_RW\r"),
            format!("PRISMA_DEBIAN_FAILED\n{ok}"),
            "PRISMA_DEBIAN_ROOT\nPRISMA_DEBIAN_SWITCH\nPRISMA_DEBIAN_SAVED_RO\n".to_owned(),
        ] {
            assert!(!debian_complete(&bad, Error::Cancelled, 0));
        }
    }
}
