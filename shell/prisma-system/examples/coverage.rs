//! Inventory the normal Rust dispatch path without executing any guest code.
use prisma_decoder::decode::decode_one_at;
use prisma_ir::Op;
use prisma_translator::Translator;

fn main() {
    let cases: &[(&str, &[u8])] = &[
        ("MOV EAX,41", &[0xb8, 41, 0, 0, 0]),
        ("XOR EAX,EAX", &[0x31, 0xc0]),
        ("ADD EAX,1", &[0x83, 0xc0, 1]),
        ("HLT", &[0xf4]),
        ("MOV CR2,RAX", &[0x0f, 0x22, 0xd0]),
        ("MOV RAX,CR2", &[0x0f, 0x20, 0xd0]),
        ("MOV CR0,RAX", &[0x0f, 0x22, 0xc0]),
        ("MOV CR3,RAX", &[0x0f, 0x22, 0xd8]),
        ("MOV CR4,RAX", &[0x0f, 0x22, 0xe0]),
        ("CLI", &[0xfa]),
        ("STI", &[0xfb]),
        ("CPUID", &[0x0f, 0xa2]),
        ("RDMSR", &[0x0f, 0x32]),
        ("WRMSR", &[0x0f, 0x30]),
        ("LGDT [RAX]", &[0x0f, 1, 0x10]),
        ("LIDT [RAX]", &[0x0f, 1, 0x18]),
        ("INVLPG [RAX]", &[0x0f, 1, 0x38]),
        ("IRETQ", &[0x48, 0xcf]),
        ("SYSCALL", &[0x0f, 5]),
        ("SYSRETQ", &[0x48, 0x0f, 7]),
        ("FLD1", &[0xd9, 0xe8]),
        ("PXOR XMM0,XMM0", &[0x66, 0x0f, 0xef, 0xc0]),
        ("VADDPS YMM0,YMM0,YMM1", &[0xc5, 0xfc, 0x58, 0xc1]),
        ("VPADDD YMM0,YMM0,YMM1", &[0xc5, 0xfd, 0xfe, 0xc1]),
        ("LOCK XADD [RAX],ECX", &[0xf0, 0x0f, 0xc1, 0x08]),
    ];
    let mut translator = Translator::for_dispatch();
    println!("| Instrucción | Ruta de usuario |");
    println!("| --- | --- |");
    for &(label, bytes) in cases {
        let status = match decode_one_at(bytes, 0, 0x1000) {
            Err(_) => "Sin decodificar",
            Ok(insn) if insn.bytes_consumed != bytes.len() => "Longitud incorrecta",
            Ok(insn) if insn.stmts.iter().any(|s| matches!(s.op, Op::Trap(_))) => "Trampa",
            Ok(_) => match translator.translate_dispatch_instruction(0x1000, bytes) {
                Ok((t, _)) if !t.code.is_empty() && t.guest_bytes == bytes.len() => "Emite ARM64",
                _ => "Sin emisión",
            },
        };
        println!("| {label} | {status} |");
    }
}
