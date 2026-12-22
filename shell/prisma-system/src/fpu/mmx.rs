//! Original MMX integer operations use the physical x87 register file.
use super::{Error, Machine, SegmentReg, EM, TOP, TS};
use prisma_decoder::LegacyInteger;
use prisma_runtime::executor::gpr::{RAX, RBX, RCX, RDX};

pub(crate) fn candidate(code: &[u8]) -> bool {
    let mut rest = code;
    while let [0x64 | 0x65 | 0xf0, tail @ ..] = rest {
        rest = tail;
    }
    if let [0x40..=0x4f, tail @ ..] = rest {
        rest = tail;
    }
    matches!(rest, [] | [15, ..])
}

fn mask(bits: u32) -> u64 {
    u64::MAX >> (64 - bits)
}
fn signed(v: u64, bits: u32) -> i64 {
    ((v << (64 - bits)) as i64) >> (64 - bits)
}
fn clamp(v: i64, bits: u32) -> u64 {
    let limit = 1i64 << (bits - 1);
    v.clamp(-limit, limit - 1) as u64 & mask(bits)
}
fn lanes(bits: u32, mut f: impl FnMut(u32) -> u64) -> u64 {
    let mut result = 0;
    for i in 0..64 / bits {
        result |= (f(i) & mask(bits)) << (i * bits);
    }
    result
}
fn shift(op: u8, a: u64, n: u64) -> u64 {
    let bits = 8 << (op & 3);
    let count = n.min(u64::from(bits)) as u32;
    lanes(bits, |i| {
        let x = (a >> (i * bits)) & mask(bits);
        match op & 0xf0 {
            0xe0 => (signed(x, bits) >> count.min(bits - 1)) as u64,
            _ if count >= bits => 0,
            0xd0 => x >> count,
            _ => x << count,
        }
    })
}

fn packed(op: u8, a: u64, b: u64) -> u64 {
    match op {
        0xdb => a & b,
        0xdf => !a & b,
        0xeb => a | b,
        0xef => a ^ b,
        0xd1..=0xd3 | 0xe1 | 0xe2 | 0xf1..=0xf3 => shift(op, a, b),
        0x60..=0x62 | 0x68..=0x6a => {
            let bits = 8 << (op & 3);
            let base = if op & 8 != 0 { 32 } else { 0 };
            lanes(bits, |i| {
                (if i & 1 == 0 { a } else { b }) >> (base + i / 2 * bits)
            })
        }
        0x63 | 0x67 | 0x6b => {
            let bits = if op == 0x6b { 16 } else { 8 };
            lanes(bits, |i| {
                let v = if i < 32 / bits { a } else { b };
                let v = signed(v >> (i * 2 * bits % 64), bits * 2);
                if op == 0x67 {
                    v.clamp(0, 255) as u64
                } else {
                    clamp(v, bits)
                }
            })
        }
        0xd5 | 0xe5 | 0xf5 => {
            let product = |i| signed(a >> (16 * i), 16) * signed(b >> (16 * i), 16);
            if op == 0xf5 {
                lanes(32, |i| (product(i * 2) + product(i * 2 + 1)) as u64)
            } else {
                lanes(16, |i| {
                    (product(i) >> if op == 0xe5 { 16 } else { 0 }) as u64
                })
            }
        }
        _ => {
            let bits = 8 << (op & 3);
            lanes(bits, |i| {
                let x = (a >> (i * bits)) & mask(bits);
                let y = (b >> (i * bits)) & mask(bits);
                let (sx, sy) = (signed(x, bits), signed(y, bits));
                match op {
                    0x64..=0x66 => {
                        if sx > sy {
                            u64::MAX
                        } else {
                            0
                        }
                    }
                    0x74..=0x76 => {
                        if x == y {
                            u64::MAX
                        } else {
                            0
                        }
                    }
                    0xd8 | 0xd9 => x.saturating_sub(y),
                    0xdc | 0xdd => (x + y).min(mask(bits)),
                    0xe8 | 0xe9 => clamp(sx - sy, bits),
                    0xec | 0xed => clamp(sx + sy, bits),
                    0xf8..=0xfa => x.wrapping_sub(y),
                    0xfc..=0xfe => x + y,
                    _ => unreachable!(),
                }
            })
        }
    }
}

fn exchange(m: &mut Machine, addr: u64) -> Result<(), Error> {
    let old = m.read_for_write(addr, 8)?;
    let pair = |high: usize, low: usize| m.frame.gpr[high] << 32 | (m.frame.gpr[low] & 0xffff_ffff);
    let equal = old == pair(RDX, RAX);
    let value = if equal { pair(RCX, RBX) } else { old };
    // CMPXCHG8B performs a write cycle even on mismatch. Commit ZF last.
    m.store(addr, &value.to_le_bytes(), m.control.cpl)?;
    if !equal {
        m.frame.gpr[RAX] = u64::from(old as u32);
        m.frame.gpr[RDX] = old >> 32;
    }
    m.frame.rflags = (m.frame.rflags & !64) | (u64::from(equal) << 6);
    Ok(())
}

pub(crate) fn execute(m: &mut Machine, d: LegacyInteger) -> Result<(), Error> {
    let base = match d.segment {
        Some(SegmentReg::Fs) => m.frame.fs_base,
        Some(SegmentReg::Gs) => m.frame.gs_base,
        _ => 0,
    };
    let addr = d.offset.map(|v| base.wrapping_add(v));
    let op = d.opcode;
    if op == 0xc7 {
        return exchange(m, addr.ok_or(Error::InvalidOpcode)?);
    }
    let cr0 = m.control.paging.read(0);
    if cr0 & EM != 0 {
        return Err(Error::InvalidOpcode);
    }
    if cr0 & TS != 0 {
        return Err(Error::DeviceUnavailable);
    }
    m.fpu.check_pending(cr0)?;
    if op == 0x77 {
        m.fpu.tags = 0xffff;
        return Ok(());
    }
    let mm = |i: usize| u64::from_le_bytes(m.fpu.registers[i][..8].try_into().unwrap());
    let a = mm(d.reg);
    let narrow = !d.wide && matches!(op, 0x6e | 0x7e);
    let output = if let Some(n) = d.count {
        let shift_op = match d.reg {
            2 => 0xd0,
            4 => 0xe0,
            _ => 0xf0,
        } | (op & 3);
        Some((d.rm, shift(shift_op, mm(d.rm), n.into())))
    } else if matches!(op, 0x7e | 0x7f) {
        let value = if narrow { u64::from(a as u32) } else { a };
        if let Some(at) = addr {
            m.store(
                at,
                &value.to_le_bytes()[..if narrow { 4 } else { 8 }],
                m.control.cpl,
            )?;
            None
        } else if op == 0x7e {
            m.frame.gpr[d.rm] = value;
            None
        } else {
            Some((d.rm, a))
        }
    } else {
        let b = if let Some(at) = addr {
            if narrow || matches!(op, 0x60..=0x62) {
                u64::from(u32::from_le_bytes(m.load(at, m.control.cpl)?))
            } else {
                u64::from_le_bytes(m.load(at, m.control.cpl)?)
            }
        } else if op == 0x6e {
            m.frame.gpr[d.rm]
        } else {
            mm(d.rm)
        };
        let result = match op {
            0x6e if narrow => u64::from(b as u32),
            0x6e | 0x6f => b,
            _ => packed(op, a, b),
        };
        Some((d.reg, result))
    };
    if let Some((dst, value)) = output {
        m.fpu.registers[dst][..8].copy_from_slice(&value.to_le_bytes());
        m.fpu.registers[dst][8..].fill(0xff);
    }
    m.fpu.status &= !TOP;
    m.fpu.tags = 0;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu::Step;
    use prisma_translator::Translator;
    fn sample() -> Machine {
        let mut m = Machine::new(0x7000);
        m.baseline = true;
        m.ram.write(0, &0x4007u64.to_le_bytes()).unwrap();
        m.ram.write(0x4000, &0x5007u64.to_le_bytes()).unwrap();
        m.ram.write(0x5000, &0x87u64.to_le_bytes()).unwrap();
        m.rip = 0x1000;
        m
    }
    fn run(m: &mut Machine, code: &[u8]) {
        let pc = m.rip;
        m.ram.write(pc, code).unwrap();
        assert_eq!(
            m.step(&mut Translator::for_dispatch()),
            Ok(Step::System),
            "{code:x?}"
        );
        assert_eq!(m.rip, pc + code.len() as u64);
    }

    #[test]
    fn mmx_aliases_physical_x87_and_survives_fxsave_and_emms() {
        let mut m = sample();
        m.frame.gpr[8] = 0x8000_0000_0000_0001;
        m.fpu.status = TOP;
        run(&mut m, &[0x49, 15, 0x6e, 0xd8]);
        assert_eq!(m.fpu.status & TOP, 0);
        assert_eq!(m.fpu.tags, 0);
        assert_eq!(m.fpu.registers[3], [1, 0, 0, 0, 0, 0, 0, 128, 255, 255]);
        run(&mut m, &[15, 0x71, 0xf3, 1]);
        run(&mut m, &[15, 0x7e, 0xd8]);
        assert_eq!(m.frame.gpr[RAX], 2);
        let saved = m.fpu.save(&m.frame, true, true);
        assert_eq!(saved[4], 255);
        run(&mut m, &[15, 0x77]);
        assert_eq!(m.fpu.tags, 0xffff);
        assert_eq!(m.fpu.save(&m.frame, true, true)[4], 0);
        let mut image = [0u8; 512];
        image[..saved.len()].copy_from_slice(&saved);
        m.fpu = super::super::State::default();
        m.fpu.restore(&mut m.frame, &image, true, true).unwrap();
        assert_eq!(m.fpu.save(&m.frame, true, true), saved);
        run(&mut m, &[15, 0x6e, 0xd8]);
        run(&mut m, &[15, 0xef, 0xdb]);
        run(&mut m, &[0x48, 15, 0x7e, 0xd8]);
        assert_eq!(m.frame.gpr[RAX], 0);
    }

    #[test]
    fn legacy_cx8_matches_and_misses_preserving_other_flags_and_wide_sources() {
        let mut m = sample();
        m.frame.gpr[7] = 0x3000;
        m.frame.gpr[RDX] = 0xbbbb_0000_0000_0000;
        m.frame.gpr[RAX] = 0xaaaa_0000_0000_0000;
        m.frame.gpr[RCX] = 0xaaaa_ffff_1234_5678;
        m.frame.gpr[RBX] = 0xffff_0000_abcd_ef09;
        m.frame.rflags = 0x887;
        m.frame.cf = 1;
        run(&mut m, &[0xf0, 15, 0xc7, 0x0f]);
        assert_eq!(m.ram.word(0x3000), Ok(0x1234_5678_abcd_ef09));
        assert_eq!(m.frame.rflags, 0x8c7);
        assert_eq!(m.frame.gpr[RAX], 0xaaaa_0000_0000_0000);
        run(&mut m, &[15, 0xc7, 0x0f]);
        assert_eq!(
            (m.frame.gpr[RDX], m.frame.gpr[RAX]),
            (0x1234_5678, 0xabcd_ef09)
        );
        assert_eq!((m.frame.rflags, m.frame.cf), (0x887, 1));
    }

    #[test]
    fn mmx_partial_access_and_cx8_faults_precede_architectural_writes() {
        let mut m = sample();
        let mut table = [0u8; 4096];
        table[8..16].copy_from_slice(&0x1007u64.to_le_bytes());
        table[16..24].copy_from_slice(&0x2007u64.to_le_bytes());
        m.ram.write(0x5000, &0x6007u64.to_le_bytes()).unwrap();
        m.ram.write(0x6000, &table).unwrap();
        m.frame.gpr[RAX] = 0x2ffc;
        m.ram.write(0x2ffc, &[1, 2, 3, 4]).unwrap();
        run(&mut m, &[15, 0x60, 0]);
        assert_eq!(m.fpu.registers[0][..8], [0, 1, 0, 2, 0, 3, 0, 4]);
        let before = m.fpu.clone();
        let pc = m.rip;
        for (bytes, err) in [
            ([15, 0x6f, 0], Error::PageFault(0)),
            ([15, 0x7f, 0], Error::PageFault(2)),
            ([15, 0xc7, 8], Error::PageFault(2)),
        ] {
            assert_eq!(crate::cpu::system(&mut m, &bytes), Err(err));
            assert_eq!(m.control.cr2, 0x3000);
            assert_eq!(m.ram.read(0x2ffc), Ok([1, 2, 3, 4]));
            assert_eq!(m.frame.gpr[RAX], 0x2ffc);
            assert_eq!(m.rip, pc);
            assert_eq!(m.fpu, before);
        }
        let cr0 = m.control.paging.read(0);
        for (bits, err) in [(EM, Error::InvalidOpcode), (TS, Error::DeviceUnavailable)] {
            m.control.paging.write(0, cr0 | bits).unwrap();
            assert_eq!(crate::cpu::system(&mut m, &[15, 0x77]), Err(err));
            assert_eq!(m.fpu, before);
        }
    }

    #[test]
    fn mmx_baseline_cpuid_is_opt_in() {
        for enabled in [false, true] {
            let mut m = sample();
            m.baseline = enabled;
            m.frame.gpr[RAX] = 1;
            run(&mut m, &[15, 0xa2]);
            let bits = (1 << 8) | (1 << 15) | (1 << 23);
            assert_eq!(m.frame.gpr[RDX] & bits, if enabled { bits } else { 0 });
        }
    }

    #[test]
    fn mmx_service_cpu_separates_processor_vendor_from_virtual_machine_identity() {
        let mut m = sample();
        for cpl in [0, 3] {
            m.control.cpl = cpl;
            for (leaf, regs, bytes) in [
                (0, [RBX, RDX, RCX], *b"GenuineIntel"),
                (0x4000_0000, [RBX, RCX, RDX], *b"Prisma64 CPU"),
            ] {
                m.frame.gpr[RAX] = leaf;
                run(&mut m, &[15, 0xa2]);
                for (i, reg) in regs.into_iter().enumerate() {
                    assert_eq!(
                        (m.frame.gpr[reg] as u32).to_le_bytes(),
                        &bytes[4 * i..4 * i + 4]
                    );
                }
            }
            m.frame.gpr[RAX] = 1;
            run(&mut m, &[15, 0xa2]);
            assert_eq!(m.frame.gpr[RCX], 1 << 31);
            let need = 0x0780_8101;
            assert_eq!(m.frame.gpr[RDX] & need, need);
        }
        m.baseline = false;
        m.frame.gpr[RAX] = 0x4000_0000;
        run(&mut m, &[15, 0xa2]);
        assert_eq!(m.frame.gpr[..4], [0; 4]);
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn mmx_integer_lanes_match_native_x86_64() {
        let values = [
            0u64,
            1,
            7,
            15,
            16,
            31,
            32,
            63,
            64,
            255,
            u64::MAX,
            0x8000800080008000,
            0x7fff8080ff00ff01,
            0x0123456789abcdef,
            0xdeadbeef06780123,
        ];
        for a in values {
            for b in values {
                macro_rules! compare {
                    ($($op:literal),+) => { $({
                        let out:u64;
                        // SAFETY: fixed MMX register-only instructions on x86-64.
                        // No memory access. EMMS returns the x87 stack to empty.
                        unsafe {
                            std::arch::asm!(
                                "movq mm0, {a}",
                                "movq mm1, {b}",
                                concat!(".byte 0x0f, ",stringify!($op),", 0xc1"),
                                "movq {out}, mm0",
                                "emms",
                                a=in(reg)a,b=in(reg)b,out=lateout(reg)out,
                                out("mm0") _,out("mm1") _,
                                options(nomem,nostack,preserves_flags)
                            );
                        }
                        assert_eq!(packed($op,a,b),out,"op={:x} a={a:x} b={b:x}",$op);
                    })+ }
                }
                compare!(
                    0x60, 0x61, 0x62, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x6b, 0x74,
                    0x75, 0x76, 0xd1, 0xd2, 0xd3, 0xd5, 0xd8, 0xd9, 0xdb, 0xdc, 0xdd, 0xdf, 0xe1,
                    0xe2, 0xe5, 0xe8, 0xe9, 0xeb, 0xec, 0xed, 0xef, 0xf1, 0xf2, 0xf3, 0xf5, 0xf8,
                    0xf9, 0xfa, 0xfc, 0xfd, 0xfe
                );
            }
        }
    }
}
