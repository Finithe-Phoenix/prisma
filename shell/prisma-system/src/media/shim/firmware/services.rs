//! Services owned by one verified EFI image invocation.
use super::{HANDLE, HANDLE_PROTOCOL, IMAGE, INVALID, LOADED_IMAGE, UNSUPPORTED};
use crate::events::{Error, Machine};
use prisma_runtime::executor::gpr::{R8, R9, RAX, RCX, RDX, RSP};
use std::collections::BTreeMap;

pub(crate) const GET_VARIABLE: u64 = HANDLE_PROTOCOL + 16;
pub(crate) const ALLOCATE_POOL: u64 = HANDLE_PROTOCOL + 32;
pub(crate) const FREE_POOL: u64 = HANDLE_PROTOCOL + 48;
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

struct Variable {
    vendor: [u8; 16],
    name: Vec<u16>,
    attributes: u32,
    data: Vec<u8>,
}

#[derive(Default)]
pub(crate) struct Services {
    pool: BTreeMap<u64, u64>,
    variables: Vec<Variable>,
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

impl Services {
    pub(crate) fn new() -> Self {
        let mut s = Self::default();
        // This diagnostic profile owns a volatile language setting. No host NVRAM.
        s.variables.push(Variable {
            vendor: GLOBAL,
            name: "Lang".encode_utf16().collect(),
            attributes: 6,
            data: b"eng\0".to_vec(),
        });
        s
    }

    pub(crate) fn outstanding(&self) -> usize {
        self.pool.len()
    }

    fn variable(&self, m: &mut Machine) -> Result<u64> {
        let name = m.frame.gpr[RCX];
        let guid = m.frame.gpr[RDX];
        let attr = m.frame.gpr[R8];
        let size = m.frame.gpr[R9];
        if name == 0 || guid == 0 || size == 0 {
            return Ok(INVALID);
        }
        let vendor = m.load::<16>(guid, 0)?;
        // Keep firmware work per call bounded, even for unterminated guest strings.
        let mut key = [0u16; 256];
        for i in 0..key.len() {
            let addr = name.checked_add(2 * i as u64).ok_or(Error::Address)?;
            key[i] = u16::from_le_bytes(m.load(addr, 0)?);
            if key[i] != 0 {
                continue;
            }
            let Some(v) = self
                .variables
                .iter()
                .find(|v| v.vendor == vendor && v.name == key[..i])
            else {
                return Ok(MISSING);
            };
            let dest = fifth(m)?;
            return output(
                m,
                size,
                dest,
                &v.data,
                (attr != 0).then_some((attr, v.attributes)),
            );
        }
        Ok(INVALID)
    }

    fn allocate(&mut self, m: &mut Machine) -> Result<u64> {
        let kind = m.frame.gpr[RCX] as u32;
        let out = m.frame.gpr[R8];
        if out == 0 || !matches!(kind, 1..=6) {
            return Ok(INVALID);
        }
        let len = m.frame.gpr[RDX].max(1);
        if len > END - START || self.pool.len() >= 4096 {
            return Ok(EXHAUSTED);
        }
        let len = len.next_multiple_of(8);
        let mut base = START;
        for (&addr, &bytes) in &self.pool {
            if base + len <= addr {
                break;
            }
            base = addr + bytes;
        }
        if base + len > END {
            return Ok(EXHAUSTED);
        }
        m.store(out, &base.to_le_bytes(), 0)?;
        self.pool.insert(base, len);
        Ok(0)
    }

    fn free(&mut self, m: &mut Machine) -> Result<u64> {
        let base = m.frame.gpr[RCX];
        let Some(&len) = self.pool.get(&base) else {
            return Ok(INVALID);
        };
        m.ram.region_mut(base, len as usize)?.fill(0);
        self.pool.remove(&base);
        Ok(0)
    }

    fn locate(m: &mut Machine) -> Result<u64> {
        let query = m.frame.gpr[RCX] as u32;
        let guid = m.frame.gpr[RDX];
        let size = m.frame.gpr[R9];
        match query {
            0 => {}
            2 if guid != 0 => {
                if m.load::<16>(guid, 0)? != LOADED_IMAGE {
                    return Ok(MISSING);
                }
            }
            _ => return Ok(INVALID),
        }
        let dest = fifth(m)?;
        output(m, size, dest, &HANDLE.to_le_bytes(), None)
    }

    pub(crate) fn dispatch(&mut self, m: &mut Machine) -> Result<()> {
        if m.control.cpl != 0
            || !matches!(
                m.rip,
                HANDLE_PROTOCOL | GET_VARIABLE | ALLOCATE_POOL | FREE_POOL | LOCATE_HANDLE
            )
            || m.fetch::<1>(m.rip)? != [0xc3]
        {
            return Err(Error::Unsupported);
        }
        m.frame.gpr[RAX] = match m.rip {
            GET_VARIABLE => self.variable(m)?,
            ALLOCATE_POOL => self.allocate(m)?,
            FREE_POOL => self.free(m)?,
            LOCATE_HANDLE => Self::locate(m)?,
            HANDLE_PROTOCOL => {
                let handle = m.frame.gpr[RCX];
                let guid = m.frame.gpr[RDX];
                let out = m.frame.gpr[R8];
                if handle != HANDLE || guid == 0 || out == 0 {
                    INVALID
                } else if m.load::<16>(guid, 0)? != LOADED_IMAGE {
                    UNSUPPORTED
                } else {
                    m.store(out, &IMAGE.to_le_bytes(), 0)?;
                    0
                }
            }
            _ => return Err(Error::Unsupported),
        };
        Ok(())
    }
}

#[cfg(test)]
mod tests;
