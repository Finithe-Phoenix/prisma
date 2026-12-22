use super::*;
use crate::control::Fault;
use crate::mmu::Mode;

#[test]
fn enter_compatibility_and_validate_far_transfer() {
    let mut m = bootstrap().unwrap();
    assert_eq!(m.control.paging.mode, Mode::Protected32);
    assert_eq!(m.ram.word(0), Ok(0));
    let mut movs = 0;
    for _ in 0..13 {
        let buf = instruction(&mut m).unwrap();
        if matches!(buf[0], 0xb8..=0xba) {
            // Verify the non-JIT control path independently on the build host.
            m.frame.gpr[usize::from(buf[0] - 0xb8)] =
                u32::from_le_bytes(buf[1..5].try_into().unwrap()).into();
            m.rip += 5;
            movs += 1;
        } else {
            system(&mut m, &buf).unwrap();
            if buf[..2] == [15, 0x32] {
                assert_eq!(m.frame.gpr[0], 0x900);
            }
        }
        if m.control.paging.mode == Mode::Compatibility32 {
            break;
        }
    }
    assert_eq!(movs, 6);
    assert_eq!(m.cs, 56);
    assert_eq!(m.control.paging.mode, Mode::Compatibility32);
    let pc = m.rip;
    let jump = instruction(&mut m).unwrap();
    assert_eq!(jump[0], 0xea);
    for sel in [0, 16, 24, 27, 56, 64] {
        assert!(m.jump64(sel, 7).is_err());
        assert_eq!(
            (m.rip, m.cs, m.control.paging.mode),
            (pc, 56, Mode::Compatibility32)
        );
    }
    system(&mut m, &jump).unwrap();
    assert_eq!(
        (m.rip, m.cs, m.control.paging.mode),
        (ENTRY, 8, Mode::Long64)
    );
    system(&mut m, &[15, 0x32]).unwrap();
    assert_eq!(m.frame.gpr[0], 0xd00);
    assert_eq!(m.control.paging.read(3), ROOT);
    assert_eq!(m.ram.word(ROOT), Ok(0x1027));
}

#[test]
fn missing_pae_or_long_enable_preserves_boot_state() {
    for (pae, lme) in [(true, false), (false, true), (false, false)] {
        let mut m = bootstrap().unwrap();
        if pae {
            m.control.paging.write(4, 32).unwrap();
        }
        m.control.paging.request_long_mode(lme).unwrap();
        m.frame.gpr[0] = 0x80000011;
        assert_eq!(
            system(&mut m, &[15, 34, 0xc0]),
            Err(Error::Control(Fault::Protection))
        );
        assert_eq!(m.control.paging.read(0), 0x11);
        assert_eq!((m.rip, m.control.paging.mode), (BOOT, Mode::Protected32));
        assert_eq!(m.jump64(8, 0), Err(Error::Unsupported));
    }
}

#[test]
fn legacy_inc_is_not_a_rex_prefix_or_long_mode_payload() {
    let mut m = bootstrap().unwrap();
    m.ram.write(m.rip, &[0x48, 0xcf]).unwrap();
    let bytes = instruction(&mut m).unwrap();
    assert_eq!(&bytes[..2], &[0x48, 0]);
    assert_eq!(system(&mut m, &bytes), Err(Error::Unsupported));
    assert_eq!(m.rip, BOOT);
}

#[test]
fn protected_lgdt_consumes_six_bytes_exactly() {
    let mut m = bootstrap().unwrap();
    m.ram.write(0xdffa, &[63, 0, 0, 0x30, 0, 0]).unwrap();
    m.load_table(0xdffa, false).unwrap();
    assert_eq!(m.load_table(0xdffb, false), Err(Error::Address));
}
