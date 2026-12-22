use super::*;

fn guest() -> Machine {
    paged_image().unwrap()
}
fn map(m: &mut Machine, addr: u64, value: u64) {
    m.ram.write(addr, &value.to_le_bytes()).unwrap();
    m.control.paging.flush();
}

#[test]
fn widths_and_features_are_guest_owned() {
    let mut m = guest();
    m.control.cpl = 3;
    for (leaf, expected) in [
        (0x8000_0008, 0x3028),
        (0x8000_0000, 0x8000_0008),
        (7, 0),
        (0xffff_ffff, 0),
    ] {
        m.frame.gpr[..4].fill(u64::MAX);
        m.frame.gpr[0] = leaf;
        system(&mut m, &[15, 0xa2]).unwrap();
        assert_eq!(m.frame.gpr[..4], [expected, 0, 0, 0]);
    }
    m.frame.gpr[0] = 1;
    system(&mut m, &[15, 0xa2]).unwrap();
    assert_eq!(m.frame.gpr[2], 0x0700_0061);
}

#[test]
fn invalid_control_changes_are_atomic() {
    let mut m = guest();
    for (mr, value) in [
        (0xc0, 0),
        (0xc0, 0xa0000011),
        (0xd8, 1 << 40),
        (0xe0, 0),
        (0xe0, 0x1020),
    ] {
        let before = m.rip;
        m.frame.gpr[8] = value;
        assert_eq!(
            system(&mut m, &[0x41, 15, 34, mr]),
            Err(Error::Control(Fault::Protection))
        );
        assert_eq!(m.rip, before);
    }
    for (mr, value) in [(0xc0, 0x80010011), (0xd8, 0), (0xe0, 32)] {
        system(&mut m, &[0x41, 15, 32, mr]).unwrap();
        assert_eq!(m.frame.gpr[8], value);
        m.control.cpl = 3;
        assert_eq!(
            system(&mut m, &[15, 32, mr]),
            Err(Error::Control(Fault::Protection))
        );
        m.control.cpl = 0;
    }
}

#[test]
fn retry_uses_guest_mapping_and_saved_rip() {
    let mut m = guest();
    for _ in 0..2 {
        let code = instruction(&mut m).unwrap();
        system(&mut m, &code).unwrap();
    }
    m.load_task(40).unwrap();
    m.iretq().unwrap();
    let user = instruction(&mut m).unwrap();
    assert_eq!(system(&mut m, &user), Err(Error::PageFault(4)));
    assert_eq!((m.control.cr2, m.rip), (LINEAR, USER));
    m.deliver(Event::PageFault(4)).unwrap();
    assert_eq!(m.rip, PF);
    assert_eq!(m.ram.word(KSTACK - 48).unwrap(), 4);
    assert_eq!(m.ram.word(KSTACK - 40).unwrap(), USER);
    let step = |m: &mut Machine| {
        let code = instruction(m).unwrap();
        system(m, &code).unwrap();
    };
    step(&mut m);
    step(&mut m);
    // Check the immediate independently of JIT execution on non-ARM hosts.
    let mov = instruction(&mut m).unwrap();
    assert_eq!(&mov[..5], &[0xb8, 7, 0xc0, 0, 0]);
    m.frame.gpr[0] = PHYSICAL | 7;
    m.rip += 5;
    for _ in 0..4 {
        step(&mut m);
    }
    assert_eq!((m.rip, m.control.cpl, m.frame.gpr[2]), (USER, 3, LINEAR));
    step(&mut m);
    assert_eq!(m.frame.gpr[0], 41);
    assert_eq!(m.ram.word(PTE).unwrap(), PHYSICAL | 0x27);
    m.store(LINEAR, &42u64.to_le_bytes(), 3).unwrap();
    assert_eq!(m.ram.word(PTE).unwrap(), PHYSICAL | 0x67);
    assert_eq!(m.ram.word(PHYSICAL).unwrap(), 42);
}

#[test]
fn invlpg_and_cr3_reload_flush_cached_mapping() {
    for op in [&[15, 1, 0x38][..], &[15, 34, 0xd9]] {
        let mut m = guest();
        map(&mut m, PTE, PHYSICAL | 7);
        assert_eq!(m.load::<1>(LINEAR, 3), Ok([41]));
        m.ram.write(PTE, &0xd007u64.to_le_bytes()).unwrap();
        m.frame.gpr[0] = LINEAR;
        m.control.cpl = 3;
        assert!(system(&mut m, op).is_err());
        assert_eq!(m.load::<1>(LINEAR, 3), Ok([41]));
        m.control.cpl = 0;
        system(&mut m, op).unwrap();
        assert_eq!(m.load::<1>(LINEAR, 3), Ok([0]));
    }
}

#[test]
fn no_partial_store_on_second_page_fault_or_physical_hole() {
    let mut m = guest();
    map(&mut m, PTE, PHYSICAL | 7);
    for (pte, err) in [
        (0, Error::PageFault(6)),
        (0xd005, Error::PageFault(7)),
        (0xe007, Error::Address),
    ] {
        map(&mut m, PTE + 8, pte);
        assert_eq!(m.store(LINEAR + 4094, &[1, 2, 3, 4], 3), Err(err));
        assert_eq!(m.ram.read::<2>(PHYSICAL + 4094), Ok([0, 0]));
        assert_eq!(m.control.cr2, LINEAR + 4096);
    }
    map(&mut m, PTE + 8, 0x5007);
    m.store(LINEAR + 4094, &[1, 2, 3, 4], 3).unwrap();
    assert_eq!(m.ram.read::<2>(0x5000), Ok([3, 4]));
    assert_eq!(m.load::<4>(LINEAR + 4094, 3), Ok([1, 2, 3, 4]));
}

#[test]
fn inherited_permissions_wp_and_supervisor_only_tables() {
    let mut m = guest();
    map(&mut m, PTE, PHYSICAL | 7);
    map(&mut m, 0x1000, 0x6005);
    assert_eq!(m.store(LINEAR, &[9], 3), Err(Error::PageFault(7)));
    assert_eq!(m.store(LINEAR, &[9], 0), Err(Error::PageFault(3)));
    m.frame.gpr[0] = 0x8000_0011;
    system(&mut m, &[15, 34, 0xc0]).unwrap();
    m.store(LINEAR, &[9], 0).unwrap();
    assert_eq!(m.store(LINEAR, &[9], 3), Err(Error::PageFault(7)));
    map(&mut m, 0, 0x1003);
    assert_eq!(m.load::<1>(LINEAR, 3), Err(Error::PageFault(5)));
    assert_eq!(m.load::<1>(LINEAR, 0), Ok([9]));
}

#[test]
fn nx_reserved_and_exact_fetch_boundary() {
    let mut m = guest();
    m.rip = 0x2fff;
    m.control.cpl = 3;
    m.ram.write(m.rip, &[0xf4]).unwrap();
    assert_eq!(instruction(&mut m).unwrap()[0], 0xf4);
    m.ram.write(m.rip, &[15]).unwrap();
    assert_eq!(instruction(&mut m), Err(Error::PageFault(5)));
    assert_eq!(m.control.cr2, 0x3000);
    map(&mut m, 0x6000, (1 << 63) | 0xb007);
    assert_eq!(instruction(&mut m), Err(Error::PageFault(13)));
    m.control.cpl = 0;
    m.frame.gpr[1] = 0xc0000080;
    m.frame.gpr[0] = 0xd00;
    system(&mut m, &[15, 0x30]).unwrap();
    assert_eq!(m.load::<1>(0x2fff, 3), Ok([15]));
    m.rip = 0x2fff;
    m.control.cpl = 3;
    assert_eq!(instruction(&mut m), Err(Error::PageFault(21)));
    assert_eq!(m.control.cr2, 0x2fff);
}

#[test]
fn huge_pages_and_reserved_bits() {
    let mut m = guest();
    for ptr in [0x6000, 0x1000] {
        map(&mut m, ptr, 0x1087);
        assert_eq!(m.load::<1>(PHYSICAL, 3), Ok([41]));
        map(&mut m, ptr, 0x2087);
        assert_eq!(m.load::<1>(PHYSICAL, 3), Err(Error::PageFault(13)));
    }
    for value in [0x1087, 0x1007 | (1 << 40)] {
        map(&mut m, 0, value);
        assert_eq!(m.load::<1>(0, 0), Err(Error::PageFault(9)));
    }
    m.control.cr2 = 123;
    assert_eq!(m.load::<2>((1 << 47) - 1, 3), Err(Error::Address));
    assert_eq!(m.control.cr2, 123);
}

fn start_user() -> Machine {
    let mut m = guest();
    m.load_table(0x2800, false).unwrap();
    m.load_table(0x2810, true).unwrap();
    m.load_task(40).unwrap();
    m.iretq().unwrap();
    m
}

#[test]
fn missing_instruction_page_is_delivered_before_decode() {
    let mut m = start_user();
    m.rip = LINEAR;
    let mut translator = Translator::for_dispatch();
    assert_eq!(
        m.step(&mut translator),
        Ok(Step::Exception(Event::PageFault(4)))
    );
    assert_eq!((m.rip, m.control.cr2), (PF, LINEAR));
    assert_eq!(m.ram.word(KSTACK - 40), Ok(LINEAR));
}

#[test]
fn double_fault_uses_ist_with_unmapped_kernel_stack() {
    let mut m = start_user();
    let mut df = gate(0x2600);
    df[4] = 1;
    m.ram.write(IDT + 8 * 16, &df).unwrap();
    m.ram.write(TSS + 36, &0x9000u64.to_le_bytes()).unwrap();
    map(&mut m, 0xb000 + 7 * 8, 0);
    let mut translator = Translator::for_dispatch();
    assert_eq!(
        m.step(&mut translator),
        Ok(Step::Exception(Event::DoubleFault))
    );
    assert_eq!(
        (m.rip, m.frame.gpr[RSP], m.control.cr2),
        (0x2600, 0x9000 - 48, KSTACK - 48)
    );
    assert_eq!(m.ram.word(0x9000 - 48), Ok(0));
    assert_eq!(m.ram.word(0x9000 - 40), Ok(USER));
}

#[test]
fn missing_idt_causes_terminal_shutdown_without_host_exit() {
    let mut m = start_user();
    map(&mut m, 0xb000 + 4 * 8, 0);
    let mut translator = Translator::for_dispatch();
    assert_eq!(m.step(&mut translator), Err(Error::Shutdown));
    assert_eq!(m.control.cr2, IDT + 8 * 16);
    map(&mut m, 0xb000 + 4 * 8, IDT | 3);
    assert_eq!(m.step(&mut translator), Err(Error::Shutdown));
    assert_eq!((m.rip, m.control.cpl, m.frame.gpr[RSP]), (USER, 3, USTACK));
    assert!(!start_user().shutdown);
}

#[test]
fn protection_then_page_fault_is_delivered_serially() {
    let mut m = start_user();
    let mut pf = gate(PF);
    pf[4] = 1;
    m.ram.write(IDT + 14 * 16, &pf).unwrap();
    m.ram.write(TSS + 36, &0x9000u64.to_le_bytes()).unwrap();
    map(&mut m, 0xb000 + 7 * 8, 0);
    assert_eq!(
        m.raise(Event::GeneralProtection(0)),
        Ok(Step::Exception(Event::PageFault(2)))
    );
    assert_eq!(m.rip, PF);
    assert_eq!(m.ram.word(0x9000 - 48), Ok(2));
}

#[test]
fn upper_half_refetches_code_after_address_space_changes() {
    const HIGH: u64 = 0xffff_8000_0000_2000;
    let mut m = guest();
    m.interpret_only = !cfg!(target_arch = "aarch64");
    let mut t = Translator::for_dispatch();
    // Each PML4 maps the same kernel RIP to a different ADD ECX, imm8.
    for (ptr, entry) in [
        (0x800, 0x1003),
        (0xb010, 0x2003),
        (0x8800, 0x9003),
        (0x9000, 0xa003),
        (0xa000, 0xd003),
        (0xd010, 0xc003),
    ] {
        map(&mut m, ptr, entry);
    }
    m.ram.write(0x2000, &[0x83, 0xc1, 1]).unwrap();
    m.ram.write(0xc000, &[0x83, 0xc1, 2]).unwrap();
    m.frame.gpr[1] = 0;
    m.control.paging.write(4, 0xb0).unwrap();
    for (root, expected) in [(0, 1), (0, 2), (0x8000, 4), (0, 5)] {
        m.frame.gpr[0] = root;
        system(&mut m, &[15, 0x22, 0xd8]).unwrap();
        m.rip = HIGH;
        let step = m.step(&mut t).unwrap();
        assert_eq!(step == Step::Translated, !m.interpret_only);
        assert_eq!((m.rip, m.frame.gpr[1]), (HIGH + 3, expected));
    }
    assert_eq!(m.decoded.hits, 1);
    if !m.interpret_only {
        assert_eq!((m.cache.hits, m.cache.changes), (1, 2));
    }
    // An identical instruction must also fail after losing execute permission.
    m.control.paging.set_nxe(true);
    map(&mut m, 0xb010, (1 << 63) | 0x2003);
    m.rip = HIGH;
    assert_eq!(
        crate::scalar::step(&mut m, &mut t),
        Err(Error::PageFault(17))
    );
    assert_eq!((m.control.cr2, m.rip, m.frame.gpr[1]), (HIGH, HIGH, 5));
}
