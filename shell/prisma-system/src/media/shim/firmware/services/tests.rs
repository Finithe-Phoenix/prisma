use super::*;

const NAME: u64 = 0x1affc;
const GUID: u64 = 0x1b100;
const ATTR: u64 = 0x1b200;
const SIZE: u64 = 0x1b300;
const DEST: u64 = 0x1b400;
const SP: u64 = 0x1b500;

fn fixture() -> (Machine, Services) {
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
