//! Per-vCPU register translations. Always refetch with current guest permissions
//! and compare the entire instruction, including immediates, before reuse.
use super::events::Error;
use super::mmu::Mode;
use prisma_runtime::executor::{CpuStateFrame, InstalledBlock, EXIT_NORMAL};
use prisma_translator::Translator;

struct Block {
    pc: u64,
    mode: Mode,
    bytes: Box<[u8]>,
    native: InstalledBlock,
}

// Large early-kernel loops were reinstalling W^X mappings on most visits.
// Keep at most 4096 translations per vCPU, populated only on demand.
const SETS: usize = 1024;
const WAYS: usize = 4;

// Each set keeps its most recently used entry first. Allocate lazily so
// clearing a machine on shutdown drops the storage along with its mappings.
pub(super) struct Slots<T, const N: usize>(Vec<[Option<T>; WAYS]>);

impl<T, const N: usize> Default for Slots<T, N> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T, const N: usize> Slots<T, N> {
    // A system opcode that misses the scalar cache must never evict an entry.
    pub(super) fn find(&mut self, pc: u64, matches: impl Fn(&T) -> bool) -> Option<&T> {
        let set = self.0.get_mut(pc as usize % N)?;
        let index = set
            .iter()
            .position(|slot| slot.as_ref().is_some_and(&matches))?;
        if index != 0 {
            set[..=index].rotate_right(1);
        }
        set[0].as_ref()
    }

    pub(super) fn select(&mut self, pc: u64, matches: impl Fn(&T) -> bool) -> &mut Option<T> {
        if self.0.is_empty() {
            self.0.resize_with(N, || std::array::from_fn(|_| None));
        }
        let set = &mut self.0[pc as usize % N];
        let index = set
            .iter()
            .position(|s| s.as_ref().is_some_and(&matches))
            .unwrap_or_else(|| {
                let victim = set.iter().position(Option::is_none).unwrap_or(WAYS - 1);
                set[victim] = None;
                victim
            });
        set[..=index].rotate_right(1);
        &mut set[0]
    }
}

#[derive(Default)]
pub(super) struct Cache {
    slots: Slots<Block, SETS>,
    pub(super) hits: u64,
    pub(super) changes: u64,
}

impl Cache {
    fn get(
        &mut self,
        translator: &mut Translator,
        pc: u64,
        mode: Mode,
        bytes: &[u8],
    ) -> Result<&Block, Error> {
        let slot = self.slots.select(pc, |b| b.pc == pc && b.mode == mode);
        if let Some(old) = slot.as_ref() {
            if &*old.bytes == bytes {
                self.hits = self.hits.saturating_add(1);
                return slot.as_ref().ok_or(Error::Execution);
            }
            self.changes = self.changes.saturating_add(1);
        }
        // Release the evicted mapping even if translation or installation fails.
        *slot = None;
        if (super::cpu::jit_len(bytes) != Some(bytes.len()) && !super::scalar::jit_safe(bytes, pc))
            || (mode != Mode::Long64 && !matches!(bytes.first(), Some(0xb8..=0xba)))
        {
            return Err(Error::Unsupported);
        }
        let (block, end) = translator
            .translate_dispatch_instruction(pc, bytes)
            .map_err(|_| Error::Unsupported)?;
        if end || block.code.is_empty() || block.guest_bytes != bytes.len() {
            return Err(Error::Unsupported);
        }
        let native = InstalledBlock::install(&block.code).map_err(|_| Error::Execution)?;
        Ok(slot.insert(Block {
            pc,
            mode,
            bytes: bytes.into(),
            native,
        }))
    }

    pub(super) fn run(
        &mut self,
        translator: &mut Translator,
        pc: u64,
        mode: Mode,
        bytes: &[u8],
        frame: &mut CpuStateFrame,
    ) -> Result<(), Error> {
        let block = self.get(translator, pc, mode, bytes)?;
        frame.exit_reason = EXIT_NORMAL;
        // SAFETY: get installs only the closed register-only subset emitted by the
        // Prisma backend. The borrowed owner outlives the call, including on hits.
        unsafe { block.native.run(frame) }.map_err(|_| Error::Execution)?;
        if frame.exit_reason != EXIT_NORMAL {
            return Err(Error::Execution);
        }
        Ok(())
    }

    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn colliding_entries_refresh_and_evict_in_lru_order() {
        let mut slots = Slots::<u64, 1>::default();
        for pc in 0..4 {
            *slots.select(pc, |&key| key == pc) = Some(pc);
        }
        let before = slots.0[0];
        assert_eq!(slots.find(4, |&key| key == 4), None);
        assert_eq!(slots.0[0], before);
        assert_eq!(slots.find(0, |&key| key == 0), Some(&0));
        let miss = slots.select(4, |&key| key == 4);
        assert!(miss.is_none());
        *miss = Some(4);
        assert_eq!(slots.0[0], [Some(4), Some(0), Some(3), Some(2)]);
    }

    #[test]
    fn revisiting_a_large_register_loop_does_not_reinstall_native_pages() {
        let mut c = Cache::default();
        let mut t = Translator::for_dispatch();
        let op = [0x48, 0x31, 0xda];
        for _ in 0..2 {
            for i in 0..1024 {
                c.get(&mut t, 0x2000 + 3 * i, Mode::Long64, &op).unwrap();
            }
        }
        assert_eq!((c.hits, c.changes), (1024, 0));
        c.clear();
        assert!(c.slots.0.is_empty());
        c.get(&mut t, 0x2000, Mode::Long64, &op).unwrap();
        assert_eq!((c.hits, c.changes), (0, 0));
    }

    #[test]
    fn key_checks_mode_pc_and_immediate_and_drops_failed_replacements() {
        let mut c = Cache::default();
        let mut t = Translator::for_dispatch();
        let code = [0xb8, 1, 0, 0, 0];
        for (pc, mode) in [
            (0, Mode::Long64),
            (32, Mode::Long64),
            (32, Mode::Protected32),
            (32, Mode::Protected32),
        ] {
            c.get(&mut t, pc, mode, &code).unwrap();
        }
        assert_eq!((c.hits, c.changes), (1, 0));
        c.get(&mut t, 32, Mode::Protected32, &[0xb8, 2, 0, 0, 0])
            .unwrap();
        assert_eq!((c.hits, c.changes), (1, 1));
        assert!(matches!(
            c.get(&mut t, 32, Mode::Protected32, &[0x48, 0x83, 0xc2, 1]),
            Err(Error::Unsupported)
        ));
        assert!(c.slots.0[32][0].is_none());
        assert_eq!(c.slots.0[32][1].as_ref().unwrap().mode, Mode::Long64);
        for pc in 0..(SETS * WAYS) as u64 {
            c.get(&mut t, pc, Mode::Long64, &code).unwrap();
        }
        assert_eq!(c.slots.0.iter().flatten().flatten().count(), SETS * WAYS);
        c.clear();
        assert!(c.slots.0.is_empty());
        assert_eq!((c.hits, c.changes), (0, 0));
    }
}
