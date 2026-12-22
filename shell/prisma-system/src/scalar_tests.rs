use super::*;
fn raw(code: &[u8]) -> Machine {
    let mut m = paged_image().unwrap();
    m.rip = ENTRY;
    m.ram.write(ENTRY, code).unwrap();
    m.interpret_only = true;
    m
}

#[test]
fn memory_alu_does_not_commit_flags_or_registers_on_fault() {
    let mut m = raw(&[0x48, 1, 0x40, 2]);
    let mut t = Translator::for_dispatch();
    m.frame.gpr[0] = 0x3ffe;
    m.frame.rflags = 0x247;
    m.ram.write(0xb020, &0x4001u64.to_le_bytes()).unwrap();
    let before = m.ram.word(0x4000).unwrap();
    assert_eq!(
        crate::scalar::step(&mut m, &mut t),
        Err(Error::PageFault(3))
    );
    assert_eq!(
        (m.control.cr2, m.frame.rflags, m.rip),
        (0x4000, 0x247, ENTRY)
    );
    assert_eq!(m.ram.word(0x4000), Ok(before));
    m.ram.write(0xb020, &0x4003u64.to_le_bytes()).unwrap();
    m.control.paging.flush();
    m.step(&mut t).unwrap();
    assert_eq!(m.ram.word(0x4000), Ok(before + 0x3ffe));
}

#[test]
fn boot_alignment_and_branch_flags() {
    let mut m = raw(&[
        0xb8, 0, 0, 0x20, 0, 0xff, 0xc8, 0x48, 0x01, 0xc5, 0x48, 0xf7, 0xd0, 0x48, 0x21, 0xc5,
        0x48, 0x81, 0xfd, 0, 0, 0, 1, 0x73, 7,
    ]);
    m.frame.gpr[5] = 0x1000000;
    m.frame.cf = 1;
    m.frame.rflags = 3;
    let mut t = Translator::for_dispatch();
    for i in 0..7 {
        m.step(&mut t).unwrap();
        if i == 1 {
            assert_eq!((m.frame.cf, m.frame.rflags & 1), (1, 1));
        }
    }
    assert_eq!(
        (m.rip, m.frame.gpr[5], m.frame.rflags & 0x841),
        (ENTRY + 32, 0x1000000, 64)
    );
}

#[test]
fn stack_return_reloads_cs_and_restores_stack() {
    let mut m = raw(&[0x6a, 8, 0x50, 0x48, 0xcb]);
    m.load_table(0x2800, false).unwrap();
    let mut t = Translator::for_dispatch();
    m.frame.gpr[0] = 0x2740;
    for _ in 0..3 {
        m.step(&mut t).unwrap();
    }
    assert_eq!((m.cs, m.rip, m.frame.gpr[RSP]), (8, 0x2740, RETURN));
    m.frame.gpr[RSP] -= 16;
    m.ram.write(RETURN - 8, &16u64.to_le_bytes()).unwrap();
    assert_eq!(m.far_return(), Err(Error::Descriptor));
    assert_eq!((m.cs, m.rip, m.frame.gpr[RSP]), (8, 0x2740, RETURN - 16));
}

#[test]
fn rep_fault_resumes_first_uncommitted_element() {
    let mut m = raw(&[0xf3, 0x48, 0xa5]);
    m.frame.gpr[1] = 2;
    m.frame.gpr[6] = 0xc000;
    m.frame.gpr[7] = 0xdff8;
    m.ram.write(0xc008, &99u64.to_le_bytes()).unwrap();
    assert_eq!(crate::scalar::repeat(&mut m), Err(Error::PageFault(2)));
    assert_eq!(
        (
            m.rip,
            m.control.cr2,
            m.frame.gpr[1],
            m.frame.gpr[6],
            m.frame.gpr[7]
        ),
        (ENTRY, 0xe000, 1, 0xc008, 0xe000)
    );
    assert_eq!(m.ram.word(0xdff8), Ok(41));
    m.ram.write(0xb070, &0xa003u64.to_le_bytes()).unwrap();
    crate::scalar::repeat(&mut m).unwrap();
    assert_eq!(m.ram.word(0xa000), Ok(99));
    assert_eq!((m.rip, m.frame.gpr[1]), (ENTRY + 3, 0));
}

#[test]
fn backward_copy_respects_overlap_and_rep_zero_does_not_touch_ram() {
    let mut m = raw(&[0xf3, 0xa4]);
    m.frame.gpr[1] = 3;
    m.frame.gpr[6] = 0xc002;
    m.frame.gpr[7] = 0xc003;
    m.frame.rflags |= 1024;
    m.ram.write(0xc000, b"abcd").unwrap();
    crate::scalar::repeat(&mut m).unwrap();
    assert_eq!(m.ram.read::<4>(0xc000), Ok(*b"aabc"));
    m.rip = ENTRY;
    m.frame.gpr[6] = 1 << 47;
    crate::scalar::repeat(&mut m).unwrap();
    assert_eq!(m.rip, ENTRY + 2);
}

#[test]
fn register_jit_never_accepts_memory_control_or_trailing_bytes() {
    for code in [
        &[0x8b, 0][..],
        &[0x48, 1, 0x40, 2],
        &[0x50],
        &[0x48, 0xcb],
        &[15, 0x22, 0xc0],
        &[0x31, 0xc0, 0x90],
        &[0xf3, 0xa4],
    ] {
        assert!(!crate::scalar::jit_safe(code, ENTRY), "{code:x?}");
    }
    assert!(crate::scalar::jit_safe(&[0x31, 0xc0], ENTRY));
}
