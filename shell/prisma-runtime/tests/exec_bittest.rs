//! Register forms of BT/BTS/BTR/BTC with an immediate bit index.
//! Translate everywhere and check architectural state on AArch64.

#[cfg(not(target_arch = "aarch64"))]
use prisma_runtime::executor::ExecError;
use prisma_runtime::executor::{execute_block, gpr, CpuStateFrame};
use prisma_translator::Translator;

fn translate(addr: u64, program: &[u8]) -> Vec<u8> {
    let mut t = Translator::new();
    let block = t
        .translate_fused_block(addr, program, 64)
        .expect("fused block translation");
    assert_eq!(block.code.len() % 4, 0, "ARM64 instructions are 4 bytes");
    assert!(!block.code.is_empty(), "even BT must publish carry");
    block.code
}

#[test]
fn bts_rcx_4_sets_bit() {
    // bts rcx, 4  (48 0F BA E9 04: modrm 0xE9 = 11 101 001 -> reg=5(BTS), rm=1(rcx)).
    let code = translate(0x1000, &[0x48, 0x0F, 0xBA, 0xE9, 0x04]);
    let mut state = CpuStateFrame::default();
    state.gpr[gpr::RCX] = 0;
    let r = execute_block(&code, &mut state);

    #[cfg(target_arch = "aarch64")]
    {
        r.expect("execute on the ARM64 host");
        assert_eq!(state.gpr[gpr::RCX], 1 << 4, "bit 4 set -> 0x10");
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        assert!(matches!(r, Err(ExecError::WrongArch)));
    }
}

#[test]
fn btr_rcx_4_clears_bit() {
    // btr rcx, 4  (48 0F BA F1 04: modrm 0xF1 = 11 110 001 -> reg=6(BTR), rm=1(rcx)).
    let code = translate(0x2000, &[0x48, 0x0F, 0xBA, 0xF1, 0x04]);
    let mut state = CpuStateFrame::default();
    state.gpr[gpr::RCX] = 0x10;
    let r = execute_block(&code, &mut state);

    #[cfg(target_arch = "aarch64")]
    {
        r.expect("execute on the ARM64 host");
        assert_eq!(state.gpr[gpr::RCX], 0, "bit 4 cleared -> 0");
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        assert!(matches!(r, Err(ExecError::WrongArch)));
    }
}

#[test]
fn bt_rcx_4_leaves_register_unchanged() {
    // bt rcx, 4  (48 0F BA E1 04: modrm 0xE1 = 11 100 001 -> reg=4(BT), rm=1(rcx)).
    let code = translate(0x3000, &[0x48, 0x0F, 0xBA, 0xE1, 0x04]);
    let mut state = CpuStateFrame::default();
    state.gpr[gpr::RCX] = 0x10;
    let r = execute_block(&code, &mut state);

    #[cfg(target_arch = "aarch64")]
    {
        r.expect("execute on the ARM64 host");
        assert_eq!(state.gpr[gpr::RCX], 0x10);
        assert_eq!((state.cf, state.rflags & 1), (1, 1));
    }
    #[cfg(not(target_arch = "aarch64"))]
    assert!(matches!(r, Err(ExecError::WrongArch)));
}

#[test]
fn btc_rcx_4_toggles_bit() {
    // btc rcx, 4  (48 0F BA F9 04: modrm 0xF9 = 11 111 001 -> reg=7(BTC), rm=1(rcx)).
    let code = translate(0x4000, &[0x48, 0x0F, 0xBA, 0xF9, 0x04]);
    let mut state = CpuStateFrame::default();
    state.gpr[gpr::RCX] = 0x10; // bit 4 already set -> toggles to clear.
    let r = execute_block(&code, &mut state);

    #[cfg(target_arch = "aarch64")]
    {
        r.expect("execute on the ARM64 host");
        assert_eq!(state.gpr[gpr::RCX], 0, "bit 4 toggled off");
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        assert!(matches!(r, Err(ExecError::WrongArch)));
    }
}

#[test]
fn immediate_bit_changes_obey_operand_size_and_publish_old_bit() {
    for (prefix, bits) in [(&[0x66][..], 16), (&[][..], 32), (&[0x48][..], 64)] {
        for mr in [0xe1, 0xe9, 0xf1, 0xf9] {
            for offset in [4u8, 0xff] {
                let program = [prefix, &[0x0f, 0xba, mr, offset]].concat();
                let code = translate(0x5000, &program);
                let bit = 1u64 << (offset % bits);
                for old in [0x8000_0001_0000_0000u64, u64::MAX] {
                    let mut state = CpuStateFrame::default();
                    state.gpr[gpr::RCX] = old;
                    state.cf = u64::from(old & bit == 0);
                    state.rflags = 0x242 | state.cf;
                    let result = execute_block(&code, &mut state);
                    #[cfg(not(target_arch = "aarch64"))]
                    assert!(matches!(result, Err(ExecError::WrongArch)));
                    #[cfg(target_arch = "aarch64")]
                    {
                        result.unwrap();
                        let cf = u64::from(old & bit != 0);
                        let next = match mr {
                            0xe9 => old | bit,
                            0xf1 => old & !bit,
                            0xf9 => old ^ bit,
                            _ => old,
                        };
                        let expected = if bits == 32 && mr != 0xe1 {
                            next & 0xffff_ffff
                        } else {
                            next
                        };
                        assert_eq!(
                            (state.gpr[gpr::RCX], state.cf, state.rflags),
                            (expected, cf, 0x242 | cf),
                            "{program:02x?} rcx={old:x}"
                        );
                    }
                }
            }
        }
    }
}
