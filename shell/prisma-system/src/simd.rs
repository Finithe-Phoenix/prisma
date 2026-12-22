//! Reference execution of the fixed-width XMM operations admitted by the system CPU.
use super::control::Fault;
use super::events::{canonical, Error, Machine};
use prisma_decoder::Decoded;
use prisma_ir::{FenceKind, Op, OpSize, Ref, VecBinOpKind, VecLane};

pub(super) fn xmm(code: &[u8]) -> bool {
    let (prefix, body) = match code {
        [p @ (0x66 | 0xf3), tail @ ..] => (*p, tail),
        _ => (0, code),
    };
    let body = match body {
        [0x40..=0x47, tail @ ..] => tail,
        _ => body,
    };
    matches!(
        (prefix, body),
        (0, [15, 0x10 | 0x11 | 0x28 | 0x29 | 0x57, ..])
            | (0x66, [15, 0xef | 0xfe | 0x6f | 0x7f, ..])
            | (0xf3, [15, 0x6f | 0x7f, ..])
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
    Address(u64),
    Vector([u8; 16]),
}

// Keep vector scratch off the common scalar path. All stores are terminal.
#[inline(never)]
pub(super) fn interpret(m: &mut Machine, code: &[u8], d: &Decoded) -> Result<(), Error> {
    let pc = canonical(m.rip.wrapping_add(d.bytes_consumed as u64))?;
    let aligned =
        code[0] != 0xf3 && !matches!(super::scalar::operands(code), [15, 0x10 | 0x11, ..]);
    let mut values = [None; 16];
    for (number, stmt) in d.stmts.iter().enumerate() {
        let get = |id: Ref| {
            values
                .get(id as usize)
                .copied()
                .flatten()
                .ok_or(Error::Unsupported)
        };
        let word = |id| match get(id)? {
            Value::Address(v) => Ok(v),
            _ => Err(Error::Unsupported),
        };
        let vec = |id| match get(id)? {
            Value::Vector(v) => Ok(v),
            _ => Err(Error::Unsupported),
        };
        let address = |id| {
            let addr = word(id)?;
            if (aligned && addr & 15 != 0)
                || canonical(addr).is_err()
                || addr
                    .checked_add(15)
                    .is_none_or(|end| canonical(end).is_err())
            {
                return Err(Error::Control(Fault::Protection));
            }
            Ok(addr)
        };
        let last = number + 1 == d.stmts.len();
        let value = match &stmt.op {
            Op::Constant(x) if x.size == OpSize::I64 => Value::Address(x.value),
            Op::LoadReg(x) if x.size == OpSize::I64 => Value::Address(m.frame.gpr[x.reg as usize]),
            Op::BinOp(x) if x.size == OpSize::I64 => Value::Address(super::scalar::binary(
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
            Op::LoadVec(x) => Value::Vector(m.load(address(x.addr)?, m.control.cpl)?),
            Op::VecBinOp(x) => {
                let a = vec(x.lhs)?;
                let b = vec(x.rhs)?;
                Value::Vector(match (x.op, x.lane) {
                    (VecBinOpKind::Xor, _) => std::array::from_fn(|i| a[i] ^ b[i]),
                    (VecBinOpKind::Add, VecLane::S4) => {
                        let mut out = [0u8; 16];
                        for ((lhs, rhs), dst) in a
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .zip(b.as_chunks::<4>().0)
                            .zip(out.as_chunks_mut::<4>().0)
                        {
                            let l = u32::from_le_bytes(*lhs);
                            let r = u32::from_le_bytes(*rhs);
                            dst.copy_from_slice(&l.wrapping_add(r).to_le_bytes());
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
                m.store(address(x.addr)?, &vec(x.value)?, m.control.cpl)?;
                break;
            }
            _ => return Err(Error::Unsupported),
        };
        let id = stmt.result.ok_or(Error::Unsupported)?;
        *values.get_mut(id as usize).ok_or(Error::Unsupported)? = Some(value);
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
