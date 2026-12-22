//! Fixed diagnostic initramfs for the directly booted amd64 kernel.
#[cfg(test)]
use super::RAM;
use super::{sha256, to_hex, Error, Machine, Result, PARAMS};
use std::io::Write;

pub(super) const BUSYBOX_SIZE: usize = 2_193_272;
const BUSYBOX_HASH: &str = "b3c1009e1b5c927e537487c80639cdf404f69e3eb49371d9be5d841672be3ff9";
const INIT: &[u8] = br#"#!/bin/sh
export PATH=/bin PS1='prisma # '
echo "PID=$$"
busybox mount -t devtmpfs devtmpfs /dev
busybox mount -t proc proc /proc
busybox mount -t sysfs sysfs /sys
busybox uname -a
while true; do
    busybox setsid /bin/busybox cttyhack /bin/sh -i
    busybox sleep 1
done
"#;

pub(super) struct Archive {
    bytes: Vec<u8>,
    inode: u32,
}

impl Archive {
    fn align(&mut self, boundary: usize) {
        self.bytes
            .resize(self.bytes.len().next_multiple_of(boundary), 0);
    }

    pub(super) fn entry(
        &mut self,
        name: &str,
        mode: u32,
        device: (u32, u32),
        data: &[u8],
    ) -> Result<()> {
        self.inode += 1;
        let namesize = name.len() + 1;
        let nlink = if mode & 0o170000 == 0o040000 { 2 } else { 1 };
        self.bytes.extend_from_slice(b"070701");
        for field in [
            self.inode,
            mode,
            0,
            0,
            nlink,
            0,
            data.len() as u32,
            0,
            0,
            device.0,
            device.1,
            namesize as u32,
            0,
        ] {
            write!(self.bytes, "{field:08x}").map_err(|_| Error::Limit)?;
        }
        self.bytes.extend_from_slice(name.as_bytes());
        self.bytes.push(0);
        self.align(4);
        self.bytes.extend_from_slice(data);
        self.align(4);
        Ok(())
    }
}

pub(super) fn archive(busybox: &[u8]) -> Result<Archive> {
    if busybox.len() != BUSYBOX_SIZE || to_hex(sha256(busybox)) != BUSYBOX_HASH {
        return Err(Error::Image);
    }
    let mut files = Archive {
        bytes: Vec::new(),
        inode: 0,
    };
    files
        .bytes
        .try_reserve_exact(BUSYBOX_SIZE + 16384)
        .map_err(|_| Error::Limit)?;
    for name in ["bin", "dev", "proc", "sys", "root", "etc"] {
        files.entry(name, 0o040755, (0, 0), &[])?;
    }
    files.entry("tmp", 0o041777, (0, 0), &[])?;
    files.entry("dev/console", 0o020600, (5, 1), &[])?;
    files.entry("dev/null", 0o020666, (1, 3), &[])?;
    files.entry("dev/ttyS0", 0o020600, (4, 64), &[])?;
    files.entry("bin/busybox", 0o100755, (0, 0), busybox)?;
    for cmd in [
        "sh", "cat", "ls", "echo", "pwd", "uname", "mount", "ps", "dmesg", "stty", "id", "free",
        "date", "mkdir", "rm", "touch", "cp", "mv", "df", "head", "tail", "wc", "grep", "env",
        "sleep", "sync",
    ] {
        files.entry(&format!("bin/{cmd}"), 0o120777, (0, 0), b"busybox")?;
    }
    Ok(files)
}

pub(super) fn install_archive(
    m: &mut Machine,
    mut files: Archive,
    init: &[u8],
) -> Result<(u64, usize)> {
    files.entry("init", 0o100755, (0, 0), init)?;
    files.entry("TRAILER!!!", 0, (0, 0), &[])?;
    files.align(512);
    place(m, &files.bytes)
}

fn placement(ram: usize, base: u64, init_size: u32, max: u32, len: usize) -> Result<u64> {
    // initrd_addr_max is inclusive. Protect the entire decompressor scratch area.
    let end = (u64::from(max) + 1).min(ram as u64);
    let start = end.checked_sub(len as u64).ok_or(Error::Limit)? & !4095;
    if len == 0 || start < base.checked_add(u64::from(init_size)).ok_or(Error::Limit)? {
        return Err(Error::Limit);
    }
    Ok(start)
}

pub(super) fn install(m: &mut Machine, busybox: &[u8]) -> Result<(u64, usize)> {
    install_with(m, busybox, INIT, &[])
}

pub(super) fn install_with(
    m: &mut Machine,
    busybox: &[u8],
    init: &[u8],
    extra: &[(&str, Vec<u8>)],
) -> Result<(u64, usize)> {
    let mut files = archive(busybox)?;
    for (name, data) in extra {
        files.entry(name, 0o100400, (0, 0), data)?;
    }
    install_archive(m, files, init)
}

fn place(m: &mut Machine, bytes: &[u8]) -> Result<(u64, usize)> {
    fill(m, bytes.len(), |dest| {
        dest.copy_from_slice(bytes);
        Ok(())
    })
}

// Publish the descriptor only after the entire payload has been verified.
pub(super) fn fill(
    m: &mut Machine,
    len: usize,
    populate: impl FnOnce(&mut [u8]) -> Result<()>,
) -> Result<(u64, usize)> {
    let base = m.ram.word(PARAMS + 0x258)?;
    let init_size = u32::from_le_bytes(m.ram.read(PARAMS + 0x260)?);
    let max = u32::from_le_bytes(m.ram.read(PARAMS + 0x22c)?);
    let start = placement(m.ram.len(), base, init_size, max, len)?;
    populate(m.ram.region_mut(start, len)?)?;
    m.ram.write(PARAMS + 0x218, &(start as u32).to_le_bytes())?;
    m.ram.write(PARAMS + 0x21c, &(len as u32).to_le_bytes())?;
    Ok((start, len))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_respects_inclusive_limit_scratch_and_wraparound() {
        let placement = |base, size, max, len| super::placement(RAM, base, size, max, len);
        assert_eq!(placement(0x100000, 0x200000, 0x300fff, 4096), Ok(0x300000));
        assert_eq!(
            placement(0x100000, 0x200001, 0x300fff, 4096),
            Err(Error::Limit)
        );
        assert_eq!(
            placement(0x100000, 0x200000, 0x300ffe, 4096),
            Err(Error::Limit)
        );
        assert_eq!(
            placement(0x100000, 0x200000, u32::MAX, 1),
            Ok(RAM as u64 - 4096)
        );
        assert_eq!(
            placement(0x100000, 0x200000, u32::MAX, 0),
            Err(Error::Limit)
        );
        assert_eq!(placement(u64::MAX, 1, u32::MAX, 1), Err(Error::Limit));
        assert_eq!(placement(0, 0, 1, 4096), Err(Error::Limit));
    }

    #[test]
    fn damaged_image_does_not_publish_boot_parameters() {
        let mut m = Machine::new(0x20000);
        for bytes in [&[][..], &vec![0; BUSYBOX_SIZE][..]] {
            assert_eq!(install(&mut m, bytes), Err(Error::Image));
            assert_eq!(m.ram.word(PARAMS + 0x218), Ok(0));
        }
    }

    #[test]
    fn verified_lab_image_with_busybox() {
        let Ok(binary) = std::env::var("PRISMA_LAB_BUSYBOX") else {
            return;
        };
        let busybox = std::fs::read(binary).unwrap();
        let kernel = std::fs::read(std::env::var("PRISMA_LAB_VMLINUZ").unwrap()).unwrap();
        let mut m = super::super::load(&kernel).unwrap();
        let (start, size) = install(&mut m, &busybox).unwrap();
        assert_eq!(
            m.ram.word(PARAMS + 0x218),
            Ok(start | ((size as u64) << 32))
        );
        assert!(start >= 0x4e4a000 && start + size as u64 <= RAM as u64);
        let data = m.ram.region(start, size).unwrap();
        // Bind the register-path checkpoints to the exact diagnostic script and ELF.
        assert_eq!(
            to_hex(sha256(data)),
            "6c1ba3538bb335e296c1517579490c76d9deed1e4a979e93ec456b20e203391d"
        );
        let mut at = 0;
        let mut entries = std::collections::BTreeMap::new();
        loop {
            assert_eq!(&data[at..at + 6], b"070701");
            let number = |i: usize| {
                usize::from_str_radix(
                    std::str::from_utf8(&data[at + 6 + i * 8..at + 14 + i * 8]).unwrap(),
                    16,
                )
                .unwrap()
            };
            let (mode, len, major, minor, name_len) =
                (number(1), number(6), number(9), number(10), number(11));
            let end = at + 110 + name_len;
            assert_eq!(data[end - 1], 0);
            let name = std::str::from_utf8(&data[at + 110..end - 1]).unwrap();
            at = end.next_multiple_of(4);
            let bytes = &data[at..at + len];
            at = (at + len).next_multiple_of(4);
            if name == "TRAILER!!!" {
                assert_eq!(len, 0);
                break;
            }
            assert!(entries.insert(name, (mode, major, minor, bytes)).is_none());
        }
        assert!(data[at..].iter().all(|v| *v == 0));
        assert_eq!(entries["bin/busybox"], (0o100755, 0, 0, busybox.as_slice()));
        assert_eq!(entries["init"], (0o100755, 0, 0, INIT));
        assert_eq!(entries["bin/sh"], (0o120777, 0, 0, b"busybox".as_slice()));
        assert_eq!(entries["dev/console"], (0o020600, 5, 1, &[][..]));
        assert_eq!(entries["dev/ttyS0"], (0o020600, 4, 64, &[][..]));
        println!(
            "INITRAMFS address={start:#x} size={size} count={} digest={}",
            entries.len(),
            to_hex(sha256(data))
        );
        if let Some(path) = std::env::var_os("PRISMA_LAB_CPIO_OUT") {
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)
                .unwrap();
            f.write_all(data).unwrap();
        }
        let Ok(count) = std::env::var("PRISMA_LAB_INIT_STEPS") else {
            return;
        };
        let limit = count
            .parse::<usize>()
            .unwrap()
            .clamp(super::super::SHORT_RUN, super::super::EXTENDED);
        m.interpret_only = true;
        let r = super::super::trace(m, limit, |_, _, _, _| Ok(true));
        println!("INIT IR {r:?}");
        assert_eq!(r.dropped, 0);
        assert_ne!(r.reason, Error::GuestPanic, "{r:?}");
        assert!(r.steps >= limit.min(super::super::LIMIT));
        assert!(r.serial.contains("KASLR disabled"));
        if limit >= 1_030_000_000 {
            assert!(r.serial.contains("Linux version 7.2.11+parrot7.1-amd64"));
            assert!(r.serial.contains("RAMDISK:"));
        }
        if limit >= 3_188_375_534 {
            assert_eq!(
                r.context.first_user,
                Some((3_188_375_534, 0x40b300, 0x40b304))
            );
            assert!(r.steps >= limit.min(3_188_665_036), "{r:?}");
        }
        if limit >= super::super::EXTENDED {
            assert!(r.serial.lines().any(|s| s == "PID=1"), "{r:?}");
            assert_eq!(r.context.serial_irqs, 25);
            assert!(r.serial.contains("7.2.11+parrot7.1-amd64 #1 SMP"));
            assert!(r.serial.contains("x86_64 GNU/Linux"));
            assert!(r.serial.contains("built-in shell (ash)"));
            assert!(super::super::has_shell_prompt(r.serial.as_bytes()));
            assert_eq!(
                (r.steps, r.pc, r.path, r.reason),
                (
                    super::super::EXTENDED,
                    0xffff_ffff_8100_1935,
                    0x4647_dd41_eda2_30d9,
                    Error::Limit
                )
            );
        }
        if limit >= 3_188_359_917 {
            assert!(r.steps >= 3_188_359_917, "{r:?}");
            assert!(r.serial.contains("Run /init as init process"));
        }
        if limit >= 1_975_661_727 {
            assert!(r.steps >= 1_975_661_727, "{r:?}");
            assert!(r.serial.contains("i8042: No controller found"));
            assert!(r
                .serial
                .contains("Key type fscrypt-provisioning registered"));
        }
        if limit >= 1_532_096_303 {
            assert!(r.steps >= 1_532_096_303, "{r:?}");
            assert!(r.serial.contains("i8042: Probing ports directly."));
        }
        if limit >= 1_529_327_289 {
            assert!(r.steps >= 1_529_327_289, "{r:?}");
            assert!(r.serial.contains("Freeing initrd memory: 2148K"));
            assert!(!r.serial.contains("Initramfs unpacking failed"));
            assert!(r.serial.contains("serial8250: ttyS0 at I/O 0x3f8"));
        }
        if limit >= 1_474_674_046 {
            assert!(r.steps >= 1_474_674_046, "{r:?}");
            assert!(r
                .serial
                .contains("Trying to unpack rootfs image as initramfs..."));
        }
    }
}

// Pinned static executable only. This test isolates instruction coverage
// before SYSCALL. Only a kernel boot can validate execve and process state.
#[test]
fn verified_lab_image_busybox_entry() {
    let Ok(binary) = std::env::var("PRISMA_LAB_BUSYBOX") else {
        return;
    };
    let bytes = std::fs::read(binary).unwrap();
    busybox_before_syscall(&bytes);
}

#[cfg(test)]
fn busybox_before_syscall(bytes: &[u8]) -> Machine {
    use prisma_runtime::executor::gpr::{RAX, RDI, RSP};
    use prisma_translator::Translator;
    assert_eq!(bytes.len(), BUSYBOX_SIZE);
    assert_eq!(to_hex(sha256(bytes)), BUSYBOX_HASH);

    let mut m = Machine::new(8 << 20);
    m.interpret_only = true;
    for (addr, pte) in [
        (0, 0x1007u64),
        (0x1000, 0x2007),
        (0x2010, 0x400085),
        (0x2018, 0x600087),
    ] {
        m.ram.write(addr, &pte.to_le_bytes()).unwrap();
    }
    // The first three PT_LOADs share the same bias. BSS is zeroed by Machine.
    m.ram.write(0x400000, &bytes[..0x20bba4]).unwrap();
    m.ram.write(0x60d380, &bytes[0x20c380..0x2157d0]).unwrap();
    m.control.paging.write(4, 0x620).unwrap();
    m.control.cpl = 3;
    m.cs = 0x33;
    m.ss = 0x2b;
    m.rip = 0x40b300;
    m.frame.rflags = 0x202;
    m.frame.gpr[RSP] = 0x7ff000;
    m.ram.write(0x7ff800, b"/bin/sh\0/init\0").unwrap();
    // argc, argv, envp and the minimum auxiliary vector for static startup.
    let stack = [
        2u64, 0x7ff800, 0x7ff808, 0, 0, 3, 0x400040, 4, 56, 5, 10, 6, 4096, 9, 0x40b300, 11, 0, 12,
        0, 13, 0, 14, 0, 17, 100, 23, 0, 25, 0x7ff840, 31, 0x7ff808, 0, 0,
    ];
    for (i, word) in stack.into_iter().enumerate() {
        m.ram
            .write(0x7ff000 + i as u64 * 8, &word.to_le_bytes())
            .unwrap();
    }
    let mut t = Translator::for_dispatch();
    for i in 0..100000 {
        let pc = m.rip;
        if m.fetch::<2>(pc) == Ok([15, 5]) {
            println!("first syscall {i} pc={pc:#x} nr={}", m.frame.gpr[RAX]);
            // Verify against the pinned ELF's MOV EDI,0x3001 and MOV EAX,158.
            assert_eq!(
                (pc, m.frame.gpr[RAX], m.frame.gpr[RDI], m.control.cpl),
                (0x40d31e, 158, 0x3001, 3)
            );
            return m;
        }
        if let Err(e) = m.step(&mut t) {
            panic!("step={i} pc={pc:#x} {:?} bytes={:x?}", e, m.fetch::<9>(pc));
        }
    }
    panic!("exceeded instruction budget");
}

// Exercise the pinned ELF's IRELATIVE resolver and the PLT separately
// from the syscall test. Supply a test stack, never a host syscall result.
#[test]
fn verified_lab_image_busybox_plt_copy() {
    use prisma_runtime::executor::gpr::{RDI, RDX, RSI};
    use prisma_translator::Translator;
    let Ok(binary) = std::env::var("PRISMA_LAB_BUSYBOX") else {
        return;
    };
    let bytes = std::fs::read(binary).unwrap();
    let mut m = busybox_before_syscall(&bytes);
    let mut t = Translator::for_dispatch();
    let mut invoke = |m: &mut Machine, entry: u64| invoke_guest(m, &mut t, entry);
    // readelf -rW on the pinned file: 0x613ef8 IRELATIVE 0x42f610.
    let target = invoke(&mut m, 0x42f610);
    assert!((0x401000..0x5b565d).contains(&target));
    m.ram.write(0x613ef8, &target.to_le_bytes()).unwrap();
    // This unit test stops before libc initializes its streaming threshold.
    // A fixed 16 KiB boundary exercises both normal and streaming copies.
    assert_eq!(m.ram.word(0x61d868), Ok(0));
    m.ram.write(0x61d868, &16384u64.to_le_bytes()).unwrap();
    let source: Vec<u8> = (0..32768usize).map(|i| (i * 11 + i / 256) as u8).collect();
    m.ram.write(0x710003, &source).unwrap();
    for n in [
        0usize, 1, 2, 3, 4, 7, 8, 15, 16, 17, 31, 32, 47, 65, 128, 255, 513, 32768,
    ] {
        let mut expected = vec![0xa5; n + 21];
        m.ram.write(0x720000, &expected).unwrap();
        m.frame.gpr[RDI] = 0x720005;
        m.frame.gpr[RSI] = 0x710003;
        m.frame.gpr[RDX] = n as u64;
        let fences = m.fences;
        assert_eq!(invoke(&mut m, 0x401280), 0x720005);
        assert_eq!(m.fences - fences, u64::from(n == 32768));

        expected[5..5 + n].copy_from_slice(&source[..n]);
        let actual = m.ram.region(0x720000, expected.len()).unwrap();
        assert_eq!(
            actual.iter().zip(&expected).position(|(a, b)| a != b),
            None,
            "first mismatch for {n}"
        );
        assert_eq!(m.ram.region(0x710003, n).unwrap(), &source[..n]);
    }
}

#[cfg(test)]
fn invoke_guest(m: &mut Machine, t: &mut prisma_translator::Translator, entry: u64) -> u64 {
    use prisma_runtime::executor::gpr::{RAX, RSP};
    let sentinel = 0x700000u64;
    m.rip = entry;
    m.frame.gpr[RSP] = 0x7fefd8;
    m.ram.write(0x7fefd8, &sentinel.to_le_bytes()).unwrap();
    for _ in 0..8192 {
        if m.rip == sentinel {
            assert_eq!((m.control.cpl, m.frame.gpr[RSP]), (3, 0x7fefe0));
            return m.frame.gpr[RAX];
        }
        let pc = m.rip;
        if let Err(e) = m.step(t) {
            panic!("call pc={pc:#x} error={e:?} code={:x?}", m.fetch::<8>(pc));
        }
    }
    panic!("unreturned guest call at {:#x}", m.rip);
}

#[test]
fn verified_lab_image_busybox_strlen() {
    use prisma_runtime::executor::gpr::RDI;
    let Ok(binary) = std::env::var("PRISMA_LAB_BUSYBOX") else {
        return;
    };
    let bytes = std::fs::read(binary).unwrap();
    let mut m = busybox_before_syscall(&bytes);
    let mut t = prisma_translator::Translator::for_dispatch();
    m.interpret_only = !cfg!(target_arch = "aarch64");
    // The final mapped page has no readable successor. Also test strings
    // starting near an interior boundary and continuing into a second page.
    for end in [0x7fffffu64, 0x710001, 0x710034, 0x710080] {
        for n in [
            0, 1, 2, 7, 8, 14, 15, 16, 17, 31, 32, 47, 48, 49, 63, 64, 65, 127, 128, 129, 255, 511,
            4095,
        ] {
            let start = end - n;
            let mut s = vec![0x81; n as usize + 2];
            s[0] = 0;
            s[n as usize + 1] = 0;
            m.ram.write(start - 1, &s).unwrap();
            m.frame.gpr[RDI] = start;
            assert_eq!(
                invoke_guest(&mut m, &mut t, 0x454350),
                n,
                "start={start:#x}"
            );
            assert_eq!(m.ram.region(start - 1, s.len()).unwrap(), &s[..]);
        }
    }
}

#[test]
fn verified_lab_image_busybox_memset() {
    use prisma_runtime::executor::gpr::{RDI, RDX, RSI};
    let Ok(binary) = std::env::var("PRISMA_LAB_BUSYBOX") else {
        return;
    };
    let bytes = std::fs::read(binary).unwrap();
    let mut m = busybox_before_syscall(&bytes);
    let mut t = prisma_translator::Translator::for_dispatch();
    m.interpret_only = !cfg!(target_arch = "aarch64");
    for n in [
        0usize, 1, 2, 3, 4, 7, 8, 15, 16, 17, 31, 32, 33, 63, 64, 65, 127, 128, 129, 4095, 16384,
    ] {
        for value in [0u64, 0x1234_ab80, u64::MAX] {
            let mut expected = vec![0x5a; n + 35];
            m.ram.write(0x710000, &expected).unwrap();
            m.frame.gpr[RDI] = 0x710003;
            m.frame.gpr[RSI] = value;
            m.frame.gpr[RDX] = n as u64;
            assert_eq!(invoke_guest(&mut m, &mut t, 0x403640), 0x710003);
            expected[3..3 + n].fill(value as u8);
            let actual = m.ram.region(0x710000, expected.len()).unwrap();
            assert_eq!(
                actual.iter().zip(&expected).position(|(a, b)| a != b),
                None,
                "size {n}, value {value:#x}"
            );
        }
    }
}

#[test]
fn verified_lab_image_busybox_save_context() {
    use prisma_runtime::executor::gpr::{RBP, RBX, RDI, RSI};
    let Ok(binary) = std::env::var("PRISMA_LAB_BUSYBOX") else {
        return;
    };
    let mut m = busybox_before_syscall(&std::fs::read(binary).unwrap());
    let mut t = prisma_translator::Translator::for_dispatch();
    m.interpret_only = !cfg!(target_arch = "aarch64");
    let base = 0x710000;
    m.frame.gpr[RDI] = base;
    m.frame.gpr[RSI] = 0;
    m.frame.gpr[RBX] = 0x12345678;
    m.frame.gpr[RBP] = 0xaaaa;
    m.frame.fs_base = 0x720000;
    m.ram.write(base, &[0x55; 96]).unwrap();
    // Entry with save-mask disabled returns without issuing a syscall.
    assert_eq!(invoke_guest(&mut m, &mut t, 0x414250), 0);
    assert_eq!(m.ram.word(base), Ok(0x12345678));
    assert_eq!(m.ram.word(base + 8), Ok(0xaaaau64.rotate_left(17)));
    assert_eq!(m.ram.read::<4>(base + 64), Ok([0; 4]));
    assert_eq!(m.ram.word(base + 88), Ok(0));
}

#[test]
fn verified_lab_image_busybox_packed_mask() {
    let Ok(binary) = std::env::var("PRISMA_LAB_BUSYBOX") else {
        return;
    };
    let mut m = busybox_before_syscall(&std::fs::read(binary).unwrap());
    let mut t = prisma_translator::Translator::for_dispatch();
    m.interpret_only = !cfg!(target_arch = "aarch64");
    m.rip = 0x4edd5c;
    m.frame.set_xmm(0, [0x81; 16]);
    // PCMPEQD xmm0,xmm0 followed by MOVAPS [RIP+disp32],xmm0.
    m.ram.write(0x613c9f, &[0x11; 18]).unwrap();
    m.step(&mut t).unwrap();
    assert_eq!(m.frame.xmm(0), Some([255; 16]));
    assert_eq!(m.rip, 0x4edd60);
    m.step(&mut t).unwrap();
    assert_eq!(m.rip, 0x4edd67);
    let mut expected = [0x11; 18];
    expected[1..17].fill(255);
    assert_eq!(m.ram.read::<18>(0x613c9f), Ok(expected));

    // A second basic block in the callee mixes two qwords and writes
    // the modular sum to an unaligned pointer. Supply entry registers.
    m.rip = 0x4ed916;
    m.frame.gpr[0] = 0x710000;
    m.frame.gpr[2] = 0x720003;
    m.frame.gpr[6] = 7;
    m.frame.set_xmm(1, 3u128.to_le_bytes());
    for (i, word) in [u64::MAX, 0xaa, 0xbb, 0x1234].into_iter().enumerate() {
        m.ram
            .write(0x710010 + i as u64 * 8, &word.to_le_bytes())
            .unwrap();
    }
    for _ in 0..7 {
        m.step(&mut t).unwrap();
    }
    assert_eq!(m.rip, 0x4ed935);
    assert_eq!(m.ram.word(0x720003), Ok(2));
    assert_eq!(m.ram.word(0x72000b), Ok(0x123b));
}

#[test]
fn verified_lab_image_busybox_strcmp() {
    use prisma_runtime::executor::gpr::{RDI, RSI};
    let Ok(binary) = std::env::var("PRISMA_LAB_BUSYBOX") else {
        return;
    };
    let bytes = std::fs::read(binary).unwrap();
    let mut m = busybox_before_syscall(&bytes);
    let mut t = prisma_translator::Translator::for_dispatch();
    m.interpret_only = !cfg!(target_arch = "aarch64");
    // Each input terminates at or before the final mapped byte, with
    // all possible relative alignments and both pointer orders.
    for entry in [0x430360, 0x4317b0] {
        for n in [0usize, 1, 7, 8, 15, 16, 17, 31, 32, 63, 64, 65, 255, 1023] {
            let a = 0x7fffff - n as u64;
            let mut lhs = vec![0x81; n + 1];
            lhs[n] = 0;
            m.ram.write(a, &lhs).unwrap();
            for alignment in 0..16 {
                let b = 0x710000 + alignment;
                for (i, value, want) in [
                    (n, 0, 0),
                    (n, 255, -255),
                    (n / 2, 1, if n == 0 { -1 } else { 128 }),
                ] {
                    let mut rhs = lhs.clone();
                    rhs.push(0);
                    rhs[i] = value;
                    m.ram.write(b, &rhs).unwrap();
                    for (rdi, rsi, expected) in [(a, b, want), (b, a, -want)] {
                        m.frame.gpr[RDI] = rdi;
                        m.frame.gpr[RSI] = rsi;
                        assert_eq!(
                            invoke_guest(&mut m, &mut t, entry) as i32,
                            expected,
                            "entry={entry:#x}, rdi={rdi:#x}, rsi={rsi:#x}, n={n}, i={i}"
                        );
                    }
                    assert_eq!(m.ram.region(b, rhs.len()).unwrap(), rhs);
                }
            }
            assert_eq!(m.ram.region(a, lhs.len()).unwrap(), lhs);
        }
    }
}

#[test]
fn verified_lab_image_busybox_sleep_timespec() {
    use prisma_runtime::executor::gpr::{RAX, RBX, RDI, RSI, RSP};
    let Ok(binary) = std::env::var("PRISMA_LAB_BUSYBOX") else {
        return;
    };
    let mut m = busybox_before_syscall(&std::fs::read(binary).unwrap());
    let mut t = prisma_translator::Translator::for_dispatch();
    m.interpret_only = !cfg!(target_arch = "aarch64");
    m.frame.fs_base = 0x720000;
    m.ram.write(0x61d6c0, &0x720100u64.to_le_bytes()).unwrap();
    m.frame.gpr[RSP] = 0x7fe000;
    m.frame.gpr[RBX] = 0x710000;
    m.ram.write(0x7fe008, &[255; 8]).unwrap();
    m.rip = 0x59005c;
    for _ in 0..4 {
        m.step(&mut t).unwrap();
    }
    assert_eq!(m.rip, 0x59006c);
    assert_eq!(m.ram.word(0x7fe008), Ok(0));
    // Start at the integer conversion after argument parsing. Exercise the
    // real caller and timespec calculation, stopping before the sleep call.
    m.frame.gpr[RAX] = 120;
    m.rip = 0x5a9353;
    m.step(&mut t).unwrap();
    m.rip = 0x590071;
    for _ in 0..48 {
        if m.rip == 0x5a9415 {
            break;
        }
        let pc = m.rip;
        m.step(&mut t).unwrap_or_else(|e| panic!("{pc:#x} {e:?}"));
    }
    assert_eq!(m.rip, 0x5a9415);
    let req = m.frame.gpr[RDI];
    assert_eq!(req, m.frame.gpr[RSI]);
    assert_eq!(m.ram.word(req), Ok(120));
    assert_eq!(m.ram.word(req + 8), Ok(0));
}
