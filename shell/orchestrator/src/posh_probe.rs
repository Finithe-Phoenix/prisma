//! Bounded Go startup check for the pinned Windows x64 fixture, before CPUID.

use crate::pe_loader::{parse, rva_to_file_offset, PeMachine};
use prisma_runtime::executor::{execute_block, gpr, CpuStateFrame, EXIT_BRANCH, EXIT_NORMAL};
use prisma_translator::Translator;
use sha2::{Digest, Sha256};

pub const SIZE: usize = 14_691_080;
pub const SHA256: &str = "770c11d133ce635f2412aeb0c1cdd6dd679021eda68beb51213848d8a5c863f6";
const BASE: u64 = 0x1_4000_0000;
const ARENA: u64 = BASE + 0xd0_0000;
const STACK: u64 = BASE + 0xdc_0000;
const GLOBAL: u64 = BASE + 0xdb_8ac0;
const GUARD: usize = 64;
// All boundaries are pinned, including both direct jumps and the stop PC.
const RVAS: [u32; 19] = [
    0x8ccc0, 0x899c0, 0x899c4, 0x899c9, 0x899e0, 0x899e3, 0x899e6, 0x899ea, 0x899ee, 0x899f3,
    0x899f8, 0x899ff, 0x89a06, 0x89a0e, 0x89a12, 0x89a16, 0x89a19, 0x89a1d, 0x89a22,
];

fn store(arena: &mut [u8], address: u64, value: u64) {
    let i = GUARD + usize::try_from(address - ARENA).expect("fixed arena offset");
    arena[i..i + 8].copy_from_slice(&value.to_le_bytes());
}

fn verify(frame: &CpuStateFrame, mut expected: Vec<u8>, actual: &[u8]) -> Result<(), &'static str> {
    let sp = (STACK - 0x28) & !15;
    let limit = sp - 0x1_0000;
    for (reg, value) in [
        (gpr::RSP, sp),
        (gpr::RDI, GLOBAL),
        (gpr::RSI, STACK + 8),
        (gpr::RBX, limit),
        (gpr::RBP, 0),
        (gpr::RAX, 0),
    ] {
        if frame.gpr[reg] != value {
            return Err("registers");
        }
    }
    store(&mut expected, sp + 0x18, 1);
    store(&mut expected, sp + 0x20, STACK + 8);
    store(&mut expected, GLOBAL, limit);
    store(&mut expected, GLOBAL + 8, sp);
    store(&mut expected, GLOBAL + 16, limit);
    store(&mut expected, GLOBAL + 24, limit);
    if actual != expected {
        return Err("memory");
    }
    Ok(())
}

/// Run only the authenticated startup prefix. No Windows API calls or exit code.
///
/// # Errors
/// Returns the first invalid fixture, translation, execution or state check.
pub fn run(file: &[u8]) -> Result<usize, &'static str> {
    if file.len() != SIZE || format!("{:x}", Sha256::digest(file)) != SHA256 {
        return Err("fixture");
    }
    let pe = parse(file).map_err(|_| "pe")?;
    if pe.machine != PeMachine::X86_64
        || !pe.pe32_plus
        || pe.image_base != BASE
        || pe.entry_point_rva != RVAS[0]
    {
        return Err("entry");
    }
    let mut translator = Translator::new();
    let mut arena = vec![0xa5; 0x10_0000 + 2 * GUARD];
    store(&mut arena, STACK, 1);
    let expected = arena.clone();
    let mut frame = CpuStateFrame::default();
    frame.mem_base = (arena[GUARD..].as_mut_ptr() as u64).wrapping_sub(ARENA);
    frame.gpr[gpr::RSP] = STACK;
    for pair in RVAS.windows(2) {
        let rva = pair[0];
        let jump = matches!(rva, 0x8ccc0 | 0x899c9);
        let len = if jump { 5 } else { (pair[1] - rva) as usize };
        let start = rva_to_file_offset(&pe, rva).ok_or("section")?;
        let bytes = file.get(start..start + len).ok_or("range")?;
        let (block, terminator) = translator
            .translate_dispatch_instruction(BASE + u64::from(rva), bytes)
            .map_err(|_| "translate")?;
        if block.guest_bytes != len || terminator != jump {
            return Err("boundary");
        }
        frame.exit_reason = EXIT_NORMAL;
        frame.next_pc = 0;
        execute_block(&block.code, &mut frame).map_err(|_| "jit")?;
        if jump {
            if frame.exit_reason != EXIT_BRANCH || frame.next_pc != BASE + u64::from(pair[1]) {
                return Err("branch");
            }
        } else if frame.exit_reason != EXIT_NORMAL {
            return Err("exit");
        }
    }
    verify(&frame, expected, &arena)?;
    Ok(RVAS.len() - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_wrong_length_and_digest_before_loading() {
        assert_eq!(run(b"MZ"), Err("fixture"));
        assert_eq!(run(&vec![0; SIZE]), Err("fixture"));
    }

    #[test]
    fn detects_unexpected_memory_writes() {
        let mut frame = CpuStateFrame::default();
        assert_eq!(verify(&frame, vec![], &[]), Err("registers"));
        frame.gpr[gpr::RSP] = STACK - 0x30;
        frame.gpr[gpr::RDI] = GLOBAL;
        frame.gpr[gpr::RSI] = STACK + 8;
        frame.gpr[gpr::RBX] = STACK - 0x1_0030;
        let arena = vec![0xa5; 0x10_0000 + 2 * GUARD];
        assert_eq!(verify(&frame, arena.clone(), &arena), Err("memory"));
    }
}
