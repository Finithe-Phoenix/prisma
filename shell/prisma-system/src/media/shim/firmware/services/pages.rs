//! Guest physical pages above the firmware, pool and initial stack.
use super::super::{seal, TABLE};
use super::{Result, EXHAUSTED, INVALID, MISSING};
use crate::events::Machine;
use prisma_runtime::executor::gpr::{R8, R9, RCX, RDX};

mod map;
const START: u64 = 8 << 20;
const PAGE: u64 = 4096;
const CONFIG: u64 = 0x22000;
const MAX_TABLES: usize = 64;

#[derive(Default)]
pub(super) struct Memory {
    pages: Vec<Option<u32>>,
    key: u64,
    published: Option<u64>,
    tables: Vec<([u8; 16], u64)>,
}

impl Memory {
    pub(super) fn accepts(&self, key: u64) -> bool {
        self.published == Some(key) && self.key == key
    }

    pub(super) fn usage(&self) -> (usize, usize) {
        (self.pages.iter().flatten().count(), self.tables.len())
    }

    pub(super) fn allocate(&mut self, m: &mut Machine) -> Result<u64> {
        let mode = m.frame.gpr[RCX] as u32;
        let kind = m.frame.gpr[RDX] as u32;
        let count = m.frame.gpr[R8];
        let out = m.frame.gpr[R9];
        if mode > 2 || matches!(kind, 14..=0x6fff_ffff) || count == 0 || out == 0 {
            return Ok(INVALID);
        }
        let addr = if mode == 0 {
            0
        } else {
            u64::from_le_bytes(m.load(out, 0)?)
        };
        if mode == 2 && !addr.is_multiple_of(PAGE) {
            return Ok(INVALID);
        }
        self.reserve(m, mode, kind, count, out, addr)
    }

    pub(super) fn acpi_pool(&mut self, m: &mut Machine, bytes: u64, out: u64) -> Result<u64> {
        let count = bytes.div_ceil(PAGE);
        let status = self.reserve(m, 0, 9, count, out, 0)?;
        Ok(if status == MISSING { EXHAUSTED } else { status })
    }

    fn reserve(
        &mut self,
        m: &mut Machine,
        mode: u32,
        kind: u32,
        count: u64,
        out: u64,
        addr: u64,
    ) -> Result<u64> {
        let end = m.ram.len() as u64;
        let limit = if mode == 1 {
            end.min(addr.saturating_add(1))
        } else {
            end
        };
        let slots = limit.saturating_sub(START) / PAGE;
        if count > slots {
            return Ok(MISSING);
        }
        m.check_write(out, 8)?;
        self.pages
            .resize((end.saturating_sub(START) / PAGE) as usize, None);
        let n = count as usize;
        let first = if mode == 2 {
            if addr < START || addr > end - count * PAGE {
                return Ok(MISSING);
            }
            let i = ((addr - START) / PAGE) as usize;
            if self.pages[i..i + n].iter().any(Option::is_some) {
                return Ok(MISSING);
            }
            i
        } else {
            let mut run = 0;
            let Some(i) = self.pages[..slots as usize].iter().rposition(|slot| {
                run = if slot.is_some() { 0 } else { run + 1 };
                run == n
            }) else {
                return Ok(MISSING);
            };
            i
        };
        let base = START + first as u64 * PAGE;
        m.store(out, &base.to_le_bytes(), 0)?;
        self.pages[first..first + n].fill(Some(kind));
        self.key = self.key.wrapping_add(1);
        Ok(0)
    }

    pub(super) fn free(&mut self, m: &mut Machine) -> Result<u64> {
        let base = m.frame.gpr[RCX];
        let count = m.frame.gpr[RDX];
        self.release(m, base, count)
    }

    pub(super) fn release(&mut self, m: &mut Machine, base: u64, count: u64) -> Result<u64> {
        if !base.is_multiple_of(PAGE) || count == 0 || count > u64::MAX / PAGE {
            return Ok(INVALID);
        }
        if base < START || count * PAGE > (m.ram.len() as u64).saturating_sub(base) {
            return Ok(MISSING);
        }
        let first = ((base - START) / PAGE) as usize;
        let Some(range) = self.pages.get_mut(first..first + count as usize) else {
            return Ok(MISSING);
        };
        if range.iter().any(Option::is_none) {
            return Ok(MISSING);
        }
        m.ram.region_mut(base, (count * PAGE) as usize)?.fill(0);
        range.fill(None);
        self.key = self.key.wrapping_add(1);
        Ok(0)
    }

    pub(super) fn configure(&mut self, m: &mut Machine) -> Result<u64> {
        let guid = m.frame.gpr[RCX];
        let data = m.frame.gpr[RDX];
        if guid == 0 || data >= m.ram.len() as u64 {
            return Ok(INVALID);
        }
        let key = m.load::<16>(guid, 0)?;
        m.ram.check(TABLE, 120)?;
        let buf = m.ram.region_mut(CONFIG, 24 * MAX_TABLES)?;
        match self.tables.iter().position(|(g, _)| *g == key) {
            Some(i) if data == 0 => {
                self.tables.remove(i);
            }
            Some(i) => self.tables[i].1 = data,
            None if data == 0 => return Ok(MISSING),
            None if self.tables.len() == MAX_TABLES => return Ok(EXHAUSTED),
            None => self.tables.push((key, data)),
        }
        buf.fill(0);
        for (chunk, (id, ptr)) in buf.as_chunks_mut::<24>().0.iter_mut().zip(&self.tables) {
            chunk[..16].copy_from_slice(id);
            chunk[16..].copy_from_slice(&ptr.to_le_bytes());
        }
        let system = m.ram.region_mut(TABLE, 120)?;
        let ptr = if self.tables.is_empty() { 0 } else { CONFIG };
        system[104..112].copy_from_slice(&(self.tables.len() as u64).to_le_bytes());
        system[112..120].copy_from_slice(&ptr.to_le_bytes());
        seal(system, b"IBI SYST");
        Ok(0)
    }
}
