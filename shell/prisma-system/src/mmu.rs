//! Four-level guest translation. The TLB owns guest page numbers, never host pointers.
use super::control::Fault;
use super::events::{canonical, Error, Machine};
use prisma_runtime::executor::{
    gpr::{RAX, RBX, RCX, RDX},
    CpuStateFrame,
};

const PHYS_BITS: u32 = 40;
const PHYS: u64 = (1 << PHYS_BITS) - 1;
const OFFSET: u64 = 4095;
const TABLE: u64 = PHYS & !OFFSET;
const PRESENT: u64 = 1;
const RW: u64 = 2;
const USER: u64 = 4;
const ACCESSED: u64 = 32;
const DIRTY: u64 = 64;
const LARGE: u64 = 128;
const NX: u64 = 1 << 63;
const WP: u64 = 1 << 16;
const PG: u64 = 1 << 31;
pub(super) const TSD: u64 = 1 << 2;
const PAE: u64 = 1 << 5;
const PGE: u64 = 1 << 7;
const SLOTS: usize = 64;

#[derive(Clone, Copy)]
struct Entry {
    page: u64,
    physical: u64,
    permissions: u64,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(super) enum Mode {
    Protected32,
    Compatibility32,
    Long64,
}

pub(super) struct Paging {
    pub(super) mode: Mode,
    lme: bool,
    cr0: u64,
    cr3: u64,
    cr4: u64,
    nxe: bool,
    cache: [Option<Entry>; SLOTS],
}

impl Default for Paging {
    fn default() -> Self {
        Self {
            mode: Mode::Long64,
            lme: true,
            cr0: PG | WP | 0x11,
            cr3: 0,
            cr4: PAE,
            nxe: false,
            cache: [None; SLOTS],
        }
    }
}

impl Paging {
    pub(super) fn protected() -> Self {
        Self {
            cr0: 0x11,
            cr4: 0,
            mode: Mode::Protected32,
            lme: false,
            ..Self::default()
        }
    }
    pub(super) fn lme(&self) -> bool {
        self.lme
    }
    pub(super) fn request_long_mode(&mut self, enable: bool) -> Result<(), Fault> {
        if self.cr0 & PG != 0 && self.lme != enable {
            return Err(Fault::Protection);
        }
        self.lme = enable;
        Ok(())
    }
    pub(super) fn read(&self, index: u8) -> u64 {
        match index {
            0 => self.cr0,
            3 => self.cr3,
            4 => self.cr4,
            _ => unreachable!(),
        }
    }

    pub(super) fn write(&mut self, index: u8, value: u64) -> Result<(), Fault> {
        // Flat protected bootstrap only. Legacy paging and leaving IA-32e are unsupported.
        match index {
            0 if value & 1 != 0
                && value & !0xe005_003f == 0
                && value & 0x6000_0000 != 0x2000_0000 =>
            {
                if value & PG != 0 {
                    if !self.lme || self.cr4 & PAE == 0 {
                        return Err(Fault::Protection);
                    }
                    if self.mode == Mode::Protected32 {
                        self.mode = Mode::Compatibility32;
                    }
                } else if self.mode != Mode::Protected32 {
                    return Err(Fault::Protection);
                }
                self.cr0 = value | 16
            }
            3 if value & !PHYS == 0 => self.cr3 = value & (TABLE | 0x18),
            4 if (self.mode == Mode::Protected32 || value & PAE != 0)
                && value & !(TSD | PAE | PGE | 16 | (1 << 9) | (1 << 10)) == 0 =>
            {
                self.cr4 = value
            }
            _ => return Err(Fault::Protection),
        }
        self.flush();
        Ok(())
    }

    pub(super) fn nxe(&self) -> bool {
        self.nxe
    }
    pub(super) fn set_nxe(&mut self, enabled: bool) {
        if self.nxe != enabled {
            self.nxe = enabled;
            self.flush();
        }
    }
    // Flush conservatively, including global translations even with CR4.PGE.
    // This also invalidates aliased subpages of a huge leaf.
    pub(super) fn flush(&mut self) {
        self.cache.fill(None);
    }
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Profile {
    PreFpu,
    X87,
    #[default]
    Current,
}
#[cfg(test)]
impl Profile {
    pub(super) fn mask(self) -> u64 {
        match self {
            Self::PreFpu => 0x60,
            Self::X87 => 0x0100_0061,
            Self::Current => u64::MAX,
        }
    }
}

// glibc probes leaf 1 for known x86 CPU families. Identify Prisma on the
// hypervisor leaf, independently of the modeled processor vendor.
pub(super) fn system_cpuid(frame: &mut CpuStateFrame, leaf: u32) {
    let text = |s| u64::from(u32::from_le_bytes(s));
    let g = &mut frame.gpr;
    match leaf {
        0 => {
            g[RBX] = text(*b"Genu");
            g[RDX] = text(*b"ineI");
            g[RCX] = text(*b"ntel");
        }
        1 => {
            g[RDX] |= (1 << 8) | (1 << 15) | (1 << 23); // CX8, CMOV, MMX
            g[RCX] |= 1 << 31;
        }
        0x4000_0000 => {
            g[RAX] = 0x4000_0000;
            g[RBX] = text(*b"Pris");
            g[RCX] = text(*b"ma64");
            g[RDX] = text(*b" CPU");
        }
        _ => {}
    }
}

pub(super) fn cpuid(frame: &mut CpuStateFrame) {
    let result: [u32; 4] = match frame.gpr[RAX] as u32 {
        0 => [
            1,
            u32::from_le_bytes(*b"Pris"),
            u32::from_le_bytes(*b" CPU"),
            u32::from_le_bytes(*b"ma64"),
        ],
        1 => [
            0x600,
            0,
            0,
            1 | (1 << 5) | (1 << 6) | (1 << 24) | (1 << 25) | (1 << 26),
        ], // x87, MSR, PAE, FXSR, SSE, SSE2
        0x8000_0000 => [0x8000_0008, 0, 0, 0],
        0x8000_0001 => [0, 0, 0, (1 << 11) | (1 << 20) | (1 << 26) | (1 << 29)],
        0x8000_0008 => [48 << 8 | PHYS_BITS, 0, 0, 0],
        _ => [0; 4],
    };
    for (reg, value) in [RAX, RBX, RCX, RDX].into_iter().zip(result) {
        frame.gpr[reg] = value.into();
    }
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Access {
    Read,
    Write,
    Fetch,
}

impl Machine {
    fn translate(&mut self, addr: u64, access: Access, cpl: u8) -> Result<u64, Error> {
        if self.control.paging.mode == Mode::Protected32 {
            return u32::try_from(addr)
                .map(u64::from)
                .map_err(|_| Error::Address);
        }
        let page = canonical(addr)? & !OFFSET;
        let slot = ((page >> 12) as usize) % SLOTS;
        let write = access == Access::Write;
        let fetch = access == Access::Fetch;
        let user = cpl == 3;
        let mmu = &mut self.control.paging;
        let code =
            (u32::from(write) << 1) | (u32::from(user) << 2) | (u32::from(fetch && mmu.nxe) << 4);
        let fault = |cr2: &mut u64, reason: u32| {
            *cr2 = addr;
            Error::PageFault(code | reason)
        };
        let denied = |flags: u64| {
            (user && flags & USER == 0)
                || (write && (user || mmu.cr0 & WP != 0) && flags & RW == 0)
                || (fetch && flags & NX != 0)
        };
        if let Some(e) = mmu.cache[slot] {
            if e.page == page && (!write || e.permissions & DIRTY != 0) {
                if denied(e.permissions) {
                    return Err(fault(&mut self.control.cr2, 1));
                }
                return Ok(e.physical | (addr & OFFSET));
            }
        }
        let mut table = mmu.cr3 & TABLE;
        let mut flags = RW | USER;
        for shift in [39, 30, 21, 12] {
            let ptr = table + ((addr >> shift) & 511) * 8;
            let raw = self.ram.word(ptr)?;
            if raw & PRESENT == 0 {
                return Err(fault(&mut self.control.cr2, 0));
            }
            let huge = shift != 12 && raw & LARGE != 0;
            let offset = (1u64 << shift) - 1;
            // Bit 12 is PAT for large pages, bit 7 for 4 KiB pages.
            if (raw & 0x000f_ffff_ffff_ffff & !PHYS != 0)
                || (raw & NX != 0 && !mmu.nxe)
                || (huge && (shift == 39 || raw & offset & !0x1fff != 0))
            {
                return Err(fault(&mut self.control.cr2, 9));
            }
            flags &= raw | !(USER | RW);
            flags |= raw & NX;
            table = raw & TABLE;
            let leaf = shift == 12 || huge;
            if leaf && denied(flags) {
                return Err(fault(&mut self.control.cr2, 1));
            }
            let updated = raw | ACCESSED | if leaf && write { DIRTY } else { 0 };
            if updated != raw {
                self.ram.write(ptr, &updated.to_le_bytes())?;
            }
            if leaf {
                let physical = (table & !offset) | (addr & offset);
                mmu.cache[slot] = Some(Entry {
                    page,
                    physical: physical & !OFFSET,
                    permissions: flags | (updated & DIRTY),
                });
                return Ok(physical);
            }
        }
        unreachable!()
    }

    // All current architectural operands are at most one page in length.
    // Resolve both fragments before writing the first guest byte.
    fn fragments(
        &mut self,
        addr: u64,
        len: usize,
        access: Access,
        cpl: u8,
    ) -> Result<(u64, usize, Option<u64>), Error> {
        if len == 0 || len > 4096 {
            return Err(Error::Unsupported);
        }
        canonical(addr.checked_add(len as u64 - 1).ok_or(Error::Address)?)?;
        let split = len.min(4096 - (addr & OFFSET) as usize);
        let first = self.translate(addr, access, cpl)?;
        self.ram.check(first, split)?;
        let second = if split < len {
            let next = self.translate(addr + split as u64, access, cpl)?;
            self.ram.check(next, len - split)?;
            Some(next)
        } else {
            None
        };
        Ok((first, split, second))
    }

    fn copy_in<const N: usize>(
        &mut self,
        addr: u64,
        access: Access,
        cpl: u8,
    ) -> Result<[u8; N], Error> {
        if N != 0 && N <= 4096 - (addr & OFFSET) as usize {
            let phys = self.translate(addr, access, cpl)?;
            return self.ram.read(phys);
        }
        let (first, split, second) = self.fragments(addr, N, access, cpl)?;
        let mut data = [0; N];
        self.ram.copy_into(first, &mut data[..split])?;
        if let Some(next) = second {
            self.ram.copy_into(next, &mut data[split..])?;
        }
        Ok(data)
    }
    pub(super) fn matches_instruction(&mut self, addr: u64, bytes: &[u8]) -> Result<bool, Error> {
        if bytes.len() <= 4096 - (addr & OFFSET) as usize {
            let phys = self.translate(addr, Access::Fetch, self.control.cpl)?;
            if let Ok(current) = self.ram.region(phys, bytes.len()) {
                return Ok(current == bytes);
            }
        }
        // A shorter replacement can end before a now inaccessible page.
        for (i, expected) in bytes.iter().enumerate() {
            if self.fetch::<1>(addr.wrapping_add(i as u64))?[0] != *expected {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub(super) fn fetch_address(&mut self, addr: u64) -> Result<u64, Error> {
        self.translate(addr, Access::Fetch, self.control.cpl)
    }

    pub(super) fn fetch<const N: usize>(&mut self, addr: u64) -> Result<[u8; N], Error> {
        self.copy_in(addr, Access::Fetch, self.control.cpl)
    }
    pub(super) fn load<const N: usize>(&mut self, addr: u64, cpl: u8) -> Result<[u8; N], Error> {
        self.copy_in(addr, Access::Read, cpl)
    }
    // A failed CMPXCHG still performs a write. Check both pages as writable
    // before reading, including for a not-present page (#PF.W must be set).
    pub(super) fn read_for_write(&mut self, addr: u64, width: usize) -> Result<u64, Error> {
        if !matches!(width, 1 | 2 | 4 | 8) {
            return Err(Error::Unsupported);
        }
        let (first, split, second) =
            self.fragments(addr, width, Access::Write, self.control.cpl)?;
        let mut value = [0; 8];
        self.ram.copy_into(first, &mut value[..split])?;
        if let Some(next) = second {
            self.ram.copy_into(next, &mut value[split..width])?;
        }
        Ok(u64::from_le_bytes(value))
    }

    // Check the complete operand before committing, preserving software bytes 464..512.
    pub(super) fn store_fx(&mut self, addr: u64, data: &[u8; 464]) -> Result<(), Error> {
        self.fragments(addr, 512, Access::Write, self.control.cpl)?;
        self.store(addr, data, self.control.cpl)
    }

    pub(super) fn check_write(&mut self, addr: u64, len: usize) -> Result<(), Error> {
        self.fragments(addr, len, Access::Write, self.control.cpl)
            .map(|_| ())
    }

    pub(super) fn store(&mut self, addr: u64, data: &[u8], cpl: u8) -> Result<(), Error> {
        if !data.is_empty() && data.len() <= 4096 - (addr & OFFSET) as usize {
            let phys = self.translate(addr, Access::Write, cpl)?;
            return self.ram.write(phys, data);
        }
        let (first, split, second) = self.fragments(addr, data.len(), Access::Write, cpl)?;
        self.ram.write(first, &data[..split])?;
        if let Some(next) = second {
            self.ram.write(next, &data[split..])?;
        }
        Ok(())
    }
}
