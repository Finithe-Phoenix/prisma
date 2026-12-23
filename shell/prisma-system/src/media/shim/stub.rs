//! Entry to the pinned x86-64 Linux EFI stub mapped by GRUB.
use super::{Error, Machine, RCX, RDX, RSP, TABLE};
use prisma_cache::sha256::{sha256, to_hex};
use prisma_runtime::executor::gpr::{RDI, RSI};
use std::ops::Range;

pub(super) const ENTRY: u64 = 0xd9c07f;
const TEXT: u64 = 0x5000;
const LEN: usize = 0xda4000;
const END: u64 = 0xe16000;
const FIRST_CALL: u64 = 0xd9ac62;
const HASH: &str = "88f3efe48c269a83294cc431b165968d0d2fb730142967b57fcf9268424eedea";

pub(super) fn admit(m: &Machine, source: u64) -> Result<Range<u64>, Error> {
    let base = m.rip.checked_sub(ENTRY).ok_or(Error::Image)?;
    if !base.is_multiple_of(4096)
        || base < 8 << 20
        || base.checked_add(END).is_none_or(|end| end > source)
        || m.frame.gpr[RCX] == 0
        || m.frame.gpr[RDX] != TABLE
    {
        return Err(Error::Image);
    }
    let code = m.ram.region(base + TEXT, LEN)?;
    // This PE has no base relocations. Its .text is identical at both addresses.
    if to_hex(sha256(code)) != HASH
        || code
            != m.ram
                .region(source.checked_add(TEXT).ok_or(Error::Image)?, LEN)?
    {
        return Err(Error::Image);
    }
    Ok(base + TEXT..base + TEXT + LEN as u64)
}

pub(super) fn initrd_matches(m: &Machine, buffer: u64) -> bool {
    use crate::linux::{INITRD_HASH, INITRD_SIZE};
    buffer >= 8 << 20
        && m.ram
            .region(buffer, INITRD_SIZE)
            .is_ok_and(|bytes| to_hex(sha256(bytes)) == INITRD_HASH)
}

#[test]
fn efi_initrd_rejects_short_or_wrapped_guest_ranges() {
    let m = Machine::try_new(16 << 20).unwrap();
    for ptr in [0, 8 << 20, u64::MAX] {
        assert!(!initrd_matches(&m, ptr));
    }
}

pub(super) fn first_call(m: &Machine, entry: u64, handle: u64) -> bool {
    let Some(base) = entry.checked_sub(ENTRY) else {
        return false;
    };
    m.rip == base + FIRST_CALL
        && m.frame.gpr[RDI] == handle
        && m.frame.gpr[RSI] == TABLE
        && m.frame.gpr[RDX] == 0
        && m.ram.word(m.frame.gpr[RSP]) == Ok(entry + 16)
}

#[test]
fn verified_lab_image_efi_linux_stub_rejects_wrong_entry_arguments_and_modified_text() {
    let Some(path) = std::env::var_os("PRISMA_LAB_ISO") else {
        return;
    };
    let mut src = std::fs::File::open(path).unwrap();
    let mut bytes = vec![0; crate::linux::LENGTH];
    crate::media::read_at(&mut src, 3_769_931, &mut bytes).unwrap();
    let mut m = Machine::try_new(40 << 20).unwrap();
    let base = 8 << 20;
    let source = 24 << 20;
    m.ram.write(source, &bytes).unwrap();
    m.ram.write(base, &bytes).unwrap();
    m.rip = base + ENTRY;
    m.frame.gpr[RCX] = super::HANDLE;
    assert!(admit(&m, source).is_err());
    m.frame.gpr[RDX] = TABLE;
    assert!(admit(&m, source).unwrap().contains(&m.rip));
    m.rip += 1;
    assert!(admit(&m, source).is_err());
    m.rip -= 1;
    m.ram.write(m.rip, &[0]).unwrap();
    assert!(admit(&m, source).is_err());
}

// Bytes at ELF file offset 0x2cdeec0 in the pinned, decompressed vmlinux.
// KASLR can change the physical address. The EFI stub chooses it.
const ENTRY_BYTES: [u8; 16] = [
    0x49, 0x89, 0xf7, 0x48, 0x8d, 0x25, 0x7e, 0x50, 0x72, 0xff, 0xb9, 0x01, 0x01, 0x00, 0xc0, 0x31,
];

pub(super) fn check_handoff(m: &mut Machine, initrd: u64) -> Result<u64, Error> {
    let params = m.frame.gpr[RSI];
    if params == 0 || m.rip < 8 << 20 || m.fetch::<16>(m.rip)? != ENTRY_BYTES {
        return Err(Error::Image);
    }
    let bytes = m.ram.region(params, 4096)?;
    let word = |at: usize| u64::from(super::u32_at(bytes, at));
    let wide = |lo, hi| word(lo) | (word(hi) << 32);
    if &bytes[0x1c0..0x1c4] != b"EL64"
        || wide(0x1c4, 0x1d8) != TABLE
        || !(1..=128).contains(&bytes[0x1e8])
        || wide(0x218, 0xc0) != initrd
        || wide(0x21c, 0xc4) != crate::linux::INITRD_SIZE as u64
        || wide(0x228, 0xc8) == 0
    {
        return Err(Error::Image);
    }
    Ok(params)
}

#[test]
fn efi_handoff_checks_the_guest_entry_and_high_words_of_boot_params() {
    let mut m = Machine::try_new(16 << 20).unwrap();
    m.identity64().unwrap();
    m.rip = 9 << 20;
    m.ram.write(m.rip, &ENTRY_BYTES).unwrap();
    let p = 0x40000;
    let rd = 12 << 20;
    m.frame.gpr[RSI] = p;
    m.ram.write(p + 0x1c0, b"EL64").unwrap();
    m.ram.write(p + 0x1e8, &[3]).unwrap();
    for (at, value) in [
        (0x1c4, TABLE),
        (0x218, rd),
        (0x21c, crate::linux::INITRD_SIZE as u64),
        (0x228, 0x60000),
    ] {
        m.ram.write(p + at, &(value as u32).to_le_bytes()).unwrap();
    }
    assert_eq!(check_handoff(&mut m, rd), Ok(p));
    for at in [0xc0, 0xc4, 0x1d8] {
        m.ram.write(p + at, &[1]).unwrap();
        assert_eq!(check_handoff(&mut m, rd), Err(Error::Image));
        m.ram.write(p + at, &[0]).unwrap();
    }
    m.ram.write(m.rip, &[0]).unwrap();
    assert_eq!(check_handoff(&mut m, rd), Err(Error::Image));
    m.frame.gpr[RSI] = u64::MAX;
    m.ram.write(m.rip, &ENTRY_BYTES).unwrap();
    assert!(check_handoff(&mut m, rd).is_err());
}
