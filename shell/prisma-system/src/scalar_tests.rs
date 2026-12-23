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
fn efi_repe_cmpsb_compares_source_minus_destination_and_stops_at_mismatch() {
    let mut m = raw(&[0xf3, 0xa6, 0x0f, 0x95, 0xc0]);
    m.frame.gpr[1] = 3;
    m.frame.gpr[6] = 0xc000;
    m.frame.gpr[7] = 0xd000;
    m.frame.rflags = 0x202;
    m.ram.write(0xc000, &[7, 0x7f, 1]).unwrap();
    m.ram.write(0xd000, &[7, 0xff, 1]).unwrap();
    let mut t = Translator::for_dispatch();
    m.step(&mut t).unwrap();
    assert_eq!(
        (m.rip, m.frame.gpr[1], m.frame.gpr[6], m.frame.gpr[7]),
        (ENTRY + 2, 1, 0xc002, 0xd002)
    );
    assert_eq!((m.frame.rflags, m.frame.cf), (0xa83, 1));
    m.step(&mut t).unwrap();
    assert_eq!(m.frame.gpr[0] & 255, 1);
    m.rip = ENTRY;
    m.frame.rflags |= 1024;
    crate::scalar::repeat(&mut m).unwrap();
    assert_eq!(
        (m.frame.gpr[1], m.frame.gpr[6], m.frame.gpr[7]),
        (0, 0xc001, 0xd001)
    );
    assert_eq!((m.frame.rflags, m.frame.cf), (0x646, 0));
    m.rip = ENTRY;
    m.frame.gpr[6] = 1 << 47;
    crate::scalar::repeat(&mut m).unwrap();
    assert_eq!(
        (m.rip, m.frame.gpr[6], m.frame.rflags),
        (ENTRY + 2, 1 << 47, 0x646)
    );
}

#[test]
fn efi_repe_cmpsb_page_fault_preserves_prior_flags_and_resumes() {
    let mut m = raw(&[0xf3, 0xa6]);
    m.frame.gpr[1] = 2;
    m.frame.gpr[6] = 0xc000;
    m.frame.gpr[7] = 0xdfff;
    m.frame.rflags = 0x203;
    m.frame.cf = 1;
    m.ram.write(0xc000, &[42, 0]).unwrap();
    m.ram.write(0xdfff, &[42]).unwrap();
    assert_eq!(crate::scalar::repeat(&mut m), Err(Error::PageFault(0)));
    assert_eq!(
        (m.rip, m.frame.gpr[1], m.frame.gpr[6], m.frame.gpr[7]),
        (ENTRY, 1, 0xc001, 0xe000)
    );
    assert_eq!(
        (m.control.cr2, m.frame.rflags, m.frame.cf),
        (0xe000, 0x203, 1)
    );
    m.ram.write(0xb070, &0xa003u64.to_le_bytes()).unwrap();
    m.ram.write(0xa000, &[1]).unwrap();
    crate::scalar::repeat(&mut m).unwrap();
    assert_eq!(
        (m.rip, m.frame.gpr[1], m.frame.rflags, m.frame.cf),
        (ENTRY + 2, 0, 0x297, 1)
    );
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

#[test]
fn scalar_cache_refetches_code_and_permissions() {
    let mut m = raw(&[0x8b, 0x06]);
    let mut t = Translator::for_dispatch();
    m.frame.gpr[6] = 0xc000;
    for _ in 0..2 {
        m.rip = ENTRY;
        m.step(&mut t).unwrap();
        assert_eq!(m.frame.gpr[0], 41);
    }
    assert_eq!(m.decoded.hits, 1);
    m.rip = ENTRY;
    m.ram.write(ENTRY, &[0x8b, 0x0e]).unwrap();
    m.step(&mut t).unwrap();
    assert_eq!((m.frame.gpr[1], m.decoded.hits), (41, 1));
    m.rip = ENTRY;
    m.control.paging.set_nxe(true);
    m.ram
        .write(0xb010, &((1u64 << 63) | 0x2007).to_le_bytes())
        .unwrap();
    m.control.paging.flush();
    assert_eq!(
        crate::scalar::step(&mut m, &mut t),
        Err(Error::PageFault(17))
    );
    assert_eq!(m.rip, ENTRY);
}

#[test]
fn count_from_cl_and_condition_codes_use_full_register_indices() {
    let mut m = raw(&[
        0x49, 0xd3, 0xe8, 0x4d, 0x0f, 0x42, 0xf8, 0x45, 0x0f, 0x43, 0xf0,
    ]);
    m.frame.gpr[1] = 65;
    m.frame.gpr[8] = 0x8000_0000_0000_0001;
    m.frame.gpr[14] = u64::MAX;
    let mut t = Translator::for_dispatch();
    for _ in 0..3 {
        m.step(&mut t).unwrap();
    }
    assert_eq!(m.frame.gpr[15], 1 << 62);
    assert_eq!(m.frame.gpr[14], 0xffff_ffff);
    assert_eq!((m.frame.cf, m.frame.rflags & 0x801), (1, 0x801));
    assert_eq!(m.rip, ENTRY + 11);
}

#[test]
fn setcc_byte_registers_change_with_rex() {
    let mut m = raw(&[
        0x0f, 0x97, 0xc6, 0x40, 0x0f, 0x97, 0xc6, 0x41, 0x0f, 0x97, 0xc6,
    ]);
    let mut t = Translator::for_dispatch();
    m.frame.gpr[6] = 0xabba;
    for _ in 0..3 {
        m.step(&mut t).unwrap();
    }
    assert_eq!(
        (m.frame.gpr[2], m.frame.gpr[6], m.frame.gpr[14]),
        (256, 0xab01, 1)
    );
}

#[test]
fn carry_and_borrow_respect_operand_size_and_overflow() {
    let mut m = raw(&[]);
    m.frame.gpr[0] = 0x8000_0000;
    m.frame.rflags = 3;
    system(&mut m, &[0x19, 0xc0]).unwrap();
    assert_eq!(
        (m.frame.gpr[0], m.frame.rflags & 0x8d5, m.frame.cf),
        (0xffff_ffff, 0x95, 1)
    );
    m.frame.gpr[1] = 0;
    system(&mut m, &[0x11, 0xc8]).unwrap();
    assert_eq!((m.frame.gpr[0], m.frame.rflags & 0x8d5), (0, 0x55));
    m.frame.gpr[8] = 0x7fff_ffff_ffff_ffff;
    system(&mut m, &[0x4c, 0x13, 0xc0]).unwrap();
    assert_eq!((m.frame.gpr[8], m.frame.rflags & 0x8d5), (1 << 63, 0x894));
}

#[test]
fn register_divide_checks_overflow_before_commit() {
    let mut m = raw(&[]);
    for (bits, divisor, high, low) in [
        (32, 0, 0, 1),
        (32, 1, 0xffff_ffff, 0x8000_0000),
        (64, 0, 0, 1),
        (64, 1, u64::MAX, 1 << 63),
    ] {
        m.frame.gpr[0] = low;
        m.frame.gpr[1] = divisor;
        m.frame.gpr[2] = high;
        let bytes = if bits == 64 {
            &[0x48, 0xf7, 0xf9][..]
        } else {
            &[0xf7, 0xf9][..]
        };
        let before = m.frame.gpr;
        if divisor == 0 {
            assert_eq!(system(&mut m, bytes), Err(Error::Divide));
        } else {
            m.frame.gpr[1] = u64::MAX;
            assert_eq!(system(&mut m, bytes), Err(Error::Divide));
            m.frame.gpr[1] = divisor;
        }
        assert_eq!((m.rip, m.frame.gpr), (ENTRY, before));
    }
    m.frame.gpr[0] = (-11i64) as u64;
    m.frame.gpr[2] = u64::MAX;
    m.frame.gpr[1] = 3;
    system(&mut m, &[0xf7, 0xf9]).unwrap();
    assert_eq!((m.frame.gpr[0], m.frame.gpr[2]), (0xffff_fffd, 0xffff_fffe));
    m.frame.gpr[2] = 1;
    assert_eq!(system(&mut m, &[0x48, 0xf7, 0xf2]), Err(Error::Divide));
}

#[test]
fn divide_error_saves_pc_with_rf_and_without_error_code() {
    let mut m = raw(&[0xf7, 0xf1]);
    m.load_table(0x2800, false).unwrap();
    m.load_table(0x2810, true).unwrap();
    m.ram.write(IDT, &gate(GP)).unwrap();
    let mut t = Translator::for_dispatch();
    assert_eq!(m.step(&mut t), Ok(Step::Exception(Event::DivideError)));
    assert_eq!(m.frame.gpr[RSP], RETURN - 40);
    assert_eq!(m.ram.word(RETURN - 40), Ok(ENTRY));
    assert_eq!(m.ram.word(RETURN - 24).unwrap() & (1 << 16), 1 << 16);
    m.iretq().unwrap();
    assert_eq!(m.rip, ENTRY);
}

#[test]
fn high_bytes_low_bytes_and_signed_mul_overflow() {
    let mut m = raw(&[0x40, 0xc0, 0xef, 6, 0xc0, 0xef, 6]);
    let mut t = Translator::for_dispatch();
    m.frame.gpr[7] = 0x80c0;
    m.frame.gpr[3] = 0x80c0;
    m.step(&mut t).unwrap();
    m.step(&mut t).unwrap();
    assert_eq!((m.frame.gpr[7], m.frame.gpr[3]), (0x8003, 0x02c0));
    m.frame.gpr[0] = i64::MAX as u64;
    m.frame.gpr[7] = 2;
    system(&mut m, &[0x48, 0x0f, 0xaf, 0xc7]).unwrap();
    assert_eq!(
        (m.frame.gpr[0], m.frame.rflags & 0x801),
        (u64::MAX - 1, 0x801)
    );
    m.frame.gpr[7] = 64;
    let pc = m.rip;
    m.ram.write(pc, &[0x48, 15, 0xa3, 0xf8]).unwrap();
    m.step(&mut t).unwrap();
    assert_eq!(m.rip, pc + 4);
    assert_eq!(m.frame.cf, 0);
}

#[test]
fn cmov_reads_even_if_false_and_uses_rip_after_modrm() {
    let mut m = raw(&[0x48, 15, 0x44, 5, 0xf8, 0xdf, 0, 0]);
    let mut t = Translator::for_dispatch();
    assert_eq!(
        crate::scalar::step(&mut m, &mut t),
        Err(Error::PageFault(0))
    );
    assert_eq!((m.rip, m.control.cr2), (ENTRY, 0x10000));
    m.ram.write(PTE, &0xc003u64.to_le_bytes()).unwrap();
    m.frame.rflags |= 64;
    m.step(&mut t).unwrap();
    assert_eq!(m.frame.gpr[0], 41);
}

#[test]
fn bit_scan_uses_rex_width_and_zero_flag() {
    let mut m = raw(&[
        0x41, 0x0f, 0xbd, 0xc0, 0x49, 0x0f, 0xbc, 0xc0, 0x49, 0x0f, 0xbd, 0xc0,
    ]);
    let mut t = Translator::for_dispatch();
    m.frame.gpr[8] = 1 << 40;
    m.step(&mut t).unwrap();
    assert_eq!(m.frame.rflags & 64, 64);
    m.step(&mut t).unwrap();
    assert_eq!((m.frame.gpr[0], m.frame.rflags & 64), (40, 0));
    m.frame.gpr[8] |= 1 << 60;
    m.step(&mut t).unwrap();
    assert_eq!(m.frame.gpr[0], 60);
}

#[test]
fn widen_signed_accumulator_and_fill_dividend_without_flag_changes() {
    for (code, a, d, out_a, out_d) in [
        (
            &[0x66, 0x98, 0x66, 0x99][..],
            0x1122_3380,
            0x5555_0000,
            0x1122_ff80,
            0x5555_ffff,
        ),
        (
            &[0x98, 0x99],
            u64::MAX - 1,
            u64::MAX,
            0xffff_fffe,
            0xffff_ffff,
        ),
        (
            &[0x48, 0x98, 0x48, 0x99],
            0x8000_0001,
            0,
            0xffff_ffff_8000_0001,
            u64::MAX,
        ),
        (
            &[0x48, 0x98, 0x48, 0x99],
            0xffff_ffff_7fff_ffff,
            u64::MAX,
            0x7fff_ffff,
            0,
        ),
    ] {
        let mut m = raw(code);
        m.frame.gpr[0] = a;
        m.frame.gpr[2] = d;
        m.frame.rflags = 0x8d7;
        m.frame.cf = 1;
        let mut t = Translator::for_dispatch();
        for _ in 0..2 {
            m.step(&mut t).unwrap();
        }
        assert_eq!((m.frame.gpr[0], m.frame.gpr[2]), (out_a, out_d));
        assert_eq!(
            (m.frame.rflags, m.frame.cf, m.rip),
            (0x8d7, 1, ENTRY + code.len() as u64)
        );
    }
}

#[test]
fn rdssp_without_cet_keeps_all_bits_and_rejects_other_groups() {
    let mut t = Translator::for_dispatch();
    let mut m = raw(&[]);
    let cr4 = m.control.paging.read(4);
    assert_eq!(
        m.control.paging.write(4, cr4 | (1 << 23)),
        Err(Fault::Protection)
    );
    assert_eq!(m.control.paging.read(4), cr4);
    m.frame.gpr[0] = 7;
    crate::mmu::cpuid(&mut m.frame);
    assert_eq!(m.frame.gpr[1] & (1 << 7), 0);
    for rex in [None, Some(0x40), Some(0x41), Some(0x48), Some(0x49)] {
        for mr in 0xc8..=0xcf {
            let code = [0xf3, rex.unwrap_or(0xf3), 15, 0x1e, mr];
            let bytes = &code[usize::from(rex.is_none())..];
            m.rip = ENTRY;
            m.ram.write(ENTRY, bytes).unwrap();
            for (i, r) in m.frame.gpr.iter_mut().enumerate() {
                *r = 0xabcd_ef01_1234_0001 + i as u64;
            }
            let before = m.frame.gpr;
            m.frame.rflags = 0x10ad7;
            m.frame.cf = 1;
            assert_eq!(m.step(&mut t), Ok(Step::System));
            assert_eq!(m.frame.gpr, before);
            assert_eq!(
                (m.rip, m.frame.rflags, m.frame.cf),
                (ENTRY + bytes.len() as u64, 0xad7, 1)
            );
        }
    }
    for mr in [0x08, 0x48, 0x8f, 0xc7, 0xd0, 0xfc] {
        let mut m = raw(&[0xf3, 0x48, 15, 0x1e, mr]);
        assert_eq!(m.step(&mut t), Err(Error::Unsupported));
        assert_eq!(m.rip, ENTRY);
    }
}

#[test]
fn rdssp_refetches_modrm_on_a_page_boundary() {
    let mut m = raw(&[]);
    m.rip = 0x2ffc;
    m.ram.write(m.rip, &[0xf3, 0x48, 15, 0x1e, 0xc8]).unwrap();
    m.ram.write(0xb018, &[0; 8]).unwrap();
    m.control.paging.flush();
    m.frame.gpr[0] = 0x1234;
    assert_eq!(crate::scalar::repeat(&mut m), Err(Error::PageFault(0)));
    assert_eq!(
        (m.rip, m.control.cr2, m.frame.gpr[0]),
        (0x2ffc, 0x3000, 0x1234)
    );
    m.ram.write(0xb018, &0x3003u64.to_le_bytes()).unwrap();
    m.control.paging.flush();
    crate::scalar::repeat(&mut m).unwrap();
    assert_eq!((m.rip, m.frame.gpr[0]), (0x3001, 0x1234));
}

#[test]
fn prefixed_scans_obey_legacy_cpuid_and_rex() {
    let mut m = raw(&[
        0xf3, 15, 0xbc, 0xc9, 0xf3, 0x4d, 15, 0xbd, 0xd3, 0xf3, 15, 0xbc, 0xd0,
    ]);
    m.frame.gpr[1] = 0x100;
    m.frame.gpr[11] = 1 << 55;
    m.frame.gpr[0] = 1 << 32;
    m.frame.rflags = 0x43;
    m.frame.cf = 1;
    let mut t = Translator::for_dispatch();
    m.step(&mut t).unwrap();
    assert_eq!((m.frame.gpr[1], m.frame.rflags & 65), (8, 1));
    m.step(&mut t).unwrap();
    assert_eq!(m.frame.gpr[10], 55);
    m.step(&mut t).unwrap();
    assert_eq!((m.frame.rflags & 64, m.rip), (64, ENTRY + 13));
    for bytes in [&[0xf3, 0x48, 15, 0xbe, 0x08][..], &[0xf3, 0x49, 0x98]] {
        let mut m = raw(bytes);
        assert_eq!(m.step(&mut t), Err(Error::Unsupported));
        assert_eq!(m.rip, ENTRY);
    }
}

#[test]
fn rotate_preserves_status_and_handles_high_bytes_and_masked_counts() {
    for (code, input, output, flags) in [
        (&[0x48, 0xd1, 0xc0][..], 1u64 << 63, 1, 0x8d7),
        (&[0x48, 0xd1, 0xc8], 1, 1u64 << 63, 0x8d7),
        (&[0xc1, 0xc0, 32], u64::MAX, 0xffff_ffff, 0xd6),
        (
            &[0x48, 0xc1, 0xc0, 31],
            0x1122_3344_5566_7788,
            0x1122_3344_5566_7788u64.rotate_left(31),
            0xd6,
        ),
        (&[0xc0, 0xc4, 8], 0xffff_01ff, 0xffff_01ff, 0xd7),
        (&[0xd2, 0xcc], 0xab03ff, 0xab81ff, 0x8d7),
    ] {
        let mut m = raw(code);
        m.frame.gpr[0] = input;
        m.frame.gpr[1] = 1;
        m.frame.rflags = 0xd6;
        let mut t = Translator::for_dispatch();
        m.step(&mut t).unwrap();
        assert_eq!(
            (m.frame.gpr[0], m.frame.rflags, m.frame.cf, m.rip),
            (output, flags, flags & 1, ENTRY + code.len() as u64)
        );
    }
}

#[test]
fn extended_byte_registers_and_alignment_nops_preserve_upper_bits() {
    let mut m = raw(&[
        0x41, 0x08, 0xf4, 0x66, 0x66, 0x2e, 15, 0x1f, 0x84, 0, 0, 0, 0, 0, 0x66, 0x90, 0x30, 0xc4,
    ]);
    m.frame.gpr[12] = 0x1122_3301;
    m.frame.gpr[6] = 0x80;
    m.frame.gpr[0] = 0xffff_aa55;
    let mut t = Translator::for_dispatch();
    for _ in 0..3 {
        m.step(&mut t).unwrap();
    }
    assert_eq!(
        (m.frame.gpr[12], m.frame.rflags & 0x8c5, m.rip),
        (0x1122_3381, 0x84, ENTRY + 16)
    );
    m.step(&mut t).unwrap();
    assert_eq!(m.frame.gpr[0], 0xffff_ff55);
    assert!(!crate::scalar::jit_safe(&[0x08, 0x01], ENTRY));
}

#[test]
fn kernel_movzx_ah_distinguishes_bare_rex_from_no_rex() {
    let mut t = Translator::for_dispatch();
    for rm in 4..8u8 {
        let mut m = raw(&[15, 0xb6, 0xf8 | rm, 0x40, 15, 0xb6, 0xf0 | rm]);
        m.frame.gpr[usize::from(rm - 4)] = 0xabcd;
        m.frame.gpr[usize::from(rm)] = 0x12;
        assert!(!crate::scalar::jit_safe(&[15, 0xb6, 0xf8 | rm], ENTRY));
        m.step(&mut t).unwrap();
        assert_eq!(m.frame.gpr[7], 0xab);
        m.frame.gpr[usize::from(rm)] = 0x12;
        m.step(&mut t).unwrap();
        assert_eq!(m.frame.gpr[6], 0x12);
    }
}

#[test]
fn imul_memory_overflow_and_immediates_use_the_full_instruction_length() {
    let mut t = Translator::for_dispatch();
    for (code, a, b, expected, flags) in [
        (
            &[0x48, 0x0f, 0xaf, 5, 0, 0, 0, 0][..],
            1u64 << 62,
            2,
            1u64 << 63,
            0x801,
        ),
        (&[0x48, 0x6b, 5, 0, 0, 0, 0, 0xfe], 0, 3, (-6i64) as u64, 0),
        (
            &[0x66, 0x69, 5, 0, 0, 0, 0, 2, 0],
            0x1111_2222,
            0x4000,
            0x1111_8000,
            0x801,
        ),
        (
            &[0x69, 5, 0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff],
            u64::MAX,
            7,
            0xffff_fff9,
            0,
        ),
    ] {
        let mut m = raw(code);
        let next = ENTRY + code.len() as u64;
        m.ram.write(next, &u64::to_le_bytes(b)).unwrap();
        m.frame.gpr[0] = a;
        m.frame.rflags = 0x802;
        assert!(!crate::scalar::jit_safe(code, ENTRY));
        m.step(&mut t).unwrap();
        assert_eq!(
            (m.rip, m.frame.gpr[0], m.frame.rflags & 0x801, m.frame.cf),
            (next, expected, flags, flags & 1)
        );
    }
    let mut m = raw(&[0x48, 0x0f, 0xaf, 0x43, 0x40]);
    m.frame.gpr[3] = 0xdfbc;
    m.frame.gpr[0] = 11;
    m.frame.rflags = 0x843;
    let before = m.frame.gpr;
    assert!(matches!(
        crate::scalar::step(&mut m, &mut t),
        Err(Error::PageFault(_))
    ));
    assert_eq!(
        (m.rip, m.frame.gpr, m.frame.rflags, m.control.cr2),
        (ENTRY, before, 0x843, 0xe000)
    );
}
#[test]
fn shift_extended_word_and_rotate_do_not_touch_high_bits() {
    let mut t = Translator::for_dispatch();
    let mut m = raw(&[
        0x66, 0x41, 0xc1, 0xed, 4, 0x66, 0x41, 0xd1, 0xcd, 0x66, 0xd3, 0xe0,
    ]);
    m.frame.gpr[13] = 0x1122_ab1f;
    m.frame.gpr[0] = 0xabcd_8000;
    m.frame.gpr[1] = 1;
    m.step(&mut t).unwrap();
    assert_eq!((m.frame.gpr[13], m.frame.cf), (0x1122_0ab1, 1));
    m.step(&mut t).unwrap();
    assert_eq!((m.frame.gpr[13], m.frame.cf), (0x1122_8558, 1));
    m.step(&mut t).unwrap();
    assert_eq!(
        (m.frame.gpr[0], m.frame.rflags & 0x841, m.rip),
        (0xabcd_0000, 0x841, ENTRY + 12)
    );
}

#[test]
fn prefetch_consumes_displacement_without_loading_guest_data() {
    let mut t = Translator::for_dispatch();
    let mut m = raw(&[
        15, 0x18, 0x0a, 15, 0x18, 0x4a, 0x40, 0x41, 15, 0x0d, 0x8c, 0x24, 1, 2, 3, 4,
    ]);
    m.frame.gpr[2] = 0x10000;
    m.frame.gpr[12] = 0x20000;
    m.frame.rflags = 0x847;
    let before = m.frame.gpr;
    for n in [3, 7, 16] {
        m.step(&mut t).unwrap();
        assert_eq!(
            (m.frame.gpr, m.rip, m.frame.rflags, m.control.cr2),
            (before, ENTRY + n, 0x847, 0)
        );
    }
    for code in [&[15, 0x18, 0xca][..], &[15, 0x18, 0x22], &[15, 0x0d, 0x10]] {
        let mut m = raw(code);
        assert_eq!(m.step(&mut t), Err(Error::Unsupported));
    }
}

#[test]
fn kernel_stack_gdt_flat_data_and_ss_interrupt_shadow() {
    let mut m = raw(&[
        0xf3, 15, 0x1e, 0xfa, 15, 1, 0x54, 0x24, 6, 0x8e, 0xd8, 0x8e, 0xd0, 0x8e, 0xc0,
    ]);
    let mut t = Translator::for_dispatch();
    m.frame.gpr[RSP] = 0x27fa;
    m.frame.gpr[0] = 24;
    m.ram
        .write(GDT + 24, &0x00cf_9300_0000_ffffu64.to_le_bytes())
        .unwrap();
    m.frame.rflags = 0x247;
    for expected in [4, 9, 11, 13, 15] {
        m.step(&mut t).unwrap();
        assert_eq!(m.rip, ENTRY + expected);
        assert_eq!(m.control.accepts_maskable(&m.frame), expected != 13);
        assert_eq!(m.frame.rflags, 0x247);
    }
    assert_eq!((m.ds, m.ss, m.es), (24, 24, 24));
    for (sel, err) in [
        (27, Error::Privilege),
        (8, Error::Descriptor),
        (4, Error::Descriptor),
    ] {
        assert_eq!(m.load_data_segment(2, sel), Err(err));
    }
    m.ram
        .write(GDT + 24, &0x00cf_9200_0000_ffffu64.to_le_bytes())
        .unwrap();
    assert_eq!(m.load_data_segment(2, 24), Err(Error::Unsupported));
    m.ram
        .write(GDT + 24, &0x00cf_1300_0000_ffffu64.to_le_bytes())
        .unwrap();
    assert_eq!(m.load_data_segment(2, 24), Err(Error::NotPresent));
    assert_eq!((m.ds, m.ss, m.es), (24, 24, 24));
    assert!(m.control.accepts_maskable(&m.frame));
    m.control.cpl = 3;
    assert_eq!(
        system(&mut m, &[15, 1, 0x5c, 0x24, 6]),
        Err(Error::Privilege)
    );
}

#[test]
fn leave_checks_saved_bp_before_moving_stack() {
    let mut m = raw(&[0xc9]);
    m.frame.gpr[5] = 0xdffc;
    let before = m.frame.gpr;
    assert!(matches!(system(&mut m, &[0xc9]), Err(Error::PageFault(_))));
    assert_eq!((m.frame.gpr, m.rip, m.control.cr2), (before, ENTRY, 0xe000));
    m.frame.gpr[5] = 0xce00;
    m.ram.write(0xce00, &0x1234u64.to_le_bytes()).unwrap();
    m.step(&mut Translator::for_dispatch()).unwrap();
    assert_eq!(
        (m.frame.gpr[RSP], m.frame.gpr[5], m.rip),
        (0xce08, 0x1234, ENTRY + 1)
    );
}

#[test]
fn rep_kernel_segment_length_remains_bounded_and_fault_precise() {
    let mut m = raw(&[0xf3, 0x48, 0xa5]);
    m.frame.gpr[6] = 0xc000;
    m.frame.gpr[7] = 0xdff8;
    m.frame.gpr[1] = 8_388_609;
    let before = m.frame.gpr;
    let original = m.ram.word(0xdff8).unwrap();
    assert_eq!(crate::scalar::repeat(&mut m), Err(Error::Limit));
    assert_eq!(m.frame.gpr, before);
    assert_eq!(m.ram.word(0xdff8), Ok(original));
    m.frame.gpr[1] = 0x200b6a0 / 8;
    assert_eq!(crate::scalar::repeat(&mut m), Err(Error::PageFault(2)));
    assert_eq!(m.ram.word(0xdff8), Ok(41));
    assert_eq!(
        (m.rip, m.control.cr2, m.frame.gpr[1]),
        (ENTRY, 0xe000, 4_200_147)
    );
}

#[test]
fn kernel_flags_check_restores_flags_and_stack() {
    let mut m = raw(&[0x9c, 0x6a, 0, 0x9d, 0xb8, 1, 0, 0, 0, 0x0f, 0xa2, 0x9d]);
    let mut t = Translator::for_dispatch();
    let rsp = m.frame.gpr[RSP];
    m.frame.rflags = 0x3_0247;
    m.frame.cf = 1;
    m.step(&mut t).unwrap();
    assert_eq!(m.ram.word(rsp - 8), Ok(0x247));
    for _ in 0..2 {
        m.step(&mut t).unwrap();
    }
    assert_eq!((m.frame.cf, m.frame.rflags), (0, 2));
    for _ in 0..3 {
        m.step(&mut t).unwrap();
    }
    assert_eq!((m.rip, m.frame.gpr[RSP]), (ENTRY + 12, rsp));
    assert_eq!((m.frame.cf, m.frame.rflags), (1, 0x247));
    assert_eq!(m.frame.gpr[2], 0x0700_0061);
}

#[test]
fn flags_stack_obeys_privilege_and_operand_size() {
    let mut m = raw(&[0x66, 0x41, 0x9c, 0x66, 0x9d, 0x48, 0x9d, 0x9d]);
    let mut t = Translator::for_dispatch();
    m.frame.gpr[RSP] = USTACK;
    m.control.cpl = 3;
    m.frame.rflags = 0x003c_0203;
    m.step(&mut t).unwrap();
    assert_eq!(m.frame.gpr[RSP], USTACK - 2);
    assert_eq!(m.ram.read(USTACK - 2), Ok(0x203u16.to_le_bytes()));
    m.ram.write(USTACK - 2, &0x3000u16.to_le_bytes()).unwrap();
    m.step(&mut t).unwrap();
    assert_eq!((m.frame.rflags, m.frame.cf), (0x003c_0202, 0));
    m.ram.write(USTACK, &1u64.to_le_bytes()).unwrap();
    m.step(&mut t).unwrap();
    assert_eq!((m.frame.rflags, m.frame.cf), (0x0018_0203, 1));
    m.frame.rflags |= 0x3000;
    m.ram.write(USTACK + 8, &0u64.to_le_bytes()).unwrap();
    m.step(&mut t).unwrap();
    assert_eq!(m.frame.rflags, 0x0018_3002);
    assert_eq!((m.rip, m.frame.gpr[RSP]), (ENTRY + 8, USTACK + 16));
}

#[test]
fn stack_flags_fault_before_commit_across_pages() {
    for (op, rsp, code) in [(0x9c, 0xe004, 2), (0x9d, 0xdffc, 0)] {
        let mut m = raw(&[op]);
        m.frame.gpr[RSP] = rsp;
        m.frame.rflags = 0x10247;
        m.frame.cf = 1;
        let before = m.ram.read::<4>(0xdffc).unwrap();
        assert_eq!(system(&mut m, &[op]), Err(Error::PageFault(code)));
        assert_eq!(
            (m.rip, m.frame.gpr[RSP], m.control.cr2),
            (ENTRY, rsp, 0xe000)
        );
        assert_eq!((m.frame.rflags, m.frame.cf), (0x10247, 1));
        assert_eq!(m.ram.read(0xdffc), Ok(before));
    }
}

#[test]
fn cached_code_stops_at_first_mismatch_before_missing_page() {
    let mut m = raw(&[]);
    let bytes = [0x8b, 0x06];
    m.ram.write(0x2fff, &bytes).unwrap();
    assert_eq!(m.matches_instruction(0x2fff, &bytes), Ok(true));
    m.ram.write(0xb018, &[0; 8]).unwrap();
    m.control.paging.flush();
    m.ram.write(0x2fff, &[0x90]).unwrap();
    assert_eq!(m.matches_instruction(0x2fff, &bytes), Ok(false));
    assert_eq!(m.control.cr2, 0);
    m.ram.write(0x2fff, &bytes[..1]).unwrap();
    assert_eq!(
        m.matches_instruction(0x2fff, &bytes),
        Err(Error::PageFault(0))
    );
    assert_eq!(m.control.cr2, 0x3000);
}

#[test]
fn cr4_bit_test_uses_carry_across_the_next_branch() {
    let mut m = raw(&[15, 0x20, 0xe2, 15, 0xba, 0xe2, 0x0c, 0x73, 0x20]);
    let mut t = Translator::for_dispatch();
    m.frame.cf = 1;
    m.frame.rflags = 0x243;
    for _ in 0..3 {
        m.step(&mut t).unwrap();
    }
    assert_eq!((m.rip, m.frame.gpr[2]), (ENTRY + 41, 32));
    assert_eq!((m.frame.rflags, m.frame.cf), (0x242, 0));
}

#[test]
fn bit_operations_honor_width_and_publish_old_bit() {
    for (prefix, bits) in [(&[0x66][..], 16), (&[][..], 32), (&[0x48][..], 64)] {
        for (mr, base) in [(0xe1, 0xa3), (0xe9, 0xab), (0xf1, 0xb3), (0xf9, 0xbb)] {
            for offset in [0u8, 15, 31, 63, 0xff] {
                for old in [0u64, 0xf0f0_f0f0_f0f0_f0f0, u64::MAX] {
                    let bit = 1u64 << (offset % bits);
                    let changed = match base {
                        0xab => old | bit,
                        0xb3 => old & !bit,
                        0xbb => old ^ bit,
                        _ => old,
                    };
                    let expected = if bits == 32 && base != 0xa3 {
                        changed & 0xffff_ffff
                    } else {
                        changed
                    };
                    for body in [&[15, 0xba, mr, offset][..], &[15, base, 0xd1]] {
                        let code = [prefix, body].concat();
                        let mut m = raw(&code);
                        let mut t = Translator::for_dispatch();
                        m.frame.gpr[1] = old;
                        m.frame.gpr[2] = u64::from(offset);
                        m.frame.rflags = 0x242;
                        m.step(&mut t).unwrap();
                        let cf = u64::from(old & bit != 0);
                        assert_eq!((m.frame.cf, m.frame.rflags), (cf, 0x242 | cf));
                        assert_eq!(m.frame.gpr[1], expected);
                        assert_eq!(m.rip, ENTRY + code.len() as u64);
                    }
                }
            }
        }
    }
}

#[test]
fn immediate_bit_memory_uses_next_rip_and_faults_before_carry() {
    let mut m = raw(&[15, 0xba, 0x2d, 0xf8, 0x1f, 0, 0, 0x43]);
    let mut t = Translator::for_dispatch();
    m.ram
        .write(0x4000, &0xdead_beef_0000_0000u64.to_le_bytes())
        .unwrap();
    m.ram.write(0xb020, &0x4001u64.to_le_bytes()).unwrap();
    m.frame.rflags = 0x243;
    m.frame.cf = 1;
    assert_eq!(
        crate::scalar::step(&mut m, &mut t),
        Err(Error::PageFault(3))
    );
    assert_eq!(
        (m.rip, m.control.cr2, m.frame.rflags, m.frame.cf),
        (ENTRY, 0x4000, 0x243, 1)
    );
    assert_eq!(m.ram.word(0x4000), Ok(0xdead_beef_0000_0000));
    m.ram.write(0xb020, &0x4003u64.to_le_bytes()).unwrap();
    m.control.paging.flush();
    m.step(&mut t).unwrap();
    assert_eq!(m.ram.word(0x4000), Ok(0xdead_beef_0000_0008));
    assert_eq!((m.rip, m.frame.rflags, m.frame.cf), (ENTRY + 8, 0x242, 0));
}

#[test]
fn rip_divisor_is_loaded_before_any_arithmetic_side_effect() {
    let mut m = raw(&[
        0xf7, 0x35, 0xfa, 0x1f, 0, 0, 0x48, 0xf7, 0x3d, 0xf3, 0x1f, 0, 0,
    ]);
    let mut t = Translator::for_dispatch();
    m.ram
        .write(0x4000, &0xffff_ffff_0000_0003u64.to_le_bytes())
        .unwrap();
    m.frame.gpr[0] = 10;
    m.frame.gpr[2] = 0;
    m.step(&mut t).unwrap();
    assert_eq!((m.frame.gpr[0], m.frame.gpr[2], m.rip), (3, 1, ENTRY + 6));
    m.frame.gpr[0] = (-10i64) as u64;
    m.frame.gpr[2] = u64::MAX;
    m.ram.write(0x4000, &3u64.to_le_bytes()).unwrap();
    m.step(&mut t).unwrap();
    assert_eq!(
        (m.frame.gpr[0], m.frame.gpr[2], m.rip),
        ((-3i64) as u64, u64::MAX, ENTRY + 13)
    );
    m.ram.write(0xb020, &[0; 8]).unwrap();
    m.control.paging.flush();
    let before = m.frame.gpr;
    assert_eq!(
        system(&mut m, &[0xf7, 0x35, 0xed, 0x1f, 0, 0]),
        Err(Error::PageFault(0))
    );
    assert_eq!(
        (m.rip, m.control.cr2, m.frame.gpr),
        (ENTRY + 13, 0x4000, before)
    );
}

#[test]
fn paging_global_control_and_stack_tables_are_privileged() {
    let mut m = raw(&[
        15, 0x22, 0xe1, 15, 0x20, 0xe0, 15, 1, 0x14, 0x24, 15, 1, 0x1c, 0x24,
    ]);
    let mut t = Translator::for_dispatch();
    m.frame.gpr[1] = 0xb0;
    m.frame.gpr[RSP] = 0x8ff0;
    m.ram.write(0x8ff0, &[0; 10]).unwrap();
    for _ in 0..4 {
        m.step(&mut t).unwrap();
    }
    assert_eq!((m.rip, m.frame.gpr[0]), (ENTRY + 14, 0xb0));
    m.control.cpl = 3;
    assert_eq!(system(&mut m, &[15, 1, 0x14, 0x24]), Err(Error::Privilege));
    assert_eq!(system(&mut m, &[15, 1, 0x1c, 0x24]), Err(Error::Privilege));
    assert_eq!(m.rip, ENTRY + 14);
}

#[test]
fn gs_rip_store_uses_live_base_after_swapgs() {
    let code = [0x65, 0x48, 0x89, 5, 0xf8, 0x0f, 0, 0];
    let mut m = raw(&code);
    let mut t = Translator::for_dispatch();
    m.frame.gs_base = 0x9100;
    m.frame.fs_base = 0x2000;
    m.frame.gpr[1] = 0xc000_0102;
    m.frame.gpr[0] = 0x9200;
    m.frame.gpr[2] = 0;
    system(&mut m, &[15, 0x30]).unwrap();
    m.rip = ENTRY;
    m.frame.gpr[0] = 0xb0;
    m.step(&mut t).unwrap();
    assert_eq!(m.ram.word(0xc100), Ok(0xb0));
    assert_eq!(m.rip, ENTRY + 8);
    system(&mut m, &[15, 1, 0xf8]).unwrap();
    m.rip = ENTRY;
    m.frame.gpr[0] = 0x42;
    m.step(&mut t).unwrap();
    assert_eq!(m.decoded.hits, 1);
    assert_eq!(m.ram.word(0xc200), Ok(0x42));
    assert_eq!(m.ram.word(0xc100), Ok(0xb0));
    assert!(!crate::scalar::jit_safe(&code, ENTRY));
}

#[test]
fn fs_and_gs_preserve_high_byte_rules_and_wrap_the_linear_address() {
    let mut m = raw(&[
        0x64, 0x8a, 0x23, 0x65, 0x40, 0x8a, 0x23, 0x65, 0x66, 0x89, 0x43, 2, 0x64, 0x48, 0x8b, 0x0b,
    ]);
    let mut t = Translator::for_dispatch();
    m.frame.fs_base = 0xffff_ffff_ffff_f000;
    m.frame.gs_base = 0xffff_ffff_ffff_f100;
    m.frame.gpr[3] = 0xd100;
    m.frame.gpr[0] = 0x1234;
    m.frame.gpr[RSP] = 0x9000;
    m.ram
        .write(0xc100, &0x0123_4567_89ab_cdefu64.to_le_bytes())
        .unwrap();
    m.ram.write(0xc200, &[0x23]).unwrap();
    for _ in 0..4 {
        m.step(&mut t).unwrap();
    }
    assert_eq!((m.frame.gpr[0], m.frame.gpr[RSP]), (0xef34, 0x9023));
    assert_eq!(m.ram.read(0xc202), Ok([0x34, 0xef]));
    assert_eq!(m.frame.gpr[1], 0x0123_4567_89ab_cdef);
    assert_eq!(m.rip, ENTRY + 16);
}

#[test]
fn segment_store_checks_linear_page_permissions_before_commit() {
    let mut m = raw(&[0x65, 0x48, 0x89, 3]);
    let mut t = Translator::for_dispatch();
    m.frame.gs_base = 0xa000;
    m.control.cpl = 3;
    m.frame.gpr[3] = 0xffc;
    m.frame.gpr[0] = u64::MAX;
    let before = m.ram.read::<4>(0xaffc).unwrap();
    assert_eq!(
        crate::scalar::step(&mut m, &mut t),
        Err(Error::PageFault(7))
    );
    assert_eq!((m.rip, m.control.cr2), (ENTRY, 0xb000));
    assert_eq!(m.ram.read(0xaffc), Ok(before));
}

#[test]
fn gs_relative_sub_drives_both_arms_and_preserves_flags_on_fault() {
    let code = [0x65, 0x48, 0x2b, 5, 0xf8, 0x1f, 0, 0, 0x74, 5];
    let mut m = raw(&code);
    let mut t = Translator::for_dispatch();
    m.frame.gs_base = 0x8000;
    m.ram.write(0xc000, &42u64.to_le_bytes()).unwrap();
    for (a, result, cf, pc) in [(42, 0, 0, ENTRY + 15), (41, u64::MAX, 1, ENTRY + 10)] {
        m.frame.gpr[0] = a;
        m.rip = ENTRY;
        m.step(&mut t).unwrap();
        m.step(&mut t).unwrap();
        assert_eq!((m.frame.gpr[0], m.frame.cf, m.rip), (result, cf, pc));
        assert_eq!(m.frame.rflags & 0x40 != 0, result == 0);
    }
    m.rip = ENTRY;
    m.frame.gs_base = 0xa000;
    let before = (m.frame.gpr, m.frame.rflags, m.frame.cf);
    assert_eq!(
        crate::scalar::step(&mut m, &mut t),
        Err(Error::PageFault(0))
    );
    assert_eq!((m.frame.gpr, m.frame.rflags, m.frame.cf), before);
    assert_eq!((m.rip, m.control.cr2), (ENTRY, 0xe000));
}

#[test]
fn fs_memory_alu_and_extensions_reuse_the_guest_segment() {
    let mut t = Translator::for_dispatch();
    for (op, expected) in [
        (1, 11),
        (9, 11),
        (0x21, 0),
        (0x29, 5),
        (0x31, 11),
        (0x39, 8),
        (0x85, 8),
    ] {
        let mut m = raw(&[0x64, op, 0x03]);
        m.frame.fs_base = 0xb000;
        m.frame.gpr[3] = 0x1000;
        m.frame.gpr[0] = 3;
        m.ram.write(0xc000, &8u64.to_le_bytes()).unwrap();
        m.step(&mut t).unwrap();
        assert_eq!(m.ram.word(0xc000), Ok(expected));
        assert_eq!(m.frame.rflags & 64 != 0, matches!(op, 0x21 | 0x85));
    }
    let mut m = raw(&[
        0x64, 0x83, 0x03, 0xff, 0x64, 0x48, 0x0f, 0xbe, 0x03, 0x64, 0x0f, 0xb7, 0x0b,
    ]);
    m.frame.fs_base = 0xb000;
    m.frame.gpr[3] = 0x1000;
    m.ram.write(0xc000, &0x1281u64.to_le_bytes()).unwrap();
    for _ in 0..3 {
        m.step(&mut t).unwrap();
    }
    assert_eq!((m.frame.gpr[0], m.frame.gpr[1]), ((-128i64) as u64, 0x1280));
    assert_eq!(m.ram.word(0xc000), Ok(0x1280));
}

#[test]
fn lidt_rdi_updates_exception_target_only_after_a_complete_read() {
    let mut m = raw(&[15, 1, 0x1f]);
    let mut t = Translator::for_dispatch();
    m.load_table(0x2800, false).unwrap();
    m.ram.write(0x8ff0, &223u16.to_le_bytes()).unwrap();
    m.ram.write(0x8ff2, &0xc000u64.to_le_bytes()).unwrap();
    m.ram.write(0xc000 + 13 * 16, &gate(0x2800)).unwrap();
    m.frame.gpr[7] = 0x8ff0;
    assert_eq!(m.step(&mut t), Ok(Step::System));
    assert_eq!(m.rip, ENTRY + 3);
    m.frame.gpr[7] = 0xdff7;
    assert_eq!(system(&mut m, &[15, 1, 0x1f]), Err(Error::PageFault(0)));
    assert_eq!((m.rip, m.control.cr2), (ENTRY + 3, 0xe000));
    m.deliver(Event::GeneralProtection(0)).unwrap();
    assert_eq!(m.rip, 0x2800);
}

#[test]
fn system_operand_fetch_stops_before_an_inaccessible_page() {
    let mut m = raw(&[]);
    m.ram.write(0xb018, &[0; 8]).unwrap();
    m.control.paging.flush();
    m.rip = 0x2ffd;
    m.ram.write(m.rip, &[15, 1, 0x1f]).unwrap();
    assert_eq!(&instruction(&mut m).unwrap()[..3], &[15, 1, 0x1f]);
    m.ram.write(m.rip, &[15, 1, 0x1c]).unwrap();
    assert_eq!(instruction(&mut m), Err(Error::PageFault(0)));
    assert_eq!(m.control.cr2, 0x3000);
    m.rip = 0x2ffa;
    m.ram
        .write(m.rip, &[0x43, 15, 1, 0x54, 0xa5, 0xfc])
        .unwrap();
    m.frame.gpr[13] = 0x87f0;
    m.frame.gpr[12] = 5;
    m.ram.write(0x8800, &[0; 10]).unwrap();
    let code = instruction(&mut m).unwrap();
    system(&mut m, &code).unwrap();
    assert_eq!(m.rip, 0x3000);
    m.control.cpl = 3;
    m.frame.gpr[7] = 0xe000;
    for mr in [0x17, 0x1f, 0x3f] {
        assert_eq!(system(&mut m, &[15, 1, mr]), Err(Error::Privilege));
    }
    assert_eq!((m.rip, m.control.cr2), (0x3000, 0x3000));
}

#[test]
fn locked_compare_exchange_retires_before_the_kernel_branch() {
    let code = [0xf0, 0x48, 15, 0xb1, 0x13, 0x75, 6];
    let mut t = Translator::for_dispatch();
    let mut m = raw(&code);
    m.frame.gpr[3] = 0xc000;
    m.ram.write(0xc000, &42u64.to_le_bytes()).unwrap();
    m.frame.gpr[2] = 0x1234_5678_90ab_cdef;
    for (acc, next, pc, flags) in [
        (41, 42, ENTRY + 13, 0x297),
        (42, m.frame.gpr[2], ENTRY + 7, 0x246),
    ] {
        m.rip = ENTRY;
        m.frame.gpr[0] = acc;
        m.frame.rflags = 0x202;
        m.step(&mut t).unwrap();
        m.step(&mut t).unwrap();
        assert_eq!(m.ram.word(0xc000), Ok(next));
        assert_eq!(
            (m.frame.gpr[0], m.frame.rflags, m.frame.cf, m.rip),
            (42, flags, flags & 1, pc)
        );
    }
    assert!(!crate::scalar::jit_safe(&code[..5], ENTRY));
}

#[test]
fn compare_exchange_write_faults_even_when_the_comparison_fails() {
    let mut t = Translator::for_dispatch();
    for (pte, exception) in [(0, 2), (0x4001u64, 3)] {
        for expected in [0, 1] {
            let mut m = raw(&[0xf0, 0x48, 15, 0xb1, 0x13]);
            m.frame.gpr[3] = 0x3ffc;
            m.frame.gpr[0] = expected;
            m.frame.gpr[2] = u64::MAX;
            m.ram.write(0x3ffc, &[0; 8]).unwrap();
            m.ram.write(0xb020, &pte.to_le_bytes()).unwrap();
            m.frame.rflags = 0x243;
            m.frame.cf = 1;
            assert_eq!(
                crate::scalar::step(&mut m, &mut t),
                Err(Error::PageFault(exception))
            );
            assert_eq!(
                (
                    m.control.cr2,
                    m.rip,
                    m.frame.gpr[0],
                    m.frame.rflags,
                    m.frame.cf
                ),
                (0x4000, ENTRY, expected, 0x243, 1)
            );
            assert_eq!(m.ram.word(0x3ffc), Ok(0));
            m.ram.write(0xb020, &0x4003u64.to_le_bytes()).unwrap();
            m.control.paging.flush();
            m.step(&mut t).unwrap();
            assert_eq!(m.frame.gpr[0], 0);
            assert_eq!(
                m.ram.word(0x3ffc),
                Ok(if expected == 0 { u64::MAX } else { 0 })
            );
            assert_ne!(m.ram.word(0xb020).unwrap() & 64, 0);
        }
    }
}

#[test]
fn compare_exchange_memory_obeys_width_and_rip_relative_addressing() {
    let mut t = Translator::for_dispatch();
    for (code, expected) in [
        (&[0xf0, 15, 0xb0, 0x23][..], 0x1122_3344_5566_772a),
        (&[0x66, 0xf0, 15, 0xb1, 0x13], 0x1122_3344_5566_002a),
        (&[0xf0, 0x66, 15, 0xb1, 0x13], 0x1122_3344_5566_002a),
        (&[0xf0, 15, 0xb1, 0x13], 42),
        (&[15, 0xb1, 0x13], 42),
        (&[0xf0, 0x48, 15, 0xb1, 0x15, 0xf7, 0x9f, 0, 0], 42),
    ] {
        let mut m = raw(code);
        m.frame.gpr[0] = 0x1122_3344_5566_7788;
        m.frame.gpr[3] = 0xc000;
        m.frame.gpr[2] = 0x55;
        m.ram.write(0xc000, &42u64.to_le_bytes()).unwrap();
        m.step(&mut t).unwrap();
        assert_eq!(m.frame.gpr[0], expected, "{code:02x?}");
        assert_eq!(m.ram.word(0xc000), Ok(42));
        m.rip = ENTRY;
        m.step(&mut t).unwrap();
        assert_eq!(m.frame.gpr[0], expected);
        assert_eq!(
            m.ram.word(0xc000),
            Ok(if code[2] == 0xb0 { 0x77 } else { 0x55 })
        );
    }
    for bytes in [[0xf0, 15, 0xb1, 0xd3], [0xf0, 15, 0xb0, 0xd3]] {
        let mut m = raw(&bytes);
        assert_eq!(m.step(&mut t), Err(Error::Unsupported));
        assert_eq!(m.rip, ENTRY);
    }
}

#[test]
fn locked_inc_dec_preserve_carry_and_obey_operand_width() {
    let mut t = Translator::for_dispatch();
    for (code, old, new, flags) in [
        (&[0xfe, 0x43, 0x58][..], 0xaa7f, 0xaa80, 0xa92),
        (&[0x3e, 0xfe, 0x4b, 0x58][..], 0xaa80, 0xaa7f, 0xa12),
        (
            &[0xf0, 0xff, 0x43, 0x58][..],
            0xabcd_0000_7fff_ffffu64,
            0xabcd_0000_8000_0000,
            0xa96,
        ),
        (
            &[0x66, 0xf0, 0xff, 0x4b, 0x58],
            0x5678_8000,
            0x5678_7fff,
            0xa16,
        ),
        (
            &[0xf0, 0x66, 0xff, 0x43, 0x58],
            0x5678_ffff,
            0x5678_0000,
            0x256,
        ),
        (&[0xf0, 0x48, 0xff, 0x4c, 0x8b, 0x50], 0, u64::MAX, 0x296),
        (
            &[0xf0, 0x48, 0xff, 0x05, 0x50, 0xa0, 0, 0],
            u64::MAX,
            0,
            0x256,
        ),
    ] {
        assert!(!crate::scalar::jit_safe(code, ENTRY));
        let mut m = raw(code);
        m.frame.gpr[3] = 0xc000;
        m.frame.gpr[1] = 2;
        for cf in [0, 1] {
            m.rip = ENTRY;
            m.frame.rflags = 0x202 | cf;
            m.frame.cf = cf;
            m.ram.write(0xc058, &old.to_le_bytes()).unwrap();
            m.step(&mut t).unwrap();
            assert_eq!(m.ram.word(0xc058), Ok(new), "{code:02x?}");
            assert_eq!(
                (m.frame.rflags, m.frame.cf, m.rip),
                (flags | cf, cf, ENTRY + code.len() as u64),
                "{code:02x?}"
            );
        }
    }
}

#[test]
fn inc_dec_require_write_access_before_updating_memory_or_flags() {
    let mut t = Translator::for_dispatch();
    for code in [&[0xf0, 0xff, 0x03][..], &[0xf0, 0xff, 0x0b], &[0xff, 0x03]] {
        for (addr, pte, err) in [(0x4000, 0u64, 2), (0x3fff, 0, 2), (0x3ffe, 0x4001, 3)] {
            let mut m = raw(code);
            m.frame.gpr[3] = addr;
            m.frame.rflags = 0x243;
            m.frame.cf = 1;
            m.ram.write(addr, &[0xff; 8]).unwrap();
            m.ram.write(0xb020, &pte.to_le_bytes()).unwrap();
            assert_eq!(
                crate::scalar::step(&mut m, &mut t),
                Err(Error::PageFault(err))
            );
            assert_eq!(
                (m.control.cr2, m.rip, m.frame.rflags, m.frame.cf),
                (0x4000, ENTRY, 0x243, 1)
            );
            assert_eq!(m.ram.word(addr), Ok(u64::MAX));
            m.ram.write(0xb020, &0x4003u64.to_le_bytes()).unwrap();
            m.control.paging.flush();
            m.step(&mut t).unwrap();
            assert_eq!(
                m.ram.word(addr),
                Ok(if code.ends_with(&[0x0b]) {
                    u64::MAX - 1
                } else {
                    0xffff_ffff_0000_0000
                })
            );
        }
    }
    for byte in [0xc3, 0xcb, 0x13, 0x23, 0x33] {
        let mut m = raw(&[0xf0, 0xff, byte]);
        assert_eq!(m.step(&mut t), Err(Error::Unsupported));
        assert_eq!(m.rip, ENTRY);
    }
}

#[test]
fn locked_bts_rip_publishes_the_old_bit_to_the_next_jump() {
    let code = [0xf0, 0x48, 15, 0xab, 5, 0xf7, 0x9f, 0, 0, 0x72, 7];
    let mut t = Translator::for_dispatch();
    let mut m = raw(&code);
    m.frame.gpr[0] = 65;
    m.ram.write(0xc000, &0x55aa_u64.to_le_bytes()).unwrap();
    m.ram.write(0xc008, &[0; 8]).unwrap();
    for (carry, pc) in [(0, ENTRY + 11), (1, ENTRY + 18)] {
        m.rip = ENTRY;
        m.frame.rflags = 0x243 - carry;
        m.frame.cf = 1 - carry;
        m.step(&mut t).unwrap();
        assert_eq!(
            (m.frame.cf, m.frame.rflags, m.rip),
            (carry, 0x242 | carry, ENTRY + 9)
        );
        assert_eq!(m.ram.word(0xc000), Ok(0x55aa));
        assert_eq!(m.ram.word(0xc008), Ok(2));
        m.step(&mut t).unwrap();
        assert_eq!(m.rip, pc);
    }
    assert!(!crate::scalar::jit_safe(&code[..9], ENTRY));
}

#[test]
fn memory_bit_strings_use_signed_offsets_with_live_registers() {
    let mut t = Translator::for_dispatch();
    for (prefix, width) in [(&[0x66][..], 16i64), (&[][..], 32), (&[0x48][..], 64)] {
        for op in [0xa3, 0xab, 0xb3, 0xbb] {
            let lock = if op == 0xa3 { &[][..] } else { &[0xf0][..] };
            let code = [lock, prefix, &[15, op, 0x13]].concat();
            let mut m = raw(&code);
            m.frame.gpr[3] = 0xc018;
            for index in [-width - 1, -width, -1, 0, width - 1, width, width + 1] {
                let addr = 0xc018u64.wrapping_add_signed(index.div_euclid(width) * (width / 8));
                let mask = 1u64 << index.rem_euclid(width);
                for old in [0u64, u64::MAX] {
                    m.rip = ENTRY;
                    m.frame.gpr[2] = (index as u64) & (u64::MAX >> (64 - width));
                    m.ram.write(0xc000, &[0x55; 48]).unwrap();
                    m.ram.write(addr, &old.to_le_bytes()).unwrap();
                    let expected = match op {
                        0xab => old | mask,
                        0xb3 => old & !mask,
                        0xbb => old ^ mask,
                        _ => old,
                    };
                    m.step(&mut t).unwrap();
                    assert_eq!(m.ram.word(addr), Ok(expected), "{code:02x?} {index}");
                    assert_eq!(m.frame.cf, u64::from(old & mask != 0));
                    assert_eq!(m.frame.cf, m.frame.rflags & 1);
                }
            }
        }
    }
}

#[test]
fn locked_bit_faults_before_carry_and_retries_the_entire_word() {
    let mut t = Translator::for_dispatch();
    for (code, addr) in [
        (&[0xf0, 0x48, 15, 0xab, 3][..], 0x3ff5),
        (&[0x66, 0xf0, 15, 0xba, 0x2b, 0xf1], 0x3fff),
    ] {
        let mut m = raw(code);
        m.frame.gpr[3] = addr;
        m.frame.gpr[0] = 65;
        m.ram.write(0x3ffd, &[0; 8]).unwrap();
        m.ram.write(0xb020, &[0; 8]).unwrap();
        m.frame.rflags = 0x243;
        m.frame.cf = 1;
        assert_eq!(
            crate::scalar::step(&mut m, &mut t),
            Err(Error::PageFault(2))
        );
        assert_eq!(
            (m.rip, m.control.cr2, m.frame.rflags, m.frame.cf),
            (ENTRY, 0x4000, 0x243, 1)
        );
        assert_eq!(m.ram.word(0x3ffd), Ok(0));
        m.ram.write(0xb020, &0x4003u64.to_le_bytes()).unwrap();
        m.control.paging.flush();
        m.step(&mut t).unwrap();
        assert_eq!(
            m.ram.word(0x3ffd),
            Ok(if addr == 0x3fff { 0x20000 } else { 2 })
        );
        assert_eq!((m.frame.rflags, m.frame.cf), (0x242, 0));
    }
    for code in [
        &[0xf0, 15, 0xa3, 3][..],
        &[0xf0, 15, 0xab, 0xc3],
        &[0xf0, 15, 0xba, 0x23, 0],
    ] {
        let mut m = raw(code);
        assert_eq!(m.step(&mut t), Err(Error::Unsupported));
        assert_eq!(m.rip, ENTRY);
    }
}

#[cfg(all(target_arch = "x86_64", target_os = "linux", not(miri)))]
#[test]
fn differential_bit_strings_against_native_x86_64() {
    let mut t = Translator::for_dispatch();
    for (prefix, width) in [(&[0x66][..], 16i64), (&[][..], 32), (&[0x48][..], 64)] {
        for op in [0xa3, 0xab, 0xb3, 0xbb] {
            let lock = if op == 0xa3 { &[][..] } else { &[0xf0][..] };
            let code = [lock, prefix, &[15, op, 0x13]].concat();
            let mut m = raw(&code);
            m.frame.gpr[3] = 0xc018;
            for index in [-width - 1, -width, -1, 0, width - 1, width, width + 1] {
                for init in [0, 0xff] {
                    #[repr(align(64))]
                    struct Aligned([u8; 48]);
                    let mut storage = Aligned([init; 48]);
                    let data = &mut storage.0;
                    m.ram.write(0xc000, data).unwrap();
                    m.rip = ENTRY;
                    m.frame.gpr[2] = index as u64;
                    m.step(&mut t).unwrap();
                    let base = data.as_mut_ptr().wrapping_add(24);
                    macro_rules! reference {
                        ($ins:literal) => {{
                            let cf:u8;
                            // SAFETY: fixed instructions and an exclusive aligned array.
                            // The bounded indices select at most bytes 8..39 of this array.
                            unsafe {
                                core::arch::asm!(
                                    $ins,"setc {cf}",
                                    base=in(reg) base, index=in(reg) index,
                                    cf=lateout(reg_byte) cf, options(nostack)
                                );
                            }
                            cf
                        }};
                    }
                    let carry = match (width, op) {
                        (16, 0xa3) => reference!("bt word ptr [{base}], {index:x}"),
                        (16, 0xab) => reference!("lock bts word ptr [{base}], {index:x}"),
                        (16, 0xb3) => reference!("lock btr word ptr [{base}], {index:x}"),
                        (16, 0xbb) => reference!("lock btc word ptr [{base}], {index:x}"),
                        (32, 0xa3) => reference!("bt dword ptr [{base}], {index:e}"),
                        (32, 0xab) => reference!("lock bts dword ptr [{base}], {index:e}"),
                        (32, 0xb3) => reference!("lock btr dword ptr [{base}], {index:e}"),
                        (32, 0xbb) => reference!("lock btc dword ptr [{base}], {index:e}"),
                        (64, 0xa3) => reference!("bt qword ptr [{base}], {index:r}"),
                        (64, 0xab) => reference!("lock bts qword ptr [{base}], {index:r}"),
                        (64, 0xb3) => reference!("lock btr qword ptr [{base}], {index:r}"),
                        (64, 0xbb) => reference!("lock btc qword ptr [{base}], {index:r}"),
                        _ => unreachable!(),
                    };
                    assert_eq!(
                        m.ram.read::<48>(0xc000).unwrap(),
                        *data,
                        "{code:02x?} {index}"
                    );
                    assert_eq!(m.frame.cf, u64::from(carry), "{code:02x?} {index}");
                    assert_eq!(m.frame.rflags & 1, u64::from(carry));
                }
            }
        }
    }
}

#[test]
fn cs_prefixed_call_uses_the_end_of_the_whole_instruction() {
    let mut t = Translator::for_dispatch();
    for (disp, dest) in [(0x719ad9_i32, ENTRY + 6 + 0x719ad9), (-22, ENTRY - 16)] {
        let code = [&[0x2e, 0xe8][..], &disp.to_le_bytes()].concat();
        let mut m = raw(&code);
        m.frame.gpr[RSP] = 0xc008;
        m.step(&mut t).unwrap();
        assert_eq!(
            (m.rip, m.frame.gpr[RSP], m.ram.word(0xc000)),
            (dest, 0xc000, Ok(ENTRY + 6))
        );
        if dest < ENTRY {
            m.ram.write(dest, &[0xc3]).unwrap();
            m.step(&mut t).unwrap();
            assert_eq!((m.rip, m.frame.gpr[RSP]), (ENTRY + 6, 0xc008));
        }
        assert!(!crate::scalar::jit_safe(&code, ENTRY));
    }
}

#[test]
fn cs_call_checks_fetch_and_stack_before_commit() {
    let mut t = Translator::for_dispatch();
    let code = [0x2e, 0xe8, 0xd9, 0x9a, 0x71, 0];
    let mut m = raw(&code);
    m.frame.gpr[RSP] = 0x4004;
    m.ram.write(0x3ffc, &[0xbb; 8]).unwrap();
    m.ram.write(0xb020, &[0; 8]).unwrap();
    assert_eq!(
        crate::scalar::step(&mut m, &mut t),
        Err(Error::PageFault(2))
    );
    assert_eq!(
        (m.rip, m.control.cr2, m.frame.gpr[RSP]),
        (ENTRY, 0x4000, 0x4004)
    );
    assert_eq!(m.ram.read(0x3ffc), Ok([0xbb; 8]));
    m.rip = 0x3ffb;
    m.ram.write(m.rip, &code).unwrap();
    m.frame.gpr[RSP] = 0xc008;
    let before = m.ram.word(0xc000);
    for (nxe, code) in [(false, 0), (true, 16)] {
        m.control.paging.set_nxe(nxe);
        assert_eq!(
            crate::scalar::step(&mut m, &mut t),
            Err(Error::PageFault(code))
        );
        assert_eq!(
            (m.rip, m.control.cr2, m.frame.gpr[RSP]),
            (0x3ffb, 0x4000, 0xc008)
        );
        assert_eq!(m.ram.word(0xc000), before);
    }
}

#[test]
fn parrot_cmp_reads_high_half_data_then_branches_on_unsigned_borrow() {
    const PC: u64 = 0xffff_ffff_8147_4069;
    const DATA: u64 = 0xffff_ffff_8320_79d8;
    let mut t = Translator::for_dispatch();
    let mut m = raw(&[]);
    m.rip = PC;
    // Only the kernel aliases for code and data share these low RAM frames.
    for (ptr, entry) in [
        (0xff8, 0x1003u64),
        (0x1ff0, 0x6003),
        (0x6050, 0xb003),
        (0x60c8, 0xd003),
        (0xb3a0, 0x2003),
        (0xd038, 0),
    ] {
        m.ram.write(ptr, &entry.to_le_bytes()).unwrap();
    }
    m.ram
        .write(
            0x2069,
            &[
                0x48, 0x3b, 0x3d, 0x68, 0x39, 0xd9, 1, 0x0f, 0x82, 0xe0, 0, 0, 0,
            ],
        )
        .unwrap();
    m.frame.gpr[7] = 1;
    m.frame.rflags = 0x242;
    assert_eq!(
        crate::scalar::step(&mut m, &mut t),
        Err(Error::PageFault(0))
    );
    assert_eq!((m.control.cr2, m.rip, m.frame.rflags), (DATA, PC, 0x242));
    m.ram.write(0xd038, &0xc001u64.to_le_bytes()).unwrap();
    m.control.paging.flush();
    for (word, cf, target) in [(2u64, 1, PC + 13 + 0xe0), (1, 0, PC + 13), (0, 0, PC + 13)] {
        m.ram.write(0xc9d8, &word.to_le_bytes()).unwrap();
        m.rip = PC;
        m.step(&mut t).unwrap();
        assert_eq!((m.rip, m.frame.gpr[7], m.frame.cf), (PC + 7, 1, cf));
        assert_eq!(m.ram.word(0xc9d8), Ok(word));
        m.step(&mut t).unwrap();
        assert_eq!(m.rip, target);
    }
}

#[test]
fn rip_test_and_cmp_respect_read_only_data_and_operand_order() {
    let mut t = Translator::for_dispatch();
    for (op, flags) in [(0x85, 0x246), (0x39, 0x202), (0x3b, 0x297)] {
        let mut m = raw(&[0x48, op, 5, 0xf9, 0x1f, 0, 0]);
        m.ram.write(0xb020, &0x4001u64.to_le_bytes()).unwrap();
        m.ram.write(0x4000, &2u64.to_le_bytes()).unwrap();
        m.frame.gpr[0] = 1;
        m.frame.rflags = 0x202;
        m.step(&mut t).unwrap();
        assert_eq!((m.frame.rflags, m.frame.cf), (flags, flags & 1));
        assert_eq!((m.frame.gpr[0], m.ram.word(0x4000)), (1, Ok(2)));
        assert_eq!(m.ram.word(0xb020).unwrap() & 64, 0);
    }
}

#[test]
fn segmented_test_immediate_reads_live_base_and_includes_the_immediate_in_rip() {
    let mut t = Translator::for_dispatch();
    let code = [0x65, 0xf6, 5, 0xf3, 0x06, 0xb0, 2, 0xf0, 0x74, 0x52];
    let mut m = raw(&code);
    m.ram.write(0xc000, &[0x0f, 0x10]).unwrap();
    m.frame.rflags = 0x203;
    for (address, pc) in [(0xc000u64, ENTRY + 10 + 0x52), (0xc001, ENTRY + 10)] {
        m.rip = ENTRY;
        m.frame.gs_base = address.wrapping_sub(ENTRY + 8 + 0x2b006f3);
        m.step(&mut t).unwrap();
        assert_eq!((m.rip, m.frame.cf), (ENTRY + 8, 0));
        m.step(&mut t).unwrap();
        assert_eq!(m.rip, pc);
        assert_eq!(m.ram.read(0xc000), Ok([0xf, 0x10]));
    }
    let mut m = raw(&[0x64, 0x48, 0xf7, 3, 0, 0, 0, 0x80]);
    m.frame.fs_base = 0x3000;
    m.frame.gpr[3] = 0xffc;
    m.ram.write(0x3ffc, &(1u64 << 63).to_le_bytes()).unwrap();
    m.ram.write(0xb020, &[0; 8]).unwrap();
    m.frame.rflags = 0x243;
    m.frame.cf = 1;
    assert_eq!(
        crate::scalar::step(&mut m, &mut t),
        Err(Error::PageFault(0))
    );
    assert_eq!(
        (m.rip, m.control.cr2, m.frame.rflags, m.frame.cf),
        (ENTRY, 0x4000, 0x243, 1)
    );
    m.ram.write(0xb020, &0x4001u64.to_le_bytes()).unwrap();
    m.control.paging.flush();
    m.step(&mut t).unwrap();
    assert_eq!((m.rip, m.frame.rflags, m.frame.cf), (ENTRY + 8, 0x286, 0));
    assert_eq!(m.ram.word(0x3ffc), Ok(1 << 63));
}

#[test]
fn single_string_store_handles_systemd_tail_with_zero_count() {
    let mut m = raw(&[0xf3, 0x48, 0xab, 0xab, 0x66, 0xab]);
    m.frame.gpr[1] = 1;
    m.frame.gpr[7] = 0xd000;
    m.frame.gpr[0] = 0x0123456789abcdef;
    let mut t = Translator::for_dispatch();
    for (offset, n) in [(3, 8), (4, 12), (6, 14)] {
        m.step(&mut t).unwrap();
        assert_eq!(
            (m.rip, m.frame.gpr[1], m.frame.gpr[7]),
            (ENTRY + offset, 0, 0xd000 + n)
        );
    }
    assert_eq!(m.ram.word(0xd000), Ok(m.frame.gpr[0]));
    assert_eq!(m.ram.word(0xd008), Ok(0xcdef89abcdef));
}

#[test]
fn single_string_elements_preserve_count_and_retry_on_fault() {
    for (op, size) in [
        (&[0xa4][..], 1),
        (&[0x66, 0xa5], 2),
        (&[0xa5], 4),
        (&[0x48, 0xa5], 8),
        (&[0xaa], 1),
        (&[0x48, 0xab], 8),
    ] {
        let mut m = raw(op);
        let copy = op.last().unwrap() & 8 == 0;
        let mut t = Translator::for_dispatch();
        m.frame.gpr[0] = 0x0123456789abcdef;
        m.frame.gpr[1] = u64::MAX;
        m.frame.gpr[6] = 0xd000;
        m.frame.gpr[7] = 0x4000;
        m.frame.rflags = 0x646;
        m.ram
            .write(0xd000, &0xfedcba9876543210u64.to_le_bytes())
            .unwrap();
        m.ram.write(0xb020, &0u64.to_le_bytes()).unwrap();
        assert_eq!(
            crate::scalar::special_op(&mut m, op),
            Err(Error::PageFault(2))
        );
        assert_eq!(
            (m.rip, m.frame.gpr[6], m.frame.gpr[7]),
            (ENTRY, 0xd000, 0x4000)
        );
        m.ram.write(0xb020, &0x4003u64.to_le_bytes()).unwrap();
        m.control.paging.flush();
        m.step(&mut t).unwrap();
        let value = if copy {
            0xfedcba9876543210
        } else {
            m.frame.gpr[0]
        };
        assert_eq!(
            m.ram.word(0x4000),
            Ok(value & (u64::MAX >> (64 - 8 * size)))
        );
        assert_eq!(m.rip, ENTRY + op.len() as u64);
        assert_eq!(
            (m.frame.gpr[6], m.frame.gpr[7]),
            (if copy { 0xd000 - size } else { 0xd000 }, 0x4000 - size)
        );
        assert_eq!((m.frame.gpr[1], m.frame.rflags), (u64::MAX, 0x646));
    }
}

#[test]
fn rep_ret_pops_once_and_preserves_flags_and_count() {
    for interpret in [true, false] {
        let mut m = raw(&[0xf3, 0xc3, 0x90, 0x66]);
        let mut t = Translator::for_dispatch();
        m.interpret_only = interpret;
        m.frame.rflags = 0x246;
        for count in [0, 99] {
            m.rip = ENTRY;
            m.frame.gpr[1] = count;
            m.frame.gpr[RSP] = 0xd000;
            m.ram
                .write(0xd000, &(ENTRY + 32 + count).to_le_bytes())
                .unwrap();
            m.step(&mut t).unwrap();
            assert_eq!(
                (m.rip, m.frame.gpr[RSP], m.frame.gpr[1], m.frame.rflags),
                (ENTRY + 32 + count, 0xd008, count, 0x246)
            );
        }
    }
    let mut m = raw(&[0xf3, 0xc3]);
    m.frame.gpr[RSP] = 0x3ffc;
    m.ram.write(0xb020, &0u64.to_le_bytes()).unwrap();
    assert_eq!(
        crate::scalar::step(&mut m, &mut Translator::for_dispatch()),
        Err(Error::PageFault(0))
    );
    assert_eq!(
        (m.rip, m.frame.gpr[RSP], m.control.cr2),
        (ENTRY, 0x3ffc, 0x4000)
    );
}

#[test]
fn gs_kernel_counter_roundtrips_across_call_and_drives_je() {
    // Same displacements as the kernel, with a local RET as the callee.
    let code = [
        0x65, 0xff, 5, 0, 0xe4, 0xb1, 2, 0xe8, 0x14, 0, 0, 0, 0x65, 0xff, 0x0d, 0xf4, 0xe3, 0xb1,
        2, 0x74, 5,
    ];
    let mut m = raw(&code);
    let mut t = Translator::for_dispatch();
    m.frame.gpr[RSP] = 0xd000;
    m.ram.write(ENTRY + 32, &[0xc3]).unwrap();
    m.frame.cf = 1;
    m.frame.rflags = 0x203;
    for (addr, init, pc) in [(0xc000u64, 0u64, ENTRY + 26), (0xc010, 42, ENTRY + 21)] {
        m.rip = ENTRY;
        m.frame.gs_base = addr.wrapping_sub(ENTRY + 7 + 0x2b1_e400);
        m.ram.write(addr, &init.to_le_bytes()).unwrap();
        m.step(&mut t).unwrap();
        assert_eq!((m.ram.word(addr), m.rip), (Ok(init + 1), ENTRY + 7));
        m.step(&mut t).unwrap();
        assert_eq!(m.rip, ENTRY + 32);
        m.step(&mut t).unwrap();
        assert_eq!(m.rip, ENTRY + 12);
        m.step(&mut t).unwrap();
        assert_eq!(
            (m.ram.word(addr), m.frame.cf, m.frame.rflags & 1),
            (Ok(init), 1, 1)
        );
        m.step(&mut t).unwrap();
        assert_eq!((m.rip, m.frame.gpr[RSP]), (pc, 0xd000));
    }
    assert_eq!(m.ram.word(0xc000), Ok(0));
    assert!(m.decoded.hits >= 5);
}

#[test]
fn fs_inc_checks_both_pages_and_excludes_indirect_control_flow() {
    let mut t = Translator::for_dispatch();
    let mut m = raw(&[0x64, 0x48, 0xff, 3]);
    m.frame.fs_base = 0x3000;
    m.frame.gpr[3] = 0xffc;
    m.ram.write(0x3ffc, &[0xff; 8]).unwrap();
    m.ram.write(0xb020, &0x4001u64.to_le_bytes()).unwrap();
    m.frame.rflags = 0x203;
    m.frame.cf = 1;
    assert_eq!(
        crate::scalar::step(&mut m, &mut t),
        Err(Error::PageFault(3))
    );
    assert_eq!(
        (m.rip, m.control.cr2, m.frame.rflags, m.frame.cf),
        (ENTRY, 0x4000, 0x203, 1)
    );
    assert_eq!(m.ram.word(0x3ffc), Ok(u64::MAX));
    for mr in [0xc3, 0xcb, 0x13, 0x23, 0xf3] {
        let mut bad = raw(&[0x65, 0xff, mr]);
        assert_eq!(
            crate::scalar::step(&mut bad, &mut t),
            Err(Error::Unsupported)
        );
        assert_eq!(bad.rip, ENTRY);
    }
}

#[test]
fn kernel_sete_writes_adjacent_bytes_using_live_flags() {
    let code = [
        15, 0x94, 0x44, 0x24, 0x2a, 0x48, 0x85, 0xc9, 15, 0x94, 0x44, 0x24, 0x2b,
    ];
    let mut m = raw(&code);
    let mut t = Translator::for_dispatch();
    m.frame.gpr[RSP] = 0xc000;
    for (zf, rcx) in [(true, 1), (false, 0)] {
        m.rip = ENTRY;
        m.frame.gpr[1] = rcx;
        m.frame.rflags = 0x203 | (u64::from(zf) << 6);
        m.frame.cf = 1;
        m.ram.write(0xc029, &[0xa5; 4]).unwrap();
        let flags = m.frame.rflags;
        m.step(&mut t).unwrap();
        assert_eq!((m.rip, m.frame.rflags, m.frame.cf), (ENTRY + 5, flags, 1));
        m.step(&mut t).unwrap();
        let flags = m.frame.rflags;
        m.step(&mut t).unwrap();
        assert_eq!((m.rip, m.frame.rflags, m.frame.cf), (ENTRY + 13, flags, 0));
        assert_eq!(
            m.ram.read::<4>(0xc029).unwrap(),
            [0xa5, zf.into(), (rcx == 0).into(), 0xa5]
        );
    }
    assert!(m.decoded.hits >= 3);
}

#[test]
fn setcc_and_fs_cmov_memory_all_conditions_and_flag_combinations() {
    let mut t = Translator::for_dispatch();
    for i in 0..16 {
        // R13 + 2*R9 - 8. REX.W must not widen the store.
        let code = [0x4b, 15, 0x90 + i, 0x44, 0x4d, 0xf8];
        let mut m = raw(&code);
        m.frame.gpr[13] = 0xc000;
        m.frame.gpr[9] = 5;
        let regs = m.frame.gpr;
        let mut cmov = raw(&[0x64, 0x4b, 15, 0x40 + i, 0x44, 0x4d, 0xf8]);
        cmov.frame.fs_base = 0xb000;
        cmov.frame.gpr[13] = 0x1000;
        cmov.frame.gpr[9] = 5;
        cmov.ram.write(0xc002, &1234u64.to_le_bytes()).unwrap();
        for bits in 0..32u8 {
            let [o, s, z, p, c] = [16, 8, 4, 2, 1].map(|mask| bits & mask != 0);
            let expected = [
                o,
                !o,
                c,
                !c,
                z,
                !z,
                c || z,
                !c && !z,
                s,
                !s,
                p,
                !p,
                s != o,
                s == o,
                z || s != o,
                !z && s == o,
            ];
            let flags = 0x212
                | (u64::from(o) << 11)
                | (u64::from(s) << 7)
                | (u64::from(z) << 6)
                | (u64::from(p) << 2)
                | u64::from(c);
            m.rip = ENTRY;
            m.frame.rflags = flags;
            m.frame.cf = flags & 1;
            m.ram.write(0xc000, &[0xa5; 10]).unwrap();
            m.step(&mut t).unwrap();
            let mut after = [0xa5; 10];
            after[2] = u8::from(expected[i as usize]);
            cmov.rip = ENTRY;
            cmov.frame.gpr[0] = u64::MAX;
            cmov.frame.rflags = flags;
            cmov.frame.cf = flags & 1;
            cmov.step(&mut t).unwrap();
            let value = if expected[i as usize] { 1234 } else { u64::MAX };
            assert_eq!(cmov.frame.gpr[0], value, "CMOV cc={i} flags={flags:x}");
            assert_eq!(
                (cmov.rip, cmov.frame.rflags, cmov.frame.cf),
                (ENTRY + 7, flags, flags & 1)
            );
            assert_eq!(
                m.ram.read::<10>(0xc000).unwrap(),
                after,
                "cc={i} flags={flags:x}"
            );
            assert_eq!(m.frame.gpr, regs);
            assert_eq!(
                (m.rip, m.frame.rflags, m.frame.cf),
                (ENTRY + 6, flags, flags & 1)
            );
        }
    }
}

#[test]
fn setcc_rip_relative_fault_and_retry_even_for_false() {
    let mut t = Translator::for_dispatch();
    let mut code = vec![15, 0x9b, 5];
    code.extend_from_slice(&((0x4000 - ENTRY - 7) as i32).to_le_bytes());
    let mut m = raw(&code);
    m.frame.rflags = 0x247;
    m.frame.cf = 1;
    m.ram.write(0xb020, &0x4001u64.to_le_bytes()).unwrap();
    m.ram.write(0x3fff, &[0xff; 3]).unwrap();
    assert_eq!(
        crate::scalar::step(&mut m, &mut t),
        Err(Error::PageFault(3))
    );
    assert_eq!(
        (m.rip, m.control.cr2, m.frame.rflags, m.frame.cf),
        (ENTRY, 0x4000, 0x247, 1)
    );
    assert_eq!(m.ram.read::<3>(0x3fff).unwrap(), [0xff; 3]);
    m.ram.write(0xb020, &0x4003u64.to_le_bytes()).unwrap();
    m.control.paging.flush();
    m.step(&mut t).unwrap();
    assert_eq!(m.ram.read::<3>(0x3fff).unwrap(), [0xff, 0, 0xff]);
    assert_eq!((m.rip, m.frame.rflags, m.frame.cf), (ENTRY + 7, 0x247, 1));
    let mut bad = raw(&[0xf0, 15, 0x94, 3]);
    bad.frame.gpr[3] = 0x4000;
    assert_eq!(
        crate::scalar::step(&mut bad, &mut t),
        Err(Error::Unsupported)
    );
    assert_eq!(bad.rip, ENTRY);
}

#[test]
fn kernel_lock_or_updates_one_byte_and_reloads_on_cache_hit() {
    let mut t = Translator::for_dispatch();
    let code = [0xf0, 0x41, 0x80, 0x4d, 0x3d, 0x80];
    assert!(!crate::scalar::jit_safe(&code, ENTRY));
    let mut m = raw(&code);
    for (base, old, expected, flags) in [(0xc000, 0x01, 0x81, 0x286), (0xc010, 0x80, 0x80, 0x282)] {
        m.rip = ENTRY;
        m.frame.gpr[13] = base;
        m.frame.rflags = 0xac7;
        m.frame.cf = 1;
        m.ram.write(base + 0x3c, &[0xee, old, 0xee]).unwrap();
        m.step(&mut t).unwrap();
        assert_eq!(
            m.ram.read::<3>(base + 0x3c).unwrap(),
            [0xee, expected, 0xee]
        );
        assert_eq!(
            (m.rip, m.frame.gpr[13], m.frame.rflags, m.frame.cf),
            (ENTRY + 6, base, flags, 0)
        );
    }
    assert_eq!(m.decoded.hits, 1);
}

#[test]
fn lock_alu_immediates_include_displacement_and_immediate_in_rip() {
    // All relative destinations below resolve to 0xc000.
    let mut t = Translator::for_dispatch();
    for (code, old, new, flags) in [
        (
            &[0xf0, 0x80, 0x05, 0xf8, 0x9f, 0, 0, 1][..],
            0xa5ffu64,
            0xa500u64,
            0x257,
        ),
        (
            &[0xf0, 0x66, 0x81, 0x0d, 0xf6, 0x9f, 0, 0, 0, 0x80],
            0xa50001,
            0xa58001,
            0x282,
        ),
        (
            &[0x66, 0xf0, 0x83, 0x25, 0xf7, 0x9f, 0, 0, 0x80],
            0x1234ffff,
            0x1234ff80,
            0x282,
        ),
        (
            &[0xf0, 0x83, 0x2d, 0xf8, 0x9f, 0, 0, 1],
            0x80000000,
            0x7fffffff,
            0xa16,
        ),
        (
            &[0xf0, 0x48, 0x81, 0x35, 0xf4, 0x9f, 0, 0, 0, 0, 0, 0x80],
            0x55,
            0xffff_ffff_8000_0055,
            0x286,
        ),
        (
            &[0xf0, 0x48, 0x83, 0x05, 0xf7, 0x9f, 0, 0, 0xff],
            1,
            0,
            0x257,
        ),
    ] {
        let mut m = raw(code);
        m.frame.rflags = 0x202;
        m.ram.write(0xc000, &old.to_le_bytes()).unwrap();
        m.step(&mut t).unwrap();
        assert_eq!(m.ram.word(0xc000), Ok(new), "{code:02x?}");
        assert_eq!(
            (m.frame.rflags, m.frame.cf, m.rip),
            (flags, flags & 1, ENTRY + code.len() as u64),
            "{code:02x?}"
        );
    }
}

#[test]
fn alu_memory_checks_write_before_read_and_retries_without_partial_commit() {
    let mut t = Translator::for_dispatch();
    for code in [
        &[0xf0, 0x48, 0x83, 0x0b, 1][..],
        &[0xf0, 0x48, 0x09, 0x0b],
        &[0x48, 0x09, 0x0b],
        &[0x48, 0x83, 0x0b, 1],
    ] {
        for (pte, fault) in [(0u64, 2), (0x4001, 3)] {
            let mut m = raw(code);
            m.frame.gpr[3] = 0x3ffc;
            m.frame.gpr[1] = 1;
            m.frame.rflags = 0x243;
            m.frame.cf = 1;
            m.ram
                .write(0x3ffc, &0x1122_3344_5566_7788u64.to_le_bytes())
                .unwrap();
            m.ram.write(0xb020, &pte.to_le_bytes()).unwrap();
            assert_eq!(
                crate::scalar::step(&mut m, &mut t),
                Err(Error::PageFault(fault))
            );
            assert_eq!(
                (m.rip, m.control.cr2, m.frame.rflags, m.frame.cf),
                (ENTRY, 0x4000, 0x243, 1)
            );
            assert_eq!(m.ram.word(0x3ffc), Ok(0x1122_3344_5566_7788));
            m.ram.write(0xb020, &0x4003u64.to_le_bytes()).unwrap();
            m.control.paging.flush();
            m.step(&mut t).unwrap();
            assert_eq!(m.ram.word(0x3ffc), Ok(0x1122_3344_5566_7789));
            assert_eq!((m.frame.cf, m.frame.rflags), (0, 0x202));
        }
    }
}

#[test]
fn lock_alu_excludes_register_destinations_compares_and_read_only_sources() {
    let mut t = Translator::for_dispatch();
    for body in [
        [0x80, 0xc8, 1],
        [0x83, 0x3b, 1],
        [0x83, 0xd3, 1],
        [0x83, 0xdb, 1],
        [0x13, 3, 0],
        [0x1b, 3, 0],
        [0x39, 3, 0],
        [0x03, 3, 0],
        [0x08, 0xc0, 0],
        [0x85, 3, 0],
    ] {
        let mut m = raw(&[0xf0, body[0], body[1], body[2]]);
        m.frame.gpr[3] = 0xc000;
        m.ram.write(0xc000, &[0x55; 8]).unwrap();
        assert_eq!(crate::scalar::step(&mut m, &mut t), Err(Error::Unsupported));
        assert_eq!(m.rip, ENTRY);
        assert_eq!(m.ram.read::<8>(0xc000).unwrap(), [0x55; 8]);
    }
}

#[cfg(all(target_arch = "x86_64", target_os = "linux", not(miri)))]
#[test]
fn differential_locked_alu_against_native_x86_64() {
    let mut t = Translator::for_dispatch();
    for (prefix, width) in [
        (&[][..], 8),
        (&[0x66][..], 16),
        (&[][..], 32),
        (&[0x48][..], 64),
    ] {
        for op in [0, 8, 0x10, 0x18, 0x20, 0x28, 0x30, 0xc0] {
            for cf in 0..=u64::from(matches!(op, 0x10 | 0x18)) {
                let escape = if op == 0xc0 { &[15][..] } else { &[] };
                let code = [
                    &[0xf0][..],
                    prefix,
                    escape,
                    &[op + u8::from(width != 8), 0x0b],
                ]
                .concat();
                let mut m = raw(&code);
                m.frame.gpr[3] = 0xc000;
                for (old, src) in [
                    (u64::MAX, 1),
                    (0, 1),
                    ((1u64 << (width - 1)) - 1, 1),
                    (0x5a5a_a5a5_ffff_7272, 0x8181),
                ] {
                    m.rip = ENTRY;
                    m.frame.rflags = 0x202 | cf;
                    m.frame.cf = cf;
                    m.frame.gpr[1] = src;
                    m.ram.write(0xc000, &old.to_le_bytes()).unwrap();
                    m.step(&mut t).unwrap();
                    let mut data = old;
                    let expected_source: u64;
                    macro_rules! reference {
                    ($name:literal, $len:literal, $fmt:literal) => {{
                        let flags:u64;
                        // SAFETY: the aligned exclusive u64 contains each narrower operand.
                        // PUSHFQ and POP balance the stack and expose only status bits below.
                        unsafe { core::arch::asm!(
                            "bt {carry},0",
                            concat!("lock ",$name," ",$len," ptr [{dst}], {src:",$fmt,"}"),
                            "pushfq","pop {flags}",
                            carry=in(reg) cf,dst=in(reg) &mut data,src=inout(reg) src => expected_source,flags=lateout(reg) flags
                        ); }
                        flags
                    }};
                    ($name:literal) => {
                        match width {
                            8=>reference!($name,"byte","l"),
                            16=>reference!($name,"word","x"),
                            32=>reference!($name,"dword","e"),
                            _=>reference!($name,"qword","r"),
                        }
                    };
                }
                    let flags = match op {
                        0 => reference!("add"),
                        8 => reference!("or"),
                        0x10 => reference!("adc"),
                        0x18 => reference!("sbb"),
                        0x20 => reference!("and"),
                        0x28 => reference!("sub"),
                        0xc0 => reference!("xadd"),
                        _ => reference!("xor"),
                    };
                    // Logical instructions leave AF undefined.
                    let mask = if matches!(op, 0 | 0x10 | 0x18 | 0x28 | 0xc0) {
                        0x8d5
                    } else {
                        0x8c5
                    };
                    assert_eq!(m.ram.word(0xc000), Ok(data), "{code:02x?}");
                    assert_eq!(m.frame.rflags & mask, flags & mask, "{code:02x?}");
                    assert_eq!(m.frame.cf, flags & 1);
                    assert_eq!(m.frame.gpr[1], expected_source);
                }
            }
        }
    }
}

#[test]
fn kernel_segment_pushes_construct_a_same_ring_iretq_frame() {
    // Exact bytes from 0xffffffff812ec5db, including the high-half return PC.
    let code = [
        0x8c, 0xd0, 0x50, 0x54, 0x48, 0x83, 4, 0x24, 8, 0x9c, 0x8c, 0xc8, 0x50, 0x68, 0xef, 0xc5,
        0x2e, 0x81, 0x48, 0xcf,
    ];
    let mut t = Translator::for_dispatch();
    for ss in [0, 16u16] {
        let mut m = raw(&code);
        m.load_table(0x2800, false).unwrap();
        m.ss = ss;
        m.frame.gpr[0] = u64::MAX;
        m.frame.rflags = 0x203;
        m.frame.cf = 1;
        for _ in 0..8 {
            m.step(&mut t).unwrap();
        }
        let target = 0xffff_ffff_812e_c5ef;
        assert_eq!(
            (m.rip, m.frame.gpr[RSP], m.frame.gpr[0]),
            (ENTRY + 18, RETURN - 40, 8)
        );
        let saved = m.frame.rflags;
        for (i, v) in [target, 8, saved, RETURN, u64::from(ss)]
            .into_iter()
            .enumerate()
        {
            assert_eq!(m.ram.word(RETURN - 40 + 8 * i as u64), Ok(v));
        }
        assert_eq!(m.step(&mut t), Ok(Step::Returned));
        assert_eq!(
            (m.rip, m.frame.gpr[RSP], m.cs, m.ss, m.control.cpl),
            (target, RETURN, 8, ss, 0)
        );
        assert_eq!((m.frame.rflags, m.frame.cf), (saved, saved & 1));
    }
}

#[test]
fn read_segment_selectors_keeps_bases_and_obeys_destination_width() {
    let mut t = Translator::for_dispatch();
    for (s, selector) in [0x10u64, 0x1b, 0x23, 0x33, 0x43, 0x53]
        .into_iter()
        .enumerate()
    {
        for (prefix, dst, keep) in [
            (&[][..], 0, false),
            (&[0x66][..], 0, true),
            (&[0x66, 0x41][..], 8, true),
            (&[0x49][..], 8, false),
            (&[0x66, 0x49][..], 8, false),
        ] {
            let code = [prefix, &[0x8c, 0xc0 + 8 * s as u8]].concat();
            let mut m = raw(&code);
            (m.es, m.cs, m.ss, m.ds, m.fs, m.gs) = (0x10, 0x1b, 0x23, 0x33, 0x43, 0x53);
            m.control.cpl = 3;
            m.frame.fs_base = 0x6789;
            m.frame.gs_base = 0x4567;
            m.frame.rflags = 0xad7;
            m.frame.cf = 1;
            m.frame.gpr[dst] = u64::MAX;
            m.step(&mut t).unwrap();
            let expected = if keep {
                0xffff_ffff_ffff_0000 | selector
            } else {
                selector
            };
            assert_eq!(
                (m.frame.gpr[dst], m.rip),
                (expected, ENTRY + code.len() as u64)
            );
            assert_eq!(
                (m.frame.rflags, m.frame.cf, m.frame.fs_base, m.frame.gs_base),
                (0xad7, 1, 0x6789, 0x4567)
            );
        }
    }
}

#[test]
fn segment_store_writes_only_a_word_and_restarts_after_write_fault() {
    let mut m = raw(&[0x4b, 0x8c, 0x54, 0x65, 0xff]);
    m.frame.gpr[13] = 0x3ff0;
    m.frame.gpr[12] = 8;
    m.frame.rflags = 0x243;
    m.frame.cf = 1;
    m.ram.write(0x3ffe, &[0xee; 4]).unwrap();
    m.ram.write(0xb020, &0x4001u64.to_le_bytes()).unwrap();
    let bytes = instruction(&mut m).unwrap();
    assert_eq!(system(&mut m, &bytes), Err(Error::PageFault(3)));
    assert_eq!(
        (m.rip, m.frame.rflags, m.frame.cf, m.control.cr2),
        (ENTRY, 0x243, 1, 0x4000)
    );
    assert_eq!(m.ram.read::<4>(0x3ffe).unwrap(), [0xee; 4]);
    m.ram.write(0xb020, &0x4003u64.to_le_bytes()).unwrap();
    m.control.paging.flush();
    m.step(&mut Translator::for_dispatch()).unwrap();
    assert_eq!(m.ram.read::<4>(0x3ffe).unwrap(), [0xee, 16, 0, 0xee]);
    assert_eq!(m.rip, ENTRY + 5);
}

#[test]
fn mov_from_segment_fetches_exactly_the_required_bytes() {
    let mut m = raw(&[]);
    m.rip = 0x3ffe;
    m.control.paging.set_nxe(true);
    m.ram.write(m.rip, &[0x8c, 0xd0]).unwrap();
    m.ram.write(0xb020, &0u64.to_le_bytes()).unwrap();
    m.step(&mut Translator::for_dispatch()).unwrap();
    assert_eq!((m.rip, m.frame.gpr[0]), (0x4000, 16));
    m.rip = 0x3ffe;
    m.ram.write(m.rip, &[0x8c, 0x15]).unwrap();
    assert_eq!(instruction(&mut m), Err(Error::PageFault(16)));
    assert_eq!((m.rip, m.control.cr2), (0x3ffe, 0x4000));
}

#[test]
fn replaced_kernel_call_refetches_prefixes_and_last_modrm_byte() {
    let mut t = Translator::for_dispatch();
    let mut m = raw(&[0xe8, 0x96, 0x98, 0, 0]);
    // The register XOR also runs through the real JIT in the tablet suite.
    m.interpret_only = !cfg!(target_arch = "aarch64");
    m.step(&mut t).unwrap();
    assert_eq!(
        (m.rip, m.frame.gpr[RSP], m.ram.word(RETURN - 8)),
        (ENTRY + 5 + 0x9896, RETURN - 8, Ok(ENTRY + 5))
    );
    m.frame.gpr[RSP] = RETURN;
    m.frame.gpr[1] = 0x55;
    for (mr, value, flags) in [(0xc0, 0, 0x246), (0xc0, 0, 0x246), (0xc8, 0xaa, 0x206)] {
        m.rip = ENTRY;
        m.frame.gpr[0] = 0xffff_ffff_0000_00ff;
        m.frame.rflags = 0xac3;
        m.frame.cf = 1;
        let xor = [0x2e, 0x2e, 0x2e, 0x31, mr];
        m.store(ENTRY, &xor, 0).unwrap();
        let step = m.step(&mut t).unwrap();
        if cfg!(target_arch = "aarch64") {
            assert_eq!(step, Step::Translated);
        }
        assert_eq!(
            (m.rip, m.frame.gpr[RSP], m.frame.gpr[0]),
            (ENTRY + 5, RETURN, value)
        );
        assert_eq!((m.frame.rflags & 0xac7, m.frame.cf), (flags, 0));
    }
    assert_eq!(m.decoded.hits, 1);
    if cfg!(target_arch = "aarch64") {
        assert_eq!((m.cache.hits, m.cache.changes), (1, 1));
    }
    m.rip = ENTRY;
    m.store(ENTRY, &[0xe8, 0x96, 0x98, 0, 0], 0).unwrap();
    m.step(&mut t).unwrap();
    assert_eq!((m.rip, m.frame.gpr[RSP]), (ENTRY + 5 + 0x9896, RETURN - 8));
}

#[test]
fn cs_padded_xor_observes_length_and_page_limits() {
    let mut t = Translator::for_dispatch();
    let mut m = raw(&[]);
    let mut code = [0x2e; 15];
    code[13..].copy_from_slice(&[0x31, 0xc0]);
    m.ram.write(0xb020, &0u64.to_le_bytes()).unwrap();
    m.rip = 0x3ff1;
    m.ram.write(m.rip, &code).unwrap();
    m.frame.gpr[0] = 42;
    m.step(&mut t).unwrap();
    assert_eq!((m.rip, m.frame.gpr[0]), (0x4000, 0));
    m.rip = 0x3ff2;
    m.ram.write(m.rip, &code[..14]).unwrap();
    m.frame.gpr[0] = 42;
    assert_eq!(
        crate::scalar::step(&mut m, &mut t),
        Err(Error::PageFault(0))
    );
    assert_eq!((m.rip, m.frame.gpr[0], m.control.cr2), (0x3ff2, 42, 0x4000));
    for bad in [
        &[0x2e; 16][..],
        &[0x2e, 0x31, 0x03],
        &[0x2e, 0xf0, 0x31, 0xc0],
        &[0x2e, 0x65, 0x31, 0xc0],
    ] {
        let mut m = raw(bad);
        assert_eq!(crate::scalar::step(&mut m, &mut t), Err(Error::Unsupported));
        assert_eq!(m.rip, ENTRY);
    }
}

#[test]
fn kernel_early_pci_word_query_selects_each_lane_on_the_empty_bus() {
    // The verified kernel from 0xffffffff8213bfb4 through IN AX,DX.
    let code = [
        0xba, 0xf8, 0x0c, 0, 0, 0x09, 0xf7, 0x89, 0xf8, 0x0d, 0, 0, 0, 0x80, 0xef, 0x83, 0xe1, 2,
        0x8d, 0x91, 0xfc, 0x0c, 0, 0, 0x66, 0xed,
    ];
    let mut t = Translator::for_dispatch();
    for offset in [0, 2] {
        let mut m = raw(&code);
        m.frame.gpr[7] = 0x30000 | offset;
        m.frame.gpr[6] = 0x1000;
        m.frame.gpr[1] = offset;
        for _ in 0..4 {
            m.step(&mut t).unwrap();
        }
        assert_eq!(
            (m.rip, m.frame.gpr[2], m.frame.gpr[0]),
            (ENTRY + 14, 0xcf8, 0x8003_1000 | offset)
        );
        let before = m.frame.rflags;
        m.step(&mut t).unwrap();
        assert_eq!(m.frame.rflags, before);
        for _ in 0..2 {
            m.step(&mut t).unwrap();
        }
        let before = m.frame.rflags;
        m.step(&mut t).unwrap();
        assert_eq!(
            (m.rip, m.frame.gpr[2], m.frame.gpr[0]),
            (ENTRY + 26, 0xcfc + offset, 0x8003_ffff)
        );
        assert_eq!(m.frame.rflags, before);
        m.frame.gpr[2] = 0xcf8;
        system(&mut m, &[0xed]).unwrap();
        assert_eq!(m.frame.gpr[0], 0x8003_1000);
        assert!(m.serial.tx.is_empty());
    }
}

#[test]
fn dx_port_permissions_precede_dispatch_and_input_obeys_width() {
    let mut m = raw(&[]);
    m.frame.gpr[2] = 0xabcd_0cf8;
    m.frame.gpr[0] = 0xabcd_8001_0204;
    m.control.cpl = 3;
    for code in [&[0xef][..], &[0x66, 0xed], &[0xed], &[0xe7, 0x80]] {
        assert_eq!(system(&mut m, code), Err(Error::Privilege));
        assert_eq!((m.rip, m.frame.gpr[0]), (ENTRY, 0xabcd_8001_0204));
    }
    m.frame.rflags = 0x3243;
    m.frame.cf = 1;
    system(&mut m, &[0xed]).unwrap();
    assert_eq!(m.frame.gpr[0], 0);
    m.frame.gpr[0] = 0xabcd_8001_0204;
    system(&mut m, &[0xef]).unwrap();
    m.frame.gpr[2] = 0xcfc;
    for (code, expected) in [
        (&[0xec][..], 0xabcd_8001_02ff),
        (&[0x66, 0xed], 0xabcd_8001_ffff),
        (&[0xed], 0xffff_ffff),
    ] {
        m.frame.gpr[0] = 0xabcd_8001_0204;
        system(&mut m, code).unwrap();
        assert_eq!(
            (m.frame.gpr[0], m.frame.rflags, m.frame.cf),
            (expected, 0x3243, 1)
        );
    }
    m.frame.gpr[2] = 0x3f8;
    let pc = m.rip;
    assert_eq!(system(&mut m, &[0xef]), Err(Error::Port(0x3f8)));
    assert_eq!(system(&mut m, &[0xe5, 0x91]), Err(Error::Port(0x91)));
    assert!(m.serial.tx.is_empty());
    assert_eq!(m.rip, pc);
}

#[test]
fn immediate_io_fetch_checks_the_port_byte_but_dx_stops_at_the_opcode() {
    let mut m = raw(&[]);
    m.ram.write(0xb020, &0u64.to_le_bytes()).unwrap();
    m.rip = 0x3ffe;
    m.ram.write(m.rip, &[0x66, 0xe5]).unwrap();
    assert_eq!(instruction(&mut m), Err(Error::PageFault(0)));
    assert_eq!(m.control.cr2, 0x4000);
    m.ram.write(m.rip, &[0x66, 0xed]).unwrap();
    assert_eq!(&instruction(&mut m).unwrap()[..2], &[0x66, 0xed]);
}

// XOR leaves AF undefined on x86. The Prisma IR omits the AF producer and
// the ARM64 backend preserves this bit. PUSHFQ makes that choice observable.
#[test]
fn stack_sub_xor_and_pushfq_agree_on_auxiliary_carry() {
    let code = [0x48, 0x81, 0xec, 0x88, 0, 0, 0, 0x31, 0xc0, 0x9c, 0x58];
    for scalar in [true, false] {
        if !scalar && !cfg!(target_arch = "aarch64") {
            continue;
        }
        for (initial, expected) in [(0xc100, 0x256), (0xc108, 0x246)] {
            let mut m = raw(&code);
            m.interpret_only = scalar;
            let mut t = Translator::for_dispatch();
            m.frame.gpr[RSP] = initial;
            m.frame.rflags = 0x203;
            m.frame.cf = 1;
            m.step(&mut t).unwrap();
            assert_eq!(m.frame.rflags & 16, expected & 16);
            let step = m.step(&mut t).unwrap();
            assert_eq!(
                step,
                if scalar {
                    Step::System
                } else {
                    Step::Translated
                }
            );
            assert_eq!((m.frame.rflags, m.frame.cf), (expected, 0));
            m.step(&mut t).unwrap();
            m.step(&mut t).unwrap();
            assert_eq!(
                (m.frame.gpr[0], m.frame.gpr[RSP], m.rip),
                (expected, initial - 0x88, ENTRY + 11)
            );
        }
    }
}

#[test]
fn logical_memory_update_preserves_unspecified_af_and_refreshes_parity() {
    let mut t = Translator::for_dispatch();
    for (op, old, rhs, new) in [(1, 0, 3, 3), (4, 0xff, 1, 1), (6, 3, 3, 0)] {
        let mut m = raw(&[0xf0, 0x80, (op << 3) | 3, rhs]);
        m.frame.gpr[3] = 0xc000;
        for af in [0, 16] {
            m.rip = ENTRY;
            m.frame.rflags = 0xac3 | af;
            m.frame.cf = 1;
            m.ram.write(0xc000, &[old]).unwrap();
            m.step(&mut t).unwrap();
            let flags = match new {
                0 => 0x246,
                1 => 0x202,
                _ => 0x206,
            };
            assert_eq!((m.frame.rflags, m.frame.cf), (flags | af, 0));
            assert_eq!(m.ram.read::<1>(0xc000).unwrap(), [new]);
        }
    }
}

#[test]
fn kernel_xchg_swaps_both_halves_of_ax_without_touching_flags_or_rsp() {
    let mut m = raw(&[0x86, 0xe0, 0xf3, 0xa5]);
    let mut t = Translator::for_dispatch();
    m.interpret_only = false;
    m.frame.gpr[0] = 0xfedc_ba98_7654_3210;
    m.frame.gpr[RSP] = 0xcc00;
    m.frame.rflags = 0xad7;
    m.frame.cf = 1;
    assert!(!crate::scalar::jit_safe(&[0x86, 0xe0], ENTRY));
    for ax in [0x1032, 0x3210] {
        m.rip = ENTRY;
        assert_eq!(m.step(&mut t), Ok(Step::System));
        assert_eq!(m.frame.gpr[0], 0xfedc_ba98_7654_0000 | ax);
        assert_eq!(
            (m.rip, m.frame.gpr[RSP], m.frame.rflags, m.frame.cf),
            (ENTRY + 2, 0xcc00, 0xad7, 1)
        );
    }
}

#[test]
fn xchg_rex_selects_spl_and_register_widths_match_on_arm() {
    let mut t = Translator::for_dispatch();
    for (code, other, mask, zero_extend) in [
        (&[0x40, 0x86, 0xe0][..], RSP, 0xff, false),
        (&[0x44, 0x86, 0xe0][..], 12, 0xff, false),
        (&[0x66, 0x87, 0xd8][..], 3, 0xffff, false),
        (&[0x87, 0xd8][..], 3, 0xffff_ffff, true),
        (&[0x4c, 0x87, 0xd8][..], 11, u64::MAX, false),
        (&[0x91][..], 1, 0xffff_ffff, true),
        (&[0x66, 0x97][..], 7, 0xffff, false),
        (&[0x49, 0x93][..], 11, u64::MAX, false),
    ] {
        for scalar in [true, false] {
            if !scalar && !cfg!(target_arch = "aarch64") {
                continue;
            }
            let mut m = raw(code);
            m.interpret_only = scalar;
            let a = 0xfedc_ba98_7654_3210u64;
            let b = 0x0123_4567_89ab_cdefu64;
            m.frame.gpr[0] = a;
            m.frame.gpr[other] = b;
            m.frame.rflags = 0x257;
            m.frame.cf = 1;
            let keep = if zero_extend { 0 } else { !mask };
            assert_eq!(
                m.step(&mut t).unwrap(),
                if scalar {
                    Step::System
                } else {
                    Step::Translated
                }
            );
            assert_eq!(
                (m.frame.gpr[0], m.frame.gpr[other]),
                ((a & keep) | (b & mask), (b & keep) | (a & mask))
            );
            assert_eq!(
                (m.rip, m.frame.rflags, m.frame.cf),
                (ENTRY + code.len() as u64, 0x257, 1)
            );
        }
    }
}

#[test]
fn xchg_memory_faults_as_write_before_changing_either_operand() {
    let mut t = Translator::for_dispatch();
    for code in [&[0x48, 0x87, 0x03][..], &[0xf0, 0x48, 0x87, 0x03][..]] {
        for (pte, error) in [(0u64, 2), (0x4001, 3)] {
            let mut m = raw(code);
            m.frame.gpr[3] = 0x3ffc;
            m.frame.gpr[0] = u64::MAX;
            m.frame.rflags = 0x247;
            m.frame.cf = 1;
            m.ram.write(0x3ffc, &42u64.to_le_bytes()).unwrap();
            m.ram.write(0xb020, &pte.to_le_bytes()).unwrap();
            assert!(!crate::scalar::jit_safe(code, ENTRY));
            assert_eq!(
                crate::scalar::step(&mut m, &mut t),
                Err(Error::PageFault(error))
            );
            assert_eq!(
                (m.control.cr2, m.rip, m.frame.gpr[0], m.ram.word(0x3ffc)),
                (0x4000, ENTRY, u64::MAX, Ok(42))
            );
            m.ram.write(0xb020, &0x4003u64.to_le_bytes()).unwrap();
            m.control.paging.flush();
            m.step(&mut t).unwrap();
            assert_eq!((m.frame.gpr[0], m.ram.word(0x3ffc)), (42, Ok(u64::MAX)));
            assert_eq!(
                (m.rip, m.frame.rflags, m.frame.cf),
                (ENTRY + code.len() as u64, 0x247, 1)
            );
        }
    }
}

#[test]
fn xchg_rip_relative_uses_end_of_instruction_and_live_gs() {
    let mut t = Translator::for_dispatch();
    let mut m = raw(&[0x65, 0x86, 0x25, 0xf9, 0xff, 0xff, 0xff]);
    m.frame.gpr[0] = 0x1234;
    for (offset, old, new) in [(0x5000, 0xaa, 0x12), (0x6000, 0xbb, 0xaa)] {
        m.frame.gs_base = offset;
        m.rip = ENTRY;
        m.ram.write(ENTRY + offset, &[old]).unwrap();
        m.step(&mut t).unwrap();
        assert_eq!(m.frame.gpr[0], (u64::from(old) << 8) | 0x34);
        assert_eq!(m.ram.read::<1>(ENTRY + offset), Ok([new]));
        assert_eq!(m.rip, ENTRY + 7);
    }
    let mut m = raw(&[0xf0, 0x86, 0xe0]);
    assert_eq!(crate::scalar::step(&mut m, &mut t), Err(Error::Unsupported));
    assert_eq!(m.rip, ENTRY);
}

#[test]
fn kernel_mul_rdx_consumes_the_old_high_register_and_publishes_both_halves() {
    let code = [0x48, 0xf7, 0xe2, 0x48, 0x89, 0xd6];
    let mut t = Translator::for_dispatch();
    let mut m = raw(&code);
    assert!(!crate::scalar::jit_safe(&code[..3], ENTRY));
    for (a, d, low, high, overflow) in [
        (u64::MAX, 2, u64::MAX - 1, 1, true),
        (u64::MAX, u64::MAX, 1, u64::MAX - 1, true),
        (1, 0x8000_0000_0000_0000, 0x8000_0000_0000_0000, 0, false),
        (0, 7, 0, 0, false),
    ] {
        m.rip = ENTRY;
        m.frame.gpr[0] = a;
        m.frame.gpr[2] = d;
        m.frame.rflags = if overflow { 0x2d6 } else { 0xad7 };
        m.frame.cf = u64::from(!overflow);
        m.step(&mut t).unwrap();
        m.step(&mut t).unwrap();
        assert_eq!(
            (m.frame.gpr[0], m.frame.gpr[2], m.frame.gpr[6]),
            (low, high, high)
        );
        assert_eq!(
            (m.frame.rflags, m.frame.cf, m.rip),
            (
                if overflow { 0xad7 } else { 0x2d6 },
                u64::from(overflow),
                ENTRY + 6
            )
        );
    }
}

#[test]
fn pair_multiply_byte_aliases_and_signed_high_half() {
    let mut t = Translator::for_dispatch();
    for (code, acc, rhs, low, high, overflow) in [
        (
            &[0xf6, 0xe4][..],
            0xabcd_ef00_0000_ff80,
            2,
            0xabcd_ef00_0000_7f80,
            2,
            true,
        ),
        (
            &[0xf6, 0xec][..],
            0xabcd_ef00_0000_ff7f,
            2,
            0xabcd_ef00_0000_ff81,
            2,
            false,
        ),
        (
            &[0x66, 0xf7, 0xea][..],
            0x1111_8000,
            0x2222_ffff,
            0x1111_8000,
            0x2222_0000,
            true,
        ),
        (
            &[0xf7, 0xea][..],
            u64::MAX,
            2,
            0xffff_fffe,
            0xffff_ffff,
            false,
        ),
        (
            &[0x48, 0xf7, 0xea][..],
            u64::MAX,
            2,
            u64::MAX - 1,
            u64::MAX,
            false,
        ),
        (&[0x48, 0xf7, 0xea][..], 1 << 63, u64::MAX, 1 << 63, 0, true),
    ] {
        let mut m = raw(code);
        m.frame.gpr[0] = acc;
        m.frame.gpr[2] = rhs;
        m.step(&mut t).unwrap();
        assert_eq!((m.frame.gpr[0], m.frame.gpr[2]), (low, high));
        assert_eq!(
            (m.frame.rflags & 0x801, m.frame.cf),
            (if overflow { 0x801 } else { 0 }, u64::from(overflow))
        );
    }
}

#[test]
fn mul_read_fault_preserves_registers_and_flags_before_retry() {
    let mut t = Translator::for_dispatch();
    let mut m = raw(&[0x65, 0x48, 0xf7, 0x25, 0xf8, 0xff, 0xff, 0xff]);
    m.frame.gs_base = 0x3ffc - ENTRY;
    m.frame.gpr[0] = u64::MAX;
    m.frame.gpr[2] = 42;
    m.frame.rflags = 0x246;
    m.frame.cf = 0;
    m.ram.write(0x3ffc, &2u64.to_le_bytes()).unwrap();
    m.ram.write(0xb020, &0u64.to_le_bytes()).unwrap();
    assert_eq!(
        crate::scalar::step(&mut m, &mut t),
        Err(Error::PageFault(0))
    );
    assert_eq!(
        (
            m.rip,
            m.control.cr2,
            m.frame.gpr[0],
            m.frame.gpr[2],
            m.frame.rflags,
            m.frame.cf
        ),
        (ENTRY, 0x4000, u64::MAX, 42, 0x246, 0)
    );
    m.ram.write(0xb020, &0x4001u64.to_le_bytes()).unwrap();
    m.control.paging.flush();
    m.step(&mut t).unwrap();
    assert_eq!(
        (
            m.rip,
            m.frame.gpr[0],
            m.frame.gpr[2],
            m.frame.rflags,
            m.frame.cf
        ),
        (ENTRY + 8, u64::MAX - 1, 1, 0xa47, 1)
    );
}

#[cfg(all(target_arch = "x86_64", target_os = "linux", not(miri)))]
#[test]
fn differential_pair_products_against_native_x86_64() {
    let mut t = Translator::for_dispatch();
    for (prefix, width) in [
        (&[][..], 8),
        (&[0x66][..], 16),
        (&[][..], 32),
        (&[0x48][..], 64),
    ] {
        for signed in [false, true] {
            let code = [
                prefix,
                &[
                    if width == 8 { 0xf6 } else { 0xf7 },
                    if signed { 0xea } else { 0xe2 },
                ],
            ]
            .concat();
            let mut m = raw(&code);
            for (a, b) in [
                (0, 2),
                (1, u64::MAX),
                (u64::MAX, 2),
                (1u64 << (width - 1), u64::MAX),
                (0xe14d_9bc3_89ab_1562, 0xb37a_1067_77ab_ac91),
                (u64::MAX, u64::MAX),
            ] {
                m.rip = ENTRY;
                m.frame.gpr[0] = a;
                m.frame.gpr[2] = b;
                m.step(&mut t).unwrap();
                let (low, high, flags): (u64, u64, u64);
                macro_rules! reference {
                    ($op:literal) => {{
                        // SAFETY: only explicit register operands and arithmetic flags
                        // change. PUSHFQ and POP balance the stack.
                        unsafe {core::arch::asm!($op,"pushfq","pop {status}",
                            inout("rax") a=>low,inout("rdx") b=>high,status=lateout(reg) flags);}
                    }};
                }
                match (width, signed) {
                    (8, false) => reference!("mul dl"),
                    (8, true) => reference!("imul dl"),
                    (16, false) => reference!("mul dx"),
                    (16, true) => reference!("imul dx"),
                    (32, false) => reference!("mul edx"),
                    (32, true) => reference!("imul edx"),
                    (64, false) => reference!("mul rdx"),
                    (64, true) => reference!("imul rdx"),
                    _ => unreachable!(),
                }
                assert_eq!(
                    (
                        m.frame.gpr[0],
                        m.frame.gpr[2],
                        m.frame.rflags & 0x801,
                        m.frame.cf
                    ),
                    (low, high, flags & 0x801, flags & 1),
                    "{code:x?} {a:x} {b:x}"
                );
            }
        }
    }
}

#[test]
fn kernel_gs_immediate_byte_store_tracks_base_and_refetches_the_immediate() {
    let code = [0x65, 0xc6, 0x05, 0x68, 0x0d, 0xc0, 0x02, 1];
    let mut m = raw(&code);
    let mut t = Translator::for_dispatch();
    assert!(!crate::scalar::jit_safe(&code, ENTRY));
    m.frame.rflags = 0x257;
    m.frame.cf = 1;
    for (addr, byte) in [(0xc000u64, 1), (0xd000, 1), (0xd000, 0xe3)] {
        m.rip = ENTRY;
        m.frame.gs_base = addr.wrapping_sub(ENTRY + 8 + 0x02c0_0d68);
        m.ram.write(ENTRY + 7, &[byte]).unwrap();
        m.ram.write(addr - 1, &[0x5a; 3]).unwrap();
        assert_eq!(m.step(&mut t), Ok(Step::System));
        assert_eq!(m.ram.read::<3>(addr - 1), Ok([0x5a, byte, 0x5a]));
        assert_eq!((m.rip, m.frame.rflags, m.frame.cf), (ENTRY + 8, 0x257, 1));
    }
    assert_eq!(m.ram.read::<1>(0xc000), Ok([1]));
}

#[test]
fn fs_immediate_store_checks_the_second_page_before_commit() {
    let mut t = Translator::for_dispatch();
    for (code, width, expected) in [
        (&[0x64, 0x66, 0xc7, 3, 0x23, 0x81][..], 2, 0x8123u64),
        (&[0x64, 0xc7, 3, 1, 2, 3, 0x80][..], 4, 0x8003_0201),
        (
            &[0x64, 0x48, 0xc7, 3, 1, 2, 3, 0x80][..],
            8,
            0xffff_ffff_8003_0201,
        ),
    ] {
        let mut m = raw(code);
        m.frame.fs_base = 0x3000;
        m.frame.gpr[3] = 0xfff;
        m.ram.write(0x3fff, &[0xaa; 8]).unwrap();
        m.ram.write(0xb020, &0x4001u64.to_le_bytes()).unwrap();
        assert_eq!(
            crate::scalar::step(&mut m, &mut t),
            Err(Error::PageFault(3))
        );
        assert_eq!(
            (m.rip, m.control.cr2, m.ram.read::<8>(0x3fff)),
            (ENTRY, 0x4000, Ok([0xaa; 8]))
        );
        m.ram.write(0xb020, &0x4003u64.to_le_bytes()).unwrap();
        m.control.paging.flush();
        m.step(&mut t).unwrap();
        let mut bytes = [0xaa; 8];
        bytes[..width].copy_from_slice(&expected.to_le_bytes()[..width]);
        assert_eq!(m.ram.read::<8>(0x3fff), Ok(bytes));
        assert_eq!(m.rip, ENTRY + code.len() as u64);
    }
}

#[test]
fn kernel_stack_divisor_is_read_again_after_rsp_changes() {
    let code = [0x48, 0xf7, 0x74, 0x24, 0x10, 0x49, 0x29, 0xd4];
    let mut t = Translator::for_dispatch();
    let mut m = raw(&code);
    assert!(!crate::scalar::jit_safe(&code[..5], ENTRY));
    for (stack, denom, q, r) in [(0xc000, 3u64, 33, 1), (0xd000, 12, 8, 4)] {
        m.rip = ENTRY;
        m.frame.gpr[RSP] = stack;
        m.frame.gpr[0] = 100;
        m.frame.gpr[2] = 0;
        m.frame.gpr[12] = 100;
        m.ram.write(stack + 16, &denom.to_le_bytes()).unwrap();
        assert_eq!(m.step(&mut t), Ok(Step::System));
        assert_eq!(
            (m.rip, m.frame.gpr[0], m.frame.gpr[2], m.frame.gpr[RSP]),
            (ENTRY + 5, q, r, stack)
        );
        m.step(&mut t).unwrap();
        assert_eq!(m.frame.gpr[12], 100 - r);
    }
}

#[test]
fn stack_division_fetches_the_last_displacement_but_not_the_next_page() {
    let code = [0x48, 0xf7, 0x74, 0x24, 0x10];
    let mut m = raw(&[]);
    m.ram.write(0x2ffc, &code).unwrap();
    m.ram.write(0xb018, &[0; 8]).unwrap();
    m.control.paging.flush();
    m.rip = 0x2ffc;
    assert_eq!(instruction(&mut m), Err(Error::PageFault(0)));
    assert_eq!((m.rip, m.control.cr2), (0x2ffc, 0x3000));
    m.ram.write(0x2ffb, &code).unwrap();
    m.rip = 0x2ffb;
    assert_eq!(&instruction(&mut m).unwrap()[..5], &code);
}

#[test]
fn divisor_read_fault_precedes_divide_error_and_retry_is_precise() {
    let code = [0x48, 0xf7, 0x74, 0x24, 0x10];
    let mut m = raw(&code);
    m.frame.gpr[RSP] = 0x3fec;
    m.frame.gpr[0] = 0;
    m.frame.gpr[2] = 1;
    m.frame.rflags = 0xad7;
    m.frame.cf = 1;
    let before = m.frame.gpr;
    m.ram.write(0x3ffc, &[0; 8]).unwrap();
    m.ram.write(0xb020, &[0; 8]).unwrap();
    m.control.paging.flush();
    assert_eq!(system(&mut m, &code), Err(Error::PageFault(0)));
    assert_eq!(m.control.cr2, 0x4000);
    assert_eq!(
        (m.rip, m.frame.gpr, m.frame.rflags, m.frame.cf),
        (ENTRY, before, 0xad7, 1)
    );
    m.ram.write(0xb020, &0x4001u64.to_le_bytes()).unwrap();
    m.control.paging.flush();
    for divisor in [0u64, 1] {
        m.ram.write(0x3ffc, &divisor.to_le_bytes()).unwrap();
        assert_eq!(system(&mut m, &code), Err(Error::Divide));
        assert_eq!(
            (m.rip, m.frame.gpr, m.frame.rflags, m.frame.cf),
            (ENTRY, before, 0xad7, 1)
        );
    }
    m.ram.write(0x3ffc, &3u64.to_le_bytes()).unwrap();
    system(&mut m, &code).unwrap();
    assert_eq!(
        (m.rip, m.frame.gpr[0], m.frame.gpr[2]),
        (ENTRY + 5, u64::MAX / 3, 1)
    );
}

#[test]
fn narrow_division_merges_results_and_rejects_quotient_overflow() {
    let mut t = Translator::for_dispatch();
    for (code, low, high, d, q, r) in [
        (
            &[0xf6, 0xf1][..],
            0xaaaa_0101,
            0xbbbb_0001,
            2,
            0xaaaa_0180,
            0xbbbb_0001,
        ),
        (
            &[0xf6, 0xfc][..],
            0xaaaa_ffff,
            0xbbbb_0001,
            0,
            0xaaaa_0001,
            0xbbbb_0001,
        ),
        (
            &[0x40, 0xf6, 0xf4][..],
            0xaaaa_0011,
            0xbbbb_0001,
            4,
            0xaaaa_0104,
            0xbbbb_0001,
        ),
        (
            &[0x66, 0xf7, 0xf9][..],
            0xaaaa_fff5,
            0xbbbb_ffff,
            3,
            0xaaaa_fffd,
            0xbbbb_fffe,
        ),
        (
            &[0x66, 0xf7, 0xf1][..],
            0xaaaa_0000,
            0xbbbb_0001,
            3,
            0xaaaa_5555,
            0xbbbb_0001,
        ),
        (
            &[0xf7, 0xf1][..],
            0xaaaa_0000_0007,
            0xbbbb_0000_0000,
            3,
            2,
            1,
        ),
    ] {
        let mut m = raw(code);
        m.frame.gpr[0] = low;
        m.frame.gpr[2] = high;
        m.frame.gpr[1] = d;
        m.frame.gpr[RSP] = 0xcc00 | d;
        m.step(&mut t).unwrap();
        assert_eq!(
            (m.rip, m.frame.gpr[0], m.frame.gpr[2]),
            (ENTRY + code.len() as u64, q, r),
            "{code:x?}"
        );
    }
    for (code, a, d) in [
        (&[0xf6, 0xf1][..], 256, 0),
        (&[0xf6, 0xf9][..], 128, 0),
        (&[0x66, 0xf7, 0xf9][..], 32768, 0),
        (&[0x66, 0xf7, 0xf1][..], 0, 1),
    ] {
        let mut m = raw(code);
        m.frame.gpr[0] = a;
        m.frame.gpr[2] = d;
        m.frame.gpr[1] = 1;
        let before = m.frame.gpr;
        assert_eq!(system(&mut m, code), Err(Error::Divide));
        assert_eq!((m.rip, m.frame.gpr), (ENTRY, before));
    }
}

#[test]
fn indexed_idiv_uses_segment_base_and_signed_displacement() {
    let mut t = Translator::for_dispatch();
    for (code, base) in [
        (&[0x65, 0x4b, 0xf7, 0x7c, 0xa5, 0xfc][..], 0x9000),
        (&[0x64, 0x66, 0x4b, 0xf7, 0x7c, 0xa5, 0xfc][..], 0xa000),
    ] {
        let mut m = raw(code);
        m.frame.fs_base = 0xa000;
        m.frame.gs_base = 0x9000;
        m.frame.gpr[12] = 5;
        m.frame.gpr[13] = 0x3000;
        m.frame.gpr[0] = (-17i64) as u64;
        m.frame.gpr[2] = u64::MAX;
        m.ram.write(base + 0x3010, &5u64.to_le_bytes()).unwrap();
        m.step(&mut t).unwrap();
        assert_eq!(
            (m.rip, m.frame.gpr[0], m.frame.gpr[2]),
            (ENTRY + code.len() as u64, (-3i64) as u64, (-2i64) as u64)
        );
    }
}

#[test]
fn kernel_adc_consumes_the_preceding_cmp_and_writes_only_the_stack_dword() {
    let code = [
        0x41, 0x39, 0xc0, 0x83, 0x54, 0x24, 0x48, 0, 0x8b, 0x44, 0x24, 0x48,
    ];
    let mut m = raw(&code);
    let mut t = Translator::for_dispatch();
    m.frame.gpr[RSP] = 0xc000;
    assert!(!crate::scalar::jit_safe(&code[3..8], ENTRY + 3));
    for (r8, old, result, flags) in [
        (1, 0xffff_ffffu32, 0u32, 0x55),
        (2, 0xffff_ffff, u32::MAX, 0x84),
        (1, 0x7fff_ffff, 0x8000_0000, 0x894),
    ] {
        m.rip = ENTRY;
        m.frame.gpr[0] = 2;
        m.frame.gpr[8] = r8;
        m.ram
            .write(
                0xc048,
                &(0x1234_5678_0000_0000u64 | u64::from(old)).to_le_bytes(),
            )
            .unwrap();
        m.step(&mut t).unwrap();
        assert_eq!(m.frame.cf, u64::from(r8 < 2));
        m.step(&mut t).unwrap();
        assert_eq!(
            (m.rip, m.frame.rflags & 0x8d5, m.frame.cf),
            (ENTRY + 8, flags, flags & 1)
        );
        assert_eq!(
            m.ram.word(0xc048),
            Ok(0x1234_5678_0000_0000 | u64::from(result))
        );
        m.step(&mut t).unwrap();
        assert_eq!(m.frame.gpr[0], u64::from(result));
    }
}

#[test]
fn carry_memory_write_fault_retries_without_consuming_input_cf() {
    let mut t = Translator::for_dispatch();
    for code in [
        &[0x83, 0x13, 0][..],
        &[0xf0, 0x83, 0x13, 0],
        &[0x83, 0x1b, 0],
        &[0xf0, 0x83, 0x1b, 0],
    ] {
        let mut m = raw(code);
        m.frame.gpr[3] = 0x3ffe;
        m.frame.rflags = 0xad7;
        m.frame.cf = 1;
        m.ram.write(0x3ffe, &[0; 4]).unwrap();
        m.ram.write(0xb020, &0x4001u64.to_le_bytes()).unwrap();
        m.control.paging.flush();
        assert_eq!(
            crate::scalar::step(&mut m, &mut t),
            Err(Error::PageFault(3))
        );
        assert_eq!(
            (m.rip, m.control.cr2, m.frame.rflags, m.frame.cf),
            (ENTRY, 0x4000, 0xad7, 1)
        );
        assert_eq!(m.ram.read::<4>(0x3ffe), Ok([0; 4]));
        m.ram.write(0xb020, &0x4003u64.to_le_bytes()).unwrap();
        m.control.paging.flush();
        m.step(&mut t).unwrap();
        let sub = code.contains(&0x1b);
        assert_eq!(
            m.ram.read::<4>(0x3ffe),
            Ok(if sub { [0xff; 4] } else { [1, 0, 0, 0] })
        );
        assert_eq!(m.frame.rflags & 0x8d5, if sub { 0x95 } else { 0 });
    }
}

#[test]
fn carry_uses_both_rip_relative_directions_and_high_byte_aliases() {
    let mut t = Translator::for_dispatch();
    // ADC byte [RIP+disp32],AH then SBB AH,[RIP+disp32] through GS.
    let mut m = raw(&[
        0x65, 0x10, 0x25, 0xf9, 0xff, 0xff, 0xff, 0x65, 0x1a, 0x25, 0xf2, 0xff, 0xff, 0xff,
    ]);
    m.frame.gpr[0] = 0xfeed_0180;
    m.frame.rflags = 0x203;
    m.frame.cf = 1;
    m.frame.gs_base = 0xc000 - ENTRY;
    m.ram.write(0xc000, &[0xff]).unwrap();
    m.step(&mut t).unwrap();
    assert_eq!(
        (m.ram.read::<1>(0xc000), m.frame.cf, m.rip),
        (Ok([1]), 1, ENTRY + 7)
    );
    m.ram.write(0xb060, &0xc001u64.to_le_bytes()).unwrap();
    m.control.paging.flush();
    m.step(&mut t).unwrap();
    assert_eq!(
        (m.frame.gpr[0], m.frame.cf, m.rip),
        (0xfeed_ff80, 1, ENTRY + 14)
    );
}

#[test]
fn immediate_accumulator_carry_respects_sign_extension_and_high_bytes() {
    let mut t = Translator::for_dispatch();
    let mut m = raw(&[
        0x14, 0x7f, 0x1c, 0x80, 0x48, 0x15, 0xff, 0xff, 0xff, 0xff, 0x66, 0x1d, 1, 0,
    ]);
    m.frame.gpr[0] = 0;
    m.frame.rflags = 0x203;
    m.frame.cf = 1;
    for (a, flags) in [
        (0x80, 0x890),
        (0, 0x44),
        (u64::MAX, 0x84),
        (u64::MAX - 1, 0x80),
    ] {
        m.step(&mut t).unwrap();
        assert_eq!(
            (m.frame.gpr[0], m.frame.rflags & 0x8d5, m.frame.cf),
            (a, flags, flags & 1)
        );
    }
}

#[test]
fn kernel_movsxd_reads_live_per_cpu_dword_on_every_hit() {
    let code = [0x65, 0x4c, 0x63, 0x35, 0x92, 0x23, 0xc3, 0x02];
    let mut m = raw(&code);
    let mut t = Translator::for_dispatch();
    m.frame.rflags = 0xad7;
    m.frame.cf = 1;
    for (addr, value) in [(0xc000u64, i32::MIN), (0xc004, i32::MAX), (0xdffc, -1)] {
        m.frame.gs_base = addr.wrapping_sub(ENTRY + 8 + 0x2c3_2392);
        m.ram.write(addr, &value.to_le_bytes()).unwrap();
        m.rip = ENTRY;
        m.step(&mut t).unwrap();
        assert_eq!((m.rip, m.frame.gpr[14]), (ENTRY + 8, value as u64));
        assert_eq!((m.frame.rflags, m.frame.cf), (0xad7, 1));
    }
    assert_eq!(m.decoded.hits, 2);
    assert!(!crate::scalar::jit_safe(&code, ENTRY));
}

#[test]
fn fs_movsxd_sib_retries_a_split_read_before_replacing_the_index() {
    for (rex, expected) in [(0x4f, 0xffff_ffff_8000_1234), (0x47, 0x8000_1234)] {
        // FS:[R11 + R9*4 - 2] crosses a page. R9 is also the destination.
        let mut m = raw(&[0x64, rex, 0x63, 0x4c, 0x8b, 0xfe]);
        let mut t = Translator::for_dispatch();
        m.frame.fs_base = 0xd000;
        m.frame.gpr[11] = 0xff8;
        m.frame.gpr[9] = 2;
        m.ram.write(0xdffe, &[0x34, 0x12]).unwrap();
        let before = (m.frame.gpr, m.frame.rflags, m.frame.cf);
        assert_eq!(
            crate::scalar::step(&mut m, &mut t),
            Err(Error::PageFault(0))
        );
        assert_eq!((m.rip, m.control.cr2), (ENTRY, 0xe000));
        assert_eq!((m.frame.gpr, m.frame.rflags, m.frame.cf), before);
        m.ram.write(0xb070, &0xc001u64.to_le_bytes()).unwrap();
        m.ram.write(0xc000, &[0, 0x80]).unwrap();
        m.step(&mut t).unwrap();
        assert_eq!((m.rip, m.frame.gpr[9]), (ENTRY + 6, expected));
        assert_eq!(m.decoded.hits, 1);
    }
}

#[test]
fn kernel_sgdt_writes_the_packed_guest_table_at_rsp_plus_six() {
    let mut m = raw(&[15, 1, 0x44, 0x24, 6, 15, 1, 0x4c, 0x24, 0x16]);
    let mut t = Translator::for_dispatch();
    let mut table = [0; 10];
    table[..2].copy_from_slice(&0x0123u16.to_le_bytes());
    table[2..].copy_from_slice(&0xffff_ffff_8100_4000u64.to_le_bytes());
    m.ram.write(0xc000, &table).unwrap();
    m.load_table(0xc000, false).unwrap();
    let idt = [0xff, 0xf, 0x78, 0x56, 0x34, 0x12, 0, 0, 0, 0];
    m.ram.write(0xc000, &idt).unwrap();
    m.load_table(0xc000, true).unwrap();
    m.ram.write(0xc000, &[0; 10]).unwrap();
    m.frame.gpr[RSP] = 0x8fe0;
    m.frame.rflags = 0x247;
    m.frame.cf = 1;
    let before = m.frame.gpr;
    m.ram.write(0x8fe0, &[0x55; 33]).unwrap();
    m.step(&mut t).unwrap();
    assert_eq!(m.rip, ENTRY + 5);
    assert_eq!(m.ram.read(0x8fe6), Ok(table));
    assert_eq!(m.ram.word(0x8fe8), Ok(0xffff_ffff_8100_4000));
    m.step(&mut t).unwrap();
    assert_eq!(m.ram.read(0x8ff6), Ok(idt));
    for addr in [0x8fe0, 0x8ff0] {
        assert_eq!(m.ram.read(addr), Ok([0x55; 6]));
    }
    assert_eq!(m.ram.read(0x9000), Ok([0x55]));
    assert_eq!((m.rip, m.frame.gpr), (ENTRY + 10, before));
    assert_eq!((m.frame.rflags, m.frame.cf), (0x247, 1));
}

#[test]
fn user_table_store_checks_both_pages_and_retries_without_partial_data() {
    for (mr, idt) in [(7, false), (15, true)] {
        let mut m = raw(&[15, 1, mr]);
        let packed = [0x78, 0, 0x21, 0x43, 0x65, 0x87, 0, 0, 0, 0];
        m.ram.write(0xc000, &packed).unwrap();
        m.load_table(0xc000, idt).unwrap();
        m.control.cpl = 3;
        m.frame.gpr[7] = 0xaffc;
        m.ram.write(0xaffc, &[0xee; 4]).unwrap();
        let before = (m.frame.gpr, m.frame.rflags, m.frame.cf);
        assert_eq!(system(&mut m, &[15, 1, mr]), Err(Error::PageFault(7)));
        assert_eq!((m.rip, m.control.cr2), (ENTRY, 0xb000));
        assert_eq!(m.ram.read(0xaffc), Ok([0xee; 4]));
        assert_eq!((m.frame.gpr, m.frame.rflags, m.frame.cf), before);
        m.ram.write(0xb058, &0xd007u64.to_le_bytes()).unwrap();
        m.control.paging.flush();
        m.step(&mut Translator::for_dispatch()).unwrap();
        assert_eq!(m.rip, ENTRY + 3);
        assert_eq!(m.load::<10>(0xaffc, 3), Ok(packed));
    }
}

#[test]
fn saved_gdt_restores_the_table_used_by_ltr() {
    let mut m = raw(&[
        15, 1, 0x44, 0x24, 6, // SGDT [RSP+6]
        15, 1, 0x17, // LGDT [RDI]
        15, 1, 0x54, 0x24, 6, // LGDT [RSP+6]
        15, 0, 0xd8, // LTR AX
    ]);
    let mut t = Translator::for_dispatch();
    m.frame.gpr[RSP] = 0x8ff0;
    m.frame.gpr[7] = 0xc000;
    m.frame.gpr[0] = 0x40;
    m.ram.write(0xc000, &[0; 10]).unwrap();
    m.ram.write(0xc020, &0x7fu16.to_le_bytes()).unwrap();
    m.ram.write(0xc022, &GDT.to_le_bytes()).unwrap();
    let available = 0x8900_0000_0067u64 | (TSS << 16);
    m.ram
        .write(GDT + 0x40, &u128::from(available).to_le_bytes())
        .unwrap();
    m.load_table(0xc020, false).unwrap();
    for _ in 0..4 {
        m.step(&mut t).unwrap();
    }
    assert_eq!(m.rip, ENTRY + 16);
    assert_eq!(m.ram.word(0x8ff8), Ok(GDT));
    assert_eq!(m.ram.word(GDT + 0x40), Ok(available | (2 << 40)));
}

#[test]
fn microcode_revision_is_virtual_and_privileged_only_on_the_service_cpu() {
    let mut m = raw(&[15, 0x30, 15, 0xa2, 15, 0x32]);
    let mut t = Translator::for_dispatch();
    m.frame.gpr[1] = 0x8b;
    assert_eq!(system(&mut m, &[15, 0x32]), Err(Error::Privilege));
    m.baseline = true;
    m.control.cpl = 3;
    assert_eq!(system(&mut m, &[15, 0x32]), Err(Error::Privilege));
    m.control.cpl = 0;
    m.frame.gpr[2] = 1;
    assert_eq!(system(&mut m, &[15, 0x30]), Err(Error::Privilege));
    m.frame.gpr[0] = 0;
    m.frame.gpr[2] = 0;
    m.step(&mut t).unwrap();
    m.frame.gpr[0] = 1;
    m.step(&mut t).unwrap();
    m.frame.gpr[1] = 0x8b;
    m.step(&mut t).unwrap();
    assert_eq!((m.rip, m.frame.gpr[0], m.frame.gpr[2]), (ENTRY + 6, 0, 0));
    m.frame.gpr[1] = 0x79;
    assert_eq!(system(&mut m, &[15, 0x30]), Err(Error::Privilege));
}

#[test]
fn guest_wrmsr_cstar_delivers_gp_without_losing_the_previous_target() {
    let mut m = raw(&[15, 0x30, 15, 0x30, 15, 0x32]);
    m.load_table(0x2800, false).unwrap();
    m.load_table(0x2810, true).unwrap();
    let mut t = Translator::for_dispatch();
    m.frame.gpr[1] = 0xc000_0083;
    m.frame.gpr[0] = 0x8100_2170;
    m.frame.gpr[2] = u64::MAX;
    m.step(&mut t).unwrap();
    m.frame.gpr[2] = 0x8000;
    assert_eq!(
        m.step(&mut t),
        Ok(Step::Exception(Event::GeneralProtection(0)))
    );
    assert_eq!(m.rip, GP);
    assert_eq!(m.ram.word(m.frame.gpr[RSP]), Ok(0));
    assert_eq!(m.ram.word(m.frame.gpr[RSP] + 8), Ok(ENTRY + 2));
    m.frame.gpr[RSP] += 8;
    m.iretq().unwrap();
    assert_eq!(m.rip, ENTRY + 2);
    m.ram.write(m.rip, &[15, 0x32]).unwrap();
    m.step(&mut t).unwrap();
    assert_eq!((m.frame.gpr[2], m.frame.gpr[0]), (0xffff_ffff, 0x8100_2170));
}

#[test]
fn kernel_gs_cmove_checks_the_source_even_when_zf_is_clear() {
    let code = [0x65, 0x48, 15, 0x44, 0x1d, 0x87, 0xca, 0xc4, 2];
    let mut m = raw(&code);
    let mut t = Translator::for_dispatch();
    m.frame.gs_base = LINEAR.wrapping_sub(ENTRY + 9 + 0x2c4_ca87);
    m.frame.gpr[3] = 123;
    m.frame.rflags = 0x202;
    assert_eq!(
        crate::scalar::step(&mut m, &mut t),
        Err(Error::PageFault(0))
    );
    assert_eq!((m.rip, m.control.cr2, m.frame.gpr[3]), (ENTRY, LINEAR, 123));
    m.ram.write(PTE, &0xc001u64.to_le_bytes()).unwrap();
    m.step(&mut t).unwrap();
    assert_eq!((m.rip, m.frame.gpr[3]), (ENTRY + 9, 123));
    m.rip = ENTRY;
    m.frame.rflags |= 64;
    m.step(&mut t).unwrap();
    assert_eq!((m.rip, m.frame.gpr[3]), (ENTRY + 9, 41));
    assert!(!crate::scalar::jit_safe(&code, ENTRY));
}

#[test]
fn kernel_lldt_si_invalidates_a_cached_local_table_but_not_the_gdt() {
    let mut m = raw(&[
        0x41, 15, 0, 0xd1, // LLDT R9W
        0x49, 15, 0, 0xc2, // SLDT R10
        15, 0, 0xd6, // LLDT SI
        15, 0, 0xc2, // SLDT EDX
    ]);
    m.load_table(0x2800, false).unwrap();
    let descriptor = 0x8200_0000_0007u128 | (0xc000 << 16);
    m.ram.write(GDT + 40, &descriptor.to_le_bytes()).unwrap();
    m.ram
        .write(0xc000, &0x00cf_9300_0000_ffffu64.to_le_bytes())
        .unwrap();
    m.frame.gpr[9] = 40;
    m.frame.gpr[10] = u64::MAX;
    m.frame.gpr[6] = 1 << 32;
    m.frame.gpr[2] = u64::MAX;
    m.frame.rflags = 0x247;
    m.frame.cf = 1;
    let mut t = Translator::for_dispatch();
    m.step(&mut t).unwrap();
    m.ram.write(GDT + 40, &[0; 16]).unwrap();
    m.load_data_segment(3, 4).unwrap();
    assert_eq!(m.ds, 4);
    assert_eq!(m.load_data_segment(3, 12), Err(Error::Limit));
    m.step(&mut t).unwrap();
    assert_eq!((m.rip, m.frame.gpr[10]), (ENTRY + 8, 40));
    m.step(&mut t).unwrap();
    assert_eq!((m.rip, m.ldt_selector()), (ENTRY + 11, Ok(0)));
    assert_eq!(m.load_data_segment(3, 4), Err(Error::Descriptor));
    assert_eq!(m.ds, 4);
    m.load_data_segment(3, 16).unwrap();
    m.step(&mut t).unwrap();
    assert_eq!((m.rip, m.frame.gpr[2]), (ENTRY + 14, 0));
    assert_eq!((m.frame.rflags, m.frame.cf), (0x247, 1));
}

#[test]
fn lldt_faults_report_the_selector_without_replacing_the_ldtr() {
    for (sel, expected) in [
        (7, Event::GeneralProtection(4)),
        (11, Event::GeneralProtection(8)),
        (51, Event::GeneralProtection(48)),
        (43, Event::SegmentNotPresent(40)),
    ] {
        let mut m = raw(&[15, 0, 0xd6]);
        m.load_table(0x2800, false).unwrap();
        m.load_table(0x2810, true).unwrap();
        m.ram.write(IDT + 11 * 16, &gate(GP)).unwrap();
        m.ram
            .write(GDT + 40, &0x8200_0000_0007u128.to_le_bytes())
            .unwrap();
        m.load_ldt(40).unwrap();
        m.ram
            .write(GDT + 40, &0x0200_0000_0007u128.to_le_bytes())
            .unwrap();
        m.frame.gpr[6] = sel;
        assert_eq!(
            m.step(&mut Translator::for_dispatch()),
            Ok(Step::Exception(expected))
        );
        assert_eq!(m.ldt_selector(), Ok(40));
        assert_eq!(m.rip, GP);
        assert_eq!(m.ram.word(m.frame.gpr[RSP]), Ok(sel & !3));
        assert_eq!(m.ram.word(m.frame.gpr[RSP] + 8), Ok(ENTRY));
        m.control.cpl = 3;
        assert_eq!(m.load_ldt(0), Err(Error::Privilege));
        assert_eq!(m.ldt_selector(), Ok(40));
    }
}

#[test]
fn lldt_privilege_precedes_descriptor_access_and_split_read_can_retry() {
    let mut m = raw(&[15, 0, 0xd6]);
    m.ram.write(0x2802, &0xdff0u64.to_le_bytes()).unwrap();
    m.load_table(0x2800, false).unwrap();
    m.ram
        .write(0xdff8, &0x8200_0000_0007u64.to_le_bytes())
        .unwrap();
    m.control.cpl = 3;
    assert_eq!(m.load_ldt(8), Err(Error::Privilege));
    m.control.cpl = 0;
    assert_eq!(m.load_ldt(8), Err(Error::PageFault(0)));
    assert_eq!((m.control.cr2, m.ldt_selector()), (0xe000, Ok(0)));
    m.ram.write(0xb070, &0xc003u64.to_le_bytes()).unwrap();
    m.ram.write(0xc000, &[0; 8]).unwrap();
    m.frame.gpr[6] = 8;
    m.step(&mut Translator::for_dispatch()).unwrap();
    assert_eq!((m.rip, m.ldt_selector()), (ENTRY + 3, Ok(8)));
}

#[test]
fn debug_registers_roundtrip_all_gprs_and_reset_with_the_vcpu() {
    for (index, source, result) in [
        (0, 0xffff_ffff_8100_0000, 0xffff_ffff_8100_0000),
        (1, 1 << 39, 1 << 39),
        (2, 0x1234, 0x1234),
        (3, 0x8000_0000, 0x8000_0000),
        (6, 0xe00f, 0xffff_efff),
        (7, 0x300, 0x700),
    ] {
        for reg in 0..16 {
            let rex = 0x40 | ((reg >> 3) as u8);
            let mr = 0xc0 | (index << 3) | (reg as u8 & 7);
            let mut m = raw(&[rex, 15, 0x23, mr, rex, 15, 0x21, mr]);
            let mut t = Translator::for_dispatch();
            m.frame.gpr[reg] = source;
            m.frame.rflags = 0x247;
            m.frame.cf = 1;
            m.step(&mut t).unwrap();
            m.frame.gpr[reg] = 0;
            m.step(&mut t).unwrap();
            assert_eq!((m.rip, m.frame.gpr[reg]), (ENTRY + 8, result));
            assert_eq!((m.frame.rflags, m.frame.cf), (0x247, 1));
        }
    }
    let mut m = raw(&[15, 0x21, 0xc0, 15, 0x21, 0xf1, 15, 0x21, 0xfa]);
    let mut t = Translator::for_dispatch();
    for _ in 0..3 {
        m.step(&mut t).unwrap();
    }
    assert_eq!(&m.frame.gpr[..3], &[0, 0xffff_0ff0, 0x400]);
}

#[test]
fn kernel_debug_reset_and_aliases_use_only_guest_registers() {
    let mut m = raw(&[
        15, 0x23, 0xfe, // MOV DR7, RSI
        15, 0x21, 0xe9, // MOV RCX, DR5
        15, 0x23, 0xe6, // MOV DR4, RSI
        15, 0x21, 0xf2, // MOV RDX, DR6
    ]);
    let mut t = Translator::for_dispatch();
    m.frame.gpr[6] = 0;
    m.step(&mut t).unwrap();
    assert_eq!(m.rip, ENTRY + 3);
    m.step(&mut t).unwrap();
    assert_eq!(m.frame.gpr[1], 0x400);
    m.frame.gpr[6] = 1;
    m.step(&mut t).unwrap();
    m.step(&mut t).unwrap();
    assert_eq!(m.frame.gpr[2], 0xffff_0ff1);
    for value in [1, 0x80, 1 << 13] {
        m.frame.gpr[6] = value;
        assert_eq!(
            system(&mut m, &[15, 0x23, 0xfe]),
            Err(Error::Control(Fault::Unsupported))
        );
        assert_eq!(m.rip, ENTRY + 12);
    }
    system(&mut m, &[15, 0x21, 0xf8]).unwrap();
    assert_eq!(m.frame.gpr[0], 0x400);
}

#[test]
fn debug_faults_precede_register_and_shadow_changes() {
    for mr in [0xf6, 0xfe] {
        let mut m = raw(&[15, 0x23, mr]);
        m.load_table(0x2800, false).unwrap();
        m.load_table(0x2810, true).unwrap();
        m.frame.gpr[6] = 1 << 32;
        assert_eq!(
            m.step(&mut Translator::for_dispatch()),
            Ok(Step::Exception(Event::GeneralProtection(0)))
        );
        assert_eq!(m.ram.word(m.frame.gpr[RSP] + 8), Ok(ENTRY));
    }
    let mut m = raw(&[]);
    m.control.cpl = 3;
    m.frame.rflags = 0x3202;
    m.control.after_segment(true);
    let before = m.frame.gpr;
    for dir in [0x21, 0x23] {
        assert_eq!(
            system(&mut m, &[15, dir, 0xc6]),
            Err(Error::Control(Fault::Protection))
        );
        assert_eq!(m.frame.gpr, before);
        assert!(!m.control.accepts_maskable(&m.frame));
    }
    m.control.cpl = 0;
    m.rip = 0xdffd;
    m.ram.write(m.rip, &[15, 0x21, 0xfe]).unwrap();
    assert_eq!(&instruction(&mut m).unwrap()[..3], &[15, 0x21, 0xfe]);
    m.rip += 1;
    m.ram.write(m.rip, &[15, 0x23]).unwrap();
    assert_eq!(instruction(&mut m), Err(Error::PageFault(0)));
    assert_eq!(m.control.cr2, 0xe000);
}

#[test]
fn kernel_locked_xadd_returns_the_old_qword_to_the_following_test() {
    let code = [0xf0, 0x48, 15, 0xc1, 7, 0xa8, 2, 0x75, 0x10];
    let mut m = raw(&code);
    let mut t = Translator::for_dispatch();
    for (old, next) in [(2u64, ENTRY + 25), (0, ENTRY + 9)] {
        m.rip = ENTRY;
        m.frame.gpr[7] = 0xc000;
        m.frame.gpr[0] = 2;
        m.ram.write(0xc000, &old.to_le_bytes()).unwrap();
        m.step(&mut t).unwrap();
        assert_eq!((m.rip, m.frame.gpr[0]), (ENTRY + 5, old));
        assert_eq!(m.ram.word(0xc000), Ok(old + 2));
        m.step(&mut t).unwrap();
        m.step(&mut t).unwrap();
        assert_eq!(m.rip, next);
    }
    assert!(!crate::scalar::jit_safe(&code[..5], ENTRY));
}

#[test]
fn xadd_cross_page_fault_leaves_the_address_source_and_flags_available_for_retry() {
    for prefix in [&[][..], &[0xf0]] {
        // RDI supplies both the address and the addend.
        let code = [prefix, &[0x48, 15, 0xc1, 0x3f]].concat();
        let mut m = raw(&code);
        let mut t = Translator::for_dispatch();
        m.frame.gpr[7] = 0xdffc;
        m.frame.rflags = 0x247;
        m.frame.cf = 1;
        let before = (m.frame.gpr, m.frame.rflags, m.frame.cf);
        m.ram.write(0xdffc, &[0xff; 4]).unwrap();
        assert_eq!(
            crate::scalar::step(&mut m, &mut t),
            Err(Error::PageFault(2))
        );
        assert_eq!((m.rip, m.control.cr2), (ENTRY, 0xe000));
        assert_eq!((m.frame.gpr, m.frame.rflags, m.frame.cf), before);
        assert_eq!(m.ram.read(0xdffc), Ok([0xff; 4]));
        m.ram.write(0xb070, &0xc003u64.to_le_bytes()).unwrap();
        m.ram.write(0xc000, &[0xff; 4]).unwrap();
        m.step(&mut t).unwrap();
        assert_eq!(m.frame.gpr[7], u64::MAX);
        assert_eq!(m.frame.cf, 1);
        assert_eq!(m.load::<8>(0xdffc, 0), Ok(0xdffbu64.to_le_bytes()));
        assert_eq!(m.rip, ENTRY + code.len() as u64);
    }
}

#[test]
fn xadd_rip_relative_high_bytes_and_register_aliases() {
    let mut t = Translator::for_dispatch();
    for prefix in [&[][..], &[0xf0]] {
        let disp = (0xc000 - ENTRY - prefix.len() as u64 - 7) as u32;
        let code = [prefix, &[15, 0xc0, 0x25], &disp.to_le_bytes()].concat();
        let mut m = raw(&code);
        m.frame.gpr[0] = 0x1234_0178;
        m.ram.write(0xc000, &[0x7f]).unwrap();
        m.step(&mut t).unwrap();
        assert_eq!(m.ram.read(0xc000), Ok([0x80]));
        assert_eq!(m.frame.gpr[0], 0x1234_7f78);
        assert_eq!(m.frame.rflags & 0x8d5, 0x890);
    }
    let mut m = raw(&[15, 0xc0, 0xe0, 15, 0xc1, 0xc0]);
    m.frame.gpr[0] = 0xffff_ffff_0000_0302;
    m.step(&mut t).unwrap();
    assert_eq!(m.frame.gpr[0], 0xffff_ffff_0000_0205);
    m.step(&mut t).unwrap();
    assert_eq!(m.frame.gpr[0], 0x40a);
    m.ram.write(m.rip, &[0xf0, 15, 0xc1, 0xc0]).unwrap();
    assert_eq!(crate::scalar::step(&mut m, &mut t), Err(Error::Unsupported));
    assert_eq!((m.rip, m.frame.gpr[0]), (ENTRY + 6, 0x40a));
}

#[test]
fn kernel_sar_word_uses_signed_memory_and_only_updates_its_two_bytes() {
    let code = [0x66, 0xd1, 0x7b, 0x1c];
    let mut m = raw(&code);
    let mut t = Translator::for_dispatch();
    m.frame.gpr[3] = 0xc000;
    for (input, expected, flags) in [(0x8003u16, 0xc001u16, 0x81), (2, 1, 0), (1, 0, 0x45)] {
        m.rip = ENTRY;
        m.frame.rflags = 0xad7;
        m.frame.cf = 1;
        let [lo, hi] = input.to_le_bytes();
        m.ram.write(0xc01b, &[0x55, lo, hi, 0xaa]).unwrap();
        m.step(&mut t).unwrap();
        let [lo, hi] = expected.to_le_bytes();
        assert_eq!(m.ram.read(0xc01b), Ok([0x55, lo, hi, 0xaa]));
        assert_eq!(m.rip, ENTRY + 4);
        assert_eq!(
            (m.frame.rflags & 0xac7, m.frame.cf),
            (flags | 0x202, flags & 1)
        );
    }
}

#[test]
fn shift_retry_after_unmapped_or_read_only_page_is_precise() {
    let code = [0x66, 0xd1, 0x7b, 0x1c];
    let mut t = Translator::for_dispatch();
    for (pte, fault) in [(0u64, 2), (0xc001, 3)] {
        let mut m = raw(&code);
        m.frame.gpr[3] = 0xdfff - 0x1c;
        m.frame.rflags = 0xa47;
        m.frame.cf = 1;
        m.ram.write(0xb070, &pte.to_le_bytes()).unwrap();
        m.ram.write(0xdfff, &[2]).unwrap();
        m.ram.write(0xc000, &[0x80]).unwrap();
        let before = (m.frame.gpr, m.frame.rflags, m.frame.cf);
        assert_eq!(system(&mut m, &code), Err(Error::PageFault(fault)));
        assert_eq!((m.rip, m.control.cr2), (ENTRY, 0xe000));
        assert_eq!((m.frame.gpr, m.frame.rflags, m.frame.cf), before);
        assert_eq!(m.ram.read(0xdfff), Ok([2]));
        assert_eq!(m.ram.read(0xc000), Ok([0x80]));
        m.ram.write(0xb070, &0xc003u64.to_le_bytes()).unwrap();
        m.control.paging.flush();
        m.step(&mut t).unwrap();
        assert_eq!(m.load::<2>(0xdfff, 0), Ok([1, 0xc0]));
        assert_eq!((m.rip, m.frame.cf), (ENTRY + 4, 0));
    }
}

#[test]
fn shifts_fetch_exactly_through_immediate_and_use_next_rip_or_segment_and_sib() {
    let mut t = Translator::for_dispatch();
    let code = [0x48, 0xc1, 0x3d, 0x00, 0xe0, 0xff, 0xff, 0x42];
    let mut m = raw(&[]);
    m.rip = 0xe000 - code.len() as u64;
    m.ram.write(m.rip, &code).unwrap();
    m.ram.write(0xc000, &(-8i64).to_le_bytes()).unwrap();
    m.step(&mut t).unwrap();
    assert_eq!((m.rip, m.ram.word(0xc000)), (0xe000, Ok((-2i64) as u64)));
    for seg in [0x64, 0x65] {
        let mut m = raw(&[seg, 0xd2, 0x64, 0x53, 0xfe]);
        if seg == 0x64 {
            m.frame.fs_base = 0xb000;
        } else {
            m.frame.gs_base = 0xb000;
        }
        m.frame.gpr[1] = 0x22;
        m.frame.gpr[2] = 3;
        m.frame.gpr[3] = 0xffc;
        m.ram.write(0xc000, &[0x23]).unwrap();
        m.step(&mut t).unwrap();
        assert_eq!((m.rip, m.ram.read(0xc000)), (ENTRY + 5, Ok([0x8c])));
    }
}

#[test]
fn memory_shift_decoder_rejects_truncation_and_unsupported_forms() {
    use prisma_decoder::{system_shift_memory64, DecodeError};
    let code = [0x65, 0x48, 0xc1, 0xbc, 0xc3, 0x10, 0, 0, 0, 5];
    for i in 0..code.len() {
        assert!(matches!(
            system_shift_memory64(&code[..i], ENTRY, &[0; 16]),
            Err(DecodeError::Truncated)
        ));
    }
    let op = system_shift_memory64(&code, ENTRY, &[0; 16]).unwrap();
    assert_eq!((op.offset, op.count, op.bytes_consumed), (16, 5, 10));
    for invalid in [
        &[0xf0, 0xd1, 0x23][..],
        &[0xd1, 0xf8],
        &[0xd1, 0x13],
        &[0xd1, 0x1b],
        &[0xd1, 0x33],
        &[0x67, 0xd1, 0x23],
    ] {
        assert!(system_shift_memory64(invalid, ENTRY, &[0; 16]).is_err());
    }
}

#[cfg(all(target_arch = "x86_64", target_os = "linux", not(miri)))]
#[test]
fn differential_memory_shifts_against_native_x86_64() {
    let mut t = Translator::for_dispatch();
    for (prefix, width) in [
        (&[][..], 8),
        (&[0x66][..], 16),
        (&[][..], 32),
        (&[0x48][..], 64),
    ] {
        for kind in [0, 1, 4, 5, 7] {
            let code = [prefix, &[0xd2 + u8::from(width != 8), (kind << 3) | 3]].concat();
            let mut m = raw(&code);
            m.frame.gpr[3] = 0xc000;
            for old in [
                0u64,
                1,
                u64::MAX,
                0x5a5a_a5a5_ffff_8083,
                1u64 << (width - 1),
            ] {
                for count in [0u8, 1, 2, width - 1, width, 32, 63, 64, 255] {
                    m.rip = ENTRY;
                    m.frame.gpr[1] = count.into();
                    m.frame.rflags = 0x247;
                    m.frame.cf = 1;
                    m.ram.write(0xc000, &old.to_le_bytes()).unwrap();
                    m.step(&mut t).unwrap();
                    let mut expected = old;
                    macro_rules! native {
                        ($op:literal,$size:literal) => {{
                            let flags:u64;
                            // The pointer is to a private u64 and every operand fits it.
                            unsafe { core::arch::asm!(
                                "cmp ecx, ecx","stc",
                                concat!($op," ",$size," ptr [{address}], cl"),
                                "pushfq","pop {out}",
                                address=in(reg) &mut expected, in("ecx") u32::from(count),out=lateout(reg) flags
                            ); }
                            flags
                        }};
                        ($op:literal) => {
                            match width {
                                8=>native!($op,"byte"),16=>native!($op,"word"),
                                32=>native!($op,"dword"),_=>native!($op,"qword"),
                            }
                        };
                    }
                    let flags = match kind {
                        0 => native!("rol"),
                        1 => native!("ror"),
                        4 => native!("shl"),
                        5 => native!("shr"),
                        _ => native!("sar"),
                    };
                    let n = count & if width == 64 { 63 } else { 31 };
                    let mut mask = 0x8c5;
                    if n > 1 {
                        mask &= !0x800;
                    }
                    if matches!(kind, 4 | 5) && n >= width {
                        mask &= !1;
                    }
                    assert_eq!(
                        (m.ram.word(0xc000), m.frame.rflags & mask, m.frame.cf & mask),
                        (Ok(expected), flags & mask, flags & mask & 1),
                        "{code:x?} {old:x} {count}"
                    );
                }
            }
        }
    }
}

#[test]
fn kernel_gs_compare_exchange_reloads_the_per_cpu_base_before_jne() {
    let code = [0x65, 15, 0xb0, 0x0f, 0x75, 0xd8];
    let mut m = raw(&code);
    let mut t = Translator::for_dispatch();
    m.frame.gpr[7] = 0x1000;
    m.frame.gpr[1] = 0x737d;
    m.frame.gpr[0] = 0x5629;
    for (base, expected, next, flags) in [
        (0xb000, 42, ENTRY - 34, 0x297),
        (0xc000, 0x7d, ENTRY + 6, 0x246),
    ] {
        let addr = base + 0x1000;
        m.ram.write(addr, &[42, 99]).unwrap();
        m.rip = ENTRY;
        m.frame.gs_base = base;
        m.frame.rflags = 0x202;
        m.step(&mut t).unwrap();
        assert_eq!(m.rip, ENTRY + 4);
        m.step(&mut t).unwrap();
        assert_eq!(
            (m.rip, m.frame.gpr[0], m.frame.rflags, m.frame.cf),
            (next, 0x562a, flags, flags & 1)
        );
        assert_eq!(m.ram.read(addr), Ok([expected, 99]));
        assert_eq!(m.frame.gpr[1], 0x737d);
    }
    assert_eq!(m.ram.read(0xc000), Ok([42, 99]));
    assert!(m.decoded.hits >= 1);
    assert!(!crate::scalar::jit_safe(&code[..4], ENTRY));
}

#[test]
fn fs_compare_exchange_writes_through_the_mmu_even_on_mismatch() {
    let mut t = Translator::for_dispatch();
    for (prefix, width) in [
        (&[][..], 1),
        (&[0x66][..], 2),
        (&[][..], 4),
        (&[0x48][..], 8),
    ] {
        let disp = (0x3000 - ENTRY - 8 - prefix.len() as u64) as u32;
        let code = [
            &[0x64][..],
            prefix,
            &[15, 0xb0 + u8::from(width > 1), 0x0d],
            &disp.to_le_bytes(),
        ]
        .concat();
        let mut m = raw(&code);
        m.frame.fs_base = 0x9000;
        m.frame.gpr[1] = u64::MAX;
        m.frame.rflags = 0x247;
        m.frame.cf = 1;
        m.ram.write(0xb060, &0xc001u64.to_le_bytes()).unwrap();
        let before = (m.frame.gpr, m.frame.rflags, m.frame.cf);
        assert_eq!(
            crate::scalar::step(&mut m, &mut t),
            Err(Error::PageFault(3))
        );
        assert_eq!((m.rip, m.control.cr2), (ENTRY, 0xc000));
        assert_eq!((m.frame.gpr, m.frame.rflags, m.frame.cf), before);
        m.ram.write(0xb060, &0xc003u64.to_le_bytes()).unwrap();
        m.control.paging.flush();
        m.step(&mut t).unwrap();
        assert_eq!(m.ram.word(0xc000), Ok(41));
        assert_eq!(m.frame.gpr[0], 41);
        m.rip = ENTRY;
        m.step(&mut t).unwrap();
        assert_eq!(m.ram.word(0xc000), Ok(u64::MAX >> (64 - 8 * width)));
        assert_eq!(m.rip, ENTRY + code.len() as u64);
    }
}

#[test]
fn redispatch_checks_live_permissions_and_shorter_privileged_replacements() {
    let mut t = Translator::for_dispatch();
    let mut m = raw(&[]);
    m.frame.gpr[6] = 0xc000;
    m.ram.write(0x2fff, &[0x8b, 0x06]).unwrap();
    m.rip = 0x2fff;
    m.step(&mut t).unwrap();
    m.rip = 0x2fff;
    m.ram.write(0xb018, &[0; 8]).unwrap();
    m.control.paging.flush();
    assert_eq!(
        crate::scalar::cached_step(&mut m, &mut t),
        Err(Error::PageFault(0))
    );
    assert_eq!((m.rip, m.control.cr2, m.decoded.hits), (0x2fff, 0x3000, 0));
    m.control.cr2 = 0;
    m.ram.write(0x2fff, &[0xfa]).unwrap();
    m.frame.rflags |= 0x200;
    m.step(&mut t).unwrap();
    assert_eq!(
        (m.rip, m.control.cr2, m.frame.rflags & 0x200, m.decoded.hits),
        (0x3000, 0, 0, 0)
    );
}

#[test]
fn dispatch_does_not_reuse_long_mode_ir_in_protected_mode() {
    let mut t = Translator::for_dispatch();
    let mut m = raw(&[0x8b, 0x06]);
    m.frame.gpr[6] = 0xc000;
    m.step(&mut t).unwrap();
    m.rip = ENTRY;
    m.control.paging = crate::mmu::Paging::protected();
    assert_eq!(m.step(&mut t), Err(Error::Unsupported));
    assert_eq!((m.rip, m.decoded.hits), (ENTRY, 0));
}

#[test]
fn bswap_all_registers_preserves_flags_and_zero_extends_dwords() {
    let mut t = Translator::for_dispatch();
    for scalar in [true, false] {
        if !scalar && !cfg!(target_arch = "aarch64") {
            continue;
        }
        for reg in 0..16 {
            for (wide, expected) in [(false, 0xefcd_ab89u64), (true, 0xefcd_ab89_6745_2301)] {
                let rex = 0x40 | ((reg >> 3) as u8) | if wide { 8 } else { 0 };
                let bytes = [rex, 15, 0xc8 + (reg as u8 & 7)];
                let code = &bytes[usize::from(rex == 0x40)..];
                assert!(crate::scalar::jit_safe(code, ENTRY));
                let mut m = raw(code);
                m.interpret_only = scalar;
                for (start, after, flags) in
                    [(0x0123_4567_89ab_cdef, expected, 0xad7), (0, 0, 0x202)]
                {
                    m.rip = ENTRY;
                    m.frame.gpr[reg] = start;
                    let mut result = m.frame.gpr;
                    result[reg] = after;
                    m.frame.rflags = flags;
                    m.frame.cf = flags & 1;
                    assert_eq!(
                        m.step(&mut t).unwrap(),
                        if scalar {
                            Step::System
                        } else {
                            Step::Translated
                        }
                    );
                    assert_eq!(m.frame.gpr, result, "{code:x?}");
                    assert_eq!(
                        (m.rip, m.frame.rflags, m.frame.cf),
                        (ENTRY + code.len() as u64, flags, flags & 1)
                    );
                }
                assert_eq!(m.decoded.hits, 1);
                if !scalar {
                    assert_eq!(m.cache.hits, 1);
                }
            }
        }
    }
}

#[test]
fn kernel_bswap_and_xor_use_live_rsi_and_store_through_guest_paging() {
    let code = [
        0x48, 15, 0xce, 0x48, 0x31, 0xda, 0x48, 0x31, 0xf2, 0x48, 0x89, 0x10,
    ];
    let mut t = Translator::for_dispatch();
    for scalar in [true, false] {
        if !scalar && !cfg!(target_arch = "aarch64") {
            continue;
        }
        let mut m = raw(&code);
        m.interpret_only = scalar;
        m.frame.gpr[0] = 0xc000;
        m.frame.gpr[6] = 0x1122_3344_5566_7788;
        m.frame.gpr[3] = 0xff;
        m.frame.gpr[2] = 0x700;
        for _ in 0..4 {
            m.step(&mut t).unwrap();
        }
        assert_eq!(m.ram.word(0xc000), Ok(0x8877_6655_4433_25ee));
        assert_eq!(m.rip, ENTRY + 12);
    }
}

#[test]
fn bswap_last_byte_at_page_end_and_rejected_encodings() {
    let mut m = raw(&[]);
    let mut t = Translator::for_dispatch();
    m.rip = 0xdffd;
    m.ram.write(m.rip, &[0x48, 15, 0xce]).unwrap();
    m.frame.gpr[6] = 1;
    m.step(&mut t).unwrap();
    assert_eq!((m.rip, m.frame.gpr[6]), (0xe000, 1 << 56));
    for prefix in [0xf0, 0x66, 0xf3, 0x65] {
        let bytes = [prefix, 15, 0xce];
        assert!(!crate::scalar::jit_safe(&bytes, ENTRY));
        let mut bad = raw(&bytes);
        assert_eq!(bad.step(&mut t), Err(Error::Unsupported));
        assert_eq!(bad.rip, ENTRY);
    }
}

#[test]
fn system_profile_rejects_unadvertised_vector_examples_without_retiring() {
    // User-mode translation does not guarantee system-mode support.
    let mut t = Translator::for_dispatch();
    for code in [
        &[0xc5, 0xfc, 0x58, 0xc1][..], // VADDPS YMM0,YMM0,YMM1
        &[0xc5, 0xfd, 0xfe, 0xc1],     // VPADDD YMM0,YMM0,YMM1
    ] {
        let mut m = raw(code);
        m.interpret_only = !cfg!(target_arch = "aarch64");
        for cpl in [0, 3] {
            m.control.cpl = cpl;
            for leaf in [1, 7] {
                m.frame.gpr[0] = leaf;
                m.frame.gpr[1] = 0;
                system(&mut m, &[15, 0xa2]).unwrap();
                if leaf == 1 {
                    assert_eq!(
                        m.frame.gpr[2] & (1 | (1 << 24) | (1 << 25) | (1 << 26)),
                        1 | (1 << 24) | (1 << 25) | (1 << 26)
                    );
                    assert_eq!(m.frame.gpr[1] & ((1 << 26) | (1 << 27) | (1 << 28)), 0);
                } else {
                    assert_eq!(m.frame.gpr[3] & (1 << 5), 0);
                }
            }
            m.rip = ENTRY;
            m.frame.rflags = 0xad7;
            m.frame.cf = 1;
            assert!(m.frame.set_xmm(0, [0x5a; 16]));
            let before = m.frame.gpr;
            assert!(!crate::scalar::jit_safe(code, ENTRY));
            assert_eq!(
                m.step(&mut t),
                Err(Error::Unsupported),
                "{code:x?} CPL{cpl}"
            );
            assert_eq!(
                (m.rip, m.frame.gpr, m.frame.rflags, m.frame.cf),
                (ENTRY, before, 0xad7, 1)
            );
            assert_eq!(m.frame.xmm(0), Some([0x5a; 16]));
            assert_eq!((m.cache.hits, m.decoded.hits), (0, 0));
        }
    }
}

#[test]
fn repeat_operand_size_prefix_order_preserves_byte_and_word_semantics() {
    let mut t = Translator::for_dispatch();
    for prefix in [[0xf3, 0x66], [0x66, 0xf3]] {
        for op in [0xa4, 0xa5, 0xaa, 0xab] {
            let width = if op & 1 == 0 { 1 } else { 2 };
            let copying = op < 0xaa;
            for reverse in [false, true] {
                let mut m = raw(&[prefix[0], prefix[1], op]);
                let flags = if reverse { 0x447 } else { 0x47 };
                m.frame.rflags = flags;
                m.frame.gpr[0] = 0x9876_5432;
                m.frame.gpr[1] = 3;
                let offset = if reverse { 2 * width } else { 0 };
                m.frame.gpr[6] = 0xc000 + offset;
                m.frame.gpr[7] = 0xd001 + offset;
                m.ram.write(0xc000, b"abc123").unwrap();
                m.ram.write(0xd000, &[0xcc; 8]).unwrap();
                assert_eq!(m.step(&mut t), Ok(Step::System));
                let expected = match op {
                    0xa4 => b"\xccabc\xcc\xcc\xcc\xcc",
                    0xa5 => b"\xccabc123\xcc",
                    0xaa => b"\xcc222\xcc\xcc\xcc\xcc",
                    _ => b"\xcc2T2T2T\xcc",
                };
                assert_eq!(m.ram.read(0xd000), Ok(*expected));
                let end = if reverse {
                    0xc000 - width
                } else {
                    0xc000 + 3 * width
                };
                assert_eq!(m.frame.gpr[6], if copying { end } else { 0xc000 + offset });
                assert_eq!(m.frame.gpr[7], end + 0x1001);
                assert_eq!(
                    (m.frame.gpr[0], m.frame.gpr[1], m.frame.rflags, m.rip),
                    (0x9876_5432, 0, flags, ENTRY + 3)
                );
            }
        }
    }
}

#[test]
fn stosw_fault_never_splits_a_word_and_retry_skips_committed_store() {
    let mut m = raw(&[0x66, 0xf3, 0xab]);
    m.frame.gpr[0] = 0x1234;
    m.frame.gpr[1] = 2;
    m.frame.gpr[7] = 0xdffd;
    m.ram.write(0xdffd, &[0x77; 3]).unwrap();
    assert_eq!(crate::scalar::repeat(&mut m), Err(Error::PageFault(2)));
    assert_eq!(m.ram.read(0xdffd), Ok([0x34, 0x12, 0x77]));
    assert_eq!(
        (m.control.cr2, m.rip, m.frame.gpr[1], m.frame.gpr[7]),
        (0xe000, ENTRY, 1, 0xdfff)
    );
    m.frame.gpr[0] = 0x5678;
    m.ram.write(0xb070, &0xa003u64.to_le_bytes()).unwrap();
    m.step(&mut Translator::for_dispatch()).unwrap();
    assert_eq!(m.ram.read(0xdffd), Ok([0x34, 0x12, 0x78]));
    assert_eq!(m.ram.read(0xa000), Ok([0x56]));
    assert_eq!(
        (m.rip, m.frame.gpr[1], m.frame.gpr[7]),
        (ENTRY + 3, 0, 0xe001)
    );
}

#[test]
fn reordered_repeat_fetches_only_the_required_opcode_even_with_zero_count() {
    let mut m = raw(&[]);
    m.rip = 0xdffe;
    m.ram.write(m.rip, &[0x66, 0xf3]).unwrap();
    m.frame.gpr[1] = 0;
    m.frame.gpr[7] = 1 << 47;
    for (nx, code) in [(false, 0), (true, 16)] {
        m.control.paging.set_nxe(nx);
        assert_eq!(crate::scalar::repeat(&mut m), Err(Error::PageFault(code)));
        assert_eq!((m.rip, m.control.cr2), (0xdffe, 0xe000));
    }
    m.rip = 0xdffd;
    m.ram.write(m.rip, &[0x66, 0xf3, 0xab]).unwrap();
    m.step(&mut Translator::for_dispatch()).unwrap();
    assert_eq!(m.rip, 0xe000);
    m.rip = ENTRY;
    m.ram.write(ENTRY, &[0x66, 0xf3, 0x90]).unwrap();
    assert_eq!(crate::scalar::repeat(&mut m), Err(Error::Unsupported));
}

#[test]
fn paged_bit_scans_use_the_next_rip_and_legacy_f3_semantics() {
    let mut t = Translator::for_dispatch();
    for (bytes, expected) in [
        (&[0x4c, 15, 0xbd, 0x2d, 0xf8, 0x9f, 0, 0][..], 55),
        (&[0x44, 15, 0xbd, 0x2d, 0xf8, 0x9f, 0, 0], 23),
        (&[0x66, 0x44, 15, 0xbd, 0x2d, 0xf7, 0x9f, 0, 0], 0x1234_000c),
        (&[0xf3, 0x4c, 15, 0xbc, 0x2d, 0xf7, 0x9f, 0, 0], 6),
    ] {
        let mut m = raw(bytes);
        m.ram
            .write(0xc000, &0x0080_0000_0080_1040u64.to_le_bytes())
            .unwrap();
        m.frame.gpr[13] = 0x1234_ffff;
        m.frame.rflags = 0x47;
        m.frame.cf = 1;
        m.step(&mut t).unwrap();
        assert_eq!(
            (m.frame.gpr[13], m.frame.rflags, m.rip),
            (expected, 7, ENTRY + bytes.len() as u64)
        );
        m.rip = ENTRY;
        m.ram.write(0xc000, &[0; 8]).unwrap();
        m.step(&mut t).unwrap();
        assert_eq!((m.frame.gpr[13], m.frame.rflags), (expected, 0x47));
    }
    let mut m = raw(&[0xf3, 0x48, 15, 0xbc, 0x08]);
    m.frame.gpr[0] = 0xc000;
    m.step(&mut t).unwrap();
    assert_eq!((m.frame.gpr[1], m.rip), (0, ENTRY + 5));
}

#[test]
fn bit_scan_page_fault_preserves_destination_and_flags_before_retry() {
    for seg in [0x64, 0x65] {
        let mut m = raw(&[seg, 0x48, 15, 0xbd, 0x08]);
        if seg == 0x64 {
            m.frame.fs_base = 0xd000;
        } else {
            m.frame.gs_base = 0xd000;
        }
        m.ram.write(0xdffc, &[1; 4]).unwrap();
        m.frame.gpr[0] = 0xffc;
        m.frame.gpr[1] = 0x8765;
        m.frame.rflags = 0x47;
        let code = instruction(&mut m).unwrap();
        assert_eq!(system(&mut m, &code), Err(Error::PageFault(0)));
        assert_eq!(
            (m.control.cr2, m.rip, m.frame.gpr[1], m.frame.rflags),
            (0xe000, ENTRY, 0x8765, 0x47)
        );
        m.ram.write(0xb070, &0xa003u64.to_le_bytes()).unwrap();
        m.ram.write(0xa000, &(1u32 << 31).to_le_bytes()).unwrap();
        m.step(&mut Translator::for_dispatch()).unwrap();
        assert_eq!((m.rip, m.frame.gpr[1], m.frame.rflags), (ENTRY + 5, 63, 7));
    }
}

#[test]
fn pop_rsp_restores_interrupt_stack_without_skipping_a_return_address() {
    let mut t = Translator::for_dispatch();
    for code in [&[0x5c][..], &[0x8f, 0xc4]] {
        let mut m = raw(code);
        m.frame.gpr[RSP] = 0xc000;
        m.ram.write(0xc000, &0xd000u64.to_le_bytes()).unwrap();
        m.ram.write(0xd000, &(ENTRY + 17).to_le_bytes()).unwrap();
        m.ram.write(ENTRY + code.len() as u64, &[0xc3]).unwrap();
        m.step(&mut t).unwrap();
        assert_eq!(m.frame.gpr[RSP], 0xd000);
        m.step(&mut t).unwrap();
        assert_eq!((m.frame.gpr[RSP], m.rip), (0xd008, ENTRY + 17));
        let mut m = raw(code);
        m.frame.gpr[RSP] = 0xdffc;
        assert_eq!(
            crate::scalar::step(&mut m, &mut t),
            Err(Error::PageFault(0))
        );
        assert_eq!((m.frame.gpr[RSP], m.rip), (0xdffc, ENTRY));
    }
}

// The test machine has an identity map except where the fault tests replace a PTE.
const FX: u64 = 0xc000;
fn fx_machine(code: &[u8]) -> Machine {
    let mut m = raw(code);
    m.control.paging.write(4, 0x620).unwrap();
    m.frame.gpr[3] = FX;
    m
}

#[test]
fn x87_context_roundtrip_keeps_logical_stack_physical_tags_xmm_and_software_bytes() {
    let mut t = Translator::for_dispatch();
    let mut m = fx_machine(&[
        0xdb, 0xe3, 0xd9, 0xe8, 0xd9, 0xee, 0xdf, 0xe0, 0x48, 15, 0xae, 3, 0xdb, 0xe3, 0x48, 15,
        0xae, 0xb,
    ]);
    m.interpret_only = !cfg!(target_arch = "aarch64");
    m.frame.gpr[0] = u64::MAX;
    m.ram.write(FX, &[0x5a; 512]).unwrap();
    for i in 0..16 {
        assert!(m.frame.set_xmm(i, [i as u8 + 2; 16]));
    }
    for _ in 0..5 {
        assert_eq!(m.step(&mut t), Ok(Step::System));
    }
    assert_eq!(m.rip, ENTRY + 12);
    assert_eq!(m.frame.gpr[0], 0xffff_ffff_ffff_3000);
    let buf = m.ram.read::<512>(FX).unwrap();
    assert_eq!(&buf[..5], &[0x7f, 3, 0, 0x30, 0xc0]);
    assert_eq!(&buf[8..16], &(ENTRY + 4).to_le_bytes());
    assert_eq!(&buf[24..32], &[0x80, 0x1f, 0, 0, 0xbf, 0xff, 0, 0]);
    assert_eq!(&buf[32..42], &[0; 10]);
    assert_eq!(&buf[48..58], &[0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f]);
    for i in 0..16 {
        assert_eq!(&buf[160 + i * 16..176 + i * 16], &[i as u8 + 2; 16]);
    }
    assert_eq!(&buf[464..], &[0x5a; 48]);
    let state = m.fpu.clone();
    m.step(&mut t).unwrap();
    assert_ne!(state, m.fpu);
    assert_eq!(m.frame.xmm(15), Some([17; 16]));
    for i in 0..16 {
        assert!(m.frame.set_xmm(i, [0; 16]));
    }
    m.step(&mut t).unwrap();
    assert_eq!(m.fpu, state);
    for i in 0..16 {
        assert_eq!(m.frame.xmm(i), Some([i as u8 + 2; 16]));
    }
    assert_eq!(m.fpu_usage.restores, 1);
    assert_eq!(m.fpu_usage.init, Some(ENTRY));
    assert_eq!(m.fpu_usage.save, Some((ENTRY + 8, FX, 0xffbf)));
    assert_eq!(m.rip, ENTRY + 18);
}

#[test]
fn x87_state_is_private_and_fninit_does_not_zero_register_contents() {
    let mut a = fx_machine(&[]);
    let mut b = fx_machine(&[]);
    system(&mut a, &[0xd9, 0xe8]).unwrap();
    assert_ne!(a.fpu, b.fpu);
    system(&mut a, &[0xdb, 0xe3]).unwrap();
    for m in [&mut a, &mut b] {
        system(m, &[15, 0xae, 3]).unwrap();
        assert_eq!(m.ram.read::<5>(FX).unwrap(), [0x7f, 3, 0, 0, 0]);
    }
    assert_eq!(
        a.ram.read::<3>(FX + 32 + 7 * 16 + 7).unwrap(),
        [0x80, 0xff, 0x3f]
    );
    assert_eq!(b.ram.read::<3>(FX + 32 + 7 * 16 + 7).unwrap(), [0; 3]);
}

#[test]
fn fxrstor_invalid_mxcsr_and_alignment_fault_before_context_change() {
    let mut m = fx_machine(&[]);
    system(&mut m, &[0xd9, 0xe8]).unwrap();
    assert!(m.frame.set_xmm(11, [0xa5; 16]));
    let before = m.fpu.clone();
    let pc = m.rip;
    for invalid in [0x40u32, 1 << 16, 1 << 31] {
        m.ram.write(FX + 24, &invalid.to_le_bytes()).unwrap();
        assert_eq!(
            system(&mut m, &[15, 0xae, 11]),
            Err(Error::Control(Fault::Protection))
        );
        assert_eq!((m.rip, m.fpu_usage.restores), (pc, 0));
        assert_eq!(m.fpu, before);
        assert_eq!(m.frame.xmm(11), Some([0xa5; 16]));
    }
    for addr in [FX + 1, FX + 8, 0x8000_0000_0000, u64::MAX - 15] {
        m.frame.gpr[3] = addr;
        for op in [3, 11] {
            assert_eq!(
                system(&mut m, &[15, 0xae, op]),
                Err(Error::Control(Fault::Protection))
            );
            assert_eq!(m.rip, pc);
        }
    }
    m.frame.gpr[3] = FX;
    m.control.paging.write(4, 32).unwrap();
    system(&mut m, &[15, 0xae, 11]).unwrap();
    assert_eq!(m.frame.xmm(11), Some([0xa5; 16]));
}

#[test]
fn fxsave_second_page_protection_and_fxrstor_missing_page_are_restartable() {
    for offset in [0xf00, 0xe30] {
        let mut m = fx_machine(&[]);
        let addr = FX + offset;
        m.frame.gpr[3] = addr;
        m.ram.write(addr, &[0xaa; 512]).unwrap();
        system(&mut m, &[0xd9, 0xe8]).unwrap();
        let pc = m.rip;
        let state = m.fpu.clone();
        let map = |m: &mut Machine, value: u64| {
            m.ram.write(0xb068, &value.to_le_bytes()).unwrap();
            m.control.paging.flush();
        };
        map(&mut m, 0xd001);
        assert_eq!(system(&mut m, &[15, 0xae, 3]), Err(Error::PageFault(3)));
        assert_eq!((m.control.cr2, m.rip, m.fpu_usage.save), (0xd000, pc, None));
        assert_eq!(m.ram.read::<512>(addr).unwrap(), [0xaa; 512]);
        map(&mut m, 0xd003);
        system(&mut m, &[15, 0xae, 3]).unwrap();
        system(&mut m, &[0xdb, 0xe3]).unwrap();
        let clean = m.fpu.clone();
        map(&mut m, 0);
        assert_eq!(system(&mut m, &[15, 0xae, 11]), Err(Error::PageFault(0)));
        assert_eq!(m.fpu, clean);
        assert_eq!((m.control.cr2, m.rip), (0xd000, pc + 5));
        map(&mut m, 0xd003);
        system(&mut m, &[15, 0xae, 11]).unwrap();
        assert_eq!(m.fpu, state);
    }
}

#[test]
fn x87_nm_and_wait_have_distinct_cr0_rules_and_restart_at_original_rip() {
    for (bits, code) in [
        (8, &[0xdb, 0xe3][..]),
        (4, &[0xd9, 0xe8]),
        (10, &[0x9b]),
        (4, &[15, 0xae, 3]),
        (8, &[15, 0xae, 11]),
    ] {
        let mut m = fx_machine(code);
        m.load_table(0x2800, false).unwrap();
        m.load_table(0x2810, true).unwrap();
        m.ram.write(IDT + 7 * 16, &gate(IRQ)).unwrap();
        m.frame.gpr[3] = 0x10001;
        let state = m.fpu.clone();
        m.control.paging.write(0, 0x8001_0011 | bits).unwrap();
        assert_eq!(
            m.step(&mut Translator::for_dispatch()),
            Ok(Step::Exception(Event::DeviceUnavailable))
        );
        assert_eq!((m.rip, m.ram.word(m.frame.gpr[RSP])), (IRQ, Ok(ENTRY)));
        assert_eq!(m.fpu, state);
        assert_eq!(m.control.cr2, 0);
    }
    let mut m = fx_machine(&[]);
    for bits in [0, 2, 4, 8, 12] {
        m.control.paging.write(0, 0x8001_0011 | bits).unwrap();
        system(&mut m, &[0x9b]).unwrap();
    }
    m.control.cpl = 3;
    assert_eq!(system(&mut m, &[15, 6]), Err(Error::Privilege));
    assert_eq!(m.control.paging.read(0) & 12, 12);
    m.control.cpl = 0;
    system(&mut m, &[15, 6]).unwrap();
    assert_eq!(m.control.paging.read(0) & 12, 4);
}

#[test]
fn x87_stack_overflow_masked_and_pending_unmasked_fault() {
    let mut m = fx_machine(&[]);
    for _ in 0..9 {
        system(&mut m, &[0xd9, 0xe8]).unwrap();
    }
    system(&mut m, &[0xdf, 0xe0]).unwrap();
    assert_eq!(m.frame.gpr[0], 0x3a41);
    system(&mut m, &[0xdd, 0x3b]).unwrap();
    assert_eq!(m.ram.read::<2>(FX).unwrap(), [0x41, 0x3a]);
    system(&mut m, &[0xd9, 0x3b]).unwrap();
    assert_eq!(m.ram.read::<2>(FX).unwrap(), [0x7f, 3]);
    system(&mut m, &[0xdb, 0xe2]).unwrap();
    m.ram.write(FX, &0x37eu16.to_le_bytes()).unwrap();
    system(&mut m, &[0xd9, 0x2b]).unwrap();
    system(&mut m, &[0xd9, 0xee]).unwrap();
    system(&mut m, &[0xdf, 0xe0]).unwrap();
    assert_eq!(m.frame.gpr[0], 0xbac1);
    assert_eq!(system(&mut m, &[0x9b]), Err(Error::Unsupported));
    m.control.paging.write(0, 0x8001_0031).unwrap();
    let pc = m.rip;
    for op in [&[0x9b][..], &[0xd9, 0xe8], &[0xd9, 0x2b]] {
        assert_eq!(system(&mut m, op), Err(Error::FloatingPoint));
        assert_eq!(m.rip, pc);
    }
    m.load_table(0x2800, false).unwrap();
    m.load_table(0x2810, true).unwrap();
    m.ram.write(IDT + 16 * 16, &gate(IRQ)).unwrap();
    m.ram.write(pc, &[0x9b]).unwrap();
    assert_eq!(
        m.step(&mut Translator::for_dispatch()),
        Ok(Step::Exception(Event::FloatingPoint))
    );
    assert_eq!(m.ram.word(m.frame.gpr[RSP]), Ok(pc));
    system(&mut m, &[0xdb, 0xe2]).unwrap();
    system(&mut m, &[0x9b]).unwrap();
}

#[test]
fn fpu_instruction_fetch_at_page_end_is_bounded_and_gs_is_applied() {
    let mut t = Translator::for_dispatch();
    for code in [
        &[0x9b][..],
        &[0xdb, 0xe3],
        &[0xd9, 0xe8],
        &[0x65, 0x48, 15, 0xae, 3],
    ] {
        let mut m = fx_machine(&[]);
        m.rip = 0x3000 - code.len() as u64;
        m.frame.gpr[3] = 0;
        m.frame.gs_base = FX;
        m.ram.write(m.rip, code).unwrap();
        m.ram.write(0xb018, &0u64.to_le_bytes()).unwrap();
        assert_eq!(m.step(&mut t), Ok(Step::System));
        assert_eq!(m.rip, 0x3000);
        if code[0] == 0x65 {
            assert_eq!(m.ram.read::<2>(FX).unwrap(), [0x7f, 3]);
        }
    }
    let mut m = fx_machine(&[]);
    m.rip = 0x2ffd;
    m.ram.write(m.rip, &[15, 0xae, 5]).unwrap();
    m.ram.write(0xb018, &0u64.to_le_bytes()).unwrap();
    assert!(matches!(instruction(&mut m), Err(Error::PageFault(_))));
    assert_eq!((m.rip, m.control.cr2), (0x2ffd, 0x3000));
}

#[test]
fn fxsave64_preserves_high_pointers_and_legacy_form_truncates_them() {
    let mut m = fx_machine(&[]);
    let ip = 0xffff_ffff_812f_1d0fu64;
    let data = 0xffff_ffff_83c4_ade0u64;
    m.ram.write(FX + 8, &ip.to_le_bytes()).unwrap();
    m.ram.write(FX + 16, &data.to_le_bytes()).unwrap();
    system(&mut m, &[0x48, 15, 0xae, 11]).unwrap();
    m.frame.gpr[3] += 512;
    system(&mut m, &[0x48, 15, 0xae, 3]).unwrap();
    assert_eq!(m.ram.word(FX + 520), Ok(ip));
    assert_eq!(m.ram.word(FX + 528), Ok(data));
    system(&mut m, &[15, 0xae, 3]).unwrap();
    assert_eq!(m.ram.word(FX + 520), Ok(ip & 0xffff_ffff));
    assert_eq!(m.ram.word(FX + 528), Ok(data & 0xffff_ffff));
}

#[cfg(target_arch = "x86_64")]
#[test]
fn compare_x87_stack_and_abridged_tags_with_native_fxsave64() {
    #[repr(align(16))]
    struct Area([u8; 512]);
    let mut caller = Area([0; 512]);
    let mut native = Area([0x55; 512]);
    // SAFETY: x86-64 has FXSR. The fixed sequence uses aligned 512-byte buffers
    // and restores the caller's FP state before any Rust code can run.
    unsafe {
        core::arch::asm!(
            "fxsave64 [{old}]",
            "fninit",
            "fld1",
            "fldz",
            "fld1",
            "fxsave64 [{out}]",
            "fxrstor64 [{old}]",
            old=in(reg)caller.0.as_mut_ptr(),
            out=in(reg)native.0.as_mut_ptr(),
            options(nostack, preserves_flags)
        );
    }
    let mut m = fx_machine(&[]);
    m.ram.write(FX, &[0x55; 512]).unwrap();
    for op in [[0xdb, 0xe3], [0xd9, 0xe8], [0xd9, 0xee], [0xd9, 0xe8]] {
        system(&mut m, &op).unwrap();
    }
    system(&mut m, &[0x48, 15, 0xae, 3]).unwrap();
    let guest = m.ram.read::<512>(FX).unwrap();
    for range in [0..5, 32..42, 48..58, 64..74, 464..512] {
        assert_eq!(guest[range.clone()], native.0[range]);
    }
}

#[test]
fn linux_fpu_sequence_enables_osfxsr_and_preserves_instruction_order() {
    // Linux enables OSFXSR/OSXMMEXCPT and clears EM/TS before FNINIT.
    let mut code = vec![0x0f, 0x22, 0xe0, 0x0f, 0x22, 0xc1, 0xdb, 0xe3, 15, 0xae, 5];
    code.extend_from_slice(&((FX - ENTRY - 15) as u32).to_le_bytes());
    let mut m = raw(&code);
    m.frame.gpr[0] = 0x620;
    m.frame.gpr[1] = 0x8001_0033;
    m.control.paging.write(0, 0x8001_003f).unwrap();
    let mut t = Translator::for_dispatch();
    for _ in 0..4 {
        assert_eq!(m.step(&mut t), Ok(Step::System));
    }
    assert_eq!(m.rip, ENTRY + 15);
    assert_eq!(m.fpu_usage.init, Some(ENTRY + 6));
    assert_eq!(m.fpu_usage.save, Some((ENTRY + 8, FX, 0xffbf)));
    assert_eq!(m.ram.read::<4>(FX + 28), Ok(0xffbfu32.to_le_bytes()));
    assert!(m.fpu_usage.summary().contains("MXCSR_MASK 0xffbf"));
}

#[test]
fn x87_user_mode_operates_only_on_user_mappings() {
    let mut m = fx_machine(&[0xd9, 0xe8, 15, 0xae, 3, 0xdb, 0xe3, 15, 0xae, 11]);
    let mut t = Translator::for_dispatch();
    m.control.cpl = 3;
    m.frame.rflags = 0x247;
    m.step(&mut t).unwrap();
    let state = m.fpu.clone();
    assert_eq!(system(&mut m, &[15, 0xae, 3]), Err(Error::PageFault(7)));
    assert_eq!(m.control.cr2, FX);
    assert_eq!(m.rip, ENTRY + 2);
    m.frame.gpr[3] = 0xa000;
    for _ in 0..3 {
        m.step(&mut t).unwrap();
    }
    assert_eq!(m.fpu, state);
    assert_eq!(m.frame.rflags, 0x247);
    assert_eq!(m.rip, ENTRY + 10);
}

#[test]
fn kernel_lock_to_ds_patch_keeps_the_rex_index_and_invalidates_cached_bytes() {
    let mut t = Translator::for_dispatch();
    let mut m = raw(&[0xf0, 0x4c, 15, 0xab, 0x28]);
    m.frame.gpr[0] = 0xc010;
    m.frame.gpr[13] = 65;
    m.step(&mut t).unwrap();
    assert_eq!(m.ram.word(0xc018), Ok(2));
    assert_eq!(m.frame.cf, 0);
    m.ram.write(ENTRY, &[0x3e]).unwrap();
    m.rip = ENTRY;
    m.step(&mut t).unwrap();
    assert_eq!((m.frame.cf, m.rip, m.decoded.hits), (1, ENTRY + 5, 0));
    m.rip = ENTRY;
    m.frame.gpr[13] = u64::MAX;
    m.step(&mut t).unwrap();
    assert_eq!(m.ram.word(0xc008), Ok(1 << 63));
    assert_eq!((m.frame.cf, m.decoded.hits), (0, 1));
}

#[test]
fn ds_prefixed_updates_include_the_prefix_in_rip_and_fault_before_commit() {
    let mut t = Translator::for_dispatch();
    for prefix in [[0x66, 0x3e], [0x3e, 0x66]] {
        let mut code = prefix.to_vec();
        code.extend([15, 0xba, 0x2d]);
        code.extend(((0xc000 - ENTRY - 10) as i32).to_le_bytes());
        code.push(7);
        let mut m = raw(&code);
        assert!(!crate::scalar::jit_safe(&code, ENTRY));
        m.step(&mut t).unwrap();
        assert_eq!((m.rip, m.ram.word(0xc000)), (ENTRY + 10, Ok(41 | 128)));
    }
    let mut m = raw(&[0x3e, 0x48, 0xff, 0x03]);
    m.frame.gpr[3] = 0xcffc;
    m.frame.rflags = 0x247;
    m.ram.write(0xb068, &0xd001u64.to_le_bytes()).unwrap();
    assert_eq!(
        crate::scalar::step(&mut m, &mut t),
        Err(Error::PageFault(3))
    );
    assert_eq!(
        (m.rip, m.frame.rflags, m.control.cr2),
        (ENTRY, 0x247, 0xd000)
    );
    assert_eq!(m.ram.word(0xcffc), Ok(0));
    m.ram.write(0xb068, &0xd003u64.to_le_bytes()).unwrap();
    m.control.paging.flush();
    m.step(&mut t).unwrap();
    assert_eq!(m.ram.word(0xcffc), Ok(1));
    for code in [
        &[0x3e, 0x48, 15, 0xab, 0xc0][..],
        &[0x3e, 0x90],
        &[0x3e, 0x8b, 3],
    ] {
        let mut rejected = raw(code);
        assert_eq!(rejected.step(&mut t), Err(Error::Unsupported));
        assert_eq!(rejected.rip, ENTRY);
    }
}

#[test]
fn linux_double_shift_sequences_sample_sources_before_writeback() {
    let mut t = Translator::for_dispatch();
    for code in [[0x48, 15, 0xac, 0xd0, 32], [0x4d, 15, 0xac, 0xd0, 96]] {
        let mut m = raw(&code);
        let dst = if code[0] == 0x48 { 0 } else { 8 };
        m.frame.gpr[dst] = 0x1234_5678_8000_0042;
        m.frame.gpr[dst + 2] = 0xdead_beef_9876_5432;
        m.step(&mut t).unwrap();
        assert_eq!(m.frame.gpr[dst], 0x9876_5432_1234_5678);
        assert_eq!(m.frame.gpr[dst + 2], 0xdead_beef_9876_5432);
        assert_eq!(
            (m.rip, m.frame.cf, m.frame.rflags & 0xc5),
            (ENTRY + 5, 1, 0x85)
        );
    }
    let mut m = raw(&[0x66, 15, 0xa5, 0xc9]);
    m.frame.gpr[1] = 0x1234_5678_8001;
    m.step(&mut t).unwrap();
    assert_eq!(
        (m.frame.gpr[1], m.frame.cf, m.frame.rflags & 0x800),
        (0x1234_5678_0003, 1, 0x800)
    );
}

#[test]
fn double_shift_checks_fetch_boundary_rip_and_fs_gs_sib() {
    let mut t = Translator::for_dispatch();
    let code = [0x48, 15, 0xac, 0x15, 0, 0xe0, 0xff, 0xff, 32];
    let mut m = raw(&[]);
    m.rip = 0xe000 - code.len() as u64;
    m.ram.write(m.rip, &code).unwrap();
    m.ram
        .write(0xc000, &0x9876_5432_0000_0000u64.to_le_bytes())
        .unwrap();
    m.frame.gpr[2] = 0x1122_3344;
    m.step(&mut t).unwrap();
    assert_eq!(
        (m.rip, m.ram.word(0xc000)),
        (0xe000, Ok(0x1122_3344_9876_5432))
    );
    for segment in [0x64, 0x65] {
        let code = [segment, 0x4f, 15, 0xa5, 0x54, 0x65, 0xfe];
        let mut m = raw(&code);
        if segment == 0x64 {
            m.frame.fs_base = 0xb000;
        } else {
            m.frame.gs_base = 0xb000;
        }
        m.frame.gpr[13] = 0xffc;
        m.frame.gpr[12] = 3;
        m.frame.gpr[10] = 1 << 63;
        m.frame.gpr[1] = 65;
        m.ram.write(0xc000, &4u64.to_le_bytes()).unwrap();
        m.step(&mut t).unwrap();
        assert_eq!(m.ram.word(0xc000), Ok(9));
        assert_eq!(m.rip, ENTRY + 7);
    }
}

#[test]
fn double_shift_write_fault_does_not_commit_flags_or_partial_bytes() {
    let code = [0x66, 15, 0xa4, 0x13, 16];
    let mut m = raw(&code);
    let mut t = Translator::for_dispatch();
    m.frame.gpr[3] = 0xdfff;
    m.frame.gpr[2] = 0x8001;
    m.frame.rflags = 0x247;
    m.frame.cf = 1;
    m.ram.write(0xb070, &0xc001u64.to_le_bytes()).unwrap();
    m.ram.write(0xdfff, &[0x42]).unwrap();
    m.ram.write(0xc000, &[0x33]).unwrap();
    let old = m.frame.gpr;
    assert_eq!(system(&mut m, &code), Err(Error::PageFault(3)));
    assert_eq!(
        (m.rip, m.control.cr2, m.frame.rflags, m.frame.cf),
        (ENTRY, 0xe000, 0x247, 1)
    );
    assert_eq!(m.frame.gpr, old);
    assert_eq!(m.ram.read(0xdfff), Ok([0x42]));
    assert_eq!(m.ram.read(0xc000), Ok([0x33]));
    m.ram.write(0xb070, &0xc003u64.to_le_bytes()).unwrap();
    m.control.paging.flush();
    m.step(&mut t).unwrap();
    assert_eq!(m.load::<2>(0xdfff, 0), Ok([1, 0x80]));
    assert_eq!((m.rip, m.frame.cf), (ENTRY + 5, 0));
}

#[test]
fn double_shift_rejects_truncation_lock_and_undefined_word_counts() {
    use prisma_decoder::{system_double_shift64, DecodeError};
    let code = [0x65, 0x4f, 15, 0xac, 0x94, 0x65, 1, 2, 3, 4, 5];
    for i in 0..code.len() {
        assert_eq!(
            system_double_shift64(&code[..i], ENTRY, &[0; 16]),
            Err(DecodeError::Truncated)
        );
    }
    let d = system_double_shift64(&code, ENTRY, &[0; 16]).unwrap();
    assert_eq!((d.count, d.bytes_consumed), (5, code.len()));
    for prefix in [0xf0, 0x67, 0xf3, 0xf2] {
        assert!(system_double_shift64(&[prefix, 15, 0xac, 0xc0, 1], ENTRY, &[0; 16]).is_err());
    }
    let code = [0x66, 15, 0xa4, 0xc0, 17];
    let mut m = raw(&code);
    let before = (m.frame.gpr, m.frame.rflags, m.rip);
    assert_eq!(system(&mut m, &code), Err(Error::Unsupported));
    assert_eq!((m.frame.gpr, m.frame.rflags, m.rip), before);
}

#[cfg(all(target_arch = "x86_64", target_os = "linux", not(miri)))]
#[test]
fn differential_double_shifts_against_native_x86_64() {
    let mut t = Translator::for_dispatch();
    for (prefix, width) in [(&[0x66][..], 16), (&[][..], 32), (&[0x48][..], 64)] {
        for right in [false, true] {
            let code = [prefix, &[15, if right { 0xad } else { 0xa5 }, 0xd0]].concat();
            let mut m = raw(&code);
            for (old, src) in [
                (0, 0),
                (u64::MAX, 0),
                (0, u64::MAX),
                (0x5a5a_9000_ffff_8003, 0x8234_dead_0000_ffff),
            ] {
                for count in 0u8..=255 {
                    let n = count & if width == 64 { 63 } else { 31 };
                    if n > width {
                        continue;
                    }
                    m.frame.gpr[0] = old;
                    m.frame.gpr[1] = count.into();
                    m.frame.gpr[2] = src;
                    m.frame.rflags = 0x247;
                    m.frame.cf = 1;
                    m.rip = ENTRY;
                    m.step(&mut t).unwrap();
                    let mut expected = old;
                    let flags: u64;
                    macro_rules! native {
                        ($op:literal,$args:literal) => {{
                            // All inputs are registers and the stack is balanced.
                            unsafe { core::arch::asm!(
                                "cmp ecx,ecx","stc",concat!($op," ",$args,", cl"),
                                "pushfq","pop {out}",inout("rax") expected,in("rdx") src,
                                in("ecx") u32::from(count),out=lateout(reg) flags
                            ); }
                        }};
                    }
                    match (width, right) {
                        (16, true) => native!("shrd", "ax, dx"),
                        (16, false) => native!("shld", "ax, dx"),
                        (32, true) => native!("shrd", "eax, edx"),
                        (32, false) => native!("shld", "eax, edx"),
                        (_, true) => native!("shrd", "rax, rdx"),
                        (_, false) => native!("shld", "rax, rdx"),
                    }
                    let mask = match n {
                        0 => 0x8d5,
                        1 => 0x8c5,
                        _ => 0xc5,
                    };
                    assert_eq!(
                        (m.frame.gpr[0], m.frame.rflags & mask, m.frame.cf),
                        (expected, flags & mask, flags & 1),
                        "{width} {right} {count} {old:x} {src:x}"
                    );
                    assert_eq!(m.frame.gpr[2], src);
                }
            }
        }
    }
}

#[test]
fn linux_pci_probe_preserves_the_address_and_the_legacy_probe_finds_no_bus() {
    let mut t = Translator::for_dispatch();
    // Verified Parrot ELF at 0xffffffff83b662d0 through the second IN EAX,DX.
    let direct = [
        0xb0, 1, 0xba, 0xfb, 12, 0, 0, 0xee, 0xba, 0xf8, 12, 0, 0, 0xed, 0x89, 0xc5, 0xb8, 0, 0, 0,
        0x80, 0xef, 0xed,
    ];
    let mut m = raw(&direct);
    m.frame.gpr[0] = 0x8003_1000;
    m.frame.gpr[2] = 0xcf8;
    system(&mut m, &[0xef]).unwrap();
    m.rip = ENTRY;
    let flags = m.frame.rflags;
    for _ in 0..9 {
        m.step(&mut t).unwrap();
    }
    assert_eq!(m.rip, ENTRY + direct.len() as u64);
    assert_eq!((m.frame.gpr[5], m.frame.gpr[0]), (0x8003_1000, 0x8000_0000));
    assert_eq!(m.frame.rflags, flags);
    m.frame.gpr[0] = m.frame.gpr[5];
    system(&mut m, &[0xef]).unwrap();
    // Linux's type 2 probe at 0xffffffff83b663b1 until the first IN AL,DX.
    let legacy = [
        0x31, 0xc0, 0xba, 0xfb, 12, 0, 0, 0xee, 0xb9, 0xf8, 12, 0, 0, 0x89, 0xca, 0xee, 0xbe, 0xfa,
        12, 0, 0, 0x89, 0xf2, 0xee, 0x89, 0xca, 0xec,
    ];
    m.ram.write(ENTRY, &legacy).unwrap();
    m.rip = ENTRY;
    for _ in 0..11 {
        m.step(&mut t).unwrap();
    }
    assert_eq!((m.rip, m.frame.gpr[0]), (ENTRY + legacy.len() as u64, 0xff));
    system(&mut m, &[0xed]).unwrap();
    assert_eq!(m.frame.gpr[0], 0x8003_1000);
    assert!(m.serial.tx.is_empty());
}

#[test]
fn legacy_pci_probe_checks_iopl_before_port_access() {
    for port in [0xcf8, 0xcfa, 0xcfb] {
        let mut m = raw(&[]);
        m.frame.gpr[0] = 0xdead_beef_0000_0001;
        m.frame.gpr[2] = port;
        m.control.cpl = 3;
        m.frame.rflags = 0x247;
        for op in [0xee, 0xec] {
            assert_eq!(system(&mut m, &[op]), Err(Error::Privilege));
            assert_eq!(
                (m.rip, m.frame.gpr[0], m.frame.rflags),
                (ENTRY, 0xdead_beef_0000_0001, 0x247)
            );
        }
    }
}

#[test]
fn pause_retires_once_without_touching_string_operands_or_flags() {
    let mut t = Translator::for_dispatch();
    for count in [0, 1, u64::MAX] {
        let mut m = raw(&[0xfb, 0xf3, 0x90, 0xc3, 0xcc]);
        m.frame.rflags = 0xc47;
        m.frame.cf = 1;
        m.frame.gpr[1] = count;
        m.frame.gpr[6] = 1 << 47;
        m.frame.gpr[7] = u64::MAX;
        m.frame.gpr[4] = 0xc000;
        m.ram.write(0xc000, &0x1234u64.to_le_bytes()).unwrap();
        m.step(&mut t).unwrap();
        assert!(!m.control.accepts_maskable(&m.frame));
        let before = (m.frame.gpr, m.frame.rflags, m.frame.cf);
        m.step(&mut t).unwrap();
        assert_eq!(m.rip, ENTRY + 3);
        assert!(!m.control.halted && m.control.accepts_maskable(&m.frame));
        assert_eq!((m.frame.gpr, m.frame.rflags, m.frame.cf), before);
        m.step(&mut t).unwrap();
        assert_eq!((m.rip, m.frame.gpr[4]), (0x1234, 0xc008));
    }
}

#[test]
fn pause_fetches_exactly_two_bytes_and_rechecks_the_opcode() {
    let mut m = raw(&[]);
    let mut t = Translator::for_dispatch();
    m.rip = 0xdfff;
    m.ram.write(m.rip, &[0xf3]).unwrap();
    assert!(matches!(
        crate::cpu::instruction(&mut m),
        Err(Error::PageFault(_))
    ));
    assert_eq!((m.rip, m.control.cr2), (0xdfff, 0xe000));
    m.rip = 0xdffe;
    m.ram.write(m.rip, &[0xf3, 0x90]).unwrap();
    m.step(&mut t).unwrap();
    assert_eq!(m.rip, 0xe000);
    m.rip = 0xdffe;
    m.ram.write(0xdfff, &[0xaa]).unwrap();
    m.frame.gpr[0] = 0x5a;
    m.frame.gpr[1] = 1;
    m.frame.gpr[7] = 0xc000;
    m.step(&mut t).unwrap();
    assert_eq!(
        (m.rip, m.frame.gpr[1], m.ram.read(0xc000)),
        (0xe000, 0, Ok([0x5a]))
    );
}

#[test]
fn isa_dma_absence_takes_linux_enodev_path_and_checks_io_privileges() {
    let mut t = Translator::for_dispatch();
    let mut m = raw(&[
        0xe4, 0x87, 0xfe, 0xc0, 0x75, 0x0a, 0xb8, 0xed, 0xff, 0xff, 0xff,
    ]);
    m.frame.gpr[0] = 0x1234_5678_aabb_ccdd;
    m.frame.rflags = 0x247;
    m.frame.cf = 1;
    m.control.cpl = 3;
    assert_eq!(system(&mut m, &[0xe4, 0x87]), Err(Error::Privilege));
    assert_eq!((m.frame.gpr[0], m.rip), (0x1234_5678_aabb_ccdd, ENTRY));
    m.control.cpl = 0;
    for op in [
        &[0xe4, 0x86][..],
        &[0xe4, 0x88],
        &[0xe6, 0x87],
        &[0xe5, 0x87],
        &[0x66, 0xe5, 0x87],
    ] {
        assert_eq!(
            system(&mut m, op),
            Err(Error::Port(*op.last().unwrap() as u16))
        );
        assert_eq!((m.frame.gpr[0], m.rip), (0x1234_5678_aabb_ccdd, ENTRY));
    }
    m.step(&mut t).unwrap();
    assert_eq!(
        (m.frame.gpr[0], m.frame.rflags),
        (0x1234_5678_aabb_ccff, 0x247)
    );
    m.step(&mut t).unwrap();
    assert_eq!(
        (m.frame.gpr[0], m.frame.rflags & 0x41),
        (0x1234_5678_aabb_cc00, 0x41)
    );
    m.step(&mut t).unwrap();
    assert_eq!(m.rip, ENTRY + 6);
    m.step(&mut t).unwrap();
    assert_eq!(m.frame.gpr[0], 0xffff_ffed);
}

#[test]
fn byte_inc_dec_preserve_aliases_and_carry_with_and_without_rex() {
    let mut t = Translator::for_dispatch();
    for (code, reg, old, new, flags) in [
        (&[0xfe, 0xc4][..], 0, 0x7f55u64, 0x8055, 0xa92),
        (&[0xfe, 0xcc], 0, 0x8055, 0x7f55, 0xa12),
        (&[0x40, 0xfe, 0xc4], 4, 0x12ff, 0x1200, 0x256),
        (&[0x41, 0xfe, 0xcc], 12, 0x1200, 0x12ff, 0x296),
    ] {
        let mut m = raw(code);
        for cf in [0, 1] {
            m.rip = ENTRY;
            m.frame.gpr[reg] = old;
            m.frame.rflags = 0x202 | cf;
            m.frame.cf = cf;
            m.step(&mut t).unwrap();
            assert_eq!(
                (m.frame.gpr[reg], m.frame.rflags, m.frame.cf),
                (new, flags | cf, cf)
            );
        }
    }
}

#[test]
fn percpu_xadd_uses_the_live_base_then_returns_the_old_value_to_linux() {
    let mut t = Translator::for_dispatch();
    // Per-CPU addition in the verified amd64 kernel at 0xffffffff8176dc31.
    for segment in [0x64, 0x65] {
        let code = [segment, 0x48, 15, 0xc1, 0x02, 0x48, 0x01, 0xf0];
        assert!(!crate::scalar::jit_safe(&code[..5], ENTRY));
        let mut m = raw(&code);
        m.frame.gpr[2] = 8;
        let zero = m.ram.word(8).unwrap();
        for (base, old, add, answer, flags) in [
            (0xc000, u64::MAX, 1u64, 0, 0x257),
            (0xd000, i64::MAX as u64, 1, 1 << 63, 0xa96),
            (0xc000, 10, 20, 30, 0x206),
        ] {
            if segment == 0x65 {
                m.frame.gs_base = base;
            } else {
                m.frame.fs_base = base;
            }
            m.rip = ENTRY;
            m.frame.gpr[0] = add;
            m.frame.gpr[6] = add;
            m.frame.rflags = 0x247;
            m.frame.cf = 1;
            m.ram.write(base + 8, &old.to_le_bytes()).unwrap();
            m.step(&mut t).unwrap();
            assert_eq!(
                (m.rip, m.frame.gpr[0], m.frame.rflags, m.frame.cf),
                (ENTRY + 5, old, flags, flags & 1)
            );
            assert_eq!(m.ram.word(base + 8), Ok(answer));
            assert_eq!(m.ram.word(8), Ok(zero));
            m.step(&mut t).unwrap();
            assert_eq!(m.frame.gpr[0], answer);
        }
    }
}

#[test]
fn gs_xadd_write_fault_preserves_memory_registers_and_flags_until_retry() {
    let mut t = Translator::for_dispatch();
    let mut m = raw(&[0x65, 0x48, 15, 0xc1, 2]);
    m.frame.gs_base = 0xd000;
    m.frame.gpr[0] = 1;
    m.frame.gpr[2] = 0xffc;
    m.frame.rflags = 0xa46;
    m.frame.cf = 0;
    m.ram.write(0xdffc, &[0xff; 4]).unwrap();
    m.ram.write(0xc000, &[0xff; 4]).unwrap();
    m.ram.write(0xb070, &0xc001u64.to_le_bytes()).unwrap();
    let before = (m.frame.gpr, m.frame.rflags, m.frame.cf);
    assert_eq!(
        crate::scalar::step(&mut m, &mut t),
        Err(Error::PageFault(3))
    );
    assert_eq!((m.rip, m.control.cr2), (ENTRY, 0xe000));
    assert_eq!(m.ram.read(0xdffc), Ok([0xff; 4]));
    assert_eq!(m.ram.read(0xc000), Ok([0xff; 4]));
    assert_eq!((m.frame.gpr, m.frame.rflags, m.frame.cf), before);
    m.ram.write(0xb070, &0xc003u64.to_le_bytes()).unwrap();
    m.control.paging.flush();
    m.step(&mut t).unwrap();
    assert_eq!(
        (m.rip, m.frame.gpr[0], m.frame.cf),
        (ENTRY + 5, u64::MAX, 1)
    );
    assert_eq!(m.load::<8>(0xdffc, 0), Ok([0; 8]));
}

#[test]
fn fs_gs_byte_xadd_keeps_the_high_byte_alias_and_the_rip_base() {
    let mut t = Translator::for_dispatch();
    for (segment, address) in [(0x64, 0xc000u64), (0x65, 0xd000)] {
        let mut m = raw(&[segment, 15, 0xc0, 0x25, 0xf8, 0xff, 0xff, 0xff]);
        if segment == 0x64 {
            m.frame.fs_base = address - ENTRY;
        } else {
            m.frame.gs_base = address - ENTRY;
        }
        m.ram.write(address, &[1, 0xa5]).unwrap();
        m.frame.gpr[0] = 0x1234_ff77;
        let stack = m.frame.gpr[4];
        m.step(&mut t).unwrap();
        assert_eq!((m.rip, m.ram.read(address)), (ENTRY + 8, Ok([0, 0xa5])));
        assert_eq!(
            (m.frame.gpr[0], m.frame.cf, m.frame.gpr[4]),
            (0x1234_0177, 1, stack)
        );
    }
}

#[test]
fn i8042_status_and_data_are_open_bus_only_for_privileged_byte_reads() {
    let mut t = Translator::for_dispatch();
    let mut m = raw(&[0xec, 0xe4, 0x60]);
    m.frame.rflags = 0x247;
    m.frame.cf = 1;
    let before = 0x1234_5678_9abc_de00;
    m.frame.gpr[0] = before;
    for port in [0x64u16, 0x60] {
        m.frame.gpr[2] = u64::from(port);
        m.control.cpl = 3;
        assert_eq!(system(&mut m, &[0xec]), Err(Error::Privilege));
        m.control.cpl = 0;
        for op in [&[0xee][..], &[0xed], &[0x66, 0xed], &[0xef], &[0x66, 0xef]] {
            assert_eq!(system(&mut m, op), Err(Error::Port(port)));
        }
        for neighbor in [port - 1, port + 1] {
            assert_eq!(
                system(&mut m, &[0xe4, neighbor as u8]),
                Err(Error::Port(neighbor))
            );
        }
        assert_eq!(
            (m.rip, m.frame.gpr[0], m.frame.rflags),
            (ENTRY, before, 0x247)
        );
    }
    m.frame.gpr[2] = 0x64;
    // Linux bounds its flush when the output buffer bit stays set.
    for _ in 0..17 {
        m.rip = ENTRY;
        for next in [ENTRY + 1, ENTRY + 3] {
            m.frame.gpr[0] = before;
            m.step(&mut t).unwrap();
            assert_eq!(
                (m.rip, m.frame.gpr[0], m.frame.rflags),
                (next, before | 0xff, 0x247)
            );
        }
    }
}

#[test]
fn cs_relative_jumps_use_the_end_of_the_encoding_and_never_push_a_return() {
    let mut t = Translator::for_dispatch();
    for (code, target) in [
        (&[0x2e, 0xe9, 0x14, 0x95, 0x7f, 0][..], ENTRY + 6 + 0x7f9514),
        (&[0x2e, 0xe9, 0xfa, 0xff, 0xff, 0xff], ENTRY),
        (
            &[0x2e, 0xe9, 0xff, 0xff, 0xff, 0x7f],
            ENTRY + 6 + i32::MAX as u64,
        ),
        (
            &[0x2e, 0xe9, 0, 0, 0, 0x80],
            (ENTRY + 6).wrapping_sub(1 << 31),
        ),
        (&[0x2e, 0xeb, 0xfd], ENTRY),
        (&[0x2e, 0xeb, 0x80], ENTRY + 3 - 128),
        (&[0x2e, 0xeb, 0x7f], ENTRY + 3 + 127),
    ] {
        let mut m = raw(code);
        // If misclassified as CALL even a speculative push would fault.
        m.frame.gpr[RSP] = 0;
        m.frame.rflags = 0xac7;
        m.frame.cf = 1;
        let regs = m.frame.gpr;
        assert!(!crate::scalar::jit_safe(code, ENTRY));
        for _ in 0..2 {
            m.rip = ENTRY;
            m.step(&mut t).unwrap();
            assert_eq!(
                (m.rip, m.frame.gpr, m.frame.rflags, m.frame.cf),
                (target, regs, 0xac7, 1)
            );
        }
        assert_eq!(m.decoded.hits, 1);
    }
}

#[test]
fn cs_jump_refetches_displacement_and_obeys_page_permissions() {
    let mut t = Translator::for_dispatch();
    for code in [&[0x2e, 0xeb, 0][..], &[0x2e, 0xe9, 0, 0, 0, 0]] {
        let mut m = raw(&[]);
        let pc = 0x4000 - code.len() as u64;
        m.ram.write(0xb020, &[0; 8]).unwrap();
        m.rip = pc;
        m.ram.write(pc, code).unwrap();
        m.step(&mut t).unwrap();
        assert_eq!(m.rip, 0x4000);
        m.rip = pc;
        m.ram.write(pc + 2, &[4]).unwrap();
        m.step(&mut t).unwrap();
        assert_eq!(m.rip, 0x4004);
        assert_eq!(m.decoded.hits, 0);
        m.rip = pc + 1;
        m.ram.write(pc + 1, code).unwrap();
        for (nxe, fault) in [(false, 0), (true, 16)] {
            m.control.paging.set_nxe(nxe);
            assert_eq!(
                crate::scalar::step(&mut m, &mut t),
                Err(Error::PageFault(fault))
            );
            assert_eq!((m.rip, m.control.cr2), (pc + 1, 0x4000));
        }
    }
}

#[test]
fn cs_jump_does_not_admit_other_prefix_combinations() {
    let mut t = Translator::for_dispatch();
    for prefix in [0xf0, 0xf2, 0xf3, 0x66, 0x65] {
        let mut m = raw(&[0x2e, prefix, 0xe9, 1, 0, 0, 0]);
        assert_eq!(crate::scalar::step(&mut m, &mut t), Err(Error::Unsupported));
        assert_eq!(m.rip, ENTRY);
    }
}

#[test]
fn cs_jump_into_indirect_branch_thunk_restores_stack_and_uses_live_r8() {
    let mut t = Translator::for_dispatch();
    // Same control flow as the amd64 image, relocated to the test page.
    let mut m = raw(&[
        0x2e, 0xe9, 2, 0, 0, 0, 0xcc, 0xcc, // JMP +2
        0xe8, 1, 0, 0, 0, 0xcc, // CALL +1
        0x4c, 0x89, 4, 0x24, // MOV [RSP],R8
        0xe9, 1, 0, 0, 0, 0xcc, 0xc3, // JMP +1 and RET
    ]);
    m.frame.gpr[RSP] = 0xc008;
    for target in [ENTRY + 64, ENTRY + 80] {
        m.rip = ENTRY;
        m.frame.gpr[8] = target;
        for (rip, sp) in [
            (ENTRY + 8, 0xc008),
            (ENTRY + 14, 0xc000),
            (ENTRY + 18, 0xc000),
            (ENTRY + 24, 0xc000),
            (target, 0xc008),
        ] {
            m.step(&mut t).unwrap();
            assert_eq!((m.rip, m.frame.gpr[RSP]), (rip, sp));
            if rip == ENTRY + 14 {
                assert_eq!(m.ram.word(0xc000), Ok(ENTRY + 13));
            }
        }
        assert_eq!(m.ram.word(0xc000), Ok(target));
    }
}

#[test]
fn selector_verification_checks_type_cpl_rpl_and_only_changes_zf() {
    let mut t = Translator::for_dispatch();
    let mut m = raw(&[0x41, 15, 0, 0xe1, 0x41, 15, 0, 0xe9]); // VERR R9W, VERW R9W
    m.load_table(0x2800, false).unwrap();
    for (access, cpl, rpl, read, write) in [
        (0x92, 0, 0, true, true),
        (0x92, 0, 3, false, false),
        (0x92, 3, 0, false, false),
        (0xf0, 3, 3, true, false),
        (0xf6, 3, 3, true, true),
        (0x12, 0, 0, true, true),
        (0x9a, 0, 0, true, false),
        (0x9a, 3, 0, false, false),
        (0xf8, 3, 3, false, false),
        (0x9e, 3, 3, true, false),
        (0x9c, 3, 3, false, false),
        (0x89, 0, 0, false, false),
    ] {
        m.control.cpl = cpl;
        let desc = (access as u64) << 40;
        m.ram.write(GDT + 16, &desc.to_le_bytes()).unwrap();
        m.frame.gpr[9] = 0x8888_0000 | 16 | rpl;
        let regs = m.frame.gpr;
        m.rip = ENTRY;
        for (next, valid) in [(ENTRY + 4, read), (ENTRY + 8, write)] {
            m.frame.rflags = 0xa87 | (u64::from(!valid) << 6);
            m.frame.cf = 1;
            m.step(&mut t).unwrap();
            assert_eq!(
                (m.rip, m.frame.rflags, m.frame.cf),
                (next, 0xa87 | (u64::from(valid) << 6), 1)
            );
            assert_eq!(m.frame.gpr, regs);
            assert_eq!(m.ram.word(GDT + 16), Ok(desc));
        }
    }
}

#[test]
fn verw_rejects_invalid_selectors_without_fault_and_uses_local_index_zero() {
    let mut m = raw(&[15, 0, 0xe8]);
    m.load_table(0x2800, false).unwrap();
    let mut t = Translator::for_dispatch();
    for selector in [0, 1, 2, 3, 4, 56, 0xfff8] {
        m.rip = ENTRY;
        m.frame.rflags = 0x42;
        m.frame.gpr[0] = selector;
        m.step(&mut t).unwrap();
        assert_eq!((m.rip, m.frame.rflags), (ENTRY + 3, 2));
    }
    let descriptor = 0x8200_0000_0007u128 | (0xc000 << 16);
    m.ram.write(GDT + 40, &descriptor.to_le_bytes()).unwrap();
    m.ram
        .write(0xc000, &0x00cf_9200_0000_ffffu64.to_le_bytes())
        .unwrap();
    m.load_ldt(40).unwrap();
    for (selector, flags) in [(4, 0x42), (12, 2)] {
        m.rip = ENTRY;
        m.frame.gpr[0] = selector;
        m.step(&mut t).unwrap();
        assert_eq!((m.rip, m.frame.rflags), (ENTRY + 3, flags));
    }
}

#[test]
fn verw_rip_relative_reads_exactly_one_word_and_checks_instruction_boundary() {
    let mut t = Translator::for_dispatch();
    let mut m = raw(&[]);
    m.load_table(0x2800, false).unwrap();
    let pc = 0x3ff9;
    let code = [15, 0, 0x2d, 0xfe, 0xef, 0xff, 0xff]; // word at 0x2ffe
    m.ram.write(pc, &code).unwrap();
    m.ram.write(0x2ffe, &16u16.to_le_bytes()).unwrap();
    m.ram.write(0xb020, &[0; 8]).unwrap();
    m.rip = pc;
    m.frame.rflags = 2;
    m.step(&mut t).unwrap();
    assert_eq!((m.rip, m.frame.rflags), (0x4000, 0x42));
    m.rip = pc + 1;
    m.ram.write(pc + 1, &code).unwrap();
    m.control.paging.set_nxe(true);
    assert_eq!(instruction(&mut m), Err(Error::PageFault(16)));
    assert_eq!(
        (m.rip, m.control.cr2, m.frame.rflags),
        (pc + 1, 0x4000, 0x42)
    );
}

#[test]
fn verify_operand_and_descriptor_faults_are_distinct_and_restartable() {
    let mut m = raw(&[15, 0, 0x29]); // VERW [RCX]
    m.ram.write(0x2802, &0xdff0u64.to_le_bytes()).unwrap();
    m.load_table(0x2800, false).unwrap();
    m.control.cpl = 3;
    m.frame.rflags = 0x247;
    m.frame.cf = 1;
    m.frame.gpr[1] = 0x2fff;
    m.ram.write(0x2fff, &16u16.to_le_bytes()).unwrap();
    assert_eq!(system(&mut m, &[15, 0, 0x29]), Err(Error::PageFault(5)));
    assert_eq!(
        (m.rip, m.control.cr2, m.frame.rflags),
        (ENTRY, 0x3000, 0x247)
    );
    m.frame.gpr[1] = 0x2ffe;
    m.ram.write(0x2ffe, &16u16.to_le_bytes()).unwrap();
    assert_eq!(system(&mut m, &[15, 0, 0x29]), Err(Error::PageFault(0)));
    assert_eq!(
        (m.rip, m.control.cr2, m.frame.rflags),
        (ENTRY, 0xe000, 0x247)
    );
    m.ram.write(0xb070, &0xc003u64.to_le_bytes()).unwrap();
    m.ram
        .write(0xc000, &0x00cf_f000_0000_ffffu64.to_le_bytes())
        .unwrap();
    m.control.paging.flush();
    m.step(&mut Translator::for_dispatch()).unwrap();
    assert_eq!((m.rip, m.frame.rflags, m.frame.cf), (ENTRY + 3, 0x207, 1));
}

#[test]
fn addr32_call_in_long_mode_keeps_a_full_return_address_and_user_stack() {
    let mut t = Translator::for_dispatch();
    for displacement in [0x1a2bi32, -14] {
        let code = [&[0x67, 0xe8][..], &displacement.to_le_bytes()].concat();
        let mut m = raw(&code);
        m.frame.gpr[RSP] = 0xa800;
        m.control.cpl = 3;
        m.frame.rflags = 0x246;
        m.step(&mut t).unwrap();
        let next = ENTRY + 6;
        assert_eq!(
            (m.rip, m.frame.gpr[RSP], m.frame.rflags),
            (
                next.wrapping_add_signed(i64::from(displacement)),
                0xa7f8,
                0x246
            )
        );
        assert_eq!(m.ram.word(0xa7f8), Ok(next));
        m.rip = ENTRY;
        m.frame.gpr[RSP] = 0x4008;
        assert_eq!(
            crate::scalar::step(&mut m, &mut t),
            Err(Error::PageFault(7))
        );
        assert_eq!(
            (m.rip, m.control.cr2, m.frame.gpr[RSP]),
            (ENTRY, 0x4000, 0x4008)
        );
    }
}

#[test]
fn notrack_jump_uses_live_full_width_target_and_rechecks_code() {
    let mut t = Translator::for_dispatch();
    let mut m = raw(&[0x3e, 0xff, 0xe0]);
    m.control.cpl = 3;
    m.frame.rflags = 0x247;
    m.frame.cf = 1;
    m.frame.gpr[RSP] = USTACK;
    for target in [0x4a2fd8, 0x1_004a_2ff0] {
        m.rip = ENTRY;
        m.frame.gpr[0] = target;
        m.step(&mut t).unwrap();
        assert_eq!(
            (m.rip, m.frame.gpr[RSP], m.frame.rflags, m.frame.cf),
            (target, USTACK, 0x247, 1)
        );
    }
    assert_eq!(m.decoded.hits, 1);
    m.rip = ENTRY;
    m.ram.write(ENTRY, &[0x3e, 0x41, 0xff, 0xe0]).unwrap();
    m.frame.gpr[8] = 0x7030;
    m.step(&mut t).unwrap();
    assert_eq!(m.rip, 0x7030);
    m.rip = ENTRY;
    m.ram.write(ENTRY, &[0xf0, 0xff, 0xe0]).unwrap();
    assert_eq!(m.step(&mut t), Err(Error::Unsupported));
    assert_eq!((m.rip, m.decoded.hits), (ENTRY, 1));
}

#[test]
fn notrack_call_includes_prefix_in_return_and_uses_old_stack() {
    let mut t = Translator::for_dispatch();
    for code in [&[0x3e, 0xff, 0xd4][..], &[0x3e, 0xff, 0x14, 0x24]] {
        let mut m = raw(code);
        m.control.cpl = 3;
        m.frame.gpr[RSP] = USTACK;
        m.ram
            .write(USTACK, &0x1_0000_2200u64.to_le_bytes())
            .unwrap();
        m.step(&mut t).unwrap();
        let target = if code.len() == 3 {
            USTACK
        } else {
            0x1_0000_2200
        };
        assert_eq!((m.rip, m.frame.gpr[RSP]), (target, USTACK - 8));
        assert_eq!(m.ram.word(USTACK - 8), Ok(ENTRY + code.len() as u64));
    }
}

#[test]
fn notrack_indirect_target_and_stack_faults_do_not_commit() {
    let mut t = Translator::for_dispatch();
    for op in [0x15, 0x25] {
        let mut m = raw(&[0x3e, 0xff, op, 0xf9, 0x1f, 0, 0]); // [RIP+0x1ff9] at 0x4000
        m.control.cpl = 3;
        m.frame.gpr[RSP] = USTACK;
        assert_eq!(
            crate::scalar::step(&mut m, &mut t),
            Err(Error::PageFault(5))
        );
        assert_eq!(
            (m.rip, m.control.cr2, m.frame.gpr[RSP]),
            (ENTRY, 0x4000, USTACK)
        );
        assert_eq!(m.ram.word(USTACK - 8), Ok(0));
        m.control.cpl = 0;
        m.ram
            .write(0x4000, &0x1_0000_4200u64.to_le_bytes())
            .unwrap();
        m.step(&mut t).unwrap();
        assert_eq!(m.rip, 0x1_0000_4200);
        assert_eq!(
            m.ram.word(USTACK - 8),
            Ok(if op == 0x15 { ENTRY + 7 } else { 0 })
        );
    }
    let mut m = raw(&[0x3e, 0x41, 0xff, 0xd1]);
    m.control.cpl = 3;
    m.frame.gpr[RSP] = 0x4008;
    m.frame.gpr[9] = 0x2800;
    assert_eq!(
        crate::scalar::step(&mut m, &mut t),
        Err(Error::PageFault(7))
    );
    assert_eq!(
        (m.rip, m.control.cr2, m.frame.gpr[RSP]),
        (ENTRY, 0x4000, 0x4008)
    );
    m.frame.gpr[RSP] = USTACK;
    m.step(&mut t).unwrap();
    assert_eq!((m.rip, m.ram.word(USTACK - 8)), (0x2800, Ok(ENTRY + 4)));
}

#[test]
fn syscall_push_uses_the_live_gs_base_only_on_the_read() {
    let mut t = Translator::for_dispatch();
    let code = [0x65, 0xff, 0x35, 0x60, 0xdf, 0xf1, 2];
    assert!(!crate::scalar::jit_safe(&code, ENTRY));
    let mut m = raw(&code);
    m.frame.rflags = 0xad7;
    m.frame.cf = 1;
    m.frame.gpr[RSP] = KSTACK;
    for (addr, word) in [(0x3a00u64, 0x7fff_f123_4000u64), (0x31a0, 0xffaa)] {
        m.rip = ENTRY;
        m.frame.gs_base = addr.wrapping_sub(ENTRY + 7 + 0x2f1df60);
        m.ram.write(addr, &word.to_le_bytes()).unwrap();
        let old = m.frame.gpr[RSP];
        assert_eq!(m.step(&mut t), Ok(crate::cpu::Step::System));
        assert_eq!(
            (m.rip, m.frame.gpr[RSP], m.frame.rflags, m.frame.cf),
            (ENTRY + 7, old - 8, 0xad7, 1)
        );
        assert_eq!(m.ram.word(old - 8), Ok(word));
    }
    assert_eq!(m.decoded.hits, 1);
}

#[test]
fn segment_push_samples_rsp_first_and_faults_before_committing_the_stack() {
    let mut t = Translator::for_dispatch();
    for prefix in [0x64, 0x65] {
        let mut m = raw(&[prefix, 0x41, 0xff, 0x74, 0x24, 8]); // push [r12+8]
        m.control.cpl = 3;
        m.frame.gpr[12] = 0x1f8;
        m.frame.gpr[RSP] = 0x4008;
        m.frame.fs_base = 0x3e00;
        m.frame.gs_base = 0x3e00;
        let before = m.ram.word(0x4000);
        assert_eq!(
            crate::scalar::step(&mut m, &mut t),
            Err(Error::PageFault(5))
        );
        assert_eq!(
            (m.rip, m.control.cr2, m.frame.gpr[RSP]),
            (ENTRY, 0x4000, 0x4008)
        );
        if prefix == 0x64 {
            m.frame.fs_base = 0x2600;
        } else {
            m.frame.gs_base = 0x2600;
        }
        m.ram
            .write(0x2800, &0x1122_3344_5566_7788u64.to_le_bytes())
            .unwrap();
        assert_eq!(
            crate::scalar::step(&mut m, &mut t),
            Err(Error::PageFault(7))
        );
        assert_eq!(
            (m.rip, m.control.cr2, m.frame.gpr[RSP]),
            (ENTRY, 0x4000, 0x4008)
        );
        assert_eq!(m.ram.word(0x4000), before);
        m.frame.gpr[RSP] = USTACK;
        m.step(&mut t).unwrap();
        assert_eq!(m.ram.word(USTACK - 8), Ok(0x1122_3344_5566_7788));
        m.ram.write(ENTRY, &[prefix, 0xff, 0x34, 0x24]).unwrap();
        m.rip = ENTRY;
        m.frame.gpr[RSP] = 0xa408;
        m.frame.fs_base = 0x100;
        m.frame.gs_base = 0x100;
        m.ram.write(0xa508, &0xfeedu64.to_le_bytes()).unwrap();
        m.step(&mut t).unwrap();
        assert_eq!(
            (m.rip, m.frame.gpr[RSP], m.ram.word(0xa400)),
            (ENTRY + 4, 0xa400, Ok(0xfeed))
        );
    }
}

#[test]
fn segmented_push_rejects_size_override_and_register_encoding() {
    let mut t = Translator::for_dispatch();
    for code in [
        &[0x65, 0x66, 0xff, 0x33][..],
        &[0x64, 0xff, 0xf3],
        &[0x65, 0xff, 0x13],
        &[0xf0, 0xff, 0x33],
    ] {
        let mut m = raw(code);
        assert_eq!(crate::scalar::step(&mut m, &mut t), Err(Error::Unsupported));
        assert_eq!(m.rip, ENTRY);
    }
}

#[test]
fn busybox_bnd_jump_reads_the_relocated_pointer_every_time() {
    let mut m = Machine::new(8 << 20);
    for (addr, pte) in [
        (0, 0x1007u64),
        (0x1000, 0x2007),
        (0x2010, 0x400085),
        (0x2018, 0x600087),
    ] {
        m.ram.write(addr, &pte.to_le_bytes()).unwrap();
    }
    let mut t = Translator::for_dispatch();
    let code = [0xf2, 0xff, 0x25, 0x6d, 0x2c, 0x21, 0];
    m.ram.write(0x401284, &code).unwrap();
    m.control.cpl = 3;
    m.frame.gpr[RSP] = 0x7ff800;
    m.frame.rflags = 0xad7;
    m.frame.cf = 1;
    for addr in [0x401fd0u64, 0x1_0000_2020] {
        m.rip = 0x401284;
        m.ram.write(0x613ef8, &addr.to_le_bytes()).unwrap();
        m.step(&mut t).unwrap();
        assert_eq!(
            (m.rip, m.frame.gpr[RSP], m.frame.rflags, m.frame.cf),
            (addr, 0x7ff800, 0xad7, 1)
        );
    }
    assert_eq!(m.decoded.hits, 1);
    m.rip = 0x401284;
    m.ram.write(0x2018, &0x600083u64.to_le_bytes()).unwrap();
    m.control.paging.flush();
    assert_eq!(
        crate::scalar::cached_step(&mut m, &mut t),
        Err(Error::PageFault(5))
    );
    assert_eq!((m.control.cr2, m.rip), (0x613ef8, 0x401284));
}

#[test]
fn bnd_call_uses_full_length_and_restarts_when_the_stack_is_denied() {
    let mut t = Translator::for_dispatch();
    let mut m = raw(&[0xf2, 0x41, 0xff, 0xd0]);
    m.control.cpl = 3;
    m.frame.gpr[8] = 0x1_0000_3100;
    m.frame.gpr[RSP] = 0x4008;
    assert_eq!(
        crate::scalar::step(&mut m, &mut t),
        Err(Error::PageFault(7))
    );
    assert_eq!(
        (m.rip, m.frame.gpr[RSP], m.control.cr2),
        (ENTRY, 0x4008, 0x4000)
    );
    m.frame.gpr[RSP] = USTACK;
    m.step(&mut t).unwrap();
    assert_eq!(
        (m.rip, m.ram.word(USTACK - 8)),
        (0x1_0000_3100, Ok(ENTRY + 4))
    );
    for code in [
        &[0xf2, 0xff, 0x03][..],
        &[0xf2, 0xfd],
        &[0xf2, 0xff, 0xf0],
        &[0xf2, 0xff, 0x1b],
        &[0xf2, 0xff, 0x2b],
        &[0xf2, 0x66, 0xff, 0xe1],
        &[0xf2, 0xff, 0x0b],
    ] {
        let mut bad = raw(code);
        assert_eq!(
            crate::scalar::step(&mut bad, &mut t),
            Err(Error::Unsupported),
            "{code:x?}"
        );
        assert_eq!(bad.rip, ENTRY);
    }
}

#[test]
fn rdtsc_reads_guest_cycles_across_low_word_wrap_without_clobbering_flags() {
    let mut m = raw(&[0x0f, 0x31, 0x0f, 0x31]);
    let mut t = Translator::for_dispatch();
    m.cycles = 0x1234_5678_ffff_ffff;
    m.frame.gpr[0] = u64::MAX;
    m.frame.gpr[2] = u64::MAX;
    m.frame.rflags = 0x47;
    m.frame.cf = 1;
    for (pc, high, low) in [
        (ENTRY + 2, 0x1234_5678, 0xffff_ffff),
        (ENTRY + 4, 0x1234_5679, 0),
    ] {
        assert_eq!(m.step(&mut t), Ok(Step::System));
        assert_eq!((m.rip, m.frame.gpr[2], m.frame.gpr[0]), (pc, high, low));
        assert_eq!((m.frame.rflags, m.frame.cf), (0x47, 1));
    }
}

#[test]
fn rdtsc_obeys_cr4_tsd_before_committing_user_registers() {
    let mut m = raw(&[]);
    let code = [15, 0x31];
    let cr4 = m.control.paging.read(4);
    m.cycles = 10;
    m.control.paging.write(4, cr4 | 4).unwrap();
    m.frame.gpr[0] = 77;
    m.frame.gpr[2] = 88;
    m.control.cpl = 3;
    assert_eq!(system(&mut m, &code), Err(Error::Privilege));
    assert_eq!((m.rip, m.frame.gpr[0], m.frame.gpr[2]), (ENTRY, 77, 88));
    m.control.cpl = 0;
    system(&mut m, &code).unwrap();
    assert_eq!(m.frame.gpr[0], 10);
    m.control.paging.write(4, cr4).unwrap();
    m.cycles = 123;
    m.control.cpl = 3;
    system(&mut m, &code).unwrap();
    assert_eq!((m.rip, m.frame.gpr[0], m.frame.gpr[2]), (ENTRY + 4, 123, 0));
}

#[test]
fn scalar_table_lookup_with_shifts_and_partial_stores() {
    // Indexed byte loads and shifts in the initrd unpacker, with private test data.
    let code = [
        0x44, 0x89, 0xd1, // mov ecx,r10d
        0x4c, 0x89, 0xed, // mov rbp,r13
        0x48, 0xd3, 0xe5, // shl rbp,cl
        0x89, 0xc1, // mov ecx,eax
        0x48, 0xd3, 0xed, // shr rbp,cl
        0x48, 0x8d, 0x2c, 0x6a, // lea rbp,[rdx+rbp*2]
        0x0f, 0xb6, 0x4d, 1, // movzx ecx,byte [rbp+1]
        0x0f, 0xb6, 0x6d, 0, // movzx ebp,byte [rbp]
        0x44, 0x01, 0xd5, // add ebp,r10d
        0x41, 0x88, 0x4f, 2, // mov [r15+2],cl
    ];
    let mut m = raw(&code);
    let mut t = Translator::for_dispatch();
    let table: Vec<_> = (0..512).map(|i| (i * 71 + 101) as u8).collect();
    m.ram.write(0x4000, &table).unwrap();
    m.ram.write(0x5000, &[0x55; 4]).unwrap();
    m.frame.gpr[0] = 56;
    m.frame.gpr[2] = 0x4000;
    m.frame.gpr[15] = 0x5000;
    let rounds = if std::env::var_os("PRISMA_LAB_SCALAR_BENCH").is_some() {
        500_000
    } else {
        256
    };
    let start = std::time::Instant::now();
    for i in 0u64..rounds {
        m.rip = ENTRY;
        let value = i.wrapping_mul(0x9e3779b97f4a7c15);
        m.frame.gpr[13] = value;
        m.frame.gpr[10] = i & 127;
        for _ in 0..10 {
            m.step(&mut t).unwrap();
        }
        let index = ((value.wrapping_shl(i as u32) >> 56) * 2) as usize;
        assert_eq!(m.rip, ENTRY + code.len() as u64);
        assert_eq!(m.frame.gpr[5], u64::from(table[index]) + (i & 127));
        assert_eq!(m.frame.gpr[1], u64::from(table[index + 1]));
        assert_eq!(
            m.ram.read::<4>(0x5000).unwrap(),
            [0x55, 0x55, table[index + 1], 0x55]
        );
        assert_eq!(m.frame.rflags & 1, 0);
        assert_eq!(m.frame.cf, 0);
    }
    if rounds > 256 {
        eprintln!("scalar table {} ns", start.elapsed().as_nanos());
    }
}

#[test]
fn addr32_lea_wraps_without_memory_or_flag_changes() {
    let mut t = Translator::for_dispatch();
    for scalar in [true, false] {
        if !scalar && !cfg!(target_arch = "aarch64") {
            continue;
        }
        let mut m = raw(&[]);
        m.interpret_only = scalar;
        m.control.cpl = 3;
        m.frame.gpr[1] = 0xffff_1234_0000_0000;
        m.frame.gpr[8] = 0x1234_0000_ffff_ffff;
        m.frame.gpr[9] = 0xffff_fffe_4000_0001;
        for (code, want) in [
            (&[0x67, 0x8d, 0x51, 0xff][..], 0xffff_ffff),
            (&[0x67, 0x8d, 0x51, 0x01], 1),
            (&[0x67, 0x48, 0x8d, 0x51, 0xff], 0xffff_ffff),
            (&[0x67, 0x4b, 0x8d, 0x54, 0x88, 1], 4),
            (&[0x67, 0x48, 0x8d, 0x15, 0xf0, 0xff, 0xff, 0xff], ENTRY - 8),
            (
                &[0x67, 0x48, 0x8d, 0x14, 0x25, 0xff, 0xff, 0xff, 0xff],
                0xffff_ffff,
            ),
        ] {
            m.ram.write(ENTRY, code).unwrap();
            for _ in 0..2 {
                m.rip = ENTRY;
                m.frame.gpr[2] = u64::MAX;
                m.frame.rflags = 0xad7;
                m.frame.cf = 1;
                let step = m.step(&mut t).unwrap();
                assert_eq!(
                    step,
                    if scalar {
                        Step::System
                    } else {
                        Step::Translated
                    }
                );
                assert_eq!(
                    (m.frame.gpr[2], m.rip, m.frame.rflags, m.frame.cf),
                    (want, ENTRY + code.len() as u64, 0xad7, 1)
                );
            }
        }
    }
}

#[test]
fn rex_b_xchg_preserves_flags_and_feeds_unsigned_division() {
    let mut t = Translator::for_dispatch();
    for scalar in [true, false] {
        if !scalar && !cfg!(target_arch = "aarch64") {
            continue;
        }
        let mut m = raw(&[]);
        m.interpret_only = scalar;
        m.control.cpl = 3;
        for (code, rax, r8) in [
            (&[0x41, 0x90][..], 0x9876_5432, 0x1234_5678),
            (&[0x49, 0x90], 0xabcd_0123_9876_5432, 0x5555_aaaa_1234_5678),
            (
                &[0x66, 0x41, 0x90],
                0x5555_aaaa_1234_5432,
                0xabcd_0123_9876_5678,
            ),
        ] {
            m.ram.write(ENTRY, code).unwrap();
            for _ in 0..2 {
                m.rip = ENTRY;
                m.frame.gpr[0] = 0x5555_aaaa_1234_5678;
                m.frame.gpr[8] = 0xabcd_0123_9876_5432;
                m.frame.rflags = 0xad7;
                m.frame.cf = 1;
                let step = m.step(&mut t).unwrap();
                assert_eq!(
                    step,
                    if scalar {
                        Step::System
                    } else {
                        Step::Translated
                    }
                );
                assert_eq!((m.frame.gpr[0], m.frame.gpr[8]), (rax, r8));
                assert_eq!(
                    (m.rip, m.frame.rflags, m.frame.cf),
                    (ENTRY + code.len() as u64, 0xad7, 1)
                );
            }
        }
        m.ram
            .write(ENTRY, &[0x41, 0x90, 0x31, 0xd2, 0xf7, 0xf1])
            .unwrap();
        m.rip = ENTRY;
        m.frame.gpr[8] = 3_000_000_007;
        m.frame.gpr[1] = 1_000_000_000;
        for _ in 0..3 {
            m.step(&mut t).unwrap();
        }
        assert_eq!((m.rip, m.frame.gpr[0], m.frame.gpr[2]), (ENTRY + 6, 3, 7));
    }
}

#[test]
fn rip_byte_update_checks_write_permission_and_retries_exact_address() {
    let mut t = Translator::for_dispatch();
    let mut m = raw(&[]);
    m.control.cpl = 3;
    for (mr, initial, expected) in [(5, 255, 0), (13, 0, 255)] {
        let mut code = vec![0xfe, mr];
        code.extend_from_slice(&((0x4001i64 - ENTRY as i64 - 6) as i32).to_le_bytes());
        m.ram.write(ENTRY, &code).unwrap();
        m.ram.write(0x4000, &[42, initial, 24]).unwrap();
        m.ram.write(0xb020, &0x4005u64.to_le_bytes()).unwrap();
        m.control.paging.flush();
        m.rip = ENTRY;
        m.frame.rflags = 0x207;
        m.frame.cf = 1;
        assert_eq!(
            crate::scalar::step(&mut m, &mut t),
            Err(Error::PageFault(7))
        );
        assert_eq!(
            (m.rip, m.frame.rflags, m.control.cr2),
            (ENTRY, 0x207, 0x4001)
        );
        assert_eq!(m.ram.read::<3>(0x4000).unwrap(), [42, initial, 24]);
        m.ram.write(0xb020, &0x4007u64.to_le_bytes()).unwrap();
        m.control.paging.flush();
        m.step(&mut t).unwrap();
        assert_eq!((m.rip, m.frame.rflags & 1, m.frame.cf), (ENTRY + 6, 1, 1));
        assert_eq!(m.ram.read::<3>(0x4000).unwrap(), [42, expected, 24]);
    }
}
