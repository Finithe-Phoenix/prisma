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
