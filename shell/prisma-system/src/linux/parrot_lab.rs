//! Direct Linux boot with the unmodified ramdisk from Parrot Security 7.5 amd64.
use super::{
    initramfs,
    lab::{invalid, read, run_console},
    load_with_ram, sha256, to_hex, Error, Machine, CMDLINE, LENGTH, LIVE_RAM, PARAMS,
};
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

use super::{INITRD_HASH as HASH, INITRD_SIZE as SIZE};
const ARGS: &[u8] =
    b"console=ttyS0 earlyprintk=serial nokaslr boot=live components rootfstype=ramfs break=top\0";
const PROMPT: &[u8] = b"(initramfs) ";
// The input itself must not contain the expected output line.
const PROBE: &[u8] = b"test \"$BOOT\" = live && test -f /scripts/live && test -f /usr/bin/live-boot && echo \"PRISMA_LIVE $(uname -m) $(uname -r) $(cat /proc/1/comm)\"\n";
const PROOF: &str = "PRISMA_LIVE x86_64 7.2.11+parrot7.1-amd64 init";

fn verify(mut src: impl Read, buf: &mut [u8]) -> super::Result<()> {
    if buf.len() != SIZE
        || src.read_exact(buf).is_err()
        || !matches!(src.read(&mut [0]), Ok(0))
        || to_hex(sha256(buf)) != HASH
    {
        return Err(Error::Image);
    }
    Ok(())
}

fn prepare(kernel: &[u8], path: &Path) -> io::Result<(Machine, u64)> {
    let file = File::open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() != SIZE as u64 {
        return Err(invalid(Error::Image));
    }
    let mut m = load_with_ram(kernel, LIVE_RAM).map_err(invalid)?;
    m.baseline = true;
    let max = u32::from_le_bytes(m.ram.read(PARAMS + 0x238).map_err(invalid)?);
    if ARGS.len() - 1 > max as usize {
        return Err(invalid(Error::Limit));
    }
    m.ram.write(CMDLINE, ARGS).map_err(invalid)?;
    let (base, _) = initramfs::fill(&mut m, SIZE, |buf| verify(file, buf)).map_err(invalid)?;
    Ok((m, base))
}

// BusyBox ash may append a terminal cursor-position query to PS1.
fn at_prompt(tx: &[u8]) -> bool {
    let line = tx.strip_suffix(b"\x1b[6n").unwrap_or(tx);
    line.strip_suffix(PROMPT)
        .is_some_and(|before| before.is_empty() || before.ends_with(b"\n"))
}

#[derive(Default)]
struct Probe {
    sent: usize,
    after: usize,
}

impl Probe {
    fn poll(&mut self, tx: &[u8], buf: &mut [u8]) -> Option<usize> {
        self.send(PROBE, tx, buf)
    }

    fn send(&mut self, command: &[u8], tx: &[u8], buf: &mut [u8]) -> Option<usize> {
        if self.sent == 0 && !at_prompt(tx) {
            return Some(0);
        }
        if self.sent == command.len() {
            // A delayed response query for the first PS1 is not a second prompt.
            return (!tx.get(self.after..).is_some_and(at_prompt)).then_some(0);
        }
        let n = buf.len().min(command.len() - self.sent);
        buf[..n].copy_from_slice(&command[self.sent..self.sent + n]);
        self.sent += n;
        self.after = tx.len();
        Some(n)
    }
}

fn passed(serial: &str, reason: Error, dropped: usize) -> bool {
    verified(serial, reason, dropped, PROOF)
}

fn verified(serial: &str, reason: Error, dropped: usize, proof: &str) -> bool {
    if reason != Error::Cancelled
        || dropped != 0
        || serial.contains("Kernel panic")
        || serial.contains("Initramfs unpacking failed")
    {
        return false;
    }
    let Some((prefix, output)) = serial.split_once("(initramfs) ") else {
        return false;
    };
    prefix.contains("Run /init as init process")
        && output.lines().any(|l| l == proof)
        && at_prompt(output.as_bytes())
}

/// Stop at the official initramfs shell. No host directory is mounted in the guest.
pub fn run(dir: &Path) -> io::Result<()> {
    let (m, base) = prepare(&read(dir, "vmlinuz", LENGTH)?, &dir.join("initrd.img"))?;
    println!("Parrot initramfs={base:#x}+{SIZE} RAM={LIVE_RAM}");
    let mut probe = Probe::default();
    let r = run_console(m, 16 * u32::MAX as usize, |tx, buf| probe.poll(tx, buf));
    if probe.sent != PROBE.len() || !passed(&r.serial, r.reason, r.dropped) {
        return Err(io::Error::other("official initramfs proof missing"));
    }
    Ok(())
}

// break=bottom runs after mountroot and before the initramfs moves /dev.
const LIVE_PROBE: &[u8] = br#"cat /proc/mounts; cat /root/usr/lib/os-release; test -b /dev/vda && test -x /root/usr/lib/systemd/systemd && grep -q ' squashfs ' /proc/mounts && grep -q ' /root overlay ' /proc/mounts && grep -qi parrot /root/usr/lib/os-release && echo "PRISMA_ROOT $(uname -m) $(uname -r) $(cat /proc/1/comm)"
"#;
const ROOT_PROOF: &str = "PRISMA_ROOT x86_64 7.2.11+parrot7.1-amd64 init";

pub(crate) fn run_live(m: Machine) -> io::Result<()> {
    let mut probe = Probe::default();
    let r = run_console(m, 16 * u32::MAX as usize, |tx, buf| {
        probe.send(LIVE_PROBE, tx, buf)
    });
    if probe.sent != LIVE_PROBE.len() || !verified(&r.serial, r.reason, r.dropped, ROOT_PROOF) {
        return Err(io::Error::other("Parrot Live root proof missing"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn efi_live_root_needs_real_output_and_a_return_to_the_shell() {
        let prefix = "Run /init as init process\n(initramfs) ";
        let echo = format!(
            "{prefix}{}(initramfs) ",
            String::from_utf8_lossy(LIVE_PROBE)
        );
        let good = format!("{prefix}cmd\n{ROOT_PROOF}\r\n(initramfs) ");
        assert!(!verified(&echo, Error::Cancelled, 0, ROOT_PROOF));
        assert!(!verified(&good, Error::Limit, 0, ROOT_PROOF));
        assert!(!verified(&good, Error::Cancelled, 1, ROOT_PROOF));
        assert!(!passed(&good, Error::Cancelled, 0));
        assert!(verified(&good, Error::Cancelled, 0, ROOT_PROOF));
    }

    #[test]
    fn parrot_probe_waits_and_handles_partial_fifo_capacity() {
        let mut p = Probe::default();
        let mut buf = [0; 11];
        assert_eq!(p.poll(b"boot", &mut buf), Some(0));
        assert_eq!(p.poll(PROMPT, &mut []), Some(0));
        let mut got = Vec::new();
        while got.len() < PROBE.len() {
            let n = p.poll(PROMPT, &mut buf).unwrap();
            assert!(n > 0);
            got.extend_from_slice(&buf[..n]);
        }
        assert_eq!(got, PROBE);
        assert_eq!(p.poll(PROMPT, &mut buf), Some(0));
        assert_eq!(p.poll(b"(initramfs) reply\n(initramfs) ", &mut buf), None);
    }

    #[test]
    fn parrot_probe_accepts_cursor_query_once_per_prompt() {
        let mut p = Probe::default();
        let mut buf = [0; PROBE.len()];
        let prompt = b"BusyBox\r\n(initramfs) \x1b[6n";
        for tx in [&b"PS1=(initramfs) "[..], &b"(initramfs) \x1b[6"[..]] {
            assert_eq!(p.poll(tx, &mut buf), Some(0));
        }
        assert_eq!(p.poll(prompt, &mut buf), Some(PROBE.len()));
        assert_eq!(&buf, PROBE);
        assert_eq!(p.poll(prompt, &mut buf), Some(0));
        let serial = format!(
            "Run /init as init process\r\n(initramfs) \x1b[6ncmd\r\n{PROOF}\r\n(initramfs) \x1b[6n"
        );
        assert!(passed(&serial, Error::Cancelled, 0));
        assert_eq!(
            p.poll(
                b"BusyBox\r\n(initramfs) \x1b[6ncmd\r\n(initramfs) \x1b[6n",
                &mut buf
            ),
            None
        );

        let mut delayed = Probe::default();
        assert_eq!(delayed.poll(PROMPT, &mut buf), Some(PROBE.len()));
        assert_eq!(delayed.poll(b"(initramfs) \x1b[6n", &mut buf), Some(0));
        assert_eq!(
            delayed.poll(b"(initramfs) \x1b[6ncmd\r\n(initramfs) ", &mut buf),
            None
        );
    }

    #[test]
    fn parrot_probe_rejects_echo_and_incomplete_boot() {
        let output = format!(
            "Run /init as init process\r\n(initramfs) {}{PROOF}\r\n(initramfs) ",
            std::str::from_utf8(PROBE).unwrap()
        );
        assert!(passed(&output, Error::Cancelled, 0));
        for missing in [PROOF, "Run /init as init process", "(initramfs) ", "x86_64"] {
            assert!(!passed(&output.replace(missing, ""), Error::Cancelled, 0));
        }
        assert!(!passed(
            &format!("Initramfs unpacking failed: write error\r\n{output}"),
            Error::Cancelled,
            0
        ));
        assert!(!passed(&output, Error::Cancelled, 1));
        assert!(!passed(&output, Error::Limit, 0));
        assert!(!passed(
            &format!("Kernel panic {output}"),
            Error::Cancelled,
            0
        ));
    }

    #[test]
    fn parrot_bounds_and_failed_read_keep_descriptor_empty() {
        for bytes in [(160 + 2) << 20, LIVE_RAM - (2 << 20), LIVE_RAM + (2 << 20)] {
            assert!(matches!(load_with_ram(&[], bytes), Err(Error::Limit)));
        }
        assert!(matches!(load_with_ram(&[], LIVE_RAM), Err(Error::Image)));
        let mut m = Machine::new(2 << 20);
        m.ram
            .write(PARAMS + 0x22c, &u32::MAX.to_le_bytes())
            .unwrap();
        assert_eq!(
            initramfs::fill(&mut m, 32, |buf| verify(&[1u8; 32][..], buf)),
            Err(Error::Image)
        );
        assert_eq!(m.ram.word(PARAMS + 0x218), Ok(0));
    }

    #[test]
    fn verified_lab_image_parrot_official_initrd() {
        let Some(path) = std::env::var_os("PRISMA_LAB_INITRD") else {
            return;
        };
        let kernel = std::fs::read(std::env::var_os("PRISMA_LAB_VMLINUZ").unwrap()).unwrap();
        let (m, base) = prepare(&kernel, Path::new(&path)).unwrap();
        assert_eq!(base, ((LIVE_RAM - SIZE) & !4095) as u64);
        assert_eq!(
            m.ram.word(PARAMS + 0x218).unwrap(),
            base | ((SIZE as u64) << 32)
        );
        assert_eq!(m.ram.region(CMDLINE, ARGS.len()).unwrap(), ARGS);
        assert_eq!(m.ram.word(0x3ff8), Ok(0x3fe00083));
        assert_eq!(m.ram.word(0x4000), Ok(0));
        assert_eq!(
            m.ram.word(PARAMS + 0x2d0 + 48),
            Ok((LIVE_RAM - 0x100000) as u64)
        );
        assert_eq!(to_hex(sha256(m.ram.region(base, SIZE).unwrap())), HASH);
    }
}
