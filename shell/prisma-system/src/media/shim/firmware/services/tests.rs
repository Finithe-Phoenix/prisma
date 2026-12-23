use super::*;

const NAME: u64 = 0x1affc;
const GUID: u64 = 0x1b100;
const ATTR: u64 = 0x1b200;
const SIZE: u64 = 0x1b300;
const DEST: u64 = 0x1b400;
const SP: u64 = 0x1b500;

fn fixture() -> (Machine, Services<'static>) {
    let mut m = Machine::try_new(8 << 20).unwrap();
    m.identity64().unwrap();
    super::super::install(&mut m, 0x200000, 0xde000).unwrap();
    m.rip = GET_VARIABLE;
    m.frame.gpr[RCX] = NAME;
    m.frame.gpr[RDX] = GUID;
    m.frame.gpr[R8] = ATTR;
    m.frame.gpr[R9] = SIZE;
    m.frame.gpr[RSP] = SP;
    m.ram.write(NAME, b"L\0a\0n\0g\0\0\0").unwrap();
    m.ram.write(GUID, &GLOBAL).unwrap();
    m.ram.write(SIZE, &8u64.to_le_bytes()).unwrap();
    m.ram.write(SP + 40, &DEST.to_le_bytes()).unwrap();
    (m, Services::new())
}

fn call(fw: &mut Services, m: &mut Machine) -> u64 {
    fw.dispatch(m).unwrap();
    m.frame.gpr[RAX]
}

#[test]
fn efi_variable_reports_size_attributes_and_exact_guest_data() {
    let (mut m, mut fw) = fixture();
    assert_eq!(m.ram.word(super::super::RUNTIME + 72), Ok(GET_VARIABLE));
    m.ram.write(DEST, &[0xaa; 8]).unwrap();
    m.ram.write(SIZE, &0u64.to_le_bytes()).unwrap();
    m.ram.write(SP + 40, &0u64.to_le_bytes()).unwrap();
    assert_eq!(call(&mut fw, &mut m), SMALL);
    assert_eq!(m.ram.word(SIZE), Ok(4));
    assert_eq!(m.ram.word(ATTR), Ok(6));
    assert_eq!(call(&mut fw, &mut m), INVALID);
    m.frame.gpr[R8] = 0;
    m.ram.write(SP + 40, &DEST.to_le_bytes()).unwrap();
    assert_eq!(call(&mut fw, &mut m), 0);
    assert_eq!(m.ram.read::<8>(DEST), Ok(*b"eng\0\xaa\xaa\xaa\xaa"));
}

#[test]
fn efi_variable_checks_all_outputs_and_rejects_invalid_inputs() {
    let (mut m, mut fw) = fixture();
    for i in [RCX, RDX, R9] {
        let old = m.frame.gpr[i];
        m.frame.gpr[i] = 0;
        assert_eq!(call(&mut fw, &mut m), INVALID);
        m.frame.gpr[i] = old;
    }
    m.ram
        .write(SP + 40, &((8u64 << 20) - 2).to_le_bytes())
        .unwrap();
    assert!(matches!(fw.dispatch(&mut m), Err(Error::PageFault(_))));
    assert_eq!(m.ram.word(ATTR), Ok(0));
    assert_eq!(m.ram.word(SIZE), Ok(8));
    m.ram.write(GUID, &[0; 16]).unwrap();
    assert_eq!(call(&mut fw, &mut m), MISSING);
    m.ram.write(GUID, &GLOBAL).unwrap();
    m.ram.write(NAME, b"l").unwrap();
    assert_eq!(call(&mut fw, &mut m), MISSING);
    m.ram.write(NAME, &[1; 512]).unwrap();
    assert_eq!(call(&mut fw, &mut m), INVALID);
    assert_eq!(m.ram.word(SIZE), Ok(8));
}

#[test]
fn efi_locate_handle_buffer_returns_pool_owned_handles_and_checks_both_outputs() {
    let (mut m, mut fw) = fixture();
    m.rip = m.ram.word(super::super::BOOT + 312).unwrap();
    m.frame.gpr[RCX] = 2;
    assert_eq!(call(&mut fw, &mut m), MISSING);
    assert_eq!(
        (m.ram.word(SIZE), m.ram.word(DEST), fw.outstanding()),
        (Ok(0), Ok(0), 0)
    );
    m.ram.write(GUID, &LOADED_IMAGE).unwrap();
    m.ram.write(SP + 40, &0x7fffffu64.to_le_bytes()).unwrap();
    assert!(matches!(fw.dispatch(&mut m), Err(Error::PageFault(_))));
    assert_eq!((fw.outstanding(), m.ram.word(SIZE)), (0, Ok(0)));
    m.ram.write(SP + 40, &DEST.to_le_bytes()).unwrap();
    assert_eq!(call(&mut fw, &mut m), 0);
    let base = m.ram.word(DEST).unwrap();
    assert_eq!(
        (m.ram.word(SIZE), m.ram.word(base), fw.outstanding()),
        (Ok(1), Ok(HANDLE), 1)
    );
    m.rip = FREE_POOL;
    m.frame.gpr[RCX] = base;
    assert_eq!(call(&mut fw, &mut m), 0);
    assert_eq!((m.ram.word(base), fw.outstanding()), (Ok(0), 0));
}

#[test]
fn efi_pool_reuses_zeroed_ranges_and_rejects_invalid_frees() {
    let (mut m, mut fw) = fixture();
    m.rip = ALLOCATE_POOL;
    m.frame.gpr[RCX] = 2;
    m.frame.gpr[RDX] = u64::MAX;
    m.frame.gpr[R8] = DEST;
    assert_eq!(call(&mut fw, &mut m), EXHAUSTED);
    m.frame.gpr[RDX] = 9;
    assert_eq!(call(&mut fw, &mut m), 0);
    assert_eq!(m.ram.word(DEST), Ok(START));
    m.ram.write(START, &[0xff; 9]).unwrap();
    assert_eq!(call(&mut fw, &mut m), 0);
    assert_eq!(m.ram.word(DEST), Ok(START + 16));
    m.rip = FREE_POOL;
    m.frame.gpr[RCX] = START + 1;
    assert_eq!(call(&mut fw, &mut m), INVALID);
    m.frame.gpr[RCX] = START;
    assert_eq!(call(&mut fw, &mut m), 0);
    assert_eq!(call(&mut fw, &mut m), INVALID);
    assert_eq!(m.ram.read::<9>(START), Ok([0; 9]));
    m.rip = ALLOCATE_POOL;
    m.frame.gpr[RCX] = 2;
    assert_eq!(call(&mut fw, &mut m), 0);
    assert_eq!(m.ram.word(DEST), Ok(START));
    assert_eq!(fw.outstanding(), 2);
    assert_eq!(Services::new().outstanding(), 0);
}

#[test]
fn efi_handle_discovery_matches_loaded_image_only() {
    let (mut m, mut fw) = fixture();
    m.rip = LOCATE_HANDLE;
    m.frame.gpr[RCX] = 2;
    assert_eq!(call(&mut fw, &mut m), MISSING);
    m.ram.write(GUID, &LOADED_IMAGE).unwrap();
    m.ram.write(SIZE, &7u64.to_le_bytes()).unwrap();
    assert_eq!(call(&mut fw, &mut m), SMALL);
    assert_eq!(m.ram.word(SIZE), Ok(8));
    assert_eq!(call(&mut fw, &mut m), 0);
    assert_eq!(m.ram.word(DEST), Ok(HANDLE));
    m.ram.write(LOCATE_HANDLE, &[0]).unwrap();
    assert_eq!(fw.dispatch(&mut m), Err(Error::Unsupported));
}

#[cfg(all(
    any(target_os = "linux", target_os = "android"),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
mod persistent {
    use super::*;
    use crate::block::tests::Sandbox;
    use std::{
        fs,
        os::unix::fs::{symlink, PermissionsExt},
    };

    fn directory() -> Sandbox {
        let dir = Sandbox::new();
        fs::set_permissions(&dir.0, fs::Permissions::from_mode(0o700)).unwrap();
        dir
    }

    fn setter() -> Machine {
        let (mut m, _) = fixture();
        m.rip = SET_VARIABLE;
        m.ram.write(GUID, &SHIM).unwrap();
        m.frame.gpr[R8] = 3;
        m.frame.gpr[R9] = 4;
        m.ram.write(DEST, b"xyz\0").unwrap();
        m
    }

    #[test]
    fn efi_nvram_reopen_update_delete_and_exclusive_owner() {
        let dir = directory();
        let mut m = setter();
        let mut fw = Services::with_store(&dir.0).unwrap();
        assert!(Services::with_store(&dir.0).is_err());
        assert_eq!(call(&mut fw, &mut m), 0);
        drop(fw);
        let mut fw = Services::with_store(&dir.0).unwrap();
        m.rip = GET_VARIABLE;
        m.frame.gpr[R8] = ATTR;
        m.frame.gpr[R9] = SIZE;
        m.ram.write(DEST, &[0; 4]).unwrap();
        assert_eq!(call(&mut fw, &mut m), 0);
        assert_eq!(m.ram.read::<4>(DEST), Ok(*b"xyz\0"));
        assert_eq!(m.ram.word(ATTR), Ok(3));
        m.rip = SET_VARIABLE;
        m.frame.gpr[R8] = 3;
        m.frame.gpr[R9] = 4;
        m.ram.write(DEST, b"new\0").unwrap();
        assert_eq!(call(&mut fw, &mut m), 0);
        drop(fw);
        let mut fw = Services::with_store(&dir.0).unwrap();
        assert_eq!(fw.variables[1].data, b"new\0");
        m.frame.gpr[R8] = 0;
        m.frame.gpr[R9] = 0;
        assert_eq!(call(&mut fw, &mut m), 0);
        assert_eq!(call(&mut fw, &mut m), MISSING);
        drop(fw);
        assert_eq!(Services::with_store(&dir.0).unwrap().variables.len(), 1);
    }

    #[test]
    fn efi_nvram_uncommitted_data_is_never_published() {
        let dir = directory();
        let mut fw = Services::with_store(&dir.0).unwrap();
        let mut m = setter();
        assert_eq!(call(&mut fw, &mut m), 0);
        let tmp = dir
            .0
            .join(format!(".prisma-efi.{}.new", std::process::id()));
        fs::write(&tmp, b"busy").unwrap();
        m.ram.write(DEST, b"new\0").unwrap();
        assert_eq!(fw.dispatch(&mut m), Err(Error::Execution));
        assert_eq!(fw.variables[1].data, b"xyz\0");
        assert_eq!(fs::read(tmp).unwrap(), b"busy");
        drop(fw);
        assert_eq!(
            Services::with_store(&dir.0).unwrap().variables[1].data,
            b"xyz\0"
        );
        let file = dir.0.join("prisma-efi.vars");
        let mut bytes = fs::read(&file).unwrap();
        bytes[8] ^= 4;
        fs::write(file, bytes).unwrap();
        assert!(Services::with_store(&dir.0).is_err());
    }

    #[test]
    fn efi_nvram_rejects_foreign_paths_and_shared_directories() {
        let dir = directory();
        fs::set_permissions(&dir.0, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(Services::with_store(&dir.0).is_err());
        fs::set_permissions(&dir.0, fs::Permissions::from_mode(0o700)).unwrap();
        symlink("absent", dir.0.join("prisma-efi.vars")).unwrap();
        assert!(Services::with_store(&dir.0).is_err());
    }

    #[test]
    fn efi_nvram_validates_attributes_vendor_guest_memory_and_size() {
        let dir = directory();
        let mut fw = Services::with_store(&dir.0).unwrap();
        let mut m = setter();
        m.ram.write(GUID, &GLOBAL).unwrap();
        assert_eq!(call(&mut fw, &mut m), WRITE_PROTECTED);
        m.ram.write(GUID, &SHIM).unwrap();
        for attr in [1, 4, 5, 0x27, 0x47] {
            m.frame.gpr[R8] = attr;
            assert_eq!(call(&mut fw, &mut m), INVALID);
        }
        m.frame.gpr[R8] = 3;
        m.frame.gpr[R9] = u64::MAX;
        assert_eq!(call(&mut fw, &mut m), EXHAUSTED);
        m.frame.gpr[R9] = 4;
        m.ram
            .write(SP + 40, &((8u64 << 20) - 1).to_le_bytes())
            .unwrap();
        assert!(matches!(fw.dispatch(&mut m), Err(Error::PageFault(_))));
        assert_eq!(fw.variables.len(), 1);
        assert!(!dir.0.join("prisma-efi.vars").exists());
        let mut m = setter();
        m.frame.gpr[R8] = 6;
        assert_eq!(call(&mut fw, &mut m), 0);
        drop(fw);
        assert_eq!(Services::with_store(&dir.0).unwrap().variables.len(), 1);
    }
}

#[test]
fn efi_variable_info_reports_remaining_slots_and_validates_all_pointers() {
    let (mut m, mut fw) = fixture();
    m.rip = QUERY_INFO;
    m.frame.gpr[RCX] = 6;
    m.frame.gpr[RDX] = DEST;
    m.frame.gpr[R9] = 2 << 20;
    m.frame.gpr[R8] = 8 << 20;
    assert!(matches!(fw.dispatch(&mut m), Err(Error::PageFault(_))));
    assert_eq!(m.ram.word(DEST), Ok(0));
    m.frame.gpr[R8] = ATTR;
    assert_eq!(call(&mut fw, &mut m), 0);
    assert_eq!(m.ram.word(DEST), Ok((MAX_DATA * MAX_VARS) as u64));
    fw.variables.push(Variable {
        vendor: SHIM,
        name: vec![65],
        attributes: 6,
        data: vec![1],
    });
    assert_eq!(call(&mut fw, &mut m), 0);
    assert_eq!(m.ram.word(ATTR), Ok((MAX_DATA * (MAX_VARS - 1)) as u64));
    assert_eq!(m.ram.word(2 << 20), Ok(MAX_DATA as u64));
    m.frame.gpr[RCX] = 4;
    assert_eq!(call(&mut fw, &mut m), INVALID);
}

#[test]
fn efi_pages_obey_physical_bounds_and_clear_partial_releases() {
    let end = 10u64 << 20;
    let mut m = Machine::try_new(end as usize).unwrap();
    m.identity64().unwrap();
    super::super::install(&mut m, 0x200000, 0xde000).unwrap();
    let mut fw = Services::new();
    m.rip = m.ram.word(super::super::BOOT + 40).unwrap();
    m.frame.gpr[RCX] = 0;
    m.frame.gpr[RDX] = 6;
    m.frame.gpr[R8] = 3;
    m.frame.gpr[R9] = end - 1;
    assert!(matches!(fw.dispatch(&mut m), Err(Error::PageFault(_))));
    assert_eq!(fw.usage(), (0, 0));
    m.frame.gpr[R9] = DEST;
    assert_eq!(call(&mut fw, &mut m), 0);
    let base = end - 3 * 4096;
    assert_eq!(m.ram.word(DEST), Ok(base));
    m.frame.gpr[RCX] = 2;
    assert_eq!(call(&mut fw, &mut m), MISSING);
    m.frame.gpr[R8] = 1;
    m.frame.gpr[RCX] = 1;
    assert_eq!(call(&mut fw, &mut m), 0);
    assert_eq!(m.ram.word(DEST), Ok(base - 4096));
    m.ram.write(base + 4096, &[0xab; 8]).unwrap();
    m.rip = m.ram.word(super::super::BOOT + 48).unwrap();
    m.frame.gpr[RCX] = base + 4096;
    m.frame.gpr[RDX] = 1;
    assert_eq!(call(&mut fw, &mut m), 0);
    assert_eq!(m.ram.word(base + 4096), Ok(0));
    assert_eq!(call(&mut fw, &mut m), MISSING);
    m.frame.gpr[RCX] = base;
    m.frame.gpr[RDX] = 3;
    assert_eq!(call(&mut fw, &mut m), MISSING);
    assert_eq!(fw.usage(), (3, 0));
    m.rip = ALLOCATE_PAGES;
    m.frame.gpr[RCX] = 2;
    m.ram.write(DEST, &(base + 4096).to_le_bytes()).unwrap();
    assert_eq!(call(&mut fw, &mut m), 0);
    m.frame.gpr[R8] = u64::MAX;
    assert_eq!(call(&mut fw, &mut m), MISSING);
    m.frame.gpr[RDX] = 14;
    assert_eq!(call(&mut fw, &mut m), INVALID);
    m.rip = FREE_PAGES;
    m.frame.gpr[RCX] = base - 4096;
    m.frame.gpr[RDX] = 4;
    assert_eq!(call(&mut fw, &mut m), 0);
    assert_eq!(fw.usage(), (0, 0));
}

#[test]
fn efi_configuration_table_is_replaced_removed_and_resealed() {
    use super::super::{crc32, BOOT, TABLE};
    let (mut m, mut fw) = fixture();
    m.rip = m.ram.word(BOOT + 192).unwrap();
    m.frame.gpr[RCX] = GUID;
    let original = m.ram.read::<120>(TABLE).unwrap();
    for data in [DEST, NAME] {
        m.frame.gpr[RDX] = data;
        assert_eq!(call(&mut fw, &mut m), 0);
        assert_eq!(m.ram.word(TABLE + 104), Ok(1));
        let config = m.ram.word(TABLE + 112).unwrap();
        assert_eq!(m.ram.read::<16>(config), Ok(GLOBAL));
        assert_eq!(m.ram.word(config + 16), Ok(data));
        let mut header = m.ram.read::<120>(TABLE).unwrap();
        header[16..20].fill(0);
        assert_eq!(
            m.ram.read::<4>(TABLE + 16),
            Ok(crc32(&header).to_le_bytes())
        );
    }
    m.frame.gpr[RDX] = 0;
    assert_eq!(call(&mut fw, &mut m), 0);
    assert_eq!(m.ram.read::<120>(TABLE), Ok(original));
    assert_eq!(call(&mut fw, &mut m), MISSING);
}

#[test]
fn efi_protocol_batch_round_trips_guest_pointers_and_rolls_back() {
    let (mut m, mut fw) = fixture();
    m.rip = m.ram.word(super::super::BOOT + 328).unwrap();
    m.frame.gpr[RCX] = DEST;
    m.frame.gpr[RDX] = GUID;
    m.frame.gpr[R8] = NAME;
    m.frame.gpr[R9] = GUID;
    m.ram.write(SP + 40, &SIZE.to_le_bytes()).unwrap();
    m.ram.write(SP + 48, &0u64.to_le_bytes()).unwrap();
    assert_eq!(call(&mut fw, &mut m), INVALID);
    assert_eq!(m.ram.word(DEST), Ok(0));
    assert_eq!(fw.installed(), 0);
    m.ram.write(ATTR, &SHIM).unwrap();
    m.frame.gpr[R9] = ATTR;
    assert_eq!(call(&mut fw, &mut m), 0);
    let handle = m.ram.word(DEST).unwrap();
    assert_ne!(handle, 0);
    assert_eq!(fw.installed(), 2);
    m.rip = HANDLE_PROTOCOL;
    m.frame.gpr[RCX] = handle;
    m.frame.gpr[R8] = DEST;
    assert_eq!(call(&mut fw, &mut m), 0);
    assert_eq!(m.ram.word(DEST), Ok(NAME));
    m.rip = m.ram.word(super::super::BOOT + 320).unwrap();
    m.frame.gpr[RCX] = ATTR;
    m.frame.gpr[RDX] = 0;
    assert_eq!(call(&mut fw, &mut m), 0);
    assert_eq!(m.ram.word(DEST), Ok(SIZE));
    m.rip = LOCATE_HANDLE;
    m.frame.gpr[RCX] = 2;
    m.frame.gpr[RDX] = GUID;
    m.frame.gpr[R9] = SIZE;
    m.ram.write(SP + 40, &DEST.to_le_bytes()).unwrap();
    assert_eq!(call(&mut fw, &mut m), 0);
    assert_eq!(m.ram.word(DEST), Ok(handle));
    m.rip = m.ram.word(super::super::BOOT + 336).unwrap();
    m.frame.gpr[RCX] = handle;
    m.frame.gpr[R8] = NAME;
    m.frame.gpr[R9] = ATTR;
    assert_eq!(call(&mut fw, &mut m), INVALID);
    assert_eq!(fw.installed(), 2);
    m.ram.write(SP + 40, &SIZE.to_le_bytes()).unwrap();
    assert_eq!(call(&mut fw, &mut m), 0);
    assert_eq!(fw.installed(), 0);
    m.rip = HANDLE_PROTOCOL;
    assert_eq!(call(&mut fw, &mut m), INVALID);
}

#[test]
fn efi_open_protocol_for_grub_validates_outputs_and_tracks_the_agent() {
    let (mut m, mut fw) = fixture();
    m.rip = m.ram.word(super::super::BOOT + 280).unwrap();
    m.frame.gpr[RCX] = HANDLE;
    m.frame.gpr[RDX] = GUID;
    m.frame.gpr[R8] = DEST;
    m.frame.gpr[R9] = HANDLE;
    m.ram.write(SP + 40, &0u64.to_le_bytes()).unwrap();
    m.ram.write(SP + 48, &2u64.to_le_bytes()).unwrap();
    m.ram.write(DEST, &u64::MAX.to_le_bytes()).unwrap();
    assert_eq!(call(&mut fw, &mut m), UNSUPPORTED);
    assert_eq!(m.ram.word(DEST), Ok(0));
    m.ram.write(GUID, &LOADED_IMAGE).unwrap();
    m.frame.gpr[R8] = (8 << 20) - 1;
    assert!(matches!(fw.dispatch(&mut m), Err(Error::PageFault(_))));
    m.frame.gpr[R8] = DEST;
    assert_eq!(call(&mut fw, &mut m), 0);
    assert_eq!(m.ram.word(DEST), Ok(IMAGE));
    m.ram.write(SP + 48, &4u64.to_le_bytes()).unwrap();
    m.frame.gpr[R8] = 0;
    assert_eq!(call(&mut fw, &mut m), 0);
    m.rip = m.ram.word(super::super::BOOT + 288).unwrap();
    m.frame.gpr[R8] = DEVICE;
    m.frame.gpr[R9] = 0;
    assert_eq!(call(&mut fw, &mut m), MISSING);
    m.frame.gpr[R8] = HANDLE;
    assert_eq!(call(&mut fw, &mut m), 0);
    assert_eq!(call(&mut fw, &mut m), MISSING);
}

#[test]
fn efi_memory_map_tracks_runtime_pages_and_rejects_invalid_outputs() {
    const MAP: u64 = 0x40ff0;
    let end = 10u64 << 20;
    let mut m = Machine::try_new(end as usize).unwrap();
    m.identity64().unwrap();
    super::super::install(&mut m, 0x200000, 0xde000).unwrap();
    let mut fw = Services::new();
    let query = |fw: &mut Services, m: &mut Machine, dest: u64| {
        m.rip = m.ram.word(super::super::BOOT + 56).unwrap();
        m.frame.gpr[RCX] = SIZE;
        m.frame.gpr[RDX] = dest;
        m.frame.gpr[R8] = ATTR;
        m.frame.gpr[R9] = GUID;
        m.frame.gpr[RSP] = SP;
        m.ram.write(SP + 40, &DEST.to_le_bytes()).unwrap();
        fw.dispatch(m).map(|()| m.frame.gpr[RAX])
    };
    assert_eq!(query(&mut fw, &mut m, 0), Ok(SMALL));
    let len = m.ram.word(SIZE).unwrap();
    let stride = m.ram.word(GUID).unwrap();
    assert_eq!(stride, 48);
    assert_eq!(m.ram.read::<4>(DEST), Ok(1u32.to_le_bytes()));
    assert_eq!(query(&mut fw, &mut m, MAP), Ok(0));
    let first_key = m.ram.word(ATTR).unwrap();
    let last = MAP + len - stride;
    assert_eq!(m.ram.word(last), Ok(7));
    assert_eq!(m.ram.word(last + 8), Ok(8 << 20));
    assert_eq!(m.ram.word(last + 24), Ok(512));
    m.rip = ALLOCATE_PAGES;
    m.frame.gpr[RCX] = 0;
    m.frame.gpr[RDX] = 6;
    m.frame.gpr[R8] = 1;
    m.frame.gpr[R9] = NAME;
    assert_eq!(call(&mut fw, &mut m), 0);
    assert_eq!(query(&mut fw, &mut m, MAP), Ok(SMALL));
    assert_eq!(m.ram.word(SIZE), Ok(len + stride));
    assert_eq!(query(&mut fw, &mut m, MAP), Ok(0));
    let key = m.ram.word(ATTR).unwrap();
    assert_ne!(first_key, key);
    assert_eq!(m.ram.word(last + 24), Ok(511));
    assert_eq!(m.ram.word(last + stride), Ok(6));
    assert_eq!(m.ram.word(last + stride + 8), Ok(end - 4096));
    assert_eq!(m.ram.word(last + stride + 32), Ok(8 | 1 << 63));
    m.rip = FREE_PAGES;
    m.frame.gpr[RCX] = end - 4096;
    m.frame.gpr[RDX] = 1;
    assert_eq!(call(&mut fw, &mut m), 0);
    assert!(matches!(
        query(&mut fw, &mut m, end - 16),
        Err(Error::PageFault(_))
    ));
    assert_eq!(m.ram.word(ATTR), Ok(key));
    assert_eq!(m.ram.word(SIZE), Ok(len + stride));
    assert_eq!(query(&mut fw, &mut m, MAP), Ok(0));
    assert_ne!(m.ram.word(ATTR).unwrap(), key);
    assert_eq!(m.ram.word(SIZE), Ok(len));
    assert_eq!(m.ram.word(last + 24), Ok(512));
}

#[test]
fn efi_watchdog_can_be_rearmed_and_disabled_by_the_guest() {
    let (mut m, mut fw) = fixture();
    assert!(!fw.expired(300 * HZ - 1));
    assert!(fw.expired(300 * HZ));
    m.rip = m.ram.word(super::super::BOOT + 256).unwrap();
    m.cycles = 42;
    m.frame.gpr[RCX] = 2;
    m.frame.gpr[RDX] = 0x10000;
    m.frame.gpr[R8] = 0;
    assert_eq!(call(&mut fw, &mut m), 0);
    assert!(!fw.expired(41 + 2 * HZ));
    assert!(fw.expired(42 + 2 * HZ));
    m.frame.gpr[RCX] = u64::MAX;
    assert_eq!(call(&mut fw, &mut m), INVALID);
    assert!(fw.expired(42 + 2 * HZ));
    m.frame.gpr[RCX] = 0;
    m.frame.gpr[RDX] = 0;
    assert_eq!(call(&mut fw, &mut m), 0);
    assert!(!fw.expired(u64::MAX));
}

#[test]
fn efi_stall_advances_the_guest_clock_seen_by_rdtsc() {
    let (mut m, mut fw) = fixture();
    m.efi_timer = Some(Default::default());
    m.frame.gpr[RAX] = 1;
    crate::cpu::system(&mut m, &[15, 0xa2]).unwrap();
    assert_ne!(m.frame.gpr[RDX] & 16, 0);
    m.rip = m.ram.word(super::super::BOOT + 248).unwrap();
    m.frame.gpr[RCX] = 1000;
    assert_eq!(call(&mut fw, &mut m), 0);
    assert_eq!(m.cycles, 100_000);
    m.frame.gpr[RCX] = u64::MAX;
    assert_eq!(call(&mut fw, &mut m), INVALID);
    crate::cpu::system(&mut m, &[15, 0x31]).unwrap();
    assert_eq!(m.frame.gpr[RAX], 100_000);
}

#[test]
fn efi_exit_requires_current_map_then_retires_boot_services() {
    use super::super::{crc32, BOOT, RUNTIME, TABLE};
    let mut m = Machine::try_new(10 << 20).unwrap();
    m.identity64().unwrap();
    super::super::install(&mut m, 0x200000, 0xde000).unwrap();
    let mut fw = Services::new();
    let exit = m.ram.word(BOOT + 232).unwrap();
    let before = m.ram.read::<120>(TABLE).unwrap();
    let map = |fw: &mut Services, m: &mut Machine| {
        m.ram.write(SIZE, &4096u64.to_le_bytes()).unwrap();
        m.rip = GET_MAP;
        m.frame.gpr[RCX] = SIZE;
        m.frame.gpr[RDX] = 0x40000;
        m.frame.gpr[R8] = ATTR;
        m.frame.gpr[R9] = GUID;
        m.frame.gpr[RSP] = SP;
        m.ram.write(SP + 40, &DEST.to_le_bytes()).unwrap();
        assert_eq!(call(fw, m), 0);
        m.ram.word(ATTR).unwrap()
    };
    m.rip = exit;
    m.frame.gpr[RCX] = HANDLE;
    m.frame.gpr[RDX] = 0;
    assert_eq!(call(&mut fw, &mut m), INVALID);
    let stale = map(&mut fw, &mut m);
    m.rip = ALLOCATE_PAGES;
    m.frame.gpr[RCX] = 0;
    m.frame.gpr[RDX] = 2;
    m.frame.gpr[R8] = 1;
    m.frame.gpr[R9] = NAME;
    assert_eq!(call(&mut fw, &mut m), 0);
    m.rip = exit;
    m.frame.gpr[RCX] = HANDLE;
    m.frame.gpr[RDX] = stale;
    assert_eq!(call(&mut fw, &mut m), INVALID);
    let latest = map(&mut fw, &mut m);
    m.rip = exit;
    m.frame.gpr[RCX] = DEVICE;
    m.frame.gpr[RDX] = latest;
    assert_eq!(call(&mut fw, &mut m), INVALID);
    assert_eq!(m.ram.read::<120>(TABLE).unwrap(), before);
    assert!(fw.expired(u64::MAX));
    m.frame.gpr[RCX] = HANDLE;
    assert_eq!(call(&mut fw, &mut m), 0);
    assert!(!fw.expired(u64::MAX));
    let mut table = m.ram.read::<120>(TABLE).unwrap();
    assert_eq!(&table[40..88], &[0; 48]);
    assert_eq!(m.ram.word(TABLE + 88), Ok(RUNTIME));
    assert_eq!(m.ram.word(TABLE + 96), Ok(0));
    assert_eq!(&table[104..], &before[104..]);
    let sum = u32::from_le_bytes(table[16..20].try_into().unwrap());
    table[16..20].fill(0);
    assert_eq!(crc32(&table), sum);
    for pc in [exit, GET_MAP, ALLOCATE_PAGES, WATCHDOG, input::READ_KEY] {
        m.rip = pc;
        assert!(matches!(fw.dispatch(&mut m), Err(Error::Unsupported)));
    }
    m.rip = GET_VARIABLE;
    m.frame.gpr[RCX] = 0;
    assert_eq!(call(&mut fw, &mut m), INVALID);
}

#[test]
fn efi_acpi_pool_has_distinct_pages_and_only_free_pool_can_release_them() {
    let mut m = Machine::try_new(10 << 20).unwrap();
    m.identity64().unwrap();
    super::super::install(&mut m, 0x200000, 0xde000).unwrap();
    let mut fw = Services::new();
    m.rip = ALLOCATE_POOL;
    m.frame.gpr[RCX] = 9;
    m.frame.gpr[RDX] = u64::MAX;
    m.frame.gpr[R8] = NAME;
    assert_eq!(call(&mut fw, &mut m), EXHAUSTED);
    m.frame.gpr[RDX] = 4097;
    assert_eq!(call(&mut fw, &mut m), 0);
    let base = m.ram.word(NAME).unwrap();
    assert_eq!(base, (10 << 20) - 8192);
    assert_eq!(fw.usage().0, 2);
    assert_eq!(fw.outstanding(), 1);
    m.ram.write(base + 4096, &[0x88]).unwrap();
    m.rip = GET_MAP;
    m.ram.write(SIZE, &4096u64.to_le_bytes()).unwrap();
    m.frame.gpr[RCX] = SIZE;
    m.frame.gpr[RDX] = 0x40000;
    m.frame.gpr[R8] = ATTR;
    m.frame.gpr[R9] = GUID;
    m.frame.gpr[RSP] = SP;
    m.ram.write(SP + 40, &DEST.to_le_bytes()).unwrap();
    assert_eq!(call(&mut fw, &mut m), 0);
    let last = 0x40000 + m.ram.word(SIZE).unwrap() - m.ram.word(GUID).unwrap();
    assert_eq!(m.ram.word(last), Ok(9));
    assert_eq!(m.ram.word(last + 8), Ok(base));
    assert_eq!(m.ram.word(last + 24), Ok(2));
    m.rip = FREE_PAGES;
    m.frame.gpr[RCX] = base + 4096;
    m.frame.gpr[RDX] = 1;
    assert_eq!(call(&mut fw, &mut m), INVALID);
    m.rip = FREE_POOL;
    assert_eq!(call(&mut fw, &mut m), INVALID);
    m.frame.gpr[RCX] = base;
    assert_eq!(call(&mut fw, &mut m), 0);
    assert_eq!(m.ram.word(base + 4096), Ok(0));
    assert_eq!(fw.outstanding(), 0);
    assert_eq!(fw.usage().0, 0);
    assert!(!fw.memory.accepts(m.ram.word(ATTR).unwrap()));
}
