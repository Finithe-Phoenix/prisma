//! Scalar IR for the paged CPU. Commit guest registers only after the last
//! fallible memory operation. The JIT never sees a guest memory operand.
use super::{
    cpu::Step,
    events::{canonical, Error, Machine},
};
use prisma_decoder::{decode_one_at, DecodeError, Decoded};
use prisma_ir::{BinOpKind as B, CondCode as C, Op, OpSize as Size, Ref};
use prisma_runtime::executor::gpr::RSP;
use prisma_translator::Translator;

type Result<T> = std::result::Result<T, Error>;
const CF: u64 = 1;
const PF: u64 = 4;
const AF: u64 = 16;
const ZF: u64 = 64;
const SF: u64 = 128;
const OF: u64 = 2048;
const FLAGS: u64 = CF | PF | AF | ZF | SF | OF;

fn condition(cc: C, f: u64) -> bool {
    let c = f & CF != 0;
    let z = f & ZF != 0;
    let s = f & SF != 0;
    let o = f & OF != 0;
    match cc {
        C::Eq => z,
        C::Ne => !z,
        C::Ult | C::Cc => c,
        C::Ule => c || z,
        C::Ugt => !c && !z,
        C::Uge | C::Nc => !c,
        C::Slt => s != o,
        C::Sle => z || s != o,
        C::Sgt => !z && s == o,
        C::Sge => s == o,
        C::Ov => o,
        C::NoOv => !o,
        C::Mi => s,
        C::Pl => !s,
    }
}

pub(super) fn binary(op: B, a: u64, b: u64, size: Size) -> Result<u64> {
    let n = b as u32 & if size == Size::I64 { 63 } else { 31 };
    let result = match op {
        B::Add => a.wrapping_add(b),
        B::Sub => a.wrapping_sub(b),
        B::And => a & b,
        B::Or => a | b,
        B::Xor => a ^ b,
        B::Mul => a.wrapping_mul(b),
        B::UMulHi if size == Size::I64 => ((u128::from(a) * u128::from(b)) >> 64) as u64,
        B::SMulHi if size == Size::I64 => {
            ((i128::from(a as i64) * i128::from(b as i64)) >> 64) as u64
        }
        B::Shl => a << n,
        B::Shr => (a & size.mask()) >> n,
        B::Sar => (signed(a, size) >> n) as u64,
        _ => return Err(Error::Unsupported),
    };
    Ok(result & size.mask())
}

fn signed(value: u64, size: Size) -> i64 {
    let shift = 64 - size.bit_width();
    ((value << shift) as i64) >> shift
}

fn status(result: u64, size: Size) -> u64 {
    let sign = 1 << (size.bit_width() - 1);
    (if result & sign != 0 { SF } else { 0 })
        | (if result == 0 { ZF } else { 0 })
        | (if (result as u8).count_ones() & 1 == 0 {
            PF
        } else {
            0
        })
}

fn flags(op: B, a: u64, b: u64, size: Size, prior: u64) -> Result<u64> {
    let (a, b) = (a & size.mask(), b & size.mask());
    let r = binary(op, a, b, size)?;
    let sign = 1 << (size.bit_width() - 1);
    let (carry, overflow) = match op {
        B::Add => (r < a, (!(a ^ b) & (a ^ r) & sign) != 0),
        B::Sub => (a < b, ((a ^ b) & (a ^ r) & sign) != 0),
        // Logical operations leave AF undefined. Match the ARM64 backend
        // when PUSHFQ exposes it, while arithmetic still computes AF and PF.
        B::Xor | B::Or | B::And => return Ok(status(r, size) | (prior & AF)),
        _ => return Err(Error::Unsupported),
    };
    Ok(status(r, size) | u64::from(carry) | ((a ^ b ^ r) & AF) | (u64::from(overflow) << 11))
}

// Limit the accepted x86 encodings as well as the generated IR. Empty IR is
// not sufficient evidence for a NOP (e.g. the process decoder ignores CLD).
fn padding(mut code: &[u8]) -> bool {
    // The decoder validates the full memory encoding. Cache hints have no
    // architectural data access and must never read through a host pointer.
    if matches!(operands(code), [15, 0x18 | 0x0d, ..]) {
        return true;
    }
    while let [0x66 | 0x2e, rest @ ..] = code {
        code = rest;
    }
    matches!(code, [0x90] | [15, 0x1f, ..])
}

fn data_body(code: &[u8]) -> &[u8] {
    let body = match code {
        [0x66, 0xf0 | 0x3e, rest @ ..] => return rest,
        [0x3e | 0x64 | 0x65 | 0xf0, rest @ ..] => rest,
        _ => code,
    };
    body.strip_prefix(&[0x66]).unwrap_or(body)
}

pub(super) fn operands(code: &[u8]) -> &[u8] {
    match data_body(code) {
        [0x40..=0x4f, rest @ ..] => rest,
        body => body,
    }
}

fn imul(code: &[u8]) -> bool {
    matches!(operands(code), [0x69 | 0x6b, ..] | [15, 0xaf, ..])
}

fn pair_mul_signed(code: &[u8]) -> Option<bool> {
    match operands(code) {
        [0xf6 | 0xf7, mr, ..] if matches!((mr >> 3) & 7, 4 | 5) => Some(mr & 8 != 0),
        _ => None,
    }
}

fn inc_dec_memory(code: &[u8]) -> bool {
    matches!(operands(code), [0xfe | 0xff, m @ 0..=0xbf, ..] if (m >> 3) & 7 <= 1)
}

fn alu_update_memory(code: &[u8]) -> bool {
    match operands(code) {
        [0x00 | 0x01 | 0x08 | 0x09 | 0x10 | 0x11 | 0x18 | 0x19 | 0x20 | 0x21 | 0x28 | 0x29
        | 0x30 | 0x31, 0..=0xbf, ..]
        | [15, 0xc0 | 0xc1, 0..=0xbf, ..] => true,
        [0x80 | 0x81 | 0x83, m @ 0..=0xbf, ..] => (m >> 3) & 7 != 7,
        _ => false,
    }
}

fn bit_update_memory(code: &[u8]) -> bool {
    match operands(code) {
        [15, 0xab | 0xb3 | 0xbb, 0..=0xbf, ..] => true,
        [15, 0xba, m @ 0..=0xbf, ..] => (m >> 3) & 7 >= 5,
        _ => false,
    }
}

fn supported(code: &[u8]) -> bool {
    if matches!(code, [15, 0xae, 0xe8..=0xff]) || super::simd::xmm(code) {
        return true;
    }
    // REP RET is a near return hint. Keep both bytes in the decoded block.
    if code == [0xf3, 0xc3] {
        return true;
    }
    // Without CET or MPX, NOTRACK and BND leave the near indirect transfer unchanged.
    // Keep LOCK and other prefix combinations out of this path.
    if let [0x3e | 0xf2, 0xff, mr, ..] | [0x3e | 0xf2, 0x40..=0x4f, 0xff, mr, ..] = code {
        if matches!((mr >> 3) & 7, 2 | 4) {
            return true;
        }
    }
    if matches!(code, [0xf0 | 0x3e, ..] | [0x66, 0xf0 | 0x3e, ..]) {
        return inc_dec_memory(code)
            || alu_update_memory(code)
            || bit_update_memory(code)
            || matches!(operands(code), [0x86 | 0x87, 0..=0xbf, ..])
            || matches!(operands(code), [15, 0xb0 | 0xb1, 0..=0xbf, ..]);
    }
    if matches!(code, [0x64 | 0x65, ..]) {
        // Only memory ModRM forms whose effective address includes LoadSegBase.
        return match operands(code) {
            [0x00..=0x03
            | 0x08..=0x0b
            | 0x10..=0x13
            | 0x18..=0x1b
            | 0x20..=0x23
            | 0x28..=0x2b
            | 0x30..=0x33
            | 0x38..=0x3b
            | 0x63
            | 0x84..=0x8b
            | 0xc6
            | 0xc7, 0..=0xbf, ..]
            | [15, 0x40..=0x4f | 0xb0 | 0xb1 | 0xb6 | 0xb7 | 0xbe | 0xbf | 0xc0 | 0xc1, 0..=0xbf, ..] => {
                true
            }
            [0xf6 | 0xf7, m @ 0..=0xbf, ..] => (m >> 3) & 7 == 0 || pair_mul_signed(code).is_some(),
            // PUSH reads the segment-relative source before changing RSP.
            // The implicit stack store still uses the flat stack segment.
            [0xff, mr @ 0..=0xbf, ..] if (mr >> 3) & 7 == 6 => code[1] != 0x66,
            [0xfe | 0xff, ..] => inc_dec_memory(code),
            [0x80 | 0x81 | 0x83, 0..=0xbf, ..] => true,
            _ => false,
        };
    }
    // Linux can replace a CALL in place with a five-byte, CS-padded XOR.
    // Preserve all prefix bytes in the cache key and decoded instruction length.
    if code.first() == Some(&0x2e) && code.len() <= 15 {
        let mut body = code;
        while let [0x2e, rest @ ..] = body {
            body = rest;
        }
        if matches!(body, [0x31, 0xc0..=0xff]) {
            return true;
        }
    }
    // A 67 prefix on a direct relative CALL does not narrow RIP or the stack.
    if padding(code)
        || matches!(
            code,
            [0x67, 0xe8, _, _, _, _]
                | [0x2e, 0xe8 | 0xe9, _, _, _, _]
                | [0x2e, 0xeb, _]
                | [0x67, 0x8d, 0..=0xbf, ..]
                | [0x67, 0x40..=0x4f, 0x8d, 0..=0xbf, ..]
        )
    {
        return true;
    }
    match operands(code) {
        [0x00..=0x05
        | 0x08..=0x0d
        | 0x10..=0x15
        | 0x18..=0x1d
        | 0x20..=0x25
        | 0x28..=0x2d
        | 0x30..=0x35
        | 0x38..=0x3d
        | 0x50..=0x5f
        | 0x63
        | 0x68..=0x6b
        | 0x70..=0x7f
        | 0x84..=0x8b
        | 0x8d
        | 0x90..=0x97
        | 0xa8
        | 0xa9
        | 0xb0..=0xbf
        | 0xc3
        | 0xc6
        | 0xc7
        | 0xe8
        | 0xe9
        | 0xeb, ..] => true,
        [0x8f, 0xc0..=0xc7] => matches!(code, [0x8f, _] | [0x40..=0x4f, 0x8f, _]),
        [0x80 | 0x81 | 0x83, _, ..] => true,
        [0xfe, m, ..] => ((m >> 3) & 7) <= 1,
        [0xff, m, ..] => matches!((m >> 3) & 7, 0 | 1 | 2 | 4 | 6),
        [0xf6 | 0xf7, m, ..] => {
            matches!((m >> 3) & 7, 0 | 2 | 3) || pair_mul_signed(code).is_some()
        }
        [15, 0xc8..=0xcf] => true,
        [15, 0xc0 | 0xc1, _, ..] | [15, 0x90..=0x9f | 0xb0 | 0xb1, 0..=0xbf, ..] => true,
        [15, 0x1f
        | 0x40..=0x4f
        | 0x80..=0x8f
        | 0xa3
        | 0xab
        | 0xaf
        | 0xb3
        | 0xb6
        | 0xb7
        | 0xba
        | 0xbb
        | 0xbe
        | 0xbf, ..] => true,
        _ => false,
    }
}

// For the admitted byte opcodes the decoder represents ModRM numbers 4..7
// as RSP..RDI. Without REX those denote AH..BH, never the low byte of RSP..RDI.
fn byte_aliases(code: &[u8]) -> bool {
    !matches!(data_body(code), [0x40..=0x4f, ..])
}

fn byte_index(legacy: bool, reg: usize, size: Size) -> (usize, u32) {
    if legacy && size == Size::I8 && (4..8).contains(&reg) {
        (reg - 4, 8)
    } else {
        (reg, 0)
    }
}

pub(super) fn jit_safe(code: &[u8], pc: u64) -> bool {
    if !supported(code)
        || imul(code)
        || pair_mul_signed(code).is_some()
        || matches!(operands(code), [15, 0xc0 | 0xc1, ..])
    {
        return false;
    }
    let Ok(d) = decode_one_at(code, 0, pc) else {
        return false;
    };
    d.bytes_consumed == code.len()
        && !d.stmts.is_empty()
        && d.stmts.iter().all(|s| {
            let legacy = byte_aliases(code);
            match &s.op {
                Op::LoadReg(x) if byte_index(legacy, x.reg as usize, x.size).1 != 0 => {
                    return false
                }
                Op::StoreReg(x) if byte_index(legacy, x.reg as usize, x.size).1 != 0 => {
                    return false
                }
                _ => {}
            }
            matches!(
                s.op,
                Op::Constant(_)
                    | Op::LoadReg(_)
                    | Op::StoreReg(_)
                    | Op::BinOp(_)
                    | Op::Bswap(_)
                    | Op::Extend(_)
                    | Op::Truncate(_)
                    | Op::CmpFlags(_)
                    | Op::AluFlags(_)
                    | Op::AluFlagsPreserveCarry(_)
                    | Op::StoreRflagsFromNzcv(_)
                    | Op::Fence(_)
                    | Op::LoadVecReg(_)
                    | Op::StoreVecReg(_)
                    | Op::VecBinOp(_)
                    | Op::VecCmp(_)
                    | Op::VecMaskMsb(_)
                    | Op::VecShuffleH4(_)
                    | Op::VecShuffle32x4(_)
                    | Op::VecShuffle2Src(_)
                    | Op::VecShiftBytes(_)
                    | Op::VecShiftImm(_)
                    | Op::XmmFromGpr(_)
                    | Op::GprFromXmm(_)
                    | Op::VecUnpack(_)
            )
        })
}

fn fetch(m: &mut Machine) -> Result<([u8; 15], Decoded)> {
    let mut code = [0; 15];
    for i in 0..15 {
        code[i] = m.fetch::<1>(m.rip.wrapping_add(i as u64))?[0];
        // Linux may patch LOCK to DS on a single CPU. DS has base zero in
        // long mode. Preserve the original bytes for the cache and RIP.
        let mut compact;
        let (bytes, skip) = match &code[..=i] {
            [0x3e, tail @ ..] => (tail, 1),
            // Leave repeat prefixes on other instructions for their own decoders.
            [0xf2] | [0xf2, 0x40..=0x4f] => continue,
            [0xf2, tail @ ..] if matches!(tail, [0xff, ..] | [0x40..=0x4f, 0xff, ..]) => (tail, 1),
            // COMIS and UCOMIS agree for finite values. Reject NaNs before
            // updating flags and preserve the original opcode in the cache.
            [15, 0x2f, rest @ ..]
            | [0x40..=0x47 | 0x66, 15, 0x2f, rest @ ..]
            | [0x66, 0x40..=0x47, 15, 0x2f, rest @ ..] => {
                compact = code;
                compact[i - rest.len()] = 0x2e;
                (&compact[..=i], 0)
            }
            [0x66, 0x3e, ..] => {
                compact = code;
                compact[1] = 0x66;
                (&compact[1..=i], 1)
            }
            bytes => (bytes, 0),
        };
        if bytes.is_empty() {
            continue;
        }
        let pc = m.rip.wrapping_add(skip as u64);
        let decoded = match operands(bytes) {
            [0xc6 | 0xc7, ..] if matches!(bytes[0], 0x64 | 0x65) => {
                prisma_decoder::system_segment_mov_imm64(bytes, m.rip)
            }
            // CS has base zero in long mode. Relative CALL/JMP still count
            // the prefix in next RIP and in the validated cache length.
            [0x2e, 0xe8 | 0xe9 | 0xeb, ..] if bytes[0] == 0x2e => {
                decode_one_at(bytes, 1, pc.wrapping_add(1)).map(|mut d| {
                    d.bytes_consumed += 1;
                    d
                })
            }
            [15, 0xa3 | 0xab | 0xb3 | 0xbb | 0xba, 0..=0xbf, ..] => {
                prisma_decoder::system_bit_memory64(bytes, pc)
            }
            // The register decoder rejects LOCK even before the ModRM is available.
            [15, 0xa3 | 0xab | 0xb3 | 0xbb | 0xba] => continue,
            _ => decode_one_at(bytes, 0, pc),
        }
        .map(|mut d| {
            d.bytes_consumed += skip;
            d
        });
        match decoded {
            Ok(d) if d.bytes_consumed == i + 1 && supported(&code[..=i]) => {
                if d.stmts.is_empty() && !padding(&code[..=i]) {
                    return Err(Error::Unsupported);
                }
                return Ok((code, d));
            }
            Err(DecodeError::Truncated) => {}
            _ => return Err(Error::Unsupported),
        }
    }
    Err(Error::Unsupported)
}

fn read(m: &mut Machine, addr: u64, size: Size) -> Result<u64> {
    let c = m.control.cpl;
    Ok(match size {
        Size::I8 => m.load::<1>(addr, c)?[0].into(),
        Size::I16 => u16::from_le_bytes(m.load(addr, c)?).into(),
        Size::I32 => u32::from_le_bytes(m.load(addr, c)?).into(),
        Size::I64 => u64::from_le_bytes(m.load(addr, c)?),
    })
}

struct Write(u64, u64, Size);

const SHORT_SLOTS: usize = 16;

fn short_frame(ir: &Decoded) -> bool {
    ir.stmts
        .iter()
        .filter_map(|s| s.result)
        .all(|id| (id as usize) < SHORT_SLOTS)
}

fn interpret(m: &mut Machine, entry: &Cached) -> Result<()> {
    // The decoder can emit sparse SSA IDs. Size by destination, not statement count.
    if entry.short {
        evaluate(m, entry, &mut [None; SHORT_SLOTS])
    } else {
        evaluate(m, entry, &mut [None; 128])
    }
}

fn evaluate(m: &mut Machine, entry: &Cached, values: &mut [Option<u64>]) -> Result<()> {
    let d = &entry.ir;
    let code = &entry.code[..d.bytes_consumed];
    let legacy = byte_aliases(code);
    let mut gpr = m.frame.gpr;
    let mut arch = m.frame.rflags;
    let mut temp = arch;
    let mut pc = m.rip.wrapping_add(d.bytes_consumed as u64);
    let mut store = None;
    for stmt in &d.stmts {
        let get = |id: Ref| -> Result<u64> {
            values
                .get(id as usize)
                .copied()
                .flatten()
                .ok_or(Error::Unsupported)
        };
        let value = match &stmt.op {
            Op::Fence(f) => {
                super::simd::fence(f.kind);
                continue;
            }
            Op::Constant(x) => x.value & x.size.mask(),
            Op::LoadReg(x) => {
                let (i, shift) = byte_index(legacy, x.reg as usize, x.size);
                (gpr[i] >> shift) & x.size.mask()
            }
            Op::StoreReg(x) => {
                let (i, shift) = byte_index(legacy, x.reg as usize, x.size);
                let reg = &mut gpr[i];
                let keep = if matches!(x.size, Size::I8 | Size::I16) {
                    *reg & !(x.size.mask() << shift)
                } else {
                    0
                };
                *reg = keep | ((get(x.value)? & x.size.mask()) << shift);
                continue;
            }
            Op::BinOp(x) if x.op == B::Mul && imul(code) => {
                let a = i128::from(signed(get(x.lhs)?, x.size));
                let b = i128::from(signed(get(x.rhs)?, x.size));
                let value = (a * b) as u64 & x.size.mask();
                arch &= !(CF | OF);
                if a * b != i128::from(signed(value, x.size)) {
                    arch |= CF | OF;
                }
                value
            }
            Op::BinOp(x) => binary(x.op, get(x.lhs)?, get(x.rhs)?, x.size)?,
            Op::Bswap(x) => match x.size {
                Size::I32 => u64::from((get(x.value)? as u32).swap_bytes()),
                Size::I64 => get(x.value)?.swap_bytes(),
                _ => return Err(Error::Unsupported),
            },
            Op::Truncate(x) => get(x.value)? & x.to_size.mask(),
            Op::Extend(x) => {
                let v = get(x.value)?;
                (if x.is_signed {
                    signed(v, x.from_size) as u64
                } else {
                    v & x.from_size.mask()
                }) & x.to_size.mask()
            }
            Op::AtomicXchg(x) if store.is_none() => {
                // Memory XCHG is atomic even without LOCK. The sole vCPU holds
                // RAM exclusively until the staged write and registers commit.
                let addr = get(x.addr)?;
                let old = m.read_for_write(addr, x.size.bit_width() as usize / 8)?;
                store = Some(Write(addr, get(x.value)?, x.size));
                old
            }
            Op::AtomicXadd(x) if store.is_none() => {
                // One vCPU owns the memory until both the sum and old value commit.
                let addr = get(x.addr)?;
                let old = m.read_for_write(addr, x.size.bit_width() as usize / 8)?;
                let sum = binary(B::Add, old, get(x.value)?, x.size)?;
                store = Some(Write(addr, sum, x.size));
                old
            }
            Op::AtomicCmpxchg(x) if store.is_none() => {
                // One vCPU exclusively owns RAM throughout this step. Never
                // yield between the read and the deferred write, even on mismatch.
                let addr = get(x.addr)?;
                let old = m.read_for_write(addr, x.size.bit_width() as usize / 8)?;
                let new = if old == get(x.expected)? {
                    get(x.new_value)?
                } else {
                    old
                };
                store = Some(Write(addr, new, x.size));
                old
            }
            // The single vCPU owns RAM until the staged store commits. Even
            // the initial read of a memory update must report a write fault.
            Op::LoadMem(x) if store.is_none() && entry.read_for_write => {
                m.read_for_write(get(x.addr)?, x.size.bit_width() as usize / 8)?
            }
            Op::LoadMem(x) if store.is_none() => read(m, get(x.addr)?, x.size)?,
            Op::StoreMem(x) if store.is_none() => {
                store = Some(Write(get(x.addr)?, get(x.value)?, x.size));
                continue;
            }
            Op::RspAdjust(x) => {
                gpr[RSP] = gpr[RSP].wrapping_add_signed(x.delta_bytes);
                continue;
            }
            // Segment bases can change via WRMSR or SWAPGS between cache hits.
            Op::LoadSegBase(x) => match x.seg {
                prisma_ir::SegmentReg::Fs => m.frame.fs_base,
                prisma_ir::SegmentReg::Gs => m.frame.gs_base,
                _ => return Err(Error::Unsupported),
            },
            Op::LoadRflags(_) => arch,
            Op::Compare(x) => u64::from(condition(
                x.cc,
                flags(B::Sub, get(x.lhs)?, get(x.rhs)?, x.size, arch)?,
            )),
            Op::LoadCarry(_) => arch & CF,
            Op::WriteFlags(x) => flags(x.op, get(x.lhs)?, get(x.rhs)?, x.size, arch)?,
            // WriteFlags already stores the x86 borrow polarity on subtraction.
            Op::ReadCarryOut(x) => get(x.flags)? & CF,
            Op::StoreRflagsFromBits(x) => {
                for (bit, source) in [
                    (PF, x.pf),
                    (AF, x.af),
                    (ZF, Some(x.zf)),
                    (SF, Some(x.sf)),
                    (OF, Some(x.of)),
                ] {
                    if let Some(id) = source {
                        arch = (arch & !bit) | ((get(id)? & 1) * bit);
                    }
                }
                continue;
            }
            Op::StoreCarry(x) => {
                arch = (arch & !CF) | (get(x.value)? & CF);
                continue;
            }
            Op::Select(x) => {
                get(if condition(x.cc, temp) {
                    x.true_value
                } else {
                    x.false_value
                })? & x.size.mask()
            }
            Op::CmpFlags(x) => {
                temp = flags(B::Sub, get(x.lhs)?, get(x.rhs)?, x.size, arch)?;
                temp
            }
            Op::AluFlags(x) => {
                temp = flags(x.op, get(x.lhs)?, get(x.rhs)?, x.size, arch)?;
                temp
            }
            Op::AluFlagsPreserveCarry(x) => {
                temp = (flags(x.op, get(x.lhs)?, get(x.rhs)?, x.size, arch)? & !CF) | (arch & CF);
                temp
            }
            Op::StoreRflagsFromNzcv(_) => {
                arch = (arch & !FLAGS) | (temp & FLAGS);
                continue;
            }
            Op::CondJumpRel(x) => {
                pc = if condition(x.cc, temp) {
                    x.target_guest_pc
                } else {
                    x.fallthrough_guest_pc
                };
                continue;
            }
            Op::JumpReg(x) => {
                pc = get(x.target)?;
                continue;
            }
            Op::JumpRel(x) => {
                pc = x.target_guest_pc;
                continue;
            }
            Op::CallReg(x) if store.is_none() => {
                let target = get(x.target)?;
                gpr[RSP] = gpr[RSP].wrapping_sub(8);
                store = Some(Write(gpr[RSP], x.return_guest_pc, Size::I64));
                pc = target;
                continue;
            }
            Op::CallRel(x) if store.is_none() => {
                gpr[RSP] = gpr[RSP].wrapping_sub(8);
                store = Some(Write(gpr[RSP], x.return_guest_pc, Size::I64));
                pc = x.target_guest_pc;
                continue;
            }
            Op::Return(_) if store.is_none() => {
                pc = read(m, gpr[RSP], Size::I64)?;
                gpr[RSP] = gpr[RSP].wrapping_add(8);
                continue;
            }
            _ => return Err(Error::Unsupported),
        };
        if let Some(id) = stmt.result {
            *values.get_mut(id as usize).ok_or(Error::Unsupported)? = Some(value);
        }
    }
    if let Some((size, is_signed)) = entry.pair_product {
        // The IR already committed both halves locally. For IMUL, overflow
        // means the high half differs from the sign extension of the low half.
        let high = if size == Size::I8 {
            gpr[0] >> 8
        } else {
            gpr[2]
        } & size.mask();
        let expected = if is_signed && signed(gpr[0], size) < 0 {
            size.mask()
        } else {
            0
        };
        arch = (arch & !(CF | OF)) | if high != expected { CF | OF } else { 0 };
    }
    canonical(pc)?;
    if let Some(Write(addr, v, size)) = store {
        m.store(
            addr,
            &v.to_le_bytes()[..size.bit_width() as usize / 8],
            m.control.cpl,
        )?;
    }
    m.frame.gpr = gpr;
    m.frame.rflags = arch & !(1 << 16);
    m.frame.cf = arch & 1;
    m.rip = pc;
    m.control.after_ordinary();
    Ok(())
}

// The scalar dispatch path runs only with CS.L set. Never use the cache
// until the current MMU has granted fetch access to every matching byte.
struct Cached {
    pc: u64,
    code: [u8; 15],
    ir: Decoded,
    native: bool,
    short: bool,
    read_for_write: bool,
    xmm: bool,
    fence: Option<prisma_ir::FenceKind>,
    pair_product: Option<(Size, bool)>,
}

#[derive(Default)]
pub(super) struct DecodeCache {
    slots: super::jit::Slots<std::rc::Rc<Cached>, 2048>,
    pub(super) hits: u64,
}

pub(super) fn cached_step(m: &mut Machine, t: &mut Translator) -> Result<Option<Step>> {
    let pc = m.rip;
    let Some(entry) = m.decoded.slots.find(pc, |e| e.pc == pc).cloned() else {
        return Ok(None);
    };
    if !m.matches_instruction(pc, &entry.code[..entry.ir.bytes_consumed])? {
        return Ok(None);
    }
    m.decoded.hits = m.decoded.hits.saturating_add(1);
    run_entry(m, t, &entry).map(Some)
}

// Called after a miss, once the system decoder has classified this opcode.
pub(super) fn step(m: &mut Machine, t: &mut Translator) -> Result<Step> {
    use std::rc::Rc;
    let pc = m.rip;
    let (code, ir) = fetch(m)?;
    if matches!(code[0], 0x64 | 0x65)
        && !ir.stmts.iter().any(|s| matches!(s.op, Op::LoadSegBase(_)))
    {
        return Err(Error::Unsupported);
    }
    let bytes = &code[..ir.bytes_consumed];
    let native = jit_safe(bytes, m.rip);
    // Cache the access kind, never the address, value or permissions.
    let read_for_write =
        inc_dec_memory(bytes) || bit_update_memory(bytes) || alu_update_memory(bytes);
    // Take the width from the decoded accumulator read, including 66 and REX.W.
    let pair_product = if let Some(is_signed) = pair_mul_signed(bytes) {
        match ir.stmts.first().map(|s| &s.op) {
            Some(Op::LoadReg(x)) if x.reg == prisma_ir::Gpr::Rax => Some((x.size, is_signed)),
            _ => return Err(Error::Unsupported),
        }
    } else {
        None
    };
    let entry = Rc::new(Cached {
        short: short_frame(&ir),
        xmm: super::simd::xmm(bytes),
        fence: ir.stmts.first().and_then(|stmt| {
            if let Op::Fence(f) = &stmt.op {
                Some(f.kind)
            } else {
                None
            }
        }),
        pair_product,
        pc: m.rip,
        code,
        ir,
        native,
        read_for_write,
    });
    if m.control.paging.mode == super::mmu::Mode::Long64 {
        *m.decoded.slots.select(pc, |e| e.pc == pc) = Some(Rc::clone(&entry));
    }
    run_entry(m, t, &entry)
}

fn run_entry(m: &mut Machine, t: &mut Translator, entry: &Cached) -> Result<Step> {
    let bytes = &entry.code[..entry.ir.bytes_consumed];
    #[cfg(test)]
    if entry.fence.is_some() && m.profile != super::mmu::Profile::Current {
        return Err(Error::InvalidOpcode);
    }
    if entry.xmm {
        super::simd::check(m)?;
    }
    let step = if entry.native && !m.reference() {
        super::cpu::execute(m, t, bytes)?;
        Step::Translated
    } else {
        if entry.xmm {
            super::simd::interpret(m, bytes, &entry.ir)?;
        } else {
            interpret(m, entry)?;
        }
        Step::System
    };
    if let Some(kind) = entry.fence {
        m.first_fence.get_or_insert((entry.pc, kind));
        m.fences += 1;
    }
    Ok(step)
}

fn shift(m: &mut Machine, reg: usize, kind: u8, count: u8, size: Size, high: bool) -> Result<()> {
    let bits = size.bit_width();
    let offset = if high { 8 } else { 0 };
    let a = (m.frame.gpr[reg] >> offset) & size.mask();
    let keep = if bits < 32 {
        m.frame.gpr[reg] & !(size.mask() << offset)
    } else {
        0
    };
    let (r, flags) = shifted(a, kind, count, size, m.frame.rflags)?;
    m.frame.gpr[reg] = keep | (r << offset);
    m.frame.rflags = flags;
    m.frame.cf = flags & CF;
    Ok(())
}

fn shifted(a: u64, kind: u8, count: u8, size: Size, prior: u64) -> Result<(u64, u64)> {
    let bits = size.bit_width();
    let n = u32::from(count) & if bits == 64 { 63 } else { 31 };
    if n == 0 {
        return Ok((a, prior));
    }
    if kind <= 1 {
        let left = if kind == 0 {
            n % bits
        } else {
            (bits - n % bits) % bits
        };
        let r = ((a << left) | (a >> ((bits - left) % bits))) & size.mask();
        let msb = r >> (bits - 1);
        let carry = if kind == 0 { r & 1 } else { msb };
        let mut flags = (prior & !CF) | carry;
        if n == 1 {
            let other = if kind == 0 {
                carry
            } else {
                (r >> (bits - 2)) & 1
            };
            flags = (flags & !OF) | ((msb ^ other) << 11);
        }
        return Ok((r, flags));
    }
    let op = match kind {
        4 => B::Shl,
        5 => B::Shr,
        7 => B::Sar,
        _ => return Err(Error::Unsupported),
    };
    let r = binary(op, a, n.into(), size)?;
    let carry = match kind {
        4 if n <= bits => a >> (bits - n),
        4 => 0,
        7 => (signed(a, size) >> (n - 1)) as u64,
        _ => a >> (n - 1),
    } & 1;
    let overflow = if n == 1 {
        match kind {
            4 => (r >> (bits - 1)) ^ carry,
            5 => a >> (bits - 1),
            _ => 0,
        }
    } else {
        0
    };
    Ok((
        r,
        (prior & !FLAGS) | status(r, size) | carry | (overflow << 11),
    ))
}

fn double_shift(m: &mut Machine, code: &[u8]) -> Result<u64> {
    use prisma_decoder::ShiftTarget;
    use prisma_ir::SegmentReg;
    let d = prisma_decoder::system_double_shift64(code, m.rip, &m.frame.gpr)
        .map_err(|_| Error::Unsupported)?;
    let bits = d.size.bit_width();
    let n = u32::from(d.count) & if bits == 64 { 63 } else { 31 };
    // Intel leaves 17..31 undefined for a 16-bit operand.
    if n > bits {
        return Err(Error::Unsupported);
    }
    let width = bits as usize / 8;
    let mask = d.size.mask();
    let src = m.frame.gpr[d.source as usize] & mask;
    let (old, address) = match d.destination {
        ShiftTarget::Register(r) => (m.frame.gpr[r as usize], None),
        ShiftTarget::Memory { offset, segment } => {
            let base = match segment {
                None => 0,
                Some(SegmentReg::Fs) => m.frame.fs_base,
                Some(SegmentReg::Gs) => m.frame.gs_base,
                _ => return Err(Error::Unsupported),
            };
            let addr = base.wrapping_add(offset);
            (m.read_for_write(addr, width)?, Some(addr))
        }
    };
    let a = old & mask;
    let mut flags = m.frame.rflags;
    let value = if n == 0 {
        a
    } else {
        let (result, carry) = if d.right {
            ((a >> n) | (src << (bits - n)), a >> (n - 1))
        } else {
            ((a << n) | (src >> (bits - n)), a >> (bits - n))
        };
        let r = result & mask;
        flags = (flags & !(CF | SF | ZF | PF)) | status(r, d.size) | (carry & CF);
        if n == 1 {
            flags = (flags & !OF) | (((r ^ a) >> (bits - 1)) << 11);
        }
        r
    };
    if let Some(addr) = address {
        m.store(addr, &value.to_le_bytes()[..width], m.control.cpl)?;
    } else if let ShiftTarget::Register(r) = d.destination {
        let keep = if bits == 16 { old & !mask } else { 0 };
        m.frame.gpr[r as usize] = keep | value;
    }
    m.frame.rflags = flags;
    m.frame.cf = flags & CF;
    Ok(d.bytes_consumed as u64)
}

fn shift_memory(m: &mut Machine, code: &[u8]) -> Result<u64> {
    use prisma_ir::SegmentReg;
    let d = prisma_decoder::system_shift_memory64(code, m.rip, &m.frame.gpr)
        .map_err(|_| Error::Unsupported)?;
    let base = match d.segment {
        None => 0,
        Some(SegmentReg::Fs) => m.frame.fs_base,
        Some(SegmentReg::Gs) => m.frame.gs_base,
        _ => return Err(Error::Unsupported),
    };
    let addr = base.wrapping_add(d.offset);
    let width = d.size.bit_width() as usize / 8;
    let a = m.read_for_write(addr, width)?;
    let (r, flags) = shifted(a, d.kind, d.count, d.size, m.frame.rflags)?;
    m.store(addr, &r.to_le_bytes()[..width], m.control.cpl)?;
    m.frame.rflags = flags;
    m.frame.cf = flags & CF;
    Ok(d.bytes_consumed as u64)
}
fn string_element(m: &mut Machine, op: u8, size: Size) -> Result<()> {
    use prisma_runtime::executor::gpr::{RDI, RSI};
    let width = size.bit_width() as usize / 8;
    let delta = if m.frame.rflags & 1024 != 0 {
        -(width as i64)
    } else {
        width as i64
    };
    let copy = matches!(op, 0xa4 | 0xa5);
    let source = m.frame.gpr[RSI];
    let dest = m.frame.gpr[RDI];
    let value = if copy {
        read(m, source, size)?
    } else {
        m.frame.gpr[0]
    };
    m.store(dest, &value.to_le_bytes()[..width], m.control.cpl)?;
    if copy {
        m.frame.gpr[RSI] = source.wrapping_add_signed(delta);
    }
    m.frame.gpr[RDI] = dest.wrapping_add_signed(delta);
    Ok(())
}

fn compare_bytes(m: &mut Machine) -> Result<()> {
    use prisma_runtime::executor::gpr::{RCX, RDI, RSI};
    let delta = if m.frame.rflags & 1024 != 0 { -1 } else { 1 };
    // On a fault REPE CMPS restores the original flags but retains index progress.
    while m.frame.gpr[RCX] != 0 {
        let src = m.frame.gpr[RSI];
        let dst = m.frame.gpr[RDI];
        let lhs = read(m, src, Size::I8)?;
        let rhs = read(m, dst, Size::I8)?;
        m.frame.gpr[RSI] = src.wrapping_add_signed(delta);
        m.frame.gpr[RDI] = dst.wrapping_add_signed(delta);
        m.frame.gpr[RCX] -= 1;
        if lhs != rhs || m.frame.gpr[RCX] == 0 {
            let status = flags(B::Sub, lhs, rhs, Size::I8, m.frame.rflags)?;
            m.frame.rflags = (m.frame.rflags & !FLAGS) | status;
            m.frame.cf = status & CF;
            break;
        }
    }
    Ok(())
}

// Retire a string instruction element by element. A fault leaves RSI, RDI
// and RCX pointing at the first uncommitted element for the retry.
pub(super) fn repeat(m: &mut Machine) -> Result<()> {
    use prisma_runtime::executor::gpr::RCX;
    // The operand-size and REP prefixes can occur in either order.
    let second = match m.fetch::<2>(m.rip)? {
        [0x66, 0xf3] => 0x66,
        [0xf3, byte] => byte,
        _ => return Err(Error::Unsupported),
    };
    if second == 15
        || (matches!(second, 0x40..=0x4f) && m.fetch::<1>(m.rip.wrapping_add(2))? == [15])
    {
        // This CPU exposes neither BMI1 nor ABM, so F3 is ignored on BSF and BSR.
        let prefix = u64::from(second != 15);
        let pc = m.rip.wrapping_add(1 + prefix);
        let [op] = m.fetch::<1>(pc.wrapping_add(1))?;
        if op == 0x1e {
            let [mr] = m.fetch::<1>(pc.wrapping_add(2))?;
            // No CET in this vCPU. RDSSPD/Q leaves even the upper half of
            // its destination untouched. Require /1 and register addressing.
            let rdssp = matches!(mr, 0xc8..=0xcf);
            let endbr = prefix == 0 && matches!(mr, 0xfa | 0xfb);
            if !rdssp && !endbr {
                return Err(Error::Unsupported);
            }
            m.rip = m.rip.wrapping_add(4 + prefix);
            m.control.after_ordinary();
            m.frame.rflags &= !(1 << 16);
            return Ok(());
        }
        if !matches!(op, 0xbc | 0xbd) {
            return Err(Error::Unsupported);
        }
        let [mr] = m.fetch::<1>(pc.wrapping_add(2))?;
        let bytes = [second, 15, op, mr];
        let len = if mr < 0xc0 {
            scan_memory(m)?
        } else {
            1 + special_op(m, &bytes[1 - prefix as usize..])?.ok_or(Error::Unsupported)?
        };
        m.rip = m.rip.wrapping_add(len);
        m.control.after_ordinary();
        m.frame.rflags &= !(1 << 16);
        return Ok(());
    }
    let (op, len, size) = match second {
        0xa4 | 0xa6 | 0xaa => (second, 2, Size::I8),
        0xa5 | 0xab => (second, 2, Size::I32),
        0x48 | 0x66 => {
            let op = m.fetch::<1>(m.rip.wrapping_add(2))?[0];
            let size = match op {
                0xa4 | 0xaa => Size::I8,
                0xa5 | 0xab if second == 0x48 => Size::I64,
                0xa5 | 0xab => Size::I16,
                _ => return Err(Error::Unsupported),
            };
            (op, 3, size)
        }
        _ => return Err(Error::Unsupported),
    };

    // The first PT_LOAD alone copies 4,200,148 qwords. Keep REP bounded
    // to at most 64 MiB without bypassing per-element fault semantics.
    if m.frame.gpr[RCX] > 8_388_608 {
        return Err(Error::Limit);
    }
    if op == 0xa6 {
        compare_bytes(m)?;
    } else {
        while m.frame.gpr[RCX] != 0 {
            string_element(m, op, size)?;
            m.frame.gpr[RCX] -= 1;
        }
    }
    m.rip = m.rip.wrapping_add(len);
    m.control.after_ordinary();
    m.frame.rflags &= !(1 << 16);
    Ok(())
}
fn check(f: u64, cc: u8) -> bool {
    let positive = match (cc >> 1) & 7 {
        0 => f & OF != 0,
        1 => f & CF != 0,
        2 => f & ZF != 0,
        3 => f & (CF | ZF) != 0,
        4 => f & SF != 0,
        5 => f & PF != 0,
        6 => condition(C::Slt, f),
        _ => condition(C::Sle, f),
    };
    positive ^ (cc & 1 != 0)
}
fn scan_memory(m: &mut Machine) -> Result<u64> {
    use prisma_ir::SegmentReg;
    // Fetch only the instruction bytes requested by the addressing decoder.
    let mut bytes = [0; 15];
    let mut n = 0;
    let scan = loop {
        bytes[n] = m.fetch::<1>(m.rip.wrapping_add(n as u64))?[0];
        n += 1;
        match prisma_decoder::system_scan_memory64(&bytes[..n], m.rip, &m.frame.gpr) {
            Ok(scan) => break scan,
            Err(DecodeError::Truncated) if n < bytes.len() => continue,
            Err(_) => return Err(Error::Unsupported),
        }
    };
    let base = match scan.segment {
        None => 0,
        Some(SegmentReg::Fs) => m.frame.fs_base,
        Some(SegmentReg::Gs) => m.frame.gs_base,
        _ => return Err(Error::Unsupported),
    };
    let src = read(m, base.wrapping_add(scan.offset), scan.size)?;
    commit_scan(m, scan.destination as usize, scan.reverse, scan.size, src);
    Ok(scan.bytes_consumed as u64)
}

fn commit_scan(m: &mut Machine, dest: usize, reverse: bool, size: Size, src: u64) {
    if src == 0 {
        m.frame.rflags |= ZF;
        return;
    }
    m.frame.rflags &= !ZF;
    let index = if reverse {
        63 - src.leading_zeros()
    } else {
        src.trailing_zeros()
    };
    let high = if size == Size::I16 {
        m.frame.gpr[dest] & !0xffff
    } else {
        0
    };
    m.frame.gpr[dest] = high | u64::from(index);
}

fn divide(m: &mut Machine, code: &[u8]) -> Result<u64> {
    use prisma_decoder::Divisor;
    use prisma_ir::SegmentReg;
    let d = prisma_decoder::system_division64(code, m.rip, &m.frame.gpr)
        .map_err(|_| Error::Unsupported)?;
    let source = match d.divisor {
        Divisor::Register { reg, legacy_bytes } => {
            let (index, shift) = byte_index(legacy_bytes, reg as usize, d.size);
            m.frame.gpr[index] >> shift
        }
        Divisor::Memory { offset, segment } => {
            let base = match segment {
                None => 0,
                Some(SegmentReg::Fs) => m.frame.fs_base,
                Some(SegmentReg::Gs) => m.frame.gs_base,
                _ => return Err(Error::Unsupported),
            };
            read(m, base.wrapping_add(offset), d.size)?
        }
    };
    // A fault on any source byte takes precedence over a divide exception.
    let bits = d.size.bit_width();
    let mask = u128::from(d.size.mask());
    let divisor = u128::from(source) & mask;
    let a = m.frame.gpr[0];
    let high = if d.size == Size::I8 {
        a >> 8
    } else {
        m.frame.gpr[2]
    };
    let dividend = ((u128::from(high) & mask) << bits) | (u128::from(a) & mask);
    let (q, r) = if d.signed {
        let sign_extend = |n: u128, width: u32| ((n << (128 - width)) as i128) >> (128 - width);
        let lhs = sign_extend(dividend, bits * 2);
        let rhs = sign_extend(divisor, bits);
        let q = lhs.checked_div(rhs).ok_or(Error::Divide)?;
        if sign_extend(q as u128, bits) != q {
            return Err(Error::Divide);
        }
        (q as u128 & mask, (lhs % rhs) as u128 & mask)
    } else {
        let q = dividend.checked_div(divisor).ok_or(Error::Divide)?;
        if q > mask {
            return Err(Error::Divide);
        }
        (q, dividend % divisor)
    };
    if d.size == Size::I8 {
        m.frame.gpr[0] = (a & !0xffff) | ((r as u64) << 8) | q as u64;
    } else {
        let keep = if d.size == Size::I16 { !0xffff } else { 0 };
        m.frame.gpr[0] = (a & keep) | q as u64;
        m.frame.gpr[2] = (m.frame.gpr[2] & keep) | r as u64;
    }
    Ok(d.bytes_consumed as u64)
}

// Long-mode operations outside the general IR interpreter.
pub(super) fn special_op(m: &mut Machine, code: &[u8]) -> Result<Option<u64>> {
    // Compilers can finish REP STOSQ with a single STOSD and STOSW.
    if let [op @ (0xa4 | 0xa5 | 0xaa | 0xab), ..]
    | [0x66 | 0x40..=0x4f, op @ (0xa4 | 0xa5 | 0xaa | 0xab), ..] = code
    {
        let size = match (*op, code[0]) {
            (0xa4 | 0xaa, _) => Size::I8,
            (_, 0x66) => Size::I16,
            (_, 0x48..=0x4f) => Size::I64,
            _ => Size::I32,
        };
        string_element(m, *op, size)?;
        return Ok(Some(if code[0] == *op { 1 } else { 2 }));
    }
    if matches!(operands(code), [15, 0xa4 | 0xa5 | 0xac | 0xad, ..]) {
        return double_shift(m, code).map(Some);
    }
    if matches!(operands(code), [15, 0xbc | 0xbd, 0..=0xbf, ..]) {
        return scan_memory(m).map(Some);
    }
    if matches!(operands(code), [0xc0 | 0xc1 | 0xd0..=0xd3, 0..=0xbf, ..]) {
        return shift_memory(m, code).map(Some);
    }
    if matches!(operands(code),[0xf6|0xf7,mr,..] if mr&0x30==0x30) {
        return divide(m, code).map(Some);
    }
    let word = matches!(
        code,
        [0x66, 0xc1 | 0xd1 | 0xd3, ..] | [0x66, 0x40..=0x4f, 0xc1 | 0xd1 | 0xd3, ..]
    );
    let (rex, body) = match &code[usize::from(word)..] {
        [r @ 0x40..=0x4f, tail @ ..] => (*r, tail),
        other => (0, other),
    };
    let wide = rex & 8 != 0;
    let rm = |mr: u8| usize::from((mr & 7) | ((rex & 1) << 3));
    let n = match body {
        [0x66, op @ (0x98 | 0x99), ..] if rex == 0 => {
            let ax = m.frame.gpr[0] as i16;
            let (dst, value) = if *op == 0x98 {
                (0, ax as i8 as i16)
            } else {
                (2, ax >> 15)
            };
            m.frame.gpr[dst] = (m.frame.gpr[dst] & !0xffff) | u64::from(value as u16);
            2
        }
        [0x98, ..] => {
            let a = m.frame.gpr[0];
            m.frame.gpr[0] = if wide {
                a as i32 as u64
            } else {
                u64::from(a as i16 as u32)
            };
            1
        }
        [0x99, ..] => {
            let a = m.frame.gpr[0];
            m.frame.gpr[2] = if wide {
                (a as i64 >> 63) as u64
            } else {
                u64::from((a as i32 >> 31) as u32)
            };
            1
        }
        [15, op @ (0xbc | 0xbd), mr @ 0xc0..=0xff, ..] => {
            let dest = usize::from(((mr >> 3) & 7) | ((rex & 4) << 1));
            let src = m.frame.gpr[rm(*mr)] & if wide { u64::MAX } else { 0xffff_ffff };
            commit_scan(
                m,
                dest,
                *op == 0xbd,
                if wide { Size::I64 } else { Size::I32 },
                src,
            );
            3
        }
        [15, 0xaf, mr @ 0xc0..=0xff, ..] => {
            let size = if wide { Size::I64 } else { Size::I32 };
            let dst = usize::from(((mr >> 3) & 7) | ((rex & 4) << 1));
            let product = i128::from(signed(m.frame.gpr[dst], size))
                * i128::from(signed(m.frame.gpr[rm(*mr)], size));
            let result = product as u64 & size.mask();
            let overflow = product != i128::from(signed(result, size));
            m.frame.gpr[dst] = result;
            m.frame.cf = u64::from(overflow);
            m.frame.rflags = (m.frame.rflags & !(CF | OF)) | if overflow { CF | OF } else { 0 };
            3
        }
        [op @ (0x11 | 0x13 | 0x19 | 0x1b), mr @ 0xc0..=0xff, ..] => {
            let reg = usize::from(((mr >> 3) & 7) | ((rex & 4) << 1));
            let (dst, src) = if op & 2 == 0 {
                (rm(*mr), reg)
            } else {
                (reg, rm(*mr))
            };
            carry(m, wide, dst, m.frame.gpr[src], op & 8 != 0);
            2
        }
        [0x83, mr @ 0xd0..=0xdf, imm, ..] => {
            carry(m, wide, rm(*mr), i64::from(*imm as i8) as u64, mr & 8 != 0);
            3
        }

        [op @ (0xc0 | 0xc1 | 0xd0..=0xd3), mr @ 0xc0..=0xff, rest @ ..] => {
            let count = match *op {
                0xc0 | 0xc1 => *rest.first().ok_or(Error::Unsupported)?,
                0xd0 | 0xd1 => 1,
                _ => m.frame.gpr[1] as u8,
            };
            let which = (*mr >> 3) & 7;
            if !matches!(which, 0 | 1 | 4 | 5 | 7) {
                return Err(Error::Unsupported);
            }
            let byte = op & 1 == 0;
            let high = byte && rex == 0 && mr & 4 != 0;
            let reg = if high { usize::from(mr & 3) } else { rm(*mr) };
            let size = if byte {
                Size::I8
            } else if wide {
                Size::I64
            } else if word {
                Size::I16
            } else {
                Size::I32
            };
            shift(m, reg, which, count, size, high)?;
            2 + u64::from(*op == 0xc1 || *op == 0xc0)
        }
        [15, cc @ 0x90..=0x9f, mr @ 0xc0..=0xff, ..] => {
            let bit = u64::from(check(m.frame.rflags, *cc));
            let high = rex == 0 && mr & 4 != 0;
            let shift = if high { 8 } else { 0 };
            let reg = if high { usize::from(mr & 3) } else { rm(*mr) };
            let target = &mut m.frame.gpr[reg];
            *target = (*target & !(255 << shift)) | (bit << shift);
            3
        }
        [15, cc @ 0x40..=0x4f, mr @ 0xc0..=0xff, ..] => {
            let dest = usize::from(((mr >> 3) & 7) | ((rex & 4) << 1));
            let value = if check(m.frame.rflags, *cc) {
                m.frame.gpr[rm(*mr)]
            } else {
                m.frame.gpr[dest]
            };
            m.frame.gpr[dest] = if wide { value } else { value & 0xffff_ffff };
            3
        }
        _ => return Ok(None),
    };
    Ok(Some(n + u64::from(rex != 0) + u64::from(word)))
}

fn carry(m: &mut Machine, wide: bool, dst: usize, src: u64, sub: bool) {
    let size = if wide { Size::I64 } else { Size::I32 };
    let mask = size.mask();
    let a = m.frame.gpr[dst] & mask;
    let b = src & mask;
    let c = m.frame.rflags & CF;

    let sign = 1 << (size.bit_width() - 1);
    let (r, carry, ov) = if sub {
        let r = a.wrapping_sub(b).wrapping_sub(c) & mask;
        (
            r,
            a < b || (a == b && c != 0),
            (a ^ b) & (a ^ r) & sign != 0,
        )
    } else {
        let sum = u128::from(a) + u128::from(b) + u128::from(c);
        let r = sum as u64 & mask;
        (r, sum > u128::from(mask), !(a ^ b) & (a ^ r) & sign != 0)
    };
    m.frame.gpr[dst] = r;
    m.frame.cf = u64::from(carry);
    m.frame.rflags = (m.frame.rflags & !FLAGS)
        | status(r, size)
        | m.frame.cf
        | ((a ^ b ^ r) & AF)
        | (u64::from(ov) << 11);
}

#[test]
fn scalar_sparse_ssa_ids_respect_frame_bounds_and_clear_values() {
    use prisma_ir::{Constant, Gpr, Stmt, StoreReg};
    let mut m = Machine::new(4096);
    for (dst, src) in [
        (0, 0),
        (15, 15),
        (16, 16),
        (127, 127),
        (128, 128),
        (0, 127),
        (16, 15),
        (1, 0),
    ] {
        let ir = Decoded {
            bytes_consumed: 5,
            stmts: vec![
                Stmt::new(
                    Some(dst),
                    Op::Constant(Constant {
                        value: 42,
                        size: Size::I32,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: src,
                        size: Size::I32,
                    }),
                ),
            ],
        };
        let entry = Cached {
            pc: 0,
            code: [0; 15],
            short: short_frame(&ir),
            ir,
            native: false,
            read_for_write: false,
            xmm: false,
            fence: None,
            pair_product: None,
        };
        assert_eq!(entry.short, dst < 16);
        m.rip = 0;
        m.frame.gpr[0] = 7;
        let result = interpret(&mut m, &entry);
        if dst == src && dst < 128 {
            assert_eq!(result, Ok(()));
            assert_eq!((m.rip, m.frame.gpr[0]), (5, 42));
        } else {
            assert_eq!(result, Err(Error::Unsupported));
            assert_eq!((m.rip, m.frame.gpr[0]), (0, 7));
        }
    }
}
