//! Guest tables for bounded startup of the verified shim.
//! Unimplemented service slots remain null. No guest pointer is a host address.
use crate::events::{Error, Machine};
#[cfg(test)]
use prisma_runtime::executor::gpr::{R8, RAX, RCX, RDX};
mod console;
mod input;
pub(crate) use input::READ_KEY;
mod services;
pub(crate) use services::Runtime;
pub(super) use services::*;

pub(super) const HANDLE: u64 = 0x10000;
pub(super) const TABLE: u64 = 0x12000;
const BOOT: u64 = 0x13000;
const RUNTIME: u64 = 0x14000;
const IMAGE: u64 = 0x15000;
const DEVICE: u64 = 0x11000;
const CD_PATH: u64 = 0x15100;
const BOOT_PATH: u64 = 0x15200;
const DEVICE_PATH: [u8; 16] = [
    0x91, 0x6e, 0x57, 0x09, 0x3f, 0x6d, 0xd2, 0x11, 0x8e, 0x39, 0, 0xa0, 0xc9, 0x69, 0x72, 0x3b,
];
const END_NODE: [u8; 4] = [0x7f, 0xff, 4, 0];
pub(super) const HANDLE_PROTOCOL: u64 = 0x16000;
const LOADED_IMAGE: [u8; 16] = [
    0xa1, 0x31, 0x1b, 0x5b, 0x62, 0x95, 0xd2, 0x11, 0x8e, 0x3f, 0x00, 0xa0, 0xc9, 0x69, 0x72, 0x3b,
];
const INVALID: u64 = (1 << 63) | 2;
const UNSUPPORTED: u64 = (1 << 63) | 3;

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for b in data {
        crc ^= u32::from(*b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ ((crc & 1).wrapping_neg() & 0xedb88320);
        }
    }
    !crc
}

fn seal(table: &mut [u8], signature: &[u8; 8]) {
    let size = table.len() as u32;
    table[..8].copy_from_slice(signature);
    table[8..12].copy_from_slice(&0x0002_0064u32.to_le_bytes());
    table[12..16].copy_from_slice(&size.to_le_bytes());
    table[16..24].fill(0);
    let sum = crc32(table);
    table[16..20].copy_from_slice(&sum.to_le_bytes());
}

pub(super) fn install(m: &mut Machine, base: u64, size: u32) -> Result<(), Error> {
    m.ram.check(base, size as usize)?;
    let mut system = [0u8; 120];
    system[88..96].copy_from_slice(&RUNTIME.to_le_bytes());
    system[96..104].copy_from_slice(&BOOT.to_le_bytes());
    console::install(m, &mut system)?;
    input::install(m, &mut system)?;
    seal(&mut system, b"IBI SYST");
    let mut boot = [0u8; 376];
    boot[152..160].copy_from_slice(&HANDLE_PROTOCOL.to_le_bytes());
    boot[40..48].copy_from_slice(&ALLOCATE_PAGES.to_le_bytes());
    boot[48..56].copy_from_slice(&FREE_PAGES.to_le_bytes());
    boot[192..200].copy_from_slice(&INSTALL_TABLE.to_le_bytes());
    boot[232..240].copy_from_slice(&EXIT_BOOT_SERVICES.to_le_bytes());
    boot[248..256].copy_from_slice(&STALL.to_le_bytes());
    boot[256..264].copy_from_slice(&WATCHDOG.to_le_bytes());
    boot[280..288].copy_from_slice(&OPEN_PROTOCOL.to_le_bytes());
    boot[288..296].copy_from_slice(&CLOSE_PROTOCOL.to_le_bytes());
    boot[312..320].copy_from_slice(&LOCATE_BUFFER.to_le_bytes());
    boot[320..328].copy_from_slice(&LOCATE_PROTOCOL.to_le_bytes());
    boot[328..336].copy_from_slice(&ADD_PROTOCOLS.to_le_bytes());
    boot[336..344].copy_from_slice(&REMOVE_PROTOCOLS.to_le_bytes());
    boot[56..64].copy_from_slice(&GET_MAP.to_le_bytes());
    boot[64..72].copy_from_slice(&ALLOCATE_POOL.to_le_bytes());
    boot[72..80].copy_from_slice(&FREE_POOL.to_le_bytes());
    boot[176..184].copy_from_slice(&LOCATE_HANDLE.to_le_bytes());
    boot[184..192].copy_from_slice(&LOCATE_DEVICE_PATH.to_le_bytes());
    seal(&mut boot, b"BOOTSERV");
    let mut rt = [0u8; 136];
    for slot in rt[24..].as_chunks_mut::<8>().0 {
        slot.copy_from_slice(&RT_UNSUPPORTED.to_le_bytes());
    }
    rt[56..64].copy_from_slice(&SET_VIRTUAL_MAP.to_le_bytes());
    rt[72..80].copy_from_slice(&GET_VARIABLE.to_le_bytes());
    rt[88..96].copy_from_slice(&SET_VARIABLE.to_le_bytes());
    rt[128..136].copy_from_slice(&QUERY_INFO.to_le_bytes());
    seal(&mut rt, b"RUNTSERV");
    let mut image = [0u8; 96];
    image[..4].copy_from_slice(&0x1000u32.to_le_bytes());
    image[16..24].copy_from_slice(&TABLE.to_le_bytes());
    image[24..32].copy_from_slice(&DEVICE.to_le_bytes());
    image[32..40].copy_from_slice(&BOOT_PATH.to_le_bytes());
    // The initial catalog entry is BIOS. The next one names the EFI partition.
    let mut cd = [0u8; 28];
    cd[..4].copy_from_slice(&[4, 2, 24, 0]);
    cd[4..8].copy_from_slice(&1u32.to_le_bytes());
    cd[8..16].copy_from_slice(&479u64.to_le_bytes());
    let blocks = crate::media::IMAGE_SIZE / crate::media::BLOCK;
    cd[16..24].copy_from_slice(&(blocks as u64).to_le_bytes());
    cd[24..].copy_from_slice(&END_NODE);
    m.ram.write(CD_PATH, &cd)?;
    let mut path = vec![4, 4, 0, 0];
    for c in r"\EFI\BOOT\BOOTX64.EFI".encode_utf16().chain([0]) {
        path.extend_from_slice(&c.to_le_bytes());
    }
    let len = path.len() as u16;
    path[2..4].copy_from_slice(&len.to_le_bytes());
    path.extend_from_slice(&END_NODE);
    m.ram.write(BOOT_PATH, &path)?;
    image[64..72].copy_from_slice(&base.to_le_bytes());
    image[72..80].copy_from_slice(&u64::from(size).to_le_bytes());
    image[80..84].copy_from_slice(&1u32.to_le_bytes()); // EfiLoaderCode
    image[84..88].copy_from_slice(&2u32.to_le_bytes()); // EfiLoaderData
    m.ram.write(TABLE, &system)?;
    m.ram.write(BOOT, &boot)?;
    m.ram.write(RUNTIME, &rt)?;
    m.ram.write(IMAGE, &image)?;
    // The CPU executes RET itself, including its stack and paging checks.
    for addr in [
        HANDLE_PROTOCOL,
        STALL,
        WATCHDOG,
        OPEN_PROTOCOL,
        CLOSE_PROTOCOL,
        LOCATE_PROTOCOL,
        LOCATE_BUFFER,
        ADD_PROTOCOLS,
        REMOVE_PROTOCOLS,
        ALLOCATE_PAGES,
        FREE_PAGES,
        GET_MAP,
        EXIT_BOOT_SERVICES,
        INSTALL_TABLE,
        GET_VARIABLE,
        ALLOCATE_POOL,
        FREE_POOL,
        LOCATE_HANDLE,
        LOCATE_DEVICE_PATH,
        SET_VARIABLE,
        SET_VIRTUAL_MAP,
        RT_UNSUPPORTED,
        QUERY_INFO,
    ] {
        m.ram.write(addr, &[0xc3])?;
    }
    Ok(())
}

#[test]
fn efi_header_crc_and_loaded_image_layout() {
    assert_eq!(crc32(b"123456789"), 0xcbf43926);
    let mut m = Machine::try_new(2 << 20).unwrap();
    install(&mut m, 0x100000, 0xde000).unwrap();
    for (addr, size) in [(TABLE, 120), (BOOT, 376), (RUNTIME, 136)] {
        let mut header = m.ram.region(addr, size).unwrap().to_vec();
        let stored = u32::from_le_bytes(header[16..20].try_into().unwrap());
        header[16..20].fill(0);
        assert_eq!(crc32(&header), stored);
    }
    assert_eq!(m.ram.word(IMAGE + 64), Ok(0x100000));
    assert_eq!(m.ram.word(IMAGE + 72), Ok(0xde000));
}

#[test]
fn efi_handle_protocol_requires_a_valid_call_and_mapped_output() {
    let mut m = Machine::try_new(2 << 20).unwrap();
    m.identity64().unwrap();
    install(&mut m, 0x100000, 0xde000).unwrap();
    assert_eq!(Services::new().dispatch(&mut m), Err(Error::Unsupported));
    m.rip = HANDLE_PROTOCOL;
    m.frame.gpr[RDX] = 0x18000;
    m.frame.gpr[R8] = 0x19000;
    Services::new().dispatch(&mut m).unwrap();
    assert_eq!(m.frame.gpr[RAX], INVALID);
    m.frame.gpr[RCX] = HANDLE;
    Services::new().dispatch(&mut m).unwrap();
    assert_eq!(m.frame.gpr[RAX], UNSUPPORTED);
    assert_eq!(m.ram.word(0x19000), Ok(0));
    m.ram.write(0x18000, &LOADED_IMAGE).unwrap();
    Services::new().dispatch(&mut m).unwrap();
    assert_eq!(m.frame.gpr[RAX], 0);
    assert_eq!(m.ram.word(0x19000), Ok(IMAGE));
    m.frame.gpr[R8] = 2 << 20;
    assert!(matches!(
        Services::new().dispatch(&mut m),
        Err(Error::PageFault(_))
    ));
    m.control.cpl = 3;
    assert_eq!(Services::new().dispatch(&mut m), Err(Error::Unsupported));
}

#[test]
fn efi_device_path_identifies_the_catalog_partition_and_file() {
    let mut m = Machine::try_new(8 << 20).unwrap();
    install(&mut m, 0x200000, 0xde000).unwrap();
    assert_eq!(m.ram.word(IMAGE + 24), Ok(DEVICE));
    assert_eq!(m.ram.word(IMAGE + 32), Ok(BOOT_PATH));
    assert_eq!(m.ram.word(CD_PATH + 8), Ok(479));
    assert_eq!(m.ram.word(CD_PATH + 16), Ok(2112));
    assert_eq!(m.ram.read::<4>(CD_PATH + 24), Ok(END_NODE));
    let len = u16::from_le_bytes(m.ram.read(BOOT_PATH + 2).unwrap()) as usize;
    let units = m
        .ram
        .region(BOOT_PATH + 4, len - 4)
        .unwrap()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes(*b))
        .collect::<Vec<_>>();
    assert_eq!(
        String::from_utf16(&units).unwrap(),
        "\\EFI\\BOOT\\BOOTX64.EFI\0"
    );
    assert_eq!(m.ram.read::<4>(BOOT_PATH + len as u64), Ok(END_NODE));
}
