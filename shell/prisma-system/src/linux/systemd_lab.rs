//! Boot the pinned Parrot system manager as PID 1 from a diagnostic ramdisk.
use super::{
    initramfs::{self, Archive},
    lab::{invalid, read, run_serial},
    load_with_ram, sha256, to_hex, Error, Fault, LENGTH,
};
use std::{io, path::Path};

const MEMORY: usize = 160 << 20;
const MANIFEST: &str = include_str!("systemd-amd64.tsv");
const INIT: &[u8] = br#"#!/bin/sh
set -e
export PATH=/bin:/usr/bin:/usr/sbin
mount -t devtmpfs devtmpfs /dev
mount -t proc proc /proc
mount -t sysfs sysfs /sys
echo "PRISMA_SYSTEMD_EXEC pid=$$"
exec /usr/lib/systemd/systemd --system --unit=prisma.target --log-target=console --log-level=info --show-status=yes
"#;

const UNITS: &[(&str, &str)] = &[
    (
        "prisma.target",
        "[Unit]
Description=Prisma startup
DefaultDependencies=no
Requires=prisma-check.service
After=prisma-check.service
",
    ),
    (
        "prisma-check.service",
        "[Unit]
Description=Verify guest manager
DefaultDependencies=no
Requires=prisma-start.service
After=prisma-start.service
SuccessAction=poweroff
[Service]
Type=oneshot
ExecStart=/bin/sh /check
StandardOutput=tty
StandardError=tty
TTYPath=/dev/ttyS0
",
    ),
    (
        "prisma-start.service",
        "[Unit]
Description=Initialize guest state
DefaultDependencies=no
Before=shutdown.target
Conflicts=shutdown.target
[Service]
Type=oneshot
RemainAfterExit=yes
ExecStart=/bin/touch /run/prisma-ready
ExecStop=/bin/echo PRISMA_SERVICE_STOPPED
StandardOutput=tty
StandardError=tty
TTYPath=/dev/ttyS0
",
    ),
    (
        "poweroff.target",
        "[Unit]
Description=Prisma power off
DefaultDependencies=no
Requires=prisma-poweroff.service
After=prisma-poweroff.service
AllowIsolate=yes
",
    ),
    (
        "prisma-poweroff.service",
        "[Unit]
Description=Flush after service shutdown
DefaultDependencies=no
Requires=shutdown.target
After=shutdown.target
SuccessAction=poweroff-force
[Service]
Type=oneshot
ExecStart=/bin/sync
",
    ),
    (
        "shutdown.target",
        "[Unit]
Description=Stop lab services
DefaultDependencies=no
",
    ),
];

fn populate(files: &mut Archive, dir: &Path) -> io::Result<()> {
    let add = |files: &mut Archive, name: &str, mode, data: &[u8]| {
        files.entry(name, mode, (0, 0), data).map_err(invalid)
    };
    for name in [
        "usr",
        "usr/lib",
        "usr/lib/systemd",
        "usr/lib/x86_64-linux-gnu",
        "usr/lib/x86_64-linux-gnu/systemd",
        "lib64",
        "run",
        "var",
        "var/log",
        "var/lib",
        "etc/systemd",
        "etc/systemd/system",
        "mnt",
        "home",
        "sbin",
    ] {
        add(files, name, 0o040755, &[])?;
    }
    for (name, target) in [
        ("lib", "usr/lib"),
        ("usr/bin", "../bin"),
        ("usr/sbin", "../sbin"),
        (
            "lib64/ld-linux-x86-64.so.2",
            "/usr/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2",
        ),
        ("sbin/init", "/usr/lib/systemd/systemd"),
        ("etc/mtab", "/proc/self/mounts"),
    ] {
        add(files, name, 0o120777, target.as_bytes())?;
    }
    for line in MANIFEST.lines() {
        let mut fields = line.split('\t');
        let path = fields.next().unwrap();
        let n = fields.next().unwrap().parse::<usize>().unwrap();
        let hash = fields.next().unwrap();
        let bytes = read(dir, path.rsplit('/').next().unwrap(), n)?;
        if to_hex(sha256(&bytes)) != hash {
            return Err(invalid(Error::Image));
        }
        add(files, path, 0o100755, &bytes)?;
    }
    for (name, unit) in UNITS {
        add(
            files,
            &format!("etc/systemd/system/{name}"),
            0o100644,
            unit.as_bytes(),
        )?;
    }
    for (name, body) in [
        ("etc/os-release","NAME=Prisma\nID=prisma\nPRETTY_NAME=\"Prisma systemd lab\"\n"),
        ("etc/passwd","root:x:0:0:root:/root:/bin/sh\n"),
        ("etc/group","root:x:0:\ntty:x:5:\n"),
        ("etc/machine-id",""),
        ("check","set -e\ntest -f /run/prisma-ready\ntest \"$(cat /proc/1/comm)\" = systemd\necho PRISMA_SYSTEMD_RUNNING\n"),
    ] {
        add(files,name,0o100644,body.as_bytes())?;
    }
    Ok(())
}

fn frozen(tx: &[u8]) -> bool {
    tx.rsplit(|&b| b == b'\n')
        .map(<[u8]>::trim_ascii)
        .find(|line| !line.is_empty())
        == Some(b"Freezing execution.")
}

#[derive(Debug, PartialEq, Eq)]
enum Shutdown {
    PowerDown,
    Halt,
    HaltWithoutPowerOff,
}

fn completed(serial: &str, reason: Error, dropped: usize) -> Option<Shutdown> {
    if reason != Error::Control(Fault::Halted) || dropped != 0 {
        return None;
    }
    let mut lines = serial.lines().map(str::trim).filter(|s| !s.is_empty());
    for marker in [
        "PRISMA_SYSTEMD_RUNNING",
        "PRISMA_SERVICE_STOPPED",
        "All filesystems unmounted.",
        "Syncing filesystems and block devices.",
        "Powering off.",
    ] {
        if !lines.any(|s| s == marker) {
            return None;
        }
    }
    // A machine with no power controller can only halt after the final sync.
    let last = lines.next_back()?;
    let message = if let Some(stamped) = last.strip_prefix('[') {
        let (time, text) = stamped.split_once("] ")?;
        if !time.trim().bytes().all(|b| b.is_ascii_digit() || b == b'.') {
            return None;
        }
        text
    } else {
        last
    };
    match message {
        "reboot: Power down" => Some(Shutdown::PowerDown),
        "reboot: System halted" => Some(Shutdown::Halt),
        "reboot: Power off not available: System halted instead" => {
            Some(Shutdown::HaltWithoutPowerOff)
        }
        _ => None,
    }
}

/// Only the lab binaries named in the built-in manifest can enter this machine.
pub fn run(dir: &Path) -> io::Result<()> {
    let mut m = load_with_ram(&read(dir, "vmlinuz", LENGTH)?, MEMORY).map_err(invalid)?;
    m.baseline = true;
    let mut files =
        initramfs::archive(&read(dir, "busybox", initramfs::BUSYBOX_SIZE)?).map_err(invalid)?;
    populate(&mut files, dir)?;
    let (base, len) = initramfs::install_archive(&mut m, files, INIT).map_err(invalid)?;
    println!("systemd initramfs={base:#x}+{len}");
    let r = run_serial(m, frozen);
    if r.reason == Error::Cancelled && frozen(r.serial.as_bytes()) {
        return Err(io::Error::other(
            "systemd froze during guest initialization",
        ));
    }
    let shutdown = completed(&r.serial, r.reason, r.dropped)
        .ok_or_else(|| io::Error::other("systemd boot or shutdown incomplete"))?;
    println!("systemd shutdown={shutdown:?} dropped={}", r.dropped);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn freeze_ends_the_lab_early_without_certifying_shutdown() {
        let msg = "Failed to allocate manager object.\r\n\r\nFreezing execution.\r\n\r\n";
        assert!(frozen(msg.as_bytes()));
        assert_eq!(completed(msg, Error::Cancelled, 0), None);
        for partial in [
            "",
            "Freezing execution",
            "Other: Freezing execution.",
            "Freezing execution.\nmore",
        ] {
            assert!(!frozen(partial.as_bytes()));
        }
    }

    #[test]
    fn guest_services_must_start_and_stop_in_order_before_kernel_halt() {
        let halt = Error::Control(Fault::Halted);
        let ok = concat!(
            "PRISMA_SYSTEMD_RUNNING\r\nPRISMA_SERVICE_STOPPED\r\n",
            "All filesystems unmounted.\r\nSyncing filesystems and block devices.\r\n",
            "Powering off.\r\n[   26.606552] reboot: System halted\r\n"
        );
        assert_eq!(completed(ok, halt, 0), Some(Shutdown::Halt));
        assert_eq!(
            completed(&ok.replace("System halted", "Power down"), halt, 0),
            Some(Shutdown::PowerDown)
        );
        let fallback = ok.replace(
            "System halted",
            "Power off not available: System halted instead",
        );
        assert_eq!(
            completed(&fallback, halt, 0),
            Some(Shutdown::HaltWithoutPowerOff)
        );
        assert_eq!(completed(&fallback, halt, 1), None);
        for bad in [
            fallback.replace(" instead", ""),
            fallback.replace("reboot:", "error: reboot:"),
            fallback.replace("26.606552", "guest"),
            format!("{fallback}kernel panic\n"),
            fallback.replace(
                "PRISMA_SYSTEMD_RUNNING\r\nPRISMA_SERVICE_STOPPED",
                "PRISMA_SERVICE_STOPPED\r\nPRISMA_SYSTEMD_RUNNING",
            ),
        ] {
            assert_eq!(completed(&bad, halt, 0), None);
        }
        for reason in [
            Error::Limit,
            Error::GuestPanic,
            Error::Cancelled,
            Error::Shutdown,
        ] {
            assert_eq!(completed(ok, reason, 0), None);
        }
        for missing in [
            "PRISMA_SYSTEMD_RUNNING",
            "PRISMA_SERVICE_STOPPED",
            "All filesystems unmounted.",
            "Syncing filesystems and block devices.",
            "Powering off.",
            "System halted",
        ] {
            assert_eq!(completed(&ok.replace(missing, ""), halt, 0), None);
        }
    }

    #[test]
    fn systemd_manifest_pins_distinct_regular_guest_paths_and_a_bounded_payload() {
        let mut seen = std::collections::HashSet::new();
        let mut bytes = 0usize;
        for line in MANIFEST.lines() {
            let mut fields = line.split('\t');
            let path = fields.next().unwrap();
            assert!(path.starts_with("usr/lib/") && !path.contains(".."));
            assert!(seen.insert(path.rsplit('/').next().unwrap()));
            let n = fields.next().unwrap().parse::<usize>().unwrap();
            assert!((1..=8 << 20).contains(&n));
            bytes += n;
            assert!(prisma_cache::sha256::from_hex(fields.next().unwrap()).is_some());
            assert_eq!(fields.next(), None);
        }
        assert_eq!((seen.len(), bytes), (23, 20570600));
        for file in [
            "systemd",
            "systemd-executor",
            "systemd-shutdown",
            "libc.so.6",
            "ld-linux-x86-64.so.2",
        ] {
            assert!(seen.contains(file));
        }
    }

    #[test]
    fn memory_profile_rejects_unmapped_tails_and_preserves_image_gate() {
        for n in [0, super::super::RAM - 1, MEMORY - 1, MEMORY + 1, usize::MAX] {
            assert!(matches!(load_with_ram(&[], n), Err(Error::Limit)));
        }
        assert!(matches!(load_with_ram(&[], MEMORY), Err(Error::Image)));
    }

    #[test]
    fn verified_lab_image_systemd_checks_elf_set_ram_and_placement() {
        let Some(dir) = std::env::var_os("PRISMA_LAB_SYSTEMD") else {
            return;
        };
        let kernel = std::fs::read(std::env::var_os("PRISMA_LAB_VMLINUZ").unwrap()).unwrap();
        let busy = std::fs::read(std::env::var_os("PRISMA_LAB_BUSYBOX").unwrap()).unwrap();
        let mut m = load_with_ram(&kernel, MEMORY).unwrap();
        assert_eq!(m.ram.len(), MEMORY);
        let mut files = initramfs::archive(&busy).unwrap();
        populate(&mut files, Path::new(&dir)).unwrap();
        let (base, len) = initramfs::install_archive(&mut m, files, INIT).unwrap();
        assert!(base >= 0x4e4a000 && base + len as u64 <= MEMORY as u64);
        assert_eq!(m.ram.read(base), Ok(*b"070701"));
        assert_eq!(
            m.ram.word(super::super::PARAMS + 0x218),
            Ok((len as u64) << 32 | base)
        );
        assert_eq!(
            m.ram.word(super::super::PARAMS + 0x2d0 + 2 * 20 + 8),
            Ok(MEMORY as u64 - 0x100000)
        );
        assert_eq!(
            m.ram.word(0x3000 + (MEMORY as u64 / (2 << 20) - 1) * 8),
            Ok((MEMORY as u64 - (2 << 20)) | 0x83)
        );
    }
}
