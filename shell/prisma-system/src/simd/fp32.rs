//! Scalar SSE for normal finite inputs and signed zero, nearest-even MXCSR.
use super::{fp64, Error};
use prisma_ir::{OpSize, VecFpBinOpKind};

const SIGN: u32 = 1 << 31;
const HIDDEN: u32 = 1 << 23;

// Exact widening avoids relying on the host's rounding and denormal modes.
pub(super) fn widen(bits: u32) -> Result<u64, Error> {
    let e = (bits >> 23) & 255;
    let sign = u64::from(bits & SIGN) << 32;
    let f = bits & (HIDDEN - 1);
    match (e, f) {
        (0, 0) => Ok(sign),
        (0 | 255, _) => Err(Error::Unsupported),
        _ => Ok(sign | (u64::from(e + 896) << 52) | (u64::from(f) << 29)),
    }
}

// The leading one is bit 52. Sticky accounts for a nonzero division remainder.
fn round(sign: u32, exp: i32, sig: u64, sticky: bool) -> Result<(u32, bool), Error> {
    let lost = sig & ((1 << 29) - 1);
    let half = 1 << 28;
    let top = (sig >> 29) as u32;
    let up = lost > half || (lost == half && (sticky || top & 1 != 0));
    if !(-126..=127).contains(&exp) {
        return Err(Error::Unsupported);
    }
    let bits = (((exp + 127) as u32) << 23) + (top - HIDDEN) + u32::from(up);
    if bits >> 23 == 255 {
        return Err(Error::Unsupported);
    }
    Ok((sign | bits, sticky || lost != 0))
}

pub(super) fn from_signed(bits: u64, size: OpSize) -> Result<(u32, bool), Error> {
    let n = match size {
        OpSize::I32 => i64::from(bits as i32),
        OpSize::I64 => bits as i64,
        _ => return Err(Error::Unsupported),
    };
    if n == 0 {
        return Ok((0, false));
    }
    let mag = n.unsigned_abs();
    let exp = mag.ilog2();
    let normalized = mag << mag.leading_zeros();
    round(
        if n < 0 { SIGN } else { 0 },
        exp as i32,
        normalized >> 11,
        normalized & 2047 != 0,
    )
}

pub(super) fn arithmetic(op: VecFpBinOpKind, lhs: u32, rhs: u32) -> Result<(u32, bool), Error> {
    let a = widen(lhs)?;
    let b = widen(rhs)?;
    if op == VecFpBinOpKind::Div {
        if rhs & !SIGN == 0 {
            return Err(Error::Unsupported);
        }
        let sign = (lhs ^ rhs) & SIGN;
        if lhs & !SIGN == 0 {
            return Ok((sign, false));
        }
        let x = u128::from(HIDDEN | (lhs & (HIDDEN - 1)));
        let y = u128::from(HIDDEN | (rhs & (HIDDEN - 1)));
        let adjust = i32::from(x < y);
        let exp = ((lhs & !SIGN) >> 23) as i32 - ((rhs & !SIGN) >> 23) as i32 - adjust;
        let scaled = x << (52 + adjust);
        return round(sign, exp, (scaled / y) as u64, !scaled.is_multiple_of(y));
    }
    // Products and sums near a rounding boundary fit in 53 bits. Larger
    // exponent gaps cannot reach half a single-precision ULP.
    let (wide, lost) = fp64::arithmetic(op, a, b)?;
    let sign = ((wide >> 32) as u32) & SIGN;
    if wide << 1 == 0 {
        return Ok((sign, lost));
    }
    let (bits, inexact) = round(
        sign,
        ((wide >> 52) & 2047) as i32 - 1023,
        (1 << 52) | (wide & ((1 << 52) - 1)),
        false,
    )?;
    Ok((bits, inexact || lost))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scalar_single_matches_native_on_signs_rounding_boundaries_and_exponent_gaps() {
        for n in [
            0,
            1,
            -1,
            i64::MIN,
            i64::MAX,
            (1 << 24) + 1,
            (1 << 24) + 3,
            (1 << 60) + (1 << 36) + 1,
        ] {
            assert_eq!(
                from_signed(n as u64, OpSize::I64).unwrap().0,
                (n as f32).to_bits()
            );
        }
        let mut seed = 1234567u64;
        let mut next = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            f32::from_bits((seed as u32 & 0x807fffff) | ((80 + (seed >> 32) as u32 % 92) << 23))
        };
        for _ in 0..4096 {
            let (a, b) = (next(), next());
            let input = ((u64::from(a.to_bits()) << 32) | u64::from(b.to_bits())) as i64;
            assert_eq!(
                from_signed(input as u64, OpSize::I64).unwrap().0,
                (input as f32).to_bits()
            );
            use VecFpBinOpKind::{Add, Div, Mul, Sub};
            for (op, value) in [(Add, a + b), (Sub, a - b), (Mul, a * b), (Div, a / b)] {
                assert_eq!(
                    arithmetic(op, a.to_bits(), b.to_bits()).unwrap().0,
                    value.to_bits()
                );
            }
        }
        assert_eq!(
            arithmetic(VecFpBinOpKind::Div, (-0.0f32).to_bits(), 1f32.to_bits()),
            Ok((SIGN, false))
        );
        assert_eq!(
            arithmetic(VecFpBinOpKind::Div, 1f32.to_bits(), 0),
            Err(Error::Unsupported)
        );
        assert_eq!(widen(1), Err(Error::Unsupported));
    }
}
