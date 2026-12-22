//! Per-vCPU x87 state. Keep extended values as raw bits, including NaNs.
use super::control::Fault;
use super::events::{canonical, Error, Machine};
use prisma_decoder::{system_fpu_memory64, FpuAccess};
use prisma_ir::SegmentReg;
use prisma_runtime::executor::{CpuStateFrame, XMM_REGISTER_COUNT};

#[derive(Debug, Default)]
pub(super) struct Usage {
    pub(super) init: Option<u64>,
    pub(super) save: Option<(u64, u64, u32)>,
    pub(super) restores: u64,
}
impl Usage {
    pub(super) fn summary(&self) -> String {
        let mut s = String::new();
        if let Some(pc) = self.init {
            s.push_str(&format!("FNINIT {pc:#x}\n"));
        }
        if let Some((pc, addr, mask)) = self.save {
            s.push_str(&format!(
                "FXSAVE {pc:#x} → {addr:#x} · MXCSR_MASK {mask:#x}\n"
            ));
        }
        if self.restores != 0 {
            s.push_str(&format!("FXRSTOR × {}\n", self.restores));
        }
        s
    }
}
const MXCSR_MASK: u32 = 0xffbf;
const OSFXSR: u64 = 1 << 9;
const NE: u64 = 1 << 5;
const TS: u64 = 8;
const EM: u64 = 4;
const MP: u64 = 2;
const INVALID: u16 = 1;
const STACK_FAULT: u16 = 1 << 6;
const SUMMARY_BUSY: u16 = 0x8080;
const C1: u16 = 1 << 9;
const TOP: u16 = 7 << 11;
type Extended = [u8; 10];
pub(super) mod mmx;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct State {
    control: u16,
    status: u16,
    // Two bits per physical register, irrespective of TOP.
    tags: u16,
    registers: [Extended; 8],
    opcode: u16,
    ip: u64,
    data: u64,
    pub(super) mxcsr: u32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            control: 0x37f,
            status: 0,
            tags: 0xffff,
            registers: [[0; 10]; 8],
            opcode: 0,
            ip: 0,
            data: 0,
            mxcsr: 0x1f80,
        }
    }
}

fn tag(value: &Extended) -> u16 {
    let exponent = u16::from_le_bytes([value[8], value[9]]) & 0x7fff;
    match exponent {
        0 if value[..8] == [0; 8] => 1,
        0 | 0x7fff => 2,
        _ if value[7] & 0x80 == 0 => 2,
        _ => 0,
    }
}

impl State {
    fn slot(&self, i: usize) -> usize {
        (usize::from(self.status >> 11) + i) & 7
    }
    fn occupied(&self, slot: usize) -> bool {
        (self.tags >> (slot * 2)) & 3 != 3
    }
    fn set(&mut self, slot: usize, value: Extended) {
        self.registers[slot] = value;
        self.tags = (self.tags & !(3 << (2 * slot))) | (tag(&value) << (2 * slot));
    }
    fn pending(&self) -> bool {
        self.status & !self.control & 0x3f != 0
    }
    fn check_pending(&self, cr0: u64) -> Result<(), Error> {
        if !self.pending() {
            return Ok(());
        }
        // Legacy FERR#/IRQ13 delivery is not wired to the PIC.
        Err(if cr0 & NE != 0 {
            Error::FloatingPoint
        } else {
            Error::Unsupported
        })
    }
    fn summarize(&mut self) {
        self.status &= !SUMMARY_BUSY;
        if self.pending() {
            self.status |= SUMMARY_BUSY;
        }
    }
    fn push_constant(&mut self, pc: u64, op: u8) {
        let slot = self.slot(7);
        self.ip = pc;
        self.opcode = 0x100 | u16::from(op);
        self.status &= !C1;
        let mut value = [0; 10];
        if self.occupied(slot) {
            self.status |= INVALID | STACK_FAULT | C1;
            self.summarize();
            if self.pending() {
                return;
            }
            value[7..].copy_from_slice(&[0xc0, 0xff, 0xff]);
        } else if op == 0xe8 {
            value[7..].copy_from_slice(&[0x80, 0xff, 0x3f]);
        }
        self.status = (self.status & !TOP) | ((slot as u16) << 11);
        self.set(slot, value);
    }
    fn save(&self, frame: &CpuStateFrame, wide: bool, fx: bool) -> [u8; 464] {
        let mut buf = [0; 464];
        buf[..2].copy_from_slice(&self.control.to_le_bytes());
        buf[2..4].copy_from_slice(&self.status.to_le_bytes());
        buf[6..8].copy_from_slice(&self.opcode.to_le_bytes());
        let width = if wide { 8 } else { 4 };
        for (pos, value) in [(8, self.ip), (16, self.data)] {
            buf[pos..pos + width].copy_from_slice(&value.to_le_bytes()[..width]);
        }
        // FTW is physical. The data area is in logical ST(i) order.
        for i in 0..8 {
            buf[4] |= u8::from(self.occupied(i)) << i;
            let offset = 32 + 16 * i;
            buf[offset..offset + 10].copy_from_slice(&self.registers[self.slot(i)]);
        }
        if fx {
            buf[24..28].copy_from_slice(&self.mxcsr.to_le_bytes());
            buf[28..32].copy_from_slice(&MXCSR_MASK.to_le_bytes());
            for i in 0..XMM_REGISTER_COUNT {
                let start = 160 + 16 * i;
                buf[start..start + 16].copy_from_slice(&frame.xmm(i).unwrap());
            }
        }
        buf
    }
    fn restore(
        &mut self,
        frame: &mut CpuStateFrame,
        buf: &[u8; 512],
        wide: bool,
        fx: bool,
    ) -> Result<(), Error> {
        let word = |i: usize| u16::from_le_bytes([buf[i], buf[i + 1]]);
        let pointer = |i: usize| {
            let raw = u64::from_le_bytes(buf[i..i + 8].try_into().unwrap());
            if wide {
                raw
            } else {
                raw & 0xffff_ffff
            }
        };
        // All faulting checks precede the first architectural write.
        if fx {
            let mxcsr = u32::from_le_bytes(buf[24..28].try_into().unwrap());
            if mxcsr & !MXCSR_MASK != 0 {
                return Err(Error::Control(Fault::Protection));
            }
            self.mxcsr = mxcsr;
            for i in 0..XMM_REGISTER_COUNT {
                let start = 160 + 16 * i;
                assert!(frame.set_xmm(i, buf[start..start + 16].try_into().unwrap()));
            }
        }
        self.control = word(0);
        self.status = word(2);
        self.opcode = word(6) & 0x7ff;
        self.ip = pointer(8);
        self.data = pointer(16);
        self.tags = 0xffff;
        for i in 0..8 {
            let slot = self.slot(i);
            let start = 32 + 16 * i;
            let value = buf[start..start + 10].try_into().unwrap();
            if buf[4] & (1 << slot) != 0 {
                self.set(slot, value);
            } else {
                self.registers[slot] = value;
            }
        }
        self.summarize();
        Ok(())
    }
}

pub(super) fn execute(m: &mut Machine, code: &[u8]) -> Result<u64, Error> {
    let cr0 = m.control.paging.read(0);
    let wait = code.first() == Some(&0x9b);
    let mxcsr =
        matches!(super::scalar::operands(code),[15,0xae,mr @ 0..=0xbf,..] if mr & 0x30==0x10);
    if mxcsr {
        super::simd::check(m)?;
    }
    let unavailable = if wait {
        cr0 & (MP | TS) == MP | TS
    } else {
        cr0 & (EM | TS) != 0
    };
    if unavailable {
        return Err(Error::DeviceUnavailable);
    }
    if matches!(code, [0x9b, ..] | [0xd9, 0xe8 | 0xee, ..]) {
        m.fpu.check_pending(cr0)?;
    }
    match code {
        [0x9b, ..] => return Ok(1),
        [0xdb, 0xe3, ..] => {
            m.fpu_usage.init.get_or_insert(m.rip);
            m.fpu = State {
                registers: m.fpu.registers,
                mxcsr: m.fpu.mxcsr,
                ..State::default()
            };
        }
        [0xdb, 0xe2, ..] => m.fpu.status &= !(0x7f | SUMMARY_BUSY),
        [0xdf, 0xe0, ..] => m.frame.gpr[0] = (m.frame.gpr[0] & !0xffff) | u64::from(m.fpu.status),
        [0xd9, op @ (0xe8 | 0xee), ..] => m.fpu.push_constant(m.rip, *op),
        _ => {
            let a =
                system_fpu_memory64(code, m.rip, &m.frame.gpr).map_err(|_| Error::Unsupported)?;
            if a.access == FpuAccess::LoadControl {
                m.fpu.check_pending(cr0)?;
            }
            let base = match a.segment {
                None => 0,
                Some(SegmentReg::Fs) => m.frame.fs_base,
                Some(SegmentReg::Gs) => m.frame.gs_base,
                _ => return Err(Error::Unsupported),
            };
            let addr = base.wrapping_add(a.offset);
            let state = matches!(a.access, FpuAccess::Save | FpuAccess::Restore);
            let last = addr
                .checked_add(if state {
                    511
                } else if mxcsr {
                    3
                } else {
                    1
                })
                .ok_or(Error::Control(Fault::Protection))?;
            if (state && addr & 15 != 0) || canonical(addr).is_err() || canonical(last).is_err() {
                return Err(Error::Control(Fault::Protection));
            }
            let cpl = m.control.cpl;
            let fx = m.control.paging.read(4) & OSFXSR != 0;
            match a.access {
                FpuAccess::LoadMxcsr => {
                    let value = u32::from_le_bytes(m.load(addr, cpl)?);
                    if value & !MXCSR_MASK != 0 {
                        return Err(Error::Control(Fault::Protection));
                    }
                    m.fpu.mxcsr = value;
                }
                FpuAccess::StoreMxcsr => m.store(addr, &m.fpu.mxcsr.to_le_bytes(), cpl)?,
                FpuAccess::LoadControl => {
                    m.fpu.control = u16::from_le_bytes(m.load(addr, cpl)?);
                    m.fpu.summarize();
                }
                FpuAccess::StoreStatus => m.store(addr, &m.fpu.status.to_le_bytes(), cpl)?,
                FpuAccess::StoreControl => m.store(addr, &m.fpu.control.to_le_bytes(), cpl)?,
                FpuAccess::Save => {
                    let buf = m.fpu.save(&m.frame, a.wide, fx);
                    m.store_fx(addr, &buf)?;
                    m.fpu_usage
                        .save
                        .get_or_insert((m.rip, addr, if fx { MXCSR_MASK } else { 0 }));
                }
                FpuAccess::Restore => {
                    let buf = m.load(addr, cpl)?;
                    m.fpu.restore(&mut m.frame, &buf, a.wide, fx)?;
                    m.fpu_usage.restores += 1;
                }
            }
            return Ok(a.bytes_consumed as u64);
        }
    }
    Ok(2)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restore_rebuilds_tags_for_special_zero_normal_and_empty_physical_slots() {
        let mut state = State::default();
        let mut frame = CpuStateFrame::default();
        let mut area = [0u8; 512];
        area[..2].copy_from_slice(&0x37fu16.to_le_bytes());
        area[2..4].copy_from_slice(&(6u16 << 11).to_le_bytes());
        area[4] = 0xc3;
        area[32] = 1; // denormal at R6
        area[48 + 9] = 0x80; // negative zero at R7
        area[64 + 7..64 + 10].copy_from_slice(&[0x80, 0xff, 0x3f]); // one at R0
        area[80 + 7..80 + 10].copy_from_slice(&[0xc0, 0xff, 0x7f]); // quiet NaN at R1
        area[96..106].fill(0x5a); // ignored by FTW, storage still preserved
        state.restore(&mut frame, &area, true, true).unwrap();
        assert_eq!(state.tags, 0x6ff8);
        let saved = state.save(&frame, true, true);
        assert_eq!(saved[4], 0xc3);
        assert_eq!(saved[32..112], area[32..112]);
    }
}
