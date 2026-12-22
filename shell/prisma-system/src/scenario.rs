//! Closed test image. Only register-only instructions cross the JIT boundary.
use super::cpu::Step;
use super::events::{Error, Event, Machine};
#[cfg(test)]
use super::{
    control::Fault,
    cpu::{instruction, system},
};
use prisma_runtime::executor::gpr::RSP;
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
            m.raise(Event::Interrupt(IRQ_VECTOR))?;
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
        let pc = m.rip;
        match m.step(&mut translator)? {
            Step::Translated => report.blocks += 1,
            Step::Exception(Event::GeneralProtection(0))
                if pc == USER && report.fault.is_none() =>
            {
                if m.rip != GP || m.frame.gpr[RSP] != KSTACK - 48 || m.control.cpl != 0 || m.ss != 0
                {
                    return Err(Error::Descriptor);
                }
                report.fault = Some(m.ram.word(m.frame.gpr[RSP] + 8)?);
            }
            Step::Exception(_) => return Err(Error::Execution),
            Step::Syscall | Step::Sysret => return Err(Error::Execution),
            Step::Returned => {
                report.returns += 1;
                if pc == GP + 7 {
                    report.resume = Some(m.rip);
                }
            }
            Step::System => {}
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
    // Read address widths and reload CR0, CR4 and CR3 through the guest.
    let setup = [
        0xb8, 8, 0, 0, 0x80, 15, 0xa2, 15, 0x20, 0xc1, 15, 0x22, 0xc1, 15, 0x20, 0xe1, 15, 0x22,
        0xe1, 15, 0x20, 0xd9, 15, 0x22, 0xd9, 0x48, 0xcf,
    ];
    m.ram.write(ENTRY + 22, &setup)?;
    let mut setup = Vec::new();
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

// Enter with cached flat 32-bit segments, as for a protected-mode loader.
// GDT, CR4.PAE, CR3, EFER.LME and CR0.PG are set by guest instructions.
const BOOT: u64 = 0x8100;
const ROOT: u64 = 0xd000;
fn bootstrap() -> Result<Machine> {
    let mut m = paged_image()?;
    m.control.paging = super::mmu::Paging::protected();
    m.cs = 56;
    m.rip = BOOT;
    m.ram
        .write(GDT + 56, &0x00cf_9b00_0000_ffffu64.to_le_bytes())?;
    m.ram.write(0x8200, &63u16.to_le_bytes())?;
    m.ram.write(0x8202, &(GDT as u32).to_le_bytes())?;
    m.ram.write(ROOT, &0x1007u64.to_le_bytes())?;
    // Leave the default root invalid to catch any ignored CR3 write.
    m.ram.write(0, &[0; 8])?;
    let mut code = vec![15, 1, 0x15, 0, 0x82, 0, 0];
    for (op, word, tail) in [
        (0xb8, 0x20u32, &[15, 0x22, 0xe0][..]),
        (0xb8, ROOT as u32, &[15, 0x22, 0xd8]),
        (0xb9, 0xc000_0080, &[]),
        (0xba, 0, &[]),
        (0xb8, 0x900, &[15, 0x30, 15, 0x32]),
        (0xb8, 0x8001_0011, &[15, 0x22, 0xc0]),
    ] {
        code.push(op);
        code.extend(word.to_le_bytes());
        code.extend(tail);
    }
    code.push(0xea);
    code.extend((ENTRY as u32).to_le_bytes());
    code.extend(8u16.to_le_bytes());
    m.ram.write(BOOT, &code)?;
    Ok(m)
}

fn enter_long(m: &mut Machine, translator: &mut Translator) -> Result<usize> {
    use super::mmu::Mode;
    let mut blocks = 0;
    for _ in 0..16 {
        let before = m.control.paging.mode;
        match m.step(translator)? {
            Step::Translated => blocks += 1,
            Step::System => {}
            _ => return Err(Error::Execution),
        }
        if m.control.paging.mode == Mode::Long64 {
            if before != Mode::Compatibility32
                || m.rip != ENTRY
                || m.cs != 8
                || blocks != 6
                || m.control.paging.read(3) != ROOT
                || !m.control.paging.nxe()
                || m.ram.word(ROOT)? & 32 == 0
            {
                return Err(Error::Execution);
            }
            return Ok(blocks);
        }
    }
    Err(Error::Execution)
}

#[cfg(test)]
#[path = "boot_tests.rs"]
mod boot_tests;

pub(super) fn paging() -> Result<(u64, u64, u64, usize)> {
    let mut m = bootstrap()?;
    let mut translator = Translator::for_dispatch();
    let blocks = enter_long(&mut m, &mut translator)?;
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
                return Ok((m.control.cr2, PHYSICAL, result, blocks));
            }
            return Err(Error::Execution);
        }
        let pc = m.rip;
        if let Step::Exception(event) = m.step(&mut translator)? {
            if event != Event::PageFault(4)
                || pc != USER
                || m.control.cr2 != LINEAR
                || fault.is_some()
                || m.frame.gpr[0] != 0x3028
                || m.rip != PF
                || m.control.cpl != 0
                || m.ram.word(KSTACK - 40)? != USER
            {
                return Err(Error::Execution);
            }
            fault = Some(pc);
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
        match m.step(&mut translator)? {
            Step::Translated => blocks += 1,
            Step::Exception(_) => return Err(Error::Execution),
            _ => {}
        }
    }
    Err(Error::Execution)
}

// Loop over one translated ADD, then replace it through a second virtual page.
// The final branch to the original RIP must see the new MOV and HLT.
const REWRITE: u64 = 0x2700;
fn rewrite_image() -> Result<Machine> {
    let mut m = paged_image()?;
    m.rip = REWRITE;
    m.ram.write(PTE, &0x2003u64.to_le_bytes())?;
    m.ram.write(PHYSICAL, &[0xb8, 42, 0, 0, 0, 0xf4, 0, 0])?;
    let mut code = vec![
        0xb9, 3, 0, 0, 0, 0xb8, 38, 0, 0, 0, 0x83, 0xc0, 1, 0xe2, 0xfb,
    ];
    for (op, addr) in [
        (0xa3, PHYSICAL + 8),
        (0xa1, PHYSICAL),
        (0xa3, LINEAR + 0x70a),
    ] {
        code.extend([0x48, op]);
        code.extend(addr.to_le_bytes());
    }
    code.extend([0xeb, (-37i8) as u8]);
    m.ram.write(REWRITE, &code)?;
    Ok(m)
}

pub(super) fn rewrite() -> Result<(u64, u64)> {
    let mut m = rewrite_image()?;
    let mut translator = Translator::for_dispatch();
    for _ in 0..20 {
        if m.control.halted {
            let counts = (m.cache.hits, m.cache.changes);
            if m.rip != REWRITE + 16
                || m.frame.gpr[0] != 42
                || m.frame.gpr[1] != 0
                || m.ram.word(PHYSICAL + 8)? != 41
                || counts != (2, 1)
            {
                return Err(Error::Execution);
            }
            m.cache.clear();
            return Ok(counts);
        }
        m.step(&mut translator)?;
    }
    Err(Error::Execution)
}

#[cfg(test)]
#[path = "scalar_tests.rs"]
mod scalar_tests;

#[cfg(test)]
#[path = "simd_tests.rs"]
mod simd_tests;
