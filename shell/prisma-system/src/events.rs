//! Long-mode interrupt and trap gates with paged guest RAM.
//! Table and stack failures return to the caller before guest state is committed.
use super::control::{Control, Fault};
use prisma_runtime::executor::{gpr::RSP, CpuStateFrame};

const IF: u64 = 1 << 9;
const IOPL: u64 = 3 << 12;
const NT: u64 = 1 << 14;
const RF: u64 = 1 << 16;
const VM: u64 = 1 << 17;
const TF: u64 = 1 << 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Error {
    Address,
    Divide,
    DeviceUnavailable,
    FloatingPoint,
    InvalidOpcode,
    Shutdown,
    GuestPanic,
    Cancelled,
    Image,
    Port(u16),
    PageFault(u32),
    Limit,
    Descriptor,
    NotPresent,
    GateProtection(u32),
    GateNotPresent(u32),
    InvalidLdt(u32),
    AbsentLdt(u32),
    Privilege,
    Unsupported,
    Execution,
    Masked,
    Control(Fault),
}

type Result<T> = std::result::Result<T, Error>;

// Flat 48-bit addressing only. No cast of a guest address to a host pointer.
pub(super) fn canonical(value: u64) -> Result<u64> {
    match value >> 47 {
        0 | 0x1ffff => Ok(value),
        _ => Err(Error::Address),
    }
}

fn range(addr: u64, len: usize) -> Result<std::ops::Range<usize>> {
    let first = usize::try_from(canonical(addr)?).map_err(|_| Error::Address)?;
    let end = first.checked_add(len).ok_or(Error::Address)?;
    Ok(first..end)
}

#[derive(Default)]
pub(super) struct Ram(Box<[u8]>);

impl Ram {
    pub(super) fn new(size: usize) -> Self {
        Self(vec![0; size].into_boxed_slice())
    }

    pub(super) fn len(&self) -> usize {
        self.0.len()
    }

    pub(super) fn check(&self, addr: u64, len: usize) -> Result<()> {
        self.0
            .get(range(addr, len)?)
            .map(|_| ())
            .ok_or(Error::Address)
    }
    pub(super) fn region(&self, addr: u64, len: usize) -> Result<&[u8]> {
        self.0.get(range(addr, len)?).ok_or(Error::Address)
    }

    pub(super) fn copy_into(&self, addr: u64, target: &mut [u8]) -> Result<()> {
        target.copy_from_slice(self.region(addr, target.len())?);
        Ok(())
    }
    pub(super) fn read<const N: usize>(&self, addr: u64) -> Result<[u8; N]> {
        let data = self.0.get(range(addr, N)?).ok_or(Error::Address)?;
        data.try_into().map_err(|_| Error::Address)
    }

    pub(super) fn write(&mut self, addr: u64, data: &[u8]) -> Result<()> {
        self.region_mut(addr, data.len())?.copy_from_slice(data);
        Ok(())
    }

    pub(super) fn region_mut(&mut self, addr: u64, len: usize) -> Result<&mut [u8]> {
        self.0.get_mut(range(addr, len)?).ok_or(Error::Address)
    }

    pub(super) fn word(&self, addr: u64) -> Result<u64> {
        Ok(u64::from_le_bytes(self.read(addr)?))
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct Table {
    base: u64,
    limit: u16,
}

impl Table {
    fn address(self, offset: u16, size: u16) -> Result<u64> {
        if offset.checked_add(size - 1).ok_or(Error::Limit)? > self.limit {
            return Err(Error::Limit);
        }
        self.base.checked_add(offset.into()).ok_or(Error::Address)
    }

    fn selector(self, sel: u16, width: u16) -> Result<u64> {
        if sel & !3 == 0 || sel & 4 != 0 {
            return Err(Error::Descriptor);
        }
        self.address(sel & !7, width)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Event {
    DoubleFault,
    DivideError,
    Breakpoint,
    DeviceUnavailable,
    FloatingPoint,
    InvalidOpcode,
    Interrupt(u8),
    GeneralProtection(u32),
    SegmentNotPresent(u32),
    PageFault(u32),
}

#[derive(Default)]
pub(super) struct Machine {
    pub(super) ram: Ram,
    pub(super) serial: super::serial::Serial,
    pub(super) pci: super::io::PciConfig,
    pub(super) pit: super::pit::Pit,
    pub(super) pics: super::pic::Pics,
    pub(super) post: u8,
    pub(super) rtc: super::rtc::Rtc,
    pub(super) cycles: u64,
    pub(super) baseline: bool,
    pub(super) cache: super::jit::Cache,
    pub(super) decoded: super::scalar::DecodeCache,
    pub(super) shutdown: bool,
    pub(super) frame: CpuStateFrame,
    pub(super) fpu: super::fpu::State,
    pub(super) fpu_usage: super::fpu::Usage,
    #[cfg(test)]
    pub(super) profile: super::mmu::Profile,
    pub(super) first_fence: Option<(u64, prisma_ir::FenceKind)>,
    pub(super) fences: u64,
    pub(super) control: Control,
    pub(super) rip: u64,
    pub(super) cs: u16,
    pub(super) ss: u16,
    pub(super) ds: u16,
    pub(super) es: u16,
    pub(super) fs: u16,
    pub(super) gs: u16,
    #[cfg(test)]
    pub(super) interpret_only: bool,
    pub(super) msrs: super::fast::Registers,
    gdtr: Table,
    ldtr: Option<(u16, Table)>,
    idtr: Table,
    task: Option<Table>,
}

impl Machine {
    /// Shared identity map and flat segments for bounded long-mode startup.
    pub(super) fn identity64(&mut self) -> Result<()> {
        const GDT: u64 = 0x5000;
        let ram = &mut self.ram;
        let size = ram.len();
        if size == 0 || size > 1 << 30 || !size.is_multiple_of(2 << 20) {
            return Err(Error::Limit);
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
        self.control
            .paging
            .write(3, 0x1000)
            .map_err(Error::Control)?;
        self.load_table(GDT - 10, false)?;
        self.cs = 16;
        self.ss = 24;
        self.ds = 24;
        self.es = 24;
        Ok(())
    }

    pub(super) fn try_new(size: usize) -> Result<Self> {
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(size).map_err(|_| Error::Limit)?;
        bytes.resize(size, 0);
        Ok(Self {
            ram: Ram(bytes.into_boxed_slice()),
            cs: 8,
            ss: 16,
            ..Self::default()
        })
    }

    pub(super) fn new(size: usize) -> Self {
        Self {
            ram: Ram::new(size),
            cs: 8,
            ss: 16,
            ..Self::default()
        }
    }

    pub(super) fn reference(&self) -> bool {
        #[cfg(test)]
        {
            self.interpret_only
        }
        #[cfg(not(test))]
        {
            false
        }
    }

    pub(super) fn load_data_segment(&mut self, which: u8, selector: u16) -> Result<()> {
        if selector != 0 {
            if !matches!(which, 0 | 2 | 3) {
                return Err(Error::Unsupported);
            }
            let ptr = self.segment_address(selector)?;
            let raw = u64::from_le_bytes(self.load(ptr, 0)?);
            let dpl = Self::check_segment(raw, false)?;
            let rpl = (selector & 3) as u8;
            let cpl = self.control.cpl;
            let forbidden = if which == 2 {
                rpl != cpl || dpl != cpl
            } else {
                cpl.max(rpl) > dpl
            };
            if forbidden {
                return Err(Error::Privilege);
            }
            // Only flat data with the accessed bit already set is in this profile.
            if raw & !(3u64 << 45) != 0x00cf_9300_0000_ffff {
                return Err(Error::Unsupported);
            }
            match which {
                0 => self.es = selector,
                2 => self.ss = selector,
                _ => self.ds = selector,
            }
            self.control.after_segment(which == 2);
            return Ok(());
        }
        match which {
            0 => self.es = 0,
            2 if self.control.cpl == 0 => self.ss = 0,
            2 => return Err(Error::Privilege),
            3 => self.ds = 0,
            4 => {
                self.fs = 0;
                self.frame.fs_base = 0;
            }
            5 => {
                self.gs = 0;
                self.frame.gs_base = 0;
            }
            _ => return Err(Error::Unsupported),
        }
        self.control.after_segment(which == 2);
        Ok(())
    }

    // Same-privilege RETFQ only. Commit both stack slots after validation.
    pub(super) fn far_return(&mut self) -> Result<()> {
        let rsp = self.frame.gpr[RSP];
        let raw = u128::from_le_bytes(self.load(rsp, self.control.cpl)?);
        let target = canonical(raw as u64)?;
        let cs = (raw >> 64) as u16;
        if (cs & 3) as u8 != self.control.cpl || self.segment(cs, true)? != self.control.cpl {
            return Err(Error::Privilege);
        }
        self.frame.gpr[RSP] = rsp.wrapping_add(16);
        self.cs = cs;
        self.rip = target;
        self.frame.rflags &= !RF;
        self.control.after_ordinary();
        Ok(())
    }
    pub(super) fn privileged(&self) -> Result<()> {
        if self.control.cpl == 0 {
            Ok(())
        } else {
            Err(Error::Privilege)
        }
    }

    pub(super) fn jump64(&mut self, selector: u16, offset: u32) -> Result<()> {
        use super::mmu::Mode;
        self.privileged()?;
        if self.control.paging.mode != Mode::Compatibility32 {
            return Err(Error::Unsupported);
        }
        if selector & 3 != 0 || self.segment(selector, true)? != 0 {
            return Err(Error::Privilege);
        }
        self.control.paging.mode = Mode::Long64;
        self.cs = selector;
        self.rip = u64::from(offset);
        self.control.after_ordinary();
        self.frame.rflags &= !RF;
        Ok(())
    }

    pub(super) fn load_ldt(&mut self, selector: u16) -> Result<()> {
        self.privileged()?;
        if selector & !3 == 0 {
            self.ldtr = None;
            return Ok(());
        }
        let code = u32::from(selector & !3);
        let ptr = self
            .gdtr
            .selector(selector, 16)
            .map_err(|_| Error::InvalidLdt(code))?;
        let raw = u128::from_le_bytes(self.load(ptr, 0)?);
        let access = (raw >> 40) as u8;
        if access & 0x1f != 2 || raw >> 96 != 0 {
            return Err(Error::InvalidLdt(code));
        }
        if access & 0x80 == 0 {
            return Err(Error::AbsentLdt(code));
        }
        let base = ((raw >> 16) as u64 & 0xff_ffff) | ((raw >> 32) as u64 & !0xff_ffff);
        let base = canonical(base).map_err(|_| Error::InvalidLdt(code))?;
        let limit = (raw as u32 & 0xffff) | ((raw >> 32) as u32 & 0xf_0000);
        let limit = if raw & (1 << 55) != 0 {
            (limit << 12) | 4095
        } else {
            limit
        };
        // The largest eight-byte descriptor ends at byte 65535.
        let limit = limit.min(u32::from(u16::MAX)) as u16;
        self.ldtr = Some((selector, Table { base, limit }));
        Ok(())
    }

    fn segment_address(&self, sel: u16) -> Result<u64> {
        if sel & 4 != 0 {
            let (_, table) = self.ldtr.ok_or(Error::Descriptor)?;
            table.address(sel & !7, 8)
        } else {
            self.gdtr.selector(sel, 8)
        }
    }

    pub(super) fn verify_segment(&mut self, selector: u16, write: bool) -> Result<()> {
        // Invalid selectors clear ZF. Actual memory faults must still be restartable.
        let valid = match self.segment_address(selector) {
            Err(Error::Descriptor | Error::Limit) => false,
            Err(e) => return Err(e),
            Ok(addr) => {
                let raw = u64::from_le_bytes(self.load(addr, 0)?);
                let access = (raw >> 40) as u8;
                let dpl = (access >> 5) & 3;
                let visible = self.control.cpl.max((selector & 3) as u8) <= dpl;
                // VERR/VERW inspect type and privilege without loading the
                // segment, testing P or setting the descriptor's accessed bit.
                let data = access & 0x18 == 0x10;
                let readable_code = access & 0x1a == 0x1a;
                let conforming = access & 4 != 0;
                (data && visible && (!write || access & 2 != 0))
                    || (!write && readable_code && (visible || conforming))
            }
        };
        self.frame.rflags = (self.frame.rflags & !(1 << 6)) | (u64::from(valid) << 6);
        Ok(())
    }

    fn check_umip(&self) -> Result<()> {
        // The current CR4 mask excludes UMIP. Check it before any memory
        // access so extending that mask cannot silently expose these registers.
        const UMIP: u64 = 1 << 11;
        if self.control.paging.read(4) & UMIP != 0 {
            self.privileged()?;
        }
        Ok(())
    }

    pub(super) fn ldt_selector(&self) -> Result<u16> {
        self.check_umip()?;
        Ok(self.ldtr.map_or(0, |(sel, _)| sel))
    }

    pub(super) fn store_table64(&mut self, addr: u64, idt: bool) -> Result<()> {
        self.check_umip()?;
        let table = if idt { self.idtr } else { self.gdtr };
        let mut data = [0; 10];
        data[..2].copy_from_slice(&table.limit.to_le_bytes());
        data[2..].copy_from_slice(&table.base.to_le_bytes());
        self.store(addr, &data, self.control.cpl)
    }

    // LGDT and LIDT have a 32-bit base until CS.L becomes active.
    pub(super) fn load_table(&mut self, addr: u64, idt: bool) -> Result<()> {
        self.privileged()?;
        let value = u128::from_le_bytes({
            let mut buf = [0; 16];
            if self.control.paging.mode == super::mmu::Mode::Long64 {
                buf[..10].copy_from_slice(&self.load::<10>(addr, 0)?);
            } else {
                buf[..6].copy_from_slice(&self.load::<6>(addr, 0)?);
            }
            buf
        });
        let table = Table {
            limit: value as u16,
            base: canonical((value >> 16) as u64)?,
        };
        if idt {
            self.idtr = table;
        } else {
            self.gdtr = table;
        }
        Ok(())
    }

    // LTR caches the 64-bit TSS base and limit and marks an available TSS busy.
    pub(super) fn load_task(&mut self, sel: u16) -> Result<()> {
        self.privileged()?;
        let ptr = self.gdtr.selector(sel, 16)?;
        let raw = u128::from_le_bytes(self.load(ptr, 0)?);
        let access = (raw >> 40) as u8;
        if access & 0x1f != 9 || raw >> 96 != 0 {
            return Err(Error::Descriptor);
        }
        if access & 0x80 == 0 {
            return Err(Error::NotPresent);
        }
        if (raw >> 55) & 1 != 0 || (raw >> 48) & 15 != 0 {
            return Err(Error::Unsupported);
        }
        let base = ((raw >> 16) as u64 & 0xff_ffff) | ((raw >> 32) as u64 & !0xff_ffff);
        let task = Table {
            base: canonical(base)?,
            limit: raw as u16,
        };
        if task.limit < 103 {
            return Err(Error::Limit);
        }
        self.store(ptr, &(raw | (2 << 40)).to_le_bytes(), 0)?;
        self.task = Some(task);
        Ok(())
    }

    // Only 64-bit nonconforming code and writable data segments are modeled.
    fn segment(&mut self, sel: u16, code: bool) -> Result<u8> {
        let raw = u64::from_le_bytes(self.load(self.segment_address(sel)?, 0)?);
        Self::check_segment(raw, code)
    }

    fn check_segment(raw: u64, code: bool) -> Result<u8> {
        let access = (raw >> 40) as u8;
        let valid = if code {
            access & 0x1c == 0x18 && (raw >> 53) & 3 == 1
        } else {
            access & 0x1a == 0x12
        };
        if !valid {
            return Err(Error::Descriptor);
        }
        if access & 0x80 == 0 {
            return Err(Error::NotPresent);
        }
        Ok((access >> 5) & 3)
    }

    pub(super) fn deliver(&mut self, event: Event) -> Result<()> {
        if self.control.paging.mode != super::mmu::Mode::Long64 {
            return Err(Error::Unsupported);
        }
        let (vector, error) = match event {
            Event::DoubleFault => (8, Some(0)),
            Event::DivideError => (0, None),
            Event::Breakpoint => (3, None),
            Event::DeviceUnavailable => (7, None),
            Event::InvalidOpcode => (6, None),
            Event::FloatingPoint => (16, None),
            Event::Interrupt(n) if self.control.accepts_maskable(&self.frame) => (n, None),
            Event::Interrupt(_) => return Err(Error::Masked),
            Event::SegmentNotPresent(code) => (11, Some(code)),
            Event::GeneralProtection(code) => (13, Some(code)),
            Event::PageFault(code) => (14, Some(code)),
        };
        let software = event == Event::Breakpoint;
        let idt_error = (u32::from(vector) << 3) | 2;
        let gate_addr = self.idtr.address(u16::from(vector) * 16, 16).map_err(|e| {
            if software && e == Error::Limit {
                Error::GateProtection(idt_error)
            } else {
                e
            }
        })?;
        let gate = self.load::<16>(gate_addr, 0)?;
        if !matches!(gate[5] & 0x1f, 14 | 15)
            || gate[4] & 0xf8 != 0
            || gate[12..] != [0; 4]
            || (software && self.control.cpl > ((gate[5] >> 5) & 3))
        {
            return Err(if software {
                Error::GateProtection(idt_error)
            } else {
                Error::Descriptor
            });
        }
        if gate[5] & 0x80 == 0 {
            return Err(if software {
                Error::GateNotPresent(idt_error)
            } else {
                Error::NotPresent
            });
        }
        let target = canonical(u64::from_le_bytes([
            gate[0], gate[1], gate[6], gate[7], gate[8], gate[9], gate[10], gate[11],
        ]))?;
        let cs = u16::from_le_bytes([gate[2], gate[3]]);
        let dpl = self.segment(cs, true)?;
        if dpl > self.control.cpl {
            return Err(Error::Privilege);
        }
        let switch = dpl < self.control.cpl;
        let ist = u16::from(gate[4] & 7);
        let old_rsp = self.frame.gpr[RSP];
        let stack = if switch || ist != 0 {
            let offset = if ist == 0 {
                4 + 8 * u16::from(dpl)
            } else {
                36 + 8 * (ist - 1)
            };
            u64::from_le_bytes(
                self.load(self.task.ok_or(Error::Descriptor)?.address(offset, 8)?, 0)?,
            )
        } else {
            old_rsp
        };
        // A software breakpoint is a trap. Only faults force RF in the saved image.
        let saved = self.frame.rflags
            | if !matches!(event, Event::Interrupt(_) | Event::Breakpoint) {
                RF
            } else {
                0
            };
        let words = [
            u64::from(error.unwrap_or_default()),
            self.rip.wrapping_add(u64::from(software)),
            self.cs.into(),
            saved,
            old_rsp,
            self.ss.into(),
        ];
        let mut buf = [0; 48];
        for (i, value) in words.into_iter().enumerate() {
            buf[8 * i..8 * i + 8].copy_from_slice(&value.to_le_bytes());
        }
        let data = if error.is_some() { &buf[..] } else { &buf[8..] };
        let rsp = (canonical(stack)? & !15)
            .checked_sub(data.len() as u64)
            .ok_or(Error::Address)?;
        self.store(rsp, data, dpl)?;
        self.frame.gpr[RSP] = rsp;
        self.frame.rflags &= !(TF | NT | RF | VM);
        if gate[5] & 15 == 14 {
            self.frame.rflags &= !IF;
        }
        if switch {
            self.ss = dpl.into();
        }
        self.cs = (cs & !3) | u16::from(dpl);
        self.control.cpl = dpl;
        self.control.halted = false;
        self.control.after_ordinary();
        self.rip = target;
        Ok(())
    }

    // The handler must consume any error code before IRETQ.
    pub(super) fn iretq(&mut self) -> Result<()> {
        let old = self.frame.rflags;
        if old & NT != 0 {
            return Err(Error::Unsupported);
        }
        let data = self.load::<40>(self.frame.gpr[RSP], self.control.cpl)?;
        let mut words = [0u64; 5];
        for (i, word) in words.iter_mut().enumerate() {
            *word = u64::from_le_bytes(
                data[8 * i..8 * i + 8]
                    .try_into()
                    .map_err(|_| Error::Address)?,
            );
        }
        let [rip, cs, flags, rsp, ss] = words;
        canonical(rip)?;
        canonical(rsp)?;
        let (cs, ss) = (cs as u16, ss as u16);
        let new_cpl = (cs & 3) as u8;
        let cpl = self.control.cpl;
        if new_cpl < cpl || self.segment(cs, true)? != new_cpl {
            return Err(Error::Privilege);
        }
        if ss & !3 == 0 {
            if new_cpl == 3 {
                return Err(Error::Descriptor);
            }
        } else if (ss & 3) as u8 != new_cpl || self.segment(ss, false)? != new_cpl {
            return Err(Error::Privilege);
        }
        if flags & (VM | NT) != 0 {
            return Err(Error::Unsupported);
        }
        let mut writable = 0x25_0dd5; // arithmetic flags, TF, DF, RF, AC and ID
        if cpl == 0 {
            writable |= IOPL;
        }
        if u64::from(cpl) <= ((old & IOPL) >> 12) {
            writable |= IF;
        }
        self.frame.rflags = (old & !writable) | (flags & writable) | 2;
        self.frame.cf = self.frame.rflags & 1;
        self.frame.gpr[RSP] = rsp;
        self.cs = cs;
        self.ss = ss;
        self.rip = rip;
        self.control.cpl = new_cpl;
        self.control.after_ordinary();
        Ok(())
    }
}
