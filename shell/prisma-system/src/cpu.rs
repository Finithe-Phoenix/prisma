//! Guest CPU dispatch shared by the fixed images. Only register operations enter the JIT.
use super::control::Fault;
use super::events::{Error, Event, Machine};
use super::mmu::Mode;
use prisma_decoder::{
    segment_store64, system_memory64, DecodeError, SelectorDestination, SystemMemory,
};
use prisma_runtime::executor::gpr::{RAX, RDX, RSP};
use prisma_translator::Translator;

type Result<T> = std::result::Result<T, Error>;
// VM and RF are absent from the stack image. VIF and VIP survive POPF.
fn stack_flags(m: &mut Machine, op: u8, word: bool) -> Result<()> {
    const IMAGE: u64 = 0x003c_7fd5;
    const IOPL: u64 = 3 << 12;
    const IF: u64 = 1 << 9;
    let flags = (m.frame.rflags & IMAGE) | 2;
    let cpl = m.control.cpl;
    let rsp = m.frame.gpr[RSP];
    let width = if word { 2 } else { 8 };
    if op == 0x9c {
        let next = rsp.wrapping_sub(width);
        m.store(next, &flags.to_le_bytes()[..width as usize], cpl)?;
        m.frame.gpr[RSP] = next;
    } else {
        let mut writable = 0x0024_7fd5;
        let value = if word {
            writable &= 0xffff;
            u64::from(u16::from_le_bytes(m.load(rsp, cpl)?))
        } else {
            u64::from_le_bytes(m.load(rsp, cpl)?)
        };
        if cpl != 0 {
            writable &= !IOPL;
        }
        if u64::from(cpl) > (flags & IOPL) >> 12 {
            writable &= !IF;
        }
        m.frame.rflags = (flags & !writable) | (value & writable);
        m.frame.cf = m.frame.rflags & 1;
        m.frame.gpr[RSP] = rsp.wrapping_add(width);
    }
    Ok(())
}

pub(super) fn system(m: &mut Machine, code: &[u8]) -> Result<()> {
    let pc = m.rip;
    let rsp = m.frame.gpr[RSP];
    if m.control.halted {
        return Err(Error::Control(Fault::Halted));
    }
    let long = m.control.paging.mode == Mode::Long64;
    if !long {
        match code {
            [0xea, a, b, c, d, s, t, ..] => {
                return m.jump64(
                    u16::from_le_bytes([*s, *t]),
                    u32::from_le_bytes([*a, *b, *c, *d]),
                )
            }
            [15, 0x20 | 0x22 | 0x30 | 0x32 | 0xa2, ..]
            | [15, 1, 0x15 | 0x1d, ..]
            | [0xf4 | 0xfa | 0xfb, ..] => {}
            _ => return Err(Error::Unsupported),
        }
    }
    if long {
        if m.baseline && super::fpu::mmx::candidate(code) {
            if let Some(op) = prisma_decoder::system_legacy_integer64(code, pc, &m.frame.gpr)
                .map_err(|_| Error::Unsupported)?
            {
                super::fpu::mmx::execute(m, op)?;
                m.control.after_ordinary();
                m.frame.rflags &= !(1 << 16);
                m.rip = pc.wrapping_add(op.bytes_consumed as u64);
                return Ok(());
            }
        }
        if let Some(len) = super::scalar::special_op(m, code)? {
            m.control.after_ordinary();
            m.frame.rflags &= !(1 << 16);
            m.rip = pc.wrapping_add(len);
            return Ok(());
        }
    }
    let len = match code {
        [15, 6, ..] if long => {
            m.privileged()?;
            let cr0 = m.control.paging.read(0);
            m.control
                .paging
                .write(0, cr0 & !8)
                .map_err(Error::Control)?;
            2
        }
        [0x9b, ..] | [0xdb, 0xe2 | 0xe3, ..] | [0xdf, 0xe0, ..] | [0xd9, 0xe8 | 0xee, ..] => {
            super::fpu::execute(m, code)?
        }
        _ if long
            && matches!(
                super::scalar::operands(code),
                [15, 0xae, 0..=0xbf, ..] | [0xd9 | 0xdd, 0..=0xbf, ..]
            ) =>
        {
            super::fpu::execute(m, code)?
        }
        [0xe4..=0xe7 | 0xec..=0xef, ..] | [0x66, 0xe4..=0xe7 | 0xec..=0xef, ..] => {
            use super::io::Width;
            let i = usize::from(code[0] == 0x66);
            let op = code[i];
            let imm = op & 8 == 0;
            let port = if imm {
                u16::from(*code.get(i + 1).ok_or(Error::Unsupported)?)
            } else {
                m.frame.gpr[2] as u16
            };
            let width = if op & 1 == 0 {
                Width::Byte
            } else if i != 0 {
                Width::Word
            } else {
                Width::Dword
            };
            m.port(port, width, op & 2 != 0)?;
            (i + 1 + usize::from(imm)) as u64
        }
        [0xc9, ..] if long => {
            use prisma_runtime::executor::gpr::RBP;
            let bp = m.frame.gpr[RBP];
            let saved = u64::from_le_bytes(m.load(bp, m.control.cpl)?);
            m.frame.gpr[RSP] = bp.wrapping_add(8);
            m.frame.gpr[RBP] = saved;
            1
        }
        [0x9c | 0x9d, ..]
        | [0x66 | 0x40..=0x4f, 0x9c | 0x9d, ..]
        | [0x66, 0x40..=0x4f, 0x9c | 0x9d, ..]
            if long =>
        {
            let word = code[0] == 0x66;
            let i = usize::from(word);
            let op = i + usize::from(matches!(code[i], 0x40..=0x4f));
            stack_flags(m, code[op], word)?;
            op as u64 + 1
        }
        // F3 is part of PAUSE here, not a repeat count on a string operation.
        [0xf3, 0x90, ..] if long => {
            core::hint::spin_loop();
            2
        }
        [0xf3, ..] | [0x66, 0xf3, ..] if long => return super::scalar::repeat(m),
        [0xfc | 0xfd, ..] if long => {
            m.frame.rflags = (m.frame.rflags & !(1 << 10)) | (u64::from(code[0] & 1) << 10);
            1
        }
        [0x8c, ..] | [0x40..=0x4f | 0x66, 0x8c, ..] | [0x66, 0x40..=0x4f, 0x8c, ..] if long => {
            use prisma_ir::SegmentReg;
            let (src, dst, len) =
                segment_store64(code, pc, &m.frame.gpr).map_err(|_| Error::Unsupported)?;
            let selector = match src {
                SegmentReg::Es => m.es,
                SegmentReg::Cs => m.cs,
                SegmentReg::Ss => m.ss,
                SegmentReg::Ds => m.ds,
                SegmentReg::Fs => m.fs,
                SegmentReg::Gs => m.gs,
            };
            match dst {
                SelectorDestination::Register { reg, preserve_high } => {
                    let target = &mut m.frame.gpr[reg as usize];
                    let high = if preserve_high { *target & !0xffff } else { 0 };
                    *target = high | u64::from(selector);
                }
                SelectorDestination::Memory(addr) => {
                    m.store(addr, &selector.to_le_bytes(), m.control.cpl)?
                }
            }
            len as u64
        }
        [0x8e, mr @ 0xc0..=0xef, ..] if long => {
            let sel = m.frame.gpr[usize::from(mr & 7)] as u16;
            m.load_data_segment((mr >> 3) & 7, sel)?;
            m.rip = pc.wrapping_add(2);
            m.frame.rflags &= !(1 << 16);
            return Ok(());
        }
        [0x48, 0xcb, ..] if long => return m.far_return(),
        [15, 0 | 1, 0..=0xbf, ..] | [0x40..=0x4f, 15, 0 | 1, 0..=0xbf, ..] if long => {
            let (op, addr, len) =
                system_memory64(code, pc, &m.frame.gpr).map_err(|_| Error::Unsupported)?;
            match op {
                SystemMemory::Verr | SystemMemory::Verw => {
                    let selector = u16::from_le_bytes(m.load(addr, m.control.cpl)?);
                    m.verify_segment(selector, op == SystemMemory::Verw)?;
                }
                SystemMemory::Invlpg => {
                    m.privileged()?;
                    if super::events::canonical(addr).is_ok() {
                        m.control.paging.flush();
                    }
                }
                SystemMemory::Sgdt | SystemMemory::Sidt => {
                    m.store_table64(addr, op == SystemMemory::Sidt)?
                }
                SystemMemory::Lgdt | SystemMemory::Lidt => {
                    m.load_table(addr, op == SystemMemory::Lidt)?
                }
            }
            len as u64
        }
        [op @ (0xe2 | 0xeb), rel, ..] => {
            let next = pc.wrapping_add(2);
            let count = m.frame.gpr[1].wrapping_sub(1);
            let target = if *op == 0xeb || count != 0 {
                super::events::canonical(next.wrapping_add_signed(i64::from(*rel as i8)))?
            } else {
                next
            };
            if *op == 0xe2 {
                m.frame.gpr[1] = count;
            }
            m.rip = target;
            m.control.after_ordinary();
            m.frame.rflags &= !(1 << 16);
            return Ok(());
        }
        [15, 0x31, ..] => {
            if m.control.cpl != 0 && m.control.paging.read(4) & super::mmu::TSD != 0 {
                return Err(Error::Privilege);
            }
            // Sample the same virtual 100 MHz timeline as the PIT, before retirement.
            m.frame.gpr[RAX] = u64::from(m.cycles as u32);
            m.frame.gpr[RDX] = m.cycles >> 32;
            2
        }
        [15, 0xa2, ..] => {
            let leaf = m.frame.gpr[RAX] as u32;
            super::mmu::cpuid(&mut m.frame);
            if leaf == 1 && m.efi_timer.is_some() {
                m.frame.gpr[RDX] |= 1 << 4; // TSC uses the same cycle count as PIT channel 2.
            }
            if m.baseline {
                super::mmu::system_cpuid(&mut m.frame, leaf);
            }
            #[cfg(test)]
            if leaf == 1 {
                m.frame.gpr[2] &= m.profile.mask();
            }
            2
        }
        [0x66, op @ (0xa1 | 0xa3), address @ ..] if long && address.len() >= 8 => {
            let addr = u64::from_le_bytes(address[..8].try_into().map_err(|_| Error::Unsupported)?);
            let acc = m.frame.gpr[RAX];
            if *op == 0xa1 {
                let value = u16::from_le_bytes(m.load(addr, m.control.cpl)?);
                m.frame.gpr[RAX] = (acc & !0xffff) | u64::from(value);
            } else {
                m.store(addr, &(acc as u16).to_le_bytes(), m.control.cpl)?;
            }
            10
        }
        // Without REX.W, the absolute address is still 64 bits in long mode.
        [op @ 0xa0..=0xa3, address @ ..] if long && address.len() >= 8 => {
            let addr = u64::from_le_bytes(address[..8].try_into().map_err(|_| Error::Unsupported)?);
            let cpl = m.control.cpl;
            let acc = m.frame.gpr[RAX];
            match *op {
                0xa0 => m.frame.gpr[RAX] = (acc & !255) | u64::from(m.load::<1>(addr, cpl)?[0]),
                0xa1 => m.frame.gpr[RAX] = u64::from(u32::from_le_bytes(m.load(addr, cpl)?)),
                0xa2 => m.store(addr, &[acc as u8], cpl)?,
                _ => m.store(addr, &(acc as u32).to_le_bytes(), cpl)?,
            }
            9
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
            let address = u64::from(u32::from_le_bytes([*a, *b, *c, *d]));
            m.load_table(address, *kind == 0x1d)?;
            7
        }
        [15, 0, mr @ (0xc0..=0xc7 | 0xd0..=0xef), ..]
        | [0x40..=0x4f, 15, 0, mr @ (0xc0..=0xc7 | 0xd0..=0xef), ..]
            if long =>
        {
            let rex = if code[0] == 15 { 0 } else { code[0] };
            let reg = usize::from((mr & 7) | ((rex & 1) << 3));
            match (mr >> 3) & 7 {
                0 => m.frame.gpr[reg] = u64::from(m.ldt_selector()?),
                2 => m.load_ldt(m.frame.gpr[reg] as u16)?,
                3 => m.load_task(m.frame.gpr[reg] as u16)?,
                op => m.verify_segment(m.frame.gpr[reg] as u16, op == 5)?,
            }
            3 + u64::from(rex != 0)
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
pub(super) fn instruction(m: &mut Machine) -> Result<[u8; 15]> {
    let long = m.control.paging.mode == Mode::Long64;
    let mut bytes = [0u8; 15];
    let mut n = 0;
    loop {
        bytes[n] = m.fetch::<1>(m.rip.wrapping_add(n as u64))?[0];
        n += 1;
        if long && m.baseline && super::fpu::mmx::candidate(&bytes[..n]) {
            match prisma_decoder::system_legacy_integer64(&bytes[..n], m.rip, &m.frame.gpr) {
                Ok(Some(_)) => return Ok(bytes),
                Ok(None) => {}
                Err(DecodeError::Truncated) if n < bytes.len() => continue,
                Err(_) => return Err(Error::Unsupported),
            }
        }
        // Read enough to distinguish MOVDQU from a string repeat.
        if long
            && bytes[0] == 0xf3
            && matches!(
                &bytes[..n],
                [0xf3] | [0xf3, 0x40..=0x4f] | [0xf3, 15] | [0xf3, 0x40..=0x4f, 15]
            )
        {
            continue;
        }
        let (rex, body) = match &bytes[..n] {
            [0x40..=0x4f, rest @ ..] if long => (1, rest),
            other => (0, other),
        };
        if long
            && matches!(bytes[0],0x64..=0x66 | 0xc0 | 0xc1 | 0xd0..=0xd3 | 0xf6 | 0xf7 | 0x40..=0x4f)
        {
            match super::scalar::operands(&bytes[..n]) {
                [] | [15] | [15, 0xbc | 0xbd] | [0xf6 | 0xf7 | 0xc0 | 0xc1 | 0xd0..=0xd3]
                    if n < bytes.len() =>
                {
                    continue
                }
                [0xc0 | 0xc1 | 0xd0..=0xd3, 0..=0xbf, ..] => {
                    match prisma_decoder::system_shift_memory64(&bytes[..n], m.rip, &m.frame.gpr) {
                        Ok(_) => return Ok(bytes),
                        Err(DecodeError::Truncated) if n < bytes.len() => continue,
                        Err(_) => return Err(Error::Unsupported),
                    }
                }
                [0xf6 | 0xf7, mr, ..] if mr & 0x30 == 0x30 => {
                    match prisma_decoder::system_division64(&bytes[..n], m.rip, &m.frame.gpr) {
                        Ok(_) => return Ok(bytes),
                        Err(DecodeError::Truncated) if n < bytes.len() => continue,
                        Err(_) => return Err(Error::Unsupported),
                    }
                }
                _ => {}
            }
        }
        if long
            && matches!(
                super::scalar::operands(&bytes[..n]),
                [15, 0xa4 | 0xa5 | 0xac | 0xad, ..]
            )
        {
            match prisma_decoder::system_double_shift64(&bytes[..n], m.rip, &m.frame.gpr) {
                Ok(_) => return Ok(bytes),
                Err(DecodeError::Truncated) if n < bytes.len() => continue,
                Err(_) => return Err(Error::Unsupported),
            }
        }
        if long
            && matches!(
                super::scalar::operands(&bytes[..n]),
                [15, 0xae, ..] | [0xd9 | 0xdd, ..]
            )
        {
            match super::scalar::operands(&bytes[..n]) {
                [15, 0xae, 0xc0..=0xff, ..] | [0xd9 | 0xdd, 0xc0..=0xff, ..] => return Ok(bytes),
                _ => match prisma_decoder::system_fpu_memory64(&bytes[..n], m.rip, &m.frame.gpr) {
                    Ok(_) => return Ok(bytes),
                    Err(DecodeError::Truncated) if n < bytes.len() => continue,
                    Err(_) => return Err(Error::Unsupported),
                },
            }
        }
        let len = match body {
            [0xdb | 0xdf, ..] if long => 2,
            [] | [15] | [15, 1] => continue,
            [0xea, ..] if !long => 7,
            [0x8c, ..] | [0x66, 0x8c, ..] | [0x66, 0x40..=0x4f, 0x8c, ..] if long => {
                match segment_store64(&bytes[..n], m.rip, &m.frame.gpr) {
                    Ok(_) => return Ok(bytes),
                    Err(DecodeError::Truncated) if n < bytes.len() => continue,
                    Err(_) => return Err(Error::Unsupported),
                }
            }
            [15, 0 | 1, 0..=0xbf, ..] if long => {
                match system_memory64(&bytes[..n], m.rip, &m.frame.gpr) {
                    Ok(_) => return Ok(bytes),
                    Err(DecodeError::Truncated) if n < bytes.len() => continue,
                    Err(_) => return Err(Error::Unsupported),
                }
            }
            [15, 1, 0x15 | 0x1d, ..] => 7,
            [15, 0 | 1 | 0x20..=0x23 | 0x40..=0x4f | 0x90..=0x9f | 0xaf | 0xbc | 0xbd, ..] => 3,
            [15 | 0xe2 | 0xe4..=0xe7 | 0xeb, ..] => 2,
            [0x66, 0xe4..=0xe7, ..] if long => 3,
            [0x66] | [0x66, 0x40..=0x4f] if long && rex == 0 => continue,
            [0x66, 0x40..=0x4f, 0xc1, ..] if long => 5,
            [0x66, 0x40..=0x4f, 0xd1 | 0xd3, ..] if long => 4,
            [0x66, 0xc1, ..] if long => 4,
            [0x66, 0xd1 | 0xd3, ..] if long => 3,
            [0x83 | 0xc0 | 0xc1, ..] => 3,
            [0x11 | 0x13 | 0x19 | 0x1b | 0x8e | 0xd0..=0xd3 | 0xf7, ..] => 2,
            [0xb8..=0xba, ..] => 5,
            [0x66, 0xa1 | 0xa3, ..] if long && rex == 0 => 10,
            [0xa0..=0xa3, ..] if long && rex == 0 => 9,
            [0xa1 | 0xa3, ..] if long && bytes[0] == 0x48 => 9,
            _ => 1,
        } + rex;
        if n >= len {
            return Ok(bytes);
        }
    }
}

pub(super) fn jit_len(code: &[u8]) -> Option<usize> {
    match code {
        [0xb8..=0xba, _, _, _, _, ..] => Some(5),
        [0x83, 0xc0, _, ..] => Some(3),
        [0x48, 0x83, 0xc2, _, ..] => Some(4),
        _ => None,
    }
}

pub(super) fn execute(m: &mut Machine, translator: &mut Translator, bytes: &[u8]) -> Result<()> {
    m.cache.run(
        translator,
        m.rip,
        m.control.paging.mode,
        bytes,
        &mut m.frame,
    )?;
    m.control.after_ordinary();
    m.frame.rflags &= !(1 << 16);
    m.rip = m.rip.wrapping_add(bytes.len() as u64);
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    Translated,
    System,
    Syscall,
    Sysret,
    Returned,
    Exception(Event),
}

impl Machine {
    // Keep delivery bounded even if the guest loses both its IDT and its stack.
    pub(super) fn raise(&mut self, mut event: Event) -> Result<Step> {
        if self.shutdown {
            return Err(Error::Shutdown);
        }
        loop {
            match self.deliver(event) {
                Ok(()) => return Ok(Step::Exception(event)),
                Err(
                    err @ (Error::PageFault(_)
                    | Error::Descriptor
                    | Error::NotPresent
                    | Error::Limit
                    | Error::Privilege),
                ) => {
                    event = match (event, err) {
                        (Event::DoubleFault, _) => {
                            self.cache.clear();
                            self.decoded = Default::default();
                            self.shutdown = true;
                            return Err(Error::Shutdown);
                        }
                        (
                            Event::DivideError
                            | Event::GeneralProtection(_)
                            | Event::SegmentNotPresent(_),
                            Error::PageFault(code),
                        ) => Event::PageFault(code),
                        (
                            Event::DivideError
                            | Event::GeneralProtection(_)
                            | Event::SegmentNotPresent(_)
                            | Event::PageFault(_),
                            _,
                        ) => Event::DoubleFault,
                        (
                            Event::Interrupt(_)
                            | Event::FloatingPoint
                            | Event::DeviceUnavailable
                            | Event::InvalidOpcode,
                            Error::PageFault(code),
                        ) => Event::PageFault(code),
                        _ => return Err(err),
                    };
                }
                Err(err) => return Err(err),
            }
        }
    }

    fn retire(&mut self, translator: &mut Translator) -> Result<Step> {
        if let Some(rt) = &self.efi_runtime {
            if rt.owns(self.rip)
                && self.control.cpl == 0
                && self.control.paging.mode == Mode::Long64
            {
                let mut rt = self.efi_runtime.take().ok_or(Error::Execution)?;
                let result = rt.dispatch(self);
                self.efi_runtime = Some(rt);
                result?;
            }
        }
        // Only the long-mode scalar fallback caches decoded instructions.
        // A hit rechecks execute permission and every byte before dispatch.
        if self.control.paging.mode == Mode::Long64 {
            if let Some(step) = super::scalar::cached_step(self, translator)? {
                return Ok(step);
            }
        }
        let code = instruction(self)?;
        if self.control.paging.mode == Mode::Long64
            && (super::simd::xmm(&code)
                || matches!(code, [15, 0xae, 0xe8..=0xff, ..] | [0xf3, 0xc3, ..]))
        {
            return super::scalar::step(self, translator);
        }
        if code[0] == 0xcc && self.control.paging.mode == Mode::Long64 {
            self.deliver(Event::Breakpoint)?;
            return Ok(Step::Exception(Event::Breakpoint));
        }
        // 32-bit MOV r32,imm32 has identical effects in our zero-extended bootstrap.
        if self.control.paging.mode != Mode::Long64 && !matches!(code[0], 0xb8..=0xba) {
            system(self, &code)?;
            return Ok(Step::System);
        }
        if let Some(len) = jit_len(&code) {
            if self.reference() {
                return super::scalar::step(self, translator);
            }
            execute(self, translator, &code[..len])?;
            return Ok(Step::Translated);
        }
        match system(self, &code) {
            Err(Error::Control(Fault::Unsupported)) => {
                return super::scalar::step(self, translator)
            }
            result => result?,
        }
        Ok(match code {
            [0x48, 0xcf, ..] => Step::Returned,
            [15, 5, ..] => Step::Syscall,
            [0x48, 15, 7, ..] => Step::Sysret,
            _ => Step::System,
        })
    }

    fn next_wake(&self) -> Option<u64> {
        if !self.control.accepts_maskable(&self.frame) {
            return None;
        }
        if self.pics.can_wake(0) {
            return Some(self.cycles);
        }
        let timer =
            (self.pit.deadline != u64::MAX && self.pics.can_wake(1)).then_some(self.pit.deadline);
        let serial = self
            .serial
            .wake_deadline()
            .filter(|_| self.pics.can_wake(1 << 4));
        timer.into_iter().chain(serial).min()
    }

    pub(super) fn can_wake(&self) -> bool {
        self.next_wake().is_some()
    }

    pub(super) fn step(&mut self, translator: &mut Translator) -> Result<Step> {
        if self.shutdown {
            return Err(Error::Shutdown);
        }
        if self.control.halted {
            if let Some(wake) = self.next_wake() {
                self.cycles = self.cycles.max(wake);
            }
        }
        self.serial.tick(self.cycles, &mut self.pics);
        if self.cycles >= self.pit.deadline && self.pit.deadline != u64::MAX {
            self.pit.advance_edge(self.cycles);
            self.pics.timer_edge();
        }
        if self.control.accepts_maskable(&self.frame) {
            if let Some(vector) = self.pics.acknowledge() {
                return self.raise(Event::Interrupt(vector));
            }
        }
        if self.control.halted {
            return Err(Error::Control(Fault::Halted));
        }
        let result = self.retire(translator);
        if result.is_ok() {
            self.cycles = self.cycles.saturating_add(1);
        }
        match result {
            Err(Error::DeviceUnavailable) => self.raise(Event::DeviceUnavailable),
            Err(Error::InvalidOpcode) => self.raise(Event::InvalidOpcode),
            Err(Error::FloatingPoint) => self.raise(Event::FloatingPoint),
            Err(Error::Divide) => self.raise(Event::DivideError),
            Err(Error::InvalidLdt(code) | Error::GateProtection(code)) => {
                self.raise(Event::GeneralProtection(code))
            }
            Err(Error::AbsentLdt(code) | Error::GateNotPresent(code)) => {
                self.raise(Event::SegmentNotPresent(code))
            }
            Err(Error::PageFault(code)) => self.raise(Event::PageFault(code)),
            Err(Error::Control(Fault::Protection) | Error::Privilege) => {
                self.raise(Event::GeneralProtection(0))
            }
            result => result,
        }
    }
}

#[test]
fn efi_moffs_uses_full_addresses_and_only_transfers_the_accumulator_width() {
    let mut m = Machine::try_new(2 << 20).unwrap();
    m.identity64().unwrap();
    let mut t = Translator::for_dispatch();
    let dest = 0x1afffu64;
    let end = 2u64 << 20;
    let pc = end - 9;
    m.ram.write(dest, &[0x55; 8]).unwrap();
    m.frame.gpr[RAX] = 0xffff_ffff_8070_6050;
    for (op, expected, bytes) in [
        (0xa3, 0xffff_ffff_8070_6050, 0x5555_5555_8070_6050),
        (0xa0, 0xffff_ffff_8070_6050, 0x5555_5555_8070_6050),
        (0xa2, 0xffff_ffff_8070_60fe, 0x5555_5555_8070_60fe),
        (0xa1, 0x8070_60fe, 0x5555_5555_8070_60fe),
    ] {
        if op == 0xa0 {
            m.frame.gpr[RAX] &= !255;
        }
        if op == 0xa2 {
            m.frame.gpr[RAX] |= 0xfe;
        }
        m.ram.write(pc, &[op]).unwrap();
        m.ram.write(pc + 1, &dest.to_le_bytes()).unwrap();
        m.rip = pc;
        assert!(matches!(m.step(&mut t), Ok(Step::System)));
        assert_eq!(m.rip, end);
        assert_eq!(m.frame.gpr[RAX], expected);
        assert_eq!(m.ram.word(dest), Ok(bytes));
    }
    for addr in [dest + (1 << 32), end - 2] {
        m.rip = pc;
        m.ram.write(pc, &[0xa3]).unwrap();
        m.ram.write(pc + 1, &addr.to_le_bytes()).unwrap();
        let before = m.ram.word(end - 8).unwrap();
        m.frame.gpr[RAX] = 0;
        assert!(matches!(m.retire(&mut t), Err(Error::PageFault(_))));
        assert_eq!(m.rip, pc);
        assert_eq!(m.ram.word(end - 8), Ok(before));
        assert_eq!(m.ram.word(dest), Ok(0x5555_5555_8070_60fe));
    }
}

#[test]
fn efi_moffs_word_preserves_upper_bits_and_adjacent_bytes() {
    let mut m = Machine::try_new(2 << 20).unwrap();
    m.identity64().unwrap();
    let mut t = Translator::for_dispatch();
    let dest = 0x18fffu64;
    let pc = (2u64 << 20) - 10;
    m.ram.write(pc + 2, &dest.to_le_bytes()).unwrap();
    m.ram.write(dest - 1, &[0xaa; 4]).unwrap();
    for (op, start, expected) in [
        (0xa3, 0x1234_5678, 0x1234_5678),
        (0xa1, 0xdead_beef_ffff_0000, 0xdead_beef_ffff_5678),
    ] {
        m.frame.gpr[RAX] = start;
        m.ram.write(pc, &[0x66, op]).unwrap();
        m.rip = pc;
        assert!(matches!(m.step(&mut t), Ok(Step::System)));
        assert_eq!(m.rip, pc + 10);
        assert_eq!(m.frame.gpr[RAX], expected);
        assert_eq!(m.ram.read::<4>(dest - 1), Ok([0xaa, 0x78, 0x56, 0xaa]));
    }
}
