//! Bounded direct Linux entry. Only the independently verified lab kernel is admitted.
//! No initrd, disk, network, host syscall forwarding or external CPU engine.
use super::{
    cpu::Step,
    events::{Error, Machine},
};
use prisma_cache::sha256::{sha256, to_hex};
use prisma_runtime::executor::gpr::RSI;
use prisma_translator::Translator;

const EXPECTED: &str = "a3fbe888297f0f4fcb961bd124e41f429b232f7095f17af75f2690532052a606";
const LENGTH: usize = 14_328_320;
const RAM: usize = 96 << 20;
const PARAMS: u64 = 0x10000;
const CMDLINE: u64 = 0x20000;
const GDT: u64 = 0x5000;
const SHORT_RUN: usize = 1_048_576;
const LIMIT: usize = 16 * SHORT_RUN;
const CMD: &[u8] = b"console=ttyS0 earlyprintk=serial nokaslr\0";

type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, PartialEq, Eq)]
struct Layout {
    offset: usize,
    size: usize,
    header_end: usize,
    base: u64,
}

fn layout(image: &[u8]) -> Result<Layout> {
    if image.len() < 0x270 || image[510..512] != [0x55, 0xaa] || &image[514..518] != b"HdrS" {
        return Err(Error::Descriptor);
    }
    let u16at = |i| u16::from_le_bytes([image[i], image[i + 1]]);
    let u32at = |i| u32::from_le_bytes([image[i], image[i + 1], image[i + 2], image[i + 3]]);
    let offset = 512
        * (1 + if image[0x1f1] == 0 {
            4
        } else {
            usize::from(image[0x1f1])
        });
    let header_end = 0x202 + usize::from(image[0x201]);
    let size = usize::try_from(u64::from(u32at(0x1f4)) * 16).map_err(|_| Error::Limit)?;
    if u16at(0x206) < 0x20c
        || image[0x211] & 1 == 0
        || u16at(0x236) & 1 == 0
        || image[0x234] == 0
        || header_end < 0x264
        || header_end > offset
    {
        return Err(Error::Unsupported);
    }
    let base = u64::from_le_bytes(
        image[0x258..0x260]
            .try_into()
            .map_err(|_| Error::Descriptor)?,
    );
    let align = u64::from(u32at(0x230));
    let init = u64::from(u32at(0x260));
    if size <= 512
        || offset.checked_add(size).ok_or(Error::Limit)? > image.len()
        || base < 0x10_0000
        || !align.is_power_of_two()
        || base & (align - 1) != 0
        || init < size as u64
        || base.checked_add(init).ok_or(Error::Limit)? > RAM as u64
        || u32at(0x238) < CMD.len() as u32 - 1
    {
        return Err(Error::Limit);
    }
    Ok(Layout {
        offset,
        size,
        header_end,
        base,
    })
}

fn load(image: &[u8]) -> Result<Machine> {
    if image.len() != LENGTH || to_hex(sha256(image)) != EXPECTED {
        return Err(Error::Image);
    }
    let l = layout(image)?;
    let mut m = Machine::try_new(RAM)?;
    let ram = &mut m.ram;
    ram.write(l.base, &image[l.offset..l.offset + l.size])?;
    ram.write(PARAMS + 0x1f1, &image[0x1f1..l.header_end])?;
    ram.write(PARAMS + 0x210, &[0xff])?;
    ram.write(PARAMS + 0x214, &(l.base as u32).to_le_bytes())?;
    ram.write(PARAMS + 0x218, &[0; 8])?;
    ram.write(PARAMS + 0x228, &(CMDLINE as u32).to_le_bytes())?;
    ram.write(CMDLINE, CMD)?;
    // The low reserved hole is excluded from usable memory in E820.
    ram.write(PARAMS + 0x1e8, &[3])?;
    for (i, (start, size, kind)) in [
        (0u64, 0x9f000u64, 1u32),
        (0x9f000, 0x61000, 2),
        (0x100000, RAM as u64 - 0x100000, 1),
    ]
    .into_iter()
    .enumerate()
    {
        let addr = PARAMS + 0x2d0 + i as u64 * 20;
        ram.write(addr, &start.to_le_bytes())?;
        ram.write(addr + 8, &size.to_le_bytes())?;
        ram.write(addr + 16, &kind.to_le_bytes())?;
    }
    ram.write(0x1000, &0x2003u64.to_le_bytes())?;
    ram.write(0x2000, &0x3003u64.to_le_bytes())?;
    for page in 0..(RAM as u64 >> 21) {
        ram.write(0x3000 + page * 8, &((page << 21) | 0x83).to_le_bytes())?;
    }
    ram.write(GDT + 16, &0x00af_9b00_0000_ffffu64.to_le_bytes())?;
    ram.write(GDT + 24, &0x00cf_9300_0000_ffffu64.to_le_bytes())?;
    ram.write(GDT - 10, &31u16.to_le_bytes())?;
    ram.write(GDT - 8, &GDT.to_le_bytes())?;
    m.control.paging.write(3, 0x1000).map_err(Error::Control)?;
    m.load_table(GDT - 10, false)?;
    m.cs = 16;
    m.ss = 24;
    m.ds = 24;
    m.es = 24;
    m.frame.gpr[RSI] = PARAMS;
    m.frame.rflags = 2;
    m.rip = l.base + 512;
    Ok(m)
}

#[derive(Debug)]
struct Report {
    steps: usize,
    path: u64,
    moved: Option<u64>,
    jit: usize,
    hits: u64,
    decoded: u64,
    entry: u64,
    last: u64,
    pc: u64,
    op: [u8; 4],
    reason: Error,
    serial: String,
    dropped: usize,
    output: String,
}

fn trace(mut m: Machine) -> Report {
    #[cfg(test)]
    let limit = std::env::var("PRISMA_LAB_STEPS")
        .ok()
        .map(|s| s.parse::<usize>().unwrap().clamp(SHORT_RUN, 1 << 30))
        .unwrap_or(SHORT_RUN);
    #[cfg(not(test))]
    let limit = LIMIT;
    let mut t = Translator::for_dispatch();
    let entry = m.rip;
    let mut last = entry;
    let mut steps: usize = 0;
    let mut path = 0u64;
    let mut moved = None;
    let mut jit = 0;
    let reason = loop {
        if steps >= limit {
            break Error::Limit;
        }
        let pc = m.rip;
        match m.step(&mut t) {
            Ok(Step::Translated) => jit += 1,
            Ok(_) => {}
            Err(e) => break e,
        }
        // Compare paths with the test-only scalar run, including all GPRs.
        path = path.rotate_left(7) ^ pc;
        for word in m.frame.gpr {
            path = path.wrapping_mul(0x100000001b3) ^ word;
        }
        if moved.is_none() && pc >= entry + LENGTH as u64 {
            moved = Some(pc);
        }
        steps += 1;
        #[cfg(test)]
        if steps == 65536 && m.interpret_only {
            assert_eq!(path, 0xf033_b3c4_e965_cd86);
        }
        #[cfg(test)]
        if steps == 533079 && m.interpret_only {
            // 0x4dc3150 is MOVZX EDI,AH. Version 0.16 read SPL here.
            assert_eq!(path, 0x418b_7cea_f0b6_eb69);
        }
        #[cfg(test)]
        if steps == 1_048_576 && m.interpret_only {
            assert_eq!(path, 0xf84f_b804_f207_f3a3);
        }
        #[cfg(test)]
        if steps == LIMIT && m.interpret_only {
            assert_eq!(path, 0xd269_66d8_88f5_4e17);
            let first = m.ram.region(entry - 512, 1 << 20).unwrap();
            assert_eq!(
                to_hex(sha256(first)),
                "696036e519a75bc0a2cdcccbe966a87cde452dfb58e661e908ecd8adc8d9cc7e"
            );
        }
        last = pc;
    };
    let output = m
        .ram
        .region(entry - 512, 1 << 20)
        .map(|data| to_hex(sha256(data)))
        .unwrap_or_default();
    Report {
        output,
        path,
        moved,
        steps,
        jit,
        hits: m.cache.hits,
        decoded: m.decoded.hits,
        entry,
        last,
        pc: m.rip,
        op: m.fetch(m.rip).unwrap_or_default(),
        reason,
        serial: String::from_utf8_lossy(&m.serial.tx).into_owned(),
        dropped: m.serial.dropped,
    }
}

pub fn diagnostic(image: &[u8]) -> String {
    let m = match load(image) {
        Ok(m) => m,
        Err(e) => return format!("Kernel rechazado · {e:?}"),
    };
    let r = trace(m);
    let reason = match r.reason {
        Error::Unsupported => "Instrucción pendiente".to_string(),
        Error::Limit if r.steps >= LIMIT => "Límite de instrucciones".to_string(),
        Error::Port(port) => format!("Puerto pendiente {port:#x}"),
        other => format!("{other:?}"),
    };
    format!("Parrot 7.5 · amd64 · kernel 7.2.11\nEntrada directa {:#x} · 96 MiB\nInstrucciones {} · JIT {} · aciertos {}\nIR reutilizado {} · Primer salto fuera {:#x}\nTraza {:016x}\nÚltima {:#x}\nDetenido en {:#x} · {:02x?} · {}\nSHA-256 de 1 MiB en 0x1000000\n{}\nSin initrd ni disco. Arranque incompleto.\nCOM1 · {} bytes omitidos\n{}",r.entry,r.steps,r.jit,r.hits,r.decoded,r.moved.unwrap_or_default(),r.path,r.last,r.pc,r.op,reason,r.output,r.dropped,r.serial)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn malformed_or_unapproved_image_never_enters_cpu() {
        for n in [0, 1, 511, 623, 624, 1024, 4096] {
            let mut b = vec![0; n];
            assert!(layout(&b).is_err());
            assert!(matches!(load(&b), Err(Error::Image)));
            b.fill(255);
            assert!(layout(&b).is_err());
        }
        assert!(matches!(load(&vec![0; LENGTH]), Err(Error::Image)));
    }

    #[test]
    fn verified_lab_image() {
        let Ok(path) = std::env::var("PRISMA_LAB_VMLINUZ") else {
            return;
        };
        let mut image = std::fs::read(path).unwrap();
        let l = layout(&image).unwrap();
        assert_eq!((l.base, l.offset, l.header_end), (0x1000000, 0x5000, 0x26c));
        let mut m = load(&image).unwrap();
        assert_eq!(m.frame.gpr[RSI], PARAMS);
        assert_eq!(m.fetch::<4>(m.rip).unwrap(), image[0x5200..0x5204]);
        assert_eq!(
            m.ram.read::<4>(PARAMS + 0x230).unwrap(),
            0x200000u32.to_le_bytes()
        );
        assert_eq!(m.ram.read::<1>(PARAMS + 0x1e8).unwrap(), [3]);
        m.interpret_only = true;
        let r = trace(m);
        println!("HOST IR {r:?}");
        assert!(r.steps >= SHORT_RUN, "{r:?}");
        if std::env::var("PRISMA_LAB_STEPS")
            .ok()
            .is_some_and(|s| s.parse::<usize>().unwrap() >= LIMIT)
        {
            assert!(r.steps >= LIMIT, "{r:?}");
        }
        assert_eq!(r.moved, Some(0x4da4bc0));
        assert_eq!(r.dropped, 0);
        assert!(r.serial.contains("KASLR disabled"));
        assert_eq!(r.jit, 0);
        image[0x5200] ^= 1;
        assert!(matches!(load(&image), Err(Error::Image)));
        for index in [0x1f4, 0x206, 0x211, 0x230, 0x234, 0x236, 0x258, 0x260] {
            let mut b = image.clone();
            b[index..index + 4].fill(0);
            assert!(layout(&b).is_err(), "field {index:x}");
        }
    }
}
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_prismaemu_linux_KernelProbe_run(
    env: jni::JNIEnv<'_>,
    _: jni::objects::JClass<'_>,
    image: jni::objects::JByteArray<'_>,
) -> jni::sys::jstring {
    let report = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if env.get_array_length(&image).ok() != Some(LENGTH as i32) {
            return "Kernel rechazado · tamaño".to_string();
        }
        env.convert_byte_array(&image).map_or_else(
            |_| "Fallo al leer el kernel".into(),
            |bytes| diagnostic(&bytes),
        )
    }))
    .unwrap_or_else(|_| "Fallo en la prueba de kernel".into());
    env.new_string(report)
        .map_or(std::ptr::null_mut(), |s| s.into_raw())
}
