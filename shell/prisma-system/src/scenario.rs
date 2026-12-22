//! Closed test image. Only register-only instructions cross the JIT boundary.
use super::control::Fault;
use super::events::{Error, Event, Machine};
use prisma_runtime::executor::{execute_block, gpr::RSP, EXIT_NORMAL};
use prisma_translator::Translator;

type Result<T> = std::result::Result<T, Error>;
const ENTRY: u64 = 0x2000;
const IRQ: u64 = 0x2100;
const GP: u64 = 0x2200;
const USER: u64 = 0x2300;
const GDT: u64 = 0x3000;
const IDT: u64 = 0x4000;
const TSS: u64 = 0x5000;
const KSTACK: u64 = 0x8000;
const RETURN: u64 = 0x9000;
const USTACK: u64 = 0xa008;
const IRQ_VECTOR: u8 = 32;
const BUDGET: usize = 32;

fn gate(handler: u64) -> [u8; 16] {
    let mut gate = [0; 16];
    gate[..2].copy_from_slice(&(handler as u16).to_le_bytes());
    gate[2] = 8;
    gate[5] = 0x8e;
    gate[6..12].copy_from_slice(&handler.to_le_bytes()[2..]);
    gate
}

fn image() -> Result<Machine> {
    image_with_size(0xb000)
}

fn image_with_size(size: usize) -> Result<Machine> {
    let mut m = Machine::new(size);
    // Identity map the existing diagnostic images with a 2 MiB leaf.
    for (ptr, value) in [(0, 0x1007u64), (0x1000, 0x6007), (0x6000, 0x87)] {
        m.ram.write(ptr, &value.to_le_bytes())?;
    }
    m.rip = ENTRY;
    m.frame.gpr[RSP] = RETURN;
    // Far return frame for entering the user part of the test.
    for (i, value) in [USER, 0x1b, 0x202, USTACK, 0x23].into_iter().enumerate() {
        m.ram.write(RETURN + i as u64 * 8, &value.to_le_bytes())?;
    }
    let descriptors = [
        0u64,
        0x00af_9b00_0000_ffff,
        0x00cf_9300_0000_ffff,
        0x00af_fb00_0000_ffff,
        0x00cf_f300_0000_ffff,
        0x8900_0000_0067 | (TSS << 16),
        0,
    ];
    for (i, value) in descriptors.into_iter().enumerate() {
        m.ram.write(GDT + i as u64 * 8, &value.to_le_bytes())?;
    }
    m.ram.write(TSS + 4, &KSTACK.to_le_bytes())?;
    m.ram.write(IDT + 16 * 13, &gate(GP))?;
    m.ram.write(IDT + 16 * u64::from(IRQ_VECTOR), &gate(IRQ))?;
    // LGDT and LIDT use RIP-relative pseudo-descriptors in the image.
    for (pc, op, ptr, limit, base) in [
        (ENTRY, 0x15, 0x2800u64, 55u16, GDT),
        (ENTRY + 7, 0x1d, 0x2810, 527, IDT),
    ] {
        m.ram.write(pc, &[15, 1, op])?;
        m.ram
            .write(pc + 3, &((ptr - pc - 7) as i32).to_le_bytes())?;
        m.ram.write(ptr, &limit.to_le_bytes())?;
        m.ram.write(ptr + 2, &base.to_le_bytes())?;
    }
    // mov eax,40 (TSS selector); ltr ax; sti; hlt; iretq
    m.ram.write(
        ENTRY + 14,
        &[0xb8, 40, 0, 0, 0, 0x0f, 0, 0xd8, 0xfb, 0xf4, 0x48, 0xcf],
    )?;
    m.ram.write(IRQ, &[0x83, 0xc0, 1, 0x48, 0xcf])?; // add eax,1; iretq
                                                     // pop rcx (error); pop rdx (saved RIP); add rdx,3; push rdx; iretq
    m.ram
        .write(GP, &[0x59, 0x5a, 0x48, 0x83, 0xc2, 3, 0x52, 0x48, 0xcf])?;
    // Write CR2 at CPL3. The handler skips the faulting instruction.
    m.ram.write(USER, &[15, 0x22, 0xd0, 0x83, 0xc0, 1])?;
    Ok(m)
}

fn system(m: &mut Machine, code: &[u8]) -> Result<()> {
    let pc = m.rip;
    let rsp = m.frame.gpr[RSP];
    if m.control.halted {
        return Err(Error::Control(Fault::Halted));
    }
    let len = match code {
        [15, 0xa2, ..] => {
            super::mmu::cpuid(&mut m.frame);
            2
        }
        [15, 1, 0x38, ..] => {
            // INVLPG [rax]
            m.privileged()?;
            if super::events::canonical(m.frame.gpr[0]).is_ok() {
                m.control.paging.flush();
            }
            3
        }
        [0x48, op @ (0xa1 | 0xa3), address @ ..] if address.len() >= 8 => {
            let addr = u64::from_le_bytes(address[..8].try_into().map_err(|_| Error::Unsupported)?);
            if *op == 0xa1 {
                m.frame.gpr[0] = u64::from_le_bytes(m.load(addr, m.control.cpl)?);
            } else {
                m.store(addr, &m.frame.gpr[0].to_le_bytes(), m.control.cpl)?;
            }
            10
        }
        [15, 0x30 | 0x32 | 5, ..] | [15, 1, 0xf8, ..] | [0x48, 15, 7, ..] => return m.fast(code),
        [15, 1, kind @ (0x15 | 0x1d), a, b, c, d, ..] => {
            let displacement = i32::from_le_bytes([*a, *b, *c, *d]);
            let address = pc
                .wrapping_add(7)
                .wrapping_add_signed(i64::from(displacement));
            m.load_table(address, *kind == 0x1d)?;
            7
        }
        [15, 0, 0xd8, ..] => {
            m.load_task(m.frame.gpr[0] as u16)?;
            3
        }
        [0x48, 0xcf, ..] => return m.iretq(),
        [pop @ (0x59 | 0x5a), ..] => {
            let value = u64::from_le_bytes(m.load(rsp, m.control.cpl)?);
            m.frame.gpr[usize::from(*pop - 0x58)] = value;
            m.frame.gpr[RSP] = rsp.wrapping_add(8);
            1
        }
        [0x52, ..] => {
            let addr = rsp.checked_sub(8).ok_or(Error::Address)?;
            m.store(addr, &m.frame.gpr[2].to_le_bytes(), m.control.cpl)?;
            m.frame.gpr[RSP] = addr;
            1
        }
        _ => {
            let (_, len) = m.control.step(&mut m.frame, code).map_err(Error::Control)?;
            m.rip = pc.wrapping_add(len as u64);
            m.frame.rflags &= !(1 << 16);
            return Ok(());
        }
    };
    m.control.after_ordinary();
    m.frame.rflags &= !(1 << 16);
    m.rip = pc.wrapping_add(len);
    Ok(())
}

// Decode only the byte count needed by the accepted subset. In particular, a
// one-byte HLT at the end of a page must not fetch from the following page.
fn instruction(m: &mut Machine) -> Result<[u8; 15]> {
    let mut bytes = [0u8; 15];
    let mut n = 0;
    loop {
        bytes[n] = m.fetch::<1>(m.rip.wrapping_add(n as u64))?[0];
        n += 1;
        let (rex, body) = match &bytes[..n] {
            [0x40..=0x4f, rest @ ..] => (1, rest),
            other => (0, other),
        };
        let len = match body {
            [] | [15] | [15, 1] => continue,
            [15, 1, 0x15 | 0x1d, ..] => 7,
            [15, 0 | 1 | 0x20 | 0x22, ..] => 3,
            [15, ..] => 2,
            [0x83, ..] => 3,
            [0xb8..=0xba, ..] => 5,
            [0xa1 | 0xa3, ..] if bytes[0] == 0x48 => 9,
            _ => 1,
        } + rex;
        if n >= len {
            return Ok(bytes);
        }
    }
}

fn jit_len(code: &[u8]) -> Option<usize> {
    match code {
        [0xb8..=0xba, _, _, _, _, ..] => Some(5),
        [0x83, 0xc0, _, ..] => Some(3),
        [0x48, 0x83, 0xc2, _, ..] => Some(4),
        _ => None,
    }
}

fn execute(m: &mut Machine, translator: &mut Translator, bytes: &[u8]) -> Result<()> {
    let (block, end) = translator
        .translate_dispatch_instruction(m.rip, bytes)
        .map_err(|_| Error::Unsupported)?;
    if end || block.code.is_empty() || block.guest_bytes != bytes.len() {
        return Err(Error::Unsupported);
    }
    m.frame.exit_reason = EXIT_NORMAL;
    execute_block(&block.code, &mut m.frame).map_err(|_| Error::Execution)?;
    if m.frame.exit_reason != EXIT_NORMAL {
        return Err(Error::Execution);
    }
    m.control.after_ordinary();
    m.frame.rflags &= !(1 << 16);
    m.rip = m.rip.wrapping_add(block.guest_bytes as u64);
    Ok(())
}

#[derive(Default, Debug)]
pub(super) struct Report {
    pub(super) blocks: usize,
    pub(super) returns: usize,
    pub(super) irq: Option<u64>,
    pub(super) fault: Option<u64>,
    pub(super) resume: Option<u64>,
    pub(super) rax: u64,
}

pub(super) fn run() -> Result<Report> {
    let mut m = image()?;
    let mut translator = Translator::for_dispatch();
    let mut report = Report::default();
    for _ in 0..BUDGET {
        if m.control.halted {
            if report.irq.is_some() {
                return Err(Error::Unsupported);
            }
            let next = m.rip;
            m.deliver(Event::Interrupt(IRQ_VECTOR))?;
            if m.rip != IRQ || m.ram.word(m.frame.gpr[RSP])? != next || m.frame.rflags & 512 != 0 {
                return Err(Error::Descriptor);
            }
            report.irq = Some(next);
        }
        if m.rip == USER + 6 {
            report.rax = m.frame.gpr[0];
            if report.blocks == 4
                && report.returns == 3
                && report.irq == Some(ENTRY + 24)
                && report.fault == Some(USER)
                && report.resume == Some(USER + 3)
                && report.rax == 42
                && m.control.cr2 == 0
                && m.frame.gpr[1] == 0
                && m.frame.gpr[RSP] == USTACK
                && m.control.cpl == 3
                && m.cs == 0x1b
                && m.ss == 0x23
                && m.control.accepts_maskable(&m.frame)
            {
                return Ok(report);
            }
            return Err(Error::Execution);
        }
        let bytes = instruction(&mut m)?;
        if let Some(len) = jit_len(&bytes) {
            execute(&mut m, &mut translator, &bytes[..len])?;
            report.blocks += 1;
        } else {
            let pc = m.rip;
            match system(&mut m, &bytes) {
                Err(Error::Control(Fault::Protection)) if pc == USER && report.fault.is_none() => {
                    m.deliver(Event::GeneralProtection(0))?;
                    if m.rip != GP
                        || m.frame.gpr[RSP] != KSTACK - 48
                        || m.control.cpl != 0
                        || m.ss != 0
                    {
                        return Err(Error::Descriptor);
                    }
                    report.fault = Some(m.ram.word(m.frame.gpr[RSP] + 8)?);
                }
                Err(err) => return Err(err),
                Ok(()) if bytes.starts_with(&[0x48, 0xcf]) => {
                    report.returns += 1;
                    if pc == GP + 7 {
                        report.resume = Some(m.rip);
                    }
                }
                Ok(()) => {}
            }
        }
    }
    Err(Error::Execution)
}

// The fault handler installs a non-identity user mapping with a guest MOV.
// No host repair or guest RIP adjustment is allowed between fault and retry.
const LINEAR: u64 = 0x10000;
const PHYSICAL: u64 = 0xc000;
const PTE: u64 = 0xb000 + (LINEAR >> 12) * 8;
const PF: u64 = 0x2500;
fn paged_image() -> Result<Machine> {
    let mut m = image_with_size(0xe000)?;
    m.ram.write(0x6000, &0xb007u64.to_le_bytes())?;
    for i in 0..14 {
        let value = (i << 12) | if i == 2 || i == 10 { 7u64 } else { 3 };
        m.ram.write(0xb000 + i * 8, &value.to_le_bytes())?;
    }
    m.ram.write(IDT + 14 * 16, &gate(PF))?;
    m.ram.write(PHYSICAL, &41u64.to_le_bytes())?;
    // Read address widths, enable CR0.WP and reload CR3 through the guest.
    let mut setup = vec![
        0xb8, 8, 0, 0, 0x80, 15, 0xa2, 15, 0x20, 0xc1, 15, 0x22, 0xc1, 15, 0x20, 0xe1, 15, 0x22,
        0xe1, 15, 0x20, 0xd9, 15, 0x22, 0xd9, 0x48, 0xcf,
    ];
    m.ram.write(ENTRY + 22, &setup)?;
    setup.clear();
    setup.extend([0x48, 0xa1]);
    setup.extend(LINEAR.to_le_bytes());
    setup.extend([0x83, 0xc0, 1, 0x48, 0xa3]);
    setup.extend(LINEAR.to_le_bytes());
    m.ram.write(USER, &setup)?;
    let mut handler = vec![0x59, 15, 0x20, 0xd2, 0xb8];
    handler.extend(((PHYSICAL | 7) as u32).to_le_bytes());
    handler.extend([0x48, 0xa3]);
    handler.extend(PTE.to_le_bytes());
    handler.extend([15, 0x20, 0xd0, 15, 1, 0x38, 0x48, 0xcf]);
    m.ram.write(PF, &handler)?;
    Ok(m)
}

pub(super) fn paging() -> Result<(u64, u64, u64)> {
    let mut m = paged_image()?;
    let mut translator = Translator::for_dispatch();
    let mut fault = None;
    for _ in 0..40 {
        if m.rip == USER + 23 {
            let result = m.ram.word(PHYSICAL)?;
            if fault == Some(USER)
                && result == 42
                && m.ram.word(PTE)? == PHYSICAL | 0x67
                && m.frame.gpr[1] == 4
                && m.frame.gpr[2] == LINEAR
                && m.control.cr2 == LINEAR
                && m.control.cpl == 3
                && m.frame.gpr[RSP] == USTACK
            {
                return Ok((m.control.cr2, PHYSICAL, result));
            }
            return Err(Error::Execution);
        }
        let bytes = instruction(&mut m)?;
        if let Some(len) = jit_len(&bytes) {
            execute(&mut m, &mut translator, &bytes[..len])?;
        } else if let Err(e) = system(&mut m, &bytes) {
            if e != Error::PageFault(4)
                || m.rip != USER
                || m.control.cr2 != LINEAR
                || fault.is_some()
                || m.frame.gpr[0] != 0x3028
            {
                return Err(e);
            }
            fault = Some(m.rip);
            m.deliver(Event::PageFault(4))?;
            if m.rip != PF || m.control.cpl != 0 || m.ram.word(KSTACK - 40)? != USER {
                return Err(Error::Execution);
            }
        }
    }
    Err(Error::Execution)
}

#[cfg(test)]
#[path = "paging_tests.rs"]
mod paging_tests;
#[cfg(test)]
#[path = "scenario_tests.rs"]
mod tests;

// A separate image primes MSRs from guest instructions and enters CPL3 via IRETQ.
// The service touches only guest registers. Android never receives a syscall number.
pub(super) fn fast_call() -> Result<(u64, u64, usize)> {
    const SERVICE: u64 = 0x2400;
    let mut m = image()?;
    // SYSRETQ derives SS and CS from STAR. Arrange matching user descriptors.
    m.ram
        .write(GDT + 24, &0x00cf_f300_0000_ffffu64.to_le_bytes())?;
    m.ram
        .write(GDT + 32, &0x00af_fb00_0000_ffffu64.to_le_bytes())?;
    m.ram.write(RETURN + 8, &0x23u64.to_le_bytes())?;
    m.ram.write(RETURN + 32, &0x1bu64.to_le_bytes())?;
    let mut code = Vec::new();
    for (index, value) in [
        (0xc000_0080u32, 0x501u64),
        (0xc000_0081, 0x0010_0008_0000_0000),
        (0xc000_0082, SERVICE),
        (0xc000_0084, 0x200),
        (0xc000_0101, 0x6000),
        (0xc000_0102, 0x7000),
    ] {
        for (op, word) in [
            (0xb9, index),
            (0xba, (value >> 32) as u32),
            (0xb8, value as u32),
        ] {
            code.push(op);
            code.extend(word.to_le_bytes());
        }
        code.extend([0x0f, 0x30, 0x0f, 0x32]); // wrmsr; rdmsr
    }
    code.extend([0x48, 0xcf]); // iretq to user
    m.ram.write(ENTRY + 7, &code)?;
    // mov eax,39; syscall; add eax,1
    m.ram
        .write(USER, &[0xb8, 39, 0, 0, 0, 15, 5, 0x83, 0xc0, 1])?;
    // swapgs; add eax,2; swapgs; sysretq
    m.ram.write(
        SERVICE,
        &[15, 1, 0xf8, 0x83, 0xc0, 2, 15, 1, 0xf8, 0x48, 15, 7],
    )?;
    let mut translator = Translator::for_dispatch();
    let mut blocks = 0;
    let mut service = None;
    let mut resume = None;
    for _ in 0..48 {
        if m.rip == USER + 10 {
            if m.frame.gpr[0] == 42
                && blocks == 21
                && m.frame.gs_base == 0x6000
                && m.frame.gpr[RSP] == USTACK
                && m.control.accepts_maskable(&m.frame)
                && m.control.cpl == 3
                && m.cs == 35
                && m.ss == 27
            {
                return Ok((
                    service.ok_or(Error::Execution)?,
                    resume.ok_or(Error::Execution)?,
                    blocks,
                ));
            }
            return Err(Error::Execution);
        }
        if m.rip == SERVICE {
            if m.control.cpl != 0
                || m.cs != 8
                || m.ss != 16
                || m.frame.rflags & 512 != 0
                || m.frame.gpr[1] != USER + 7
                || m.frame.gpr[11] != 0x202
                || m.frame.gpr[RSP] != USTACK
            {
                return Err(Error::Execution);
            }
            service = Some(m.rip);
        }
        if m.rip == SERVICE + 3 && m.frame.gs_base != 0x7000 {
            return Err(Error::Execution);
        }
        if m.rip == USER + 7 {
            if m.frame.gpr[0] != 41 || m.frame.rflags != 0x202 || m.control.cpl != 3 {
                return Err(Error::Execution);
            }
            resume = Some(m.rip);
        }
        let bytes = instruction(&mut m)?;
        if let Some(len) = jit_len(&bytes) {
            execute(&mut m, &mut translator, &bytes[..len])?;
            blocks += 1;
        } else {
            system(&mut m, &bytes)?;
        }
    }
    Err(Error::Execution)
}
