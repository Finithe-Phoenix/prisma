//! Admit the GRUB code actually relocated by the pinned guest shim.
use super::{BootMedia, Error, Machine, BASE, HANDLE, RCX, RDX, RSP, TABLE};
use std::ops::Range;
// Bound the work even if several pages resemble a Linux setup header.
pub(super) fn kernel_in_ram(m: &Machine) -> Option<u64> {
    use crate::linux::{EXPECTED, LENGTH};
    use prisma_cache::sha256::{sha256, to_hex};
    let end = m.ram.len().checked_sub(LENGTH)?;
    (8 << 20..=end)
        .step_by(4096)
        .map(|n| n as u64)
        .filter(|&p| m.ram.read::<2>(p) == Ok(*b"MZ") && m.ram.read::<4>(p + 0x202) == Ok(*b"HdrS"))
        .take(8)
        .find(|&p| {
            m.ram
                .region(p, LENGTH)
                .is_ok_and(|v| to_hex(sha256(v)) == EXPECTED)
        })
}

#[test]
fn verified_lab_image_efi_guest_kernel_requires_the_whole_original_image() {
    let Some(path) = std::env::var_os("PRISMA_LAB_ISO") else {
        return;
    };
    let mut src = std::fs::File::open(path).unwrap();
    let mut bytes = vec![0; crate::linux::LENGTH];
    crate::media::read_at(&mut src, 3_769_931, &mut bytes).unwrap();
    let mut m = Machine::try_new(24 << 20).unwrap();
    m.ram.write(9 << 20, &bytes).unwrap();
    assert_eq!(kernel_in_ram(&m), Some(9 << 20));
    m.ram
        .write(
            (9 << 20) + bytes.len() as u64 - 1,
            &[bytes[bytes.len() - 1] ^ 1],
        )
        .unwrap();
    assert_eq!(kernel_in_ram(&m), None);
}

const TEXT: Range<usize> = 0x1000..0xe000;
const RELOC: Range<usize> = 0x241000..0x243000;

fn relocated_text(raw: &[u8], base: u64) -> Result<Vec<u8>, Error> {
    let mut text = raw.get(TEXT).ok_or(Error::Image)?.to_vec();
    let mut reloc = raw.get(RELOC).ok_or(Error::Image)?;
    let mut seen = 0;
    while !reloc.is_empty() {
        let hdr = reloc.get(..8).ok_or(Error::Image)?;
        let page = super::u32_at(hdr, 0) as usize;
        let size = super::u32_at(hdr, 4) as usize;
        if size < 8 || !size.is_multiple_of(4) || size > reloc.len() {
            return Err(Error::Image);
        }
        for item in reloc[8..size].as_chunks::<2>().0 {
            let record = u16::from_le_bytes(*item);
            match record >> 12 {
                0 => continue,
                10 => {}
                _ => return Err(Error::Image),
            }
            let rva = page + usize::from(record & 0xfff);
            if TEXT.contains(&rva) {
                let i = rva - TEXT.start;
                let slot = text.get_mut(i..i + 8).ok_or(Error::Image)?;
                let addr = u64::from_le_bytes(slot[..].try_into().unwrap());
                slot.copy_from_slice(&addr.checked_add(base).ok_or(Error::Image)?.to_le_bytes());
                seen += 1;
            }
        }
        reloc = &reloc[size..];
    }
    if seen != 1506 {
        return Err(Error::Image);
    }
    Ok(text)
}

pub(super) fn admit(m: &Machine, media: &BootMedia) -> Result<Range<u64>, Error> {
    let base = m.rip.checked_sub(TEXT.start as u64).ok_or(Error::Image)?;
    if !base.is_multiple_of(4096)
        || base < 8 << 20
        || m.frame.gpr[RCX] != HANDLE
        || m.frame.gpr[RDX] != TABLE
        || m.ram.word(m.frame.gpr[RSP])? != BASE + 0x25de5
    {
        return Err(Error::Image);
    }
    m.ram.check(base, RELOC.end)?;
    let expected = relocated_text(media.grubx64(), base)?;
    if m.ram.region(m.rip, expected.len())? != expected {
        return Err(Error::Image);
    }
    Ok(m.rip..base + TEXT.end as u64)
}

#[test]
fn verified_lab_image_efi_grub_rejects_unrelocated_or_modified_code() {
    let Some(media) = super::fixture() else {
        return;
    };
    let mut m = super::load(&media).unwrap();
    let base = 8u64 << 20;
    m.rip = base + TEXT.start as u64;
    m.ram
        .write(m.frame.gpr[RSP], &(BASE + 0x25de5).to_le_bytes())
        .unwrap();
    m.ram.write(m.rip, &media.grubx64()[TEXT]).unwrap();
    assert_eq!(admit(&m, &media), Err(Error::Image));
    let text = relocated_text(media.grubx64(), base).unwrap();
    m.ram.write(m.rip, &text).unwrap();
    assert_eq!(admit(&m, &media), Ok(m.rip..base + TEXT.end as u64));
    m.ram.write(m.rip + 7, &[text[7] ^ 1]).unwrap();
    assert_eq!(admit(&m, &media), Err(Error::Image));
}

#[cfg(all(not(debug_assertions), any(target_os = "linux", target_os = "android")))]
#[test]
fn verified_lab_image_efi_shim_transfers_control_to_grub() {
    use std::{fs, os::unix::fs::PermissionsExt};
    let Some(media) = super::fixture() else {
        return;
    };
    let dir = crate::block::tests::Sandbox::new();
    fs::set_permissions(&dir.0, fs::Permissions::from_mode(0o700)).unwrap();
    let report = media.start_grub_with_store(&dir.0).unwrap();
    println!(
        "GRUB entry={:#x} main={:#x} {report:?}",
        report.grub_entry, report.rip
    );
    assert_eq!(report.grub_bytes, media.grubx64().len());
    assert_eq!(report.rip, report.grub_entry + 0x7e92);
    #[cfg(target_arch = "aarch64")]
    assert!(report.jit > 0);
}

#[cfg(all(not(debug_assertions), any(target_os = "linux", target_os = "android")))]
#[test]
fn verified_lab_image_efi_grub_finds_modules_and_reads_memory_map() {
    use std::{fs, os::unix::fs::PermissionsExt};
    let Some(media) = super::fixture() else {
        return;
    };
    let dir = crate::block::tests::Sandbox::new();
    fs::set_permissions(&dir.0, fs::Permissions::from_mode(0o700)).unwrap();
    let report = media.grub_console_with_store(&dir.0).unwrap();
    assert!(report.console_output.contains("GNU GRUB"));
    // GRUB stores milliseconds per cycle in Q32. Its PIT interval rounds to 55 ms.
    assert!((42_500..=43_500).contains(&report.clock_scale));
    println!("GRUB console={:#x} {report:?}", report.rip);
    assert!(report.map_accepted);
    assert_eq!(report.modules, 100);
    assert!(report.module_steps > 0);
    assert_eq!(report.grub_heap_pages, 8192);
    assert!(report.grub_steps > 530);
    #[cfg(target_arch = "aarch64")]
    assert!(report.jit > 0);
}
