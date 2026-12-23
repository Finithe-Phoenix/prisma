//! Read-only EFI file services. Guest paths never reach the host filesystem.
mod volume;
use super::{
    output, Error, Machine, Result, EXHAUSTED, INVALID, MISSING, UNSUPPORTED, WRITE_PROTECTED,
};
use crate::media::BootMedia;
use prisma_runtime::executor::gpr::{R8, R9, RCX, RDX};

pub(super) const GUID: [u8; 16] = [
    0x22, 0x5b, 0x4e, 0x96, 0x59, 0x64, 0xd2, 0x11, 0x8e, 0x39, 0, 0xa0, 0xc9, 0x69, 0x72, 0x3b,
];
const FILE_INFO: [u8; 16] = [
    0x92, 0x6e, 0x57, 0x09, 0x3f, 0x6d, 0xd2, 0x11, 0x8e, 0x39, 0, 0xa0, 0xc9, 0x69, 0x72, 0x3b,
];
pub(super) const PROTOCOL: u64 = 0x15500;
const ENTRY: u64 = 0x16200;
const HANDLES: u64 = 0x20000;
const STRIDE: u64 = 128;
const MAX_OPEN: usize = 32;

pub(super) fn owns(pc: u64) -> bool {
    (ENTRY..=ENTRY + 160).contains(&pc) && pc.is_multiple_of(16)
}

#[derive(Clone, Copy)]
struct Cursor {
    node: usize,
    pos: u64,
}

pub(crate) struct Files<'a> {
    nodes: Vec<volume::Node<'a>>,
    slots: [Option<Cursor>; MAX_OPEN],
    pub(crate) opens: usize,
    pub(crate) missing: usize,
    pub(crate) bytes: usize,
    pub(crate) grub_bytes: usize,
}

impl<'a> Files<'a> {
    pub(crate) fn mount(media: &'a BootMedia, m: &mut Machine) -> std::io::Result<Self> {
        let nodes = volume::index(media)?;
        Self::install(m).map_err(|_| std::io::Error::other("EFI filesystem mapping"))?;
        Ok(Self {
            nodes,
            slots: [None; MAX_OPEN],
            opens: 0,
            missing: 0,
            bytes: 0,
            grub_bytes: 0,
        })
    }

    fn install(m: &mut Machine) -> Result<()> {
        m.ram.write(PROTOCOL, &0x10000u64.to_le_bytes())?;
        m.ram.write(PROTOCOL + 8, &ENTRY.to_le_bytes())?;
        let mut table = [0u8; 88];
        table[..8].copy_from_slice(&0x10000u64.to_le_bytes());
        for i in 0..=10 {
            let pc = ENTRY + 16 * i as u64;
            m.ram.write(pc, &[0xc3])?;
            if i != 0 {
                table[i * 8..i * 8 + 8].copy_from_slice(&pc.to_le_bytes());
            }
        }
        for slot in 0..MAX_OPEN {
            m.ram.write(HANDLES + slot as u64 * STRIDE, &table)?;
        }
        Ok(())
    }

    fn issue(&mut self, m: &mut Machine, out: u64, node: usize) -> Result<u64> {
        if out == 0 {
            return Ok(INVALID);
        }
        let Some(index) = self.slots.iter().position(Option::is_none) else {
            return Ok(EXHAUSTED);
        };
        let handle = HANDLES + STRIDE * index as u64;
        m.store(out, &handle.to_le_bytes(), 0)?;
        self.slots[index] = Some(Cursor { node, pos: 0 });
        self.opens += 1;
        Ok(0)
    }

    fn resolve(&self, mut current: usize, path: &str) -> Option<usize> {
        if path.starts_with('\\') {
            current = 0;
        }
        for component in path.split('\\') {
            if !self.nodes[current].directory {
                return None;
            }
            match component {
                "" | "." => {}
                ".." => current = self.nodes[current].parent,
                name => {
                    current = self
                        .nodes
                        .iter()
                        .enumerate()
                        .skip(1)
                        .find(|(_, entry)| {
                            entry.parent == current && entry.name.eq_ignore_ascii_case(name)
                        })?
                        .0
                }
            }
        }
        Some(current)
    }

    fn open(&mut self, m: &mut Machine, parent: usize) -> Result<u64> {
        let out = m.frame.gpr[RDX];
        let ptr = m.frame.gpr[R8];
        let mode = m.frame.gpr[R9];
        if out == 0 || ptr == 0 {
            return Ok(INVALID);
        }
        if mode != 1 {
            return Ok(if matches!(mode, 3 | 0x8000_0000_0000_0003) {
                WRITE_PROTECTED
            } else {
                INVALID
            });
        }
        let mut path = Vec::new();
        for i in 0..1024 {
            let c = u16::from_le_bytes(m.load(ptr.checked_add(i * 2).ok_or(Error::Address)?, 0)?);
            if c != 0 {
                path.push(c);
                continue;
            }
            let Ok(name) = String::from_utf16(&path) else {
                return Ok(INVALID);
            };
            let Some(node) = self.resolve(parent, &name) else {
                self.missing += 1;
                return Ok(MISSING);
            };
            return self.issue(m, out, node);
        }
        Ok(INVALID)
    }

    fn read(&mut self, m: &mut Machine, index: usize, cur: Cursor) -> Result<u64> {
        let size = m.frame.gpr[RDX];
        let dest = m.frame.gpr[R8];
        if size == 0 {
            return Ok(INVALID);
        }
        let node = &self.nodes[cur.node];
        if node.directory {
            let child = self
                .nodes
                .iter()
                .skip(1)
                .filter(|n| n.parent == cur.node)
                .nth(cur.pos as usize);
            let Some(child) = child else {
                m.store(size, &0u64.to_le_bytes(), 0)?;
                return Ok(0);
            };
            let status = output(m, size, dest, &child.info(), None)?;
            if status == 0 {
                self.slots[index] = Some(Cursor {
                    pos: cur.pos + 1,
                    ..cur
                });
            }
            return Ok(status);
        }
        if cur.pos > node.data.len() as u64 {
            return Ok((1 << 63) | 7);
        }
        let available = &node.data[cur.pos as usize..];
        let n = u64::from_le_bytes(m.load(size, 0)?).min(available.len() as u64) as usize;
        if n != 0 && dest == 0 {
            return Ok(INVALID);
        }
        // Preflight all pages before a multi-page read changes guest memory or position.
        m.check_write(size, 8)?;
        for (i, chunk) in available[..n].chunks(4096).enumerate() {
            m.check_write(
                dest.checked_add((i * 4096) as u64).ok_or(Error::Address)?,
                chunk.len(),
            )?;
        }
        for (i, chunk) in available[..n].chunks(4096).enumerate() {
            m.store(dest + (i * 4096) as u64, chunk, 0)?;
        }
        m.store(size, &(n as u64).to_le_bytes(), 0)?;
        self.slots[index] = Some(Cursor {
            pos: cur.pos + n as u64,
            ..cur
        });
        self.bytes += n;
        if node.name.eq_ignore_ascii_case("grubx64.efi") {
            self.grub_bytes += n;
        }
        Ok(0)
    }

    pub(super) fn dispatch(&mut self, m: &mut Machine) -> Result<u64> {
        let this = m.frame.gpr[RCX];
        let arg = m.frame.gpr[RDX];
        if m.rip == ENTRY {
            if this != PROTOCOL {
                return Ok(INVALID);
            }
            return self.issue(m, arg, 0);
        }
        if !(HANDLES..HANDLES + MAX_OPEN as u64 * STRIDE).contains(&this)
            || !this.is_multiple_of(STRIDE)
        {
            return Ok(INVALID);
        }
        let slot = ((this - HANDLES) / STRIDE) as usize;
        let Some(cur) = self.slots[slot] else {
            return Ok(INVALID);
        };
        let node = &self.nodes[cur.node];
        match (m.rip - ENTRY) / 16 {
            1 => self.open(m, cur.node),
            2 | 3 => {
                self.slots[slot] = None;
                Ok(if m.rip == ENTRY + 48 { 2 } else { 0 })
            }
            4 => self.read(m, slot, cur),
            5 | 9 | 10 => Ok(WRITE_PROTECTED),
            6 if node.directory => Ok(UNSUPPORTED),
            6 if arg == 0 => Ok(INVALID),
            6 => {
                m.store(arg, &cur.pos.to_le_bytes(), 0)?;
                Ok(0)
            }
            7 if node.directory && arg != 0 => Ok(UNSUPPORTED),
            7 => {
                let pos = if arg == u64::MAX {
                    node.data.len() as u64
                } else {
                    arg
                };
                self.slots[slot] = Some(Cursor { pos, ..cur });
                Ok(0)
            }
            8 if arg == 0 => Ok(INVALID),
            8 if m.load::<16>(arg, 0)? == FILE_INFO => {
                output(m, m.frame.gpr[R8], m.frame.gpr[R9], &node.info(), None)
            }
            _ => Ok(UNSUPPORTED),
        }
    }
}

#[cfg(test)]
mod tests;
