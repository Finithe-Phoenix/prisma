//! Reference execution of the fixed-width XMM operations admitted by the system CPU.
use super::control::Fault;
use super::events::{canonical, Error, Machine};
use prisma_decoder::Decoded;
mod fp32;
mod fp64;
use prisma_ir::{FenceKind, FpSize, Op, OpSize, Ref, VecBinOpKind, VecCmpKind, VecLane};

pub(super) fn xmm(code: &[u8]) -> bool {
    if matches!(
        code,
        [0x66, 0x48..=0x4f, 15, 0x12 | 0x16 | 0x6e | 0x7e | 0xd6, ..]
    ) {
        return true;
    }
    if matches!(
        code,
        [0xf3, 0x48..=0x4f, 15, 0x7e, ..] | [0x48..=0x4f, 15, 0x12 | 0x16, ..]
    ) {
        return true;
    }
    let (prefix, body) = match code {
        [p @ (0x66 | 0xf2 | 0xf3), tail @ ..] => (*p, tail),
        _ => (0, code),
    };
    let body = match body {
        [0x40..=0x47, tail @ ..] => tail,
        _ => body,
    };
    matches!(
        (prefix, body),
        (0, [15, 0x10 | 0x11 | 0x12 | 0x16 | 0x28 | 0x29 | 0x54..=0x57 | 0xc6, ..])
            | (0x66, [15, 0x10 | 0x11 | 0x12 | 0x16 | 0x28 | 0x29 | 0x54..=0x57 | 0x64..=0x66 | 0x72..=0x76 | 0xc6 | 0xd4 | 0xf8..=0xfd | 0xd7 | 0xda | 0xdb | 0xde | 0xdf | 0xe7 | 0xeb | 0xef | 0xfe | 0x6f | 0x7f | 0x6e | 0x7e | 0xd6 | 0x60..=0x62 | 0x68..=0x6a | 0x6c | 0x6d, ..])
            | (0xf2 | 0xf3, [15, 0x10 | 0x11 | 0xc2, ..])
            | (0, [15, 0x2e|0x2f,..])
            | (0xf3,[15,0x2a|0x2c|0x58|0x59|0x5c|0x5e,..])
            | (0xf3,[0x48..=0x4f,15,0x2a|0x2c,..])
            | (0xf2, [15, 0x2a | 0x2c | 0x58 | 0x59 | 0x5c | 0x5e, ..])
            | (0xf2, [0x48..=0x4f, 15, 0x2a | 0x2c, ..])
            | (0x66, [15, 0x2e | 0x2f, ..])
            | (0x66 | 0xf2 | 0xf3, [15, 0x70, ..])
            | (0xf3, [15, 0x6f | 0x7f | 0x7e, ..])
    )
}

pub(super) fn check(m: &Machine) -> Result<(), Error> {
    #[cfg(test)]
    if m.profile != super::mmu::Profile::Current {
        return Err(Error::InvalidOpcode);
    }
    let cr0 = m.control.paging.read(0);
    if cr0 & 4 != 0 || m.control.paging.read(4) & (1 << 9) == 0 {
        return Err(Error::InvalidOpcode);
    }
    if cr0 & 8 != 0 {
        return Err(Error::DeviceUnavailable);
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Value {
    Scalar(u64),
    Vector([u8; 16]),
}

fn fp_word(value: [u8; 16], size: FpSize) -> Result<u64, Error> {
    let bits = u128::from_le_bytes(value);
    match size {
        FpSize::F32 => fp32::widen(bits as u32),
        FpSize::F64 => Ok(bits as u64),
    }
}

fn low(value: u64, size: OpSize) -> Result<u64, Error> {
    match size {
        OpSize::I32 => Ok(value & 0xffff_ffff),
        OpSize::I64 => Ok(value),
        _ => Err(Error::Unsupported),
    }
}

fn unpack(a: [u8; 16], b: [u8; 16], lane: VecLane, high: bool) -> [u8; 16] {
    let width = match lane {
        VecLane::B16 => 1,
        VecLane::H8 => 2,
        VecLane::S4 => 4,
        VecLane::D2 => 8,
    };
    let base = if high { 8 } else { 0 };
    std::array::from_fn(|i| {
        let src = if (i / width) % 2 == 0 { &a } else { &b };
        src[base + i / (2 * width) * width + i % width]
    })
}

fn compare<const N: usize, T: Ord>(
    a: [u8; 16],
    b: [u8; 16],
    kind: VecCmpKind,
    signed: fn([u8; N]) -> T,
) -> [u8; 16] {
    let mut out = [0; 16];
    let lhs = a.as_chunks::<N>().0;
    let rhs = b.as_chunks::<N>().0;
    for (i, lane) in out.as_chunks_mut::<N>().0.iter_mut().enumerate() {
        let yes = match kind {
            VecCmpKind::Eq => lhs[i] == rhs[i],
            VecCmpKind::Gt => signed(lhs[i]) > signed(rhs[i]),
        };
        if yes {
            lane.fill(0xff);
        }
    }
    out
}

// Keep vector scratch off the common scalar path. All stores are terminal.
#[inline(never)]
pub(super) fn interpret(m: &mut Machine, code: &[u8], d: &Decoded) -> Result<(), Error> {
    let pc = canonical(m.rip.wrapping_add(d.bytes_consumed as u64))?;
    let aligned = !matches!(
        code,
        [0xf3, 15, 0x6f | 0x7f, ..] | [0xf3, 0x40..=0x47, 15, 0x6f | 0x7f, ..]
    ) && !matches!(super::scalar::operands(code), [15, 0x10 | 0x11, ..]);
    let mut values = [None; 16];
    let mut inexact = false;
    let default_fp = m.fpu.mxcsr & !0x3f == 0x1f80;
    for (number, stmt) in d.stmts.iter().enumerate() {
        let get = |id: Ref| {
            values
                .get(id as usize)
                .copied()
                .flatten()
                .ok_or(Error::Unsupported)
        };
        let word = |id| match get(id)? {
            Value::Scalar(v) => Ok(v),
            _ => Err(Error::Unsupported),
        };
        let vec = |id| match get(id)? {
            Value::Vector(v) => Ok(v),
            _ => Err(Error::Unsupported),
        };
        let address = |id, width: u64| {
            let addr = word(id)?;
            if (width == 16 && aligned && addr & 15 != 0)
                || canonical(addr).is_err()
                || addr
                    .checked_add(width - 1)
                    .is_none_or(|end| canonical(end).is_err())
            {
                return Err(Error::Control(Fault::Protection));
            }
            Ok(addr)
        };
        let last = number + 1 == d.stmts.len();
        let value = match &stmt.op {
            Op::Constant(x) if x.size == OpSize::I64 => Value::Scalar(x.value),
            Op::LoadReg(x) => Value::Scalar(low(m.frame.gpr[x.reg as usize], x.size)?),
            Op::LoadMem(x) => Value::Scalar(match x.size {
                OpSize::I32 => u64::from(u32::from_le_bytes(
                    m.load(address(x.addr, 4)?, m.control.cpl)?,
                )),
                OpSize::I64 => u64::from_le_bytes(m.load(address(x.addr, 8)?, m.control.cpl)?),
                _ => return Err(Error::Unsupported),
            }),
            Op::XmmFromGpr(x) => {
                Value::Vector(u128::from(low(word(x.value)?, x.size)?).to_le_bytes())
            }
            Op::GprFromXmm(x) => {
                Value::Scalar(low(u128::from_le_bytes(vec(x.value)?) as u64, x.size)?)
            }
            Op::IntToFpScalar(x) if default_fp => {
                // Legacy CVTSI2SD merges with the old destination, unlike MOVSD m64.
                let Op::StoreVecReg(dst) = &d.stmts.last().ok_or(Error::Unsupported)?.op else {
                    return Err(Error::Unsupported);
                };
                let mut out = m
                    .frame
                    .xmm(dst.xmm_index as usize)
                    .ok_or(Error::Unsupported)?;
                let input = word(x.value)?;
                match x.fp_size {
                    FpSize::F32 => {
                        let (bits, lost) = fp32::from_signed(input, x.int_size)?;
                        inexact |= lost;
                        out[..4].copy_from_slice(&bits.to_le_bytes());
                    }
                    FpSize::F64 => {
                        let (bits, lost) = fp64::from_signed(input, x.int_size)?;
                        inexact |= lost;
                        out[..8].copy_from_slice(&bits.to_le_bytes());
                    }
                }
                Value::Vector(out)
            }
            Op::FpToIntScalar(x) if default_fp => {
                let (bits, lost) = fp64::truncate(fp_word(vec(x.value)?, x.fp_size)?, x.int_size)?;
                inexact |= lost;
                Value::Scalar(bits)
            }
            Op::VecFpScalarBinOp(x) if default_fp && x.size == FpSize::F32 => {
                let mut out = vec(x.lhs)?;
                let (bits, lost) = fp32::arithmetic(
                    x.op,
                    u128::from_le_bytes(out) as u32,
                    u128::from_le_bytes(vec(x.rhs)?) as u32,
                )?;
                inexact |= lost;
                out[..4].copy_from_slice(&bits.to_le_bytes());
                Value::Vector(out)
            }
            Op::VecFpScalarBinOp(x) if default_fp && x.size == FpSize::F64 => {
                let mut out = vec(x.lhs)?;
                let (bits, lost) = fp64::arithmetic(
                    x.op,
                    u128::from_le_bytes(out) as u64,
                    u128::from_le_bytes(vec(x.rhs)?) as u64,
                )?;
                inexact |= lost;
                out[..8].copy_from_slice(&bits.to_le_bytes());
                Value::Vector(out)
            }
            Op::VecFpCompare(x) if !x.is_packed && default_fp => {
                use prisma_ir::VecFpCmpPred::{Eq, Le, Lt, Neq, Nle, Nlt, Ord, Unord};
                let mut out = vec(x.lhs)?;
                // Only finite operands reach the mask computation.
                let flags = fp64::compare(fp_word(out, x.size)?, fp_word(vec(x.rhs)?, x.size)?)?;
                let yes = match x.pred {
                    Eq => flags == 0x40,
                    Lt => flags == 1,
                    Le => flags != 0,
                    Unord => false,
                    Neq => flags != 0x40,
                    Nlt => flags != 1,
                    Nle => flags == 0,
                    Ord => true,
                };
                let width = if x.size == FpSize::F32 { 4 } else { 8 };
                out[..width].fill(if yes { 255 } else { 0 });
                Value::Vector(out)
            }
            Op::WriteFlagsFp(x) if last && default_fp => {
                let flags =
                    fp64::compare(fp_word(vec(x.lhs)?, x.size)?, fp_word(vec(x.rhs)?, x.size)?)?;
                m.frame.rflags = (m.frame.rflags & !0x8d5) | flags;
                m.frame.cf = flags & 1;
                break;
            }
            Op::VecUnpack(x) => Value::Vector(unpack(vec(x.lhs)?, vec(x.rhs)?, x.lane, x.is_high)),
            Op::StoreReg(x) if last => {
                m.frame.gpr[x.reg as usize] = low(word(x.value)?, x.size)?;
                break;
            }
            Op::StoreMem(x) if last => {
                let bytes = low(word(x.value)?, x.size)?.to_le_bytes();
                let width = x.size.bit_width() as usize / 8;
                m.store(
                    address(x.addr, width as u64)?,
                    &bytes[..width],
                    m.control.cpl,
                )?;
                break;
            }
            Op::BinOp(x) if x.size == OpSize::I64 => Value::Scalar(super::scalar::binary(
                x.op,
                word(x.lhs)?,
                word(x.rhs)?,
                x.size,
            )?),
            Op::LoadVecReg(x) => Value::Vector(
                m.frame
                    .xmm(x.xmm_index as usize)
                    .ok_or(Error::Unsupported)?,
            ),
            Op::LoadVec(x) => Value::Vector(m.load(address(x.addr, 16)?, m.control.cpl)?),
            Op::VecInsertLane(x) if x.lane == VecLane::D2 && x.lane_idx < 2 => {
                let mut out = vec(x.lhs_xmm)?;
                out.as_chunks_mut::<8>().0[usize::from(x.lane_idx)] = word(x.value)?.to_le_bytes();
                Value::Vector(out)
            }
            Op::VecShiftBytes(x) => {
                let source = u128::from_le_bytes(vec(x.src)?);
                let bits = u32::from(x.count) * 8;
                let shifted = if x.is_left {
                    source.checked_shl(bits)
                } else {
                    source.checked_shr(bits)
                };
                Value::Vector(shifted.unwrap_or_default().to_le_bytes())
            }
            Op::VecShiftImm(x) if x.lane == VecLane::S4 => {
                let mut out = vec(x.src)?;
                for word in out.as_chunks_mut::<4>().0 {
                    let old = u32::from_le_bytes(*word);
                    let shift = u32::from(x.count);
                    let new = match x.kind {
                        prisma_ir::VecShiftKind::ShiftL => old.checked_shl(shift),
                        prisma_ir::VecShiftKind::LogicalShr => old.checked_shr(shift),
                        _ => return Err(Error::Unsupported),
                    };
                    *word = new.unwrap_or_default().to_le_bytes();
                }
                Value::Vector(out)
            }
            Op::VecShuffle2Src(x) => {
                let lhs = vec(x.lhs)?;
                let rhs = vec(x.rhs)?;
                let (width, bits, mask) = if x.is_pd { (8, 1, 1) } else { (4, 2, 3) };
                Value::Vector(std::array::from_fn(|i| {
                    let src = if i < 8 { lhs } else { rhs };
                    let lane = (x.control >> (bits * (i / width))) & mask;
                    src[width * usize::from(lane) + i % width]
                }))
            }
            Op::VecShuffle32x4(x) => {
                let src = vec(x.src)?;
                Value::Vector(std::array::from_fn(|i| {
                    let lane = (x.control >> (2 * (i / 4))) & 3;
                    src[4 * usize::from(lane) + i % 4]
                }))
            }
            Op::VecShuffleH4(x) => {
                let src = vec(x.src)?;
                let base = if x.is_high { 8 } else { 0 };
                let mut out = src;
                for (i, lane) in out[base..base + 8]
                    .as_chunks_mut::<2>()
                    .0
                    .iter_mut()
                    .enumerate()
                {
                    let start = base + 2 * usize::from((x.control >> (2 * i)) & 3);
                    lane.copy_from_slice(&src[start..start + 2]);
                }
                Value::Vector(out)
            }
            Op::VecCmp(x) => {
                let a = vec(x.lhs)?;
                let b = vec(x.rhs)?;
                Value::Vector(match x.lane {
                    VecLane::B16 => compare(a, b, x.kind, i8::from_le_bytes),
                    VecLane::H8 => compare(a, b, x.kind, i16::from_le_bytes),
                    VecLane::S4 => compare(a, b, x.kind, i32::from_le_bytes),
                    VecLane::D2 => return Err(Error::Unsupported),
                })
            }
            Op::VecMaskMsb(x) => {
                let mut mask = 0;
                for (i, byte) in vec(x.src_xmm)?.into_iter().enumerate() {
                    mask |= u64::from(byte >> 7) << i;
                }
                Value::Scalar(mask)
            }
            Op::VecBinOp(x) => {
                let a = vec(x.lhs)?;
                let b = vec(x.rhs)?;
                Value::Vector(match (x.op, x.lane) {
                    (VecBinOpKind::Add, VecLane::B16) => {
                        std::array::from_fn(|i| a[i].wrapping_add(b[i]))
                    }
                    (VecBinOpKind::Sub, VecLane::B16) => {
                        std::array::from_fn(|i| a[i].wrapping_sub(b[i]))
                    }
                    (VecBinOpKind::UMin, VecLane::B16) => std::array::from_fn(|i| a[i].min(b[i])),
                    (VecBinOpKind::UMax, VecLane::B16) => std::array::from_fn(|i| a[i].max(b[i])),
                    (VecBinOpKind::AndNot, _) => std::array::from_fn(|i| !a[i] & b[i]),
                    (VecBinOpKind::And, _) => std::array::from_fn(|i| a[i] & b[i]),
                    (VecBinOpKind::Or, _) => std::array::from_fn(|i| a[i] | b[i]),
                    (VecBinOpKind::Xor, _) => std::array::from_fn(|i| a[i] ^ b[i]),
                    (VecBinOpKind::Add | VecBinOpKind::Sub, _) => {
                        let width = 1usize << (x.lane as u8);
                        let mut out = [0; 16];
                        for ((lhs, rhs), dst) in a
                            .chunks_exact(width)
                            .zip(b.chunks_exact(width))
                            .zip(out.chunks_exact_mut(width))
                        {
                            let mut l = [0; 8];
                            let mut r = [0; 8];
                            l[..width].copy_from_slice(lhs);
                            r[..width].copy_from_slice(rhs);
                            let (l, r) = (u64::from_le_bytes(l), u64::from_le_bytes(r));
                            let word = if x.op == VecBinOpKind::Add {
                                l.wrapping_add(r)
                            } else {
                                l.wrapping_sub(r)
                            };
                            dst.copy_from_slice(&word.to_le_bytes()[..width]);
                        }
                        out
                    }
                    _ => return Err(Error::Unsupported),
                })
            }
            Op::StoreVecReg(x) if last => {
                if !m.frame.set_xmm(x.xmm_index as usize, vec(x.value)?) {
                    return Err(Error::Unsupported);
                }
                break;
            }
            Op::StoreVec(x) if last => {
                m.store(address(x.addr, 16)?, &vec(x.value)?, m.control.cpl)?;
                break;
            }
            _ => return Err(Error::Unsupported),
        };
        let id = stmt.result.ok_or(Error::Unsupported)?;
        *values.get_mut(id as usize).ok_or(Error::Unsupported)? = Some(value);
    }
    if inexact {
        m.fpu.mxcsr |= 1 << 5;
    }
    m.rip = pc;
    m.frame.rflags &= !(1 << 16);
    m.control.after_ordinary();
    Ok(())
}

pub(super) fn fence(kind: FenceKind) {
    #[cfg(target_arch = "x86_64")]
    // SAFETY: SSE2 is part of the x86-64 baseline. These instructions take no operands.
    unsafe {
        use core::arch::x86_64::{_mm_lfence, _mm_mfence, _mm_sfence};
        match kind {
            FenceKind::Lfence => _mm_lfence(),
            FenceKind::Mfence => _mm_mfence(),
            FenceKind::Sfence => _mm_sfence(),
        }
    }
    #[cfg(target_arch = "aarch64")]
    // SAFETY: unprivileged barriers with no register, stack or flag changes.
    unsafe {
        use core::arch::asm;
        match kind {
            FenceKind::Lfence => asm!("dsb sy", "isb", options(nostack, preserves_flags)),
            FenceKind::Mfence => asm!("dmb ish", options(nostack, preserves_flags)),
            FenceKind::Sfence => asm!("dmb ishst", options(nostack, preserves_flags)),
        }
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        let _ = kind;
        std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
    }
}
