//! Bounded direct Linux entry. Only the independently verified lab kernel is admitted.
//! Optional fixed initramfs. No network, host syscall forwarding or external CPU engine.
#[cfg(all(
    any(target_os = "linux", target_os = "android"),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
pub mod disk_lab;
mod initramfs;
#[cfg(all(
    any(target_os = "linux", target_os = "android"),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
mod lab;
#[cfg(all(
    any(target_os = "linux", target_os = "android"),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
pub mod parrot_lab;
#[cfg(all(
    any(target_os = "linux", target_os = "android"),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
pub mod systemd_lab;
use super::{
    control::Fault,
    cpu::Step,
    events::{Error, Event, Machine},
};
use prisma_cache::sha256::{sha256, to_hex};
use prisma_runtime::executor::gpr::RSI;
use prisma_translator::Translator;

const EXPECTED: &str = "a3fbe888297f0f4fcb961bd124e41f429b232f7095f17af75f2690532052a606";
const LENGTH: usize = 14_328_320;
const RAM: usize = 96 << 20;
// One page directory with 512 large pages covers exactly this profile.
const LIVE_RAM: usize = 1 << 30;
const PARAMS: u64 = 0x10000;
const CMDLINE: u64 = 0x20000;
const GDT: u64 = 0x5000;
const SHORT_RUN: usize = 1_048_576;
const LIMIT: usize = 16 * SHORT_RUN;
const CMD: &[u8] = b"console=ttyS0 earlyprintk=serial nokaslr\0";

type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, PartialEq, Eq)]
struct Layout {
    offset: usize,
    size: usize,
    header_end: usize,
    base: u64,
}

fn layout(image: &[u8]) -> Result<Layout> {
    if image.len() < 0x270 || image[510..512] != [0x55, 0xaa] || &image[514..518] != b"HdrS" {
        return Err(Error::Descriptor);
    }
    let u16at = |i| u16::from_le_bytes([image[i], image[i + 1]]);
    let u32at = |i| u32::from_le_bytes([image[i], image[i + 1], image[i + 2], image[i + 3]]);
    let offset = 512
        * (1 + if image[0x1f1] == 0 {
            4
        } else {
            usize::from(image[0x1f1])
        });
    let header_end = 0x202 + usize::from(image[0x201]);
    let size = usize::try_from(u64::from(u32at(0x1f4)) * 16).map_err(|_| Error::Limit)?;
    if u16at(0x206) < 0x20c
        || image[0x211] & 1 == 0
        || u16at(0x236) & 1 == 0
        || image[0x234] == 0
        || header_end < 0x264
        || header_end > offset
    {
        return Err(Error::Unsupported);
    }
    let base = u64::from_le_bytes(
        image[0x258..0x260]
            .try_into()
            .map_err(|_| Error::Descriptor)?,
    );
    let align = u64::from(u32at(0x230));
    let init = u64::from(u32at(0x260));
    if size <= 512
        || offset.checked_add(size).ok_or(Error::Limit)? > image.len()
        || base < 0x10_0000
        || !align.is_power_of_two()
        || base & (align - 1) != 0
        || init < size as u64
        || base.checked_add(init).ok_or(Error::Limit)? > RAM as u64
        || u32at(0x238) < CMD.len() as u32 - 1
    {
        return Err(Error::Limit);
    }
    Ok(Layout {
        offset,
        size,
        header_end,
        base,
    })
}

fn load(image: &[u8]) -> Result<Machine> {
    load_with_ram(image, RAM)
}

fn load_with_ram(image: &[u8], size: usize) -> Result<Machine> {
    if size != LIVE_RAM && (!(RAM..=160 << 20).contains(&size) || !size.is_multiple_of(2 << 20)) {
        return Err(Error::Limit);
    }
    if image.len() != LENGTH || to_hex(sha256(image)) != EXPECTED {
        return Err(Error::Image);
    }
    let l = layout(image)?;
    let mut m = Machine::try_new(size)?;
    let ram = &mut m.ram;
    ram.write(l.base, &image[l.offset..l.offset + l.size])?;
    ram.write(PARAMS + 0x1f1, &image[0x1f1..l.header_end])?;
    ram.write(PARAMS + 0x210, &[0xff])?;
    ram.write(PARAMS + 0x214, &(l.base as u32).to_le_bytes())?;
    ram.write(PARAMS + 0x218, &[0; 8])?;
    ram.write(PARAMS + 0x228, &(CMDLINE as u32).to_le_bytes())?;
    ram.write(CMDLINE, CMD)?;
    // The low reserved hole is excluded from usable memory in E820.
    ram.write(PARAMS + 0x1e8, &[3])?;
    for (i, (start, size, kind)) in [
        (0u64, 0x9f000u64, 1u32),
        (0x9f000, 0x61000, 2),
        (0x100000, size as u64 - 0x100000, 1),
    ]
    .into_iter()
    .enumerate()
    {
        let addr = PARAMS + 0x2d0 + i as u64 * 20;
        ram.write(addr, &start.to_le_bytes())?;
        ram.write(addr + 8, &size.to_le_bytes())?;
        ram.write(addr + 16, &kind.to_le_bytes())?;
    }
    ram.write(0x1000, &0x2003u64.to_le_bytes())?;
    ram.write(0x2000, &0x3003u64.to_le_bytes())?;
    for page in 0..(size as u64 >> 21) {
        ram.write(0x3000 + page * 8, &((page << 21) | 0x83).to_le_bytes())?;
    }
    ram.write(GDT + 16, &0x00af_9b00_0000_ffffu64.to_le_bytes())?;
    ram.write(GDT + 24, &0x00cf_9300_0000_ffffu64.to_le_bytes())?;
    ram.write(GDT - 10, &31u16.to_le_bytes())?;
    ram.write(GDT - 8, &GDT.to_le_bytes())?;
    m.control.paging.write(3, 0x1000).map_err(Error::Control)?;
    m.load_table(GDT - 10, false)?;
    m.cs = 16;
    m.ss = 24;
    m.ds = 24;
    m.es = 24;
    m.frame.gpr[RSI] = PARAMS;
    m.frame.rflags = 2;
    m.rip = l.base + 512;
    Ok(m)
}

#[derive(Default, Debug)]
struct StopContext {
    // Keep only recent non-sequential high-half transfers. This is not a call stack.
    transfers: [(u64, u64); 12],
    next: usize,
    exception: Option<(Event, u64, usize, u64)>,
    maskable: bool,
    first_user: Option<(usize, u64, u64)>,
    first_syscall: Option<(usize, u64, u64)>,
    first_sysret: Option<(usize, u64, u64)>,
    serial_irqs: usize,
    irq_count: usize,
    first_irq: Option<(u8, usize, u64, u64)>,
    breakpoint: Option<(usize, u64, u64)>,
    breakpoint_return: Option<(usize, u64)>,
    resumed: Option<usize>,
}

impl StopContext {
    fn observe(&mut self, pc: u64, target: u64) {
        if pc >= 0xffff_8000_0000_0000 && !(1..=15).contains(&target.wrapping_sub(pc)) {
            self.transfers[self.next] = (pc, target);
            self.next = (self.next + 1) % self.transfers.len();
        }
    }

    fn irq_summary(&self) -> String {
        let Some((vector, step, pc, _)) = self.first_irq else {
            return String::new();
        };
        let resume = self.resumed.map_or_else(
            || "retorno pendiente".to_owned(),
            |n| format!("IRETQ verificado en {n}"),
        );
        let mut summary = format!(
            "IRQ de reloj {} · vector {vector:#x} · primera en {step} · RIP {pc:#x} · {resume}\n",
            self.irq_count
        );
        if self.serial_irqs != 0 {
            summary.push_str(&format!(
                "IRQ4 de COM1 {} · vector 0x34\n",
                self.serial_irqs
            ));
        }
        summary
    }

    fn halt_summary(&self) -> String {
        let irq = if self.maskable {
            "IRQ habilitadas"
        } else {
            "IRQ enmascaradas"
        };
        let mut result = format!("HLT · {irq}");
        if let Some((event, pc, step, cr2)) = self.exception {
            result.push_str(&format!(
                "\nÚltima excepción {event:?} en {pc:#x} · paso {step}"
            ));
            if matches!(event, Event::PageFault(_)) {
                result.push_str(&format!(" · CR2 {cr2:#x}"));
            }
        }
        for &(from, to) in self.transfers[self.next..]
            .iter()
            .chain(&self.transfers[..self.next])
            .rev()
            .take(3)
        {
            if from != 0 {
                result.push_str(&format!("\nSalto {from:#x} → {to:#x}"));
            }
        }
        result
    }
}

#[derive(Debug)]
struct Report {
    fpu: super::fpu::Usage,
    first_fence: Option<(u64, prisma_ir::FenceKind)>,
    fences: u64,
    steps: usize,
    path: u64,
    moved: Option<u64>,
    jit: usize,
    hits: u64,
    decoded: u64,
    entry: u64,
    last: u64,
    pc: u64,
    op: [u8; 4],
    reason: Error,
    serial: String,
    dropped: usize,
    output: String,
    context: StopContext,
    check: OutputCheck,
}

#[cfg(any(test, target_os = "android"))]
const EXTENDED: usize = u32::MAX as usize;
const OUTPUT: [(usize, u64); 5] = [
    (4 << 20, 0xcccc_cccc_cccc_cccc),
    (8 << 20, 0x1000_e9a8_fbff_ff44),
    (16 << 20, 0x9090_9090_9090_9090),
    (32 << 20, 0x545f_4859_5045_5256),
    (64_253_108, 0xe78a_f183_008b_f183),
];

#[cfg(test)]
const REFERENCE: [&str; 5] = [
    "4d7e8b12fdb16ccc0a2e5712ea49be2dccfa3777cd015cc1490f64145aae0324",
    "00489b228bd39b52fb9251b85c2b2e94528a55e8524d9592eb23d30a28277d1a",
    "5ff6e0cbdcc9fac03ab7ffd731b908e755b3ee1cc85a105f7b64a99e5cb6a630",
    "add5a4a780356b0daacbab142cde9f54977742276007c50e5b407f4cd78ed785",
    "4fbc0697232f48926dc155fcb5edc6692fd23afc8ec3f6f5b214d17be5eaeb4d",
];

// Read-only evidence for this identity-mapped, non-randomized lab image.
// The guest chooses where to jump. The probe never changes RIP.
#[derive(Debug)]
struct EntrySample {
    address: u64,
    first: [u8; 16],
    retired_at: Option<usize>,
}

impl EntrySample {
    fn from_elf(elf: &[u8]) -> Option<Self> {
        fn field<const N: usize>(bytes: &[u8], at: usize) -> Option<[u8; N]> {
            bytes.get(at..)?.get(..N)?.try_into().ok()
        }
        if elf.get(..7)? != b"\x7fELF\x02\x01\x01" || u16::from_le_bytes(field(elf, 18)?) != 62 {
            return None;
        }
        let address = u64::from_le_bytes(field(elf, 24)?);
        let table = usize::try_from(u64::from_le_bytes(field(elf, 32)?)).ok()?;
        let stride = usize::from(u16::from_le_bytes(field(elf, 54)?));
        let count = usize::from(u16::from_le_bytes(field(elf, 56)?));
        if stride != 56 || count > 128 {
            return None;
        }
        let headers = elf.get(table..)?.get(..stride * count)?;
        for h in headers.chunks_exact(stride) {
            if u32::from_le_bytes(field(h, 0)?) != 1 {
                continue;
            }
            let offset = u64::from_le_bytes(field(h, 8)?);
            let physical = u64::from_le_bytes(field(h, 24)?);
            let filesz = u64::from_le_bytes(field(h, 32)?);
            let Some(delta) = address.checked_sub(physical) else {
                continue;
            };
            if delta.checked_add(16)? > filesz {
                continue;
            }
            if offset.checked_add(filesz)? > elf.len() as u64 {
                return None;
            }
            let start = usize::try_from(offset.checked_add(delta)?).ok()?;
            return Some(Self {
                address,
                first: field(elf, start)?,
                retired_at: None,
            });
        }
        None
    }

    fn retired(&mut self, m: &Machine, pc: u64, steps: usize) {
        if self.retired_at.is_none() && pc == self.address && m.ram.read(pc) == Ok(self.first) {
            self.retired_at = Some(steps);
        }
    }
}

#[derive(Debug, Default)]
struct OutputCheck {
    entry: Option<EntrySample>,
    samples: usize,
    at: usize,
    size: usize,
    digest: String,
}

impl OutputCheck {
    // A matching suffix triggers a measurement. It does not prove correctness.
    fn observe(&mut self, m: &Machine, base: u64, steps: usize) -> Result<()> {
        #[cfg(test)]
        if steps & ((1 << 26) - 1) == 0 {
            println!(
                "ELF progress steps={steps} rip={:#x} samples={}",
                m.rip, self.samples
            );
        }
        let Some(&(len, tail)) = OUTPUT.get(self.samples) else {
            return Ok(());
        };
        let bytes = m.ram.region(base, len)?;
        if bytes[len - 8..] != tail.to_be_bytes() {
            return Ok(());
        }
        self.digest = to_hex(sha256(bytes));
        self.size = len;
        self.at = steps;
        #[cfg(test)]
        {
            assert_eq!(
                self.digest, REFERENCE[self.samples],
                "ELF bytes={len} steps={steps}"
            );
            println!(
                "ELF verified steps={steps} bytes={len} sha256={}",
                self.digest
            );
        }

        self.samples += 1;
        if self.samples == OUTPUT.len() {
            self.entry = EntrySample::from_elf(bytes);
            #[cfg(test)]
            assert_eq!(self.entry.as_ref().map(|e| e.address), Some(0x3adeec0));
        }
        Ok(())
    }
}

// Stop on a completed Linux panic line before the post-panic delay loop.
fn panic_line(tx: &[u8]) -> bool {
    let Some(line) = tx.strip_suffix(b"\n") else {
        return false;
    };
    let line = line.rsplit(|b| *b == b'\n').next().unwrap_or_default();
    let marker = b"Kernel panic - not syncing:";
    line.starts_with(marker)
        || (line.starts_with(b"[")
            && line.splitn(2, |b| *b == b']').nth(1).is_some_and(|msg| {
                msg.strip_prefix(b" ")
                    .is_some_and(|s| s.starts_with(marker))
            }))
}

#[cfg(test)]
fn trace(
    m: Machine,
    limit: usize,
    mut progress: impl FnMut(usize, u64, usize, usize) -> Result<bool>,
) -> Report {
    trace_console(m, limit, |n, pc, jit, size, _, _| {
        progress(n, pc, jit, size).map(|ok| ok.then_some(0))
    })
}

#[inline]
fn poll_interval(limit: usize, user_started: bool) -> usize {
    // Only the console exceeds the fixed diagnostic budget. No change to
    // the deterministic stop points of the two probes.
    if user_started && limit > u32::MAX as usize {
        SHORT_RUN / 16
    } else {
        SHORT_RUN
    }
}

#[test]
fn faster_uart_polling_only_after_userspace_in_the_interactive_profile() {
    assert_eq!(poll_interval(EXTENDED, true), SHORT_RUN);
    assert_eq!(poll_interval(LIMIT, true), SHORT_RUN);
    if let Some(limit) = boot_budget(true, true, true) {
        assert_eq!(poll_interval(limit, false), SHORT_RUN);
        assert_eq!(poll_interval(limit, true), 65_536);
    }
}

fn trace_console(
    mut m: Machine,
    limit: usize,
    mut progress: impl FnMut(usize, u64, usize, usize, &[u8], &mut [u8]) -> Result<Option<usize>>,
) -> Report {
    // The initrd changes the memory map and control flow. The reference
    // addresses below belong to a cold boot with no ramdisk.
    #[cfg(test)]
    let bare_reference = m.interpret_only && m.ram.word(PARAMS + 0x218) == Ok(0);
    let mut context = StopContext::default();
    let mut output_check = OutputCheck::default();
    let mut t = Translator::for_dispatch();
    let entry = m.rip;
    let mut last = entry;
    let mut steps: usize = 0;
    let mut path = 0u64;
    let mut moved = None;
    let mut jit = 0;
    let mut serial_len = 0;
    let mut poll_mask = SHORT_RUN - 1;
    let reason = loop {
        if steps >= limit {
            break Error::Limit;
        }
        if steps & poll_mask == 0 {
            poll_mask = poll_interval(limit, context.first_user.is_some()) - 1;
            let mut buf = [0u8; 16];
            let room = m.serial.input_room();
            match progress(
                steps,
                m.rip,
                jit,
                output_check.size,
                &m.serial.tx,
                &mut buf[..room],
            ) {
                Ok(Some(n)) if n <= room => {
                    for byte in &buf[..n] {
                        m.serial.receive(*byte, m.cycles, &mut m.pics);
                    }
                }
                Ok(Some(_)) => break Error::Execution,
                Ok(None) => break Error::Cancelled,
                Err(e) => break e,
            }
        }
        let pc = m.rip;
        let sp = m.frame.gpr[prisma_runtime::executor::gpr::RSP];
        let from_user = m.control.cpl == 3;
        match m.step(&mut t) {
            Ok(Step::Exception(Event::Interrupt(vector))) => {
                // Linux remaps the primary PIC to 0x30 before enabling ttyS0.
                if vector == 0x34 {
                    context.serial_irqs += 1;
                } else {
                    context.irq_count += 1;
                }
                context.first_irq.get_or_insert((vector, steps + 1, pc, sp));
            }
            Ok(Step::Exception(Event::Breakpoint)) => {
                context.breakpoint.get_or_insert((steps + 1, pc, m.rip));
            }
            Ok(Step::Exception(event)) => {
                context.exception = Some((event, pc, steps + 1, m.control.cr2))
            }
            Ok(step) => {
                // IRETQ arriving at CPL 3 and faulting fetches are not user retirements.
                if from_user && context.first_user.is_none() {
                    context.first_user = Some((steps + 1, pc, m.rip));
                }
                // Report transfers separately: a return need not belong to the same task.
                match step {
                    Step::Syscall if from_user && m.control.cpl == 0 => {
                        context.first_syscall.get_or_insert((steps + 1, pc, m.rip));
                    }
                    Step::Sysret if !from_user && m.control.cpl == 3 => {
                        context.first_sysret.get_or_insert((steps + 1, pc, m.rip));
                    }
                    _ => {}
                }
                if step == Step::Returned
                    && context.breakpoint.is_some()
                    && context.breakpoint_return.is_none()
                {
                    context.breakpoint_return = Some((steps + 1, m.rip));
                }
                if step == Step::Returned && context.resumed.is_none() {
                    if let Some((_, _, resume, stack)) = context.first_irq {
                        if (m.rip, m.frame.gpr[prisma_runtime::executor::gpr::RSP])
                            == (resume, stack)
                        {
                            context.resumed = Some(steps + 1);
                        }
                    }
                }
                if step == Step::Translated {
                    jit += 1;
                }
                if let Some(entry) = &mut output_check.entry {
                    entry.retired(&m, pc, steps + 1);
                }
            }
            Err(e) => break e,
        }
        context.observe(pc, m.rip);
        // Compare paths with the test-only scalar run, including all GPRs.
        path = path.rotate_left(7) ^ pc;
        for word in m.frame.gpr {
            path = path.wrapping_mul(0x100000001b3) ^ word;
        }
        if moved.is_none() && pc >= entry + LENGTH as u64 {
            moved = Some(pc);
        }
        steps += 1;
        #[cfg(test)]
        if steps == 65536 && bare_reference {
            assert_eq!(path, 0xf033_b3c4_e965_cd86);
        }
        #[cfg(test)]
        if steps == 328_741 && bare_reference {
            // First corrected RIP-relative CMP in the relocated decompressor.
            assert_eq!(pc, 0x4dc5265);
            assert_eq!(m.rip, 0x4dc526c);
            assert_eq!(path, 0x72e9_4750_db07_3300);
        }
        #[cfg(test)]
        if steps == 533_079 && bare_reference {
            assert_eq!(path, 0x6783_5448_b235_27f8);
        }
        #[cfg(test)]
        if steps == 1_048_576 && bare_reference {
            assert_eq!(path, 0x8455_79d6_ac4c_98b3);
        }
        #[cfg(test)]
        if steps == LIMIT && bare_reference {
            assert_eq!(path, 0x0cce_1455_3bb9_ed85);
            let first = m.ram.region(entry - 512, 1 << 20).unwrap();
            assert_eq!(
                to_hex(sha256(first)),
                "696036e519a75bc0a2cdcccbe966a87cde452dfb58e661e908ecd8adc8d9cc7e"
            );
        }
        #[cfg(test)]
        if bare_reference && m.profile == super::mmu::Profile::Current {
            match steps {
                1_241_570_662 => {
                    assert_eq!(
                        (m.rip, path),
                        (0xffff_ffff_8134_8231, 0x3653_c091_bdc9_7de2)
                    );
                    assert_eq!(m.fetch::<5>(m.rip), Ok([0x3e, 0x4c, 15, 0xab, 0x28]));
                    assert_eq!(m.fences, 55);
                    assert_eq!(
                        m.first_fence,
                        Some((0xffff_ffff_8100_1d51, prisma_ir::FenceKind::Lfence))
                    );
                }
                1_241_570_663 => assert_eq!(m.rip, 0xffff_ffff_8134_8236),
                1_264_963_248 => {
                    assert_eq!(
                        (m.rip, path),
                        (0xffff_ffff_813e_e115, 0x4ef4_e615_deef_622a)
                    );
                    assert_eq!(m.fetch::<5>(m.rip), Ok([0x48, 15, 0xac, 0xd0, 32]));
                    assert_eq!(m.fences, 126);
                }
                1_264_963_249 => assert_eq!(m.rip, 0xffff_ffff_813e_e11a),
                1_335_452_924 => {
                    assert_eq!(
                        (m.rip, path),
                        (0xffff_ffff_83b6_62d7, 0x99be_cd99_7803_de42)
                    );
                    assert_eq!((m.frame.gpr[2] as u16, m.frame.gpr[0] as u8), (0xcfb, 1));
                    assert_eq!(m.fetch::<1>(m.rip), Ok([0xee]));
                }
                1_335_452_925 => assert_eq!(m.rip, 0xffff_ffff_83b6_62d8),
                1_429_754_397 => {
                    assert_eq!(
                        (m.rip, path),
                        (0xffff_ffff_814d_2a44, 0x90a6_be51_7473_6780)
                    );
                    assert_eq!(m.fetch::<4>(m.rip), Ok([0xf3, 0x90, 0xc3, 0xcc]));
                }
                1_429_754_398 => assert_eq!(m.rip, 0xffff_ffff_814d_2a46),
                1_474_644_459 => {
                    assert_eq!(
                        (m.rip, path),
                        (0xffff_ffff_83ae_5ef9, 0x62e5_e94a_f822_c616)
                    );
                    assert_eq!(m.fetch::<4>(m.rip), Ok([0xe4, 0x87, 0xfe, 0xc0]));
                }
                1_474_644_460 => {
                    assert_eq!(m.rip, 0xffff_ffff_83ae_5efb);
                    assert_eq!(m.frame.gpr[0] as u8, 0xff);
                }
                1_474_644_462 => assert_eq!(m.rip, 0xffff_ffff_83ae_5eff),
                1_520_563_349 => {
                    assert_eq!(
                        (m.rip, path),
                        (0xffff_ffff_81d0_1780, 0xc4f8_e802_0bc0_413f)
                    );
                    assert_eq!(m.fetch::<4>(m.rip), Ok([0xee, 0x89, 0xe8, 0xee]));
                    assert_eq!(m.frame.gpr[2] as u16, 0x4e);
                }
                1_520_563_350 => assert_eq!(m.rip, 0xffff_ffff_81d0_1781),
                _ => {}
            }
        }
        #[cfg(test)]
        if m.interpret_only && !bare_reference && m.profile == super::mmu::Profile::Current {
            match steps {
                1_474_674_045 => {
                    assert_eq!(
                        (m.rip, path),
                        (0xffff_ffff_8176_dc31, 0x5e7a_265a_6dd8_2798)
                    );
                    assert_eq!(m.fetch::<5>(m.rip), Ok([0x65, 0x48, 0x0f, 0xc1, 0x02]));
                }
                1_474_674_046 => assert_eq!(m.rip, 0xffff_ffff_8176_dc36),
                _ => {}
            }
        }
        #[cfg(test)]
        if m.interpret_only && m.profile == super::mmu::Profile::Current {
            let (probe, hash) = if bare_reference {
                (1_521_016_586, 0x63b6_0c09_3e0d_4789)
            } else {
                (1_529_327_288, 0x8675_5f87_83be_e6ea)
            };
            if steps == probe {
                assert_eq!((m.rip, path), (0xffff_ffff_81cf_973c, hash));
                assert_eq!(m.fetch::<4>(m.rip), Ok([0xec, 0x48, 0x83, 0xc4]));
                assert_eq!(m.frame.gpr[2] as u16, 0x2f9);
            } else if steps == probe + 1 {
                assert_eq!(m.rip, 0xffff_ffff_81cf_973d);
                assert_eq!(m.frame.gpr[0] as u8, 0xff);
            }
        }
        #[cfg(test)]
        if m.interpret_only && m.profile == super::mmu::Profile::Current {
            let (probe, hash) = if bare_reference {
                (1_524_499_164, 0x79ca_5d35_317e_6090)
            } else {
                (1_532_096_302, 0xbc8a_6c2b_eb96_621e)
            };
            if steps == probe {
                assert_eq!((m.rip, path), (0xffff_ffff_81df_9e6e, hash));
                assert_eq!(m.fetch::<4>(m.rip), Ok([0xec, 0xbb, 0x10, 0]));
                assert_eq!(m.frame.gpr[2] as u16, 0x64);
            } else if steps == probe + 1 {
                assert_eq!(m.rip, 0xffff_ffff_81df_9e6f);
                assert_eq!(m.frame.gpr[0] as u8, 0xff);
            }
        }
        #[cfg(test)]
        if m.interpret_only && m.profile == super::mmu::Profile::Current {
            let (jump, hash) = if bare_reference {
                (1_968_244_145, 0x1050_2010_15dc_6991)
            } else {
                (1_975_661_726, 0xbd5f_0c11_0ab5_6d97)
            };
            if steps == jump {
                assert_eq!((m.rip, path), (0xffff_ffff_8199_5326, hash));
                assert_eq!(m.fetch::<6>(m.rip), Ok([0x2e, 0xe9, 0x14, 0x95, 0x7f, 0]));
            } else if steps == jump + 1 {
                assert_eq!(m.rip, 0xffff_ffff_8218_e840);
            }
        }
        #[cfg(test)]
        if m.interpret_only && !bare_reference && m.profile == super::mmu::Profile::Current {
            match steps {
                3_188_359_916 => {
                    assert_eq!(
                        (m.rip, path),
                        (0xffff_ffff_8100_1892, 0x644a_9399_219f_34e9)
                    );
                    // Linux replaced the seven NOPs in the original ELF.
                    assert_eq!(m.fetch::<4>(m.rip), Ok([15, 0, 0x2d, 0xa7]));
                    assert_eq!(m.control.cpl, 0);
                    assert!(context.first_user.is_none());
                    assert_eq!(context.serial_irqs, 1);
                }
                3_188_359_917 => {
                    assert_eq!(m.rip, 0xffff_ffff_8100_1899);
                    assert_ne!(m.frame.rflags & 0x40, 0);
                }
                3_188_375_534 => {
                    assert_eq!(context.first_user, Some((steps, 0x40b300, 0x40b304)));
                    assert_eq!(m.control.cpl, 3);
                }
                3_188_412_550 => {
                    assert_eq!(
                        (m.rip, path, m.control.cpl),
                        (0x4a2fd1, 0x82f6_8dc9_1d67_bcdb, 3)
                    );
                    assert_eq!(m.fetch::<3>(m.rip), Ok([0x3e, 0xff, 0xe0]));
                }
                3_188_412_551 => {
                    assert_eq!(m.rip, m.frame.gpr[0]);
                    assert_eq!(m.control.cpl, 3);
                }
                3_188_441_379 => {
                    assert_eq!(
                        context.first_syscall,
                        Some((steps, 0x40d31e, 0xffff_ffff_8100_0080))
                    );
                    assert_eq!(m.control.cpl, 0);
                }
                3_188_441_389 => {
                    assert_eq!(
                        (m.rip, path),
                        (0xffff_ffff_8100_00ad, 0x7168_b43d_5437_da26)
                    );
                    assert_eq!(
                        m.fetch::<7>(m.rip),
                        Ok([0x65, 0xff, 0x35, 0x60, 0xdf, 0xf1, 2])
                    );
                }
                3_188_441_390 => {
                    assert_eq!(m.rip, 0xffff_ffff_8100_00b4);
                    assert_eq!(m.frame.gpr[prisma_runtime::executor::gpr::RSP], sp - 8);
                }
                3_188_441_666 => {
                    assert_eq!(
                        context.first_sysret,
                        Some((steps, 0xffff_ffff_8100_01c8, 0x40d320))
                    );
                    assert_eq!(m.control.cpl, 3);
                }
                3_188_517_712 => {
                    assert_eq!(
                        (m.rip, path, m.control.cpl),
                        (0x401284, 0x731e_7980_94a2_eb94, 3)
                    );
                    assert_eq!(
                        m.fetch::<7>(m.rip),
                        Ok([0xf2, 0xff, 0x25, 0x6d, 0x2c, 0x21, 0])
                    );
                }
                3_188_517_713 => {
                    let target = u64::from_le_bytes(m.load(0x613ef8, 3).unwrap());
                    assert_eq!(m.rip, target);
                }
                3_188_595_502 => {
                    assert_eq!(
                        (m.rip, path, m.control.cpl),
                        (0x45437e, 0x7c93_e615_6b54_e7d8, 3)
                    );
                    assert_eq!(
                        m.fetch::<8>(m.rip),
                        Ok([0x66, 15, 0x74, 0xe0, 0x66, 15, 0xd7, 0xd4])
                    );
                }
                3_188_595_504 => {
                    assert_eq!((m.rip, m.control.cpl), (0x454386, 3));
                }
                3_188_610_982 => {
                    assert_eq!(
                        (m.rip, path, m.control.cpl),
                        (0x403653, 0xeee5_228f_fa0b_e9a4, 3)
                    );
                    assert_eq!(m.fetch::<5>(m.rip), Ok([0x66, 15, 0x70, 0xc0, 0]));
                }
                3_188_610_983 => {
                    assert_eq!((m.rip, m.control.cpl), (0x403658, 3));
                    let byte = m.frame.gpr[prisma_runtime::executor::gpr::RSI] as u8;
                    assert_eq!(m.frame.xmm(0), Some([byte; 16]));
                }
                3_188_619_373 => {
                    assert_eq!(
                        (m.rip, path, m.control.cpl),
                        (0x43037a, 0x94ac_6d0c_76ca_efc1, 3)
                    );
                    assert_eq!(m.fetch::<4>(m.rip), Ok([0x66, 15, 0x12, 15]));
                }
                3_188_619_377 => {
                    assert_eq!((m.rip, m.control.cpl), (0x43038c, 3));
                    for (lane, reg) in [(1, prisma_runtime::executor::gpr::RDI), (2, RSI)] {
                        let expected = m.load::<16>(m.frame.gpr[reg], 3).unwrap();
                        assert_eq!(m.frame.xmm(lane), Some(expected));
                    }
                }
                3_188_632_548 => {
                    assert_eq!(
                        (m.rip, path, m.control.cpl),
                        (0x4edd5c, 0xfed8_81cf_d136_1540, 3)
                    );
                    assert_eq!(m.fetch::<4>(m.rip), Ok([0x66, 15, 0x76, 0xc0]));
                }
                3_188_632_550 => {
                    assert_eq!((m.rip, m.control.cpl), (0x4edd67, 3));
                    assert_eq!(m.load::<16>(0x613ca0, 3), Ok([0xff; 16]));
                }
                3_188_665_034 => {
                    assert_eq!(
                        (m.rip, path, m.control.cpl),
                        (0x4142a9, 0x4363_1c3a_8f15_0b73, 3)
                    );
                    assert_eq!(m.fetch::<5>(m.rip), Ok([0xf3, 0x48, 15, 0x1e, 0xc8]));
                }
                3_188_665_036 => {
                    assert_eq!((m.rip, m.control.cpl), (0x4142b2, 3));
                    assert_eq!(m.frame.gpr[0], 0);
                }
                _ => {}
            }
        }
        #[cfg(test)]
        if bare_reference && m.profile == super::mmu::Profile::X87 && steps == 1_183_143_221 {
            assert_eq!(
                (m.rip, path),
                (0xffff_ffff_83ae_39d0, 0xc265_059f_444c_e4fe)
            );
        }
        #[cfg(test)]
        // Exact post-entry traces below use the pre-x87 CPUID profile.
        if bare_reference && m.profile == super::mmu::Profile::PreFpu && steps >= 983_936_038 {
            // Inspect only the five bytes at this physical text location.
            // Never modify a guest mapping or read through a host pointer.
            if steps == 983_936_038 {
                assert_eq!(m.ram.read::<5>(0x21861dd), Ok([0xe8, 0x96, 0x98, 0, 0]));
            }
            if steps == 1_013_462_586 {
                let patched = [0x2e, 0x2e, 0x2e, 0x31, 0xc0];
                assert_eq!(m.ram.read::<5>(0x21861dd), Ok(patched));
            }
            // Keep diagnostic milestones tied to the verified lab image.
            match steps {
                983_936_038 => assert_eq!(
                    (m.rip, path),
                    (0x0000_0000_03ad_eec0, 0xdb35_0726_a975_2dbd)
                ),
                983_936_039 => assert_eq!(
                    output_check.entry.as_ref().unwrap().retired_at,
                    Some(983_936_039)
                ),
                983_936_193 => assert_eq!(
                    (m.rip, path),
                    (0x0000_0000_03ac_cbc8, 0xa0ce_f826_22bb_72b5)
                ),
                983_939_501 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_83ad_f72a, 0xf335_d509_10d5_1801)
                ),
                983_940_390 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_83ad_fa9b, 0xc759_6f85_e5f3_efe4)
                ),
                983_943_792 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_8133_7bf4, 0xa768_9166_add9_1ca5)
                ),
                983_947_560 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_8218_61ec, 0xedcd_5eae_644a_7eb4)
                ),
                983_947_817 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_814b_15ce, 0xd47e_17ee_e486_e290)
                ),
                983_949_671 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_83b0_5bc4, 0xf8aa_9b20_d0ca_dba8)
                ),
                983_950_018 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_8143_0937, 0xe50a_a774_71f4_a05e)
                ),
                983_950_042 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_8141_2c29, 0x6133_e939_f4f5_23d4)
                ),
                983_956_080 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_8143_5d6b, 0x126a_8acd_97f5_c38a)
                ),
                983_967_324 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_812f_dd14, 0x6404_c71a_7c22_cba2)
                ),
                1_012_424_179 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_812e_c5db, 0xdc24_26bc_1762_fefa)
                ),
                1_013_462_587 => {
                    assert_eq!(m.rip, 0xffff_ffff_8218_61e2);
                    assert_eq!(m.frame.gpr[0], 0);
                    assert_eq!(m.frame.rflags & 0x8c5, 0x44);
                }
                1_013_462_586 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_8218_61dd, 0x7867_0987_91e7_4262)
                ),
                1_016_531_707 => {
                    assert_eq!(m.rip, 0xffff_ffff_8213_bfce);
                    assert_eq!(m.frame.gpr[0] as u16, 0xffff);
                }
                1_016_531_703 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_8213_bfc2, 0xebf4_8ec0_d08f_084b)
                ),
                // The guest captures the undefined AF from XOR via PUSHFQ/POP.
                1_016_542_061 => {
                    assert_eq!(pc, 0xffff_ffff_8217_bed5);
                    assert_eq!(m.frame.gpr[0] & 0xd5, 0x54);
                    assert_eq!(path, 0xb49e_289c_2e03_9857);
                }
                1_016_562_668 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_83ae_0815, 0x9130_8290_c362_5ac8)
                ),
                1_016_562_669 => {
                    assert_eq!((pc, m.rip), (0xffff_ffff_83ae_0815, 0xffff_ffff_83ae_0817));
                    assert_eq!(m.frame.gpr[1], 123);
                }
                1_016_562_670 => {
                    assert_eq!((pc, m.rip), (0xffff_ffff_83ae_0817, 0xffff_ffff_83ae_0819));
                    assert_eq!(m.frame.gpr[1], 0);
                }
                1_016_594_686 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_8142_de20, 0x75ae_a29b_441d_b38e)
                ),
                1_016_594_687 => assert_eq!(m.rip, 0xffff_ffff_8142_de23),
                1_016_594_694 => assert_eq!(m.rip, 0xffff_ffff_8142_de45),
                1_028_945_432 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_8134_9764, 0xc0a7_aa0d_f43b_9a68)
                ),
                1_028_945_433 => assert_eq!(m.rip, 0xffff_ffff_8134_976c),
                1_060_773_888 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_83b1_edd3, 0x588d_08ab_7543_0ef8)
                ),
                1_060_773_889 => assert_eq!(m.rip, 0xffff_ffff_83b1_edd8),
                1_061_459_268 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_81a8_2bcd, 0x50ac_224e_76c7_764b)
                ),
                1_061_459_269 => assert_eq!(m.rip, 0xffff_ffff_81a8_2bd2),
                1_061_573_181 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_812f_ec9a, 0x945f_ac29_06d5_3353)
                ),
                1_061_573_182 => assert_eq!(m.rip, 0xffff_ffff_812f_eca2),
                1_061_574_791 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_8133_7faf, 0xbd5f_68f8_9ccb_c858)
                ),
                1_061_574_792 => assert_eq!(m.rip, 0xffff_ffff_8133_7fb4),
                1_061_575_813 => {
                    assert_eq!(m.rip, 0xffff_ffff_8133_801f);
                    assert_eq!(m.frame.gpr[1] as u32, 0xc000_0083);
                    assert_eq!(
                        (m.frame.gpr[2] << 32) | u64::from(m.frame.gpr[0] as u32),
                        0xffff_ffff_8100_2170
                    );
                }
                1_061_575_814 => assert_eq!(m.rip, 0xffff_ffff_8133_8021),
                // Linux handles these WRMSR probes via its exception table.
                1_061_575_826 | 1_061_576_563 | 1_061_577_282 => {
                    let index = match steps {
                        1_061_575_826 => 0x174,
                        1_061_576_563 => 0x175,
                        _ => 0x176,
                    };
                    assert_eq!(
                        (m.rip, m.frame.gpr[1] as u32),
                        (0xffff_ffff_8133_7dcf, index)
                    );
                }
                1_061_578_217 => {
                    assert_eq!(
                        (m.rip, path),
                        (0xffff_ffff_8133_80ad, 0x0375_4ee9_39af_26f6)
                    );
                    assert_eq!(m.frame.gpr[RSI] as u16, 0);
                }
                1_061_578_218 => assert_eq!(m.rip, 0xffff_ffff_8133_80b0),
                1_061_578_242 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_8217_c00b, 0xa5ef_6887_0773_7984)
                ),
                1_061_578_243 => assert_eq!(m.rip, 0xffff_ffff_8217_c00e),
                1_061_579_297 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_8141_e971, 0x441f_45e4_91fa_50e2)
                ),
                1_061_579_298 => assert_eq!(m.rip, 0xffff_ffff_8141_e976),
                1_062_699_157 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_816f_812c, 0x749e_ae5f_3300_87a1)
                ),
                1_062_699_158 => assert_eq!(m.rip, 0xffff_ffff_816f_8130),
                1_062_702_054 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_8169_082b, 0xbad7_4ec5_1db3_f507)
                ),
                1_062_702_055 => assert_eq!(m.rip, 0xffff_ffff_8169_082f),
                1_062_864_058 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_8171_574e, 0xdbe4_fefb_4980_e8bd)
                ),
                1_062_864_059 => assert_eq!(m.rip, 0xffff_ffff_8171_5751),
                1_124_106_328 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_8217_2007, 0x1f54_002d_c154_17ee)
                ),
                1_124_106_329 => assert_eq!(m.rip, 0xffff_ffff_8217_2009),
                1_124_106_330 => assert_eq!(m.frame.gpr[0] as u8, 0xb4),
                1_124_106_334 => assert_eq!(m.rip, 0xffff_ffff_8217_2014),
                1_124_106_336 => assert_eq!(m.rip, 0xffff_ffff_8217_2019),
                1_177_457_178 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_812e_7278, 0x702f_0aa2_449b_116f)
                ),
                1_177_457_179 => assert_eq!(m.rip, 0xffff_ffff_812e_727a),
                1_177_457_182 => assert_eq!(m.frame.gpr[0] as u8, 0xfb),
                1_177_457_184 => assert_eq!(m.rip, 0xffff_ffff_812e_728b),
                1_177_743_043 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_812e_fd8b, 0xa79e_ca04_51ad_8f99)
                ),
                1_177_743_044 => assert_eq!(m.rip, 0xffff_ffff_812e_fd8d),
                1_177_743_045 => assert_eq!(m.rip, 0xffff_ffff_812e_fd8f),
                1_177_978_559 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_81ce_36fb, 0xf43d_1c75_057c_e737)
                ),
                1_177_978_560 => assert_eq!((m.rip, m.frame.gpr[1]), (0xffff_ffff_81ce_36fe, 0)),
                1_179_599_282 => assert_eq!(
                    (m.rip, path),
                    (0xffff_ffff_8148_4928, 0xc6e2_a849_e2da_72a9)
                ),
                1_179_599_283 => assert_eq!(m.rip, 0xffff_ffff_8148_4930),
                _ => {}
            }
        }
        if steps > LIMIT && steps & 1023 == 0 {
            if let Err(e) = output_check.observe(&m, entry - 512, steps) {
                break e;
            }
        }
        last = pc;
        if m.serial.tx.len() != serial_len {
            serial_len = m.serial.tx.len();
            if panic_line(&m.serial.tx) {
                break Error::GuestPanic;
            }
        }
        if m.control.halted && !m.can_wake() {
            context.maskable = m.control.accepts_maskable(&m.frame);
            break Error::Control(Fault::Halted);
        }
    };
    #[cfg(all(
        any(target_os = "linux", target_os = "android"),
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    let reason = match m.pci.disk.take().map(crate::virtio::Device::close) {
        Some(Err(_)) => Error::Execution,
        _ => reason,
    };
    let output = entry
        .checked_sub(512)
        .and_then(|base| m.ram.region(base, 1 << 20).ok())
        .map(|data| to_hex(sha256(data)))
        .unwrap_or_default();
    Report {
        context,
        check: output_check,
        output,
        path,
        moved,
        steps,
        jit,
        hits: m.cache.hits,
        decoded: m.decoded.hits,
        entry,
        last,
        pc: m.rip,
        op: if m.control.halted {
            [0; 4]
        } else {
            m.fetch(m.rip).unwrap_or_default()
        },
        reason,
        fpu: m.fpu_usage,
        first_fence: m.first_fence,
        fences: m.fences,
        serial: String::from_utf8_lossy(&m.serial.tx).into_owned(),
        dropped: m.serial.dropped,
    }
}

pub fn diagnostic(image: &[u8]) -> String {
    run(image, None, LIMIT, |_, _, _, _, _, _| Ok(Some(0)))
}

fn run(
    image: &[u8],
    busybox: Option<&[u8]>,
    limit: usize,
    progress: impl FnMut(usize, u64, usize, usize, &[u8], &mut [u8]) -> Result<Option<usize>>,
) -> String {
    let mut m = match load(image) {
        Ok(m) => m,
        Err(e) => return format!("Kernel rechazado · {e:?}"),
    };
    let media = if let Some(binary) = busybox {
        match initramfs::install(&mut m, binary) {
            Ok((base, len)) => {
                format!("Initramfs en RAM · {len} bytes en {base:#x} · BusyBox amd64 verificado")
            }
            Err(e) => return format!("Initramfs rechazado · {e:?}"),
        }
    } else {
        "Sin initrd ni disco. Arranque incompleto.".to_string()
    };
    let r = trace_console(m, limit, progress);
    let reason = match r.reason {
        Error::Control(Fault::Halted) => r.context.halt_summary(),
        Error::GuestPanic => "Pánico del kernel invitado · ver COM1".into(),
        Error::Cancelled => "Prueba detenida".into(),
        Error::Unsupported => "Instrucción pendiente".into(),
        Error::Limit if r.steps >= limit => "Límite de instrucciones".into(),
        Error::Port(port) => format!("Puerto pendiente {port:#x}"),
        other => format!("{other:?}"),
    };
    let stop = if r.reason == Error::Control(Fault::Halted) {
        format!(
            "Detenido en {:#x} · {reason}\nReanudación en {:#x}",
            r.last, r.pc
        )
    } else {
        format!("Detenido en {:#x} · {:02x?} · {reason}", r.pc, r.op)
    };
    let jump = match r.check.entry {
        None => String::new(),
        Some(e) => match e.retired_at {
            Some(n) => format!("Entrada ELF {:#x} ejecutada en el paso {n}\n", e.address),
            None => format!("Entrada ELF {:#x} pendiente\n", e.address),
        },
    };
    let interrupts = r.context.irq_summary();
    let user = r
        .context
        .first_user
        .map_or_else(String::new, |(n, pc, next)| {
            format!(
                "Primera instrucción completada en CPL 3 · RIP {pc:#x} → {next:#x} · paso {n}\n"
            )
        });
    let mut calls = String::new();
    for (name, event) in [
        ("SYSCALL", r.context.first_syscall),
        ("SYSRETQ", r.context.first_sysret),
    ] {
        if let Some((n, pc, next)) = event {
            calls.push_str(&format!(
                "Primer {name} · RIP {pc:#x} → {next:#x} · paso {n}\n"
            ));
        }
    }
    let fpu = r.fpu.summary();
    let fences = r.first_fence.map_or_else(String::new, |(pc, kind)| {
        format!("Barreras {} · primera {kind:?} en {pc:#x}\n", r.fences)
    });
    let mut breakpoint = String::new();
    if let Some((step, pc, handler)) = r.context.breakpoint {
        breakpoint.push_str(&format!("INT3 {pc:#x} → {handler:#x} · paso {step}\n"));
        if let Some((step, target)) = r.context.breakpoint_return {
            breakpoint.push_str(&format!(
                "Primer IRETQ tras INT3 → {target:#x} · paso {step}\n"
            ));
        }
    }
    let (name, digest) = if r.check.size == 0 {
        ("1 MiB en 0x1000000".to_owned(), r.output)
    } else {
        (
            format!("{} bytes en el paso {}", r.check.size, r.check.at),
            r.check.digest,
        )
    };
    format!(
        "Parrot 7.5 · amd64 · kernel 7.2.11\n\
         Entrada directa {:#x} · 96 MiB\n\
         Instrucciones {} · JIT {} · aciertos {}\n\
         IR reutilizado {} · Primer salto fuera {:#x}\n\
         Traza {:016x}\nÚltima {:#x}\n\
         {stop}\n\
         SHA-256 de {name}\n{digest}\n\
         {jump}{interrupts}{fpu}{breakpoint}{fences}{user}{calls}{media}\n\
         COM1 · {} bytes omitidos\n{}",
        r.entry,
        r.steps,
        r.jit,
        r.hits,
        r.decoded,
        r.moved.unwrap_or_default(),
        r.path,
        r.last,
        r.dropped,
        r.serial
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn panic_detection_waits_for_a_complete_kernel_line() {
        let line=b"boot\r\n[    0.003333] Kernel panic - not syncing: Attempted to kill the idle task!\r\n";
        assert!(!panic_line(&line[..line.len() - 1]));
        assert!(panic_line(line));
        assert!(!panic_line(
            b"previous Kernel panic - not syncing: marker\n"
        ));
        assert!(!panic_line(b"Calibrating delay loop...\n"));
        let mut context = StopContext::default();
        assert!(context.irq_summary().is_empty());
        context.first_irq = Some((48, 12, 0x4000, 0x5000));
        assert!(context.irq_summary().contains("pendiente"));
        context.resumed = Some(82);
        assert!(context.irq_summary().contains("IRETQ verificado en 82"));
        context.serial_irqs = 9;
        assert!(context
            .irq_summary()
            .contains("IRQ4 de COM1 9 · vector 0x34"));
        assert!(context.irq_summary().contains("IRQ de reloj 0 "));
    }

    #[test]
    fn malformed_or_unapproved_image_never_enters_cpu() {
        for n in [0, 1, 511, 623, 624, 1024, 4096] {
            let mut b = vec![0; n];
            assert!(layout(&b).is_err());
            assert!(matches!(load(&b), Err(Error::Image)));
            b.fill(255);
            assert!(layout(&b).is_err());
        }
        assert!(matches!(load(&vec![0; LENGTH]), Err(Error::Image)));
    }

    #[test]
    fn verified_lab_image() {
        verify_profile(crate::mmu::Profile::Current);
    }

    #[test]
    fn verified_lab_image_legacy() {
        verify_profile(crate::mmu::Profile::PreFpu);
    }

    #[test]
    fn verified_lab_image_x87() {
        verify_profile(crate::mmu::Profile::X87);
    }

    fn verify_profile(profile: crate::mmu::Profile) {
        use crate::mmu::Profile;
        let Ok(path) = std::env::var("PRISMA_LAB_VMLINUZ") else {
            return;
        };
        let mut image = std::fs::read(path).unwrap();
        let l = layout(&image).unwrap();
        assert_eq!((l.base, l.offset, l.header_end), (0x1000000, 0x5000, 0x26c));
        let mut m = load(&image).unwrap();
        assert_eq!(m.frame.gpr[RSI], PARAMS);
        assert_eq!(m.fetch::<4>(m.rip).unwrap(), image[0x5200..0x5204]);
        assert_eq!(
            m.ram.read::<4>(PARAMS + 0x230).unwrap(),
            0x200000u32.to_le_bytes()
        );
        assert_eq!(m.ram.read::<1>(PARAMS + 0x1e8).unwrap(), [3]);
        m.interpret_only = true;
        m.profile = profile;
        let limit = std::env::var("PRISMA_LAB_STEPS")
            .ok()
            .map(|v| v.parse::<usize>().unwrap().clamp(SHORT_RUN, EXTENDED))
            .unwrap_or(SHORT_RUN);
        let limit = match profile {
            Profile::PreFpu => limit.min(1_179_599_283),
            Profile::X87 => limit.min(1_223_262_548),
            Profile::Current => limit,
        };
        let mut ticks = 0;
        let r = trace(m, limit, |n, _, _, _| {
            assert_eq!(n, ticks << 20);
            ticks += 1;
            Ok(true)
        });
        if profile != Profile::Current {
            println!("LEGACY IR {profile:?} {r:?}");
        } else {
            println!("HOST IR {r:?}");
        }
        assert!(r.steps >= limit.min(LIMIT), "{r:?}");
        assert!(ticks > 0);
        if limit >= 134_217_728 {
            assert!(r.check.samples >= 2, "{r:?}");
        }
        if limit >= 983_902_208 {
            assert_eq!(r.check.samples, OUTPUT.len(), "{r:?}");
            assert_eq!(r.check.digest, REFERENCE[4]);
        }
        if limit >= 983_936_039 {
            assert!(r.steps >= limit.min(1_179_599_283), "{r:?}");
        }
        if profile == Profile::X87 && limit == 1_223_262_548 {
            assert_eq!(
                (r.steps, r.pc, r.path),
                (limit, 0xffff_ffff_8100_1d51, 0xee72_3391_b760_df3c)
            );
            assert_eq!(
                r.context.breakpoint_return,
                Some((1_183_143_676, 0xffff_ffff_83ae_39da))
            );
        }
        if profile != Profile::PreFpu && limit >= 1_183_143_221 {
            assert!(r.steps >= 1_183_143_221, "{r:?}");
            assert_eq!(r.fpu.init, Some(0xffff_ffff_812f_1d0f));
            assert_eq!(
                r.fpu.save,
                Some((0xffff_ffff_83ae_49ee, 0xffff_ffff_83c4_ade0, 0xffbf))
            );
            assert!(r.serial.contains("x86/fpu: x87 FPU will use FXSAVE"));
            assert!(!r.serial.contains("Giving up, no FPU found"));
            assert_eq!(
                r.context.first_irq,
                Some((
                    0x30,
                    1_179_598_703,
                    0xffff_ffff_8129_9437,
                    0xffff_ffff_8320_3e08
                ))
            );
            assert_eq!(r.context.resumed, Some(1_179_603_260));
            if profile == Profile::Current {
                if limit >= 1_968_244_146 {
                    assert!(r.steps >= 1_968_244_146, "{r:?}");
                    assert!(r.serial.contains("i8042: No controller found"));
                    assert!(r
                        .serial
                        .contains("Key type fscrypt-provisioning registered"));
                }
                if limit >= 1_524_499_165 {
                    assert!(r.steps >= 1_524_499_165, "{r:?}");
                    assert!(r.serial.contains("i8042: Probing ports directly."));
                }
                if limit >= 1_521_016_587 {
                    assert!(r.steps >= 1_521_016_587, "{r:?}");
                    assert!(r.serial.contains("serial8250: ttyS0 at I/O 0x3f8"));
                }
                if limit >= 1_520_563_350 {
                    assert!(r.steps >= 1_520_563_350, "{r:?}");
                    assert!(r.serial.contains("Serial: 8250/16550 driver"));
                }
                if limit >= 1_474_644_462 {
                    assert!(r.steps >= 1_474_644_462, "{r:?}");
                    assert!(r.serial.contains("registered fallback platform RTC device"));
                }
                if limit >= 1_429_754_398 {
                    assert!(r.steps >= 1_429_754_398, "{r:?}");
                    assert!(r.serial.contains("vgaarb: loaded"));
                }
                if limit >= 1_335_452_925 {
                    assert!(r.steps >= 1_335_452_925, "{r:?}");
                    assert!(r.serial.contains("devtmpfs: initialized"));
                    assert!(r.serial.contains("Freeing SMP alternatives memory: 48K"));
                }
                if limit >= 1_264_963_249 {
                    assert!(r.steps >= 1_264_963_249, "{r:?}");
                    assert!(r.serial.contains("VFS: Finished mounting rootfs on nullfs"));
                }
                if limit >= 1_241_570_663 {
                    assert!(r.steps >= 1_241_570_663, "{r:?}");
                    assert_eq!(
                        r.context.breakpoint_return,
                        Some((1_183_143_682, 0xffff_ffff_83ae_39da))
                    );
                }
            }
        }
        if limit >= 1_179_599_282 {
            assert!(r.serial.contains("legacy console [ttyS0] enabled"));
            assert!(r.serial.contains("legacy bootconsole [earlyser0] disabled"));
            assert!(r.serial.contains("APIC: Keep in PIC mode(8259)"));
        }
        if limit >= 1_177_978_559 {
            assert!(r.serial.contains("clocksource: jiffies:"));
        }
        if limit >= 1_177_743_043 {
            assert!(r.serial.contains("nr_irqs: 32, preallocated irqs: 16"));
            assert!(r.serial.contains("rcu: srcu_init:"));
        }
        if limit >= 1_177_457_178 {
            assert!(r.serial.contains("ftrace: allocated 196 pages"));
            assert!(r.serial.contains("rcu: Preemptible hierarchical RCU"));
        }
        if limit >= 1_124_106_328 {
            assert!(r.serial.contains("SLUB: HWalign=32"));
            assert!(r
                .serial
                .contains("Kernel/User page tables isolation: enabled"));
            assert!(r.serial.contains("Poking KASLR using i8254"));
        }
        assert_eq!(r.moved, Some(0x4da4bc0));
        if profile == Profile::Current && limit >= 2_002_978_913 {
            // No disk and no initrd: only this specific VFS failure is expected.
            assert_eq!(r.reason, Error::GuestPanic, "{r:?}");
            assert_eq!(r.context.serial_irqs, 1);
            assert_eq!(
                (r.steps, r.pc, r.path),
                (2_002_978_913, 0xffff_ffff_81cf_96ef, 0xe3ff_6dca_512c_eef7)
            );
            assert!(r.serial.trim_end().ends_with(
                "Kernel panic - not syncing: VFS: Unable to mount root fs on unknown-block(0,0)"
            ));
            assert!(!r.serial.contains("Run /init as init process"));
            assert!(r.context.first_user.is_none());
        } else {
            assert_ne!(r.reason, Error::GuestPanic, "{r:?}");
        }
        assert_eq!(r.dropped, 0);
        assert!(!r.serial.contains("WRMSR to 0xc0000083"));
        if limit >= 1_028_945_432 {
            assert!(r.serial.contains("Linux version 7.2.11+parrot7.1-amd64"));
            assert!(r.serial.contains("legacy bootconsole [earlyser0] enabled"));
        }
        assert!(r.serial.contains("KASLR disabled"));
        assert_eq!(r.jit, 0);
        image[0x5200] ^= 1;
        assert!(matches!(load(&image), Err(Error::Image)));
        for index in [0x1f4, 0x206, 0x211, 0x230, 0x234, 0x236, 0x258, 0x260] {
            let mut b = image.clone();
            b[index..index + 4].fill(0);
            assert!(layout(&b).is_err(), "field {index:x}");
        }
    }

    #[test]
    fn elf_entry_requires_a_backed_load_segment_and_matching_bytes() {
        let mut b = [0; 160];
        b[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
        b[18] = 62;
        b[24..32].copy_from_slice(&0x1008u64.to_le_bytes());
        b[32] = 64;
        b[54] = 56;
        b[56] = 1;
        b[64] = 1;
        b[72] = 128;
        b[88..96].copy_from_slice(&0x1000u64.to_le_bytes());
        b[96] = 32;
        b[136..152].fill(0x90);
        let mut entry = EntrySample::from_elf(&b).unwrap();
        assert_eq!(entry.address, 0x1008);
        let mut m = Machine::new(8192);
        entry.retired(&m, 0x1008, 1);
        m.ram.write(0x1008, &[0x90; 16]).unwrap();
        entry.retired(&m, 0x1009, 2);
        assert_eq!(entry.retired_at, None);
        entry.retired(&m, 0x1008, 3);
        entry.retired(&m, 0x1008, 4);
        assert_eq!(entry.retired_at, Some(3));
        for n in 0..160 {
            assert!(EntrySample::from_elf(&b[..n]).is_none());
        }
        for i in [0, 4, 5, 18, 32, 54, 56, 64, 72, 88, 96] {
            let mut bad = b;
            bad[i..i + 8].fill(0xff);
            assert!(EntrySample::from_elf(&bad).is_none(), "{i}");
        }
    }

    #[test]
    fn cancellation_precedes_the_first_instruction() {
        let mut m = Machine::try_new(2 << 20).unwrap();
        m.rip = 0x1200;
        let mut calls = 0;
        let r = trace(m, EXTENDED, |n, pc, jit, size| {
            calls += 1;
            assert_eq!((n, pc, jit, size), (0, 0x1200, 0, 0));
            Ok(false)
        });
        assert_eq!(
            (calls, r.steps, r.pc, r.reason),
            (1, 0, 0x1200, Error::Cancelled)
        );
    }

    #[test]
    fn halt_reports_retired_pc_and_interrupt_state_before_the_limit() {
        for enabled in [false, true] {
            let mut m = Machine::new(2 << 20);
            for (addr, pte) in [(0, 0x1007u64), (0x1000, 0x6007), (0x6000, 0x87)] {
                m.ram.write(addr, &pte.to_le_bytes()).unwrap();
            }
            m.rip = 0x2000;
            m.frame.rflags = if enabled { 0x202 } else { 2 };
            m.ram.write(m.rip, &[0xf4, 0xe9, 1, 2, 3, 4]).unwrap();
            let r = trace(m, 1, |_, _, _, _| Ok(true));
            assert_eq!(
                (r.last, r.pc, r.steps, r.reason),
                (0x2000, 0x2001, 1, Error::Control(Fault::Halted))
            );
            assert_eq!(r.context.maskable, enabled);
            assert_eq!(r.op, [0; 4]);
            assert!(!r.context.halt_summary().contains("Salto"));
        }
    }
    #[test]
    fn first_user_instruction_requires_successful_retirement_at_cpl_three() {
        for (cpl, code, expected) in [
            (3, &[0x90, 0x90][..], Some((1, 0x2000, 0x2001))),
            (0, &[0x90, 0x90], None),
            (3, &[0x0f, 0x0b], None),
        ] {
            let mut m = Machine::new(2 << 20);
            for (addr, pte) in [(0, 0x1007u64), (0x1000, 0x6007), (0x6000, 0x87)] {
                m.ram.write(addr, &pte.to_le_bytes()).unwrap();
            }
            m.rip = 0x2000;
            m.ram.write(m.rip, code).unwrap();
            m.control.cpl = cpl;
            let r = trace(m, 2, |_, _, _, _| Ok(true));
            assert_eq!(r.context.first_user, expected);
            if code[0] == 0x90 {
                assert_eq!(r.steps, 2);
            }
        }
    }

    #[test]
    fn trace_distinguishes_user_syscall_and_successful_sysret_from_attempts() {
        use prisma_runtime::executor::gpr::{RAX, RCX, RDX};
        for (enable, valid_return) in [(false, false), (true, false), (true, true)] {
            let mut m = Machine::new(2 << 20);
            m.interpret_only = true;
            for (addr, pte) in [(0, 0x1007u64), (0x1000, 0x6007), (0x6000, 0x87)] {
                m.ram.write(addr, &pte.to_le_bytes()).unwrap();
            }
            for (index, value) in [
                (0xc000_0080u64, 0x500 | u64::from(enable)),
                (0xc000_0081, 0x0010_0008_0000_0000),
                (0xc000_0082, 0x3100),
            ] {
                m.frame.gpr[RCX] = index;
                m.frame.gpr[RAX] = value & 0xffff_ffff;
                m.frame.gpr[RDX] = value >> 32;
                m.fast(&[15, 48]).unwrap();
            }
            m.ram.write(0x2000, &[15, 5, 0x90]).unwrap();
            let mut handler = vec![0x48, 0xb9];
            let resume = if valid_return { 0x2002u64 } else { 1 << 47 };
            handler.extend(resume.to_le_bytes());
            handler.extend([0x48, 15, 7]);
            m.ram.write(0x3100, &handler).unwrap();
            m.control.cpl = 3;
            m.rip = 0x2000;
            let r = trace(m, 3, |_, _, _, _| Ok(true));
            assert_eq!(
                r.context.first_syscall,
                enable.then_some((1, 0x2000, 0x3100))
            );
            assert_eq!(
                r.context.first_sysret,
                valid_return.then_some((3, 0x310a, 0x2002))
            );
        }
    }

    #[test]
    fn transfer_history_is_bounded_and_newest_first() {
        let mut context = StopContext::default();
        context.observe(0x1000, 0x2000);
        for i in 0..15 {
            let pc = 0xffff_ffff_8100_0000 + i;
            context.observe(pc, pc + 0x1000);
            context.observe(pc, pc + 15);
        }
        assert_eq!(context.next, 3);
        let summary = context.halt_summary();
        assert_eq!(summary.matches("Salto").count(), 3);
        assert!(summary
            .lines()
            .nth(1)
            .unwrap()
            .contains("0xffffffff8100000e"));
        assert!(!summary.contains("0xffffffff8100000b"));
    }

    #[test]
    fn callback_error_is_distinct_from_cancellation() {
        let mut m = Machine::try_new(2 << 20).unwrap();
        m.rip = 0x1200;
        let r = trace(m, EXTENDED, |_, _, _, _| Err(Error::Execution));
        assert_eq!((r.steps, r.reason), (0, Error::Execution));
    }

    #[test]
    fn output_probe_checks_bounds_and_waits_for_unwritten_tail() {
        let m = Machine::try_new(4 << 20).unwrap();
        let mut check = OutputCheck::default();
        assert_eq!(check.observe(&m, 1, LIMIT), Err(Error::Address));
        check.observe(&m, 0, LIMIT).unwrap();
        assert_eq!(check.samples, 0);
        assert!(check.digest.is_empty());
    }
}
#[cfg(any(target_os = "android", test))]
fn has_shell_prompt(tx: &[u8]) -> bool {
    // Another kernel message can arrive between the prompt and the next poll.
    let mut lines = tx.split(|b| *b == b'\n');
    lines.any(|line| line.strip_suffix(b"\r").unwrap_or(line) == b"PID=1")
        && lines.any(|line| line.starts_with(b"prisma # "))
}

#[cfg(any(test, target_os = "android"))]
fn boot_budget(extended: bool, init: bool, console: bool) -> Option<usize> {
    match (extended, init, console) {
        (false, false, false) => Some(LIMIT),
        (true, _, false) => Some(EXTENDED),
        (true, true, true) => EXTENDED.checked_mul(4),
        _ => None,
    }
}

#[test]
fn interactive_budget_requires_the_verified_initramfs_profile() {
    assert_eq!(boot_budget(false, false, false), Some(LIMIT));
    for init in [false, true] {
        assert_eq!(boot_budget(true, init, false), Some(EXTENDED));
        assert_eq!(boot_budget(false, init, true), None);
    }
    assert_eq!(boot_budget(false, true, false), None);
    assert_eq!(boot_budget(true, false, true), None);
    assert_eq!(
        boot_budget(true, true, true),
        usize::try_from(17_179_869_180u64).ok()
    );
}

#[test]
fn console_waits_for_init_output_and_shell_prompt() {
    assert!(!has_shell_prompt(b"Run /init as init process\r\nprisma # "));
    assert!(!has_shell_prompt(b"PID=10\r\nprisma # "));
    assert!(!has_shell_prompt(b"prisma # \r\nPID=1\r\n"));
    assert!(!has_shell_prompt(b"PID=1\nPS1=prisma # "));
    assert!(has_shell_prompt(b"PID=1\nprisma # [ 64] random\r\n"));
    assert!(!has_shell_prompt(b"PID=1\r\nprisma #"));
    assert!(has_shell_prompt(b"boot\r\nPID=1\r\nLinux\r\nprisma # "));
}

#[test]
fn console_feeds_only_available_uart_space_and_guest_echoes_via_ports() {
    use prisma_runtime::executor::gpr::RDX;
    let machine = || {
        let mut m = Machine::new(2 << 20);
        for (addr, pte) in [(0, 0x1007u64), (0x1000, 0x6007), (0x6000, 0x87)] {
            m.ram.write(addr, &pte.to_le_bytes()).unwrap();
        }
        m.rip = 0x2000;
        m.frame.gpr[RDX] = 0x3f8;
        m.ram.write(m.rip, &[0xec, 0xee].repeat(16)).unwrap();
        m
    };
    for fifo in [false, true] {
        let mut m = machine();
        m.serial
            .access(0x3fa, Some(u8::from(fifo)), 0, &mut m.pics)
            .unwrap();
        m.serial.receive(b'x', 0, &mut m.pics);
        let n = if fifo { 16 } else { 1 };
        let r = trace_console(m, n * 2, |_, _, _, _, tx, buf| {
            assert!(tx.is_empty());
            assert_eq!(buf.len(), n - 1);
            buf.copy_from_slice(&b"123456789abcdef"[..n - 1]);
            Ok(Some(n - 1))
        });
        assert_eq!((r.reason, r.steps), (Error::Limit, n * 2));
        assert_eq!(r.serial, &"x123456789abcdef"[..n]);
    }
    let r = trace_console(machine(), 2, |_, _, _, _, _, buf| Ok(Some(buf.len() + 1)));
    assert_eq!((r.reason, r.steps), (Error::Execution, 0));
    let mut m = machine();
    m.serial.access(0x3fc, Some(16), 0, &mut m.pics).unwrap();
    let r = trace_console(m, 2, |_, _, _, _, _, buf| {
        assert!(buf.is_empty());
        Ok(None)
    });
    assert_eq!((r.reason, r.steps), (Error::Cancelled, 0));
}

// This is a text view. Never interpret a guest control sequence as an Android action.
#[cfg(any(target_os = "android", test))]
fn display_chars(raw: &[u8]) -> Vec<char> {
    let text = String::from_utf8_lossy(raw);
    let mut chars = text.chars().peekable();
    let mut visible = Vec::new();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.next_if_eq(&'[').is_some() {
            // Skip CSI parameters, intermediates and the final byte, including
            // ash's cursor position query. A partial request may end the sample.
            while chars.next_if(|c| (' '..='?').contains(c)).is_some() {}
            chars.next_if(|c| ('@'..='~').contains(c));
        } else if !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}') {
            visible.push(c);
        }
    }
    visible
}

// A bounded plain-text view. The diagnostic report retains the original COM1 bytes.
#[cfg(any(target_os = "android", test))]
fn serial_preview(tx: &[u8], interactive: bool) -> String {
    let count = if interactive { 8 } else { 4 };
    let tail = &tx[tx.len().saturating_sub(1024)..];
    let mut lines = Vec::with_capacity(count);
    'rows: for raw in tail.rsplit(|&b| b == b'\n') {
        let mut chars = display_chars(raw);
        if chars.iter().all(|c| c.is_whitespace()) {
            continue;
        }
        if !interactive {
            chars.truncate(92);
        }
        let width = if interactive { 68 } else { 92 };
        for chunk in chars.chunks(width).rev() {
            lines.push(chunk.iter().collect::<String>());
            if lines.len() == count {
                break 'rows;
            }
        }
    }
    lines.reverse();
    lines.join("\n")
}

#[test]
fn serial_text_keeps_recent_answers_and_suppresses_cursor_queries() {
    let tx = b"prisma # \x1b[6nuname -m\r\n\x1b[32mx86_64\x1b[0m\r\nprisma # \x1b[6";
    assert_eq!(
        serial_preview(tx, true),
        "prisma # uname -m\nx86_64\nprisma # "
    );
    let line = format!(
        "{}\n{}\nprisma # \x1b[6n",
        "abc".repeat(300),
        "á".repeat(69)
    );
    let preview = serial_preview(line.as_bytes(), true);
    assert_eq!(preview.lines().count(), 8);
    assert!(preview.ends_with(&format!("{}\ná\nprisma # ", "á".repeat(68))));
    assert!(preview.lines().all(|line| line.chars().count() <= 68));
    assert_eq!(
        serial_preview(b"a\x1b[?25hb\x1b[1;31mc\x1b[0m", true),
        "abc"
    );
}

#[cfg(test)]
#[test]
fn live_com1_preview_is_bounded_and_does_not_consume_the_report() {
    assert_eq!(
        serial_preview(b"0\n1\n2\n3\n4\n5\n6\n7\nprisma # ", true),
        "1\n2\n3\n4\n5\n6\n7\nprisma # "
    );
    let bytes = b"old\n1\r\n2\n\n3\r\n4\x1b\x00";
    assert_eq!(serial_preview(bytes, false), "1\n2\n3\n4");
    assert_eq!(serial_preview(&[b'X'; 4096], false), "X".repeat(92));
    assert_eq!(serial_preview(b"\r\n", false), "");
    assert_eq!(serial_preview(b"\xffX", false), "\u{fffd}X");
    let mut m = Machine::new(4096);
    m.serial.tx.extend_from_slice(bytes);
    let mut called = false;
    let r = trace_console(m, 1, |_, _, _, _, tx, _| {
        assert_eq!(tx, bytes);
        called = true;
        Ok(None)
    });
    assert!(called);
    assert_eq!(r.reason, Error::Cancelled);
    assert_eq!(r.serial.as_bytes(), bytes);
    assert!(r.output.is_empty());
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_prismaemu_linux_KernelProbe_run(
    mut env: jni::JNIEnv<'_>,
    host: jni::objects::JObject<'_>,
    image: jni::objects::JByteArray<'_>,
    extended: jni::sys::jboolean,
    busybox: jni::objects::JByteArray<'_>,
    console: jni::sys::jboolean,
) -> jni::sys::jstring {
    use jni::objects::JValue;
    let report = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if env.get_array_length(&image).ok() != Some(LENGTH as i32) {
            return "Kernel rechazado · tamaño".to_string();
        }
        let Ok(bytes) = env.convert_byte_array(&image) else {
            return "Fallo al leer el kernel".into();
        };
        let Some(limit) = boot_budget(extended != 0, !busybox.is_null(), console != 0) else {
            return "Perfil de arranque no disponible".into();
        };
        let binary = if busybox.is_null() {
            None
        } else {
            if env.get_array_length(&busybox).ok() != Some(initramfs::BUSYBOX_SIZE as i32) {
                return "Initramfs rechazado · tamaño o perfil".into();
            }
            let Ok(binary) = env.convert_byte_array(&busybox) else {
                return "Fallo al leer BusyBox".into();
            };
            Some(binary)
        };
        let mut last_len = 0;
        let mut input_enabled = false;
        run(
            &bytes,
            binary.as_deref(),
            limit,
            |steps, pc, jit, size, tx, buf| {
                if console != 0 && !input_enabled && tx.len() != last_len {
                    input_enabled = has_shell_prompt(tx);
                }
                let preview = if extended != 0 && tx.len() != last_len {
                    last_len = tx.len();
                    let text = env
                        .new_string(serial_preview(tx, input_enabled))
                        .map_err(|_| Error::Execution)?;
                    jni::objects::JObject::from(text)
                } else {
                    jni::objects::JObject::null()
                };
                let preview = env.auto_local(preview);
                let args = [
                    JValue::Long(steps as i64),
                    JValue::Long(pc as i64),
                    JValue::Long(jit as i64),
                    JValue::Long(size as i64),
                    JValue::Object(&preview),
                    JValue::Int(if input_enabled { buf.len() as i32 } else { -1 }),
                ];
                let reply = env
                    .call_method(&host, "progress", "(JJJJLjava/lang/String;I)[B", &args)
                    .and_then(|v| v.l())
                    .map_err(|_| Error::Execution)?;
                if reply.is_null() {
                    return Ok(None);
                }
                let array = env.auto_local(jni::objects::JByteArray::from(reply));
                let n = env
                    .get_array_length(&*array)
                    .map_err(|_| Error::Execution)? as usize;
                if n != 0 {
                    if !input_enabled || n > buf.len() {
                        return Err(Error::Execution);
                    }
                    let bytes = env
                        .convert_byte_array(&array)
                        .map_err(|_| Error::Execution)?;
                    buf[..n].copy_from_slice(&bytes);
                }
                Ok(Some(n))
            },
        )
    }))
    .unwrap_or_else(|_| "Fallo en la prueba de kernel".into());
    if env.exception_check().unwrap_or(true) {
        return std::ptr::null_mut();
    }
    env.new_string(report)
        .map_or(std::ptr::null_mut(), |s| s.into_raw())
}
