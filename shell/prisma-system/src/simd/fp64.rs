//! Finite scalar SSE2. Keep the host FP environment out of guest rounding and flags.
use super::Error;
use prisma_ir::{OpSize, VecFpBinOpKind};

const SIGN: u64 = 1 << 63;
const UNIT: u64 = 1 << 52;

#[derive(Clone, Copy)]
struct Parts {
    sign: u64,
    mantissa: u64,
    exponent: i32,
}

fn split(bits: u64) -> Result<Parts, Error> {
    let exp = (bits >> 52) & 2047;
    let fraction = bits & (UNIT - 1);
    if exp == 2047 || (exp == 0 && fraction != 0) {
        return Err(Error::Unsupported);
    }
    Ok(Parts {
        sign: bits & SIGN,
        mantissa: if exp == 0 { 0 } else { UNIT | fraction },
        exponent: exp as i32 - 1023 - 52,
    })
}

// Exact input is magnitude * 2^exponent. Return the nearest even normal
// and whether any nonzero bits were discarded (MXCSR.PE).
fn pack(sign: u64, magnitude: u128, exponent: i32) -> Result<(u64, bool), Error> {
    if magnitude == 0 {
        return Ok((sign, false));
    }
    let shift = magnitude.ilog2() as i32 - 52;
    let mut biased = exponent + shift + 52 + 1023;
    let (mut mantissa, inexact) = if shift > 0 {
        let half = 1u128 << (shift - 1);
        let lost = magnitude & (2 * half - 1);
        let top = magnitude >> shift;
        let up = lost > half || (lost == half && top & 1 != 0);
        (top as u64 + u64::from(up), lost != 0)
    } else {
        ((magnitude << -shift) as u64, false)
    };
    if mantissa == 2 * UNIT {
        biased += 1;
        mantissa = UNIT;
    }
    if !(1..2047).contains(&biased) {
        return Err(Error::Unsupported);
    }
    Ok((sign | (biased as u64) << 52 | (mantissa - UNIT), inexact))
}

pub(super) fn arithmetic(op: VecFpBinOpKind, lhs: u64, rhs: u64) -> Result<(u64, bool), Error> {
    let rhs = match op {
        VecFpBinOpKind::Add => rhs,
        VecFpBinOpKind::Sub => rhs ^ SIGN,
        VecFpBinOpKind::Div => {
            let (a, b) = (split(lhs)?, split(rhs)?);
            if b.mantissa == 0 {
                return Err(Error::Unsupported);
            }
            // Normal significands have a ratio in (1/2, 2). Keep at least
            // two bits below the retained 53 and fold the remainder into bit 0.
            let scaled = u128::from(a.mantissa) << 55;
            let divisor = u128::from(b.mantissa);
            let sticky = u128::from(!scaled.is_multiple_of(divisor));
            return pack(
                a.sign ^ b.sign,
                (scaled / divisor) | sticky,
                a.exponent - b.exponent - 55,
            );
        }
        VecFpBinOpKind::Mul => {
            let (a, b) = (split(lhs)?, split(rhs)?);
            return pack(
                a.sign ^ b.sign,
                u128::from(a.mantissa) * u128::from(b.mantissa),
                a.exponent + b.exponent,
            );
        }
        _ => return Err(Error::Unsupported),
    };
    let (big, small) = if lhs & !SIGN >= rhs & !SIGN {
        (lhs, rhs)
    } else {
        (rhs, lhs)
    };
    let (a, b) = (split(big)?, split(small)?);
    if b.mantissa == 0 {
        return Ok((
            if a.mantissa == 0 {
                a.sign & b.sign
            } else {
                big
            },
            false,
        ));
    }
    let gap = a.exponent - b.exponent;
    // Even the spacing below a power of two exceeds twice the small term.
    if gap > 54 {
        return Ok((big, true));
    }
    let x = u128::from(a.mantissa) << gap;
    let y = u128::from(b.mantissa);
    if a.sign == b.sign {
        pack(a.sign, x + y, b.exponent)
    } else if x == y {
        Ok((0, false))
    } else {
        pack(a.sign, x - y, b.exponent)
    }
}

pub(super) fn from_signed(bits: u64, size: OpSize) -> Result<(u64, bool), Error> {
    let n = match size {
        OpSize::I32 => i64::from(bits as i32),
        OpSize::I64 => bits as i64,
        _ => return Err(Error::Unsupported),
    };
    pack(n as u64 & SIGN, u128::from(n.unsigned_abs()), 0)
}

pub(super) fn truncate(bits: u64, size: OpSize) -> Result<(u64, bool), Error> {
    let a = split(bits)?;
    let limit = match size {
        OpSize::I32 => 1 << 31,
        OpSize::I64 => SIGN,
        _ => return Err(Error::Unsupported),
    };
    let (n, lost) = match a.exponent {
        ..=-53 => (0, a.mantissa != 0),
        -52..=-1 => {
            let shift = -a.exponent;
            (a.mantissa >> shift, a.mantissa & ((1 << shift) - 1) != 0)
        }
        0..=11 => (a.mantissa << a.exponent, false),
        _ => return Err(Error::Unsupported),
    };
    if n > limit || (n == limit && a.sign == 0) {
        return Err(Error::Unsupported);
    }
    Ok((if a.sign == 0 { n } else { n.wrapping_neg() }, lost))
}

pub(super) fn compare(lhs: u64, rhs: u64) -> Result<u64, Error> {
    let key = |bits: u64| {
        let mag = (bits & !SIGN) as i64;
        if bits & SIGN != 0 {
            -mag
        } else {
            mag
        }
    };
    split(lhs)?;
    split(rhs)?;
    Ok(match key(lhs).cmp(&key(rhs)) {
        std::cmp::Ordering::Less => 1,
        std::cmp::Ordering::Equal => 0x40,
        std::cmp::Ordering::Greater => 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use VecFpBinOpKind::{Add, Div, Mul, Sub};

    #[test]
    fn nearest_even_matches_native_for_normals_with_varied_signs_and_gaps() {
        let mut seed = 91u64;
        let mut random = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            let exponent = 890 + (seed >> 56);
            f64::from_bits((seed & (UNIT - 1)) | (exponent << 52) | (seed << 7 & SIGN))
        };
        for _ in 0..10000 {
            let (a, b) = (random(), random());
            for (op, expected) in [(Add, a + b), (Sub, a - b), (Mul, a * b), (Div, a / b)] {
                assert_eq!(
                    arithmetic(op, a.to_bits(), b.to_bits()).unwrap().0,
                    expected.to_bits(),
                    "{a} {op:?} {b}"
                );
            }
        }
    }

    #[test]
    fn exact_cancellation_signed_zero_ties_and_limits() {
        let one = 1.0f64.to_bits();
        assert_eq!(arithmetic(Div, 0, one | SIGN), Ok((SIGN, false)));
        assert_eq!(arithmetic(Div, one, one | SIGN), Ok((one | SIGN, false)));
        assert_eq!(
            arithmetic(Div, one, 3f64.to_bits()),
            Ok(((1f64 / 3.).to_bits(), true))
        );
        for (a, b) in [
            (one, 0),
            (one, SIGN),
            (one, 1),
            (one, f64::INFINITY.to_bits()),
            (f64::MIN_POSITIVE.to_bits(), 2f64.to_bits()),
            (f64::MAX.to_bits(), 0.5f64.to_bits()),
        ] {
            assert_eq!(arithmetic(Div, a, b), Err(Error::Unsupported));
        }
        let half = 2f64.powi(-53).to_bits();
        assert_eq!(arithmetic(Add, one, half), Ok((one, true)));
        assert_eq!(arithmetic(Add, one + 1, half), Ok((one + 2, true)));
        assert_eq!(arithmetic(Sub, one, half), Ok((one - 1, false)));
        assert_eq!(arithmetic(Sub, one, one), Ok((0, false)));
        assert_eq!(arithmetic(Add, SIGN, SIGN), Ok((SIGN, false)));
        assert_eq!(arithmetic(Mul, SIGN, one), Ok((SIGN, false)));
        assert_eq!(
            arithmetic(Mul, f64::MAX.to_bits(), 2f64.to_bits()),
            Err(Error::Unsupported)
        );
        assert_eq!(
            arithmetic(Mul, f64::MIN_POSITIVE.to_bits(), 0.5f64.to_bits()),
            Err(Error::Unsupported)
        );
        assert_eq!(truncate((-0.25f64).to_bits(), OpSize::I32), Ok((0, true)));
        assert_eq!(
            truncate((i64::MIN as f64).to_bits(), OpSize::I64),
            Ok((SIGN, false))
        );
        assert_eq!(
            truncate((SIGN as f64).to_bits(), OpSize::I64),
            Err(Error::Unsupported)
        );
        assert_eq!(
            from_signed(i64::MAX as u64, OpSize::I64),
            Ok(((SIGN as f64).to_bits(), true))
        );
    }
}
