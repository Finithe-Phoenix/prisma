//! Register controls and interrupt shadow for the long-mode subset.
use prisma_runtime::executor::CpuStateFrame;

const IF: u64 = 1 << 9;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(super) enum Fault {
    Protection,
    Unsupported,
    Halted,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(super) enum Instruction {
    Read(u8, usize),
    Write(u8, usize),
    ReadDebug(u8, usize),
    WriteDebug(u8, usize),
    Hlt,
    Cli,
    Sti,
    WriteCr2(usize),
    ReadCr2(usize),
}

fn decode(bytes: &[u8]) -> Result<(Instruction, usize), Fault> {
    use Instruction::{Cli, Hlt, ReadCr2, Sti, WriteCr2};
    let (rex, body) = match bytes {
        [prefix @ 0x40..=0x4f, rest @ ..] => (*prefix, rest),
        _ => (0, bytes),
    };
    let (op, width) = match body {
        [0xf4, ..] => (Hlt, 1),
        [0xfa, ..] => (Cli, 1),
        [0xfb, ..] => (Sti, 1),
        [15, dir @ (0x21 | 0x23), mr @ 0xc0..=0xff, ..] if rex & 4 == 0 => {
            let dr = (mr >> 3) & 7;
            // CR4.DE is not available in the current profile.
            let dr = match dr {
                4 | 5 => dr + 2,
                _ => dr,
            };
            let reg = usize::from((mr & 7) | ((rex & 1) << 3));
            let op = if *dir == 0x23 {
                Instruction::WriteDebug(dr, reg)
            } else {
                Instruction::ReadDebug(dr, reg)
            };
            (op, 3)
        }
        // Only canonical ModRM register forms. REX.R selects a different CR.
        [0x0f, dir @ (0x20 | 0x22), mr @ 0xd0..=0xd7, ..] if rex & 4 == 0 => {
            let reg = usize::from((mr & 7) | ((rex & 1) << 3));
            (
                if *dir == 0x22 {
                    WriteCr2(reg)
                } else {
                    ReadCr2(reg)
                },
                3,
            )
        }
        [0x0f, dir @ (0x20 | 0x22), mr @ 0xc0..=0xe7, ..] if rex & 4 == 0 => {
            let cr = (mr >> 3) & 7;
            if !matches!(cr, 0 | 3 | 4) {
                return Err(Fault::Unsupported);
            }
            let reg = usize::from((mr & 7) | ((rex & 1) << 3));
            (
                if *dir == 0x22 {
                    Instruction::Write(cr, reg)
                } else {
                    Instruction::Read(cr, reg)
                },
                3,
            )
        }
        _ => return Err(Fault::Unsupported),
    };
    Ok((op, width + usize::from(rex != 0)))
}

// Private to this vCPU. Never use the host debugger or host debug registers.
struct DebugRegisters([u64; 8]);

impl Default for DebugRegisters {
    fn default() -> Self {
        Self([0, 0, 0, 0, 0, 0, 0xffff_0ff0, 0x400])
    }
}

impl DebugRegisters {
    fn write(&mut self, index: u8, value: u64) -> Result<(), Fault> {
        let next = match index {
            0..=3 => value,
            6 | 7 if value >> 32 != 0 => return Err(Fault::Protection),
            6 => (value & 0xe00f) | 0xffff_0ff0,
            // Active breakpoints and general detect require #DB delivery.
            7 if value & 0x20ff != 0 => return Err(Fault::Unsupported),
            7 => (value & 0xffff_0300) | 0x400,
            _ => return Err(Fault::Unsupported),
        };
        self.0[usize::from(index)] = next;
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Control {
    pub(super) cpl: u8,
    pub(super) cr2: u64,
    pub(super) halted: bool,
    pub(super) paging: super::mmu::Paging,
    debug: DebugRegisters,
    shadow: bool,
}

impl Control {
    pub(super) fn with_cpl(cpl: u8) -> Self {
        Self {
            cpl,
            ..Self::default()
        }
    }
    pub(super) fn after_segment(&mut self, ss: bool) {
        self.shadow = ss;
    }
    pub(super) fn after_ordinary(&mut self) {
        self.shadow = false;
    }

    pub(super) fn accepts_maskable(&self, frame: &CpuStateFrame) -> bool {
        frame.rflags & IF != 0 && !self.shadow
    }

    pub(super) fn step(
        &mut self,
        frame: &mut CpuStateFrame,
        bytes: &[u8],
    ) -> Result<(Instruction, usize), Fault> {
        if self.halted {
            return Err(Fault::Halted);
        }
        let (op, len) = decode(bytes)?;
        let iopl = ((frame.rflags >> 12) & 3) as u8;
        let allowed = match op {
            Instruction::Cli | Instruction::Sti => self.cpl <= iopl,
            _ => self.cpl == 0,
        };
        if !allowed {
            return Err(Fault::Protection);
        }
        if let Instruction::Write(index, reg) = op {
            self.paging.write(index, frame.gpr[reg])?;
        }
        if let Instruction::WriteDebug(index, reg) = op {
            self.debug.write(index, frame.gpr[reg])?;
        }
        // STI only inhibits recognition through the following instruction
        // if it actually changed IF from zero to one.
        self.shadow = matches!(op, Instruction::Sti) && frame.rflags & IF == 0;
        match op {
            Instruction::Write(..) | Instruction::WriteDebug(..) => {}
            Instruction::ReadDebug(index, reg) => frame.gpr[reg] = self.debug.0[usize::from(index)],
            Instruction::Read(index, reg) => frame.gpr[reg] = self.paging.read(index),
            Instruction::Hlt => self.halted = true,
            Instruction::Cli => frame.rflags &= !IF,
            Instruction::Sti => frame.rflags |= IF,
            Instruction::ReadCr2(reg) => frame.gpr[reg] = self.cr2,
            Instruction::WriteCr2(reg) => self.cr2 = frame.gpr[reg],
        }
        Ok((op, len))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_long_mode_register_roundtrips() {
        for reg in 0..16 {
            let mut cpu = Control::default();
            let mut frame = CpuStateFrame::default();
            let value = 0x8102_0304_0506_0708 + reg as u64;
            frame.gpr[reg] = value;
            let rex = 0x48 + (reg >> 3) as u8;
            let mr = 0xd0 | (reg & 7) as u8;
            assert_eq!(
                cpu.step(&mut frame, &[rex, 15, 34, mr]),
                Ok((Instruction::WriteCr2(reg), 4))
            );
            frame.gpr[reg] = 0;
            cpu.step(&mut frame, &[rex, 15, 32, mr]).unwrap();
            assert_eq!(frame.gpr[reg], value);
        }
        for bytes in [
            &[0x44, 15, 34, 208][..],
            &[15, 32, 0],
            &[0xf0, 0xf4],
            &[0x40],
        ] {
            assert_eq!(decode(bytes), Err(Fault::Unsupported));
        }
    }

    #[test]
    fn sti_shadow_and_halt() {
        let mut cpu = Control::default();
        let mut frame = CpuStateFrame::default();
        cpu.step(&mut frame, &[0xfb]).unwrap();
        assert!(!cpu.accepts_maskable(&frame));
        cpu.after_ordinary();
        assert!(cpu.accepts_maskable(&frame));
        cpu.step(&mut frame, &[0xfa]).unwrap();
        assert!(!cpu.accepts_maskable(&frame));
        cpu.step(&mut frame, &[0xfb]).unwrap();
        cpu.step(&mut frame, &[0xf4]).unwrap();
        assert!(cpu.halted && cpu.accepts_maskable(&frame));
        assert_eq!(cpu.step(&mut frame, &[0xfa]), Err(Fault::Halted));
    }

    #[test]
    fn iopl_does_not_grant_control_register_access() {
        let mut cpu = Control {
            cpl: 3,
            ..Control::default()
        };
        let mut frame = CpuStateFrame::default();
        assert_eq!(cpu.step(&mut frame, &[0xfb]), Err(Fault::Protection));
        assert_eq!(frame.rflags, 2);
        frame.rflags |= 3 << 12;
        cpu.step(&mut frame, &[0xfb]).unwrap();
        assert_eq!(
            cpu.step(&mut frame, &[0x0f, 34, 208]),
            Err(Fault::Protection)
        );
        assert!(!cpu.accepts_maskable(&frame));
        cpu.step(&mut frame, &[0xfb]).unwrap();
        assert!(cpu.accepts_maskable(&frame));
    }
}
