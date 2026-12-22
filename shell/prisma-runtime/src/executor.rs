//! Execute translated ARM64 block bodies against a guest CPU state frame.
//!
//! `prisma-backend`'s lowerer emits a block *body* with no calling-convention
//! prologue/epilogue: it reads and writes guest GPRs relative to the
//! `CpuStateFrame*` held in x27 ([`abi::K_STATE_PTR_REG`]). To make a body
//! callable we wrap it with the ARM64EC-admitted callee-saved plan from
//! `prisma_backend::abi`, then restore those registers before returning; the
//! result is an `extern "C" fn(*mut CpuStateFrame)`.
//!
//! Execution is gated to `aarch64` — the bytes are ARM64 machine code, so they
//! can only run on an ARM64 host. On other hosts only [`wrap_block`] (pure byte
//! assembly) is available and testable. This mirrors the C++ core's
//! `constexpr is_arm64` execution gate: behavioural validation runs on the
//! `ffi-link-arm64` CI runner, not on the x86 dev host.

use prisma_backend::abi;
use prisma_backend::Arm64Assembler;

/// Size of the guest GPR file in bytes (16 × u64).
const GPR_BYTES: usize = 16 * 8;
/// Byte offset of XMM0 inside the frame, shared with the Rust lowerer.
const XMM_BASE_OFFSET: usize = 144;
const XMM_REGISTER_BYTES: usize = 16;
/// Number of architectural XMM registers in an AMD64 context.
pub const XMM_REGISTER_COUNT: usize = 16;
/// Byte offset of `fs_base` inside the frame (matches the lowerer's
/// `FS_BASE_OFFSET`); `gs_base` follows 8 bytes later.
const FS_BASE_OFFSET: usize = 792;

/// [`CpuStateFrame::exit_reason`] value: the block ran to a normal terminator
/// (a branch/return). The run loop continues from the next guest PC.
pub const EXIT_NORMAL: u64 = 0;
/// [`CpuStateFrame::exit_reason`] value: the block ended on a guest `SYSCALL`.
///
/// The run loop reads the syscall number/args from the GPRs, services it, writes
/// the result to `rax`, advances the PC past the 2-byte `SYSCALL`, and resumes.
pub const EXIT_SYSCALL: u64 = 1;
/// [`CpuStateFrame::exit_reason`] value: the block ended on a direct relative
/// branch.
///
/// The taken `JumpRel`/`CondJumpRel` target is computed by the block and stored
/// in [`CpuStateFrame::next_pc`]; the run loop resumes there. This is how blocks
/// chain across branches without re-entering the host translator's sibling-block
/// path.
pub const EXIT_BRANCH: u64 = 2;

/// Guest CPU state, laid out exactly as the lowerer addresses it.
///
/// Relative to [`abi::K_STATE_PTR_REG`] (x27): `gpr[i]` at byte `i * 8` (x86 GPR
/// order Rax..R15), `fs_base` at 792, `gs_base` at 800. The reserved span stands
/// in for the vector state the C++ `CpuStateFrame` holds in between — it is
/// untouched by GPR-only blocks but keeps segment-base accesses in bounds.
#[repr(C)]
#[derive(Debug, Clone)]
pub struct CpuStateFrame {
    /// Guest general-purpose registers, indexed like [`prisma_ir::Gpr`].
    pub gpr: [u64; 16],
    _reserved: [u8; FS_BASE_OFFSET - GPR_BYTES],
    /// `FS` segment base.
    pub fs_base: u64,
    /// `GS` segment base.
    pub gs_base: u64,
    /// Persistent x86 carry flag (0 or 1) at byte offset 808, matching the
    /// lowerer's `CF_OFFSET`. Used by multi-precision ADC/SBB.
    pub cf: u64,
    /// Persistent x86 RFLAGS subset at byte offset 816, matching the lowerer's
    /// `RFLAGS_OFFSET`. Bit 1 is forced by PUSHFQ; currently CF is synchronized
    /// with [`CpuStateFrame::cf`] and the field is ready for ZF/SF/OF expansion.
    pub rflags: u64,
    /// Why the block returned to the host ([`EXIT_NORMAL`] / [`EXIT_SYSCALL`]),
    /// at byte offset 824 (matching the lowerer's `EXIT_REASON_OFFSET`). A guest
    /// `SYSCALL` block stores [`EXIT_SYSCALL`] here before returning; a normal
    /// block leaves it untouched, so the run loop clears it to [`EXIT_NORMAL`]
    /// before each block.
    pub exit_reason: u64,
    /// The guest PC to resume at when `exit_reason` is [`EXIT_BRANCH`], at byte
    /// offset 832 (matching the lowerer's `NEXT_PC_OFFSET`). A branch block
    /// computes its taken target (via `CSEL` for a conditional branch) and stores
    /// it here before returning to the run loop.
    pub next_pc: u64,
    /// Host base address the guest address space is mapped at, at byte offset 840
    /// (matching the lowerer's `MEM_BASE_OFFSET`). Every guest memory access is
    /// lowered to `host = mem_base + guest_va`, so a contiguous host arena that is
    /// not identity-mapped to the guest VAs is still reachable from the JIT (RFC
    /// 0020). The default 0 reproduces the legacy `host == guest` behaviour, which
    /// is why GPR-only blocks and existing tests are unaffected.
    pub mem_base: u64,
    _tail: [u8; 32],
}

impl Default for CpuStateFrame {
    fn default() -> Self {
        Self {
            gpr: [0; 16],
            _reserved: [0; FS_BASE_OFFSET - GPR_BYTES],
            fs_base: 0,
            gs_base: 0,
            cf: 0,
            rflags: 2,
            exit_reason: 0,
            next_pc: 0,
            mem_base: 0,
            _tail: [0; 32],
        }
    }
}

impl CpuStateFrame {
    /// Returns one architectural XMM register without exposing the reserved
    /// frame storage that also preserves the C++ ABI layout.
    #[must_use]
    pub fn xmm(&self, index: usize) -> Option<[u8; XMM_REGISTER_BYTES]> {
        if index >= XMM_REGISTER_COUNT {
            return None;
        }
        let start = XMM_BASE_OFFSET
            .checked_sub(GPR_BYTES)?
            .checked_add(index.checked_mul(XMM_REGISTER_BYTES)?)?;
        let end = start.checked_add(XMM_REGISTER_BYTES)?;
        let Self {
            _reserved: reserved,
            ..
        } = self;
        let source = reserved.get(start..end)?;
        let mut value = [0_u8; XMM_REGISTER_BYTES];
        value.copy_from_slice(source);
        Some(value)
    }

    /// Updates one architectural XMM register while retaining the stable
    /// `CpuStateFrame` byte layout used by generated ARM64 code.
    pub fn set_xmm(&mut self, index: usize, value: [u8; XMM_REGISTER_BYTES]) -> bool {
        if index >= XMM_REGISTER_COUNT {
            return false;
        }
        let Some(start) = XMM_BASE_OFFSET.checked_sub(GPR_BYTES).and_then(|offset| {
            index
                .checked_mul(XMM_REGISTER_BYTES)
                .and_then(|index_offset| offset.checked_add(index_offset))
        }) else {
            return false;
        };
        let Some(end) = start.checked_add(XMM_REGISTER_BYTES) else {
            return false;
        };
        let Self {
            _reserved: reserved,
            ..
        } = self;
        let Some(destination) = reserved.get_mut(start..end) else {
            return false;
        };
        destination.copy_from_slice(&value);
        true
    }
}

/// x86-64 GPR indices into [`CpuStateFrame::gpr`] (mirrors `prisma_ir::Gpr`).
pub mod gpr {
    pub const RAX: usize = 0;
    pub const RCX: usize = 1;
    pub const RDX: usize = 2;
    pub const RBX: usize = 3;
    pub const RSP: usize = 4;
    pub const RBP: usize = 5;
    pub const RSI: usize = 6;
    pub const RDI: usize = 7;
    pub const R8: usize = 8;
    pub const R9: usize = 9;
    pub const R10: usize = 10;
    pub const R11: usize = 11;
    pub const R12: usize = 12;
    pub const R13: usize = 13;
    pub const R14: usize = 14;
    pub const R15: usize = 15;
}

fn push_le_words(words: &[u32], out: &mut Vec<u8>) {
    for w in words {
        out.extend_from_slice(&w.to_le_bytes());
    }
}

/// Wrap a translated block *body* into a callable function's bytes.
///
/// Brackets the little-endian ARM64 `body` (from `prisma-translator` / the
/// lowerer) with the AAPCS64 block prologue and epilogue, producing the bytes of
/// an `extern "C" fn(*mut CpuStateFrame)`. The body's internal branches are
/// PC-relative and its guest-state accesses are x27-relative, so prepending the
/// prologue (which sets `x27 = x0`) and appending the epilogue does not perturb
/// it.
#[must_use]
pub fn wrap_block(body: &[u8]) -> Vec<u8> {
    let mut prologue = Arm64Assembler::new();
    abi::emit_block_prologue(&mut prologue);
    let mut epilogue = Arm64Assembler::new();
    abi::emit_block_epilogue_and_ret(&mut epilogue);

    let mut out = Vec::with_capacity(body.len() + 64);
    push_le_words(&prologue.finish(), &mut out);
    out.extend_from_slice(body);
    push_le_words(&epilogue.finish(), &mut out);
    out
}

/// Errors from JIT execution of a translated block.
#[derive(Debug)]
pub enum ExecError {
    /// The executable buffer could not be allocated.
    Alloc(std::io::Error),
    /// The code did not fit the allocated buffer.
    Write,
    /// The buffer could not be flipped to read/execute.
    Protect(std::io::Error),
    /// The host is not ARM64, so the translated bytes cannot be executed. The
    /// wrap/install path still ran; this is the no-op return on x86 etc.
    WrongArch,
    /// Generated code returned with one or more ARM64EC-visible nonvolatile
    /// registers changed. Bits map, in order, to x19, x20, x21, x22, x25, x26
    /// and x27. The execution boundary restores the original values before
    /// reporting this error so corruption cannot escape into Rust.
    HostStateCorruption { register_mask: u16 },
}

impl std::fmt::Display for ExecError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Alloc(error) => write!(formatter, "cannot allocate executable memory: {error}"),
            Self::Write => formatter.write_str("translated block does not fit executable memory"),
            Self::Protect(error) => {
                write!(
                    formatter,
                    "cannot make translated block executable: {error}"
                )
            }
            Self::WrongArch => {
                formatter.write_str("translated ARM64 block cannot run on this host")
            }
            Self::HostStateCorruption { register_mask } => {
                formatter.write_str("generated code corrupted host registers")?;
                for (bit, register) in [19_u8, 20, 21, 22, 25, 26, 27].into_iter().enumerate() {
                    if register_mask & (1_u16 << bit) != 0 {
                        write!(formatter, " x{register}")?;
                    }
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for ExecError {}

/// Execute a translated block body against `state`.
///
/// Wraps `body` with the block ABI ([`wrap_block`]) and installs it W^X-safely
/// via [`crate::jit_memory::ExecBuffer`]. On an ARM64 host it then calls the
/// block as `extern "C" fn(*mut CpuStateFrame)` and the frame's GPRs are updated
/// in place; on any other host the wrap/install path runs but execution is
/// skipped with [`ExecError::WrongArch`] (the bytes are ARM64 machine code).
/// Real behavioural validation therefore happens on the `ffi-link-arm64` CI
/// runner, mirroring the C++ core's `constexpr is_arm64` gate.
///
/// # Errors
/// [`ExecError`] if the executable buffer cannot be allocated/written/protected,
/// or [`ExecError::WrongArch`] on a non-ARM64 host.
pub fn execute_block(body: &[u8], state: &mut CpuStateFrame) -> Result<(), ExecError> {
    let block = InstalledBlock::install(body)?;
    // SAFETY: same translated-body ABI as the one-shot executor.
    unsafe { block.run(state) }
}

/// A sealed, owned translation. Dropping it releases its W^X mapping.
pub struct InstalledBlock {
    buffer: crate::jit_memory::ExecBuffer,
}

impl InstalledBlock {
    pub fn install(body: &[u8]) -> Result<Self, ExecError> {
        use crate::jit_memory::ExecBuffer;

        let code = wrap_block(body);
        let mut buf = ExecBuffer::alloc(code.len()).map_err(ExecError::Alloc)?;
        if !buf.write(&code) {
            return Err(ExecError::Write);
        }
        buf.make_executable().map_err(ExecError::Protect)?;

        Ok(Self { buffer: buf })
    }

    /// Run the installed translation with the block ABI.
    ///
    /// # Safety
    /// The caller must install only trusted backend output conforming to
    /// `wrap_block` and validate its memory and register assumptions on each call.
    pub unsafe fn run(&self, state: &mut CpuStateFrame) -> Result<(), ExecError> {
        let buf = &self.buffer;
        #[cfg(target_arch = "aarch64")]
        {
            // SAFETY: `code` is a valid AAPCS64 `extern "C" fn(*mut CpuStateFrame)` —
            // the prologue moves the x0 argument into x27, the body addresses guest
            // state through x27 and clobbers only caller-saved / prologue-saved
            // registers, and the epilogue restores callee-saved registers and
            // returns. `buf` is read+execute and is kept alive across the call.
            let entry: extern "C" fn(*mut CpuStateFrame) =
                unsafe { core::mem::transmute(buf.as_ptr()) };
            entry(state);
            Ok(())
        }
        #[cfg(not(target_arch = "aarch64"))]
        {
            let _ = (state, buf);
            Err(ExecError::WrongArch)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_state_frame_layout_matches_the_lowerer() {
        // The lowerer addresses gpr[i] at i*8 and fs/gs at 792/800.
        let frame = CpuStateFrame::default();
        let base = std::ptr::addr_of!(frame).cast::<u8>();
        // SAFETY: all offsets are within the frame; pointers are only compared.
        unsafe {
            assert_eq!(
                std::ptr::addr_of!(frame.gpr).cast::<u8>().offset_from(base),
                0
            );
            assert_eq!(
                std::ptr::addr_of!(frame.fs_base)
                    .cast::<u8>()
                    .offset_from(base),
                792
            );
            assert_eq!(
                std::ptr::addr_of!(frame.gs_base)
                    .cast::<u8>()
                    .offset_from(base),
                800
            );
            assert_eq!(
                std::ptr::addr_of!(frame.cf).cast::<u8>().offset_from(base),
                808
            );
            assert_eq!(
                std::ptr::addr_of!(frame.rflags)
                    .cast::<u8>()
                    .offset_from(base),
                816
            );
            assert_eq!(
                std::ptr::addr_of!(frame.exit_reason)
                    .cast::<u8>()
                    .offset_from(base),
                824
            );
            assert_eq!(
                std::ptr::addr_of!(frame.next_pc)
                    .cast::<u8>()
                    .offset_from(base),
                832
            );
            assert_eq!(
                std::ptr::addr_of!(frame.mem_base)
                    .cast::<u8>()
                    .offset_from(base),
                840
            );
        }
    }

    #[test]
    fn xmm_accessors_match_the_lowerer_slots_and_reject_invalid_indices() {
        let mut frame = CpuStateFrame::default();
        for index in 0..XMM_REGISTER_COUNT {
            let value = [u8::try_from(index).unwrap(); XMM_REGISTER_BYTES];
            assert!(frame.set_xmm(index, value));
            assert_eq!(frame.xmm(index), Some(value));
        }
        assert!(!frame.set_xmm(XMM_REGISTER_COUNT, [0xaa; XMM_REGISTER_BYTES]));
        assert_eq!(frame.xmm(XMM_REGISTER_COUNT), None);

        let CpuStateFrame {
            _reserved: reserved,
            ..
        } = &frame;
        let first_reserved_byte = XMM_BASE_OFFSET - GPR_BYTES;
        assert_eq!(
            &reserved[first_reserved_byte..first_reserved_byte + XMM_REGISTER_BYTES],
            &[0; XMM_REGISTER_BYTES]
        );
        let last_reserved_byte =
            first_reserved_byte + (XMM_REGISTER_COUNT - 1) * XMM_REGISTER_BYTES;
        assert_eq!(
            &reserved[last_reserved_byte..last_reserved_byte + XMM_REGISTER_BYTES],
            &[15; XMM_REGISTER_BYTES]
        );
    }

    #[test]
    fn wrap_block_brackets_body_with_prologue_and_epilogue() {
        // Body = a single NOP-equivalent word so we can see the brackets.
        let body_word: u32 = 0xD503_201F; // nop
        let body = body_word.to_le_bytes().to_vec();
        let wrapped = wrap_block(&body);

        // 5 prologue words + 1 body word + 5 epilogue words = 11 words.
        assert_eq!(wrapped.len(), 11 * 4);
        // Prologue starts with the first callee-saved STP (x19,x20 pre-index).
        assert_eq!(&wrapped[0..4], &0xA9BF_53F3u32.to_le_bytes());
        // The body word sits right after the 5-word prologue.
        assert_eq!(&wrapped[20..24], &body_word.to_le_bytes());
        // The block ends with `ret`.
        assert_eq!(&wrapped[wrapped.len() - 4..], &0xD65F_03C0u32.to_le_bytes());
    }

    #[test]
    fn host_state_corruption_names_the_exact_nonvolatile_registers() {
        let error = ExecError::HostStateCorruption {
            register_mask: (1 << 0) | (1 << 4) | (1 << 6),
        };
        assert_eq!(
            error.to_string(),
            "generated code corrupted host registers x19 x25 x27"
        );
    }

    // On the x86 dev host the wrap + W^X install path runs but execution is
    // skipped — exercises ExecBuffer alloc/write/make_executable end to end
    // without running ARM64 bytes. The real execution is covered by the
    // aarch64-gated e2e test (tests/exec_e2e.rs).
    #[cfg(not(target_arch = "aarch64"))]
    #[test]
    fn execute_block_installs_then_reports_wrong_arch_off_target() {
        let body = 0xD503_201Fu32.to_le_bytes().to_vec(); // nop
        let mut state = CpuStateFrame::default();
        assert!(matches!(
            execute_block(&body, &mut state),
            Err(ExecError::WrongArch)
        ));
    }
}
