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

const SLOTS: usize = 32;

#[derive(Default)]
pub(super) struct Cache {
    slots: [Option<Block>; SLOTS],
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
        let slot = &mut self.slots[pc as usize % SLOTS];
        if let Some(old) = slot.as_ref() {
            if old.pc == pc && old.mode == mode {
                if &*old.bytes == bytes {
                    self.hits = self.hits.saturating_add(1);
                    return slot.as_ref().ok_or(Error::Execution);
                }
                self.changes = self.changes.saturating_add(1);
            }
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
        assert!(c.slots[0].is_none());
        for pc in 0..64 {
            c.get(&mut t, pc, Mode::Long64, &code).unwrap();
        }
        assert_eq!(c.slots.iter().flatten().count(), SLOTS);
        c.clear();
        assert_eq!(c.slots.iter().flatten().count(), 0);
        assert_eq!((c.hits, c.changes), (0, 0));
    }
}
