//! Guest-only long-mode MSRs and fast system calls. No host syscall dispatch.
use super::events::{canonical, Error, Machine};
use prisma_runtime::executor::gpr::{R11, RAX, RCX, RDX};

const EFER: u32 = 0xc000_0080;
const STAR: u32 = 0xc000_0081;
const LSTAR: u32 = 0xc000_0082;
const CSTAR: u32 = 0xc000_0083;
const FMASK: u32 = 0xc000_0084;
const FS_BASE: u32 = 0xc000_0100;
const GS_BASE: u32 = 0xc000_0101;
const KERNEL_GS_BASE: u32 = 0xc000_0102;
const LME: u64 = 1 << 8;
const LMA: u64 = 1 << 10;
const LONG_MODE: u64 = LME | LMA;
const RF: u64 = 1 << 16;

#[derive(Default)]
pub(super) struct Registers {
    sce: bool,
    star: u64,
    lstar: u64,
    cstar: u64,
    fmask: u64,
    kernel_gs: u64,
}

impl Machine {
    fn msr(&mut self, write: bool) -> Result<(), Error> {
        self.privileged()?;
        let frame = &mut self.frame;
        let index = frame.gpr[RCX] as u32;
        let value = (frame.gpr[RDX] << 32) | u64::from(frame.gpr[RAX] as u32);
        let msrs = &mut self.msrs;
        let result = if self.baseline && index == 0x8b {
            // IA32_BIOS_SIGN_ID. The virtual processor has no loaded microcode
            // patch, so the revision stays zero across CPUID. Only allow clearing.
            if write && value != 0 {
                return Err(Error::Privilege);
            }
            0
        } else if index == EFER {
            const NXE: u64 = 1 << 11;
            if write {
                if value & !(LONG_MODE | 1 | NXE) != 0 {
                    return Err(Error::Unsupported);
                }
                self.control
                    .paging
                    .request_long_mode(value & LME != 0)
                    .map_err(Error::Control)?;
                msrs.sce = value & 1 != 0;
                self.control.paging.set_nxe(value & NXE != 0);
            }
            let active = self.control.paging.mode != super::mmu::Mode::Protected32;
            (u64::from(self.control.paging.lme()) << 8)
                | (u64::from(active) << 10)
                | u64::from(msrs.sce)
                | (u64::from(self.control.paging.nxe()) << 11)
        } else {
            let slot = match index {
                STAR => &mut msrs.star,
                LSTAR => &mut msrs.lstar,
                CSTAR => &mut msrs.cstar,
                FMASK => &mut msrs.fmask,
                FS_BASE => &mut frame.fs_base,
                GS_BASE => &mut frame.gs_base,
                KERNEL_GS_BASE => &mut msrs.kernel_gs,
                _ => return Err(Error::Privilege),
            };
            if write {
                if matches!(index, LSTAR | CSTAR | FS_BASE | GS_BASE | KERNEL_GS_BASE) {
                    canonical(value)
                        .map_err(|_| Error::Control(super::control::Fault::Protection))?;
                }
                *slot = value;
            }
            *slot
        };
        if !write {
            frame.gpr[RAX] = u64::from(result as u32);
            frame.gpr[RDX] = result >> 32;
        }
        Ok(())
    }

    pub(super) fn fast(&mut self, code: &[u8]) -> Result<(), Error> {
        if self.control.halted {
            return Err(Error::Control(super::control::Fault::Halted));
        }
        match code {
            [0x0f, op @ (0x30 | 0x32), ..] => {
                self.msr(*op == 0x30)?;
                self.rip = self.rip.wrapping_add(2);
            }
            [0x0f, 1, 0xf8, ..] => {
                self.privileged()?;
                std::mem::swap(&mut self.frame.gs_base, &mut self.msrs.kernel_gs);
                self.rip = self.rip.wrapping_add(3);
            }
            [0x0f, 5, ..] if self.msrs.sce => {
                let target = canonical(self.msrs.lstar)?;
                self.frame.gpr[RCX] = self.rip.wrapping_add(2);
                self.frame.gpr[R11] = self.frame.rflags & !RF;
                self.frame.rflags = (self.frame.gpr[R11] & !self.msrs.fmask) | 2;
                self.cs = ((self.msrs.star >> 32) as u16) & !3;
                self.ss = self.cs.wrapping_add(8);
                self.control.cpl = 0;
                self.rip = target;
            }
            [0x48, 0x0f, 7, ..] if self.msrs.sce => {
                self.privileged()?;
                let target = canonical(self.frame.gpr[RCX])?;
                let base = (self.msrs.star >> 48) as u16;
                self.cs = base.wrapping_add(16) | 3;
                self.ss = base.wrapping_add(8) | 3;
                self.control.cpl = 3;
                self.frame.rflags = (self.frame.gpr[R11] & 0x3c_7fd7) | 2;
                self.rip = target;
            }
            _ => return Err(Error::Unsupported),
        }
        self.frame.rflags &= !RF;
        self.frame.cf = self.frame.rflags & 1;
        self.control.after_ordinary();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prisma_runtime::executor::gpr::RSP;
    fn write(m: &mut Machine, reg: u32, value: u64) -> Result<(), Error> {
        m.frame.gpr[RCX] = u64::from(reg);
        m.frame.gpr[RAX] = value & 0xffff_ffff;
        m.frame.gpr[RDX] = value >> 32;
        m.fast(&[15, 48])
    }

    #[test]
    fn register_io_is_per_cpu_and_uses_dword_halves() {
        let mut m = Machine::default();
        for index in [STAR, LSTAR, CSTAR, FMASK, FS_BASE, GS_BASE, KERNEL_GS_BASE] {
            write(&mut m, index, 0xffff_8000_0123_4567).unwrap();
            m.frame.gpr[RAX] = u64::MAX;
            m.frame.gpr[RDX] = u64::MAX;
            m.fast(&[15, 50]).unwrap();
            assert_eq!(
                (m.frame.gpr[RDX], m.frame.gpr[RAX]),
                (0xffff_8000, 0x0123_4567)
            );
        }
        assert_eq!(Machine::default().msrs.lstar, 0);
        assert_eq!(
            write(&mut m, LSTAR, 1 << 48),
            Err(Error::Control(crate::control::Fault::Protection))
        );
        assert_eq!(m.msrs.lstar, 0xffff_8000_0123_4567);
        assert_eq!(
            write(&mut m, EFER, 0),
            Err(Error::Control(crate::control::Fault::Protection))
        );
        assert_eq!(write(&mut m, 0, 42), Err(Error::Privilege));
    }

    #[test]
    fn compat_target_is_private_and_does_not_redirect_long_mode_syscall() {
        let mut m = Machine::default();
        let target = 0xffff_ffff_8100_2170;
        write(&mut m, EFER, LONG_MODE | 1).unwrap();
        write(&mut m, LSTAR, 0x2400).unwrap();
        write(&mut m, CSTAR, target).unwrap();
        let pc = m.rip;
        assert_eq!(
            write(&mut m, CSTAR, 1 << 47),
            Err(Error::Control(crate::control::Fault::Protection))
        );
        assert_eq!((m.rip, m.msrs.cstar), (pc, target));
        m.control.cpl = 3;
        assert_eq!(write(&mut m, CSTAR, 0), Err(Error::Privilege));
        assert_eq!(m.fast(&[15, 50]), Err(Error::Privilege));
        assert_eq!((m.rip, m.msrs.cstar), (pc, target));
        m.fast(&[15, 5]).unwrap();
        assert_eq!((m.rip, m.frame.gpr[RCX]), (0x2400, pc + 2));
        assert_eq!(Machine::default().msrs.cstar, 0);
    }

    #[test]
    fn disabled_and_forbidden_opcodes_leave_rip_intact() {
        let mut m = Machine::default();
        assert_eq!(m.fast(&[15, 5]), Err(Error::Unsupported));
        write(&mut m, EFER, LONG_MODE | 1).unwrap();
        m.control.cpl = 3;
        let rip = m.rip;
        for code in [&[0x48, 15, 7][..], &[15, 48], &[15, 50], &[15, 1, 248]] {
            assert_eq!(m.fast(code), Err(Error::Privilege));
            assert_eq!((m.rip, m.control.cpl), (rip, 3));
        }
    }

    #[test]
    fn return_validates_target_before_changing_privilege() {
        let mut m = Machine::default();
        write(&mut m, EFER, LONG_MODE | 1).unwrap();
        write(&mut m, STAR, 0x0010_0008_0000_0000).unwrap();
        write(&mut m, LSTAR, 0x2000).unwrap();
        write(&mut m, FMASK, 0x201).unwrap();
        m.control.cpl = 3;
        m.rip = 0x1800;
        m.frame.gpr[RSP] = 0x7017;
        m.frame.rflags = 0x203;
        m.frame.cf = 1;
        m.fast(&[15, 5]).unwrap();
        assert_eq!(
            (m.cs, m.ss, m.rip, m.frame.cf, m.frame.rflags),
            (8, 16, 0x2000, 0, 2)
        );
        assert_eq!((m.frame.gpr[RCX], m.frame.gpr[R11]), (0x1802, 0x203));
        m.frame.gpr[RCX] = 1 << 47;
        assert_eq!(m.fast(&[0x48, 15, 7]), Err(Error::Address));
        assert_eq!((m.cs, m.ss, m.control.cpl, m.rip), (8, 16, 0, 0x2000));
        m.frame.gpr[RCX] = 0x1802;
        m.fast(&[0x48, 15, 7]).unwrap();
        assert_eq!((m.cs, m.ss, m.control.cpl, m.rip), (35, 27, 3, 0x1802));
        assert_eq!(
            (m.frame.rflags, m.frame.cf, m.frame.gpr[RSP]),
            (0x203, 1, 0x7017)
        );
    }
}
