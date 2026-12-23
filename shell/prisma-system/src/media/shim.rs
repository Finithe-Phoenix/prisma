//! Exercise the original shim startup up to (but not including) efi_main.
use super::{u16_at, u32_at, BootMedia, IMAGE_SIZE};
use crate::cpu::Step;
use crate::events::{Error, Machine};
use prisma_runtime::executor::gpr::{RAX, RCX, RDI, RDX, RSI, RSP};
use prisma_translator::Translator;
use std::{fs::File, io::Read};

const BASE: u64 = 0x20_0000;
const MAIN: u64 = BASE + 0x274a3;
const SP: u64 = 0x7f_ffd8;
mod firmware;
use firmware::{HANDLE, TABLE};

fn load(media: &BootMedia) -> Result<Machine, Error> {
    // Only BootMedia can supply these bytes. This shim uses a single ABSOLUTE
    // PE relocation and performs its own dynamic relocation in _start.
    let raw = media.bootx64();
    let pe = u32_at(raw, 0x3c) as usize;
    let opt = pe + 24;
    let count = u16_at(raw, pe + 6) as usize;
    let entry = u32_at(raw, opt + 16);
    let size = u32_at(raw, opt + 56);
    if raw.get(pe..pe + 4) != Some(b"PE\0\0")
        || u16_at(raw, pe + 4) != 0x8664
        || u16_at(raw, pe + 20) != 240
        || u16_at(raw, opt) != 0x20b
        || u16_at(raw, opt + 68) != 10
        || size != 0xde000
        || entry != 0x25000
        || u32_at(raw, opt + 60) != 4096
        || count != 10
        || raw[opt + 24..opt + 32] != [0; 8]
    {
        return Err(Error::Image);
    }
    let mut m = Machine::try_new(8 << 20)?;
    m.identity64()?;
    m.ram.write(BASE, &raw[..4096])?;
    let mut end = 4096u32;
    let mut executable = false;
    for s in raw[opt + 240..opt + 240 + count * 40].as_chunks::<40>().0 {
        let len = u32_at(s, 8);
        let rva = u32_at(s, 12);
        let offset = u32_at(s, 20) as usize;
        if rva < end || rva > size || len > size - rva {
            return Err(Error::Image);
        }
        end = rva + len;
        executable |= (rva..end).contains(&entry) && u32_at(s, 36) & 0x2000_0000 != 0;
        let n = len.min(u32_at(s, 16)) as usize;
        let section = raw
            .get(offset..)
            .and_then(|r| r.get(..n))
            .ok_or(Error::Image)?;
        m.ram.write(BASE + u64::from(rva), section)?;
    }
    if !executable || m.ram.read::<10>(BASE + 0x89000)? != [0, 0, 0, 0, 10, 0, 0, 0, 0, 0] {
        return Err(Error::Image);
    }
    firmware::install(&mut m, BASE, size)?;
    m.frame.gpr[RSP] = SP;
    m.frame.gpr[RCX] = HANDLE;
    m.frame.gpr[RDX] = TABLE;
    m.frame.rflags = 2;
    m.rip = BASE + u64::from(entry);
    m.interpret_only = !cfg!(target_arch = "aarch64");
    Ok(m)
}

fn fixture() -> Option<BootMedia> {
    if let Some(iso) = std::env::var_os("PRISMA_LAB_ISO") {
        return Some(BootMedia::read(&mut File::open(iso).unwrap()).unwrap());
    }
    // Android can exercise the same verified partition without copying a 7 GiB ISO.
    let mut src = File::open(std::env::var_os("PRISMA_LAB_ESP")?).unwrap();
    assert_eq!(src.metadata().unwrap().len(), IMAGE_SIZE as u64);
    let mut image = vec![0; IMAGE_SIZE].into_boxed_slice();
    src.read_exact(&mut image).unwrap();
    Some(BootMedia::from_image(479, image).unwrap())
}

#[test]
fn verified_lab_image_efi_shim_reaches_main() {
    let Some(media) = fixture() else { return };
    let mut m = load(&media).unwrap();
    let mut translator = Translator::for_dispatch();
    let mut jit = 0;
    let mut steps = 0;
    while m.rip != MAIN {
        let pc = m.rip;
        assert!(
            steps < 60_000 && (BASE + 0x25000..BASE + 0x88abb).contains(&pc),
            "steps={steps} rip={pc:#x}"
        );
        match m.step(&mut translator) {
            Ok(Step::Translated) => jit += 1,
            Ok(Step::System) => {}
            other => panic!("steps={steps} rip={pc:#x} {other:?}"),
        }
        steps += 1;
    }
    assert_eq!(m.frame.gpr[RAX], 0);
    assert_eq!(m.frame.gpr[RDI], HANDLE);
    assert_eq!(m.frame.gpr[RSI], TABLE);
    assert_eq!(m.frame.gpr[RSP], SP - 16);
    assert_eq!(m.ram.word(SP - 16).unwrap(), BASE + 0x25024);
    // Compare guest results with the pristine addends in the original file.
    let (rela, tail) = media.bootx64()[0xbc000..0xd7ff0].as_chunks::<24>();
    assert_eq!((rela.len(), tail.len()), (4778, 0));
    for r in rela {
        let word = |i: usize| u64::from_le_bytes(r[i..i + 8].try_into().unwrap());
        assert_eq!(word(8), 8);
        assert_eq!(m.ram.word(BASE + word(0)).unwrap(), BASE + word(16));
    }
    #[cfg(target_arch = "aarch64")]
    assert!(jit > 0);
    println!(
        "shim steps={steps} jit={jit} rip={MAIN:#x} checked={}",
        rela.len()
    );
}

#[test]
fn efi_identity_map_rejects_partial_pages_and_keeps_stack_mapped() {
    for size in [0, 0x6000, (2 << 20) + 1] {
        assert_eq!(
            Machine::try_new(size).unwrap().identity64(),
            Err(Error::Limit)
        );
    }
    let mut m = Machine::try_new(8 << 20).unwrap();
    m.identity64().unwrap();
    m.store(SP, &HANDLE.to_le_bytes(), 0).unwrap();
    assert_eq!(m.ram.word(SP), Ok(HANDLE));
    assert!(m.store(8 << 20, &[1], 0).is_err());
}

#[test]
fn verified_lab_image_efi_shim_consumes_loaded_image() {
    let Some(media) = fixture() else { return };
    let mut m = load(&media).unwrap();
    let mut t = Translator::for_dispatch();
    assert_eq!(m.ram.read::<4>(BASE + 0xbbf8c), Ok(4u32.to_le_bytes()));
    let mut calls = 0;
    let mut jit = 0;
    let mut steps = 0;
    while m.rip != BASE + 0x8600b {
        let pc = m.rip;
        assert!(steps < 60_000, "steps={steps} rip={pc:#x}");
        if pc == firmware::HANDLE_PROTOCOL {
            assert_eq!(m.ram.word(m.frame.gpr[RSP]), Ok(BASE + 0x85ff4));
            assert_eq!(m.frame.gpr[RCX], HANDLE);
            assert_eq!(m.frame.gpr[RDX], BASE + 0xbbf30);
            firmware::dispatch(&mut m).unwrap();
            assert_eq!(m.frame.gpr[RAX], 0);
            calls += 1;
        } else {
            assert!(
                (BASE + 0x25000..BASE + 0x88abb).contains(&pc),
                "steps={steps} rip={pc:#x}"
            );
        }
        match m.step(&mut t) {
            Ok(Step::Translated) => jit += 1,
            Ok(Step::System) => {}
            other => panic!("steps={steps} rip={pc:#x} {other:?}"),
        }
        steps += 1;
    }
    assert_eq!(calls, 1);
    assert_eq!(m.ram.word(BASE + 0xbd948), Ok(TABLE));
    assert_eq!(m.ram.word(BASE + 0xbd950), Ok(HANDLE));
    // InitializeLib copies ImageDataType from the returned protocol.
    assert_eq!(m.ram.read::<4>(BASE + 0xbbf8c), Ok(2u32.to_le_bytes()));
    #[cfg(target_arch = "aarch64")]
    assert!(jit > 0);
    println!(
        "shim HandleProtocol calls={calls} steps={steps} jit={jit} rip={:#x}",
        m.rip
    );
}
