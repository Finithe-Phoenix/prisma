//! Check the embedded ELF modules after GRUB's own linker returns.
use crate::events::{Error, Machine};
use crate::media::{u16_at, u32_at, BootMedia};
use std::collections::{BTreeMap, BTreeSet};
type Result<T> = std::result::Result<T, Error>;

const MODS: usize = 0x1f000;
const END: usize = 0x240000;

fn word(b: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(b[i..i + 8].try_into().unwrap())
}

fn section<'a>(elf: &'a [u8], hdr: &[u8]) -> Result<&'a [u8]> {
    elf.get(word(hdr, 24) as usize..)
        .and_then(|b| b.get(..word(hdr, 32) as usize))
        .ok_or(Error::Image)
}

struct Module<'a> {
    code: &'a [u8],
    rela: &'a [u8],
    symbols: &'a [u8],
}

#[derive(Default)]
pub(super) struct Modules<'a> {
    by_symbols: BTreeMap<u64, Module<'a>>,
    loaded: BTreeSet<u64>,
    ranges: BTreeMap<u64, u64>,
}

impl<'a> Modules<'a> {
    pub(super) fn index(media: &'a BootMedia) -> Result<Self> {
        let raw = media.grubx64().get(MODS..END).ok_or(Error::Image)?;
        if u32_at(raw, 0) != 0x676d696d || word(raw, 8) != 24 {
            return Err(Error::Image);
        }
        let bytes = raw.get(..word(raw, 16) as usize).ok_or(Error::Image)?;
        let mut at = 24;
        let mut index = Self::default();
        while at < bytes.len() {
            let hdr = bytes.get(at..at + 8).ok_or(Error::Image)?;
            let len = u32_at(hdr, 4) as usize;
            let elf = bytes.get(at + 8..at + len).ok_or(Error::Image)?;
            if u32_at(hdr, 0) == 0 {
                index.add(elf, (at + 8) as u64)?;
            }
            at += len.next_multiple_of(8);
        }
        if at != bytes.len() || index.by_symbols.len() != 100 {
            return Err(Error::Image);
        }
        Ok(index)
    }

    fn add(&mut self, elf: &'a [u8], offset: u64) -> Result<()> {
        if elf.len() < 64
            || &elf[..6] != b"\x7fELF\x02\x01"
            || u16_at(elf, 16) != 1
            || u16_at(elf, 18) != 62
            || u16_at(elf, 58) != 64
        {
            return Err(Error::Image);
        }
        let table = elf
            .get(word(elf, 40) as usize..)
            .and_then(|s| s.get(..64 * usize::from(u16_at(elf, 60))))
            .ok_or(Error::Image)?;
        let headers = table.as_chunks::<64>().0;
        let text = headers.get(1).ok_or(Error::Image)?;
        if u32_at(text, 4) != 1 || word(text, 8) != 6 {
            return Err(Error::Image);
        }
        let code = section(elf, text)?;
        let Some((idx, sym)) = headers.iter().enumerate().find(|(_, s)| u32_at(*s, 4) == 2) else {
            // all_video is a dependency-only object with no symbol table.
            if !code.is_empty()
                || self
                    .by_symbols
                    .insert(
                        0,
                        Module {
                            code,
                            symbols: &[],
                            rela: &[],
                        },
                    )
                    .is_some()
            {
                return Err(Error::Image);
            }
            return Ok(());
        };
        let symbols = section(elf, sym)?;
        if word(sym, 56) != 24 || !symbols.len().is_multiple_of(24) {
            return Err(Error::Image);
        }
        let mut rela: &[u8] = &[];
        for s in headers {
            if u32_at(s, 4) == 4 && u32_at(s, 44) == 1 {
                if word(s, 56) != 24 || u32_at(s, 40) as usize != idx || !rela.is_empty() {
                    return Err(Error::Image);
                }
                rela = section(elf, s)?;
                if !rela.len().is_multiple_of(24) {
                    return Err(Error::Image);
                }
            }
        }
        let key = offset + word(sym, 24);
        if self
            .by_symbols
            .insert(
                key,
                Module {
                    code,
                    rela,
                    symbols,
                },
            )
            .is_some()
        {
            return Err(Error::Image);
        }
        Ok(())
    }

    pub(super) fn contains(&self, pc: u64) -> bool {
        self.ranges
            .range(..=pc)
            .next_back()
            .is_some_and(|(_, end)| pc < *end)
    }

    pub(super) fn register(&mut self, m: &Machine, base: u64, handle: u64) -> Result<()> {
        m.ram.check(handle, 0x50)?;
        let syms = m.ram.word(handle + 0x28)?;
        let key = if syms == 0 {
            0
        } else {
            syms.checked_sub(m.ram.word(base + 0x1d1e8)?)
                .ok_or(Error::Image)?
        };
        let module = self.by_symbols.get(&key).ok_or(Error::Image)?;
        if self.loaded.contains(&key)
            || key != 0 && m.ram.word(handle + 0x30)? != 24
            || module.code.is_empty() && m.ram.word(handle + 0x38)? != 0
        {
            return Err(Error::Image);
        }
        let start = m.ram.word(handle + 0x48)?;
        if !module.code.is_empty() {
            if start < 8 << 20 || start >= base || !start.is_multiple_of(4096) {
                return Err(Error::Image);
            }
            let actual = m.ram.region(start, module.code.len())?;
            let end = start + actual.len() as u64;
            if end > base
                || self
                    .ranges
                    .range(..end)
                    .next_back()
                    .is_some_and(|(_, e)| *e > start)
            {
                return Err(Error::Image);
            }
            let resolved = m.ram.region(syms, module.symbols.len())?;
            module.verify(actual, resolved, start)?;
            self.ranges.insert(start, end);
        }
        self.loaded.insert(key);
        Ok(())
    }
}

impl Module<'_> {
    // Compare every code byte, including all R_X86_64_64 slots. Only GRUB
    // resolves imports. No host address or host symbol is supplied to it.
    fn verify(&self, actual: &[u8], resolved: &[u8], start: u64) -> Result<()> {
        let mut expected = self.code.to_vec();
        for r in self.rela.as_chunks::<24>().0 {
            let slot = word(r, 0) as usize;
            let symbol = u32_at(r, 12) as usize * 24;
            let sym = self.symbols.get(symbol..symbol + 24).ok_or(Error::Image)?;
            let entry = resolved.get(symbol..symbol + 24).ok_or(Error::Image)?;
            let value = word(entry, 8);
            if u32_at(r, 8) != 1
                || (u16_at(sym, 6) == 1 && value != start.wrapping_add(word(sym, 8)))
            {
                return Err(Error::Image);
            }
            let ptr = value.wrapping_add(word(r, 16));
            expected
                .get_mut(slot..)
                .and_then(|d| d.get_mut(..8))
                .ok_or(Error::Image)?
                .copy_from_slice(&ptr.to_le_bytes());
        }
        if expected != actual {
            return Err(Error::Image);
        }
        Ok(())
    }
}

#[test]
fn verified_lab_image_efi_grub_index_and_relocation_guards() {
    let Some(media) = super::fixture() else {
        return;
    };
    let index = Modules::index(&media).unwrap();
    assert_eq!(index.by_symbols.len(), 100);
    assert_eq!(
        index
            .by_symbols
            .values()
            .filter(|v| !v.code.is_empty())
            .count(),
        98
    );
    assert_eq!(
        index
            .by_symbols
            .values()
            .map(|v| v.rela.len() / 24)
            .sum::<usize>(),
        14967
    );
    let mut sym = [0u8; 24];
    sym[6] = 1;
    let mut resolved = sym;
    resolved[8..16].copy_from_slice(&0x800000u64.to_le_bytes());
    let mut rela = [0u8; 24];
    rela[8] = 1;
    rela[16] = 5;
    let module = Module {
        code: &[0; 9],
        rela: &rela,
        symbols: &sym,
    };
    let mut code = [0u8; 9];
    code[..8].copy_from_slice(&0x800005u64.to_le_bytes());
    assert_eq!(module.verify(&code, &resolved, 0x800000), Ok(()));
    assert_eq!(module.verify(&code, &resolved, 0x801000), Err(Error::Image));
    for idx in [0, 8] {
        code[idx] ^= 1;
        assert_eq!(module.verify(&code, &resolved, 0x800000), Err(Error::Image));
        code[idx] ^= 1;
    }
}
