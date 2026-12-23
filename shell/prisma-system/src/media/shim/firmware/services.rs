//! Services owned by one verified EFI image invocation.
use super::{
    CD_PATH, DEVICE, DEVICE_PATH, HANDLE, HANDLE_PROTOCOL, IMAGE, INVALID, LOADED_IMAGE,
    UNSUPPORTED,
};
use crate::events::{Error, Machine};
use prisma_runtime::executor::gpr::{R8, R9, RAX, RCX, RDX, RSP};
use std::collections::BTreeMap;

pub(crate) const GET_VARIABLE: u64 = HANDLE_PROTOCOL + 16;
pub(crate) const ALLOCATE_POOL: u64 = HANDLE_PROTOCOL + 32;
pub(crate) const FREE_POOL: u64 = HANDLE_PROTOCOL + 48;
pub(crate) const LOCATE_DEVICE_PATH: u64 = 0x16490;
pub(crate) const LOCATE_HANDLE: u64 = HANDLE_PROTOCOL + 64;
const SMALL: u64 = (1 << 63) | 5;
const EXHAUSTED: u64 = (1 << 63) | 9;
const MISSING: u64 = (1 << 63) | 14;
const GLOBAL: [u8; 16] = [
    0x61, 0xdf, 0xe4, 0x8b, 0xca, 0x93, 0xd2, 0x11, 0xaa, 0x0d, 0, 0xe0, 0x98, 0x03, 0x2b, 0x8c,
];
const START: u64 = 0x300000;
const END: u64 = 0x700000;
type Result<T> = std::result::Result<T, Error>;

use super::{console, input};
mod fs;
mod optical;
mod pages;
pub(crate) const GET_MAP: u64 = 0x16330;
pub(crate) const EXIT_BOOT_SERVICES: u64 = 0x164b0;
mod protocols;
pub(crate) const WATCHDOG: u64 = 0x16450;
pub(crate) const STALL: u64 = 0x16460;
const HZ: u64 = 100_000_000;
pub(crate) const OPEN_PROTOCOL: u64 = 0x16430;
pub(crate) const CLOSE_PROTOCOL: u64 = 0x16440;
pub(crate) const LOCATE_BUFFER: u64 = 0x164a0;
pub(crate) const LOCATE_PROTOCOL: u64 = 0x16400;
pub(crate) const ADD_PROTOCOLS: u64 = 0x16410;
pub(crate) const REMOVE_PROTOCOLS: u64 = 0x16420;
pub(crate) const ALLOCATE_PAGES: u64 = 0x16300;
pub(crate) const FREE_PAGES: u64 = 0x16310;
pub(crate) const INSTALL_TABLE: u64 = 0x16320;
mod nvram;
mod runtime;
pub(crate) use runtime::{Runtime, RT_UNSUPPORTED, SET_VIRTUAL_MAP};
pub(crate) const SET_VARIABLE: u64 = HANDLE_PROTOCOL + 80;
pub(crate) const QUERY_INFO: u64 = HANDLE_PROTOCOL + 96;
const WRITE_PROTECTED: u64 = (1 << 63) | 8;
const SHIM: [u8; 16] = [
    0x50, 0xab, 0x5d, 0x60, 0x46, 0xe0, 0, 0x43, 0xab, 0xb6, 0x3d, 0xd8, 0x10, 0xdd, 0x8b, 0x23,
];
const MAX_DATA: usize = 4096;
const MAX_NAME: usize = 255;
const MAX_VARS: usize = 64;
#[derive(Clone)]
struct Variable {
    vendor: [u8; 16],
    name: Vec<u16>,
    attributes: u32,
    data: Vec<u8>,
}

#[derive(Default)]
pub(crate) struct Services<'a> {
    pub(crate) optical: Option<optical::Optical<'a>>,
    pub(crate) files: Option<fs::Files<'a>>,
    pub(crate) screen: console::Console,
    pub(crate) keyboard: input::Keyboard,
    memory: pages::Memory,
    protocols: protocols::Protocols,
    deadline: Option<u64>,
    exited: bool,
    pool: BTreeMap<u64, u64>,
    variables: Vec<Variable>,
    store: Option<nvram::Store>,
}

fn copy_out(m: &mut Machine, dest: u64, data: &[u8]) -> Result<()> {
    for (i, chunk) in data.chunks(4096).enumerate() {
        m.check_write(
            dest.checked_add((i * 4096) as u64).ok_or(Error::Address)?,
            chunk.len(),
        )?;
    }
    for (i, chunk) in data.chunks(4096).enumerate() {
        m.store(dest + (i * 4096) as u64, chunk, 0)?;
    }
    Ok(())
}

fn fifth(m: &mut Machine) -> Result<u64> {
    let at = m.frame.gpr[RSP].checked_add(40).ok_or(Error::Address)?;
    Ok(u64::from_le_bytes(m.load(at, 0)?))
}

fn output(
    m: &mut Machine,
    size: u64,
    dest: u64,
    data: &[u8],
    attributes: Option<(u64, u32)>,
) -> Result<u64> {
    if size == 0 {
        return Ok(INVALID);
    }
    let needed = data.len() as u64;
    let small = u64::from_le_bytes(m.load(size, 0)?) < needed;
    if !small && dest == 0 {
        return Ok(INVALID);
    }
    // Validate every output before committing the first guest-visible byte.
    m.check_write(size, 8)?;
    if !small {
        m.check_write(dest, data.len())?;
    }
    if let Some((ptr, value)) = attributes {
        m.check_write(ptr, 4)?;
        m.store(ptr, &value.to_le_bytes(), 0)?;
    }
    m.store(size, &needed.to_le_bytes(), 0)?;
    if small {
        return Ok(SMALL);
    }
    m.store(dest, data, 0)?;
    Ok(0)
}

impl<'a> Services<'a> {
    pub(crate) fn mount(
        &mut self,
        m: &mut Machine,
        media: &'a crate::media::BootMedia,
    ) -> std::io::Result<()> {
        self.files = Some(fs::Files::mount(media, m)?);
        if media.iso.is_some() {
            self.optical = Some(
                optical::Optical::mount(media, m)
                    .map_err(|_| std::io::Error::other("EFI optical mapping"))?,
            );
        }
        Ok(())
    }
    pub(crate) fn new() -> Self {
        let mut s = Self {
            deadline: Some(300 * HZ),
            ..Self::default()
        };
        // This diagnostic profile owns a volatile language setting. No host NVRAM.
        s.variables.push(Variable {
            vendor: GLOBAL,
            name: "Lang".encode_utf16().collect(),
            attributes: 6,
            data: b"eng\0".to_vec(),
        });
        s
    }

    pub(crate) fn usage(&self) -> (usize, usize) {
        self.memory.usage()
    }

    pub(crate) fn outstanding(&self) -> usize {
        self.pool.len()
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub(crate) fn with_store(dir: &std::path::Path) -> std::io::Result<Self> {
        let (store, vars) = nvram::Store::open(dir)?;
        let mut s = Self::new();
        s.variables.extend(vars);
        s.store = Some(store);
        Ok(s)
    }

    fn key(m: &mut Machine) -> Result<Option<([u8; 16], Vec<u16>)>> {
        let name = m.frame.gpr[RCX];
        let guid = m.frame.gpr[RDX];
        if name == 0 || guid == 0 {
            return Ok(None);
        }
        let vendor = m.load::<16>(guid, 0)?;
        let mut key = Vec::new();
        for i in 0..=MAX_NAME {
            let addr = name.checked_add(2 * i as u64).ok_or(Error::Address)?;
            let word = u16::from_le_bytes(m.load(addr, 0)?);
            if word == 0 {
                return Ok(Some((vendor, key)));
            }
            key.push(word);
        }
        Ok(None)
    }

    fn variable(&self, m: &mut Machine) -> Result<u64> {
        let size = m.frame.gpr[R9];
        let attr = m.frame.gpr[R8];
        if size == 0 {
            return Ok(INVALID);
        }
        let Some((vendor, name)) = Self::key(m)? else {
            return Ok(INVALID);
        };
        let Some(v) = self.variables.iter().find(|v| {
            v.vendor == vendor && v.name == name && (!self.exited || v.attributes & 4 != 0)
        }) else {
            return Ok(MISSING);
        };
        let dest = fifth(m)?;
        output(
            m,
            size,
            dest,
            &v.data,
            (attr != 0).then_some((attr, v.attributes)),
        )
    }

    fn set_variable(&mut self, m: &mut Machine) -> Result<u64> {
        let Some((vendor, name)) = Self::key(m)? else {
            return Ok(INVALID);
        };
        if name.is_empty() {
            return Ok(INVALID);
        }
        // Only ordinary shim-owned records are writable in this profile.
        if vendor != SHIM {
            return Ok(WRITE_PROTECTED);
        }
        let attributes = m.frame.gpr[R8] as u32;
        let size = m.frame.gpr[R9];
        if !matches!(attributes, 0 | 2 | 3 | 6 | 7) {
            return Ok(INVALID);
        }
        if size > MAX_DATA as u64 {
            return Ok(EXHAUSTED);
        }
        let mut pending = self.variables.clone();
        let current = pending
            .iter()
            .position(|v| v.vendor == vendor && v.name == name);
        let persist = if size == 0 || attributes == 0 {
            let Some(i) = current else {
                return Ok(MISSING);
            };
            pending.remove(i).attributes & 1 != 0
        } else {
            if let Some(i) = current {
                if pending[i].attributes != attributes {
                    return Ok(INVALID);
                }
                pending.remove(i);
            }
            if pending.len() > MAX_VARS {
                return Ok(EXHAUSTED);
            }
            let ptr = fifth(m)?;
            if ptr == 0 {
                return Ok(INVALID);
            }
            let mut data = Vec::with_capacity(size as usize);
            for i in 0..size {
                data.push(m.load::<1>(ptr.checked_add(i).ok_or(Error::Address)?, 0)?[0]);
            }
            pending.push(Variable {
                vendor,
                name,
                attributes,
                data,
            });
            attributes & 1 != 0
        };
        if persist {
            let store = self.store.as_ref().ok_or(Error::Unsupported)?;
            store.save(&pending).map_err(|_| Error::Execution)?;
        }
        self.variables = pending;
        Ok(0)
    }

    fn query_info(&self, m: &mut Machine) -> Result<u64> {
        let attr = m.frame.gpr[RCX] as u32;
        if attr == 0 || attr & 2 == 0 {
            return Ok(INVALID);
        }
        if attr & !7 != 0 {
            return Ok(UNSUPPORTED);
        }
        let outputs = [m.frame.gpr[RDX], m.frame.gpr[R8], m.frame.gpr[R9]];
        if outputs.contains(&0) {
            return Ok(INVALID);
        }
        for out in outputs {
            m.check_write(out, 8)?;
        }
        // All writable attributes draw from the same fixed number of slots.
        let used = self.variables.iter().filter(|v| v.vendor == SHIM).count();
        let free = MAX_VARS.saturating_sub(used);
        let limit = MAX_DATA as u64;
        for (addr, value) in
            outputs
                .into_iter()
                .zip([MAX_VARS as u64 * limit, free as u64 * limit, limit])
        {
            m.store(addr, &value.to_le_bytes(), 0)?;
        }
        Ok(0)
    }

    fn allocate(&mut self, m: &mut Machine) -> Result<u64> {
        let kind = m.frame.gpr[RCX] as u32;
        let out = m.frame.gpr[R8];
        if out == 0 || !matches!(kind, 1..=6 | 9) {
            return Ok(INVALID);
        }
        let len = m.frame.gpr[RDX].max(1);
        // Linux publishes its final memory map as EfiACPIReclaimMemory.
        // The fixed boot-services arena becomes reusable too early for that map.
        if kind == 9 {
            if self.pool.len() >= 4096 {
                return Ok(EXHAUSTED);
            }
            let status = self.memory.acpi_pool(m, len, out)?;
            if status == 0 {
                let base = u64::from_le_bytes(m.load(out, 0)?);
                self.pool.insert(base, len.next_multiple_of(4096));
            }
            return Ok(status);
        }
        let Some((base, len)) = self.pool_slot(len) else {
            return Ok(EXHAUSTED);
        };
        m.store(out, &base.to_le_bytes(), 0)?;
        self.pool.insert(base, len);
        Ok(0)
    }

    fn pool_slot(&self, len: u64) -> Option<(u64, u64)> {
        if len == 0 || len > END - START || self.pool.len() >= 4096 {
            return None;
        }
        let len = len.next_multiple_of(8);
        let mut base = START;
        for (&addr, &bytes) in self.pool.range(..END) {
            if base + len <= addr {
                break;
            }
            base = addr + bytes;
        }
        (base + len <= END).then_some((base, len))
    }

    fn free(&mut self, m: &mut Machine) -> Result<u64> {
        let base = m.frame.gpr[RCX];
        let Some(&len) = self.pool.get(&base) else {
            return Ok(INVALID);
        };
        if base >= END {
            let status = self.memory.release(m, base, len / 4096)?;
            if status != 0 {
                return Ok(status);
            }
        } else {
            m.ram.region_mut(base, len as usize)?.fill(0);
        }
        self.pool.remove(&base);
        Ok(0)
    }

    pub(crate) fn expired(&self, cycles: u64) -> bool {
        self.deadline.is_some_and(|end| cycles >= end)
    }

    fn watchdog(&mut self, m: &Machine) -> u64 {
        let seconds = m.frame.gpr[RCX];
        if seconds == 0 {
            self.deadline = None;
            return 0;
        }
        if m.frame.gpr[RDX] <= 0xffff {
            return INVALID;
        }
        // No persistent firmware event log is exposed to this guest.
        if m.frame.gpr[R8] != 0 {
            return UNSUPPORTED;
        }
        let Some(end) = seconds
            .checked_mul(HZ)
            .and_then(|ticks| m.cycles.checked_add(ticks))
        else {
            return INVALID;
        };
        self.deadline = Some(end);
        0
    }

    fn exit_boot_services(&mut self, m: &mut Machine) -> Result<u64> {
        if m.frame.gpr[RCX] != HANDLE || !self.memory.accepts(m.frame.gpr[RDX]) {
            return Ok(INVALID);
        }
        let system = m.ram.region_mut(super::TABLE, 120)?;
        // Clear the three console handle/interface pairs and BootServices.
        system[40..88].fill(0);
        system[96..104].fill(0);
        super::seal(system, b"IBI SYST");
        self.deadline = None;
        self.exited = true;
        Ok(0)
    }

    pub(crate) fn dispatch(&mut self, m: &mut Machine) -> Result<()> {
        if self.exited && !matches!(m.rip, GET_VARIABLE | SET_VARIABLE | QUERY_INFO) {
            return Err(Error::Unsupported);
        }
        if m.control.cpl != 0
            || !console::owns(m.rip)
                && !fs::owns(m.rip)
                && !optical::owns(m.rip)
                && !matches!(
                    m.rip,
                    HANDLE_PROTOCOL
                        | GET_VARIABLE
                        | QUERY_INFO
                        | SET_VIRTUAL_MAP
                        | RT_UNSUPPORTED
                        | SET_VARIABLE
                        | STALL
                        | input::RESET
                        | input::READ_KEY
                        | WATCHDOG
                        | OPEN_PROTOCOL
                        | CLOSE_PROTOCOL
                        | LOCATE_PROTOCOL
                        | LOCATE_BUFFER
                        | ADD_PROTOCOLS
                        | REMOVE_PROTOCOLS
                        | ALLOCATE_PAGES
                        | GET_MAP
                        | EXIT_BOOT_SERVICES
                        | FREE_PAGES
                        | INSTALL_TABLE
                        | ALLOCATE_POOL
                        | FREE_POOL
                        | LOCATE_HANDLE
                        | LOCATE_DEVICE_PATH
                )
            || m.fetch::<1>(m.rip)? != [0xc3]
        {
            return Err(Error::Unsupported);
        }
        m.frame.gpr[RAX] = match m.rip {
            pc if optical::owns(pc) => self
                .optical
                .as_mut()
                .ok_or(Error::Unsupported)?
                .dispatch(m)?,
            pc if fs::owns(pc) => self.files.as_mut().ok_or(Error::Unsupported)?.dispatch(m)?,
            pc if console::owns(pc) => self.screen.dispatch(m)?,
            SET_VIRTUAL_MAP | RT_UNSUPPORTED => UNSUPPORTED,
            QUERY_INFO => self.query_info(m)?,
            GET_VARIABLE => self.variable(m)?,
            SET_VARIABLE => self.set_variable(m)?,
            ALLOCATE_PAGES => self.memory.allocate(m)?,
            EXIT_BOOT_SERVICES => self.exit_boot_services(m)?,
            GET_MAP => self.memory.get_map(m)?,
            FREE_PAGES => {
                let first = m.frame.gpr[RCX];
                let end = first.saturating_add(m.frame.gpr[RDX].saturating_mul(4096));
                if self
                    .pool
                    .range(END..)
                    .any(|(&base, &len)| first < base + len && base < end)
                {
                    INVALID
                } else {
                    self.memory.free(m)?
                }
            }
            INSTALL_TABLE => self.memory.configure(m)?,
            ALLOCATE_POOL => self.allocate(m)?,
            FREE_POOL => self.free(m)?,
            LOCATE_HANDLE | LOCATE_BUFFER => self.locate(m)?,
            LOCATE_DEVICE_PATH => self.locate_device_path(m)?,
            STALL => match m.frame.gpr[RCX]
                .checked_mul(HZ / 1_000_000)
                .and_then(|delay| m.cycles.checked_add(delay))
            {
                Some(end) => {
                    m.cycles = end;
                    0
                }
                None => INVALID,
            },
            input::RESET | input::READ_KEY => self.keyboard.dispatch(m)?,
            WATCHDOG => self.watchdog(m),
            OPEN_PROTOCOL | CLOSE_PROTOCOL => self.access(m)?,
            HANDLE_PROTOCOL | LOCATE_PROTOCOL => self.lookup(m)?,
            ADD_PROTOCOLS | REMOVE_PROTOCOLS => self.change_protocols(m)?,
            _ => return Err(Error::Unsupported),
        };
        Ok(())
    }
}

#[cfg(test)]
mod tests;
