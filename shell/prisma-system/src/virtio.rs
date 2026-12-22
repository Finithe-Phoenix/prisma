//! One legacy virtio-blk PCI function. Single vCPU, synchronous split queue.
use super::{
    block::{Disk, MAX_IO_BYTES},
    events::{Error, Ram},
    io::Width,
    pic::Pics,
};

type Result<T> = std::result::Result<T, Error>;
const N: u16 = 128;
const AVAIL: u64 = N as u64 * 16;
const USED: u64 = 4096; // Legacy queue alignment.
const RING_BYTES: usize = USED as usize + 6 + N as usize * 8;
const FLUSH: u32 = 1 << 9;
const RO: u32 = 1 << 5;
const SEG_MAX: u32 = 1 << 2;
const INTX_OFF: u32 = 1 << 10;

pub(super) struct Device {
    disk: Disk,
    bar: u32,
    command: u32,
    queue: Queue,
}

#[derive(Default)]
struct Queue {
    features: u32,
    select: u16,
    pfn: u32,
    next: u16,
    status: u8,
    irq: bool,
}

impl Device {
    pub(super) fn new(disk: Disk) -> Self {
        Self {
            disk,
            bar: 0xc001,
            command: 0,
            queue: Queue::default(),
        }
    }

    pub(super) fn close(self) -> std::io::Result<()> {
        self.disk.close()
    }

    pub(super) fn config(
        &mut self,
        addr: u32,
        mask: u32,
        write: Option<u32>,
        pics: &mut Pics,
    ) -> u32 {
        let merge = |old| write.map_or(old, |v| (old & !mask) | (v & mask));
        // The host bridge makes mechanism 1 discoverable on a firmware-less bus.
        match addr {
            0 => 0x0001_1234,
            8 => 0x0600_0000,
            4 | 12..=0xfc => 0,
            0x800 => 0x1001_1af4,
            0x804 => {
                let old = self.command;
                self.command = merge(old) & (INTX_OFF | 5);
                if old & INTX_OFF != 0 && self.command & INTX_OFF == 0 && self.queue.irq {
                    pics.disk_edge();
                }
                self.command | (u32::from(self.queue.irq) << 19)
            }
            0x808 => 0x0100_0000,
            0x810 => {
                self.bar = (merge(self.bar) & !63) | 1;
                self.bar
            }
            0x82c => 0x0002_1af4,
            0x83c => 0x10b, // INTA wired to IRQ11
            0x80c | 0x814..=0x828 | 0x830..=0x838 | 0x840..=0x8fc => 0,
            _ => u32::MAX,
        }
    }

    pub(super) fn handles(&self, port: u16) -> bool {
        self.command & 1 != 0 && self.bar >= 0x1001 && u32::from(port & !63) == self.bar & !63
    }

    pub(super) fn access(
        &mut self,
        port: u16,
        width: Width,
        write: Option<u32>,
        ram: &mut Ram,
        pics: &mut Pics,
    ) -> Result<u32> {
        use Width::*;
        let q = &mut self.queue;
        let offered = SEG_MAX | FLUSH | if self.disk.read_only() { RO } else { 0 };
        let value = match (port & 63, width, write) {
            (0, Dword, None) => offered,
            (4, Dword, None) => q.features,
            (4, Dword, Some(v)) if v & !offered == 0 && q.status & 4 == 0 => {
                q.features = v;
                0
            }
            (8, Dword, None) => {
                if q.select == 0 {
                    q.pfn
                } else {
                    0
                }
            }
            (8, Dword, Some(pfn)) if q.select == 0 && (pfn == 0 || q.pfn == 0) => {
                if pfn != 0 {
                    ram.check(u64::from(pfn) << 12, RING_BYTES)?;
                }
                q.pfn = pfn;
                q.next = 0;
                0
            }
            (12, Word, None) => {
                if q.select == 0 {
                    N.into()
                } else {
                    0
                }
            }
            (14, Word, Some(v)) => {
                q.select = v as u16;
                0
            }
            (14, Word, None) => q.select.into(),
            (16, Word, Some(0)) if self.command & 4 != 0 && q.pfn != 0 && q.status & 0xc7 == 7 => {
                if q.drain(ram, &mut self.disk)? && !q.irq {
                    q.irq = true;
                    if self.command & INTX_OFF == 0 {
                        pics.disk_edge();
                    }
                }
                0
            }
            (18, Byte, Some(0)) => {
                *q = Queue::default();
                0
            }
            (18, Byte, Some(v)) => {
                q.status = v as u8;
                0
            }
            (18, Byte, None) => q.status.into(),
            (19, Byte, None) => std::mem::take(&mut q.irq).into(),
            (off @ 20..=60, _, None) => {
                let mut cfg = [0u8; 44];
                cfg[..8].copy_from_slice(&self.disk.sectors().to_le_bytes());
                cfg[12..16].copy_from_slice(&u32::from(N - 2).to_le_bytes());
                let i = usize::from(off - 20);
                u32::from_le_bytes(cfg[i..i + 4].try_into().unwrap()) & width.mask()
            }
            _ => return Err(Error::Port(port)),
        };
        Ok(value)
    }
}

#[derive(Clone, Copy)]
struct Buffer {
    addr: u64,
    len: usize,
    writable: bool,
}

impl Buffer {
    fn overlaps(self, other: Self) -> bool {
        self.addr < other.addr + other.len as u64 && other.addr < self.addr + self.len as u64
    }
}

fn short(ram: &Ram, at: u64) -> Result<u16> {
    Ok(u16::from_le_bytes(ram.read(at)?))
}

impl Queue {
    fn drain(&mut self, ram: &mut Ram, disk: &mut Disk) -> Result<bool> {
        let base = u64::from(self.pfn) << 12;
        let avail = base + AVAIL;
        let used = base + USED;
        let pending = short(ram, avail + 2)?.wrapping_sub(self.next);
        if pending > N || short(ram, used + 2)? != self.next {
            return Err(Error::Descriptor);
        }
        for _ in 0..pending {
            let slot = u64::from(self.next % N);
            let head = short(ram, avail + 4 + 2 * slot)?;
            let len = self.request(ram, disk, base, head)?;
            ram.write(used + 4 + 8 * slot, &u32::from(head).to_le_bytes())?;
            ram.write(used + 8 + 8 * slot, &len.to_le_bytes())?;
            self.next = self.next.wrapping_add(1);
            ram.write(used + 2, &self.next.to_le_bytes())?;
        }
        Ok(pending != 0 && short(ram, avail)? & 1 == 0)
    }

    fn request(&self, ram: &mut Ram, disk: &mut Disk, base: u64, mut id: u16) -> Result<u32> {
        let ring = Buffer {
            addr: base,
            len: RING_BYTES,
            writable: true,
        };
        let mut chain = Vec::<Buffer>::with_capacity(N as usize);
        let mut seen = 0u128;
        let mut total = 0usize;
        loop {
            if id >= N || seen & (1u128 << id) != 0 {
                return Err(Error::Descriptor);
            }
            seen |= 1u128 << id;
            let at = base + 16 * u64::from(id);
            let flags = short(ram, at + 12)?;
            let addr = ram.word(at)?;
            let len = u32::from_le_bytes(ram.read(at + 8)?) as usize;
            if flags & !3 != 0 || len == 0 || len > MAX_IO_BYTES {
                return Err(Error::Descriptor);
            }
            ram.check(addr, len)?;
            let buf = Buffer {
                addr,
                len,
                writable: flags & 2 != 0,
            };
            total += len;
            if total > MAX_IO_BYTES + 17
                || ring.overlaps(buf)
                || chain.iter().any(|b| b.overlaps(buf))
            {
                return Err(Error::Descriptor);
            }
            chain.push(buf);
            if flags & 1 == 0 {
                break;
            }
            id = short(ram, at + 14)?;
        }
        let [header, data @ .., status] = chain.as_slice() else {
            return Err(Error::Descriptor);
        };
        if header.writable || header.len != 16 || !status.writable || status.len != 1 {
            return Err(Error::Descriptor);
        }
        let op = u32::from_le_bytes(ram.read(header.addr)?);
        let sector = ram.word(header.addr + 8)?;
        let len = total - 17;
        let mut used = 1;
        let result = match op {
            0 | 1 | 8 => {
                if data.iter().any(|b| b.writable != (op != 1)) {
                    return Err(Error::Descriptor);
                }
                let mut buf = vec![0u8; len];
                if op == 1 {
                    let mut cursor = 0;
                    for b in data {
                        ram.copy_into(b.addr, &mut buf[cursor..cursor + b.len])?;
                        cursor += b.len;
                    }
                    u8::from(disk.write(sector, &buf).is_err())
                } else {
                    let ok = if op == 8 {
                        if len == 20 {
                            buf[..10].copy_from_slice(b"PrismaDisk");
                        }
                        len == 20
                    } else {
                        disk.read(sector, &mut buf).is_ok()
                    };
                    if ok {
                        let mut cursor = 0;
                        for b in data {
                            ram.write(b.addr, &buf[cursor..cursor + b.len])?;
                            cursor += b.len;
                        }
                        used += len as u32;
                    }
                    u8::from(!ok)
                }
            }
            4 if self.features & FLUSH != 0 && data.is_empty() => u8::from(disk.flush().is_err()),
            _ => 2,
        };
        ram.write(status.addr, &[result])?;
        Ok(used)
    }
}

#[cfg(test)]
mod tests;
