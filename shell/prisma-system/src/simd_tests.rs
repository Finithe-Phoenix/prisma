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
        &[0x66, 15, 0xd4, 3],
        &[0x66, 15, 0xfd, 3],
        &[0x66, 15, 0xfb, 3],
        &[0x66, 15, 0xfa, 3],
        &[0x66, 15, 0xf9, 3],
        &[0x66, 15, 0xc6, 3, 2],
        &[15, 0xc6, 3, 2],
        &[0x66, 15, 0x6f, 3],
        &[0x66, 15, 0x7f, 3],
        &[0x66, 15, 0xe7, 3],
        &[0x66, 15, 0x74, 3],
        &[0x66, 15, 0x64, 3],
        &[0x66, 15, 0x65, 3],
        &[0x66, 15, 0x66, 3],
        &[0x66, 15, 0x75, 3],
        &[0x66, 15, 0x76, 3],
        &[0x66, 15, 0xda, 3],
        &[0x66, 15, 0xde, 3],
        &[0x66, 15, 0xf8, 3],
        &[0x66, 15, 0xfc, 3],
        &[0x66, 15, 0x70, 3, 0],
        &[0xf2, 15, 0x70, 3, 0],
        &[0xf3, 15, 0x70, 3, 0],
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
    use std::arch::x86_64::{
        _mm_add_epi16, _mm_add_epi32, _mm_add_epi64, _mm_add_epi8, _mm_cmpeq_epi16,
        _mm_cmpeq_epi32, _mm_cmpeq_epi8, _mm_cmpgt_epi16, _mm_cmpgt_epi32, _mm_cmpgt_epi8,
        _mm_loadu_si128, _mm_max_epu8, _mm_min_epu8, _mm_storeu_si128, _mm_sub_epi16,
        _mm_sub_epi32, _mm_sub_epi64, _mm_sub_epi8, _mm_xor_si128,
    };
    let mut t = Translator::for_dispatch();
    let mut seed = 0xb617_cafe_u32;
    let mut bytes = || {
        std::array::from_fn::<_, 16, _>(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 24) as u8
        })
    };
    for op in [
        0xef, 0xd4, 0xfd, 0xf9, 0xfa, 0xfb, 0xfe, 0x64, 0x65, 0x66, 0x74, 0x75, 0x76, 0xda, 0xde,
        0xdf, 0xf8, 0xfc,
    ] {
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
                    let out = match op {
                        0xfe => _mm_add_epi32(lhs, rhs),
                        0xfd => _mm_add_epi16(lhs, rhs),
                        0xd4 => _mm_add_epi64(lhs, rhs),
                        0xf9 => _mm_sub_epi16(lhs, rhs),
                        0xfa => _mm_sub_epi32(lhs, rhs),
                        0xfb => _mm_sub_epi64(lhs, rhs),
                        0x64 => _mm_cmpgt_epi8(lhs, rhs),
                        0x74 => _mm_cmpeq_epi8(lhs, rhs),
                        0x65 => _mm_cmpgt_epi16(lhs, rhs),
                        0x66 => _mm_cmpgt_epi32(lhs, rhs),
                        0x75 => _mm_cmpeq_epi16(lhs, rhs),
                        0x76 => _mm_cmpeq_epi32(lhs, rhs),
                        0xf8 => _mm_sub_epi8(lhs, rhs),
                        0xfc => _mm_add_epi8(lhs, rhs),
                        0xda => _mm_min_epu8(lhs, rhs),
                        0xde => _mm_max_epu8(lhs, rhs),
                        0xdf => std::arch::x86_64::_mm_andnot_si128(lhs, rhs),
                        _ => _mm_xor_si128(lhs, rhs),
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

#[test]
fn busybox_moves_and_interleaves_low_dwords_before_a_narrow_store() {
    let mut t = Translator::for_dispatch();
    let code = [
        0x66, 15, 0x6e, 0xc3, 0x66, 15, 0x6e, 0xc8, 0x66, 15, 0x62, 0xc1, 0x66, 15, 0xd6, 5, 0xe4,
        0x0f, 0, 0,
    ];
    for reference in [true, !cfg!(target_arch = "aarch64")] {
        let mut m = guest(&code);
        m.interpret_only = reference;
        m.control.cpl = 3;
        m.frame.rflags = 0xad7;
        m.frame.cf = 1;
        m.frame.gpr[0] = 0xffff_ffff_0123_4567;
        m.frame.gpr[3] = 0xaaaa_aaaa_89ab_cdef;
        m.frame.set_xmm(0, [0xff; 16]);
        m.frame.set_xmm(1, [0xff; 16]);
        let registers = m.frame.gpr;
        for _ in 0..3 {
            assert_eq!(
                m.step(&mut t),
                Ok(if reference {
                    Step::System
                } else {
                    preferred_step()
                })
            );
        }
        let expected = 0x0123_4567_89ab_cdefu128;
        assert_eq!(m.frame.xmm(0), Some(expected.to_le_bytes()));
        assert_eq!(m.frame.xmm(1), Some(0x0123_4567u128.to_le_bytes()));
        assert_eq!(m.step(&mut t), Ok(Step::System));
        assert_eq!(m.ram.word(0x2ff8), Ok(expected as u64));
        assert_eq!((m.rip, m.frame.rflags, m.frame.cf), (ENTRY + 20, 0xad7, 1));
        assert_eq!(m.frame.gpr, registers);
    }
}

#[test]
fn movhlps_loader_bytes_preserve_high_lane_flags_and_extended_source() {
    let mut t = Translator::for_dispatch();
    for (code, dst, src) in [
        (&[15, 0x12, 0xf3][..], 6, 3),
        (&[0x4d, 15, 0x12, 0xf3], 14, 11),
        (&[15, 0x12, 0xf6], 6, 6),
    ] {
        for reference in [true, !cfg!(target_arch = "aarch64")] {
            let mut m = guest(code);
            m.interpret_only = reference;
            m.frame.set_xmm(src, [0x33; 16]);
            let a = std::array::from_fn(|i| i as u8);
            m.frame.set_xmm(dst, a);
            let b = m.frame.xmm(src).unwrap();
            let mut expected = a;
            expected[..8].copy_from_slice(&b[8..]);
            m.frame.rflags = 0x47;
            m.frame.cf = 1;
            m.step(&mut t).unwrap();
            assert_eq!(m.frame.xmm(dst), Some(expected));
            if src != dst {
                assert_eq!(m.frame.xmm(src), Some(b));
            }
            assert_eq!(
                (m.frame.rflags, m.frame.cf, m.rip),
                (0x47, 1, ENTRY + code.len() as u64)
            );
        }
    }
}

#[test]
fn pandn_in_libc_preserves_source_and_updates_extended_registers() {
    let mut t = Translator::for_dispatch();
    for reference in [true, !cfg!(target_arch = "aarch64")] {
        let mut m = guest(&[
            0x66, 0x44, 15, 0xdf, 0xc7, 0x66, 0x44, 15, 0xdf, 0xcf, 0x66, 0x41, 15, 0xfc, 0xc8,
        ]);
        m.interpret_only = reference;
        m.frame.rflags = 0x246;
        for (reg, value) in [(7, 0x56), (8, 0xab), (9, 0x73), (1, 0xff)] {
            assert!(m.frame.set_xmm(reg, [value; 16]));
        }
        for i in 1..=3 {
            assert_eq!(
                m.step(&mut t),
                Ok(if reference {
                    Step::System
                } else {
                    Step::Translated
                })
            );
            assert_eq!((m.rip, m.frame.rflags), (ENTRY + 5 * i, 0x246));
        }
        assert_eq!(m.frame.xmm(7), Some([0x56; 16]));
        assert_eq!(m.frame.xmm(8), Some([0x54; 16]));
        assert_eq!(m.frame.xmm(9), Some([0x04; 16]));
        assert_eq!(m.frame.xmm(1), Some([0x53; 16]));
    }
}

#[test]
fn xmm_half_moves_and_logic_keep_width_and_read_both_operands_before_commit() {
    let mut t = Translator::for_dispatch();
    let a = 0x1234_5678_90ab_cdef_1234_5678_90ab_cdefu128;
    let b = 0xaaaa_aaaa_aaaa_aaaa_5555_5555_5555_5555u128;
    let mask = u128::from(u64::MAX);
    for (code, expected) in [
        (&[0x66, 15, 0xdb, 0xc1][..], a & b),
        (&[0x66, 15, 0xeb, 0xc1], a | b),
        (&[0x66, 15, 0xdf, 0xc1], !a & b),
        (&[0x66, 15, 0xdf, 0xc0], 0),
        (&[0x66, 15, 0xd6, 0xc8], b & mask),
        (&[0xf3, 15, 0x7e, 0xc1], b & mask),
        (&[0xf3, 15, 0x7e, 0xc0], a & mask),
        (&[15, 0x12, 0xc1], (a & !mask) | (b >> 64)),
        (&[15, 0x12, 0xc0], (a & !mask) | (a >> 64)),
        (&[15, 0x16, 0xc1], (a & mask) | (b << 64)),
        (&[15, 0x16, 0xc0], (a & mask) | (a << 64)),
    ] {
        let (block, branch) = t
            .translate_dispatch_instruction(ENTRY, code)
            .unwrap_or_else(|e| panic!("cannot translate {code:x?}: {e:?}"));
        assert_eq!(block.guest_bytes, code.len());
        assert!(!branch && !block.code.is_empty());
        for reference in [true, !cfg!(target_arch = "aarch64")] {
            let mut m = guest(code);
            m.interpret_only = reference;
            m.frame.set_xmm(0, a.to_le_bytes());
            m.frame.set_xmm(1, b.to_le_bytes());
            assert_eq!(
                m.step(&mut t),
                Ok(if reference {
                    Step::System
                } else {
                    preferred_step()
                })
            );
            assert_eq!(m.frame.xmm(0), Some(expected.to_le_bytes()), "{code:x?}");
            assert_eq!(m.frame.xmm(1), Some(b.to_le_bytes()));
            assert_eq!(m.rip, ENTRY + code.len() as u64);
        }
    }
}

#[test]
fn xmm_scalar_memory_checks_exact_width_and_retries_without_partial_stores() {
    let mut t = Translator::for_dispatch();
    for (code, width, store) in [
        (&[0x66, 15, 0x6e, 0][..], 4, false),
        (&[0x66, 15, 0x7e, 0], 4, true),
        (&[0x66, 0x48, 15, 0x6e, 0], 8, false),
        (&[0x66, 0x48, 15, 0x7e, 0], 8, true),
        (&[0xf3, 15, 0x7e, 0], 8, false),
        (&[15, 0x12, 0], 8, false),
        (&[15, 0x16, 0], 8, false),
        (&[0x66, 15, 0x12, 0], 8, false),
        (&[0x66, 15, 0x16, 0], 8, false),
        (&[0x66, 15, 0xd6, 0], 8, true),
    ] {
        let mut m = guest(code);
        m.control.cpl = 3;
        m.frame.set_xmm(0, [0x11; 16]);
        m.ram.write(0x2ff0, &[0x55; 16]).unwrap();
        m.frame.gpr[0] = 0x3001 - width;
        assert!(!crate::scalar::jit_safe(code, ENTRY));
        assert_eq!(
            crate::scalar::step(&mut m, &mut t),
            Err(Error::PageFault(if store { 7 } else { 5 }))
        );
        assert_eq!((m.control.cr2, m.rip), (0x3000, ENTRY));
        assert_eq!(m.ram.read::<16>(0x2ff0), Ok([0x55; 16]));
        assert_eq!(m.frame.xmm(0), Some([0x11; 16]));
        m.frame.gpr[0] -= 1;
        assert_eq!(m.step(&mut t), Ok(Step::System));
        if store {
            assert_eq!(
                m.ram.read::<16>(0x2ff0),
                Ok(std::array::from_fn(|i| if i < 16 - width as usize {
                    0x55
                } else {
                    0x11
                }))
            );
        } else {
            let mut expected = [0; 16];
            if code == [0x66, 15, 0x12, 0] || code == [15, 0x12, 0] {
                expected[..8].fill(0x55);
                expected[8..].fill(0x11);
            } else if code[0] == 15 || code == [0x66, 15, 0x16, 0] {
                expected[..8].fill(0x11);
                expected[8..].fill(0x55);
            } else {
                expected[..width as usize].fill(0x55);
            }
            assert_eq!(m.frame.xmm(0), Some(expected));
        }
    }
}

#[test]
fn xmm_movd_zero_extends_and_movq_preserves_all_bits_in_extended_registers() {
    let mut t = Translator::for_dispatch();
    for (rex, want) in [(0x45, 0x89ab_cdefu64), (0x4d, 0x1234_5678_89ab_cdef)] {
        let mut m = guest(&[0x66, rex, 15, 0x6e, 0xf8, 0x66, rex, 15, 0x7e, 0xf9]);
        m.frame.gpr[8] = 0x1234_5678_89ab_cdef;
        m.frame.gpr[9] = u64::MAX;
        for _ in 0..2 {
            assert_eq!(m.step(&mut t), Ok(preferred_step()));
        }
        assert_eq!(m.frame.xmm(15), Some(u128::from(want).to_le_bytes()));
        assert_eq!(m.frame.gpr[9], want);
    }
}

#[test]
fn unpack_uses_the_selected_half_in_each_lane_width() {
    let mut t = Translator::for_dispatch();
    let a = std::array::from_fn(|i| i as u8);
    let b = std::array::from_fn(|i| 0x80 + i as u8);
    for (op, width) in [(0x60, 1), (0x61, 2), (0x62, 4), (0x6c, 8)] {
        for high in [false, true] {
            let op = if !high {
                op
            } else if width == 8 {
                0x6d
            } else {
                op + 8
            };
            let code = [0x66, 0x45, 15, op, 0xf8];
            let offset = if high { 8 } else { 0 };
            let mut expect = Vec::new();
            for i in (offset..offset + 8).step_by(width) {
                expect.extend_from_slice(&a[i..i + width]);
                expect.extend_from_slice(&b[i..i + width]);
            }
            for reference in [true, !cfg!(target_arch = "aarch64")] {
                let mut m = guest(&code);
                m.frame.set_xmm(15, a);
                m.frame.set_xmm(8, b);
                m.interpret_only = reference;
                assert_eq!(
                    m.step(&mut t),
                    Ok(if reference {
                        Step::System
                    } else {
                        preferred_step()
                    })
                );
                assert_eq!(&m.frame.xmm(15).unwrap()[..], expect.as_slice());
                assert_eq!(m.frame.xmm(8), Some(b));
            }
        }
    }
}

#[test]
fn movntdq_checks_privileges_again_on_a_cache_hit() {
    let mut t = Translator::for_dispatch();
    let code = [0x66, 0x45, 15, 0xe7, 0x40, 16]; // [r8+16],xmm8
    assert!(!crate::scalar::jit_safe(&code, ENTRY));
    let mut m = guest(&code);
    m.frame.gpr[8] = 0x3ff0;
    let v = std::array::from_fn(|i| i as u8 ^ 0x55);
    m.frame.set_xmm(8, v);
    assert_eq!(m.step(&mut t), Ok(Step::System));
    assert_eq!(m.ram.read::<16>(0x4000), Ok(v));
    m.rip = ENTRY;
    m.control.cpl = 3;
    m.frame.set_xmm(8, [1; 16]);
    assert_eq!(
        crate::scalar::cached_step(&mut m, &mut t),
        Err(Error::PageFault(7))
    );
    assert_eq!((m.rip, m.control.cr2), (ENTRY, 0x4000));
    assert_eq!(m.ram.read::<16>(0x4000), Ok(v));
    m.frame.gpr[8] = 0x2fe0;
    assert_eq!(m.step(&mut t), Ok(Step::System));
    assert_eq!(m.ram.read::<16>(0x2ff0), Ok([1; 16]));
}

#[test]
fn packed_arithmetic_wraps_without_carry_across_lanes() {
    let mut t = Translator::for_dispatch();
    for (add, sub, width) in [(0xfd, 0xf9, 2), (0xfe, 0xfa, 4), (0xd4, 0xfb, 8)] {
        for (op, x, y) in [(add, 255, 0), (sub, 0, 255)] {
            let code = [0x66, 15, op, 0xc1];
            assert!(crate::scalar::jit_safe(&code, ENTRY));
            t.translate_dispatch_instruction(ENTRY, &code).unwrap();
            let mut m = guest(&code);
            let ones = std::array::from_fn(|i| u8::from(i % width == 0));
            m.frame.set_xmm(0, [x; 16]);
            m.frame.set_xmm(1, ones);
            m.frame.rflags = 0xad7;
            m.frame.cf = 1;
            assert_eq!(m.step(&mut t), Ok(preferred_step()));
            assert_eq!(m.frame.xmm(0), Some([y; 16]));
            assert_eq!(m.frame.xmm(1), Some(ones));
            assert_eq!((m.frame.rflags, m.frame.cf), (0xad7, 1));
        }
    }
}

#[test]
fn two_source_shuffles_preserve_bits_for_all_controls() {
    let mut t = Translator::for_dispatch();
    let a = std::array::from_fn(|i| i as u8);
    let b = std::array::from_fn(|i| 255 - i as u8);
    for (pd, mode) in [
        (false, 0xf8),
        (true, 0xf8),
        (false, 0xff),
        (true, 0xff),
        (false, 0x38),
        (true, 0x38),
    ] {
        let mut m = guest(&[0x90]);
        let memory = mode == 0x38;
        m.frame.gpr[8] = 0xc000;
        m.ram.write(0xc000, &b).unwrap();
        for control in 0u8..=255 {
            let bytes = [0x66, 0x45, 15, 0xc6, mode, control];
            let code = &bytes[usize::from(!pd)..];
            m.rip = ENTRY;
            m.ram.write(ENTRY, code).unwrap();
            m.frame.set_xmm(15, a);
            m.frame.set_xmm(8, b);
            m.frame.rflags = 0xad7;
            m.frame.cf = 1;
            if !memory {
                assert!(crate::scalar::jit_safe(code, ENTRY));
                t.translate_dispatch_instruction(ENTRY, code).unwrap();
            }
            assert_eq!(
                m.step(&mut t),
                Ok(if memory {
                    Step::System
                } else {
                    preferred_step()
                })
            );
            let rhs = if mode == 0xff { a } else { b };
            let mut expected = [0; 16];
            let mut bits = control;
            if pd {
                for (out, src) in expected.as_chunks_mut::<8>().0.iter_mut().zip([a, rhs]) {
                    let offset = 8 * usize::from(bits & 1);
                    out.copy_from_slice(&src[offset..offset + 8]);
                    bits >>= 1;
                }
            } else {
                for (out, src) in expected
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip([a, a, rhs, rhs])
                {
                    let offset = 4 * usize::from(bits & 3);
                    out.copy_from_slice(&src[offset..offset + 4]);
                    bits >>= 2;
                }
            }
            assert_eq!(
                m.frame.xmm(15),
                Some(expected),
                "pd={pd} control={control} mode={mode}"
            );
            assert_eq!(m.frame.xmm(8), Some(b));
            assert_eq!(
                (m.rip, m.frame.rflags, m.frame.cf),
                (ENTRY + code.len() as u64, 0xad7, 1)
            );
        }
    }
}

#[test]
fn wide_comparisons_signed_limits_and_equality() {
    let mut t = Translator::for_dispatch();
    let a = [
        0, 0x80, 0, 0, 0xff, 0x7f, 0xff, 0x7f, 0, 0, 0, 0x80, 7, 0, 0, 0,
    ];
    let b = [1, 0, 0, 0, 0, 0x80, 0, 0x80, 0, 0, 0xff, 0x7f, 7, 0, 0, 0];
    for (op, mask) in [
        (0x65, 0x00f0u16),
        (0x66, 0x00ff),
        (0x75, 0xf30c),
        (0x76, 0xf000),
    ] {
        let expected = std::array::from_fn(|i| if mask & (1 << i) != 0 { 255 } else { 0 });
        for memory in [true, false] {
            let code = [0x66, 0x45, 15, op, if memory { 0x38 } else { 0xf8 }];
            for reference in [true, !cfg!(target_arch = "aarch64")] {
                let mut m = guest(&code);
                m.interpret_only = reference;
                m.frame.set_xmm(15, a);
                m.frame.set_xmm(8, b);
                m.frame.gpr[8] = 0xc000;
                m.ram.write(0xc000, &b).unwrap();
                m.frame.rflags = 0xad7;
                m.frame.cf = 1;
                assert_eq!(
                    m.step(&mut t),
                    Ok(if reference || memory {
                        Step::System
                    } else {
                        preferred_step()
                    })
                );
                assert_eq!(m.frame.xmm(15), Some(expected), "op={op:#x}");
                assert_eq!(m.frame.xmm(8), Some(b));
                assert_eq!((m.frame.rflags, m.frame.cf, m.rip), (0xad7, 1, ENTRY + 5));
            }
        }
    }
}

#[test]
fn packed_comparisons_and_extrema_preserve_flags_and_high_registers() {
    let mut t = Translator::for_dispatch();
    let a = [
        0, 1, 127, 128, 129, 0xfe, 0xff, 128, 7, 3, 2, 0, 128, 1, 127, 254,
    ];
    let b = [
        0, 0, 128, 127, 129, 0xff, 0xfe, 128, 7, 2, 3, 0, 129, 1, 0, 255,
    ];
    for (op, expected) in [
        (
            0x74,
            [255, 0, 0, 0, 255, 0, 0, 255, 255, 0, 0, 255, 0, 255, 0, 0],
        ),
        (
            0x64,
            [0, 255, 255, 0, 0, 0, 255, 0, 0, 255, 0, 0, 0, 0, 255, 0],
        ),
        (
            0xda,
            [
                0, 0, 127, 127, 129, 254, 254, 128, 7, 2, 2, 0, 128, 1, 0, 254,
            ],
        ),
        (
            0xde,
            [
                0, 1, 128, 128, 129, 255, 255, 128, 7, 3, 3, 0, 129, 1, 127, 255,
            ],
        ),
    ] {
        let code = [0x66, 0x45, 15, op, 0xf8];
        assert!(crate::scalar::jit_safe(&code, ENTRY));
        t.translate_dispatch_instruction(ENTRY, &code).unwrap();
        for reference in [true, !cfg!(target_arch = "aarch64")] {
            let mut m = guest(&code);
            m.interpret_only = reference;
            m.frame.rflags = 0xad7;
            m.frame.cf = 1;
            m.frame.set_xmm(15, a);
            m.frame.set_xmm(8, b);
            assert_eq!(
                m.step(&mut t),
                Ok(if reference {
                    Step::System
                } else {
                    preferred_step()
                })
            );
            assert_eq!(m.frame.xmm(15), Some(expected), "opcode {op:x}");
            assert_eq!(m.frame.xmm(8), Some(b));
            assert_eq!((m.rip, m.frame.rflags, m.frame.cf), (ENTRY + 5, 0xad7, 1));
        }
    }
}

#[test]
fn pmovmskb_packs_every_mask_in_byte_order_and_zero_extends_r8d() {
    let mut t = Translator::for_dispatch();
    let code = [0x66, 0x45, 15, 0xd7, 0xc7]; // r8d, xmm15
    assert!(crate::scalar::jit_safe(&code, ENTRY));
    t.translate_dispatch_instruction(ENTRY, &code).unwrap();
    let mut m = guest(&code);
    m.frame.rflags = 0xad7;
    m.frame.cf = 1;
    for mask in 0..=u16::MAX {
        m.rip = ENTRY;
        m.frame.gpr[8] = u64::MAX;
        let v = std::array::from_fn(|i| ((mask >> i) as u8 & 1) << 7 | (i as u8 * 7));
        m.frame.set_xmm(15, v);
        assert_eq!(m.step(&mut t), Ok(preferred_step()));
        assert_eq!(m.frame.gpr[8], u64::from(mask));
        assert_eq!(m.frame.xmm(15), Some(v));
        assert_eq!((m.rip, m.frame.rflags, m.frame.cf), (ENTRY + 5, 0xad7, 1));
    }
    assert!(prisma_decoder::decode_one(&[0x66, 15, 0xd7, 0], 0).is_err());
}

#[test]
fn shuffle_selects_four_lanes_for_all_immediates() {
    let mut t = Translator::for_dispatch();
    let src = std::array::from_fn(|i| (i as u8) * 13 + 2);
    for prefix in [0x66, 0xf2, 0xf3] {
        let mut m = guest(&[]);
        for control in 0..=255u8 {
            let width = if prefix == 0x66 { 4 } else { 2 };
            let start = if prefix == 0xf3 { 8 } else { 0 };
            let mut expected = src;
            let mut c = control;
            for i in 0..4 {
                let dst = start + width * i;
                let from = start + width * usize::from(c % 4);
                expected[dst..dst + width].copy_from_slice(&src[from..from + width]);
                c /= 4;
            }
            for mr in [0xf8, 0xff, 0x38] {
                let memory = mr == 0x38;
                let code = [prefix, 0x45, 15, 0x70, mr, control];
                assert_eq!(crate::scalar::jit_safe(&code, ENTRY), !memory);
                if !memory {
                    t.translate_dispatch_instruction(ENTRY, &code).unwrap();
                }
                m.rip = ENTRY;
                m.frame.rflags = 0xad7;
                m.frame.cf = 1;
                m.frame.gpr[8] = 0xc000;
                m.frame.set_xmm(15, if mr == 0xff { src } else { [0; 16] });
                m.frame.set_xmm(8, if memory { [0; 16] } else { src });
                m.ram.write(ENTRY, &code).unwrap();
                m.ram.write(0xc000, &src).unwrap();
                assert_eq!(
                    m.step(&mut t),
                    Ok(if memory {
                        Step::System
                    } else {
                        preferred_step()
                    }),
                    "code {code:x?}"
                );
                assert_eq!(m.frame.xmm(15), Some(expected), "code {code:x?}");
                assert_eq!((m.rip, m.frame.rflags, m.frame.cf), (ENTRY + 6, 0xad7, 1));
            }
        }
    }
}

#[test]
fn shifts_stay_within_the_selected_width_for_every_count() {
    let mut t = Translator::for_dispatch();
    let a = std::array::from_fn(|i| (i * 13 + 49) as u8);
    let mut m = guest(&[]);
    for count in 0..=255u8 {
        for (op, mr, left) in [
            (0x73, 0xff, true),
            (0x73, 0xdf, false),
            (0x72, 0xf7, true),
            (0x72, 0xd7, false),
        ] {
            let mut expected = [0u8; 16];
            let width = if op == 0x73 { 128 } else { 32 };
            let shift = usize::from(count) * if op == 0x73 { 8 } else { 1 };
            for bit in 0..128usize {
                let to = if left {
                    bit.checked_add(shift)
                } else {
                    bit.checked_sub(shift)
                };
                if let Some(dst) = to.filter(|i| i / width == bit / width) {
                    expected[dst / 8] |= ((a[bit / 8] >> (bit % 8)) & 1) << (dst % 8);
                }
            }
            let code = [0x66, 0x41, 15, op, mr, count];
            assert!(crate::scalar::jit_safe(&code, ENTRY));
            t.translate_dispatch_instruction(ENTRY, &code).unwrap();
            m.rip = ENTRY;
            m.ram.write(ENTRY, &code).unwrap();
            m.frame.set_xmm(15, a);
            assert_eq!(m.step(&mut t), Ok(preferred_step()));
            assert_eq!(m.frame.xmm(15), Some(expected), "code {code:x?}");
        }
    }
}

#[test]
fn byte_arithmetic_wraps_without_carrying_between_neighbors() {
    let mut t = Translator::for_dispatch();
    let a = [0, 255, 127, 128].repeat(4);
    let b = [1, 1, 128, 255].repeat(4);
    for (op, expected) in [(0xf8, [255, 254, 255, 129]), (0xfc, [1, 0, 255, 127])] {
        let mut m = guest(&[0x66, 15, op, 0xc1]);
        m.frame.set_xmm(0, a.as_slice().try_into().unwrap());
        m.frame.set_xmm(1, b.as_slice().try_into().unwrap());
        assert_eq!(m.step(&mut t), Ok(preferred_step()));
        assert_eq!(m.frame.xmm(0).unwrap().as_slice(), expected.repeat(4));
    }
}

#[test]
fn mov_pd_halves_use_a_live_unaligned_address_and_keep_the_other_half() {
    let mut t = Translator::for_dispatch();
    for op in [0x12, 0x16] {
        let code = [0x66, 0x45, 15, op, 0x78, 3];
        let mut m = guest(&code);
        assert!(!crate::scalar::jit_safe(&code, ENTRY));
        for base in [0xc000, 0xd000] {
            let input = base + 3u64;
            let mut expected = [0xba; 16];
            m.frame.gpr[8] = base;
            m.frame.rflags = 0xad7;
            m.frame.cf = 1;
            m.frame.set_xmm(15, expected);
            m.rip = ENTRY;
            m.ram.write(input, &input.to_le_bytes()).unwrap();
            assert_eq!(m.step(&mut t), Ok(Step::System));
            let offset = if op == 0x12 { 0 } else { 8 };
            expected[offset..offset + 8].copy_from_slice(&input.to_le_bytes());
            assert_eq!(m.frame.xmm(15), Some(expected));
            assert_eq!((m.rip, m.frame.rflags, m.frame.cf), (ENTRY + 6, 0xad7, 1));
        }
        assert!(prisma_decoder::decode_one(&[0x66, 15, op, 0xc1], 0).is_err());
    }
}

#[test]
fn scalar_moves_touch_exactly_one_operand_even_across_a_page_boundary() {
    let mut t = Translator::for_dispatch();
    for (prefix, width) in [(0xf2, 8usize), (0xf3, 4)] {
        for store in [false, true] {
            let code = [prefix, 0x45, 15, if store { 0x11 } else { 0x10 }, 0x0b];
            let mut m = guest(&code);
            let mut reg = [0x5a; 16];
            let mut mem = [0x81; 16];
            let addr = 0xcffe;
            m.frame.gpr[11] = addr;
            m.frame.set_xmm(9, reg);
            m.ram.write(addr, &mem).unwrap();
            m.ram
                .write(0xb068, &(if store { 0xd001u64 } else { 0 }).to_le_bytes())
                .unwrap();
            assert!(!crate::scalar::jit_safe(&code, ENTRY));
            assert_eq!(
                crate::scalar::step(&mut m, &mut t),
                Err(Error::PageFault(if store { 3 } else { 0 }))
            );
            assert_eq!((m.rip, m.control.cr2), (ENTRY, 0xd000));
            assert_eq!(m.frame.xmm(9), Some(reg));
            assert_eq!(m.ram.read::<16>(addr), Ok(mem));
            m.ram.write(0xb068, &0xd003u64.to_le_bytes()).unwrap();
            m.control.paging.flush();
            assert_eq!(m.step(&mut t), Ok(Step::System));
            if store {
                mem[..width].copy_from_slice(&reg[..width]);
            } else {
                reg[..width].copy_from_slice(&mem[..width]);
                reg[width..].fill(0);
            }
            assert_eq!(m.frame.xmm(9), Some(reg));
            assert_eq!(m.ram.read::<16>(addr), Ok(mem));
            assert_eq!(m.rip, ENTRY + 5);
            // A full vector read here would fault.
            m.rip = ENTRY;
            m.frame.gpr[11] = 0xd000 - width as u64;
            m.ram.write(0xb068, &[0; 8]).unwrap();
            m.control.paging.flush();
            assert_eq!(m.step(&mut t), Ok(Step::System));
        }
    }
}

#[test]
fn scalar_single_debian_grep_computes_ratio_and_reads_exactly_four_bytes() {
    let code = [
        0xf3, 0x49, 15, 0x2a, 0xc7, 0xf3, 15, 0x5e, 0xc1, 15, 0x2f, 5, 0x6e, 0x8d, 0, 0, 0xf3,
        0x4c, 15, 0x2c, 0xf8,
    ];
    let mut m = guest(&code);
    let mut t = Translator::for_dispatch();
    m.frame.gpr[15] = 7;
    m.frame.set_xmm(0, [0x55; 16]);
    m.frame.set_xmm(1, u128::from(2f32.to_bits()).to_le_bytes());
    m.ram
        .write(ENTRY + 16 + 0x8d6e, &4f32.to_le_bytes())
        .unwrap();
    for i in 0..4 {
        let pc = m.rip;
        assert_eq!(
            m.step(&mut t),
            Ok(Step::System),
            "step {i} at {pc:x} {:?}",
            prisma_decoder::decode_one_at(&code[(pc - ENTRY) as usize..], 0, pc)
        );
    }
    assert_eq!(m.frame.cf, 1);
    let mut want = [0x55; 16];
    want[..4].copy_from_slice(&3.5f32.to_le_bytes());
    assert_eq!(m.frame.xmm(0), Some(want));
    assert_eq!(
        (m.frame.gpr[15], m.frame.rflags & 0x8d5, m.fpu.mxcsr),
        (3, 1, 0x1fa0)
    );
    let mut m = guest(&[15, 0x2f, 0, 0xf3, 15, 0x5e, 0]);
    m.ram.write(0xb020, &0u64.to_le_bytes()).unwrap();
    m.ram.write(0x3ffc, &0f32.to_le_bytes()).unwrap();
    m.frame.gpr[0] = 0x3ffc;
    assert_eq!(m.step(&mut t), Ok(Step::System));
    assert_eq!(m.frame.rflags & 0x8d5, 0x40);
    assert_eq!(m.step(&mut t), Err(Error::Unsupported));
    assert_eq!((m.rip, m.fpu.mxcsr), (ENTRY + 3, 0x1f80));
}

#[test]
fn scalar_double_conversions_merge_high_half_and_commit_precision() {
    let mut t = Translator::for_dispatch();
    for (rex, input, expected) in [
        (0x40, u64::from(u32::MAX), -1.0f64),
        (0x48, i64::MIN as u64, i64::MIN as f64),
        (0x48, (1 << 53) + 1, (1u64 << 53) as f64),
    ] {
        let mut m = guest(&[0xf2, rex, 15, 0x2a, 0xc8]);
        m.frame.gpr[0] = input;
        let mut xmm = [0xa5; 16];
        m.frame.set_xmm(1, xmm);
        assert_eq!(m.step(&mut t), Ok(Step::System));
        xmm[..8].copy_from_slice(&expected.to_le_bytes());
        assert_eq!(m.frame.xmm(1), Some(xmm));
        assert_eq!(
            m.fpu.mxcsr,
            if input == (1 << 53) + 1 {
                0x1fa0
            } else {
                0x1f80
            }
        );
    }
    let mut m = guest(&[0xf2, 15, 0x2c, 0xc1]);
    m.frame
        .set_xmm(1, u128::from((-1.875f64).to_bits()).to_le_bytes());
    assert_eq!(m.step(&mut t), Ok(Step::System));
    assert_eq!(m.frame.gpr[0], u64::from(u32::MAX));
    assert_eq!(m.fpu.mxcsr, 0x1fa0);
}

#[test]
fn scalar_compare_and_arithmetic_keep_exception_cases_restartable() {
    let mut t = Translator::for_dispatch();
    for op in [0x2e, 0x2f] {
        let mut m = guest(&[0x66, 15, op, 0xc1]);
        for (x, flags) in [(-1.0f64, 1), (-0.0, 0x40), (1.0, 0)] {
            m.rip = ENTRY;
            m.frame.rflags = 0x8d7;
            m.frame.set_xmm(0, u128::from(x.to_bits()).to_le_bytes());
            m.frame.set_xmm(1, [0; 16]);
            assert_eq!(m.step(&mut t), Ok(Step::System));
            assert_eq!(m.frame.rflags, flags | 2);
            assert_eq!(m.frame.cf, flags & 1);
        }
    }
    for (prefix, op, value, mxcsr) in [
        (0x66, 0x2f, f64::NAN, 0x1f80),
        (0xf2, 0x58, f64::INFINITY, 0x1f80),
        (0xf2, 0x5c, f64::from_bits(1), 0x1f80),
        (0xf2, 0x59, 2.0, 0x3f80),
        (0xf2, 0x2c, 2147483648.0, 0x1f80),
    ] {
        let mut m = guest(&[prefix, 15, op, 0xc1]);
        m.frame.gpr[0] = 13;
        m.frame.set_xmm(0, u128::from(2f64.to_bits()).to_le_bytes());
        m.frame
            .set_xmm(1, u128::from(value.to_bits()).to_le_bytes());
        m.fpu.mxcsr = mxcsr;
        let state = (m.frame.xmm(0), m.frame.rflags);
        assert_eq!(m.step(&mut t), Err(Error::Unsupported));
        assert_eq!((m.frame.xmm(0), m.frame.rflags), state);
        assert_eq!((m.rip, m.fpu.mxcsr, m.frame.gpr[0]), (ENTRY, mxcsr, 13));
    }
}

#[test]
fn scalar_double_division_preserves_high_lane_and_fault_state() {
    let mut t = Translator::for_dispatch();
    let mut m = guest(&[0xf2, 15, 0x5e, 0xc1]);
    for (a, b, exact) in [
        (1.0f64, 2f64, true),
        (77_633_209_000., 1_000_000_000., false),
        (-1., 3., false),
        (0., -2., true),
    ] {
        m.rip = ENTRY;
        m.fpu.mxcsr = 0x1f80;
        let mut dst = [0xa5; 16];
        dst[..8].copy_from_slice(&a.to_le_bytes());
        m.frame.set_xmm(0, dst);
        m.frame.set_xmm(1, u128::from(b.to_bits()).to_le_bytes());
        let flags = m.frame.rflags;
        assert_eq!(m.step(&mut t), Ok(Step::System));
        dst[..8].copy_from_slice(&(a / b).to_le_bytes());
        assert_eq!(m.frame.xmm(0), Some(dst));
        assert_eq!((m.rip, m.frame.rflags), (ENTRY + 4, flags));
        assert_eq!(m.fpu.mxcsr, if exact { 0x1f80 } else { 0x1fa0 });
    }
    m.rip = ENTRY;
    m.frame.set_xmm(1, [0; 16]);
    let before = (m.frame.xmm(0), m.fpu.mxcsr);
    assert_eq!(m.step(&mut t), Err(Error::Unsupported));
    assert_eq!(m.rip, ENTRY);
    assert_eq!((m.frame.xmm(0), m.fpu.mxcsr), before);
}

#[test]
fn plymouth_timeout_masks_select_smaller_value_and_keep_flags() {
    let code = [
        0x66, 15, 0x28, 0xd9, // movapd xmm3,xmm1
        0x66, 15, 0x54, 0x1d, 0xf4, 0x1f, 0, 0, // andpd xmm3,[rip+0x1ff4]
        0x66, 15, 0x28, 0xd1, // movapd xmm2,xmm1
        0xf2, 15, 0xc2, 0xd0, 2, // cmplesd xmm2,xmm0
        0x66, 15, 0x54, 0xca, // andpd xmm1,xmm2
        0x66, 15, 0x55, 0xd0, // andnpd xmm2,xmm0
        0x66, 15, 0x56, 0xd1, // orpd xmm2,xmm1
        0x66, 15, 0x28, 0xc2, // movapd xmm0,xmm2
    ];
    let mut t = Translator::for_dispatch();
    for scalar in [true, false] {
        if !scalar && !cfg!(target_arch = "aarch64") {
            continue;
        }
        let mut m = guest(&code);
        m.interpret_only = scalar;
        m.ram
            .write(0x4000, &u128::from(i64::MAX as u64).to_le_bytes())
            .unwrap();
        for (a, b) in [(1f64, -2f64), (3., 5.), (4., 4.)] {
            m.rip = ENTRY;
            m.frame.rflags = 0xad7;
            m.frame.cf = 1;
            m.frame.set_xmm(0, u128::from(a.to_bits()).to_le_bytes());
            m.frame.set_xmm(1, u128::from(b.to_bits()).to_le_bytes());
            for i in 0..8 {
                let step = m.step(&mut t).unwrap();
                assert_eq!(
                    step,
                    if scalar || matches!(i, 1 | 3) {
                        Step::System
                    } else {
                        Step::Translated
                    }
                );
            }
            assert_eq!(
                m.frame.xmm(3),
                Some(u128::from(b.abs().to_bits()).to_le_bytes())
            );
            assert_eq!(
                m.frame.xmm(0),
                Some(u128::from(a.min(b).to_bits()).to_le_bytes())
            );
            assert_eq!(
                (m.rip, m.frame.rflags, m.frame.cf),
                (ENTRY + code.len() as u64, 0xad7, 1)
            );
        }
    }
}

#[test]
fn plymouth_predicates_preserve_upper_bytes_and_reject_nan() {
    let mut t = Translator::for_dispatch();
    for (prefix, width) in [(0xf2, 8), (0xf3, 4)] {
        let mut m = guest(&[]);
        for (a, b) in [(-1f64, 2f64), (2., 1.), (0., -0.)] {
            let word = |v: f64| {
                if width == 8 {
                    v.to_bits()
                } else {
                    u64::from((v as f32).to_bits())
                }
            };
            for (pred, value) in [a == b, a < b, a <= b, false, a != b, a >= b, a > b, true]
                .into_iter()
                .enumerate()
            {
                m.rip = ENTRY;
                m.ram
                    .write(ENTRY, &[prefix, 15, 0xc2, 0xc1, pred as u8])
                    .unwrap();
                let mut lhs = [0x96; 16];
                lhs[..width].copy_from_slice(&word(a).to_le_bytes()[..width]);
                m.frame.set_xmm(0, lhs);
                m.frame.set_xmm(1, u128::from(word(b)).to_le_bytes());
                assert_eq!(m.step(&mut t), Ok(Step::System));
                lhs[..width].fill(if value { 255 } else { 0 });
                assert_eq!(m.frame.xmm(0), Some(lhs));
            }
        }
        m.rip = ENTRY;
        m.frame.set_xmm(0, [0; 16]);
        m.frame.set_xmm(1, [255; 16]);
        assert_eq!(m.step(&mut t), Err(Error::Unsupported));
        assert_eq!((m.rip, m.frame.xmm(0)), (ENTRY, Some([0; 16])));
    }
}

#[test]
fn plymouth_compare_rip_includes_predicate_and_loads_scalar_only() {
    let mut t = Translator::for_dispatch();
    let mut m = guest(&[0xf2, 15, 0xc2, 5, 0xef, 0xbf, 0, 0, 2]);
    m.ram.write(0xdff8, &1f64.to_le_bytes()).unwrap();
    assert_eq!(m.step(&mut t), Ok(Step::System));
    assert_eq!(m.frame.xmm(0), Some(u128::from(u64::MAX).to_le_bytes()));
}

#[test]
fn plymouth_vector_memory_moves_enforce_alignment_only_for_aligned_form() {
    let mut t = Translator::for_dispatch();
    for (load, store, addr) in [(0x10, 0x11, 0x4001), (0x28, 0x29, 0x4000)] {
        let mut m = guest(&[0x66, 15, load, 0, 0x66, 15, store, 1]);
        m.frame.gpr[0] = addr;
        m.frame.gpr[1] = addr + 32;
        m.ram.write(addr, &[0x75; 16]).unwrap();
        for _ in 0..2 {
            assert_eq!(m.step(&mut t), Ok(Step::System));
        }
        assert_eq!(m.ram.read::<16>(addr + 32).unwrap(), [0x75; 16]);
    }
    for op in [0x28, 0x29, 0x54, 0x55, 0x56] {
        let mut m = guest(&[0x66, 15, op, 0]);
        m.frame.gpr[0] = 0x4001;
        assert_eq!(
            crate::scalar::step(&mut m, &mut t),
            Err(Error::Control(Fault::Protection))
        );
        assert_eq!(m.rip, ENTRY);
    }
}
