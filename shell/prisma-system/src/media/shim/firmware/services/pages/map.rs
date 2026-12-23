//! Snapshot the page allocator for the EFI loader. All addresses are guest physical.
use super::super::{fifth, Result, INVALID, SMALL};
use super::{Memory, PAGE, START};
use crate::events::{Error, Machine};
use prisma_runtime::executor::gpr::{R8, R9, RCX, RDX};

const STRIDE: usize = 48;

fn append(map: &mut Vec<u8>, kind: u32, start: u64, end: u64) {
    if start >= end {
        return;
    }
    let mut d = [0u8; STRIDE];
    d[..4].copy_from_slice(&kind.to_le_bytes());
    d[8..16].copy_from_slice(&start.to_le_bytes());
    d[24..32].copy_from_slice(&((end - start) / PAGE).to_le_bytes());
    let attributes = if matches!(kind, 5 | 6) {
        8u64 | 1 << 63
    } else {
        8u64
    };
    d[32..40].copy_from_slice(&attributes.to_le_bytes());
    map.extend_from_slice(&d);
}

impl Memory {
    pub(in super::super) fn descriptors(&self, end: u64) -> Vec<u8> {
        let mut map = Vec::new();
        // The fixed low arena is not available for AllocatePages. The pool
        // suballocates from boot services data and never grows into free pages.
        let mut start = 0;
        for (limit, kind) in [
            (0x10000, 0),
            (0x16000, 6),
            (0x17000, 5),
            (0x24000, 6),
            // Preserve EFI tables and the PC video hole. Linux needs a
            // reclaimable low range for its real-mode trampoline after exit.
            (0x9f000, 4),
            (0x200000, 0),
            (0x2de000, 1),
            (START, 4),
        ] {
            append(&mut map, kind, start, end.min(limit));
            start = limit;
        }
        if end <= START {
            return map;
        }
        let mut prev = None;
        for (i, &slot) in self.pages.iter().enumerate() {
            if slot != prev {
                let next = START + i as u64 * PAGE;
                append(&mut map, prev.unwrap_or(7), start, next);
                start = next;
                prev = slot;
            }
        }
        append(&mut map, prev.unwrap_or(7), start, end);
        map
    }

    pub(in super::super) fn get_map(&mut self, m: &mut Machine) -> Result<u64> {
        let size = m.frame.gpr[RCX];
        let dest = m.frame.gpr[RDX];
        let key = m.frame.gpr[R8];
        let stride = m.frame.gpr[R9];
        let version = fifth(m)?;
        if [size, key, stride, version].contains(&0) {
            return Ok(INVALID);
        }
        let capacity = u64::from_le_bytes(m.load(size, 0)?);
        let map = self.descriptors(m.ram.len() as u64);
        let needed = map.len() as u64;
        if capacity >= needed && dest == 0 {
            return Ok(INVALID);
        }
        m.check_write(size, 8)?;
        m.check_write(stride, 8)?;
        m.check_write(version, 4)?;
        if capacity >= needed {
            m.check_write(key, 8)?;
            for i in (0..map.len()).step_by(PAGE as usize) {
                let addr = dest.checked_add(i as u64).ok_or(Error::Address)?;
                m.check_write(addr, (map.len() - i).min(PAGE as usize))?;
            }
        }
        m.store(size, &needed.to_le_bytes(), 0)?;
        m.store(stride, &(STRIDE as u64).to_le_bytes(), 0)?;
        m.store(version, &1u32.to_le_bytes(), 0)?;
        if capacity < needed {
            return Ok(SMALL);
        }
        for (i, chunk) in map.chunks(PAGE as usize).enumerate() {
            m.store(dest + i as u64 * PAGE, chunk, 0)?;
        }
        m.store(key, &self.key.to_le_bytes(), 0)?;
        self.published = Some(self.key);
        Ok(0)
    }
}

#[test]
fn efi_exit_returns_low_ram_between_runtime_tables_and_the_pc_hole() {
    let map = Memory::default().descriptors(64 << 20);
    let entries = map.as_chunks::<STRIDE>().0;
    let find = |start: u64| {
        let d = entries
            .iter()
            .find(|d| d[8..16] == start.to_le_bytes())
            .unwrap();
        (
            u32::from_le_bytes(d[..4].try_into().unwrap()),
            u64::from_le_bytes(d[24..32].try_into().unwrap()),
            d[39] & 0x80 != 0,
        )
    };
    assert_eq!(find(0x17000), (6, 13, true));
    assert_eq!(find(0x24000), (4, 123, false));
    assert_eq!(find(0x9f000), (0, 353, false));
    assert_eq!(find(0x200000), (1, 222, false));
}
