use crate::prefixes::PrefixSet;
use prisma_ir::*;

/// Parsed ModR/M byte: addressing mode, opcode-extension, and r/m operand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModRm {
    pub mod_: u8,
    pub reg: u8,
    pub rm: u8,
}

/// Parsed SIB byte: scale, index, and base.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sib {
    pub scale: u8,
    pub index: u8,
    pub base: u8,
}

/// Describes the effective address from ModR/M + SIB + displacement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddrMode {
    /// Direct register (mod=3)
    #[allow(dead_code)]
    Register(Gpr),
    /// [base + disp]
    BaseDisp { base: Gpr, disp: i64 },
    /// [base + index*scale + disp]
    Indexed {
        base: Option<Gpr>,
        index: Gpr,
        scale: u8,
        disp: i64,
    },
    /// [rip + disp32]
    RipRelative { disp: i64 },
    /// [disp] with no base and no index — a SIB with base field 0b101 (mod=0)
    /// and the no-index encoding. An absolute address.
    Absolute { disp: i64 },
}

/// Parse a ModR/M byte from the instruction stream.
pub fn parse_modrm(bytes: &[u8], offset: usize) -> Result<(ModRm, usize), super::DecodeError> {
    let b = *bytes.get(offset).ok_or(super::DecodeError::Truncated)?;
    Ok((
        ModRm {
            mod_: (b >> 6) & 0x3,
            reg: (b >> 3) & 0x7,
            rm: b & 0x7,
        },
        offset + 1,
    ))
}

/// Parse a SIB byte from the instruction stream.
pub fn parse_sib(bytes: &[u8], offset: usize) -> Result<(Sib, usize), super::DecodeError> {
    let b = *bytes.get(offset).ok_or(super::DecodeError::Truncated)?;
    Ok((
        Sib {
            scale: 1u8.wrapping_shl(((b >> 6) & 0x3) as u32),
            index: (b >> 3) & 0x7,
            base: b & 0x7,
        },
        offset + 1,
    ))
}

/// Decode the effective address from ModR/M + optional SIB + displacement.
///
/// Returns `None` for register-direct mode (mod=3).
pub fn decode_addr(
    modrm: &ModRm,
    sib: Option<&Sib>,
    rex: &PrefixSet,
    bytes: &[u8],
    offset: usize,
) -> Result<(AddrMode, usize), super::DecodeError> {
    if modrm.mod_ == 3 {
        return Err(super::DecodeError::InvalidModRm(offset));
    }
    let addr_size = if rex.addr_override { 32 } else { 64 };

    match (modrm.mod_, modrm.rm) {
        // [SIB]
        (0, 4) => {
            let sib = sib.ok_or(super::DecodeError::InvalidSib(offset))?;
            if sib.base == 5 {
                let disp = read_disp32(bytes, offset)?;
                Ok(decode_sib_addr(sib, rex, None, disp, offset + 4))
            } else {
                let base = Some(gpr_from_sib_base(sib.base, rex));
                Ok(decode_sib_addr(sib, rex, base, 0, offset))
            }
        }
        // [rip+disp32]
        (0, 5) => {
            let disp = read_disp32(bytes, offset)?;
            Ok((AddrMode::RipRelative { disp }, offset + 4))
        }
        // [reg]
        (0, rm) => {
            let reg = gpr_from_rm(rm, rex, addr_size);
            Ok((AddrMode::BaseDisp { base: reg, disp: 0 }, offset))
        }
        // [SIB+disp8]
        (1, 4) => {
            let disp = read_disp8(bytes, offset)? as i64;
            let sib = sib.ok_or(super::DecodeError::InvalidSib(offset))?;
            let base = Some(gpr_from_sib_base(sib.base, rex));
            Ok(decode_sib_addr(sib, rex, base, disp, offset + 1))
        }
        // [reg+disp8]
        (1, rm) => {
            let disp = read_disp8(bytes, offset)? as i64;
            let reg = gpr_from_rm(rm, rex, addr_size);
            Ok((AddrMode::BaseDisp { base: reg, disp }, offset + 1))
        }
        // [SIB+disp32]
        (2, 4) => {
            let disp = read_disp32(bytes, offset)?;
            let sib = sib.ok_or(super::DecodeError::InvalidSib(offset))?;
            let base = Some(gpr_from_sib_base(sib.base, rex));
            Ok(decode_sib_addr(sib, rex, base, disp, offset + 4))
        }
        // [reg+disp32]
        (2, rm) => {
            let disp = read_disp32(bytes, offset)?;
            let reg = gpr_from_rm(rm, rex, addr_size);
            Ok((AddrMode::BaseDisp { base: reg, disp }, offset + 4))
        }
        _ => Err(super::DecodeError::InvalidModRm(offset)),
    }
}

fn decode_sib_addr(
    sib: &Sib,
    prefixes: &PrefixSet,
    base: Option<Gpr>,
    disp: i64,
    next_offset: usize,
) -> (AddrMode, usize) {
    // x86: a SIB index field of 0b100 means *no index register* — unless REX.X
    // is set, which makes it r12. Without this, `[rsp+disp]` (and any no-index
    // SIB) wrongly decodes the base as the index too, yielding base+base+disp.
    let has_index = sib.index != 4 || prefixes.rex.x;
    let mode = if has_index {
        AddrMode::Indexed {
            base,
            index: gpr_from_sib_index(sib.index, prefixes),
            scale: sib.scale,
            disp,
        }
    } else {
        base.map_or(AddrMode::Absolute { disp }, |base| AddrMode::BaseDisp {
            base,
            disp,
        })
    };
    (mode, next_offset)
}

fn read_disp8(bytes: &[u8], offset: usize) -> Result<i8, super::DecodeError> {
    let b = *bytes.get(offset).ok_or(super::DecodeError::Truncated)?;
    Ok(b as i8)
}

fn read_disp32(bytes: &[u8], offset: usize) -> Result<i64, super::DecodeError> {
    let slice = bytes
        .get(offset..offset + 4)
        .ok_or(super::DecodeError::Truncated)?;
    Ok(i64::from(i32::from_le_bytes([
        slice[0], slice[1], slice[2], slice[3],
    ])))
}

/// Map a raw 3-bit register field to a GPR.
fn gpr_from_index(reg: u8) -> Gpr {
    match reg & 0xF {
        0 => Gpr::Rax,
        1 => Gpr::Rcx,
        2 => Gpr::Rdx,
        3 => Gpr::Rbx,
        4 => Gpr::Rsp,
        5 => Gpr::Rbp,
        6 => Gpr::Rsi,
        7 => Gpr::Rdi,
        8 => Gpr::R8,
        9 => Gpr::R9,
        10 => Gpr::R10,
        11 => Gpr::R11,
        12 => Gpr::R12,
        13 => Gpr::R13,
        14 => Gpr::R14,
        15 => Gpr::R15,
        _ => unreachable!(),
    }
}

fn gpr_from_raw(reg: u8) -> Gpr {
    gpr_from_index(reg & 0x7)
}

fn gpr_from_rm(rm: u8, prefixes: &PrefixSet, _addr_size: u32) -> Gpr {
    let rex_ext = if prefixes.rex.b { 8 } else { 0 };
    gpr_from_index((rm & 0x7) | rex_ext)
}

fn gpr_from_sib_base(base: u8, prefixes: &PrefixSet) -> Gpr {
    let rex_ext = if prefixes.rex.b { 8 } else { 0 };
    gpr_from_index((base & 0x7) | rex_ext)
}

fn gpr_from_sib_index(index: u8, prefixes: &PrefixSet) -> Gpr {
    let rex_ext = if prefixes.rex.x { 8 } else { 0 };
    gpr_from_index((index & 0x7) | rex_ext)
}

/// Memory forms of the descriptor-table and TLB operations used in long mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemMemory {
    Sgdt,
    Sidt,
    Lgdt,
    Lidt,
    Invlpg,
    Verr,
    Verw,
}

/// Decode an optional REX and a 0F 00 or 0F 01 memory operand, without reading it.
pub fn system_memory64(
    bytes: &[u8],
    pc: u64,
    registers: &[u64; 16],
) -> Result<(SystemMemory, u64, usize), super::DecodeError> {
    use super::DecodeError;
    let (p, start) = crate::prefixes::parse_prefixes(bytes, 0);
    if start != usize::from(matches!(bytes.first(), Some(0x40..=0x4f))) {
        return Err(DecodeError::UnsupportedOpcode(1));
    }
    let opbytes = bytes.get(start..start + 2).ok_or(DecodeError::Truncated)?;
    if !matches!(opbytes, [15, 0 | 1]) {
        return Err(DecodeError::UnsupportedOpcode(opbytes[1]));
    }
    let (mr, offset) = parse_modrm(bytes, start + 2)?;
    let op = match (opbytes[1], mr.reg) {
        (0, 4) => SystemMemory::Verr,
        (0, 5) => SystemMemory::Verw,
        (1, 0) => SystemMemory::Sgdt,
        (1, 1) => SystemMemory::Sidt,
        (1, 2) => SystemMemory::Lgdt,
        (1, 3) => SystemMemory::Lidt,
        (1, 7) => SystemMemory::Invlpg,
        _ => return Err(DecodeError::UnsupportedOpcode(opbytes[1])),
    };
    let (addr, len) = system_address64(bytes, pc, registers, &p, mr, offset)?;
    Ok((op, addr, len))
}

/// Destination of MOV from a segment selector. Memory is always a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectorDestination {
    Register { reg: Gpr, preserve_high: bool },
    Memory(u64),
}

/// Decode 8C /r for the long-mode system CPU without touching guest memory.
pub fn segment_store64(
    bytes: &[u8],
    pc: u64,
    registers: &[u64; 16],
) -> Result<(SegmentReg, SelectorDestination, usize), super::DecodeError> {
    use super::DecodeError;
    let (p, start) = crate::prefixes::parse_prefixes(bytes, 0);
    if !matches!(
        bytes.get(..start).ok_or(DecodeError::Truncated)?,
        [] | [0x66 | 0x40..=0x4f] | [0x66, 0x40..=0x4f]
    ) || *bytes.get(start).ok_or(DecodeError::Truncated)? != 0x8c
    {
        return Err(DecodeError::UnsupportedOpcode(0x8c));
    }
    let (mr, offset) = parse_modrm(bytes, start + 1)?;
    let selector = match mr.reg {
        0 => SegmentReg::Es,
        1 => SegmentReg::Cs,
        2 => SegmentReg::Ss,
        3 => SegmentReg::Ds,
        4 => SegmentReg::Fs,
        5 => SegmentReg::Gs,
        _ => return Err(DecodeError::InvalidModRm(start + 1)),
    };
    if mr.mod_ == 3 {
        let reg = gpr_from_index(mr.rm | (u8::from(p.rex.b) << 3));
        return Ok((
            selector,
            SelectorDestination::Register {
                reg,
                preserve_high: p.operand_override && !p.rex.w,
            },
            offset,
        ));
    }
    let (addr, len) = system_address64(bytes, pc, registers, &p, mr, offset)?;
    Ok((selector, SelectorDestination::Memory(addr), len))
}

/// Operand of long-mode DIV or IDIV, before any guest data access.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Divisor {
    Register {
        reg: Gpr,
        legacy_bytes: bool,
    },
    Memory {
        offset: u64,
        segment: Option<SegmentReg>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Division {
    pub divisor: Divisor,
    pub size: OpSize,
    pub signed: bool,
    pub bytes_consumed: usize,
}

/// Decode F6/F7 /6 and /7 using the current register values for addressing.
pub fn system_division64(
    bytes: &[u8],
    pc: u64,
    registers: &[u64; 16],
) -> Result<Division, super::DecodeError> {
    use super::DecodeError;
    let (p, start) = crate::prefixes::parse_prefixes(bytes, 0);
    let op = *bytes.get(start).ok_or(DecodeError::Truncated)?;
    if !matches!(op, 0xf6 | 0xf7)
        || p.addr_override
        || p.lock
        || p.rep.is_some()
        || p.vex.is_some()
        || !matches!(p.segment, None | Some(SegmentReg::Fs | SegmentReg::Gs))
    {
        return Err(DecodeError::UnsupportedOpcode(op));
    }
    let (mr, next) = parse_modrm(bytes, start + 1)?;
    if mr.reg < 6 {
        return Err(DecodeError::InvalidModRm(start + 1));
    }
    let size = if op == 0xf6 {
        OpSize::I8
    } else {
        crate::prefixes::operand_size(&p, true)
    };
    let (divisor, bytes_consumed) = if mr.mod_ == 3 {
        (
            Divisor::Register {
                reg: gpr_from_rm(mr.rm, &p, 64),
                legacy_bytes: !p.rex.present,
            },
            next,
        )
    } else {
        let (offset, len) = system_address64(bytes, pc, registers, &p, mr, next)?;
        (
            Divisor::Memory {
                offset,
                segment: p.segment,
            },
            len,
        )
    };
    if bytes_consumed > 15 {
        return Err(DecodeError::UnsupportedOpcode(op));
    }
    Ok(Division {
        divisor,
        size,
        signed: mr.reg == 7,
        bytes_consumed,
    })
}

/// Destination of a double shift. The offset excludes FS/GS base.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShiftTarget {
    Register(Gpr),
    Memory {
        offset: u64,
        segment: Option<SegmentReg>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DoubleShift {
    pub destination: ShiftTarget,
    pub source: Gpr,
    pub right: bool,
    pub size: OpSize,
    pub count: u8,
    pub bytes_consumed: usize,
}

/// Decode SHLD/SHRD without touching guest memory. CL is sampled before writeback.
pub fn system_double_shift64(
    bytes: &[u8],
    pc: u64,
    registers: &[u64; 16],
) -> Result<DoubleShift, super::DecodeError> {
    use super::DecodeError;
    let (p, start) = crate::prefixes::parse_prefixes(bytes, 0);
    let [15, op @ (0xa4 | 0xa5 | 0xac | 0xad)] =
        bytes.get(start..start + 2).ok_or(DecodeError::Truncated)?
    else {
        return Err(DecodeError::UnsupportedOpcode(15));
    };
    if p.addr_override
        || p.lock
        || p.rep.is_some()
        || p.vex.is_some()
        || !matches!(p.segment, None | Some(SegmentReg::Fs | SegmentReg::Gs))
    {
        return Err(DecodeError::UnsupportedOpcode(*op));
    }
    let (mr, next) = parse_modrm(bytes, start + 2)?;
    let imm = usize::from(op & 1 == 0);
    let (destination, end) = if mr.mod_ == 3 {
        (
            ShiftTarget::Register(gpr_from_index(mr.rm | (u8::from(p.rex.b) << 3))),
            next,
        )
    } else {
        let (offset, end) =
            system_address64(bytes, pc.wrapping_add(imm as u64), registers, &p, mr, next)?;
        (
            ShiftTarget::Memory {
                offset,
                segment: p.segment,
            },
            end,
        )
    };
    if end + imm > 15 {
        return Err(DecodeError::UnsupportedOpcode(*op));
    }
    Ok(DoubleShift {
        destination,
        source: gpr_from_index(mr.reg | (u8::from(p.rex.r) << 3)),
        right: op & 8 != 0,
        size: crate::prefixes::operand_size(&p, true),
        count: if imm == 1 {
            *bytes.get(end).ok_or(DecodeError::Truncated)?
        } else {
            registers[1] as u8
        },
        bytes_consumed: end + imm,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryShift {
    pub offset: u64,
    pub segment: Option<SegmentReg>,
    pub size: OpSize,
    pub kind: u8,
    pub count: u8,
    pub bytes_consumed: usize,
}

/// Group 2 memory operands for a single system instruction.
pub fn system_shift_memory64(
    bytes: &[u8],
    pc: u64,
    registers: &[u64; 16],
) -> Result<MemoryShift, super::DecodeError> {
    use super::DecodeError;
    let (p, start) = crate::prefixes::parse_prefixes(bytes, 0);
    let op = *bytes.get(start).ok_or(DecodeError::Truncated)?;
    if !matches!(op, 0xc0 | 0xc1 | 0xd0..=0xd3)
        || p.addr_override
        || p.lock
        || p.rep.is_some()
        || p.vex.is_some()
        || !matches!(p.segment, None | Some(SegmentReg::Fs | SegmentReg::Gs))
    {
        return Err(DecodeError::UnsupportedOpcode(op));
    }
    let (mr, next) = parse_modrm(bytes, start + 1)?;
    if mr.mod_ == 3 || !matches!(mr.reg, 0 | 1 | 4 | 5 | 7) {
        return Err(DecodeError::InvalidModRm(start + 1));
    }
    let size = if op & 1 == 0 {
        OpSize::I8
    } else {
        crate::prefixes::operand_size(&p, true)
    };
    // The trailing count is part of the next RIP used by a relative address.
    let imm = usize::from(matches!(op, 0xc0 | 0xc1));
    let (offset, end) =
        system_address64(bytes, pc.wrapping_add(imm as u64), registers, &p, mr, next)?;
    let count = match op {
        0xc0 | 0xc1 => *bytes.get(end).ok_or(DecodeError::Truncated)?,
        0xd0 | 0xd1 => 1,
        _ => registers[1] as u8,
    };
    if end + imm > 15 {
        return Err(DecodeError::UnsupportedOpcode(op));
    }
    Ok(MemoryShift {
        offset,
        segment: p.segment,
        size,
        kind: mr.reg,
        count,
        bytes_consumed: end + imm,
    })
}

/// A paged source for BSF or BSR, with the destination decoded before access.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryScan {
    pub destination: Gpr,
    pub offset: u64,
    pub segment: Option<SegmentReg>,
    pub size: OpSize,
    pub reverse: bool,
    pub bytes_consumed: usize,
}

/// The direct-boot CPU does not expose BMI1 or ABM. F3 keeps legacy semantics.
pub fn system_scan_memory64(
    bytes: &[u8],
    pc: u64,
    registers: &[u64; 16],
) -> Result<MemoryScan, super::DecodeError> {
    use super::DecodeError;
    let (p, start) = crate::prefixes::parse_prefixes(bytes, 0);
    let op = *bytes.get(start).ok_or(DecodeError::Truncated)?;
    if op != 15
        || p.addr_override
        || p.lock
        || !matches!(p.rep, None | Some(0xf3))
        || p.vex.is_some()
        || !matches!(p.segment, None | Some(SegmentReg::Fs | SegmentReg::Gs))
    {
        return Err(DecodeError::UnsupportedOpcode(op));
    }
    let op = *bytes.get(start + 1).ok_or(DecodeError::Truncated)?;
    if !matches!(op, 0xbc | 0xbd) {
        return Err(DecodeError::UnsupportedOpcode(op));
    }
    let (mr, next) = parse_modrm(bytes, start + 2)?;
    if mr.mod_ == 3 {
        return Err(DecodeError::InvalidModRm(start + 2));
    }
    let (offset, bytes_consumed) = system_address64(bytes, pc, registers, &p, mr, next)?;
    if bytes_consumed > 15 {
        return Err(DecodeError::UnsupportedOpcode(op));
    }
    Ok(MemoryScan {
        destination: gpr_from_index(mr.reg | (u8::from(p.rex.r) << 3)),
        offset,
        segment: p.segment,
        size: crate::prefixes::operand_size(&p, true),
        reverse: op == 0xbd,
        bytes_consumed,
    })
}

/// Memory operands of the long-mode x87 control and FX state instructions.
#[derive(Debug, PartialEq, Eq)]
pub enum FpuAccess {
    LoadControl,
    StoreControl,
    StoreStatus,
    LoadMxcsr,
    StoreMxcsr,
    Save,
    Restore,
}

#[derive(Debug, PartialEq, Eq)]
pub struct FpuMemory {
    pub access: FpuAccess,
    pub offset: u64,
    pub segment: Option<SegmentReg>,
    pub wide: bool,
    pub bytes_consumed: usize,
}

pub fn system_fpu_memory64(
    bytes: &[u8],
    pc: u64,
    registers: &[u64; 16],
) -> Result<FpuMemory, super::DecodeError> {
    use super::DecodeError;
    let (p, start) = crate::prefixes::parse_prefixes(bytes, 0);
    let op = *bytes.get(start).ok_or(DecodeError::Truncated)?;
    if p.addr_override
        || p.operand_override
        || p.lock
        || p.rep.is_some()
        || p.vex.is_some()
        || !matches!(p.segment, None | Some(SegmentReg::Fs | SegmentReg::Gs))
    {
        return Err(DecodeError::UnsupportedOpcode(op));
    }
    let pos = match op {
        15 if *bytes.get(start + 1).ok_or(DecodeError::Truncated)? == 0xae => start + 2,
        0xd9 | 0xdd => start + 1,
        _ => return Err(DecodeError::UnsupportedOpcode(op)),
    };
    let (mr, next) = parse_modrm(bytes, pos)?;
    if mr.mod_ == 3 {
        return Err(DecodeError::InvalidModRm(pos));
    }
    let access = match (op, mr.reg) {
        (15, 0) => FpuAccess::Save,
        (15, 1) => FpuAccess::Restore,
        (15, 2) => FpuAccess::LoadMxcsr,
        (15, 3) => FpuAccess::StoreMxcsr,
        (0xd9, 5) => FpuAccess::LoadControl,
        (0xd9, 7) => FpuAccess::StoreControl,
        (0xdd, 7) => FpuAccess::StoreStatus,
        _ => return Err(DecodeError::InvalidModRm(pos)),
    };
    let (offset, bytes_consumed) = system_address64(bytes, pc, registers, &p, mr, next)?;
    if bytes_consumed > 15 {
        return Err(DecodeError::UnsupportedOpcode(op));
    }
    Ok(FpuMemory {
        access,
        offset,
        segment: p.segment,
        wide: p.rex.w,
        bytes_consumed,
    })
}

#[cfg(test)]
#[test]
fn fpu_operands_use_the_end_of_the_instruction_and_extended_sib() {
    use super::DecodeError;
    let mut regs = [0; 16];
    let bytes = [15, 0xae, 5, 0xeb, 0x63, 0x16, 0];
    for n in 0..bytes.len() {
        assert_eq!(
            system_fpu_memory64(&bytes[..n], 0, &regs),
            Err(DecodeError::Truncated)
        );
    }
    let a = system_fpu_memory64(&bytes, 0xffff_ffff_83ae_49ee, &regs).unwrap();
    assert_eq!(a.access, FpuAccess::Save);
    assert_eq!(
        (a.offset, a.wide, a.bytes_consumed),
        (0xffff_ffff_83c4_ade0, false, 7)
    );
    regs[13] = 0x100;
    regs[12] = 8;
    let b = system_fpu_memory64(&[0x65, 0x4b, 15, 0xae, 0x4c, 0xa5, 0xf0], 0, &regs).unwrap();
    assert_eq!(b.access, FpuAccess::Restore);
    assert_eq!(
        (b.segment, b.wide, b.offset, b.bytes_consumed),
        (Some(SegmentReg::Gs), true, 0x110, 7)
    );
    for bad in [
        &[15, 0xae, 0xc0][..],
        &[15, 0xae, 0x20],
        &[0x66, 15, 0xae, 0],
        &[0xf0, 15, 0xae, 0],
        &[0x67, 0xd9, 0x38],
        &[0xf3, 15, 0xae, 0],
    ] {
        assert!(system_fpu_memory64(bad, 0, &regs).is_err());
    }
}

/// Unprefixed integer MMX and CMPXCHG8B operands in the long-mode system CPU.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LegacyInteger {
    pub opcode: u8,
    pub reg: usize,
    pub rm: usize,
    pub wide: bool,
    pub offset: Option<u64>,
    pub segment: Option<SegmentReg>,
    pub count: Option<u8>,
    pub bytes_consumed: usize,
}

pub fn system_legacy_integer64(
    bytes: &[u8],
    pc: u64,
    registers: &[u64; 16],
) -> Result<Option<LegacyInteger>, super::DecodeError> {
    use super::DecodeError;
    let (p, start) = crate::prefixes::parse_prefixes(bytes, 0);
    if p.operand_override
        || p.addr_override
        || p.rep.is_some()
        || p.vex.is_some()
        || !matches!(p.segment, None | Some(SegmentReg::Fs | SegmentReg::Gs))
    {
        return Ok(None);
    }
    if *bytes.get(start).ok_or(DecodeError::Truncated)? != 15 {
        return Ok(None);
    }
    let op = *bytes.get(start + 1).ok_or(DecodeError::Truncated)?;
    if !matches!(op,0x60..=0x6b|0x6e|0x6f|0x71..=0x77|0x7e|0x7f|0xc7|0xd1..=0xd3|0xd5|0xd8|0xd9|0xdb..=0xdd|0xdf|0xe1|0xe2|0xe5|0xe8|0xe9|0xeb..=0xed|0xef|0xf1..=0xf3|0xf5|0xf8..=0xfa|0xfc..=0xfe)
    {
        return Ok(None);
    }
    if p.lock && op != 0xc7 {
        return Err(DecodeError::UnsupportedOpcode(op));
    }
    let mut result = LegacyInteger {
        opcode: op,
        reg: 0,
        rm: 0,
        wide: p.rex.w,
        offset: None,
        segment: p.segment,
        count: None,
        bytes_consumed: start + 2,
    };
    if op != 0x77 {
        let (mr, after) = parse_modrm(bytes, start + 2)?;
        result.reg = usize::from(mr.reg);
        result.rm = usize::from(mr.rm);
        if op == 0xc7 && (p.rex.w || mr.reg != 1 || mr.mod_ == 3) {
            return Ok(None);
        }
        if matches!(op, 0x71..=0x73) {
            if mr.mod_ != 3 || !matches!(mr.reg, 2 | 4 | 6) || (mr.reg == 4 && op == 0x73) {
                return Err(DecodeError::InvalidModRm(start + 2));
            }
            result.count = Some(*bytes.get(after).ok_or(DecodeError::Truncated)?);
            result.bytes_consumed = after + 1;
        } else if mr.mod_ == 3 {
            // Only the GPR side of MOVD/MOVQ has an extended register bank.
            if matches!(op, 0x6e | 0x7e) && p.rex.b {
                result.rm += 8;
            }
            result.bytes_consumed = after;
        } else {
            let (addr, len) = system_address64(bytes, pc, registers, &p, mr, after)?;
            result.offset = Some(addr);
            result.bytes_consumed = len;
        }
    }
    if result.bytes_consumed > 15 {
        return Err(DecodeError::UnsupportedOpcode(op));
    }
    Ok(Some(result))
}

fn system_address64(
    bytes: &[u8],
    pc: u64,
    registers: &[u64; 16],
    p: &PrefixSet,
    mr: ModRm,
    offset: usize,
) -> Result<(u64, usize), super::DecodeError> {
    use super::DecodeError;
    let (sib, disp_offset) = if mr.mod_ != 3 && mr.rm == 4 {
        let (sib, next) = parse_sib(bytes, offset)?;
        (Some(sib), next)
    } else {
        (None, offset)
    };
    let (mode, len) = decode_addr(&mr, sib.as_ref(), p, bytes, disp_offset)?;
    let reg = |r: Gpr| registers[r as usize];
    let addr = match mode {
        AddrMode::BaseDisp { base, disp } => reg(base).wrapping_add_signed(disp),
        AddrMode::Indexed {
            base,
            index,
            scale,
            disp,
        } => base
            .map_or(0, reg)
            .wrapping_add(reg(index).wrapping_mul(u64::from(scale)))
            .wrapping_add_signed(disp),
        AddrMode::RipRelative { disp } => pc.wrapping_add(len as u64).wrapping_add_signed(disp),
        AddrMode::Absolute { disp } => disp.cast_unsigned(),
        AddrMode::Register(_) => return Err(DecodeError::InvalidModRm(offset - 1)),
    };
    Ok((addr, len))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mmx_and_cx8_decode_exact_lengths_and_do_not_shadow_sse_or_cx16() {
        let mut regs = [0; 16];
        regs[13] = 0x1300;
        regs[12] = 3;
        let code = [0xf0, 0x43, 0x0f, 0xc7, 0x4c, 0xa5, 0x10];
        for end in 0..code.len() {
            assert_eq!(
                system_legacy_integer64(&code[..end], 0, &regs),
                Err(crate::DecodeError::Truncated)
            );
        }
        let a = system_legacy_integer64(&code, 0, &regs).unwrap().unwrap();
        assert_eq!((a.offset, a.bytes_consumed), (Some(0x131c), 7));
        let rip = system_legacy_integer64(&[15, 0x6f, 5, 0xff, 0xff, 0xff, 0xff], 0x8000, &regs)
            .unwrap()
            .unwrap();
        assert_eq!((rip.offset, rip.bytes_consumed), (Some(0x8006), 7));
        for no in [
            &[0x66, 15, 0xef, 0xc1][..],
            &[0xf3, 15, 0x7e, 0xd8],
            &[0x48, 15, 0xc7, 8],
            &[15, 0x80],
        ] {
            assert_eq!(system_legacy_integer64(no, 0, &regs), Ok(None));
        }
        for bad in [
            &[15, 0x73, 0xe0, 4][..],
            &[0xf0, 15, 0x77],
            &[15, 0x71, 0, 0],
        ] {
            assert!(system_legacy_integer64(bad, 0, &regs).is_err());
        }
    }

    #[test]
    fn memory_scan_uses_exact_end_and_respects_prefixes() {
        let mut regs = [0; 16];
        regs[13] = 0x5000;
        regs[12] = 4;
        let code = [0x4c, 15, 0xbd, 0x2d, 0xf0, 0xc9, 0xb6, 2];
        for end in 0..code.len() {
            assert_eq!(
                system_scan_memory64(&code[..end], 0, &regs),
                Err(crate::DecodeError::Truncated)
            );
        }
        let scan = system_scan_memory64(&code, 0xffff_ffff_8148_4928, &regs).unwrap();
        assert_eq!(
            (
                scan.offset,
                scan.size,
                scan.destination as u8,
                scan.bytes_consumed,
                scan.reverse
            ),
            (0xffff_ffff_83ff_1320, OpSize::I64, 13, 8, true)
        );
        let scan = system_scan_memory64(&[0x65, 0x66, 0x43, 15, 0xbc, 0x4c, 0xa5, 0xff], 0, &regs)
            .unwrap();
        assert_eq!(
            (scan.offset, scan.size, scan.segment, scan.reverse),
            (0x500f, OpSize::I16, Some(SegmentReg::Gs), false)
        );
        for code in [
            &[0xf0, 15, 0xbd, 0][..],
            &[0x67, 15, 0xbd, 0],
            &[15, 0xbd, 0xc0],
            &[0xf2, 15, 0xbc, 0],
        ] {
            assert!(system_scan_memory64(code, 0, &regs).is_err());
        }
    }

    #[test]
    fn divisor_uses_sib_displacement_and_instruction_end() {
        let mut gpr = [0; 16];
        gpr[4] = 0x2000;
        gpr[12] = 5;
        gpr[13] = 0x3000;
        for (code, addr, signed) in [
            (&[0x48, 0xf7, 0x74, 0x24, 0x10][..], 0x2010, false),
            (&[0x4b, 0xf7, 0x7c, 0xa5, 0xfc][..], 0x3010, true),
            (
                &[0x48, 0xf7, 0x35, 0xf9, 0xff, 0xff, 0xff][..],
                0xffff_ffff_83b1_edd3,
                false,
            ),
            (&[0x48, 0xf7, 0x34, 0x25, 0x20, 0, 0, 0][..], 0x20, false),
        ] {
            let pc = 0xffff_ffff_83b1_edd3;
            for i in 0..code.len() {
                assert_eq!(
                    system_division64(&code[..i], pc, &gpr),
                    Err(crate::DecodeError::Truncated)
                );
            }
            let d = system_division64(code, pc, &gpr).unwrap();
            assert_eq!(
                d.divisor,
                Divisor::Memory {
                    offset: addr,
                    segment: None
                }
            );
            assert_eq!(
                (d.size, d.signed, d.bytes_consumed),
                (OpSize::I64, signed, code.len())
            );
        }
        for invalid in [
            &[0xf0, 0xf7, 0x30][..],
            &[0xf7, 0xe2],
            &[0x67, 0xf7, 0x30],
            &[0xf3, 0xf7, 0x30],
        ] {
            assert!(system_division64(invalid, 0, &gpr).is_err());
        }
    }

    #[test]
    fn segment_store_uses_the_full_encoding_and_the_live_address() {
        use SelectorDestination::{Memory, Register};
        let mut regs = [0; 16];
        regs[12] = 5;
        regs[13] = 0x3000;
        for (code, seg, dest) in [
            (
                &[0x8c, 0xd0][..],
                SegmentReg::Ss,
                Register {
                    reg: Gpr::Rax,
                    preserve_high: false,
                },
            ),
            (
                &[0x66, 0x41, 0x8c, 0xc8],
                SegmentReg::Cs,
                Register {
                    reg: Gpr::R8,
                    preserve_high: true,
                },
            ),
            (
                &[0x66, 0x49, 0x8c, 0xe0],
                SegmentReg::Fs,
                Register {
                    reg: Gpr::R8,
                    preserve_high: false,
                },
            ),
            (
                &[0x4b, 0x8c, 0x6c, 0xa5, 0xfc],
                SegmentReg::Gs,
                Memory(0x3010),
            ),
            (
                &[0x66, 0x8c, 0x1d, 0xf9, 0xff, 0xff, 0xff],
                SegmentReg::Ds,
                Memory(0x2000),
            ),
        ] {
            for i in 0..code.len() {
                assert_eq!(
                    segment_store64(&code[..i], 0x2000, &regs),
                    Err(crate::DecodeError::Truncated)
                );
            }
            assert_eq!(
                segment_store64(&[code, &[0xe9]].concat(), 0x2000, &regs),
                Ok((seg, dest, code.len()))
            );
        }
        for code in [
            &[0x8c, 0xf0][..],
            &[0x8c, 0xf8],
            &[0xf0, 0x8c, 3],
            &[0x67, 0x8c, 0],
            &[0x48, 0x66, 0x8c, 0xd0],
            &[0x8e, 0xd0],
        ] {
            assert!(segment_store64(code, 0, &regs).is_err());
        }
    }

    #[test]
    fn system_memory_uses_64_bit_addressing_and_only_consumes_its_operand() {
        use super::SystemMemory::{Invlpg, Lgdt, Lidt, Sgdt, Sidt, Verr, Verw};
        let mut regs = [0; 16];
        regs[7] = 0x1234;
        regs[12] = 5;
        regs[13] = 0x3000;
        for (bytes, op, expected) in [
            (&[15, 0, 0x2d, 0xa7, 0, 0, 0][..], Verw, 0x20ae),
            (&[0x43, 15, 0, 0x64, 0xa5, 0xfc], Verr, 0x3010),
            (&[15, 0, 0x27], Verr, 0x1234),
            (&[15, 1, 0x44, 0x24, 6], Sgdt, 6),
            (&[0x43, 15, 1, 0x4c, 0xa5, 0xfc], Sidt, 0x3010),
            (&[15, 1, 0x0d, 0xf9, 0xff, 0xff, 0xff], Sidt, 0x2000),
            (&[15, 1, 0x1f], Lidt, 0x1234),
            (&[0x43, 15, 1, 0x54, 0xa5, 0xfc], Lgdt, 0x3010),
            (&[15, 1, 0x1d, 0xf9, 0xff, 0xff, 0xff], Lidt, 0x2000),
            (
                &[15, 1, 0x3c, 0x25, 0xff, 0xff, 0xff, 0xff],
                Invlpg,
                u64::MAX,
            ),
            (&[0x41, 15, 1, 0xbd, 0, 1, 0, 0], Invlpg, 0x3100),
        ] {
            for i in 0..bytes.len() {
                assert_eq!(
                    super::system_memory64(&bytes[..i], 0x2000, &regs),
                    Err(crate::DecodeError::Truncated)
                );
            }
            assert_eq!(
                super::system_memory64(&[bytes, &[0xe9]].concat(), 0x2000, &regs),
                Ok((op, expected, bytes.len()))
            );
        }
        for bytes in [
            &[15, 0, 0xe0][..],
            &[15, 0, 0xe8],
            &[15, 0, 0x30],
            &[15, 0, 0x1f],
            &[0xf0, 15, 0, 0x28],
            &[15, 1, 0xdf],
            &[15, 1, 0xc0],
            &[15, 1, 0xc8],
            &[0xf0, 15, 1, 0x08],
            &[15, 1, 0xf8],
            &[15, 1, 0x20],
            &[0x67, 15, 1, 0x1f],
            &[0xf0, 15, 1, 0x1f],
        ] {
            assert!(super::system_memory64(bytes, 0, &regs).is_err());
        }
    }

    #[test]
    fn parse_modrm_basic() {
        let (m, next) = parse_modrm(b"\x01\x02", 0).unwrap();
        assert_eq!(m.mod_, 0);
        assert_eq!(m.reg, 0);
        assert_eq!(m.rm, 1);
        assert_eq!(next, 1);
    }

    #[test]
    fn parse_modrm_regmem() {
        let (m, next) = parse_modrm(b"\xC3", 0).unwrap();
        assert_eq!(m.mod_, 3);
        assert_eq!(m.reg, 0);
        assert_eq!(m.rm, 3);
        assert_eq!(next, 1);
    }

    #[test]
    fn parse_sib_basic() {
        // 0x12 = 0001_0010 → scale=00(1), index=010(2), base=010(2)
        let (s, _) = parse_sib(b"\x12", 0).unwrap();
        assert_eq!(s.scale, 1);
        assert_eq!(s.index, 2);
        assert_eq!(s.base, 2);
    }

    #[test]
    fn parse_sib_scale_values() {
        // scale=01(2), index=111(7), base=000(0)
        let (s, _) = parse_sib(b"\x78", 0).unwrap();
        assert_eq!(s.scale, 2);
        assert_eq!(s.index, 7);
        assert_eq!(s.base, 0);
        // scale=10(4), index=000(0), base=001(1)
        let (s, _) = parse_sib(b"\x81", 0).unwrap();
        assert_eq!(s.scale, 4);
        assert_eq!(s.index, 0);
        assert_eq!(s.base, 1);
        // scale=11(8), index=100(4), base=011(3)
        let (s, _) = parse_sib(b"\xE3", 0).unwrap();
        assert_eq!(s.scale, 8);
        assert_eq!(s.index, 4);
        assert_eq!(s.base, 3);
    }

    #[test]
    fn decode_addr_rip_relative() {
        let m = ModRm {
            mod_: 0,
            reg: 0,
            rm: 5,
        };
        let rex = PrefixSet::default();
        let (addr, used) = decode_addr(&m, None, &rex, b"\x00\x10\x00\x00", 0).unwrap();
        assert_eq!(used, 4);
        assert_eq!(addr, AddrMode::RipRelative { disp: 0x1000 });
    }

    #[test]
    fn decode_addr_base_disp8() {
        let m = ModRm {
            mod_: 1,
            reg: 0,
            rm: 0,
        };
        let rex = PrefixSet::default();
        let (addr, used) = decode_addr(&m, None, &rex, b"\x7F", 0).unwrap();
        assert_eq!(used, 1);
        assert_eq!(
            addr,
            AddrMode::BaseDisp {
                base: Gpr::Rax,
                disp: 0x7F
            }
        );
    }

    #[test]
    fn decode_addr_base_disp8_sign_extends() {
        let m = ModRm {
            mod_: 1,
            reg: 0,
            rm: 0,
        };
        let prefixes = PrefixSet::default();
        let (addr, used) = decode_addr(&m, None, &prefixes, b"\x80", 0).unwrap();
        assert_eq!(used, 1);
        assert_eq!(
            addr,
            AddrMode::BaseDisp {
                base: Gpr::Rax,
                disp: -128,
            }
        );
    }

    #[test]
    fn decode_addr_rex_b_extends_base_register() {
        let m = ModRm {
            mod_: 0,
            reg: 0,
            rm: 0,
        };
        let prefixes = PrefixSet {
            rex: crate::prefixes::RexPrefix {
                b: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let (addr, used) = decode_addr(&m, None, &prefixes, b"", 0).unwrap();
        assert_eq!(used, 0);
        assert_eq!(
            addr,
            AddrMode::BaseDisp {
                base: Gpr::R8,
                disp: 0,
            }
        );
    }

    #[test]
    fn decode_addr_sib_disp8_tracks_offset_and_components() {
        let m = ModRm {
            mod_: 1,
            reg: 0,
            rm: 4,
        };
        let sib = Sib {
            scale: 4,
            index: 1,
            base: 0,
        };
        let prefixes = PrefixSet::default();
        let (addr, used) = decode_addr(&m, Some(&sib), &prefixes, b"\xFC", 0).unwrap();
        assert_eq!(used, 1);
        assert_eq!(
            addr,
            AddrMode::Indexed {
                base: Some(Gpr::Rax),
                index: Gpr::Rcx,
                scale: 4,
                disp: -4,
            }
        );
    }

    #[test]
    fn decode_addr_sib_base5_disp32_is_indexed_without_base() {
        let m = ModRm {
            mod_: 0,
            reg: 0,
            rm: 4,
        };
        let sib = Sib {
            scale: 2,
            index: 1,
            base: 5,
        };
        let prefixes = PrefixSet::default();
        let (addr, used) = decode_addr(&m, Some(&sib), &prefixes, b"\x78\x56\x34\x12", 0).unwrap();
        assert_eq!(used, 4);
        assert_eq!(
            addr,
            AddrMode::Indexed {
                base: None,
                index: Gpr::Rcx,
                scale: 2,
                disp: 0x1234_5678,
            }
        );
    }

    #[test]
    fn decode_addr_sib_rex_x_extends_index_register() {
        let m = ModRm {
            mod_: 0,
            reg: 0,
            rm: 4,
        };
        let sib = Sib {
            scale: 2,
            index: 1,
            base: 0,
        };
        let prefixes = PrefixSet {
            rex: crate::prefixes::RexPrefix {
                x: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let (addr, used) = decode_addr(&m, Some(&sib), &prefixes, b"", 0).unwrap();
        assert_eq!(used, 0);
        assert_eq!(
            addr,
            AddrMode::Indexed {
                base: Some(Gpr::Rax),
                index: Gpr::R9,
                scale: 2,
                disp: 0,
            }
        );
    }

    #[test]
    fn decode_addr_sib_no_index_is_base_disp_not_doubled() {
        // [rsp - 8]: SIB index field 0b100 = no index. Must be BaseDisp{Rsp,-8},
        // NOT Indexed (which doubled the base into rsp+rsp-8).
        let m = ModRm {
            mod_: 1,
            reg: 0,
            rm: 4,
        };
        let sib = Sib {
            scale: 1,
            index: 4, // no index
            base: 4,  // rsp
        };
        let prefixes = PrefixSet::default();
        let (addr, used) = decode_addr(&m, Some(&sib), &prefixes, b"\xF8", 0).unwrap();
        assert_eq!(used, 1);
        assert_eq!(
            addr,
            AddrMode::BaseDisp {
                base: Gpr::Rsp,
                disp: -8,
            }
        );
    }

    #[test]
    fn decode_addr_sib_no_index_with_rex_x_is_r12_index() {
        // index 0b100 + REX.X = r12 is a real index register (not "no index").
        let m = ModRm {
            mod_: 0,
            reg: 0,
            rm: 4,
        };
        let sib = Sib {
            scale: 2,
            index: 4,
            base: 0,
        };
        let prefixes = PrefixSet {
            rex: crate::prefixes::RexPrefix {
                x: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let (addr, _used) = decode_addr(&m, Some(&sib), &prefixes, b"", 0).unwrap();
        assert_eq!(
            addr,
            AddrMode::Indexed {
                base: Some(Gpr::Rax),
                index: Gpr::R12,
                scale: 2,
                disp: 0,
            }
        );
    }

    #[test]
    fn decode_addr_sib_no_base_no_index_is_absolute() {
        // mod=0, base field 0b101 (no base) + no index → [disp32] absolute.
        let m = ModRm {
            mod_: 0,
            reg: 0,
            rm: 4,
        };
        let sib = Sib {
            scale: 1,
            index: 4, // no index
            base: 5,  // no base (mod=0)
        };
        let prefixes = PrefixSet::default();
        let (addr, used) = decode_addr(&m, Some(&sib), &prefixes, b"\x78\x56\x34\x12", 0).unwrap();
        assert_eq!(used, 4);
        assert_eq!(addr, AddrMode::Absolute { disp: 0x1234_5678 });
    }
}
