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
    let mut m = Machine::new(0xb000);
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
    let len = match code {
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
            let value = m.ram.word(rsp)?;
            m.frame.gpr[usize::from(*pop - 0x58)] = value;
            m.frame.gpr[RSP] = rsp + 8;
            1
        }
        [0x52, ..] => {
            let addr = rsp.checked_sub(8).ok_or(Error::Address)?;
            m.ram.write(addr, &m.frame.gpr[2].to_le_bytes())?;
            m.frame.gpr[RSP] = addr;
            1
        }
        _ => {
            let (_, len) = m.control.step(&mut m.frame, code).map_err(Error::Control)?;
            m.rip += len as u64;
            m.frame.rflags &= !(1 << 16);
            return Ok(());
        }
    };
    m.control.after_ordinary();
    m.frame.rflags &= !(1 << 16);
    m.rip += len;
    Ok(())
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
    m.rip += block.guest_bytes as u64;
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
        let bytes = m.ram.read::<15>(m.rip)?;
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
        let bytes = m.ram.read::<15>(m.rip)?;
        if let Some(len) = jit_len(&bytes) {
            execute(&mut m, &mut translator, &bytes[..len])?;
            blocks += 1;
        } else {
            system(&mut m, &bytes)?;
        }
    }
    Err(Error::Execution)
}
