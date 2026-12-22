use super::*;
use crate::cpu::jit_len;

fn configured() -> Machine {
    let mut m = image().unwrap();
    for _ in 0..2 {
        let bytes = m.ram.read::<7>(m.rip).unwrap();
        system(&mut m, &bytes).unwrap();
    }
    m.frame.gpr[0] = 40;
    system(&mut m, &[15, 0, 0xd8]).unwrap();
    m
}

#[test]
fn switch_to_tss_and_restore_exact_fault_frame() {
    let mut m = configured();
    m.iretq().unwrap();
    assert_eq!((m.control.cpl, m.rip, m.ss, m.cs), (3, USER, 0x23, 0x1b));
    let fault = m.ram.read::<3>(USER).unwrap();
    assert_eq!(
        system(&mut m, &fault),
        Err(Error::Control(Fault::Protection))
    );
    assert_eq!(m.control.cr2, 0);
    m.deliver(Event::GeneralProtection(0)).unwrap();
    assert_eq!(
        (m.rip, m.cs, m.ss, m.frame.gpr[RSP]),
        (GP, 8, 0, KSTACK - 48)
    );
    for (i, expected) in [0, USER, 0x1b, 0x10202, USTACK, 0x23]
        .into_iter()
        .enumerate()
    {
        assert_eq!(m.ram.word(KSTACK - 48 + 8 * i as u64).unwrap(), expected);
    }
    // IRETQ does not implicitly pop a fault's error code.
    assert!(m.iretq().is_err());
    assert_eq!(m.frame.gpr[RSP], KSTACK - 48);
    m.frame.gpr[RSP] += 8;
    m.iretq().unwrap();
    assert_eq!(
        (m.control.cpl, m.rip, m.frame.gpr[RSP], m.frame.rflags),
        (3, USER, USTACK, 0x10202)
    );
}

#[test]
fn pending_irq_respects_sti_shadow_and_restores_unaligned_stack() {
    let mut m = configured();
    m.frame.gpr[RSP] -= 3;
    assert_eq!(m.deliver(Event::Interrupt(32)), Err(Error::Masked));
    system(&mut m, &[0xfb]).unwrap();
    assert_eq!(m.deliver(Event::Interrupt(32)), Err(Error::Masked));
    system(&mut m, &[0xf4]).unwrap();
    let next = m.rip;
    assert!(m.control.halted);
    m.deliver(Event::Interrupt(32)).unwrap();
    assert!(!m.control.halted);
    assert_eq!((m.frame.gpr[RSP], m.rip), (RETURN - 16 - 40, IRQ));
    assert_eq!(m.frame.rflags & 512, 0);
    m.iretq().unwrap();
    assert_eq!((m.rip, m.frame.gpr[RSP]), (next, RETURN - 3));
    assert!(m.control.accepts_maskable(&m.frame));
}

#[test]
fn ist_and_trap_gate_keep_if_and_switch_stack() {
    let mut m = configured();
    m.frame.rflags = 0x203;
    m.ram.write(TSS + 36, &KSTACK.to_le_bytes()).unwrap();
    m.ram.write(IDT + 32 * 16 + 4, &[1, 0x8f]).unwrap();
    m.deliver(Event::Interrupt(32)).unwrap();
    assert_eq!(m.frame.gpr[RSP], KSTACK - 40);
    assert_eq!(m.frame.rflags, 0x203);
    m.frame.cf = 0;
    m.iretq().unwrap();
    assert_eq!((m.frame.gpr[RSP], m.frame.cf), (RETURN, 1));
}

#[test]
fn invalid_gate_never_changes_the_guest() {
    for (offset, byte, err) in [
        (2, 0, Error::Descriptor),
        (4, 8, Error::Descriptor),
        (5, 14, Error::NotPresent),
        (5, 0x89, Error::Descriptor),
        (10, 1, Error::Address),
        (14, 1, Error::Descriptor),
    ] {
        let mut m = configured();
        m.ram.write(IDT + 32 * 16 + offset, &[byte]).unwrap();
        m.frame.rflags = 0x202;
        m.control.halted = true;
        let sentinel = m.ram.read::<48>(RETURN - 48).unwrap();
        let pc = m.rip;
        assert_eq!(m.deliver(Event::Interrupt(32)), Err(err));
        assert_eq!(
            (m.frame.gpr[RSP], m.frame.rflags, m.rip),
            (RETURN, 0x202, pc)
        );
        assert!(m.control.halted);
        assert_eq!(m.ram.read::<48>(RETURN - 48).unwrap(), sentinel);
    }
}

#[test]
fn reject_partial_table_and_cross_boundary_stack() {
    let mut m = configured();
    m.frame.rflags = 0x202;
    assert_eq!(m.deliver(Event::Interrupt(33)), Err(Error::Limit));
    assert_eq!(m.load_table(0xaff7, true), Err(Error::Address));
    m.frame.gpr[RSP] = 0xb010;
    let sentinel = m.ram.read::<24>(0xafe8).unwrap();
    assert_eq!(m.deliver(Event::Interrupt(32)), Err(Error::Address));
    assert_eq!(m.ram.read::<24>(0xafe8).unwrap(), sentinel);
    assert_eq!(m.frame.gpr[RSP], 0xb010);
    m.frame.gpr[RSP] = 8;
    assert_eq!(m.deliver(Event::Interrupt(32)), Err(Error::Address));
    assert!(m.ram.write(u64::MAX, &[1]).is_err());
}

#[test]
fn bad_iret_and_busy_tss_fail_without_committing() {
    let mut m = configured();
    assert_eq!(m.load_task(40), Err(Error::Descriptor));
    for (slot, invalid) in [
        (0, 1u64 << 47),
        (8, 0),
        (8, 0x0b),
        (16, 1 << 17),
        (24, 1 << 48),
        (32, 0),
        (32, 0x10),
    ] {
        let value = m.ram.word(RETURN + slot).unwrap();
        m.ram.write(RETURN + slot, &invalid.to_le_bytes()).unwrap();
        let before = (m.rip, m.cs, m.ss, m.frame.gpr[RSP], m.frame.rflags);
        assert!(m.iretq().is_err());
        assert_eq!(
            before,
            (m.rip, m.cs, m.ss, m.frame.gpr[RSP], m.frame.rflags)
        );
        m.ram.write(RETURN + slot, &value.to_le_bytes()).unwrap();
    }
    m.iretq().unwrap();
    assert_eq!(m.load_table(0x2800, false), Err(Error::Privilege));
    assert_eq!(m.load_task(40), Err(Error::Privilege));
    assert_eq!(m.control.cpl, 3);
}

#[test]
fn restricted_jit_accepts_no_memory_operands() {
    assert_eq!(jit_len(&[0x83, 0, 1]), None);
    assert_eq!(jit_len(&[0x48, 0x83, 2, 3]), None);
    assert_eq!(jit_len(&[0xb8, 1, 2, 3]), None);
    assert_eq!(jit_len(&[0x0f, 0x05]), None);
    let mut m = configured();
    assert_eq!(system(&mut m, &[0x0f, 0x05]), Err(Error::Unsupported));
}

#[test]
fn loop_and_jump_preserve_flags_and_check_branch_before_decrement() {
    let mut m = rewrite_image().unwrap();
    m.frame.gpr[1] = 2;
    m.frame.rflags = 0x247;
    m.rip = REWRITE + 13;
    system(&mut m, &[0xe2, 0xfb]).unwrap();
    assert_eq!(
        (m.rip, m.frame.gpr[1], m.frame.rflags),
        (REWRITE + 10, 1, 0x247)
    );
    m.rip += 3;
    system(&mut m, &[0xe2, 0xfb]).unwrap();
    assert_eq!(
        (m.rip, m.frame.gpr[1], m.frame.rflags),
        (REWRITE + 15, 0, 0x247)
    );
    m.rip = REWRITE + 45;
    let bytes = instruction(&mut m).unwrap();
    system(&mut m, &bytes).unwrap();
    assert_eq!((m.rip, m.frame.gpr[1]), (REWRITE + 10, 0));
    m.rip = (1 << 47) - 3;
    assert_eq!(system(&mut m, &[0xe2, 0x10]), Err(Error::Address));
    assert_eq!((m.rip, m.frame.gpr[1]), ((1 << 47) - 3, 0));
}

#[test]
fn alias_write_changes_instruction_and_execute_permission_is_rechecked() {
    let mut m = rewrite_image().unwrap();
    m.rip += 10;
    assert_eq!(&instruction(&mut m).unwrap()[..3], &[0x83, 0xc0, 1]);
    let new = m.ram.read::<8>(PHYSICAL).unwrap();
    m.store(LINEAR + 0x70a, &new, 0).unwrap();
    assert_eq!(&instruction(&mut m).unwrap()[..5], &[0xb8, 42, 0, 0, 0]);
    m.control.paging.set_nxe(true);
    m.ram
        .write(0xb010, &((1u64 << 63) | 0x2007).to_le_bytes())
        .unwrap();
    m.control.paging.flush();
    assert_eq!(instruction(&mut m), Err(Error::PageFault(17)));
}

fn timer_image() -> Machine {
    let mut m = configured();
    for (port, value) in [
        (0x20, 0x11),
        (0x21, 0x20),
        (0x21, 4),
        (0x21, 1),
        (0x21, 0xfe),
        (0x43, 0x34),
        (0x40, 3),
        (0x40, 0),
    ] {
        m.frame.gpr[0] = value;
        system(&mut m, &[0xe6, port]).unwrap();
    }
    m.rip = ENTRY + 22;
    m.ram.write(m.rip, &[0xfb, 0xf4, 0xf4]).unwrap();
    m.ram.write(IRQ, &[0xe6, 0x20, 0x48, 0xcf]).unwrap();
    m.frame.gpr[0] = 0x20;
    m
}

#[test]
fn periodic_irq_wakes_hlt_and_requires_eoi_before_next_delivery() {
    let mut m = timer_image();
    let mut t = Translator::for_dispatch();
    for cycle in [336, 587] {
        if cycle == 336 {
            assert_eq!(m.step(&mut t), Ok(Step::System)); // STI
        }
        assert_eq!(m.step(&mut t), Ok(Step::System)); // HLT
        assert!(m.control.halted && m.can_wake());
        let resume = m.rip;
        assert_eq!(m.step(&mut t), Ok(Step::Exception(Event::Interrupt(32))));
        assert_eq!((m.rip, m.cycles), (IRQ, cycle));
        assert_eq!(m.ram.word(m.frame.gpr[RSP]).unwrap(), resume);
        assert!(!m.control.halted);
        m.pics.byte(0x20, Some(0x0b)).unwrap();
        assert_eq!(m.pics.byte(0x20, None), Ok(1));
        m.step(&mut t).unwrap(); // OUT EOI
        assert_eq!(m.pics.byte(0x20, None), Ok(0));
        assert_eq!(m.step(&mut t), Ok(Step::Returned));
        assert_eq!(m.rip, resume);
    }
}

#[test]
fn timer_latches_while_masked_and_respects_sti_shadow() {
    let mut m = timer_image();
    let mut t = Translator::for_dispatch();
    m.pics.byte(0x21, Some(0xff)).unwrap();
    m.cycles = 336;
    m.step(&mut t).unwrap();
    assert_eq!(m.pics.byte(0x20, None), Ok(1));
    m.pics.byte(0x21, Some(0xfe)).unwrap();
    assert!(!m.can_wake());
    m.step(&mut t).unwrap();
    assert!(m.control.halted);
    m.pics.byte(0x21, Some(0xff)).unwrap();
    assert_eq!(m.step(&mut t), Err(Error::Control(Fault::Halted)));
    m.pics.byte(0x21, Some(0xfe)).unwrap();
    assert_eq!(m.step(&mut t), Ok(Step::Exception(Event::Interrupt(32))));
    assert_eq!(m.cycles, 338);
}

#[test]
fn int3_delivers_vector_three_while_masked_and_iret_resumes_after_cc() {
    let mut t = Translator::for_dispatch();
    for (kind, flags) in [(0x8e, 2), (0x8e, 0x202), (0x8f, 0x202)] {
        let mut m = configured();
        let mut g = gate(IRQ);
        g[5] = kind;
        m.ram.write(IDT + 48, &g).unwrap();
        m.rip = 0x2fff;
        m.ram.write(m.rip, &[0xcc]).unwrap();
        m.ram.write(IRQ, &[0x48, 0xcf]).unwrap();
        m.frame.rflags = flags;
        assert_eq!(m.step(&mut t), Ok(Step::Exception(Event::Breakpoint)));
        assert_eq!((m.rip, m.frame.gpr[RSP], m.cycles), (IRQ, RETURN - 40, 1));
        assert_eq!(m.ram.word(RETURN - 40), Ok(0x3000));
        assert_eq!(m.ram.word(RETURN - 24), Ok(flags));
        assert_eq!(m.frame.rflags, if kind == 0x8f { flags } else { 2 });
        assert_eq!(m.step(&mut t), Ok(Step::Returned));
        assert_eq!(
            (m.rip, m.frame.gpr[RSP], m.frame.rflags),
            (0x3000, RETURN, flags)
        );
    }
}

#[test]
fn int3_user_gate_checks_dpl_and_presence_before_committing_rip() {
    let mut t = Translator::for_dispatch();
    for access in [0xee, 0x8e, 0x6e, 0xe9] {
        let mut m = configured();
        let mut g = gate(IRQ);
        g[5] = access;
        m.ram.write(IDT + 48, &g).unwrap();
        m.ram.write(IDT + 11 * 16, &gate(GP)).unwrap();
        m.ram.write(USER, &[0xcc]).unwrap();
        m.iretq().unwrap();
        let outcome = m.step(&mut t);
        if access == 0xee {
            assert_eq!(outcome, Ok(Step::Exception(Event::Breakpoint)));
            assert_eq!(m.ram.word(KSTACK - 40), Ok(USER + 1));
            assert_eq!(m.ram.word(KSTACK - 24), Ok(0x202));
            m.iretq().unwrap();
            assert_eq!(
                (m.rip, m.control.cpl, m.frame.gpr[RSP]),
                (USER + 1, 3, USTACK)
            );
        } else {
            let event = if access == 0x6e {
                Event::SegmentNotPresent(26)
            } else {
                Event::GeneralProtection(26)
            };
            assert_eq!(outcome, Ok(Step::Exception(event)));
            assert_eq!((m.rip, m.cycles), (GP, 0));
            assert_eq!(m.ram.word(KSTACK - 48), Ok(26));
            assert_eq!(m.ram.word(KSTACK - 40), Ok(USER));
            assert_eq!(m.ram.word(KSTACK - 24), Ok(0x10202));
        }
    }
}

#[test]
fn com1_timeout_wakes_hlt_and_guest_reads_the_real_byte() {
    use crate::io::Width;
    let mut m = timer_image();
    let mut t = Translator::for_dispatch();
    // Extend the test IDT through vector 36. Keep IRQ0 masked even when
    // its first edge precedes the receive timeout.
    m.ram.write(0x2810, &591u16.to_le_bytes()).unwrap();
    let idt = m.ram.read::<7>(ENTRY + 7).unwrap();
    m.rip = ENTRY + 7;
    system(&mut m, &idt).unwrap();
    m.ram.write(IDT + 36 * 16, &gate(IRQ)).unwrap();
    m.ram.write(IRQ, &[0xec, 0x48, 0xcf]).unwrap(); // in al,dx; iretq
    m.rip = ENTRY + 22;
    m.pics.byte(0x21, Some(0xef)).unwrap();
    for (port, value) in [
        (0x3fb, 0x83),
        (0x3f8, 1),
        (0x3f9, 0),
        (0x3fb, 3),
        (0x3fa, 0x81),
        (0x3fc, 8),
        (0x3f9, 1),
    ] {
        m.frame.gpr[0] = value;
        m.port(port, Width::Byte, true).unwrap();
    }
    m.frame.gpr[prisma_runtime::executor::gpr::RDX] = 0x3f8;
    assert_eq!(m.step(&mut t), Ok(Step::System)); // sti
    m.serial.receive(b'P', m.cycles, &mut m.pics);
    let wake = m.cycles + 34_723;
    assert_eq!(m.step(&mut t), Ok(Step::System)); // hlt
    assert!(m.control.halted && m.can_wake());
    let resume = m.rip;
    assert_eq!(m.step(&mut t), Ok(Step::Exception(Event::Interrupt(36))));
    assert_eq!((m.rip, m.cycles), (IRQ, wake));
    assert_eq!(m.pics.byte(0x20, None), Ok(1));
    m.port(0x3fa, Width::Byte, false).unwrap();
    assert_eq!(m.frame.gpr[0] & 255, 0xcc);
    assert_eq!(m.step(&mut t), Ok(Step::System));
    assert_eq!(m.frame.gpr[0] & 255, u64::from(b'P'));
    m.pics.byte(0x20, Some(0x64)).unwrap();
    assert_eq!(m.step(&mut t), Ok(Step::Returned));
    assert_eq!(m.rip, resume);
    assert!(!m.can_wake());
}

#[test]
fn com1_fifo_priority_overrun_and_reset() {
    use crate::io::Width;
    let mut m = timer_image();
    m.pics.byte(0x21, Some(0xef)).unwrap();
    for (port, value) in [(0x3fa, 0xc1), (0x3fc, 8), (0x3f9, 5)] {
        m.frame.gpr[0] = value;
        m.port(port, Width::Byte, true).unwrap();
    }
    for i in 0..13 {
        m.serial.receive(i, m.cycles, &mut m.pics);
    }
    assert_eq!(m.pics.acknowledge(), None);
    m.serial.receive(13, m.cycles, &mut m.pics);
    assert_eq!(m.pics.acknowledge(), Some(36));
    m.pics.byte(0x20, Some(0x20)).unwrap();
    for i in 14..17 {
        m.serial.receive(i, m.cycles, &mut m.pics);
    }
    assert_eq!(m.pics.acknowledge(), None);
    let mut read = |port| {
        m.port(port, Width::Byte, false).unwrap();
        m.frame.gpr[0] & 255
    };
    assert_eq!(read(0x3fa), 0xc6);
    assert_eq!(read(0x3fd), 0x63);
    assert_eq!(read(0x3fd), 0x61);
    assert_eq!(read(0x3fa), 0xc4);
    for i in 0..16 {
        assert_eq!(read(0x3f8), i);
    }
    assert_eq!(read(0x3fd), 0x60);
    assert_eq!(read(0x3fa), 0xc1);
    assert_eq!(m.serial.wake_deadline(), None);
    m.serial.receive(b'Q', m.cycles, &mut m.pics);
    m.frame.gpr[0] = 0xc3;
    m.port(0x3fa, Width::Byte, true).unwrap();
    assert_eq!(m.serial.wake_deadline(), None);
    m.port(0x3fd, Width::Byte, false).unwrap();
    assert_eq!(m.frame.gpr[0] & 255, 0x60);
}
