use super::*;
use prisma_ir::FenceKind;

fn guest(code: &[u8]) -> Machine {
    let mut m = paged_image().unwrap();
    m.control.paging.write(4, 0x620).unwrap();
    m.rip = ENTRY;
    m.ram.write(ENTRY, code).unwrap();
    m.interpret_only = !cfg!(target_arch = "aarch64");
    m
}

fn preferred_step() -> Step {
    if cfg!(target_arch = "aarch64") {
        Step::Translated
    } else {
        Step::System
    }
}

#[test]
fn fence_aliases_serialize_and_translate_to_the_correct_arm_barriers() {
    let mut t = Translator::for_dispatch();
    for mr in 0xe8..=0xff {
        let (kind, words): (_, &[u32]) = match mr {
            0xe8..=0xef => (FenceKind::Lfence, &[0xd5033f9f, 0xd5033fdf]),
            0xf0..=0xf7 => (FenceKind::Mfence, &[0xd5033bbf]),
            _ => (FenceKind::Sfence, &[0xd5033abf]),
        };
        let code = [15, 0xae, mr];
        assert!(crate::scalar::jit_safe(&code, ENTRY));
        let (block, end) = t.translate_dispatch_instruction(ENTRY, &code).unwrap();
        let expected: Vec<u8> = words.iter().flat_map(|x| x.to_le_bytes()).collect();
        assert!(!end);
        assert_eq!(block.guest_bytes, 3);
        assert!(
            block.code.windows(expected.len()).any(|w| w == expected),
            "{mr:x} {:x?}",
            block.code
        );
        for reference in [true, !cfg!(target_arch = "aarch64")] {
            let mut m = guest(&code);
            m.interpret_only = reference;
            // Fences have no register operands and do not consult TS/EM or OSFXSR.
            m.control.paging.write(0, 0x8001001d).unwrap();
            m.control.paging.write(4, 32).unwrap();
            m.frame.rflags = 0xad7;
            m.frame.cf = 1;
            m.frame.gpr[0] = u64::MAX;
            let before = m.frame.gpr;
            let state = m.fpu.clone();
            for cpl in [0, 3] {
                m.control.cpl = cpl;
                m.rip = ENTRY;
                assert_eq!(
                    m.step(&mut t),
                    Ok(if reference {
                        Step::System
                    } else {
                        Step::Translated
                    })
                );
                assert_eq!((m.rip, m.frame.rflags, m.frame.cf), (ENTRY + 3, 0xad7, 1));
                assert_eq!(m.frame.gpr, before);
                assert_eq!(m.fpu, state);
                assert_eq!(m.first_fence, Some((ENTRY, kind)));
            }
            assert_eq!((m.fences, m.decoded.hits), (2, 1));
        }
    }
}

#[test]
fn linux_text_replacement_never_reuses_nop_or_stale_fence() {
    let mut t = Translator::for_dispatch();
    let mut m = guest(&[0x90, 0x90, 0x90, 0x2e]);
    m.step(&mut t).unwrap();
    assert_eq!(m.rip, ENTRY + 1);
    m.ram.write(ENTRY, &[15, 0xae, 0xe8, 0x2e]).unwrap();
    m.rip = ENTRY;
    assert_eq!(m.step(&mut t), Ok(preferred_step()));
    assert_eq!(m.rip, ENTRY + 3);
    assert_eq!(m.first_fence, Some((ENTRY, FenceKind::Lfence)));
    m.ram.write(ENTRY + 2, &[0xf0]).unwrap();
    m.rip = ENTRY;
    assert_eq!(m.step(&mut t), Ok(preferred_step()));
    assert_eq!((m.fences, m.decoded.hits), (2, 0));
    if cfg!(target_arch = "aarch64") {
        assert_eq!(m.cache.changes, 1);
    }
    m.rip = ENTRY;
    m.control.paging.set_nxe(true);
    m.ram
        .write(0xb010, &((1u64 << 63) | 0x2007).to_le_bytes())
        .unwrap();
    m.control.paging.flush();
    assert_eq!(
        crate::scalar::cached_step(&mut m, &mut t),
        Err(Error::PageFault(17))
    );
    assert_eq!((m.rip, m.fences), (ENTRY, 2));
}

#[test]
fn register_xor_and_paddd_match_reference_for_upper_and_aliased_registers() {
    let mut t = Translator::for_dispatch();
    for code in [
        &[15, 0x57, 0xc1][..],
        &[0x66, 15, 0xef, 0xc1],
        &[0x66, 0x45, 15, 0xef, 0xf8],
        &[0x66, 15, 0xfe, 0xc1],
        &[0x66, 0x45, 15, 0xfe, 0xf8],
        &[0x66, 15, 0xef, 0xc0],
    ] {
        let (dst, src) = if code.len() == 5 {
            (15, 8)
        } else {
            (0, usize::from(code.last() == Some(&0xc1)))
        };
        let mut m = guest(code);
        m.frame.rflags = 0xad7;
        m.frame.cf = 1;
        let initial = [
            0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0xfe, 0xff, 0xff, 0x7f, 4, 3, 2, 1,
        ];
        let rhs = [1, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 5, 0, 0, 0, 0, 0, 0, 0];
        let added = [
            0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 3, 0, 0, 0x80, 4, 3, 2, 1,
        ];
        let expected = if code.contains(&0xfe) {
            added
        } else if dst == src {
            [0; 16]
        } else {
            std::array::from_fn(|i| initial[i] ^ rhs[i])
        };
        for reference in [true, !cfg!(target_arch = "aarch64")] {
            m.interpret_only = reference;
            m.rip = ENTRY;
            assert!(m.frame.set_xmm(src, rhs));
            assert!(m.frame.set_xmm(dst, initial));
            let regs = m.frame.gpr;
            assert_eq!(
                m.step(&mut t),
                Ok(if reference {
                    Step::System
                } else {
                    Step::Translated
                }),
                "{code:x?}"
            );
            assert_eq!(m.frame.xmm(dst), Some(expected), "{code:x?}");
            if src != dst {
                assert_eq!(m.frame.xmm(src), Some(rhs));
            }
            assert_eq!(m.frame.gpr, regs);
            assert_eq!(
                (m.rip, m.frame.rflags, m.frame.cf),
                (ENTRY + code.len() as u64, 0xad7, 1)
            );
        }
    }
}

#[test]
fn xmm_memory_stays_in_the_mmu_even_with_rex_sib_and_rip() {
    let mut t = Translator::for_dispatch();
    let data = std::array::from_fn::<_, 16, _>(|i| i as u8 + 3);
    for (load, store, addr) in [
        (&[15, 0x10, 3][..], &[15, 0x11, 3][..], 0xcffe),
        (&[15, 0x28, 3], &[15, 0x29, 3], 0xcff0),
        (&[0x66, 15, 0x6f, 3], &[0x66, 15, 0x7f, 3], 0xcff0),
        (&[0xf3, 15, 0x6f, 3], &[0xf3, 15, 0x7f, 3], 0xcffd),
    ] {
        for code in [load, store] {
            assert!(!crate::scalar::jit_safe(code, ENTRY));
        }
        let mut m = guest(&[load, store].concat());
        m.frame.gpr[3] = addr;
        m.ram.write(addr, &data).unwrap();
        assert_eq!(m.step(&mut t), Ok(Step::System));
        assert_eq!(m.frame.xmm(0), Some(data));
        m.frame.gpr[3] = addr - 32;
        assert_eq!(m.step(&mut t), Ok(Step::System));
        assert_eq!(m.ram.read::<16>(addr - 32), Ok(data));
        assert_eq!(m.rip, ENTRY + (load.len() + store.len()) as u64);
    }
    let mut m = guest(&[
        0xf3, 0x47, 15, 0x6f, 0x44, 0xa5, 0x10, 15, 0x10, 5, 0xf2, 0x9f, 0, 0,
    ]);
    m.frame.gpr[13] = 0xbfe0;
    m.frame.gpr[12] = 4;
    m.ram.write(0xc000, &data).unwrap();
    for reg in [8, 0] {
        assert_eq!(m.step(&mut t), Ok(Step::System));
        assert_eq!(m.frame.xmm(reg), Some(data));
    }
}

#[test]
fn xmm_memory_fault_is_atomic_and_retry_revalidates_the_second_page() {
    let mut t = Translator::for_dispatch();
    for store in [true, false] {
        let mut m = guest(&[0xf3, 15, if store { 0x7f } else { 0x6f }, 3]);
        m.frame.gpr[3] = 0xcffa;
        m.frame.set_xmm(0, [0x55; 16]);
        m.ram.write(0xcffa, &[0x66; 16]).unwrap();
        m.ram
            .write(0xb068, &(if store { 0xd001u64 } else { 0 }).to_le_bytes())
            .unwrap();
        assert_eq!(
            crate::scalar::step(&mut m, &mut t),
            Err(Error::PageFault(if store { 3 } else { 0 }))
        );
        assert_eq!((m.control.cr2, m.rip), (0xd000, ENTRY));
        assert_eq!(m.frame.xmm(0), Some([0x55; 16]));
        assert_eq!(m.ram.read::<16>(0xcffa), Ok([0x66; 16]));
        m.ram.write(0xb068, &0xd003u64.to_le_bytes()).unwrap();
        m.control.paging.flush();
        assert_eq!(m.step(&mut t), Ok(Step::System));
        assert_eq!(m.ram.read::<16>(0xcffa), Ok(m.frame.xmm(0).unwrap()));
        assert_eq!(m.decoded.hits, 1);
    }
}

#[test]
fn sse_control_faults_are_precise_even_on_a_cached_instruction() {
    let mut t = Translator::for_dispatch();
    for (cr0, cr4, event, vector) in [
        (0, 32, Event::InvalidOpcode, 6),
        (4, 0x620, Event::InvalidOpcode, 6),
        (8, 0x620, Event::DeviceUnavailable, 7),
    ] {
        let mut m = guest(&[0x66, 15, 0xef, 0xc1]);
        m.load_table(0x2800, false).unwrap();
        m.load_table(0x2810, true).unwrap();
        m.ram.write(IDT + 16 * vector, &gate(IRQ)).unwrap();
        assert_eq!(m.step(&mut t), Ok(preferred_step()));
        m.rip = ENTRY;
        m.frame.set_xmm(0, [0x55; 16]);
        m.frame.set_xmm(1, [0xff; 16]);
        m.control.paging.write(0, 0x80010011 | cr0).unwrap();
        m.control.paging.write(4, cr4).unwrap();
        assert_eq!(m.step(&mut t), Ok(Step::Exception(event)));
        assert_eq!((m.rip, m.decoded.hits), (IRQ, 1));
        assert_eq!(m.ram.word(m.frame.gpr[RSP]), Ok(ENTRY));
        assert_eq!(m.frame.xmm(0), Some([0x55; 16]));
        assert_eq!(m.frame.xmm(1), Some([0xff; 16]));
    }
}

#[test]
fn unaligned_sse_operands_do_not_commit_on_gp() {
    let mut t = Translator::for_dispatch();
    for code in [
        &[15, 0x28, 3][..],
        &[15, 0x29, 3],
        &[15, 0x57, 3],
        &[0x66, 15, 0xef, 3],
        &[0x66, 15, 0xfe, 3],
        &[0x66, 15, 0x6f, 3],
        &[0x66, 15, 0x7f, 3],
    ] {
        let mut m = guest(code);
        m.frame.gpr[3] = 0xc001;
        m.frame.set_xmm(0, [0x11; 16]);
        m.ram.write(0xc001, &[0xff; 16]).unwrap();
        assert_eq!(
            crate::scalar::step(&mut m, &mut t),
            Err(Error::Control(Fault::Protection))
        );
        assert_eq!((m.rip, m.control.cr2), (ENTRY, 0));
        assert_eq!(m.frame.xmm(0), Some([0x11; 16]));
        assert_eq!(m.ram.read::<16>(0xc001), Ok([0xff; 16]));
    }
}

#[test]
fn mxcsr_roundtrips_without_16byte_alignment_and_rejects_reserved_bits() {
    let mut m = guest(&[15, 0xae, 0x13, 15, 0xae, 0x1b, 15, 0xae, 3]);
    let mut t = Translator::for_dispatch();
    let before = m.fpu.clone();
    m.frame.gpr[3] = 0xcffe;
    for invalid in [0x40u32, 0x10000, u32::MAX] {
        m.ram.write(0xcffe, &invalid.to_le_bytes()).unwrap();
        assert_eq!(
            system(&mut m, &[15, 0xae, 0x13]),
            Err(Error::Control(Fault::Protection))
        );
        assert_eq!(m.fpu, before);
        assert_eq!(m.rip, ENTRY);
    }
    let value = 0x5fa1u32.to_le_bytes();
    m.ram.write(0xcffe, &value).unwrap();
    for address in [0xcffe, 0xc101, 0xc200] {
        m.frame.gpr[3] = address;
        assert_eq!(m.step(&mut t), Ok(Step::System));
    }
    assert_eq!(m.ram.read::<4>(0xc101), Ok(value));
    assert_eq!(m.ram.read::<4>(0xc218), Ok(value));
    m.control.paging.write(0, 0x8001_0015).unwrap();
    assert_eq!(system(&mut m, &[15, 0xae, 0x13]), Err(Error::InvalidOpcode));
    m.control.paging.write(0, 0x8001_0019).unwrap();
    assert_eq!(
        system(&mut m, &[15, 0xae, 0x1b]),
        Err(Error::DeviceUnavailable)
    );
}

#[test]
fn fences_fetch_exactly_three_bytes_without_aliasing_fxsave() {
    let mut t = Translator::for_dispatch();
    let mut m = guest(&[]);
    m.ram.write(0xb018, &0u64.to_le_bytes()).unwrap();
    m.rip = 0x2ffd;
    m.ram.write(m.rip, &[15, 0xae, 0xe8]).unwrap();
    assert_eq!(m.step(&mut t), Ok(preferred_step()));
    assert_eq!(m.rip, 0x3000);
    m.rip = 0x2ffe;
    m.ram.write(m.rip, &[15, 0xae]).unwrap();
    assert!(matches!(instruction(&mut m), Err(Error::PageFault(_))));
    assert_eq!((m.rip, m.control.cr2, m.fences), (0x2ffe, 0x3000, 1));
    for bytes in [
        &[15, 0xae, 0][..],
        &[15, 0xae, 8],
        &[15, 0xae, 0x10],
        &[15, 0xae, 0x18],
        &[0xf0, 15, 0xae, 0xe8],
        &[15, 0xae, 0xe8, 0x90],
    ] {
        assert!(!crate::scalar::jit_safe(bytes, ENTRY));
    }
}

#[cfg(target_arch = "x86_64")]
#[test]
fn compare_xmm_integer_lanes_against_native_sse2() {
    use std::arch::x86_64::{_mm_add_epi32, _mm_loadu_si128, _mm_storeu_si128, _mm_xor_si128};
    let mut t = Translator::for_dispatch();
    let mut seed = 0xb617_cafe_u32;
    let mut bytes = || {
        std::array::from_fn::<_, 16, _>(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 24) as u8
        })
    };
    for op in [0xef, 0xfe] {
        for memory in [false, true] {
            let mut m = guest(&[0x66, 15, op, if memory { 3 } else { 0xc1 }]);
            m.frame.gpr[3] = 0xc000;
            for _ in 0..128 {
                let a = bytes();
                let b = bytes();
                let mut expected = [0u8; 16];
                // SAFETY: unaligned accesses span exactly one 16-byte array each.
                // SSE2 is guaranteed on x86-64. Only local data reaches these intrinsics.
                unsafe {
                    let lhs = _mm_loadu_si128(a.as_ptr().cast());
                    let rhs = _mm_loadu_si128(b.as_ptr().cast());
                    let out = if op == 0xfe {
                        _mm_add_epi32(lhs, rhs)
                    } else {
                        _mm_xor_si128(lhs, rhs)
                    };
                    _mm_storeu_si128(expected.as_mut_ptr().cast(), out);
                }
                m.rip = ENTRY;
                assert!(m.frame.set_xmm(0, a));
                if memory {
                    m.ram.write(0xc000, &b).unwrap();
                } else {
                    assert!(m.frame.set_xmm(1, b));
                }
                assert_eq!(m.step(&mut t), Ok(Step::System));
                assert_eq!(m.frame.xmm(0), Some(expected));
            }
            assert_eq!(m.decoded.hits, 127);
        }
    }
}

#[test]
fn register_moves_copy_all_bits_and_keep_source_in_both_directions() {
    let mut t = Translator::for_dispatch();
    for code in [
        &[15, 0x10, 0xc1][..],
        &[15, 0x11, 0xc8],
        &[15, 0x28, 0xc1],
        &[15, 0x29, 0xc8],
        &[0x66, 15, 0x6f, 0xc1],
        &[0x66, 15, 0x7f, 0xc8],
        &[0xf3, 15, 0x6f, 0xc1],
        &[0xf3, 15, 0x7f, 0xc8],
    ] {
        let mut m = guest(code);
        let data = std::array::from_fn(|i| i as u8 * 11);
        m.frame.set_xmm(1, data);
        assert_eq!(m.step(&mut t), Ok(preferred_step()), "{code:x?}");
        assert_eq!((m.frame.xmm(0), m.frame.xmm(1)), (Some(data), Some(data)));
    }
}

#[test]
fn previous_cpuid_profiles_reject_hidden_sse_even_when_the_opcode_is_cached() {
    let mut t = Translator::for_dispatch();
    for code in [
        &[15, 0xae, 0xe8][..],
        &[15, 0xae, 0xf0],
        &[15, 0xae, 0xf8],
        &[0x66, 15, 0xef, 0xc0],
    ] {
        let mut m = guest(code);
        m.step(&mut t).unwrap();
        let count = m.fences;
        m.rip = ENTRY;
        for profile in [crate::mmu::Profile::X87, crate::mmu::Profile::PreFpu] {
            m.profile = profile;
            assert_eq!(
                crate::scalar::cached_step(&mut m, &mut t),
                Err(Error::InvalidOpcode)
            );
            assert_eq!((m.rip, m.fences), (ENTRY, count));
            assert_eq!(system(&mut m, &[15, 0xae, 0x13]), Err(Error::InvalidOpcode));
        }
    }
}
