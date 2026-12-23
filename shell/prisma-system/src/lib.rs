//! Fixed x86-64 diagnostics with isolated guest memory. Never execute caller-supplied bytes.
#![deny(unsafe_op_in_unsafe_fn)]

#[cfg(all(
    any(target_os = "linux", target_os = "android"),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
pub mod block;
mod control;
mod cpu;
mod events;
mod fast;
mod fpu;
mod io;
mod jit;
pub mod linux;
pub mod media;
mod mmu;
mod pic;
mod pit;
mod rtc;
mod scalar;
mod scenario;
mod serial;
mod simd;
#[cfg(all(
    any(target_os = "linux", target_os = "android"),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
mod virtio;
use control::{Control, Fault};
use prisma_runtime::executor::{execute_block, CpuStateFrame, EXIT_NORMAL};
use prisma_translator::Translator;
use std::fmt::Write;

const BASE: u64 = 0x1000;
const PROBE: &[u8] = &[
    0xb8, 41, 0, 0, 0, // mov eax,41
    0x0f, 0x22, 0xd0, // mov cr2,rax
    0x31, 0xc0, // xor eax,eax
    0x0f, 0x20, 0xd0, // mov rax,cr2
    0x83, 0xc0, 1, // add eax,1
    0xfa, 0xfb, 0xf4, // cli; sti; hlt
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Exit {
    Protection,
    Disabled,
    Invalid,
    Translation,
    Execution,
}

#[derive(Default)]
struct Cpu {
    control: Control,
    offset: usize,
    frame: CpuStateFrame,
    translated: usize,
    executed: usize,
    trace: String,
}

impl Cpu {
    fn privileged(&mut self, bytes: &[u8]) -> Result<(), Exit> {
        let (op, len) = self
            .control
            .step(&mut self.frame, bytes)
            .map_err(|fault| match fault {
                Fault::Protection => Exit::Protection,
                Fault::Halted | Fault::Unsupported => Exit::Invalid,
            })?;
        let _ = writeln!(
            self.trace,
            "{:04x}   CPU   {op:?}   RAX={} CR2={}",
            BASE + self.offset as u64,
            self.frame.gpr[0],
            self.control.cr2
        );
        self.offset += len;
        Ok(())
    }

    fn run(&mut self, enabled: bool) -> Result<(), Exit> {
        let mut translator = Translator::for_dispatch();
        while !self.control.halted {
            let bytes = PROBE.get(self.offset..).ok_or(Exit::Invalid)?;
            let expected = match bytes {
                [0xb8, ..] => 5,
                [0x31, 0xc0, ..] => 2,
                [0x83, 0xc0, 1, ..] => 3,
                _ => {
                    self.privileged(bytes)?;
                    continue;
                }
            };
            if !enabled {
                return Err(Exit::Disabled);
            }
            let pc = BASE + self.offset as u64;
            let (block, terminator) = translator
                .translate_dispatch_instruction(pc, bytes)
                .map_err(|_| Exit::Translation)?;
            if terminator || block.guest_bytes != expected || block.code.is_empty() {
                return Err(Exit::Translation);
            }
            self.translated += 1;
            self.frame.exit_reason = EXIT_NORMAL;
            execute_block(&block.code, &mut self.frame).map_err(|_| Exit::Execution)?;
            if self.frame.exit_reason != EXIT_NORMAL {
                return Err(Exit::Execution);
            }
            self.control.after_ordinary();
            self.executed += 1;
            if [41, 0, 42].get(self.executed - 1) != Some(&self.frame.gpr[0]) {
                return Err(Exit::Execution);
            }
            let _ = writeln!(
                self.trace,
                "{pc:04x}   JIT   {} B ARM64   RAX={}",
                block.code.len(),
                self.frame.gpr[0]
            );
            self.offset += block.guest_bytes;
        }
        Ok(())
    }
}

/// Run the built-in probe and negative controls with independent register files.
#[must_use]
pub fn diagnostic() -> String {
    let mut disabled = Cpu::default();
    let blocked = disabled.run(false) == Err(Exit::Disabled)
        && disabled.executed == 0
        && disabled.offset == 0;
    let mut user = Cpu {
        control: Control::with_cpl(3),
        ..Cpu::default()
    };
    let user_exit = user.run(true);
    let protection = user_exit == Err(Exit::Protection)
        && user.offset == 5
        && user.frame.gpr[0] == 41
        && user.control.cr2 == 0
        && user.executed == 1;
    let mut cpu = Cpu::default();
    let stop = cpu.run(true);
    let events = scenario::run();
    let call = scenario::fast_call();
    let pages = scenario::paging();
    let rewrite = scenario::rewrite();
    let passed = rewrite.is_ok()
        && pages.is_ok()
        && call.is_ok()
        && events.is_ok()
        && blocked
        && protection
        && stop.is_ok()
        && cpu.offset == PROBE.len()
        && cpu.translated == 3
        && cpu.executed == 3
        && cpu.control.halted
        && cpu.control.accepts_maskable(&cpu.frame)
        && cpu.control.cr2 == 41
        && cpu.frame.gpr[0] == 42;
    let result = if passed { "Correcto" } else { "Fallo" };
    let kernel_exit = stop.map_or_else(|e| format!("{e:?}"), |()| "HLT".into());
    let fault = if protection {
        "#GP(0)".to_string()
    } else {
        format!("{user_exit:?}")
    };
    let gate = if blocked {
        "bloqueado"
    } else {
        "fallo de control"
    };
    let paging=pages.map_or_else(|err|format!("MMU · fallo {err:?}"),
      |(linear,physical,result,blocks)|format!("32 bits → 64 bits · JIT × {blocks}\nCPUID · #PF(4) · CR2={linear:#x}\nINVLPG · {linear:#x} → {physical:#x} · dato={result}"));
    let modification = rewrite.map_or_else(
        |err| format!("JIT · fallo {err:?}"),
        |(hits, changes)| format!("JIT · reutilizaciones {hits} · cambios {changes}"),
    );
    let syscall = call.map_or_else(
        |err| format!("SYSCALL · fallo {err:?}"),
        |(entry, target, count)| {
            format!("SYSCALL {entry:#x} → SYSRETQ {target:#x} · JIT × {count}")
        },
    );
    let detail = events.map_or_else(
        |err| format!("Eventos · fallo {err:?}"),
        |r| {
            format!(
                "IRQ 32 · HLT → {:#x}\n#GP(0) · {:#x} → {:#x}\nIRETQ × {} · JIT × {} · RAX={}",
                r.irq.unwrap_or_default(),
                r.fault.unwrap_or_default(),
                r.resume.unwrap_or_default(),
                r.returns,
                r.blocks,
                r.rax
            )
        },
    );
    format!(
        "{result} · CPU x86-64 de prueba\n\nControl de privilegios\nCPL 0  {} · RIP {:#x} · RAX={}\nCPL 3  {} · RIP {:#x}\nSin JIT  {}\n\nInterrupciones y retorno\n{}\n\n{syscall}\n\n{paging}\n{modification}\n\nPrueba aislada sin kernel ni disco.\n\nTraza inicial\n{}",
        kernel_exit, BASE + cpu.offset as u64, cpu.frame.gpr[0],
        fault, BASE + user.offset as u64, gate, detail, cpu.trace
    )
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_prismaemu_linux_CpuProbe_run(
    env: jni::JNIEnv<'_>,
    _: jni::objects::JClass<'_>,
) -> jni::sys::jstring {
    let report = std::panic::catch_unwind(diagnostic)
        .unwrap_or_else(|_| "Fallo del diagnóstico de CPU".into());
    env.new_string(report)
        .map_or(std::ptr::null_mut(), |s| s.into_raw())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_jit_no_progress() {
        let mut cpu = Cpu::default();
        assert_eq!(cpu.run(false), Err(Exit::Disabled));
        assert_eq!((cpu.offset, cpu.executed, cpu.translated), (0, 0, 0));
    }

    #[test]
    fn guest_cr2_roundtrip_and_halt() {
        let mut cpu = Cpu::default();
        cpu.frame.gpr[0] = 0xfedc_ba98_7654_3210;
        cpu.privileged(&[15, 34, 208]).unwrap();
        cpu.frame.gpr[0] = 0;
        cpu.privileged(&[15, 32, 208]).unwrap();
        assert_eq!(cpu.frame.gpr[0], 0xfedc_ba98_7654_3210);
        cpu.privileged(&[244]).unwrap();
        assert!(cpu.control.halted);
        assert_eq!(cpu.offset, 7);
        assert_eq!(cpu.run(true), Ok(()));
        assert_eq!(cpu.offset, 7);
    }

    #[test]
    fn precise_faults() {
        for cpl in 1..=3 {
            let mut cpu = Cpu {
                control: Control::with_cpl(cpl),
                ..Cpu::default()
            };
            cpu.control.cr2 = 5;
            for bytes in [&[244][..], &[15, 34, 208], &[15, 32, 208]] {
                assert_eq!(cpu.privileged(bytes), Err(Exit::Protection));
                assert_eq!(
                    (
                        cpu.offset,
                        cpu.control.cr2,
                        cpu.frame.gpr[0],
                        cpu.control.halted
                    ),
                    (0, 5, 0, false)
                );
            }
        }
        assert_eq!(
            Cpu::default().privileged(&[15, 34, 192]),
            Err(Exit::Protection)
        );
        for bytes in [&[][..], &[15], &[15, 34], &[15, 34, 200], &[0xf0, 244]] {
            assert_eq!(Cpu::default().privileged(bytes), Err(Exit::Invalid));
        }
    }

    #[test]
    fn translation_is_not_execution() {
        #[cfg(not(target_arch = "aarch64"))]
        assert!(diagnostic().starts_with("Fallo"));
        #[cfg(target_arch = "aarch64")]
        assert!(diagnostic().starts_with("Correcto"));
    }
}
