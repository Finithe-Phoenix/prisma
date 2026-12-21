use std::borrow::Cow;
#[cfg(not(all(windows, target_arch = "arm64ec")))]
use std::cell::Cell;
use std::collections::BTreeMap;
use std::fmt;
#[cfg(test)]
use std::sync::atomic::AtomicU64;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

use prisma_runtime::executor::{
    gpr, CpuStateFrame, ExecError, EXIT_BRANCH, EXIT_NORMAL, EXIT_SYSCALL, XMM_REGISTER_COUNT,
};
use prisma_translator::{BlockTranslation, TranslateError, Translator};

#[cfg(any(test, all(windows, target_arch = "arm64ec")))]
const PROVIDER_OWNED_MAPPING_SLOT: usize = 2;

// Wine exposes EmulatorData to the emulator provider. Slots 0 and 1 bind the
// active JIT frame; slot 2 identifies a scoped provider-owned mapping.
#[cfg(any(test, all(windows, target_arch = "arm64ec")))]
static PROVIDER_OWNED_MAPPING_SENTINEL: u8 = 0;

#[cfg(any(test, all(windows, target_arch = "arm64ec")))]
fn provider_owned_mapping_sentinel() -> *mut std::ffi::c_void {
    std::ptr::addr_of!(PROVIDER_OWNED_MAPPING_SENTINEL) as *mut std::ffi::c_void
}

#[cfg(any(test, all(windows, target_arch = "arm64ec")))]
fn provider_owned_mapping_active_in_area(area: &ChpeV2CpuAreaInfo) -> bool {
    area.emulator_data[PROVIDER_OWNED_MAPPING_SLOT] == provider_owned_mapping_sentinel()
}

#[cfg(all(windows, target_arch = "arm64ec"))]
pub fn provider_owned_mapping_active() -> bool {
    // SAFETY: Wine invokes the callback on the current simulation thread. A
    // missing CHPE area cannot belong to the provider allocation window.
    unsafe { current_wine_cpu_area() }
        .map(|area| provider_owned_mapping_active_in_area(area))
        .unwrap_or(false)
}

#[cfg(any(test, all(windows, target_arch = "arm64ec")))]
pub struct ProviderOwnedMappingGuard {
    slot: *mut *mut std::ffi::c_void,
    previous: *mut std::ffi::c_void,
}

#[cfg(any(test, all(windows, target_arch = "arm64ec")))]
impl ProviderOwnedMappingGuard {
    #[cfg(all(windows, target_arch = "arm64ec"))]
    fn enter() -> Result<Self, ExecError> {
        // SAFETY: JIT allocation runs synchronously on Wine's current
        // simulation thread, whose CHPE area outlives this scoped guard.
        let area = unsafe { current_wine_cpu_area() }.map_err(|_| {
            ExecError::Alloc(std::io::Error::new(
                std::io::ErrorKind::NotConnected,
                "Wine CHPE CPU area unavailable during provider JIT allocation",
            ))
        })?;
        Ok(Self::enter_for_area(area))
    }

    #[cfg(all(windows, target_arch = "arm64ec"))]
    pub fn enter_if_available() -> Option<Self> {
        // SAFETY: this is an allocation-free probe of the current TEB. Provider
        // allocations outside Wine simulation simply have no callback window.
        unsafe { current_wine_cpu_area() }
            .ok()
            .map(Self::enter_for_area)
    }

    fn enter_for_area(area: &mut ChpeV2CpuAreaInfo) -> Self {
        let previous = area.emulator_data[PROVIDER_OWNED_MAPPING_SLOT];
        area.emulator_data[PROVIDER_OWNED_MAPPING_SLOT] = provider_owned_mapping_sentinel();
        Self {
            slot: &raw mut area.emulator_data[PROVIDER_OWNED_MAPPING_SLOT],
            previous,
        }
    }
}

#[cfg(any(test, all(windows, target_arch = "arm64ec")))]
impl Drop for ProviderOwnedMappingGuard {
    fn drop(&mut self) {
        // SAFETY: the CHPE area remains live for the synchronous allocation
        // window and nested guards restore the pointer they observed.
        unsafe { self.slot.write(self.previous) };
    }
}

#[cfg(not(all(windows, target_arch = "arm64ec")))]
thread_local! {
    static ACTIVE_JIT_FRAME: Cell<*mut CpuStateFrame> = const { Cell::new(std::ptr::null_mut()) };
    static ACTIVE_JIT_RIP: Cell<u64> = const { Cell::new(0) };
}

#[cfg(any(test, all(windows, target_arch = "arm64ec")))]
struct ActiveJitFrameGuard {
    #[cfg(not(all(windows, target_arch = "arm64ec")))]
    previous_frame: *mut CpuStateFrame,
    #[cfg(not(all(windows, target_arch = "arm64ec")))]
    previous_rip: u64,
}

#[cfg(any(test, all(windows, target_arch = "arm64ec")))]
impl ActiveJitFrameGuard {
    fn enter(frame: &mut CpuStateFrame, rip: u64) -> Self {
        #[cfg(all(windows, target_arch = "arm64ec"))]
        unsafe {
            if let Ok(area) = current_wine_cpu_area() {
                area.emulator_data[0] = (frame as *mut CpuStateFrame).cast();
                area.emulator_data[1] = rip as usize as *mut std::ffi::c_void;
            }
        }
        #[cfg(not(all(windows, target_arch = "arm64ec")))]
        let previous_frame = ACTIVE_JIT_FRAME.replace(frame);
        #[cfg(not(all(windows, target_arch = "arm64ec")))]
        let previous_rip = ACTIVE_JIT_RIP.replace(rip);
        Self {
            #[cfg(not(all(windows, target_arch = "arm64ec")))]
            previous_frame,
            #[cfg(not(all(windows, target_arch = "arm64ec")))]
            previous_rip,
        }
    }
}

#[cfg(any(test, all(windows, target_arch = "arm64ec")))]
impl Drop for ActiveJitFrameGuard {
    fn drop(&mut self) {
        #[cfg(all(windows, target_arch = "arm64ec"))]
        unsafe {
            if let Ok(area) = current_wine_cpu_area() {
                // Prisma never nests generated blocks on one Wine thread. The
                // frame is valid only for the dynamic extent of the `blr`; a
                // native exception after that boundary must not observe stale
                // guest state restored from an earlier provider callback.
                area.emulator_data[0] = std::ptr::null_mut();
                area.emulator_data[1] = std::ptr::null_mut();
            }
        }
        #[cfg(not(all(windows, target_arch = "arm64ec")))]
        {
            ACTIVE_JIT_RIP.set(self.previous_rip);
            ACTIVE_JIT_FRAME.set(self.previous_frame);
        }
    }
}

// The private module's parent owns Wine's exception callbacks and is the only
// caller allowed to consume this thread-local publication.
#[allow(clippy::redundant_pub_crate)]
pub(super) unsafe fn reset_active_exception_context(context: *mut Arm64EcContext) -> bool {
    #[cfg(all(windows, target_arch = "arm64ec"))]
    let (frame, block_rip) = unsafe {
        match current_wine_cpu_area() {
            Ok(area) => {
                let active = (
                    area.emulator_data[0].cast::<CpuStateFrame>(),
                    area.emulator_data[1] as usize as u64,
                );
                // Wine continues through its exception dispatcher after this
                // callback and can abandon the JIT Rust stack non-locally.
                // Consume the per-thread publication here instead of relying
                // on `ActiveJitFrameGuard::drop` to run on that path.
                area.emulator_data[0] = std::ptr::null_mut();
                area.emulator_data[1] = std::ptr::null_mut();
                active
            }
            Err(_) => (std::ptr::null_mut(), 0),
        }
    };
    #[cfg(not(all(windows, target_arch = "arm64ec")))]
    let frame = ACTIVE_JIT_FRAME.replace(std::ptr::null_mut());
    #[cfg(not(all(windows, target_arch = "arm64ec")))]
    let block_rip = ACTIVE_JIT_RIP.replace(0);
    if frame.is_null() || context.is_null() {
        return false;
    }
    // The JIT publishes a boundary before every fused x64 instruction. Fall
    // back to the block start only if a fault precedes the first marker.
    let precise_rip = unsafe { (*frame).next_pc };
    let rip = if precise_rip != 0 {
        precise_rip
    } else {
        block_rip
    };
    if rip == 0 {
        return false;
    }
    // SAFETY: the guard owns a live dispatch-stack frame for this exact thread,
    // while Wine owns the mutable exception context for this callback.
    unsafe { (*context).store_frame(&*frame, rip) };
    true
}

#[cfg(any(test, all(windows, target_arch = "arm64ec")))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct WineSyscallEntry {
    name: &'static [u8],
    argument_bytes: u16,
}

#[cfg(any(test, all(windows, target_arch = "arm64ec")))]
include!(concat!(env!("OUT_DIR"), "/wine_syscalls.rs"));

#[cfg(any(test, all(windows, target_arch = "arm64ec")))]
const MAX_WIN64_SYSCALL_ARGUMENTS: usize = 16;

/// One 128-bit register in Wine's AMD64-compatible context layout.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct XmmRegister {
    pub low: u64,
    pub high: u64,
}

/// Wine-owned tail of `ARM64EC_NT_CONTEXT`, starting at offset `0x100`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Arm64EcContextTail {
    x87_prefix: [u8; 0x20],
    pub arm64_lr: u64,
    arm64_x16_0: u16,
    arm64_alias_reserved_0: [u8; 6],
    arm64_x6: u64,
    arm64_x16_1: u16,
    arm64_alias_reserved_1: [u8; 6],
    arm64_x7: u64,
    arm64_x16_2: u16,
    arm64_alias_reserved_2: [u8; 6],
    pub arm64_x9: u64,
    arm64_x16_3: u16,
    arm64_alias_reserved_3: [u8; 6],
    arm64_x10: u64,
    arm64_x17_0: u16,
    arm64_alias_reserved_4: [u8; 6],
    arm64_x11: u64,
    arm64_x17_1: u16,
    arm64_alias_reserved_5: [u8; 6],
    arm64_x12: u64,
    arm64_x17_2: u16,
    arm64_alias_reserved_6: [u8; 6],
    arm64_x15: u64,
    arm64_x17_3: u16,
    arm64_alias_reserved_7: [u8; 6],
    xmm: [XmmRegister; XMM_REGISTER_COUNT],
    xsave_reserved: [[u8; 0x20]; 3],
    vector_register: [XmmRegister; 26],
    vector_control: u64,
    debug_control: u64,
    last_branch_to_rip: u64,
    last_branch_from_rip: u64,
    last_exception_to_rip: u64,
    last_exception_from_rip: u64,
}

impl XmmRegister {
    fn from_bytes(bytes: [u8; 16]) -> Self {
        let mut low = [0_u8; 8];
        let mut high = [0_u8; 8];
        low.copy_from_slice(&bytes[..8]);
        high.copy_from_slice(&bytes[8..]);
        Self {
            low: u64::from_le_bytes(low),
            high: u64::from_le_bytes(high),
        }
    }

    fn to_bytes(self) -> [u8; 16] {
        let mut bytes = [0_u8; 16];
        bytes[..8].copy_from_slice(&self.low.to_le_bytes());
        bytes[8..].copy_from_slice(&self.high.to_le_bytes());
        bytes
    }
}

/// Wine 11.14's complete `ARM64EC_NT_CONTEXT` byte layout.
///
/// The unusual ARM register names are the documented ARM64EC aliases for the
/// corresponding AMD64 registers. Prisma synchronizes all integer, control and
/// XMM state used by translated code and preserves the remaining Wine-owned
/// context bytes in place.
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Arm64EcContext {
    pub p1_home: u64,
    pub p2_home: u64,
    pub p3_home: u64,
    pub p4_home: u64,
    pub p5_home: u64,
    pub p6_home: u64,
    pub context_flags: u32,
    pub mx_csr: u32,
    pub seg_cs: u16,
    pub seg_ds: u16,
    pub seg_es: u16,
    pub seg_fs: u16,
    pub seg_gs: u16,
    pub seg_ss: u16,
    pub e_flags: u32,
    pub dr0: u64,
    pub dr1: u64,
    pub dr2: u64,
    pub dr3: u64,
    pub dr6: u64,
    pub dr7: u64,
    pub x8_rax: u64,
    pub x0_rcx: u64,
    pub x1_rdx: u64,
    pub x27_rbx: u64,
    pub sp_rsp: u64,
    pub fp_rbp: u64,
    pub x25_rsi: u64,
    pub x26_rdi: u64,
    pub x2_r8: u64,
    pub x3_r9: u64,
    pub x4_r10: u64,
    pub x5_r11: u64,
    pub x19_r12: u64,
    pub x20_r13: u64,
    pub x21_r14: u64,
    pub x22_r15: u64,
    pub pc_rip: u64,
    pub tail: Arm64EcContextTail,
}

impl Arm64EcContext {
    /// Returns one AMD64-visible XMM register from Wine's live context.
    #[must_use]
    pub fn xmm(&self, index: usize) -> Option<XmmRegister> {
        self.tail.xmm.get(index).copied()
    }

    /// Updates one AMD64-visible XMM register in Wine's live context.
    pub fn set_xmm(&mut self, index: usize, value: XmmRegister) -> bool {
        let Some(destination) = self.tail.xmm.get_mut(index) else {
            return false;
        };
        *destination = value;
        true
    }

    /// Copies Wine's AMD64-visible register state into the stable Prisma frame.
    #[must_use]
    pub fn load_frame(&self) -> CpuStateFrame {
        let mut frame = CpuStateFrame::default();
        frame.gpr[gpr::RAX] = self.x8_rax;
        frame.gpr[gpr::RCX] = self.x0_rcx;
        frame.gpr[gpr::RDX] = self.x1_rdx;
        frame.gpr[gpr::RBX] = self.x27_rbx;
        frame.gpr[gpr::RSP] = self.sp_rsp;
        frame.gpr[gpr::RBP] = self.fp_rbp;
        frame.gpr[gpr::RSI] = self.x25_rsi;
        frame.gpr[gpr::RDI] = self.x26_rdi;
        frame.gpr[gpr::R8] = self.x2_r8;
        frame.gpr[gpr::R9] = self.x3_r9;
        frame.gpr[gpr::R10] = self.x4_r10;
        frame.gpr[gpr::R11] = self.x5_r11;
        frame.gpr[gpr::R12] = self.x19_r12;
        frame.gpr[gpr::R13] = self.x20_r13;
        frame.gpr[gpr::R14] = self.x21_r14;
        frame.gpr[gpr::R15] = self.x22_r15;
        frame.rflags = u64::from(self.e_flags);
        frame.cf = frame.rflags & 1;
        for (index, value) in self.tail.xmm.iter().copied().enumerate() {
            let _ = frame.set_xmm(index, value.to_bytes());
        }
        frame
    }

    /// Commits Prisma's translated register state back to Wine's live context.
    pub fn store_frame(&mut self, frame: &CpuStateFrame, rip: u64) {
        self.x8_rax = frame.gpr[gpr::RAX];
        self.x0_rcx = frame.gpr[gpr::RCX];
        self.x1_rdx = frame.gpr[gpr::RDX];
        self.x27_rbx = frame.gpr[gpr::RBX];
        self.sp_rsp = frame.gpr[gpr::RSP];
        self.fp_rbp = frame.gpr[gpr::RBP];
        self.x25_rsi = frame.gpr[gpr::RSI];
        self.x26_rdi = frame.gpr[gpr::RDI];
        self.x2_r8 = frame.gpr[gpr::R8];
        self.x3_r9 = frame.gpr[gpr::R9];
        self.x4_r10 = frame.gpr[gpr::R10];
        self.x5_r11 = frame.gpr[gpr::R11];
        self.x19_r12 = frame.gpr[gpr::R12];
        self.x20_r13 = frame.gpr[gpr::R13];
        self.x21_r14 = frame.gpr[gpr::R14];
        self.x22_r15 = frame.gpr[gpr::R15];
        #[allow(clippy::cast_possible_truncation)]
        {
            // AMD64 EFLAGS is exactly the low 32 bits of the runtime RFLAGS.
            self.e_flags = frame.rflags as u32;
        }
        self.pc_rip = rip;
        for (index, destination) in self.tail.xmm.iter_mut().enumerate() {
            if let Some(value) = frame.xmm(index) {
                *destination = XmmRegister::from_bytes(value);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DispatchLimits {
    pub max_blocks: usize,
    pub max_fetch_bytes: usize,
    pub max_instructions_per_block: usize,
}

impl Default for DispatchLimits {
    fn default() -> Self {
        Self {
            // Cancellation is checked on every block, so a long-lived
            // dispatch can retain its translator/cache without weakening
            // shutdown responsiveness.
            max_blocks: 1_000_000,
            // An x86 instruction cannot exceed 15 bytes. Avoid a page-sized
            // ReadProcessMemory allocation for every single-instruction step.
            max_fetch_bytes: 15,
            // Keep fusion deliberately shallow while the exact GuestPc state
            // barrier is validated against the Go runtime under Wine.
            max_instructions_per_block: 1,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DispatchStop {
    Cancelled,
    BlockLimit,
    NativeTransitionRequired,
    NativeReturnRequired,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DispatchReport {
    pub stop: DispatchStop,
    pub blocks: usize,
    pub instructions: usize,
    pub rip: u64,
}

#[derive(Debug)]
pub enum DispatchError {
    InvalidLimits,
    MemoryRead { rip: u64, detail: String },
    Translation { rip: u64, source: TranslateError },
    Execution { rip: u64, source: ExecError },
    UnsupportedSyscall { rip: u64 },
    UnknownSyscall { rip: u64, id: u64 },
    SyscallArguments { rip: u64, id: u64, detail: String },
    SyscallResolution { rip: u64, id: u64, name: String },
    UnknownExitReason { rip: u64, reason: u64 },
    ContextUnavailable,
}

impl fmt::Display for DispatchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLimits => formatter.write_str("dispatch limits must all be non-zero"),
            Self::MemoryRead { rip, detail } => {
                write!(formatter, "cannot read guest code at {rip:#x}: {detail}")
            }
            Self::Translation { rip, source } => {
                write!(formatter, "translation failed at {rip:#x}: {source}")
            }
            Self::Execution { rip, source } => {
                write!(formatter, "ARM64 execution failed at {rip:#x}: {source}")
            }
            Self::UnsupportedSyscall { rip } => write!(
                formatter,
                "Win64 syscall dispatch is not connected for block at {rip:#x}"
            ),
            Self::UnknownSyscall { rip, id } => {
                write!(
                    formatter,
                    "unknown Wine 11.14 Win64 syscall {id:#x} at {rip:#x}"
                )
            }
            Self::SyscallArguments { rip, id, detail } => write!(
                formatter,
                "cannot marshal Wine Win64 syscall {id:#x} at {rip:#x}: {detail}"
            ),
            Self::SyscallResolution { rip, id, name } => write!(
                formatter,
                "cannot resolve Wine Win64 syscall {id:#x} ({name}) at {rip:#x}"
            ),
            Self::UnknownExitReason { rip, reason } => {
                write!(formatter, "block at {rip:#x} returned exit reason {reason}")
            }
            Self::ContextUnavailable => formatter
                .write_str("Wine ARM64EC CPU area is unavailable on this target or calling thread"),
        }
    }
}

impl std::error::Error for DispatchError {}

#[cfg(any(test, all(windows, target_arch = "arm64ec")))]
impl DispatchError {
    pub(super) fn diagnostic_marker(&self) -> &'static [u8] {
        match self {
            Self::InvalidLimits => b"prisma-error: invalid-limits\n",
            Self::MemoryRead { .. } => b"prisma-error: memory-read\n",
            Self::Translation { source, .. } => match source {
                TranslateError::Decode(_) => b"prisma-error: translation-decode\n",
                TranslateError::Lower(_) => b"prisma-error: translation-lower\n",
                TranslateError::Truncated { .. } => b"prisma-error: translation-truncated\n",
            },
            Self::Execution { source, .. } => match source {
                ExecError::Alloc(error) => match (error.raw_os_error(), error.kind()) {
                    (Some(_), _) => b"prisma-error: execution-alloc-os\n",
                    (_, std::io::ErrorKind::NotConnected) => {
                        b"prisma-error: execution-alloc-context\n"
                    }
                    (_, std::io::ErrorKind::WouldBlock) => b"prisma-error: execution-alloc-busy\n",
                    (_, std::io::ErrorKind::InvalidInput) => {
                        b"prisma-error: execution-alloc-size\n"
                    }
                    _ => b"prisma-error: execution-alloc-budget\n",
                },
                ExecError::Write => b"prisma-error: execution-write\n",
                ExecError::Protect(_) => b"prisma-error: execution-protect\n",
                ExecError::WrongArch => b"prisma-error: execution-wrong-arch\n",
                ExecError::HostStateCorruption { .. } => b"prisma-error: execution-host-state\n",
            },
            Self::UnsupportedSyscall { .. } => b"prisma-error: unsupported-syscall\n",
            Self::UnknownSyscall { .. } => b"prisma-error: unknown-syscall\n",
            Self::SyscallArguments { .. } => b"prisma-error: syscall-arguments\n",
            Self::SyscallResolution { .. } => b"prisma-error: syscall-resolution\n",
            Self::UnknownExitReason { .. } => b"prisma-error: unknown-exit-reason\n",
            Self::ContextUnavailable => b"prisma-error: context-unavailable\n",
        }
    }
}

/// Safe source of already-mapped Wine guest code.
pub trait GuestMemory {
    /// Return at most `max_len` bytes starting at `rip`.
    ///
    /// # Errors
    ///
    /// Returns a diagnostic when the mapped guest range cannot be read.
    fn read_code(&self, rip: u64, max_len: usize) -> Result<Vec<u8>, String>;

    /// Fetch code into caller storage when the memory source supports it.
    ///
    /// # Errors
    /// Returns the same read failures as `read_code`.
    fn fetch_code<'a>(
        &self,
        rip: u64,
        max_len: usize,
        _scratch: &'a mut [u8],
    ) -> Result<Cow<'a, [u8]>, String> {
        self.read_code(rip, max_len).map(Cow::Owned)
    }

    /// Read an exact already-mapped guest data range.
    ///
    /// # Errors
    ///
    /// Returns a diagnostic when the mapped range cannot be read completely.
    fn read_data(&self, address: u64, length: usize) -> Result<Vec<u8>, String> {
        let _ = (address, length);
        Err("guest data reads are unavailable for this memory source".to_owned())
    }
}

#[cfg(any(test, all(windows, target_arch = "arm64ec")))]
fn wine_syscall_entry(id: u64) -> Option<&'static WineSyscallEntry> {
    usize::try_from(id)
        .ok()
        .and_then(|index| WINE_SYSCALLS.get(index))
}

#[cfg(any(test, all(windows, target_arch = "arm64ec")))]
fn marshal_win64_syscall_arguments<M: GuestMemory>(
    memory: &M,
    frame: &CpuStateFrame,
    argument_bytes: u16,
) -> Result<Vec<u64>, String> {
    let argument_count = usize::from(argument_bytes / 8);
    if argument_bytes % 8 != 0 || argument_count > MAX_WIN64_SYSCALL_ARGUMENTS {
        return Err(format!("unsupported argument byte count {argument_bytes}"));
    }

    let mut arguments = Vec::with_capacity(argument_count);
    let register_arguments = [
        frame.gpr[gpr::R10],
        frame.gpr[gpr::RDX],
        frame.gpr[gpr::R8],
        frame.gpr[gpr::R9],
    ];
    arguments.extend_from_slice(&register_arguments[..argument_count.min(4)]);

    let stack_argument_count = argument_count.saturating_sub(4);
    if stack_argument_count != 0 {
        let stack_start = frame.gpr[gpr::RSP]
            .checked_add(0x28)
            .ok_or_else(|| "RSP overflow while locating Win64 stack arguments".to_owned())?;
        let byte_count = stack_argument_count
            .checked_mul(8)
            .ok_or_else(|| "Win64 stack argument size overflow".to_owned())?;
        let bytes = memory.read_data(stack_start, byte_count)?;
        if bytes.len() != byte_count {
            return Err(format!(
                "short Win64 stack read: expected {byte_count} bytes, got {}",
                bytes.len()
            ));
        }
        for chunk in bytes.chunks_exact(8) {
            let mut value = [0_u8; 8];
            value.copy_from_slice(chunk);
            arguments.push(u64::from_le_bytes(value));
        }
    }
    Ok(arguments)
}

#[cfg(all(windows, target_arch = "arm64ec"))]
fn dispatch_win64_syscall<M: GuestMemory>(
    memory: &M,
    frame: &CpuStateFrame,
    rip: u64,
) -> Result<i32, DispatchError> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleA(name: *const u8) -> *mut std::ffi::c_void;
        fn GetProcAddress(
            module: *mut std::ffi::c_void,
            name: *const u8,
        ) -> *const std::ffi::c_void;
    }

    let id = frame.gpr[gpr::RAX];
    let entry = wine_syscall_entry(id).ok_or(DispatchError::UnknownSyscall { rip, id })?;
    let arguments = marshal_win64_syscall_arguments(memory, frame, entry.argument_bytes)
        .map_err(|detail| DispatchError::SyscallArguments { rip, id, detail })?;
    // SAFETY: both byte strings are statically generated NUL-terminated ASCII.
    let module = unsafe { GetModuleHandleA(c"ntdll.dll".as_ptr().cast()) };
    let address = if module.is_null() {
        std::ptr::null()
    } else {
        // SAFETY: `entry.name` is a generated NUL-terminated ASCII export name.
        unsafe { GetProcAddress(module, entry.name.as_ptr()) }
    };
    if address.is_null() {
        let name = String::from_utf8_lossy(&entry.name[..entry.name.len() - 1]).into_owned();
        return Err(DispatchError::SyscallResolution { rip, id, name });
    }
    // SAFETY: the export address and exact ABI argument list were validated
    // against the generated Wine table above.
    Ok(unsafe { invoke_win64_syscall(address, &arguments) })
}

#[cfg(not(all(windows, target_arch = "arm64ec")))]
const fn dispatch_win64_syscall<M: GuestMemory>(
    _memory: &M,
    _frame: &CpuStateFrame,
    rip: u64,
) -> Result<i32, DispatchError> {
    Err(DispatchError::UnsupportedSyscall { rip })
}

#[cfg(all(windows, target_arch = "arm64ec"))]
fn is_arm64ec_code(address: u64) -> bool {
    if is_main_amd64_image_address(address) {
        return false;
    }

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn RtlIsEcCode(address: usize) -> u8;
    }

    usize::try_from(address)
        .ok()
        // SAFETY: Wine's ntdll validates the address through its EC bitmap and
        // does not dereference the target page.
        .is_some_and(|address| unsafe { RtlIsEcCode(address) != 0 })
}

#[cfg(all(windows, target_arch = "arm64ec"))]
fn is_main_amd64_image_address(address: u64) -> bool {
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn RtlPcToFileHeader(
            pc: *const std::ffi::c_void,
            base: *mut *mut std::ffi::c_void,
        ) -> *mut std::ffi::c_void;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut std::ffi::c_void;
    }

    let Ok(pc) = usize::try_from(address) else {
        return false;
    };
    let mut module_base = std::ptr::null_mut();
    // SAFETY: both calls only query loader metadata for the live process.
    let mapped_base =
        unsafe { RtlPcToFileHeader(pc as *const std::ffi::c_void, &raw mut module_base) };
    // SAFETY: a null module name requests the process executable.
    let main_module = unsafe { GetModuleHandleW(std::ptr::null()) };
    !mapped_base.is_null() && module_base == main_module
}

#[cfg(any(test, all(windows, target_arch = "arm64ec")))]
fn arm64ec_stack_argument_base(stack: u64) -> Result<u64, DispatchError> {
    stack
        .checked_add(8)
        .ok_or_else(|| DispatchError::MemoryRead {
            rip: stack,
            detail: "x64 stack overflow while entering ARM64EC".to_owned(),
        })
}

#[cfg(all(windows, target_arch = "arm64ec"))]
enum Arm64EcEntry {
    Native,
    Returned(u64),
}

#[cfg(any(test, all(windows, target_arch = "arm64ec")))]
fn complete_loaded_module_return(
    frame: &mut CpuStateFrame,
    stack: u64,
    return_address: u64,
    module: u64,
) -> Result<u64, DispatchError> {
    frame.gpr[gpr::RAX] = module;
    frame.gpr[gpr::RSP] = arm64ec_stack_argument_base(stack)?;
    Ok(return_address)
}

#[cfg(any(test, all(windows, target_arch = "arm64ec")))]
const fn loaded_module_reuse_flags(flags: u64) -> bool {
    const LOAD_LIBRARY_SEARCH_SYSTEM32: u64 = 0x0000_0800;
    flags == 0 || flags == LOAD_LIBRARY_SEARCH_SYSTEM32
}

#[cfg(all(windows, target_arch = "arm64ec"))]
fn prepare_arm64ec_entry<M: GuestMemory>(
    context: &mut Arm64EcContext,
    frame: &mut CpuStateFrame,
    memory: &M,
    target: u64,
) -> Result<Arm64EcEntry, DispatchError> {
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn RtlPcToFileHeader(
            pc: *const std::ffi::c_void,
            base: *mut *mut std::ffi::c_void,
        ) -> *mut std::ffi::c_void;
    }
    let return_thunk = crate::ret_to_entry_thunk_address();
    if target == return_thunk {
        context.store_frame(frame, target);
        context.tail.arm64_lr = 0;
        return Ok(Arm64EcEntry::Native);
    }

    let stack = frame.gpr[gpr::RSP];
    let return_bytes = memory
        .read_data(stack, 8)
        .map_err(|detail| DispatchError::MemoryRead { rip: stack, detail })?;
    let return_address = u64::from_le_bytes(return_bytes.as_slice().try_into().map_err(|_| {
        DispatchError::MemoryRead {
            rip: stack,
            detail: "short x64 return-address read".to_owned(),
        }
    })?);
    let metadata_address = target.checked_sub(4).ok_or(DispatchError::MemoryRead {
        rip: target,
        detail: "ARM64EC entry metadata underflow".to_owned(),
    })?;
    let metadata =
        memory
            .read_data(metadata_address, 4)
            .map_err(|detail| DispatchError::MemoryRead {
                rip: metadata_address,
                detail,
            })?;
    let raw_offset = i32::from_le_bytes(metadata.as_slice().try_into().map_err(|_| {
        DispatchError::MemoryRead {
            rip: metadata_address,
            detail: "short ARM64EC entry-metadata read".to_owned(),
        }
    })?);
    let entry_offset = i64::from(raw_offset & !3);
    let entry = target.wrapping_add_signed(entry_offset);
    let stack_arguments = arm64ec_stack_argument_base(stack)?;
    frame.gpr[gpr::RSP] = stack_arguments;
    context.store_frame(frame, entry);
    // ARM64EC entry thunks use x4 as a pointer to the x64 home/stack argument
    // area. With the return address consumed, [x4 + 0x20] is the fifth x64
    // argument at the original [rsp + 0x28]. R10 is volatile across the call.
    context.x4_r10 = stack_arguments;
    context.tail.arm64_lr = return_address;
    context.tail.arm64_x9 = target;
    let mut module_base = std::ptr::null_mut();
    // SAFETY: the routine only queries loader metadata for this mapped address.
    let _ = unsafe {
        RtlPcToFileHeader(
            target as usize as *const std::ffi::c_void,
            &raw mut module_base,
        )
    };
    let module_base_address = module_base as usize as u64;
    let target_rva = target.wrapping_sub(module_base_address);
    if target_rva == 0x9_b6e4 {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetModuleHandleW(name: *const u16) -> *mut std::ffi::c_void;
        }
        #[link(name = "ntdll")]
        unsafe extern "system" {
            fn LdrAddRefDll(flags: u32, module: *mut std::ffi::c_void) -> i32;
        }
        // SAFETY: RCX is the live LoadLibraryExW UTF-16 argument.
        let loaded = unsafe { GetModuleHandleW(frame.gpr[gpr::RCX] as usize as *const u16) };
        let kernelbase = "kernelbase.dll"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<_>>();
        let module_matches = module_base == unsafe { GetModuleHandleW(kernelbase.as_ptr()) };
        let file_is_null = frame.gpr[gpr::RDX] == 0;
        let flags_allow_reuse = loaded_module_reuse_flags(frame.gpr[gpr::R8]);
        let add_ref_status =
            if module_matches && file_is_null && flags_allow_reuse && !loaded.is_null() {
                // SAFETY: `loaded` is a live module handle returned on this thread.
                Some(unsafe { LdrAddRefDll(0, loaded) })
            } else {
                None
            };
        if add_ref_status.is_some_and(|status| status >= 0) {
            let next = complete_loaded_module_return(
                frame,
                stack,
                return_address,
                loaded as usize as u64,
            )?;
            context.store_frame(frame, next);
            return Ok(Arm64EcEntry::Returned(next));
        }
    }
    Ok(Arm64EcEntry::Native)
}

#[cfg(not(all(windows, target_arch = "arm64ec")))]
const fn is_arm64ec_code(_address: u64) -> bool {
    false
}

#[cfg(all(windows, target_arch = "arm64ec"))]
fn initialize_windows_segment_bases(frame: &mut CpuStateFrame) {
    let teb: u64;
    // SAFETY: Windows ARM64 reserves x18 for the current TEB. Wine exposes the
    // same TEB to AMD64 code through GS, matching Windows' x64 ABI.
    unsafe { core::arch::asm!("mov {}, x18", out(reg) teb) };
    frame.gs_base = teb;
}

#[cfg(not(all(windows, target_arch = "arm64ec")))]
const fn initialize_windows_segment_bases(_frame: &mut CpuStateFrame) {}

#[cfg(all(windows, target_arch = "arm64ec"))]
unsafe fn invoke_win64_syscall(address: *const std::ffi::c_void, arguments: &[u64]) -> i32 {
    macro_rules! call {
        ($($index:tt),*) => {{
            // SAFETY: `address` is an ntdll Nt* export selected from Wine's
            // exact 11.14 syscall table. Each match arm casts it to the exact
            // argument count recorded by that same table.
            let function: unsafe extern "system" fn($(call!(@ty $index)),*) -> i32 =
                unsafe { core::mem::transmute(address) };
            unsafe { function($(arguments[$index]),*) }
        }};
        (@ty $index:tt) => { u64 };
    }

    match arguments.len() {
        0 => call!(),
        1 => call!(0),
        2 => call!(0, 1),
        3 => call!(0, 1, 2),
        4 => call!(0, 1, 2, 3),
        5 => call!(0, 1, 2, 3, 4),
        6 => call!(0, 1, 2, 3, 4, 5),
        7 => call!(0, 1, 2, 3, 4, 5, 6),
        8 => call!(0, 1, 2, 3, 4, 5, 6, 7),
        9 => call!(0, 1, 2, 3, 4, 5, 6, 7, 8),
        10 => call!(0, 1, 2, 3, 4, 5, 6, 7, 8, 9),
        11 => call!(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10),
        12 => call!(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11),
        13 => call!(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12),
        14 => call!(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13),
        15 => call!(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14),
        16 => call!(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15),
        _ => unreachable!("argument count was validated before invocation"),
    }
}

/// Execution boundary, injectable so loop semantics remain testable off ARM64.
pub trait BlockExecutor {
    /// Execute translated ARM64 code against the guest frame.
    ///
    /// `guest_rip` belongs to this exact invocation. Implementations must not
    /// recover it from process-global state because Wine can dispatch several
    /// guest threads concurrently. The executor owns `code` so production can
    /// release its heap descriptor before entering untrusted guest JIT code.
    ///
    /// # Errors
    ///
    /// Returns the real runtime allocation, protection, or architecture error.
    fn execute(
        &self,
        guest_rip: u64,
        code: Vec<u8>,
        frame: &mut CpuStateFrame,
    ) -> Result<(), ExecError>;
}

#[cfg(any(test, target_arch = "arm64ec"))]
// Wine simulation threads share this RX budget independently of their IR caches.
const MAX_JIT_CACHE_BYTES: usize = 96 * 1024 * 1024;
// Historical Go allocator probes are confined to regression tests.
#[cfg(test)]
const RECENT_JIT_RIP_COUNT: usize = 32;
#[cfg(test)]
pub const RECENT_MORESTACK_EVENT_COUNT: usize = 8;
#[cfg(test)]
const MORESTACK_EVENT_FIELD_COUNT: usize = 13;
#[cfg(test)]
const INVALID_MORESTACK_MEMORY: u64 = u64::MAX;

// Exact Go 1.26.0 PCs in the pinned Oh My Posh 30.6.3 fixture. CI #123 proved
// that the last stackcacherefill first builds a two-node chain whose tail is
// still zero after the second pool allocation, but that tail links to the
// active g by the time it is popped. Retain the loop states and later pops,
// and arm a block-boundary watch on that zero tail after the second loop state
// so the first translated block after the mutation is captured without
// increasing the fixed eight-event/912-byte trace.
#[cfg(test)]
const GO_STACKCACHE_REFILL_LOOP_STATE_RIP: u64 = 0x0001_4006_7dfa;
// Call site of stackpoolalloc from stackcacherefill. Remember the palloc
// sequence at this boundary so a range acquired inside the call can be tied
// to the mspan returned at the loop-state boundary above. The association is
// retained by mspan identity across later refills.
#[cfg(test)]
const GO_STACKCACHE_REFILL_POOL_CALL_RIP: u64 = 0x0001_4006_7dd1;
// Empty-list path inside stackpoolalloc. The call allocates the backing manual
// span, and the return boundary exposes that mspan in RAX after any nested
// pallocData.allocRange observation. Recording this inner boundary prevents a
// later refill from misclassifying an existing stackpool span as its creator.
#[cfg(test)]
const GO_STACKPOOL_CREATE_CALL_RIP: u64 = 0x0001_4006_7ab6;
#[cfg(test)]
const GO_STACKPOOL_CREATE_RETURN_RIP: u64 = 0x0001_4006_7ac0;
#[cfg(test)]
const GO_STACKPOOL_CREATED_TAIL_OFFSET: u64 = 0x2000;
// Fast-path page-cache allocation inside mheap.allocSpan. The call boundary
// exposes the P-local pageCache and its free bitmap; the return boundary
// exposes the selected base after the cache bits have been cleared. Preserve
// this causal source because small manual stack spans do not necessarily enter
// pallocData.allocRange.
#[cfg(test)]
const GO_PAGE_CACHE_ALLOC_CALL_RIP: u64 = 0x0001_4003_df80;
#[cfg(test)]
const GO_PAGE_CACHE_ALLOC_RETURN_RIP: u64 = 0x0001_4003_df85;
// Return boundary of allocToCache, before the caller reloads the pageCache
// owner from its stack slot and stores the returned base/free/scavenged words.
// Retain the returned free bitmap in the next page-cache allocation record so
// the alias trace can distinguish a refill that already reintroduced a live
// page from a later local mutation. This boundary is the direct call
// continuation; CI #141 showed that the later compiler NOP at 0x14003df5b was
// not a reliable dispatch observation point.
#[cfg(test)]
const GO_PAGE_CACHE_REFILL_RETURN_RIP: u64 = 0x0001_4003_df47;
// Final initialized return boundary of mheap.allocSpan. RAX contains the
// returned mspan here, so associate every page-cache allocation with the span
// it actually backed. This lets the later stackcache alias report the origin
// of both the manual stack span and the overlapping heap span.
#[cfg(test)]
const GO_MHEAP_ALLOC_SPAN_RETURN_RIP: u64 = 0x0001_4003_e4bf;
#[cfg(test)]
const GO_STACKALLOC_CACHE_POP_RIP: u64 = 0x0001_4006_83cb;
// First block after the fast small-scan allocator has selected an object from
// its mcache span. At this boundary R13 is the object, R10 is the mspan, and
// RAX still carries the requested byte size.
#[cfg(test)]
const GO_MALLOCGC_SMALL_SCAN_FAST_RESULT_RIP: u64 = 0x0001_4002_2175;
// Return address of the slow allocator call from the same small-scan path. The
// object and mspan are in RAX/RBX; the caller-saved request, type and mcache
// remain in the stack slots populated immediately before the call.
#[cfg(test)]
const GO_MALLOCGC_SMALL_SCAN_SLOW_RESULT_RIP: u64 = 0x0001_4002_21a5;

// Entry to pallocData.allocRange in the pinned Go 1.26.0 fixture. Capture its
// compact pre-mutation bitmap state and correlate it with stackpoolalloc's
// returned mspan. CI #130 proved that waiting until the final tail watch was
// armed was too late: that refill consumed an existing manual span and did
// not enter allocRange.
#[cfg(test)]
const GO_PALLOC_DATA_ALLOC_RANGE_RIP: u64 = 0x0001_4004_51e0;
#[cfg(test)]
const PALLOC_ORIGIN_SLOT_COUNT: usize = 8;

#[cfg(test)]
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct MorestackEvent {
    pub rip: u64,
    pub r14: u64,
    pub rax: u64,
    pub rbx: u64,
    pub rcx: u64,
    pub rsp: u64,
    pub r8: u64,
    pub r14_stack_lo: u64,
    pub r14_stack_hi: u64,
    pub rax_stack_lo: u64,
    pub rax_stack_hi: u64,
    pub rcx_stack_lo: u64,
    pub rcx_stack_hi: u64,
}

#[cfg(test)]
impl MorestackEvent {
    const fn fields(self) -> [u64; MORESTACK_EVENT_FIELD_COUNT] {
        [
            self.rip,
            self.r14,
            self.rax,
            self.rbx,
            self.rcx,
            self.rsp,
            self.r8,
            self.r14_stack_lo,
            self.r14_stack_hi,
            self.rax_stack_lo,
            self.rax_stack_hi,
            self.rcx_stack_lo,
            self.rcx_stack_hi,
        ]
    }

    const fn from_fields(fields: [u64; MORESTACK_EVENT_FIELD_COUNT]) -> Self {
        Self {
            rip: fields[0],
            r14: fields[1],
            rax: fields[2],
            rbx: fields[3],
            rcx: fields[4],
            rsp: fields[5],
            r8: fields[6],
            r14_stack_lo: fields[7],
            r14_stack_hi: fields[8],
            rax_stack_lo: fields[9],
            rax_stack_hi: fields[10],
            rcx_stack_lo: fields[11],
            rcx_stack_hi: fields[12],
        }
    }
}

#[cfg(test)]
struct MorestackTrace {
    cursor: AtomicUsize,
    sequences: [AtomicUsize; RECENT_MORESTACK_EVENT_COUNT],
    values: [[AtomicU64; MORESTACK_EVENT_FIELD_COUNT]; RECENT_MORESTACK_EVENT_COUNT],
    reported: AtomicBool,
}

#[cfg(test)]
struct StackcacheLinkWatch {
    address: AtomicU64,
    mspan: AtomicU64,
    start: AtomicU64,
    g: AtomicU64,
}

#[cfg(test)]
impl StackcacheLinkWatch {
    const fn new() -> Self {
        Self {
            address: AtomicU64::new(0),
            mspan: AtomicU64::new(0),
            start: AtomicU64::new(0),
            g: AtomicU64::new(0),
        }
    }

    fn arm_from_refill(&self, event: MorestackEvent) {
        if event.rip == GO_STACKCACHE_REFILL_LOOP_STATE_RIP
            && event.rax == 0x4000
            && event.rcx_stack_lo != 0
            && event.rcx_stack_lo != INVALID_MORESTACK_MEMORY
            && event.rax_stack_lo == 0
        {
            self.g.store(event.r14, Ordering::SeqCst);
            self.mspan.store(event.r8, Ordering::SeqCst);
            self.start.store(event.r14_stack_lo, Ordering::SeqCst);
            self.address.store(event.rcx_stack_lo, Ordering::SeqCst);
        }
    }

    fn mutation_event_with_reader<F>(
        &self,
        guest_rip: u64,
        frame: &CpuStateFrame,
        mut read_u64: F,
    ) -> Option<MorestackEvent>
    where
        F: FnMut(u64) -> Option<u64>,
    {
        let address = self.address.load(Ordering::SeqCst);
        if address == 0 {
            return None;
        }
        let watched_stack_bounds = read_morestack_stack(address, &mut read_u64);
        if matches!(watched_stack_bounds.0, 0 | INVALID_MORESTACK_MEMORY) {
            return None;
        }
        if self
            .address
            .compare_exchange(address, 0, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return None;
        }
        let rsp = frame.gpr[gpr::RSP];
        let linked_stack_bounds = read_morestack_stack(watched_stack_bounds.0, &mut read_u64);
        let return_address = read_u64(rsp).unwrap_or(INVALID_MORESTACK_MEMORY);
        // A dynamic watch event is distinguishable because its RIP is neither
        // of the fixed stackcache probes. Preserve the live copy registers plus the
        // return address and source/destination so a write observed inside a
        // runtime memory primitive can be resolved to its exact caller.
        Some(MorestackEvent {
            rip: guest_rip,
            r14: frame.gpr[gpr::R14],
            rax: frame.gpr[gpr::RAX],
            rbx: frame.gpr[gpr::RBX],
            rcx: frame.gpr[gpr::RCX],
            rsp,
            r8: return_address,
            r14_stack_lo: frame.gpr[gpr::RSI],
            r14_stack_hi: frame.gpr[gpr::RDI],
            rax_stack_lo: address,
            rax_stack_hi: watched_stack_bounds.0,
            rcx_stack_lo: linked_stack_bounds.0,
            rcx_stack_hi: linked_stack_bounds.1,
        })
    }

    fn allocation_alias_event_with_reader<F>(
        &self,
        guest_rip: u64,
        frame: &CpuStateFrame,
        mut read_u64: F,
    ) -> Option<MorestackEvent>
    where
        F: FnMut(u64) -> Option<u64>,
    {
        let address = self.address.load(Ordering::SeqCst);
        let rsp = frame.gpr[gpr::RSP];
        let (result, span, requested_size, allocation_type, mcache) = match guest_rip {
            GO_MALLOCGC_SMALL_SCAN_FAST_RESULT_RIP => (
                frame.gpr[gpr::R13],
                frame.gpr[gpr::R10],
                frame.gpr[gpr::RAX],
                frame.gpr[gpr::RBX],
                frame.gpr[gpr::RSI],
            ),
            GO_MALLOCGC_SMALL_SCAN_SLOW_RESULT_RIP => (
                frame.gpr[gpr::RAX],
                frame.gpr[gpr::RBX],
                read_u64(rsp.checked_add(0x60)?).unwrap_or(INVALID_MORESTACK_MEMORY),
                read_u64(rsp.checked_add(0x68)?).unwrap_or(INVALID_MORESTACK_MEMORY),
                read_u64(rsp.checked_add(0x30)?).unwrap_or(INVALID_MORESTACK_MEMORY),
            ),
            _ => return None,
        };
        if address == 0 || result != address {
            return None;
        }
        let span_base = read_u64(span.checked_add(0x18)?).unwrap_or(INVALID_MORESTACK_MEMORY);
        let free_index_fields =
            read_u64(span.checked_add(0x30)?).unwrap_or(INVALID_MORESTACK_MEMORY);
        let alloc_cache = read_u64(span.checked_add(0x38)?).unwrap_or(INVALID_MORESTACK_MEMORY);
        let span_state_fields =
            read_u64(span.checked_add(0x60)?).unwrap_or(INVALID_MORESTACK_MEMORY);
        let elem_size = read_u64(span.checked_add(0x68)?).unwrap_or(INVALID_MORESTACK_MEMORY);
        // This event captures the allocator decision before runtime.memmove
        // writes the watched stackcache node. The compact field reuse is:
        // RAX=result, RBX=mspan, RCX=requested size, R8=type, RSI=mcache,
        // followed by mspan startAddr, free-index fields, allocCache,
        // state fields and elemsize.
        Some(MorestackEvent {
            rip: guest_rip,
            r14: frame.gpr[gpr::R14],
            rax: result,
            rbx: span,
            rcx: requested_size,
            rsp,
            r8: allocation_type,
            r14_stack_lo: mcache,
            r14_stack_hi: span_base,
            rax_stack_lo: free_index_fields,
            rax_stack_hi: alloc_cache,
            rcx_stack_lo: span_state_fields,
            rcx_stack_hi: elem_size,
        })
    }
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct PendingStackpoolCall {
    g: u64,
    palloc_sequence: u64,
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct PallocRangeSnapshot {
    sequence: u64,
    g: u64,
    bitmap: u64,
    page: u64,
    npages: u64,
    first_word: u64,
    last_word: u64,
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct ManualSpanOrigin {
    mspan: u64,
    start: u64,
    snapshot: PallocRangeSnapshot,
    status: u64,
    call_sequence: u64,
    observed_sequence: u64,
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct PageCacheAllocation {
    sequence: u64,
    g: u64,
    page_cache: u64,
    cache_base: u64,
    cache_before: u64,
    scav_before: u64,
    npages: u64,
    allocated_base: u64,
    cache_after: u64,
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct PageCacheOrigin {
    mspan: u64,
    start: u64,
    allocation: PageCacheAllocation,
}

#[cfg(test)]
struct PallocOriginState {
    palloc_sequence: u64,
    pending_cursor: usize,
    pending: [PendingStackpoolCall; PALLOC_ORIGIN_SLOT_COUNT],
    snapshot_cursor: usize,
    snapshots: [PallocRangeSnapshot; PALLOC_ORIGIN_SLOT_COUNT],
    origin_cursor: usize,
    origins: [ManualSpanOrigin; PALLOC_ORIGIN_SLOT_COUNT],
    page_cache_sequence: u64,
    page_cache_cursor: usize,
    pending_refill_base: u64,
    pending_refill_cache: u64,
    pending_refill_scav: u64,
    page_cache_allocations: [PageCacheAllocation; PALLOC_ORIGIN_SLOT_COUNT],
    page_cache_origin_cursor: usize,
    page_cache_origins: [PageCacheOrigin; PALLOC_ORIGIN_SLOT_COUNT],
}

#[cfg(test)]
impl PallocOriginState {
    const fn new() -> Self {
        Self {
            palloc_sequence: 0,
            pending_cursor: 0,
            pending: [PendingStackpoolCall {
                g: 0,
                palloc_sequence: 0,
            }; PALLOC_ORIGIN_SLOT_COUNT],
            snapshot_cursor: 0,
            snapshots: [PallocRangeSnapshot {
                sequence: 0,
                g: 0,
                bitmap: 0,
                page: 0,
                npages: 0,
                first_word: 0,
                last_word: 0,
            }; PALLOC_ORIGIN_SLOT_COUNT],
            origin_cursor: 0,
            origins: [ManualSpanOrigin {
                mspan: 0,
                start: 0,
                snapshot: PallocRangeSnapshot {
                    sequence: 0,
                    g: 0,
                    bitmap: 0,
                    page: 0,
                    npages: 0,
                    first_word: 0,
                    last_word: 0,
                },
                status: 0,
                call_sequence: 0,
                observed_sequence: 0,
            }; PALLOC_ORIGIN_SLOT_COUNT],
            page_cache_sequence: 0,
            page_cache_cursor: 0,
            pending_refill_base: 0,
            pending_refill_cache: 0,
            pending_refill_scav: 0,
            page_cache_allocations: [PageCacheAllocation {
                sequence: 0,
                g: 0,
                page_cache: 0,
                cache_base: 0,
                cache_before: 0,
                scav_before: 0,
                npages: 0,
                allocated_base: 0,
                cache_after: 0,
            }; PALLOC_ORIGIN_SLOT_COUNT],
            page_cache_origin_cursor: 0,
            page_cache_origins: [PageCacheOrigin {
                mspan: 0,
                start: 0,
                allocation: PageCacheAllocation {
                    sequence: 0,
                    g: 0,
                    page_cache: 0,
                    cache_base: 0,
                    cache_before: 0,
                    scav_before: 0,
                    npages: 0,
                    allocated_base: 0,
                    cache_after: 0,
                },
            }; PALLOC_ORIGIN_SLOT_COUNT],
        }
    }
}

#[cfg(test)]
struct PallocOriginTracker {
    state: Mutex<PallocOriginState>,
}

#[cfg(test)]
impl PallocOriginTracker {
    const fn new() -> Self {
        Self {
            state: Mutex::new(PallocOriginState::new()),
        }
    }

    fn record_page_cache_allocation_with_reader<F>(
        &self,
        guest_rip: u64,
        frame: &CpuStateFrame,
        mut read_u64: F,
    ) where
        F: FnMut(u64) -> Option<u64>,
    {
        let g = frame.gpr[gpr::R14];
        if guest_rip == GO_PAGE_CACHE_ALLOC_CALL_RIP {
            let page_cache = frame.gpr[gpr::RAX];
            let npages = frame.gpr[gpr::RBX];
            if g == 0 || page_cache == 0 || npages == 0 {
                return;
            }
            let cache_base = read_u64(page_cache).unwrap_or(INVALID_MORESTACK_MEMORY);
            let cache_before = page_cache
                .checked_add(8)
                .and_then(&mut read_u64)
                .unwrap_or(INVALID_MORESTACK_MEMORY);
            let scav_before = page_cache
                .checked_add(16)
                .and_then(&mut read_u64)
                .unwrap_or(INVALID_MORESTACK_MEMORY);
            let Ok(mut state) = self.state.lock() else {
                return;
            };
            state.page_cache_sequence = state.page_cache_sequence.wrapping_add(1);
            let refill_cache = if state.pending_refill_base == cache_base
                && state.pending_refill_cache == cache_before
                && state.pending_refill_scav == scav_before
            {
                state.pending_refill_cache
            } else {
                INVALID_MORESTACK_MEMORY
            };
            state.pending_refill_base = 0;
            state.pending_refill_cache = 0;
            state.pending_refill_scav = 0;
            let allocation = PageCacheAllocation {
                sequence: state.page_cache_sequence,
                g,
                page_cache,
                cache_base,
                cache_before,
                scav_before: refill_cache,
                npages,
                allocated_base: 0,
                cache_after: INVALID_MORESTACK_MEMORY,
            };
            let index = state.page_cache_cursor % PALLOC_ORIGIN_SLOT_COUNT;
            state.page_cache_cursor = state.page_cache_cursor.wrapping_add(1);
            state.page_cache_allocations[index] = allocation;
            return;
        }
        if guest_rip != GO_PAGE_CACHE_ALLOC_RETURN_RIP || g == 0 {
            return;
        }
        let allocated_base = frame.gpr[gpr::RAX];
        if allocated_base == 0 {
            return;
        }
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let Some(index) = state
            .page_cache_allocations
            .iter()
            .enumerate()
            .filter(|(_, allocation)| {
                allocation.sequence != 0 && allocation.g == g && allocation.allocated_base == 0
            })
            .max_by_key(|(_, allocation)| allocation.sequence)
            .map(|(index, _)| index)
        else {
            return;
        };
        let page_cache = state.page_cache_allocations[index].page_cache;
        let cache_after = page_cache
            .checked_add(8)
            .and_then(&mut read_u64)
            .unwrap_or(INVALID_MORESTACK_MEMORY);
        state.page_cache_allocations[index].allocated_base = allocated_base;
        state.page_cache_allocations[index].cache_after = cache_after;
    }

    fn record_page_cache_refill(&self, guest_rip: u64, frame: &CpuStateFrame) {
        if guest_rip != GO_PAGE_CACHE_REFILL_RETURN_RIP {
            return;
        }
        let cache_base = frame.gpr[gpr::RAX];
        let refill_cache = frame.gpr[gpr::RBX];
        let refill_scav = frame.gpr[gpr::RCX];
        if cache_base == 0 || refill_cache == 0 {
            return;
        }
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        state.pending_refill_base = cache_base;
        state.pending_refill_cache = refill_cache;
        state.pending_refill_scav = refill_scav;
    }

    fn associate_page_cache_origin(&self, mspan: u64, start: u64) {
        if mspan == 0 || start == 0 {
            return;
        }
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        if state
            .page_cache_origins
            .iter()
            .any(|origin| origin.mspan == mspan)
        {
            return;
        }
        let Some(allocation) = state
            .page_cache_allocations
            .iter()
            .filter(|allocation| allocation.sequence != 0 && allocation.allocated_base == start)
            .max_by_key(|allocation| allocation.sequence)
            .copied()
        else {
            return;
        };
        let index = state.page_cache_origin_cursor % PALLOC_ORIGIN_SLOT_COUNT;
        state.page_cache_origins[index] = PageCacheOrigin {
            mspan,
            start,
            allocation,
        };
        state.page_cache_origin_cursor = state.page_cache_origin_cursor.wrapping_add(1);
    }

    fn associate_alloc_span_return_with_reader<F>(
        &self,
        guest_rip: u64,
        frame: &CpuStateFrame,
        read_u64: F,
    ) where
        F: FnMut(u64) -> Option<u64>,
    {
        if guest_rip != GO_MHEAP_ALLOC_SPAN_RETURN_RIP {
            return;
        }
        let mspan = frame.gpr[gpr::RAX];
        let Some(start) = mspan.checked_add(0x18).and_then(read_u64) else {
            return;
        };
        self.associate_page_cache_origin(mspan, start);
    }

    fn page_cache_origin_event(&self, mspan: u64, watched_address: u64) -> Option<MorestackEvent> {
        if mspan == 0 || watched_address == 0 {
            return None;
        }
        let state = self.state.lock().ok()?;
        let origin = *state
            .page_cache_origins
            .iter()
            .find(|origin| origin.mspan == mspan)?;
        drop(state);
        let allocation = origin.allocation;
        let page_delta = allocation
            .allocated_base
            .checked_sub(allocation.cache_base)?;
        if page_delta % 0x2000 != 0 || allocation.npages == 0 {
            return None;
        }
        let page_index = page_delta / 0x2000;
        let range_end = page_index.checked_add(allocation.npages)?;
        if range_end > 64 {
            return None;
        }
        let npages_shift = u32::try_from(allocation.npages).ok()?;
        let page_shift = u32::try_from(page_index).ok()?;
        let unshifted_mask = if allocation.npages == 64 {
            u64::MAX
        } else {
            1_u64.checked_shl(npages_shift)?.wrapping_sub(1)
        };
        let mask = unshifted_mask.checked_shl(page_shift)?;
        Some(MorestackEvent {
            rip: GO_PAGE_CACHE_ALLOC_RETURN_RIP,
            r14: watched_address,
            rax: allocation.page_cache,
            rbx: allocation.cache_base,
            rcx: allocation.npages,
            rsp: allocation.sequence,
            r8: origin.mspan,
            r14_stack_lo: origin.start,
            // The start is already retained in r14_stack_lo. This otherwise
            // redundant field reports the free bitmap returned by an
            // allocToCache refill immediately before this allocation, or
            // INVALID_MORESTACK_MEMORY when the existing cache was used.
            r14_stack_hi: allocation.scav_before,
            rax_stack_lo: allocation.cache_before,
            rax_stack_hi: mask,
            rcx_stack_lo: allocation.cache_before & mask,
            rcx_stack_hi: allocation.cache_after & mask,
        })
    }

    fn intervening_page_cache_events(
        &self,
        heap_mspan: u64,
        manual_mspan: u64,
        watched_address: u64,
    ) -> [Option<MorestackEvent>; 2] {
        if heap_mspan == 0 || manual_mspan == 0 || watched_address == 0 {
            return [None; 2];
        }
        let Ok(state) = self.state.lock() else {
            return [None; 2];
        };
        let Some(heap_origin) = state
            .page_cache_origins
            .iter()
            .find(|origin| origin.mspan == heap_mspan)
        else {
            return [None; 2];
        };
        let Some(manual_origin) = state
            .page_cache_origins
            .iter()
            .find(|origin| origin.mspan == manual_mspan)
        else {
            return [None; 2];
        };
        let lower_sequence = manual_origin.allocation.sequence;
        let upper_sequence = heap_origin.allocation.sequence;
        let page_cache = heap_origin.allocation.page_cache;
        if lower_sequence >= upper_sequence || page_cache != manual_origin.allocation.page_cache {
            return [None; 2];
        }
        let mut retained = [None; 2];
        for allocation in state
            .page_cache_allocations
            .iter()
            .copied()
            .filter(|allocation| {
                allocation.page_cache == page_cache
                    && allocation.sequence > lower_sequence
                    && allocation.sequence < upper_sequence
            })
        {
            if retained[0]
                .is_none_or(|first: PageCacheAllocation| allocation.sequence < first.sequence)
            {
                retained[1] = retained[0];
                retained[0] = Some(allocation);
            } else if retained[1]
                .is_none_or(|second: PageCacheAllocation| allocation.sequence < second.sequence)
            {
                retained[1] = Some(allocation);
            }
        }
        retained.map(|allocation| {
            allocation.and_then(|allocation| {
                let page_delta = allocation
                    .allocated_base
                    .checked_sub(allocation.cache_base)?;
                if page_delta % 0x2000 != 0 || allocation.npages == 0 {
                    return None;
                }
                let page_index = page_delta / 0x2000;
                let range_end = page_index.checked_add(allocation.npages)?;
                if range_end > 64 {
                    return None;
                }
                let npages_shift = u32::try_from(allocation.npages).ok()?;
                let page_shift = u32::try_from(page_index).ok()?;
                let unshifted_mask = if allocation.npages == 64 {
                    u64::MAX
                } else {
                    1_u64.checked_shl(npages_shift)?.wrapping_sub(1)
                };
                let mask = unshifted_mask.checked_shl(page_shift)?;
                // These compact events describe the allocations between the
                // manual and heap origins. The call PC distinguishes them from
                // origin events; R8 is the allocating g, and the remaining
                // fields retain the cache identity, sequence, selected base,
                // immediately preceding refill bitmap (or the invalid
                // sentinel), and selected bits before and after alloc.
                Some(MorestackEvent {
                    rip: GO_PAGE_CACHE_ALLOC_CALL_RIP,
                    r14: watched_address,
                    rax: allocation.page_cache,
                    rbx: allocation.cache_base,
                    rcx: allocation.npages,
                    rsp: allocation.sequence,
                    r8: allocation.g,
                    r14_stack_lo: allocation.allocated_base,
                    r14_stack_hi: allocation.scav_before,
                    rax_stack_lo: allocation.cache_before,
                    rax_stack_hi: mask,
                    rcx_stack_lo: allocation.cache_before & mask,
                    rcx_stack_hi: allocation.cache_after & mask,
                })
            })
        })
    }

    fn record_stackpool_call(&self, guest_rip: u64, frame: &CpuStateFrame) {
        if !matches!(
            guest_rip,
            GO_STACKCACHE_REFILL_POOL_CALL_RIP | GO_STACKPOOL_CREATE_CALL_RIP
        ) {
            return;
        }
        let g = frame.gpr[gpr::R14];
        if g == 0 {
            return;
        }
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let entry = PendingStackpoolCall {
            g,
            palloc_sequence: state.palloc_sequence,
        };
        if let Some(slot) = state.pending.iter_mut().find(|slot| slot.g == g) {
            *slot = entry;
            return;
        }
        let index = state.pending_cursor % PALLOC_ORIGIN_SLOT_COUNT;
        state.pending[index] = entry;
        state.pending_cursor = state.pending_cursor.wrapping_add(1);
    }

    fn record_palloc_range_with_reader<F>(
        &self,
        guest_rip: u64,
        frame: &CpuStateFrame,
        mut read_u64: F,
    ) where
        F: FnMut(u64) -> Option<u64>,
    {
        if guest_rip != GO_PALLOC_DATA_ALLOC_RANGE_RIP {
            return;
        }
        let bitmap = frame.gpr[gpr::RAX];
        let page = frame.gpr[gpr::RBX];
        let npages = frame.gpr[gpr::RCX];
        let Some(last_page) = npages
            .checked_sub(1)
            .and_then(|delta| page.checked_add(delta))
        else {
            return;
        };
        let Some(first_word_address) = bitmap.checked_add((page / 64) * 8) else {
            return;
        };
        let Some(last_word_address) = bitmap.checked_add((last_page / 64) * 8) else {
            return;
        };
        let first_word = read_u64(first_word_address).unwrap_or(INVALID_MORESTACK_MEMORY);
        let last_word = if last_word_address == first_word_address {
            first_word
        } else {
            read_u64(last_word_address).unwrap_or(INVALID_MORESTACK_MEMORY)
        };
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        state.palloc_sequence = state.palloc_sequence.wrapping_add(1);
        let snapshot = PallocRangeSnapshot {
            sequence: state.palloc_sequence,
            g: frame.gpr[gpr::R14],
            bitmap,
            page,
            npages,
            first_word,
            last_word,
        };
        let index = state.snapshot_cursor % PALLOC_ORIGIN_SLOT_COUNT;
        state.snapshots[index] = snapshot;
        state.snapshot_cursor = state.snapshot_cursor.wrapping_add(1);
    }

    fn associate_stackpool_creation_with_reader<F>(
        &self,
        guest_rip: u64,
        frame: &CpuStateFrame,
        read_u64: F,
    ) -> Option<MorestackEvent>
    where
        F: FnMut(u64) -> Option<u64>,
    {
        if guest_rip != GO_STACKPOOL_CREATE_RETURN_RIP {
            return None;
        }
        let g = frame.gpr[gpr::R14];
        let mspan = frame.gpr[gpr::RAX];
        let start = mspan.checked_add(0x18).and_then(read_u64)?;
        self.associate_page_cache_origin(mspan, start);
        self.associate_manual_span(g, mspan, start);
        let watched_address = start.checked_add(GO_STACKPOOL_CREATED_TAIL_OFFSET)?;
        let mut event = self
            .page_cache_origin_event(mspan, watched_address)
            .or_else(|| self.origin_event(mspan, watched_address))
            .or_else(|| self.origin_miss_event(g, mspan, start, watched_address))?;
        // Emit at the creation boundary rather than waiting for the later heap
        // alias. This keeps the same fixed trace ring while preserving the
        // allocator bitmap evidence even if the guest terminates first.
        event.rip = GO_STACKPOOL_CREATE_RETURN_RIP;
        Some(event)
    }

    fn associate_refill(&self, event: MorestackEvent) {
        if event.rip != GO_STACKCACHE_REFILL_LOOP_STATE_RIP
            || event.r8 == 0
            || matches!(event.r14_stack_lo, 0 | INVALID_MORESTACK_MEMORY)
        {
            return;
        }
        self.associate_manual_span(event.r14, event.r8, event.r14_stack_lo);
    }

    fn associate_manual_span(&self, g: u64, mspan: u64, start: u64) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let Some(call) = state.pending.iter().find(|call| call.g == g).copied() else {
            return;
        };
        // The first refill that exposes a manual span is the useful temporal
        // boundary. Later refills may consume that same span after unrelated
        // page allocations, so never replace the first observation.
        if state.origins.iter().any(|origin| origin.mspan == mspan) {
            return;
        }
        // Status 2 retains a first observation with no page allocation after
        // the stackpool call. Its sequences distinguish a span that was
        // already available from one whose creation path escaped the probe.
        if state.palloc_sequence == call.palloc_sequence {
            let index = state.origin_cursor % PALLOC_ORIGIN_SLOT_COUNT;
            state.origins[index] = ManualSpanOrigin {
                mspan,
                start,
                snapshot: PallocRangeSnapshot::default(),
                status: 2,
                call_sequence: call.palloc_sequence,
                observed_sequence: state.palloc_sequence,
            };
            state.origin_cursor = state.origin_cursor.wrapping_add(1);
            return;
        }
        let local_page = (start & ((1_u64 << 22) - 1)) >> 13;
        let covering_snapshot = state
            .snapshots
            .iter()
            .filter(|snapshot| {
                snapshot.g == g
                    && snapshot.sequence > call.palloc_sequence
                    && snapshot.page <= local_page
                    && snapshot
                        .page
                        .checked_add(snapshot.npages)
                        .is_some_and(|end| local_page < end)
            })
            .max_by_key(|snapshot| snapshot.sequence)
            .copied();
        let same_g_snapshot = state
            .snapshots
            .iter()
            .filter(|snapshot| snapshot.g == g && snapshot.sequence > call.palloc_sequence)
            .max_by_key(|snapshot| snapshot.sequence)
            .copied();
        let any_g_snapshot = state
            .snapshots
            .iter()
            .filter(|snapshot| snapshot.sequence > call.palloc_sequence)
            .max_by_key(|snapshot| snapshot.sequence)
            .copied();
        // Status zero is a usable origin. Persist failed association attempts
        // too: 3=same-g range miss, 7=only a different-g candidate survived,
        // 8=the global sequence advanced but no after-call snapshot survived.
        let (status, snapshot) = covering_snapshot.map_or_else(
            || {
                same_g_snapshot.map_or_else(
                    || {
                        any_g_snapshot.map_or_else(
                            || (8, PallocRangeSnapshot::default()),
                            |snapshot| (7, snapshot),
                        )
                    },
                    |snapshot| (3, snapshot),
                )
            },
            |snapshot| (0, snapshot),
        );
        let origin = ManualSpanOrigin {
            mspan,
            start,
            snapshot,
            status,
            call_sequence: call.palloc_sequence,
            observed_sequence: state.palloc_sequence,
        };
        let index = state.origin_cursor % PALLOC_ORIGIN_SLOT_COUNT;
        state.origins[index] = origin;
        state.origin_cursor = state.origin_cursor.wrapping_add(1);
    }

    fn origin_event(&self, mspan: u64, watched_address: u64) -> Option<MorestackEvent> {
        if mspan == 0 || watched_address == 0 {
            return None;
        }
        let state = self.state.lock().ok()?;
        let origin = *state.origins.iter().find(|origin| origin.mspan == mspan)?;
        drop(state);
        if origin.status != 0 {
            return None;
        }
        let local_page = (watched_address & ((1_u64 << 22) - 1)) >> 13;
        let range_end = origin.snapshot.page.checked_add(origin.snapshot.npages)?;
        if origin.snapshot.page > local_page || range_end <= local_page {
            return None;
        }
        let bitmap_word_address = origin.snapshot.bitmap.checked_add((local_page / 64) * 8)?;
        let first_word_address = origin.snapshot.bitmap + (origin.snapshot.page / 64) * 8;
        let last_word_address = origin.snapshot.bitmap + ((range_end - 1) / 64) * 8;
        let bitmap_word_before = if bitmap_word_address == first_word_address {
            origin.snapshot.first_word
        } else if bitmap_word_address == last_word_address {
            origin.snapshot.last_word
        } else {
            return None;
        };
        let watched_bit = 1_u64 << (local_page % 64);
        Some(MorestackEvent {
            rip: GO_PALLOC_DATA_ALLOC_RANGE_RIP,
            r14: watched_address,
            rax: origin.snapshot.bitmap,
            rbx: origin.snapshot.page,
            rcx: origin.snapshot.npages,
            rsp: origin.snapshot.sequence,
            r8: origin.mspan,
            r14_stack_lo: origin.start,
            r14_stack_hi: bitmap_word_address,
            rax_stack_lo: bitmap_word_before,
            rax_stack_hi: watched_bit,
            rcx_stack_lo: bitmap_word_before & watched_bit,
            rcx_stack_hi: 0,
        })
    }

    fn origin_miss_event(
        &self,
        g: u64,
        mspan: u64,
        start: u64,
        watched_address: u64,
    ) -> Option<MorestackEvent> {
        if g == 0 || mspan == 0 || start == 0 || watched_address == 0 {
            return None;
        }
        let state = self.state.lock().ok()?;
        let retained_origin = state
            .origins
            .iter()
            .find(|origin| origin.mspan == mspan)
            .copied();
        let pending = state.pending.iter().find(|call| call.g == g).copied();
        let after_call_snapshot = pending.and_then(|call| {
            state
                .snapshots
                .iter()
                .filter(|snapshot| snapshot.g == g && snapshot.sequence > call.palloc_sequence)
                .max_by_key(|snapshot| snapshot.sequence)
                .copied()
        });
        let local_page = (start & ((1_u64 << 22) - 1)) >> 13;
        // If the mspan origin was absent (the outcome in CI #131), emit
        // one compact event before the allocator alias. RAX=0 marks a miss;
        // RBX classifies it as no pending call (1), no later same-g snapshot
        // (2), a later snapshot outside this manual span (3), or a covering
        // snapshot whose origin is no longer retained (4). A retained origin
        // rejected because its range misses the watched page is 5; an interior
        // bitmap word that the compact snapshot did not retain is 6. Status 2
        // also represents a retained first observation with no intervening
        // palloc. A retained association attempt with only a different-g
        // candidate is 7, and an attempt whose after-call snapshots had already
        // left the ring is 8.
        // The remaining fields preserve the sequences and ring cursors.
        let status = retained_origin.map_or_else(
            || match (pending, after_call_snapshot) {
                (None, _) => 1,
                (Some(_), None) => 2,
                (Some(_), Some(snapshot))
                    if snapshot.page <= local_page
                        && snapshot
                            .page
                            .checked_add(snapshot.npages)
                            .is_some_and(|end| local_page < end) =>
                {
                    4
                }
                (Some(_), Some(_)) => 3,
            },
            |origin| {
                if origin.status != 0 {
                    return origin.status;
                }
                let watched_page = (watched_address & ((1_u64 << 22) - 1)) >> 13;
                if origin.snapshot.page <= watched_page
                    && origin
                        .snapshot
                        .page
                        .checked_add(origin.snapshot.npages)
                        .is_some_and(|end| watched_page < end)
                {
                    6
                } else {
                    5
                }
            },
        );
        let diagnostic_snapshot = retained_origin
            .filter(|origin| origin.snapshot.sequence != 0)
            .map(|origin| origin.snapshot)
            .or(after_call_snapshot);
        let observed_sequence =
            retained_origin.map_or(state.palloc_sequence, |origin| origin.observed_sequence);
        let call_sequence = retained_origin.map_or_else(
            || pending.map_or(INVALID_MORESTACK_MEMORY, |call| call.palloc_sequence),
            |origin| origin.call_sequence,
        );
        Some(MorestackEvent {
            rip: GO_PALLOC_DATA_ALLOC_RANGE_RIP,
            r14: watched_address,
            rax: 0,
            rbx: status,
            rcx: observed_sequence,
            rsp: call_sequence,
            r8: mspan,
            r14_stack_lo: start,
            r14_stack_hi: g,
            rax_stack_lo: state.snapshot_cursor as u64,
            rax_stack_hi: state.origin_cursor as u64,
            rcx_stack_lo: diagnostic_snapshot
                .map_or(INVALID_MORESTACK_MEMORY, |snapshot| snapshot.sequence),
            rcx_stack_hi: diagnostic_snapshot
                .map_or(INVALID_MORESTACK_MEMORY, |snapshot| snapshot.page),
        })
    }
}

#[cfg(test)]
impl MorestackTrace {
    const fn new() -> Self {
        Self {
            cursor: AtomicUsize::new(0),
            sequences: [const { AtomicUsize::new(usize::MAX) }; RECENT_MORESTACK_EVENT_COUNT],
            values: [const { [const { AtomicU64::new(0) }; MORESTACK_EVENT_FIELD_COUNT] };
                RECENT_MORESTACK_EVENT_COUNT],
            reported: AtomicBool::new(false),
        }
    }

    fn record(&self, event: MorestackEvent) {
        let sequence = self.cursor.fetch_add(1, Ordering::SeqCst);
        let index = sequence % RECENT_MORESTACK_EVENT_COUNT;
        self.sequences[index].store(usize::MAX, Ordering::SeqCst);
        for (destination, value) in self.values[index].iter().zip(event.fields()) {
            destination.store(value, Ordering::SeqCst);
        }
        self.sequences[index].store(sequence, Ordering::SeqCst);
    }

    fn recent(&self) -> ([MorestackEvent; RECENT_MORESTACK_EVENT_COUNT], usize) {
        let end = self.cursor.load(Ordering::SeqCst);
        let retained = end.min(RECENT_MORESTACK_EVENT_COUNT);
        let start = end.saturating_sub(retained);
        let mut ordered = [MorestackEvent::default(); RECENT_MORESTACK_EVENT_COUNT];
        let mut count = 0;
        for sequence in start..end {
            let index = sequence % RECENT_MORESTACK_EVENT_COUNT;
            if self.sequences[index].load(Ordering::SeqCst) != sequence {
                continue;
            }
            let fields =
                std::array::from_fn(|field| self.values[index][field].load(Ordering::SeqCst));
            if self.sequences[index].load(Ordering::SeqCst) != sequence {
                continue;
            }
            ordered[count] = MorestackEvent::from_fields(fields);
            count += 1;
        }
        (ordered, count)
    }

    fn take_recent(&self) -> Option<([MorestackEvent; RECENT_MORESTACK_EVENT_COUNT], usize)> {
        let (events, count) = self.recent();
        if count == 0 || self.reported.swap(true, Ordering::SeqCst) {
            return None;
        }
        Some((events, count))
    }
}

#[cfg(test)]
fn read_morestack_stack<F>(base: u64, read_u64: &mut F) -> (u64, u64)
where
    F: FnMut(u64) -> Option<u64>,
{
    let Some(hi_address) = base.checked_add(8) else {
        return (INVALID_MORESTACK_MEMORY, INVALID_MORESTACK_MEMORY);
    };
    (
        read_u64(base).unwrap_or(INVALID_MORESTACK_MEMORY),
        read_u64(hi_address).unwrap_or(INVALID_MORESTACK_MEMORY),
    )
}

#[cfg(test)]
fn morestack_event_with_reader<F>(
    guest_rip: u64,
    frame: &CpuStateFrame,
    mut read_u64: F,
) -> Option<MorestackEvent>
where
    F: FnMut(u64) -> Option<u64>,
{
    match guest_rip {
        GO_STACKCACHE_REFILL_LOOP_STATE_RIP | GO_STACKALLOC_CACHE_POP_RIP => {}
        _ => return None,
    }
    let r14 = frame.gpr[gpr::R14];
    let rax = frame.gpr[gpr::RAX];
    let rbx = frame.gpr[gpr::RBX];
    let rcx = frame.gpr[gpr::RCX];
    let rdi = frame.gpr[gpr::RDI];
    let r8 = if guest_rip == GO_STACKCACHE_REFILL_LOOP_STATE_RIP {
        rdi
    } else {
        frame.gpr[gpr::R8]
    };
    let current_stack_bounds = if guest_rip == GO_STACKCACHE_REFILL_LOOP_STATE_RIP {
        // stackpoolalloc returns the extracted node in RAX while retaining its
        // owning mspan in RDI. Preserve the span identity, start address and
        // packed allocCount/spanclass/state bytes so the later heap alias can
        // be distinguished as the same span or an overlapping second span.
        (
            rdi.checked_add(0x18)
                .and_then(&mut read_u64)
                .unwrap_or(INVALID_MORESTACK_MEMORY),
            rdi.checked_add(0x60)
                .and_then(&mut read_u64)
                .unwrap_or(INVALID_MORESTACK_MEMORY),
        )
    } else {
        read_morestack_stack(r14, &mut read_u64)
    };
    // At the refill loop state, RCX is the newly linked head and [RCX] is its
    // tail. Follow that link once with the existing result probe so the second
    // loop event observes the tail after the refill's second allocation. The
    // refill reuses R8 for the mspan identity captured above. At stackalloc's
    // cache pop, R8 remains the head whose link is about to be loaded. The
    // fixed event ABI and footprint remain unchanged.
    let result_probe_base = if guest_rip == GO_STACKCACHE_REFILL_LOOP_STATE_RIP {
        read_u64(rcx).unwrap_or(INVALID_MORESTACK_MEMORY)
    } else {
        rax
    };
    let newg_probe_base = if guest_rip == GO_STACKALLOC_CACHE_POP_RIP {
        r8
    } else {
        rcx
    };
    let result_stack_bounds = read_morestack_stack(result_probe_base, &mut read_u64);
    let newg_stack_bounds = read_morestack_stack(newg_probe_base, &mut read_u64);
    Some(MorestackEvent {
        rip: guest_rip,
        r14,
        rax,
        rbx,
        rcx,
        rsp: frame.gpr[gpr::RSP],
        r8,
        r14_stack_lo: current_stack_bounds.0,
        r14_stack_hi: current_stack_bounds.1,
        rax_stack_lo: result_stack_bounds.0,
        rax_stack_hi: result_stack_bounds.1,
        rcx_stack_lo: newg_stack_bounds.0,
        rcx_stack_hi: newg_stack_bounds.1,
    })
}

#[cfg(test)]
const fn should_record_stack_event(event: MorestackEvent) -> bool {
    matches!(
        event.rip,
        GO_STACKCACHE_REFILL_LOOP_STATE_RIP | GO_STACKALLOC_CACHE_POP_RIP
    )
}

#[cfg(any(test, target_arch = "arm64ec"))]
#[derive(Debug)]
struct JitCache {
    // The vector owns the mappings. Repair both indices after swap_remove.
    // Each live invocation pins an RX address, including aliases at other RIPs.
    active: Vec<usize>,
    order: std::collections::VecDeque<u64>,
    slots: BTreeMap<u64, usize>,
    bodies: BTreeMap<u64, usize>,
    buffers: Vec<(u64, Vec<u8>, prisma_runtime::jit_memory::ExecBuffer)>,
    bytes: usize,
    #[cfg(test)]
    recent_rips: [u64; RECENT_JIT_RIP_COUNT],
    #[cfg(test)]
    recent_rip_cursor: usize,
    #[cfg(test)]
    recent_rips_full: bool,
}

#[cfg(any(test, target_arch = "arm64ec"))]
impl Default for JitCache {
    fn default() -> Self {
        Self {
            active: Vec::new(),
            order: std::collections::VecDeque::new(),
            slots: BTreeMap::new(),
            bodies: BTreeMap::new(),
            buffers: Vec::new(),
            bytes: 0,
            #[cfg(test)]
            recent_rips: [0; RECENT_JIT_RIP_COUNT],
            #[cfg(test)]
            recent_rip_cursor: 0,
            #[cfg(test)]
            recent_rips_full: false,
        }
    }
}

#[cfg(any(test, target_arch = "arm64ec"))]
impl JitCache {
    #[cfg(test)]
    fn record_rip(&mut self, guest_rip: u64) {
        self.recent_rips[self.recent_rip_cursor] = guest_rip;
        self.recent_rip_cursor = (self.recent_rip_cursor + 1) % RECENT_JIT_RIP_COUNT;
        self.recent_rips_full |= self.recent_rip_cursor == 0;
    }

    #[cfg(test)]
    fn recent_rips(&self) -> ([u64; RECENT_JIT_RIP_COUNT], usize) {
        let count = if self.recent_rips_full {
            RECENT_JIT_RIP_COUNT
        } else {
            self.recent_rip_cursor
        };
        let start = if self.recent_rips_full {
            self.recent_rip_cursor
        } else {
            0
        };
        let mut ordered = [0_u64; RECENT_JIT_RIP_COUNT];
        for (offset, value) in ordered.iter_mut().take(count).enumerate() {
            *value = self.recent_rips[(start + offset) % RECENT_JIT_RIP_COUNT];
        }
        (ordered, count)
    }

    fn get(&self, guest_rip: u64, code: &[u8]) -> Option<&prisma_runtime::jit_memory::ExecBuffer> {
        // wrap_block depends only on code. The guest RIP lives in the active
        // frame, so byte-identical bodies can share a single RX mapping.
        let index = *self
            .slots
            .get(&guest_rip)
            .or_else(|| self.bodies.get(&Self::body_key(code)))?;
        let (_, cached, buffer) = &self.buffers[index];
        // A fingerprint selects a candidate, never authorizes execution.
        exact_jit_code_match(cached, code).then_some(buffer)
    }

    fn body_key(code: &[u8]) -> u64 {
        use std::hash::{DefaultHasher, Hasher};
        let mut hasher = DefaultHasher::new();
        hasher.write(code);
        hasher.finish()
    }

    fn pinned(&self, rip: u64) -> bool {
        let slot = self.slots[&rip];
        self.active
            .contains(&(self.buffers[slot].2.as_ptr() as usize))
    }

    fn evict_oldest(&mut self) -> Option<prisma_runtime::jit_memory::ExecBuffer> {
        let index = self.order.iter().position(|rip| !self.pinned(*rip))?;
        let rip = self.order.remove(index)?;
        let slot = self.slots.remove(&rip).expect("indexed JIT mapping");
        let (old_rip, code, buffer) = self.buffers.swap_remove(slot);
        debug_assert_eq!(old_rip, rip);
        self.bytes -= buffer.capacity();
        let key = Self::body_key(&code);
        if self.bodies.get(&key) == Some(&slot) {
            self.bodies.remove(&key);
        }
        if let Some((moved_rip, moved_code, _)) = self.buffers.get(slot) {
            self.slots.insert(*moved_rip, slot);
            let moved_key = Self::body_key(moved_code);
            if self.bodies.get(&moved_key) == Some(&self.buffers.len()) {
                self.bodies.insert(moved_key, slot);
            }
        }
        Some(buffer)
    }

    fn checked_total(&self, capacity: usize) -> Result<usize, ExecError> {
        let new_total = self.bytes.checked_add(capacity).ok_or_else(|| {
            ExecError::Alloc(std::io::Error::other("ARM64EC JIT cache size overflow"))
        })?;
        if new_total > MAX_JIT_CACHE_BYTES {
            return Err(ExecError::Alloc(std::io::Error::other(
                "ARM64EC JIT cache reached its byte limit",
            )));
        }
        Ok(new_total)
    }
}

#[cfg(any(test, target_arch = "arm64ec"))]
#[inline(never)]
fn exact_jit_code_match(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    for index in 0..left.len() {
        // SAFETY: both pointers remain within their live slices. Volatile reads
        // keep this native provider comparison from becoming a hybrid memcmp.
        let left_byte = unsafe { left.as_ptr().add(index).read_volatile() };
        let right_byte = unsafe { right.as_ptr().add(index).read_volatile() };
        if left_byte != right_byte {
            return false;
        }
    }
    true
}

/// Process-wide cache shared by the Wine simulation threads.
/// RX mappings stay immutable and are released outside the cache lock.
#[derive(Debug, Default)]
pub struct PrismaExecutor {
    #[cfg(any(test, target_arch = "arm64ec"))]
    cache: Mutex<JitCache>,
}

#[cfg(any(test, target_arch = "arm64ec"))]
struct PinnedEntry<'a> {
    executor: &'a PrismaExecutor,
    ptr: *const u8,
}

#[cfg(any(test, target_arch = "arm64ec"))]
impl Drop for PinnedEntry<'_> {
    fn drop(&mut self) {
        let mut cache = self
            .executor
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let index = cache
            .active
            .iter()
            .position(|&addr| addr == self.ptr as usize)
            .expect("every live JIT entry has a pin");
        cache.active.swap_remove(index);
    }
}

#[cfg(any(test, target_arch = "arm64ec"))]
impl PrismaExecutor {
    fn pin(&self, cache: &mut JitCache, ptr: *const u8) -> PinnedEntry<'_> {
        cache.active.push(ptr as usize);
        PinnedEntry {
            executor: self,
            ptr,
        }
    }

    fn lookup(&self, rip: u64, code: &[u8]) -> Option<PinnedEntry<'_>> {
        let mut cache = self
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let ptr = cache.get(rip, code)?.as_ptr();
        let entry = self.pin(&mut cache, ptr);
        drop(cache);
        Some(entry)
    }

    #[cfg(test)]
    fn cached_entry(&self, guest_rip: u64, code: &[u8]) -> Option<*const u8> {
        self.lookup(guest_rip, code).map(|entry| entry.ptr)
    }

    fn allocate_with_retry(
        &self,
        size: usize,
        mut allocate: impl FnMut(usize) -> std::io::Result<prisma_runtime::jit_memory::ExecBuffer>,
    ) -> Result<prisma_runtime::jit_memory::ExecBuffer, ExecError> {
        let first = match allocate(size) {
            Ok(buffer) => return Ok(buffer),
            Err(error) if error.kind() == std::io::ErrorKind::InvalidInput => {
                return Err(ExecError::Alloc(error));
            }
            Err(error) => error,
        };
        // VirtualAlloc can run out of mappings before the cache byte limit.
        // Retire one whole buffer at a time, with no heap allocation on this path.
        let mut released = 0;
        for _ in 0..16 {
            let retired = {
                let mut cache = self
                    .cache
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let Some(buffer) = cache.evict_oldest() else {
                    break;
                };
                drop(cache);
                buffer
            };
            released += retired.capacity();
            drop(retired);
            if released >= size {
                break;
            }
        }
        if released == 0 {
            return Err(ExecError::Alloc(first));
        }
        allocate(size).map_err(ExecError::Alloc)
    }

    fn publish_entry(
        &self,
        guest_rip: u64,
        code: Vec<u8>,
        buffer: prisma_runtime::jit_memory::ExecBuffer,
    ) -> Result<PinnedEntry<'_>, ExecError> {
        self.publish_with_limit(guest_rip, code, buffer, MAX_JIT_CACHE_BYTES)
    }

    fn publish_with_limit(
        &self,
        guest_rip: u64,
        code: Vec<u8>,
        buffer: prisma_runtime::jit_memory::ExecBuffer,
        limit: usize,
    ) -> Result<PinnedEntry<'_>, ExecError> {
        let mut retired = Vec::new();
        let mut cache = self
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(entry) = cache
            .get(guest_rip, &code)
            .map(prisma_runtime::jit_memory::ExecBuffer::as_ptr)
        {
            let entry = self.pin(&mut cache, entry);
            drop(cache);
            drop(buffer);
            drop(code);
            return Ok(entry);
        }
        let limit = limit.min(MAX_JIT_CACHE_BYTES);
        let available = limit.checked_sub(buffer.capacity()).ok_or_else(|| {
            ExecError::Alloc(std::io::Error::other("JIT mapping exceeds cache budget"))
        })?;
        let busy = || {
            ExecError::Alloc(std::io::Error::new(
                std::io::ErrorKind::WouldBlock,
                "JIT mapping in use",
            ))
        };
        if cache.slots.contains_key(&guest_rip) && cache.pinned(guest_rip) {
            return Err(busy());
        }
        while cache.bytes > available {
            if let Some(&slot) = cache.slots.get(&guest_rip) {
                if cache.bytes - cache.buffers[slot].2.capacity() <= available {
                    break;
                }
            }
            retired.push(cache.evict_oldest().ok_or_else(busy)?);
        }
        let slot = cache.slots.get(&guest_rip).copied();
        let previous_total = cache.bytes;
        if let Some(index) = slot {
            cache.bytes -= cache.buffers[index].2.capacity();
        }
        let new_total = match cache.checked_total(buffer.capacity()) {
            Ok(new_total) => new_total,
            Err(error) => {
                cache.bytes = previous_total;
                drop(cache);
                drop(buffer);
                drop(code);
                return Err(error);
            }
        };
        let entry = buffer.as_ptr();
        let key = JitCache::body_key(&code);
        let candidate = (guest_rip, code, buffer);
        let index = slot.unwrap_or(cache.buffers.len());
        let stale = if slot.is_some() {
            let old = std::mem::replace(&mut cache.buffers[index], candidate);
            let old_key = JitCache::body_key(&old.1);
            if cache.bodies.get(&old_key) == Some(&index) {
                cache.bodies.remove(&old_key);
            }
            Some(old)
        } else {
            cache.order.push_back(guest_rip);
            cache.buffers.push(candidate);
            cache.slots.insert(guest_rip, index);
            None
        };
        cache.bodies.insert(key, index);
        cache.bytes = new_total;
        let entry = self.pin(&mut cache, entry);
        drop(cache);
        drop(stale);
        drop(retired);
        Ok(entry)
    }
}

#[cfg(target_arch = "arm64ec")]
unsafe fn execute_arm64_jit(entry: *const u8, frame: *mut CpuStateFrame) -> usize {
    let register_mask: usize;
    // SAFETY: the caller owns an executable ARM64 block and a live state
    // frame. The outer save area contains any backend ABI defect before it can
    // escape into Rust; x0 returns a mask for the ARM64EC-visible nonvolatile
    // register set after every original value has been restored. x18 remains
    // the read-only Windows TEB. Preserve x29 independently as the native
    // frame pointer even though generated code must never use it as state.
    unsafe {
        core::arch::asm!(
            "sub sp, sp, #64",
            "stp x19, x20, [sp, #0]",
            "stp x21, x22, [sp, #16]",
            "stp x25, x26, [sp, #32]",
            "stp x27, x29, [sp, #48]",
            "blr {entry}",
            "mov x9, xzr",
            "ldp x10, x11, [sp, #0]",
            "cmp x19, x10",
            "cset x12, ne",
            "orr x9, x9, x12",
            "cmp x20, x11",
            "cset x12, ne",
            "orr x9, x9, x12, lsl #1",
            "ldp x10, x11, [sp, #16]",
            "cmp x21, x10",
            "cset x12, ne",
            "orr x9, x9, x12, lsl #2",
            "cmp x22, x11",
            "cset x12, ne",
            "orr x9, x9, x12, lsl #3",
            "ldp x10, x11, [sp, #32]",
            "cmp x25, x10",
            "cset x12, ne",
            "orr x9, x9, x12, lsl #4",
            "cmp x26, x11",
            "cset x12, ne",
            "orr x9, x9, x12, lsl #5",
            "ldp x10, x11, [sp, #48]",
            "cmp x27, x10",
            "cset x12, ne",
            "orr x9, x9, x12, lsl #6",
            "cmp x29, x11",
            "cset x12, ne",
            "orr x9, x9, x12, lsl #7",
            "ldp x19, x20, [sp, #0]",
            "ldp x21, x22, [sp, #16]",
            "ldp x25, x26, [sp, #32]",
            "ldp x27, x29, [sp, #48]",
            "add sp, sp, #64",
            "mov x0, x9",
            entry = in(reg) entry,
            inlateout("x0") frame => register_mask,
            clobber_abi("C"),
        );
    }
    register_mask
}

impl BlockExecutor for PrismaExecutor {
    // Keep allocation, publication, execution and cache ownership in one
    // boundary: splitting it would make non-local Wine recovery unsound.
    fn execute(
        &self,
        guest_rip: u64,
        code: Vec<u8>,
        frame: &mut CpuStateFrame,
    ) -> Result<(), ExecError> {
        #[cfg(target_arch = "arm64ec")]
        {
            use prisma_runtime::executor::wrap_block;
            use prisma_runtime::jit_memory::ExecBuffer;

            let entry = if let Some(entry) = self.lookup(guest_rip, &code) {
                drop(code);
                entry
            } else {
                let callable = wrap_block(&code);
                let provider_allocation = ProviderOwnedMappingGuard::enter()?;
                let mut buffer = self.allocate_with_retry(callable.len(), ExecBuffer::alloc)?;
                drop(provider_allocation);
                if !buffer.write(&callable) {
                    return Err(ExecError::Write);
                }
                buffer.make_executable().map_err(ExecError::Protect)?;
                self.publish_entry(guest_rip, code, buffer)?
            };
            let sp_before: usize;
            let teb_before: usize;
            // SAFETY: these register reads establish the host-state invariants
            // checked after returning from generated code.
            unsafe {
                core::arch::asm!(
                    "mov {sp}, sp",
                    "mov {teb}, x18",
                    sp = out(reg) sp_before,
                    teb = out(reg) teb_before,
                    options(nomem, nostack, preserves_flags),
                );
            }
            // SAFETY: `wrap_block` emits native ARM64 with the Prisma
            // state-frame prologue and epilogue. A Rust ARM64EC indirect call
            // would route this anonymous JIT page through the x64 dispatcher;
            // issue the native branch directly and pass the frame in x0. The
            // outer save area is an independent safety boundary: generated
            // code must preserve the ARM64EC-visible nonvolatile set, while
            // x18 remains the TEB and unavailable registers are never touched.
            let register_mask = {
                let active_jit_frame = ActiveJitFrameGuard::enter(frame, guest_rip);
                // SAFETY: `entry` and `frame` stay live for this exact invocation.
                let register_mask =
                    unsafe { execute_arm64_jit(entry.ptr, frame as *mut CpuStateFrame) };
                drop(active_jit_frame);
                register_mask
            };
            let sp_after: usize;
            let teb_after: usize;
            // SAFETY: these register reads complete the host-state invariant checks.
            unsafe {
                core::arch::asm!(
                    "mov {sp}, sp",
                    "mov {teb}, x18",
                    sp = out(reg) sp_after,
                    teb = out(reg) teb_after,
                    options(nomem, nostack, preserves_flags),
                );
            }
            if register_mask != 0 {
                super::write_diagnostic(b"prisma-error: jit-host-state-detected\n");
                return Err(ExecError::HostStateCorruption {
                    register_mask: u16::try_from(register_mask)
                        .expect("ARM64 nonvolatile mask fits u16"),
                });
            }
            assert_eq!(
                sp_before, sp_after,
                "JIT corrupted the native stack pointer"
            );
            assert_eq!(
                teb_before, teb_after,
                "JIT corrupted the Windows TEB register"
            );
            Ok(())
        }
        #[cfg(not(target_arch = "arm64ec"))]
        {
            let _ = guest_rip;
            prisma_runtime::executor::execute_block(&code, frame)
        }
    }
}

static LIVE_RUNTIMES: AtomicUsize = AtomicUsize::new(0);

pub struct ThreadRuntime {
    cancel: AtomicBool,
    invalidate_cache: AtomicBool,
    active_dispatches: AtomicUsize,
    translation_cache: Mutex<DispatchTranslationCache>,
}

const MAX_DISPATCH_CACHE_ENTRIES: usize = 65_536;
const MAX_DISPATCH_CACHE_BYTES: usize = 32 * 1024 * 1024;

const fn persistent_dispatch_cache_enabled() -> bool {
    // The cache belongs to ThreadRuntime, all locks and temporary descriptors
    // are released before JIT entry, and provider-owned heap mappings are
    // excluded from Wine callbacks. Its ownership is therefore independent of
    // the native Rust stack that an ARM64EC NtContinue transition can abandon.
    true
}

fn dispatch_source_matches(source: &[u8], bytes: &[u8]) -> bool {
    let Some(candidate) = bytes.get(..source.len()) else {
        return false;
    };
    #[cfg(target_arch = "arm64ec")]
    {
        exact_jit_code_match(source, candidate)
    }
    #[cfg(not(target_arch = "arm64ec"))]
    {
        source == candidate
    }
}

#[derive(Debug)]
struct CachedDispatchTranslation {
    source: Vec<u8>,
    block: BlockTranslation,
    bytes: usize,
    generation: u64,
}

#[derive(Debug, Default)]
struct DispatchTranslationCache {
    entries: BTreeMap<u64, CachedDispatchTranslation>,
    insertion_order: BTreeMap<u64, u64>,
    bytes: usize,
    next_generation: u64,
}

impl DispatchTranslationCache {
    fn get(&self, rip: u64, bytes: &[u8]) -> Option<BlockTranslation> {
        let entry = self.entries.get(&rip)?;
        dispatch_source_matches(&entry.source, bytes).then(|| entry.block.clone())
    }

    fn insert(&mut self, rip: u64, bytes: &[u8], block: &BlockTranslation) {
        let Some(source) = bytes.get(..block.guest_bytes) else {
            return;
        };
        let entry_bytes = source.len().saturating_add(block.code.len());
        if entry_bytes > MAX_DISPATCH_CACHE_BYTES {
            return;
        }

        if let Some(previous) = self.entries.remove(&rip) {
            // A self-modifying instruction can be replaced indefinitely
            // without reaching the byte or entry budget.
            self.insertion_order.remove(&previous.generation);
            self.bytes = self.bytes.saturating_sub(previous.bytes);
        }
        self.next_generation = self.next_generation.wrapping_add(1);
        let generation = self.next_generation;
        self.entries.insert(
            rip,
            CachedDispatchTranslation {
                source: source.to_vec(),
                block: block.clone(),
                bytes: entry_bytes,
                generation,
            },
        );
        self.insertion_order.insert(generation, rip);
        self.bytes = self.bytes.saturating_add(entry_bytes);
        self.evict_to_limits();
    }

    fn evict_to_limits(&mut self) {
        while self.entries.len() > MAX_DISPATCH_CACHE_ENTRIES
            || self.bytes > MAX_DISPATCH_CACHE_BYTES
        {
            let Some((generation, rip)) = self.insertion_order.pop_first() else {
                self.clear();
                break;
            };
            if self.entries.get(&rip).map(|entry| entry.generation) == Some(generation) {
                if let Some(entry) = self.entries.remove(&rip) {
                    self.bytes = self.bytes.saturating_sub(entry.bytes);
                }
            }
        }
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.insertion_order.clear();
        self.bytes = 0;
    }
}

impl ThreadRuntime {
    pub fn new() -> Self {
        LIVE_RUNTIMES.fetch_add(1, Ordering::AcqRel);
        Self {
            cancel: AtomicBool::new(false),
            invalidate_cache: AtomicBool::new(false),
            active_dispatches: AtomicUsize::new(0),
            translation_cache: Mutex::new(DispatchTranslationCache::default()),
        }
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }

    pub fn active_dispatches(&self) -> usize {
        self.active_dispatches.load(Ordering::Acquire)
    }

    pub fn clear_cache(&self) {
        self.invalidate_cache.store(true, Ordering::Release);
        self.translation_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }

    fn translate_block_cached(
        &self,
        translator: &mut Translator,
        rip: u64,
        bytes: &[u8],
        max_instructions: usize,
    ) -> Result<BlockTranslation, TranslateError> {
        self.translate_block_with_cache_policy(
            translator,
            rip,
            bytes,
            max_instructions,
            persistent_dispatch_cache_enabled(),
        )
    }

    fn translate_block_with_cache_policy(
        &self,
        translator: &mut Translator,
        rip: u64,
        bytes: &[u8],
        max_instructions: usize,
        persistent_cache: bool,
    ) -> Result<BlockTranslation, TranslateError> {
        if !persistent_cache {
            // Wine resumes each ARM64EC block through a non-local NtContinue
            // transition. Do not retain allocator-backed translator state across
            // that boundary until its preservation contract is proven.
            translator.clear_cache();
            let result = translate_dispatch_block(translator, rip, bytes, max_instructions);
            translator.clear_cache();
            return result;
        }
        if max_instructions == 1 {
            let cached = self
                .translation_cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get(rip, bytes);
            if let Some(block) = cached {
                return Ok(block);
            }
        }

        let block = translate_dispatch_block(translator, rip, bytes, max_instructions)?;
        if max_instructions == 1 {
            self.translation_cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .insert(rip, bytes, &block);
        }
        Ok(block)
    }

    // This loop is the state-machine boundary for one guest thread. Helpers
    // may compute transitions, but ownership and cleanup remain visible here.
    #[allow(clippy::too_many_lines)]
    pub fn dispatch<M: GuestMemory, E: BlockExecutor>(
        &self,
        context: &mut Arm64EcContext,
        memory: &M,
        executor: &E,
        limits: DispatchLimits,
    ) -> Result<DispatchReport, DispatchError> {
        if limits.max_blocks == 0
            || limits.max_fetch_bytes == 0
            || limits.max_instructions_per_block == 0
        {
            return Err(DispatchError::InvalidLimits);
        }

        let _lease = DispatchLease::new(self);
        let mut frame = context.load_frame();
        initialize_windows_segment_bases(&mut frame);
        let mut rip = context.pc_rip;
        let mut instructions = 0usize;

        for block_index in 0..limits.max_blocks {
            if self.cancel.load(Ordering::Acquire) {
                context.store_frame(&frame, rip);
                return Ok(DispatchReport {
                    stop: DispatchStop::Cancelled,
                    blocks: block_index,
                    instructions,
                    rip,
                });
            }
            if self.invalidate_cache.swap(false, Ordering::AcqRel) {
                self.translation_cache
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .clear();
            }
            if is_arm64ec_code(rip) {
                if crate::is_native_return_continuation(rip) {
                    context.store_frame(&frame, rip);
                    return Ok(DispatchReport {
                        stop: DispatchStop::NativeReturnRequired,
                        blocks: block_index,
                        instructions,
                        rip,
                    });
                }
                #[cfg(all(windows, target_arch = "arm64ec"))]
                match prepare_arm64ec_entry(context, &mut frame, memory, rip)? {
                    Arm64EcEntry::Native => {}
                    Arm64EcEntry::Returned(next) => {
                        rip = next;
                        continue;
                    }
                }
                #[cfg(not(all(windows, target_arch = "arm64ec")))]
                context.store_frame(&frame, rip);
                return Ok(DispatchReport {
                    stop: DispatchStop::NativeTransitionRequired,
                    blocks: block_index,
                    instructions,
                    rip,
                });
            }

            let mut scratch = [0; 15];
            let bytes = memory
                .fetch_code(rip, limits.max_fetch_bytes, &mut scratch)
                .map_err(|detail| DispatchError::MemoryRead { rip, detail })?;
            if bytes.is_empty() {
                return Err(DispatchError::MemoryRead {
                    rip,
                    detail: "reader returned no bytes".to_owned(),
                });
            }
            // Dispatch owns the executable cache. Keep translator state
            // block-local, and avoid constructing an optimization pipeline for
            // the production one-instruction boundary.
            let mut translator = if limits.max_instructions_per_block == 1 {
                Translator::for_dispatch()
            } else {
                Translator::new()
            };
            let block = self.translate_block_cached(
                &mut translator,
                rip,
                &bytes,
                limits.max_instructions_per_block,
            );
            let block = block.map_err(|source| DispatchError::Translation { rip, source })?;
            drop(translator);
            // A non-local Wine transition can abandon the native stack.
            drop(bytes);
            let block_instruction_count = block.instruction_count;
            let block_guest_bytes = block.guest_bytes;
            let block_ended_at_terminator = block.ended_at_terminator;
            frame.exit_reason = EXIT_NORMAL;
            frame.next_pc = 0;
            let execution = executor.execute(rip, block.code, &mut frame);
            execution.map_err(|source| DispatchError::Execution { rip, source })?;
            instructions = instructions.saturating_add(block_instruction_count);
            let blocks = block_index + 1;

            match frame.exit_reason {
                EXIT_BRANCH => {
                    rip = frame.next_pc;
                    context.store_frame(&frame, rip);
                }
                EXIT_NORMAL if !block_ended_at_terminator => {
                    rip = rip.wrapping_add(block_guest_bytes as u64);
                    context.store_frame(&frame, rip);
                }
                EXIT_NORMAL => {
                    context.store_frame(&frame, rip);
                    return Ok(DispatchReport {
                        stop: DispatchStop::NativeTransitionRequired,
                        blocks,
                        instructions,
                        rip,
                    });
                }
                EXIT_SYSCALL => {
                    let status = dispatch_win64_syscall(memory, &frame, rip)?;
                    frame.gpr[gpr::RAX] = u64::from(u32::from_ne_bytes(status.to_ne_bytes()));
                    rip = rip.wrapping_add(block_guest_bytes as u64);
                    context.store_frame(&frame, rip);
                }
                reason => {
                    context.store_frame(&frame, rip);
                    return Err(DispatchError::UnknownExitReason { rip, reason });
                }
            }
        }

        Ok(DispatchReport {
            stop: DispatchStop::BlockLimit,
            blocks: limits.max_blocks,
            instructions,
            rip,
        })
    }
}
fn translate_dispatch_block(
    translator: &mut Translator,
    rip: u64,
    bytes: &[u8],
    max_instructions: usize,
) -> Result<BlockTranslation, TranslateError> {
    // Wine's x64 ntdll stubs select SYSCALL or INT 2E at runtime. Both
    // take two bytes and use the same Win64 service table and argument ABI.
    // Normalize only here so the cache still checks the original guest bytes.
    let int_2e = bytes.starts_with(&[0xcd, 0x2e]);
    if max_instructions == 1 || int_2e {
        let bytes = if int_2e { &[0x0f, 0x05][..] } else { bytes };
        let (translation, ended_at_terminator) =
            translator.translate_dispatch_instruction(rip, bytes)?;
        return Ok(BlockTranslation {
            code: translation.code,
            instruction_count: 1,
            guest_bytes: translation.guest_bytes,
            ended_at_terminator,
            // The runtime resolves each exit from the live state frame. Static
            // CFG successors are intentionally unnecessary at this boundary.
            successors: Vec::new(),
        });
    }

    // Preserve arithmetic/test NZCV through its terminating Jcc by preferring
    // one fused lowering unit. If the migration backend rejects that unit
    // (notably vector-register pressure), retry with isolated cached
    // instructions; those fallback blocks contain no cross-instruction flags.
    match translator.translate_fused_block(rip, bytes, max_instructions) {
        Ok(block) => Ok(block),
        Err(TranslateError::Lower(_)) => translator.translate_block(rip, bytes, max_instructions),
        Err(error) => Err(error),
    }
}

impl Drop for ThreadRuntime {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
        LIVE_RUNTIMES.fetch_sub(1, Ordering::AcqRel);
    }
}

struct DispatchLease<'a>(&'a ThreadRuntime);

impl<'a> DispatchLease<'a> {
    fn new(runtime: &'a ThreadRuntime) -> Self {
        runtime.active_dispatches.fetch_add(1, Ordering::AcqRel);
        Self(runtime)
    }
}

impl Drop for DispatchLease<'_> {
    fn drop(&mut self) {
        self.0.active_dispatches.fetch_sub(1, Ordering::AcqRel);
    }
}

pub fn live_runtime_count() -> usize {
    LIVE_RUNTIMES.load(Ordering::Acquire)
}

#[cfg(all(windows, target_arch = "arm64ec"))]
pub struct ProcessMemory;

#[cfg(any(test, all(windows, target_arch = "arm64ec")))]
fn fetch_process_code(
    rip: u64,
    dst: &mut [u8],
    mut read: impl FnMut(u64, &mut [u8]) -> Result<usize, ()>,
) -> Result<&[u8], String> {
    // A valid instruction can end just before an inaccessible guest page.
    // Try the full range first so cross-page instructions remain decodable.
    let page_left = 4096 - (rip & 4095) as usize;
    let count = match read(rip, dst) {
        Err(()) if page_left < dst.len() => read(rip, &mut dst[..page_left])
            .ok()
            .filter(|&n| n <= page_left),
        result => result.ok(),
    };
    count
        .and_then(|n| dst.get(..n))
        .ok_or_else(|| "ReadProcessMemory rejected the guest range".to_owned())
}

#[cfg(all(windows, target_arch = "arm64ec"))]
fn read_current_process_memory_into(address: u64, bytes: &mut [u8]) -> Result<usize, ()> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut std::ffi::c_void;
        fn ReadProcessMemory(
            process: *mut std::ffi::c_void,
            base: *const std::ffi::c_void,
            buffer: *mut std::ffi::c_void,
            size: usize,
            read: *mut usize,
        ) -> i32;
    }

    let mut read = 0usize;
    // SAFETY: the slice is a valid writable destination;
    // ReadProcessMemory validates the source range in the current process.
    let ok = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            address as *const std::ffi::c_void,
            bytes.as_mut_ptr().cast(),
            bytes.len(),
            &raw mut read,
        )
    };
    if ok == 0 {
        return Err(());
    }
    Ok(read)
}

#[cfg(all(windows, target_arch = "arm64ec"))]
pub(super) fn read_current_process_memory(address: u64, length: usize) -> Result<Vec<u8>, String> {
    let mut bytes = vec![0_u8; length];
    let read = read_current_process_memory_into(address, &mut bytes).map_err(|()| {
        // This runs immediately after guest JIT execution. Keep the failure
        // path allocation-simple so a rejected guest range reaches the typed
        // dispatcher diagnostic instead of invoking Windows error formatting.
        "ReadProcessMemory rejected the guest range".to_owned()
    })?;
    bytes.truncate(read);
    Ok(bytes)
}

#[cfg(all(windows, target_arch = "arm64ec"))]
/// Writes one synthetic x64 return address into the current ARM64EC stack.
///
/// # Safety
///
/// `address` must identify eight writable bytes owned by the calling thread's
/// live Wine stack for the duration of this call.
pub unsafe fn write_current_process_u64(address: u64, value: u64) -> Result<(), String> {
    let address = usize::try_from(address)
        .map_err(|_| "stack address does not fit the native pointer width".to_owned())?;
    if address == 0 {
        return Err("stack address is null".to_owned());
    }
    // SAFETY: the caller supplies a live writable stack slot. The x64 stack is
    // only 8-byte aligned, so use an unaligned store explicitly.
    unsafe { (address as *mut u64).write_unaligned(value) };
    Ok(())
}

#[cfg(all(windows, target_arch = "arm64ec"))]
impl GuestMemory for ProcessMemory {
    fn fetch_code<'a>(
        &self,
        rip: u64,
        max_len: usize,
        scratch: &'a mut [u8],
    ) -> Result<Cow<'a, [u8]>, String> {
        let Some(dst) = scratch.get_mut(..max_len) else {
            return self.read_code(rip, max_len).map(Cow::Owned);
        };
        fetch_process_code(rip, dst, read_current_process_memory_into).map(Cow::Borrowed)
    }

    fn read_code(&self, rip: u64, max_len: usize) -> Result<Vec<u8>, String> {
        read_current_process_memory(rip, max_len)
    }

    fn read_data(&self, address: u64, length: usize) -> Result<Vec<u8>, String> {
        let bytes = read_current_process_memory(address, length)?;
        if bytes.len() != length {
            return Err(format!(
                "short process-memory read: expected {length} bytes, got {}",
                bytes.len()
            ));
        }
        Ok(bytes)
    }
}

#[cfg(any(test, all(windows, target_arch = "arm64ec")))]
#[repr(C)]
struct ChpeV2CpuAreaInfo {
    in_simulation: u8,
    in_syscall_callback: u8,
    padding: [u8; 6],
    emulator_stack_base: u64,
    emulator_stack_limit: u64,
    context_amd64: *mut Arm64EcContext,
    suspend_doorbell: *mut u32,
    loading_module_modflag: u64,
    emulator_data: [*mut std::ffi::c_void; 4],
    emulator_data_inline: u64,
}

#[cfg(any(test, all(windows, target_arch = "arm64ec")))]
unsafe fn context_from_cpu_area<'a>(
    area: *mut ChpeV2CpuAreaInfo,
) -> Result<&'a mut Arm64EcContext, DispatchError> {
    // SAFETY: the caller guarantees that a non-null pointer refers to Wine's
    // current-thread CHPE area for the duration of the returned borrow.
    let area = unsafe { area.as_mut() }.ok_or(DispatchError::ContextUnavailable)?;
    if area.in_simulation == 0 {
        return Err(DispatchError::ContextUnavailable);
    }
    // SAFETY: Wine owns and thread-serializes ContextAmd64 while simulation is
    // active. A null context is rejected without dereferencing it.
    unsafe { area.context_amd64.as_mut() }.ok_or(DispatchError::ContextUnavailable)
}

#[cfg(all(windows, target_arch = "arm64ec"))]
unsafe fn current_wine_cpu_area() -> Result<&'static mut ChpeV2CpuAreaInfo, DispatchError> {
    const CHPE_V2_CPU_AREA_OFFSET: usize = 0x1788;
    let teb: usize;
    // SAFETY: Windows ARM64 reserves x18 for the current TEB.
    unsafe { core::arch::asm!("mov {}, x18", out(reg) teb) };
    if teb == 0 {
        return Err(DispatchError::ContextUnavailable);
    }
    // SAFETY: Wine uses the Windows 64-bit TEB layout and stores the CHPE v2
    // area pointer at offset 0x1788 before invoking BeginSimulation.
    let area = unsafe {
        (teb.checked_add(CHPE_V2_CPU_AREA_OFFSET)
            .ok_or(DispatchError::ContextUnavailable)? as *const *mut ChpeV2CpuAreaInfo)
            .read()
    };
    // SAFETY: the pointer was loaded from the calling thread's TEB.
    unsafe { area.as_mut() }.ok_or(DispatchError::ContextUnavailable)
}

#[cfg(all(windows, target_arch = "arm64ec"))]
pub unsafe fn current_wine_context() -> Result<&'static mut Arm64EcContext, DispatchError> {
    // SAFETY: the caller is Wine's current simulation thread.
    let area = unsafe { current_wine_cpu_area()? };
    // SAFETY: the pointer was obtained from the current TEB, and Wine keeps the
    // area and context live for the non-returning simulation transition.
    unsafe { context_from_cpu_area(area) }
}

#[cfg(all(windows, target_arch = "arm64ec"))]
pub unsafe fn current_wine_transition_context() -> Result<&'static mut Arm64EcContext, DispatchError>
{
    // SAFETY: transition callbacks run on the thread that owns this CHPE area.
    let area = unsafe { current_wine_cpu_area()? };
    // SAFETY: Wine owns and serializes ContextAmd64 across the transition.
    unsafe { area.context_amd64.as_mut() }.ok_or(DispatchError::ContextUnavailable)
}

#[cfg(all(windows, target_arch = "arm64ec"))]
pub unsafe fn capture_native_context(context: &mut Arm64EcContext) {
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn RtlCaptureContext(context: *mut Arm64EcContext);
    }

    // SAFETY: the destination is Wine's writable 0x4d0-byte hybrid context.
    unsafe { RtlCaptureContext(context) };
}

#[cfg(all(windows, target_arch = "arm64ec"))]
pub unsafe fn set_simulation_active(active: bool) -> Result<(), DispatchError> {
    // SAFETY: transition callbacks run on the thread that owns this CHPE area.
    let area = unsafe { current_wine_cpu_area()? };
    area.in_simulation = u8::from(active);
    Ok(())
}

#[cfg(all(windows, target_arch = "arm64ec"))]
pub unsafe fn resume_wine_context(context: &mut Arm64EcContext) -> ! {
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtContinue(context: *mut Arm64EcContext, alertable: i32) -> i32;
    }

    // SAFETY: the CHPE area belongs to this thread. Clearing the flag hands
    // context ownership back to Wine before the non-returning continuation.
    let _ = unsafe { set_simulation_active(false) };

    // SAFETY: `context` is Wine's live AMD64-compatible context. NtContinue
    // either resumes x64 through KiUserEmulationDispatcher or restores an EC
    // target natively; success does not return.
    let status = unsafe { NtContinue(context, 0) };
    // SAFETY: reaching this path means continuation failed. Terminating the
    // exact current Wine process prevents execution of KiUserEmulationDispatcher's
    // deliberate `brk #1` with a partially transferred context.
    // SAFETY: continuation failed and the current process cannot safely resume.
    unsafe { terminate_current_process(status) }
}

#[cfg(all(windows, target_arch = "arm64ec"))]
pub unsafe fn terminate_current_process(status: i32) -> ! {
    const CURRENT_PROCESS_PSEUDO_HANDLE: isize = -1;

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtTerminateProcess(process: *mut std::ffi::c_void, status: i32) -> i32;
    }

    // SAFETY: the pseudo-handle identifies only the calling Wine process.
    let _ = unsafe {
        NtTerminateProcess(
            CURRENT_PROCESS_PSEUDO_HANDLE as *mut std::ffi::c_void,
            status,
        )
    };
    std::process::abort()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    #[test]
    fn dispatch_diagnostics_are_static_and_classify_nested_failures() {
        assert_eq!(
            DispatchError::Execution {
                rip: 0x1000,
                source: ExecError::HostStateCorruption { register_mask: 1 },
            }
            .diagnostic_marker(),
            b"prisma-error: execution-host-state\n"
        );
        assert_eq!(
            DispatchError::Translation {
                rip: 0x2000,
                source: TranslateError::Truncated {
                    offset: 1,
                    consumed: 2,
                    remaining: 1,
                },
            }
            .diagnostic_marker(),
            b"prisma-error: translation-truncated\n"
        );
        assert_eq!(
            DispatchError::UnknownSyscall { rip: 0x3000, id: 7 }.diagnostic_marker(),
            b"prisma-error: unknown-syscall\n"
        );
    }

    #[test]
    fn jit_cache_keeps_linear_ownership_past_tree_split_sizes() {
        let executor = PrismaExecutor::default();
        for value in 0_u8..32 {
            let guest_rip = 0x1000 + u64::from(value);
            let code = vec![
                value,
                value.wrapping_add(1),
                value.wrapping_add(2),
                value.wrapping_add(3),
            ];
            let mut buffer = prisma_runtime::jit_memory::ExecBuffer::alloc(code.len()).unwrap();
            assert!(buffer.write(&code));
            let entry = executor
                .publish_entry(guest_rip, code.clone(), buffer)
                .unwrap();
            assert_eq!(executor.cached_entry(guest_rip, &code), Some(entry.ptr));
        }
        let cache = executor.cache.lock().unwrap();
        let entry_count = cache.buffers.len();
        let bytes = cache.bytes;
        let summed_capacity = cache
            .buffers
            .iter()
            .map(|(_, _, buffer)| buffer.capacity())
            .sum();
        drop(cache);
        assert_eq!(entry_count, 32);
        assert_eq!(bytes, summed_capacity);
    }

    #[test]
    fn jit_replacement_preserves_slots_and_rejects_old_code() {
        let executor = PrismaExecutor::default();
        for value in [3_u8, 1, 4, 2, 5] {
            let rip = if value == 5 { 1 } else { u64::from(value) };
            let mut buffer = prisma_runtime::jit_memory::ExecBuffer::alloc(1).unwrap();
            assert!(buffer.write(&[value]));
            executor.publish_entry(rip, vec![value], buffer).unwrap();
        }
        assert!(executor.cached_entry(1, &[1]).is_none());
        assert!(executor.cached_entry(1, &[5]).is_some());
        for value in 2_u8..=4 {
            assert!(executor.cached_entry(u64::from(value), &[value]).is_some());
        }
        let cache = executor.cache.lock().unwrap();
        assert_eq!(cache.slots.len(), 4);
        assert_eq!(cache.buffers.len(), 4);
    }

    #[test]
    fn identical_bodies_use_one_mapping_and_verify_candidate_bytes() {
        let executor = PrismaExecutor::default();
        let code = [1, 2, 3, 4];
        let buffer = prisma_runtime::jit_memory::ExecBuffer::alloc(code.len()).unwrap();
        let capacity = buffer.capacity();
        let first = executor
            .publish_entry(1, code.to_vec(), buffer)
            .unwrap()
            .ptr;
        for rip in 2..=1000 {
            assert_eq!(executor.cached_entry(rip, &code), Some(first));
        }
        let second = prisma_runtime::jit_memory::ExecBuffer::alloc(code.len()).unwrap();
        assert_eq!(
            executor
                .publish_entry(2, code.to_vec(), second)
                .unwrap()
                .ptr,
            first
        );
        {
            let mut cache = executor.cache.lock().unwrap();
            assert_eq!(cache.buffers.len(), 1);
            assert_eq!(cache.bytes, capacity);
            assert_eq!(cache.slots.len(), 1);
            assert_eq!(cache.bodies.len(), 1);
            // Force a collision without relying on a particular hash algorithm.
            cache.bodies.insert(JitCache::body_key(&[0; 4]), 0);
            assert!(cache.get(3, &[0; 4]).is_none());
            cache.bodies.remove(&JitCache::body_key(&[0; 4]));
        }
        let next = prisma_runtime::jit_memory::ExecBuffer::alloc(code.len()).unwrap();
        let replacement = executor.publish_entry(1, vec![7; 4], next).unwrap();
        assert!(executor.cached_entry(2, &code).is_none());
        assert_eq!(executor.cached_entry(2, &[7; 4]), Some(replacement.ptr));
        assert_eq!(executor.cache.lock().unwrap().bodies.len(), 1);
    }

    #[test]
    fn executor_publish_deduplicates_concurrent_unlocked_misses() {
        let executor = std::sync::Arc::new(PrismaExecutor::default());
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(4));
        let guest_rip = 0x2000;
        let code = vec![0x11, 0x22, 0x33, 0x44];
        let workers: [_; 4] = std::array::from_fn(|_| {
            let executor = std::sync::Arc::clone(&executor);
            let barrier = std::sync::Arc::clone(&barrier);
            let code = code.clone();
            std::thread::spawn(move || {
                let mut candidate =
                    prisma_runtime::jit_memory::ExecBuffer::alloc(code.len()).unwrap();
                assert!(candidate.write(&code));
                barrier.wait();
                executor
                    .publish_entry(guest_rip, code, candidate)
                    .unwrap()
                    .ptr as usize
            })
        });
        let entries: Vec<_> = workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .collect();

        assert!(entries.iter().all(|entry| *entry == entries[0]));
        assert_eq!(
            executor
                .cached_entry(guest_rip, &code)
                .map(|entry| entry as usize),
            Some(entries[0])
        );
        let cache = executor.cache.lock().unwrap();
        let entry_count = cache.buffers.len();
        let bytes = cache.bytes;
        let capacity = cache.buffers[0].2.capacity();
        drop(cache);
        assert_eq!(entry_count, 1);
        assert_eq!(bytes, capacity);
    }

    #[test]
    fn jit_cache_replaces_stale_code_at_the_same_guest_rip() {
        let executor = PrismaExecutor::default();
        let guest_rip = 0x3000;
        let first_code = vec![0x11, 0x22, 0x33, 0x44];
        let mut first_buffer =
            prisma_runtime::jit_memory::ExecBuffer::alloc(first_code.len()).unwrap();
        assert!(first_buffer.write(&first_code));
        executor
            .publish_entry(guest_rip, first_code.clone(), first_buffer)
            .unwrap();

        let second_code = vec![0xaa, 0xbb, 0xcc, 0xdd];
        let mut second_buffer =
            prisma_runtime::jit_memory::ExecBuffer::alloc(second_code.len()).unwrap();
        assert!(second_buffer.write(&second_code));
        let second_entry = executor
            .publish_entry(guest_rip, second_code.clone(), second_buffer)
            .unwrap();

        assert_eq!(executor.cached_entry(guest_rip, &first_code), None);
        assert_eq!(
            executor.cached_entry(guest_rip, &second_code),
            Some(second_entry.ptr)
        );
        let cache = executor.cache.lock().unwrap();
        assert_eq!(cache.buffers.len(), 1);
        assert_eq!(cache.bytes, cache.buffers[0].2.capacity());
    }

    #[test]
    fn jit_cache_retains_only_the_most_recent_guest_rips_in_order() {
        let mut cache = JitCache::default();
        for rip in 0_u64..36 {
            cache.record_rip(rip);
        }
        let (rips, count) = cache.recent_rips();
        assert_eq!(count, RECENT_JIT_RIP_COUNT);
        let expected: [u64; RECENT_JIT_RIP_COUNT] = std::array::from_fn(|index| 4 + index as u64);
        assert_eq!(rips, expected);
    }

    #[test]
    fn stackcache_event_captures_refill_and_pop_links() {
        let mut frame = CpuStateFrame::default();
        frame.gpr[gpr::R14] = 0x1000;
        frame.gpr[gpr::RAX] = 0x2000;
        frame.gpr[gpr::RBX] = 0x3000;
        frame.gpr[gpr::RCX] = 0x4000;
        frame.gpr[gpr::RSP] = 0x5000;
        frame.gpr[gpr::R8] = 0x6000;
        frame.gpr[gpr::RDI] = 0x7000;
        let memory = BTreeMap::from([
            (0x1000, 0x1100),
            (0x1008, 0x1800),
            (0x2000, 0x2100),
            (0x2008, 0x2800),
            (0x3000, 0x3100),
            (0x3008, 0x3800),
            (0x4000, 0x4100),
            (0x4008, 0x4800),
            (0x4100, 0x4110),
            (0x4108, 0x4180),
            (0x6000, 0x6100),
            (0x6008, 0x6800),
            (0x7018, 0x7100),
            (0x7060, 0x7200),
        ]);
        assert_eq!(
            morestack_event_with_reader(GO_STACKALLOC_CACHE_POP_RIP - 1, &frame, |_| None),
            None
        );
        let event = morestack_event_with_reader(GO_STACKALLOC_CACHE_POP_RIP, &frame, |address| {
            memory.get(&address).copied()
        })
        .unwrap();
        assert_eq!(event.rip, GO_STACKALLOC_CACHE_POP_RIP);
        assert_eq!(event.r14, 0x1000);
        assert_eq!(event.rax, 0x2000);
        assert_eq!(event.rbx, 0x3000);
        assert_eq!(event.rcx, 0x4000);
        assert_eq!(event.rsp, 0x5000);
        assert_eq!(event.r8, 0x6000);
        assert_eq!((event.r14_stack_lo, event.r14_stack_hi), (0x1100, 0x1800));
        assert_eq!((event.rax_stack_lo, event.rax_stack_hi), (0x2100, 0x2800));
        assert_eq!((event.rcx_stack_lo, event.rcx_stack_hi), (0x6100, 0x6800));
        assert!(should_record_stack_event(event));
        let refill_event =
            morestack_event_with_reader(GO_STACKCACHE_REFILL_LOOP_STATE_RIP, &frame, |address| {
                memory.get(&address).copied()
            })
            .unwrap();
        assert_eq!(refill_event.r8, 0x7000);
        assert_eq!(
            (refill_event.r14_stack_lo, refill_event.r14_stack_hi),
            (0x7100, 0x7200)
        );
        assert_eq!(
            (refill_event.rax_stack_lo, refill_event.rax_stack_hi),
            (0x4110, 0x4180)
        );
        assert_eq!(
            (refill_event.rcx_stack_lo, refill_event.rcx_stack_hi),
            (0x4100, 0x4800)
        );
        assert!(should_record_stack_event(refill_event));
        assert!(!should_record_stack_event(MorestackEvent {
            rip: GO_STACKALLOC_CACHE_POP_RIP - 1,
            ..event
        }));
    }

    #[test]
    fn stackcache_link_watch_reports_first_nonzero_tail_at_block_boundary() {
        let watch = StackcacheLinkWatch::new();
        watch.arm_from_refill(MorestackEvent {
            rip: GO_STACKCACHE_REFILL_LOOP_STATE_RIP,
            rax: 0x4000,
            rax_stack_lo: 0,
            rcx_stack_lo: 0x4100,
            ..MorestackEvent::default()
        });
        let mut frame = CpuStateFrame::default();
        frame.gpr[gpr::R14] = 0x1000;
        frame.gpr[gpr::RAX] = 0xa000;
        frame.gpr[gpr::RBX] = 0xb000;
        frame.gpr[gpr::RCX] = 0xc000;
        frame.gpr[gpr::RSP] = 0x5000;
        frame.gpr[gpr::R8] = 0x8000;
        frame.gpr[gpr::RSI] = 0x2000;
        frame.gpr[gpr::RDI] = 0x4100;
        let mut memory = BTreeMap::from([
            (0x1000, 0x1100),
            (0x1008, 0x1800),
            (0x4100, 0),
            (0x4108, 0x4800),
            (0x5000, 0x700c),
            (0x6000, 0x6100),
            (0x6008, 0x6800),
        ]);
        assert_eq!(
            watch.mutation_event_with_reader(0x7000, &frame, |address| {
                memory.get(&address).copied()
            }),
            None
        );
        memory.insert(0x4100, 0x6000);
        let event = watch
            .mutation_event_with_reader(0x7008, &frame, |address| memory.get(&address).copied())
            .unwrap();
        assert_eq!(event.rip, 0x7008);
        assert_eq!(event.rax, 0xa000);
        assert_eq!(event.rbx, 0xb000);
        assert_eq!(event.rcx, 0xc000);
        assert_eq!(event.rsp, 0x5000);
        assert_eq!(event.r8, 0x700c);
        assert_eq!((event.r14_stack_lo, event.r14_stack_hi), (0x2000, 0x4100));
        assert_eq!((event.rax_stack_lo, event.rax_stack_hi), (0x4100, 0x6000));
        assert_eq!((event.rcx_stack_lo, event.rcx_stack_hi), (0x6100, 0x6800));
        assert_eq!(
            watch.mutation_event_with_reader(0x7010, &frame, |address| {
                memory.get(&address).copied()
            }),
            None
        );
    }

    #[test]
    fn palloc_origin_tracker_retains_manual_span_bitmap_state_for_later_alias() {
        let tracker = PallocOriginTracker::new();
        let mut frame = CpuStateFrame::default();
        frame.gpr[gpr::R14] = 0x7000;
        tracker.record_stackpool_call(GO_STACKCACHE_REFILL_POOL_CALL_RIP, &frame);
        frame.gpr[gpr::RAX] = 0x9000;
        frame.gpr[gpr::RBX] = 256;
        frame.gpr[gpr::RCX] = 2;
        frame.gpr[gpr::RSP] = 0xa000;
        let memory = BTreeMap::from([(0x9020, 0x7)]);
        tracker.record_palloc_range_with_reader(
            GO_PALLOC_DATA_ALLOC_RANGE_RIP,
            &frame,
            |address| memory.get(&address).copied(),
        );
        tracker.associate_refill(MorestackEvent {
            rip: GO_STACKCACHE_REFILL_LOOP_STATE_RIP,
            r14: 0x7000,
            r8: 0x8000,
            r14_stack_lo: 0x1c60_abe0_2000,
            ..MorestackEvent::default()
        });
        let event = tracker.origin_event(0x8000, 0x1c60_abe0_2000).unwrap();
        assert_eq!(event.rip, GO_PALLOC_DATA_ALLOC_RANGE_RIP);
        assert_eq!(event.r14, 0x1c60_abe0_2000);
        assert_eq!(event.rax, 0x9000);
        assert_eq!(event.rbx, 256);
        assert_eq!(event.rcx, 2);
        assert_eq!(event.rsp, 1);
        assert_eq!(event.r8, 0x8000);
        assert_eq!(event.r14_stack_lo, 0x1c60_abe0_2000);
        assert_eq!(event.r14_stack_hi, 0x9020);
        assert_eq!(event.rax_stack_lo, 0x7);
        assert_eq!(event.rax_stack_hi, 0x2);
        assert_eq!(event.rcx_stack_lo, 0x2);
        assert_eq!(event.rcx_stack_hi, 0);
        assert_eq!(tracker.origin_event(0x8008, 0x1c60_abe0_2000), None);
        let missing = tracker
            .origin_miss_event(0x7000, 0x8008, 0x1c60_abe0_2000, 0x1c60_abe0_2000)
            .unwrap();
        assert_eq!(missing.rax, 0);
        assert_eq!(missing.rbx, 4);
        assert_eq!(missing.rax_stack_lo, 1);
        assert_eq!(missing.rax_stack_hi, 1);
        assert_eq!(tracker.origin_event(0x8000, 0x1c60_abe0_6000), None);
        let outside_range = tracker
            .origin_miss_event(0x7000, 0x8000, 0x1c60_abe0_2000, 0x1c60_abe0_6000)
            .unwrap();
        assert_eq!(outside_range.rax, 0);
        assert_eq!(outside_range.rbx, 5);
        assert_eq!(outside_range.rcx_stack_lo, 1);
        assert_eq!(outside_range.rcx_stack_hi, 256);
    }

    #[test]
    fn palloc_origin_tracker_associates_span_at_stackpool_creation_return() {
        let tracker = PallocOriginTracker::new();
        let mut frame = CpuStateFrame::default();
        frame.gpr[gpr::R14] = 0x7000;
        tracker.record_stackpool_call(GO_STACKPOOL_CREATE_CALL_RIP, &frame);
        frame.gpr[gpr::RAX] = 0x9000;
        frame.gpr[gpr::RBX] = 256;
        frame.gpr[gpr::RCX] = 4;
        tracker
            .record_palloc_range_with_reader(GO_PALLOC_DATA_ALLOC_RANGE_RIP, &frame, |_| Some(0x7));

        frame.gpr[gpr::RAX] = 0x8000;
        let creation_event = tracker
            .associate_stackpool_creation_with_reader(
                GO_STACKPOOL_CREATE_RETURN_RIP,
                &frame,
                |address| (address == 0x8018).then_some(0x1c60_abe0_2000),
            )
            .unwrap();
        assert_eq!(creation_event.rip, GO_STACKPOOL_CREATE_RETURN_RIP);
        assert_eq!(creation_event.r14, 0x1c60_abe0_4000);
        assert_eq!(creation_event.rax, 0x9000);
        assert_eq!(creation_event.rbx, 256);
        assert_eq!(creation_event.rcx, 4);
        assert_eq!(creation_event.rsp, 1);
        assert_eq!(creation_event.r8, 0x8000);

        let event = tracker.origin_event(0x8000, 0x1c60_abe0_2000).unwrap();
        assert_eq!(event.rip, GO_PALLOC_DATA_ALLOC_RANGE_RIP);
        assert_eq!(event.r14, 0x1c60_abe0_2000);
        assert_eq!(event.rax, 0x9000);
        assert_eq!(event.rbx, 256);
        assert_eq!(event.rcx, 4);
        assert_eq!(event.rsp, 1);
        assert_eq!(event.r8, 0x8000);
    }

    #[test]
    fn palloc_origin_tracker_associates_page_cache_fast_path_at_creation() {
        let tracker = PallocOriginTracker::new();
        let mut frame = CpuStateFrame::default();
        frame.gpr[gpr::R14] = 0x7000;
        tracker.record_stackpool_call(GO_STACKPOOL_CREATE_CALL_RIP, &frame);

        frame.gpr[gpr::RAX] = 0xa000;
        frame.gpr[gpr::RBX] = 4;
        let before = BTreeMap::from([
            (0xa000, 0x1c60_abe0_0000),
            (0xa008, 0x1f00),
            (0xa010, 0x0100),
        ]);
        tracker.record_page_cache_allocation_with_reader(
            GO_PAGE_CACHE_ALLOC_CALL_RIP,
            &frame,
            |address| before.get(&address).copied(),
        );

        frame.gpr[gpr::RAX] = 0x1c60_abe1_0000;
        tracker.record_page_cache_allocation_with_reader(
            GO_PAGE_CACHE_ALLOC_RETURN_RIP,
            &frame,
            |address| (address == 0xa008).then_some(0x1000),
        );

        frame.gpr[gpr::RAX] = 0x8000;
        let creation_event = tracker
            .associate_stackpool_creation_with_reader(
                GO_STACKPOOL_CREATE_RETURN_RIP,
                &frame,
                |address| (address == 0x8018).then_some(0x1c60_abe1_0000),
            )
            .unwrap();
        assert_eq!(creation_event.rip, GO_STACKPOOL_CREATE_RETURN_RIP);
        assert_eq!(creation_event.r14, 0x1c60_abe1_2000);
        assert_eq!(creation_event.rax, 0xa000);
        assert_eq!(creation_event.rbx, 0x1c60_abe0_0000);
        assert_eq!(creation_event.rcx, 4);
        assert_eq!(creation_event.rsp, 1);
        assert_eq!(creation_event.r8, 0x8000);
        assert_eq!(creation_event.r14_stack_lo, 0x1c60_abe1_0000);
        assert_eq!(creation_event.r14_stack_hi, INVALID_MORESTACK_MEMORY);
        assert_eq!(creation_event.rax_stack_lo, 0x1f00);
        assert_eq!(creation_event.rax_stack_hi, 0x0f00);
        assert_eq!(creation_event.rcx_stack_lo, 0x0f00);
        assert_eq!(creation_event.rcx_stack_hi, 0);

        let origin = tracker
            .page_cache_origin_event(0x8000, 0x1c60_abe1_2000)
            .unwrap();
        assert_eq!(origin.rip, GO_PAGE_CACHE_ALLOC_RETURN_RIP);
        assert_eq!(
            origin,
            MorestackEvent {
                rip: GO_PAGE_CACHE_ALLOC_RETURN_RIP,
                ..creation_event
            }
        );
    }

    #[test]
    fn palloc_origin_tracker_associates_page_cache_with_alloc_span_return() {
        let tracker = PallocOriginTracker::new();
        let mut frame = CpuStateFrame::default();
        frame.gpr[gpr::R14] = 0x7000;
        frame.gpr[gpr::RAX] = 0xa000;
        frame.gpr[gpr::RBX] = 1;
        let before = BTreeMap::from([(0xa000, 0x1c60_abe0_0000), (0xa008, 0x02), (0xa010, 0)]);
        tracker.record_page_cache_allocation_with_reader(
            GO_PAGE_CACHE_ALLOC_CALL_RIP,
            &frame,
            |address| before.get(&address).copied(),
        );

        frame.gpr[gpr::RAX] = 0x1c60_abe0_2000;
        tracker.record_page_cache_allocation_with_reader(
            GO_PAGE_CACHE_ALLOC_RETURN_RIP,
            &frame,
            |address| (address == 0xa008).then_some(0),
        );

        frame.gpr[gpr::RAX] = 0x9000;
        tracker.associate_alloc_span_return_with_reader(
            GO_MHEAP_ALLOC_SPAN_RETURN_RIP,
            &frame,
            |address| (address == 0x9018).then_some(0x1c60_abe0_2000),
        );

        let origin = tracker
            .page_cache_origin_event(0x9000, 0x1c60_abe0_2000)
            .unwrap();
        assert_eq!(origin.rip, GO_PAGE_CACHE_ALLOC_RETURN_RIP);
        assert_eq!(origin.r14, 0x1c60_abe0_2000);
        assert_eq!(origin.r8, 0x9000);
        assert_eq!(origin.r14_stack_lo, 0x1c60_abe0_2000);
        assert_eq!(origin.rax_stack_hi, 0x02);
        assert_eq!(origin.rcx_stack_lo, 0x02);
        assert_eq!(origin.rcx_stack_hi, 0);
    }

    #[test]
    fn palloc_origin_tracker_retains_refill_bitmap_on_next_allocation() {
        let tracker = PallocOriginTracker::new();
        let mut frame = CpuStateFrame::default();
        let cache_base = 0x1c60_abe0_0000;
        let page_cache = 0xa000;
        frame.gpr[gpr::R14] = 0x7000;
        frame.gpr[gpr::RSP] = 0x8000;
        frame.gpr[gpr::RAX] = cache_base;
        frame.gpr[gpr::RBX] = 0x2f;
        frame.gpr[gpr::RCX] = 0x20;
        tracker.record_page_cache_refill(GO_PAGE_CACHE_REFILL_RETURN_RIP, &frame);

        frame.gpr[gpr::R14] = 0x7100;
        frame.gpr[gpr::RAX] = page_cache;
        frame.gpr[gpr::RBX] = 1;
        let before = BTreeMap::from([
            (page_cache, cache_base),
            (page_cache + 8, 0x2f),
            (page_cache + 16, 0x20),
        ]);
        tracker.record_page_cache_allocation_with_reader(
            GO_PAGE_CACHE_ALLOC_CALL_RIP,
            &frame,
            |address| before.get(&address).copied(),
        );
        frame.gpr[gpr::RAX] = cache_base;
        tracker.record_page_cache_allocation_with_reader(
            GO_PAGE_CACHE_ALLOC_RETURN_RIP,
            &frame,
            |address| (address == page_cache + 8).then_some(0x2e),
        );
        frame.gpr[gpr::RAX] = 0x9000;
        tracker.associate_alloc_span_return_with_reader(
            GO_MHEAP_ALLOC_SPAN_RETURN_RIP,
            &frame,
            |address| (address == 0x9018).then_some(cache_base),
        );

        let origin = tracker.page_cache_origin_event(0x9000, cache_base).unwrap();
        assert_eq!(origin.rsp, 1);
        assert_eq!(origin.r14_stack_hi, 0x2f);
        assert_eq!(origin.rax_stack_lo, 0x2f);
        assert_eq!(origin.rcx_stack_lo, 1);
        assert_eq!(origin.rcx_stack_hi, 0);
    }

    #[test]
    fn palloc_origin_tracker_reports_allocations_between_alias_origins() {
        let tracker = PallocOriginTracker::new();
        let cache_base = 0x1c60_abe0_0000;
        let page_cache = 0xa000;
        let manual_mspan = 0x8000;
        let heap_mspan = 0x9000;
        let allocation =
            |sequence, cache_before, npages, allocated_base, cache_after| PageCacheAllocation {
                sequence,
                g: 0x7000,
                page_cache,
                cache_base,
                cache_before,
                scav_before: 0,
                npages,
                allocated_base,
                cache_after,
            };
        let manual_allocation = allocation(2, 0x3f, 4, cache_base, 0x30);
        let first_intervening = allocation(3, 0x30, 1, cache_base + 0x8000, 0x20);
        let second_intervening = allocation(4, 0x20, 1, cache_base + 0xa000, 0);
        let heap_allocation = allocation(5, 0x02, 1, cache_base + 0x2000, 0);
        {
            let mut state = tracker.state.lock().unwrap();
            state.page_cache_allocations[0] = second_intervening;
            state.page_cache_allocations[1] = first_intervening;
            state.page_cache_origins[0] = PageCacheOrigin {
                mspan: manual_mspan,
                start: cache_base,
                allocation: manual_allocation,
            };
            state.page_cache_origins[1] = PageCacheOrigin {
                mspan: heap_mspan,
                start: cache_base + 0x2000,
                allocation: heap_allocation,
            };
        }

        let events =
            tracker.intervening_page_cache_events(heap_mspan, manual_mspan, cache_base + 0x2000);
        let first = events[0].unwrap();
        let second = events[1].unwrap();
        assert_eq!(
            (
                first.rip,
                first.rsp,
                first.r14_stack_lo,
                first.rax_stack_lo,
                first.rax_stack_hi,
                first.rcx_stack_lo,
                first.rcx_stack_hi,
            ),
            (
                GO_PAGE_CACHE_ALLOC_CALL_RIP,
                3,
                cache_base + 0x8000,
                0x30,
                0x10,
                0x10,
                0,
            )
        );
        assert_eq!(
            (
                second.rip,
                second.rsp,
                second.r14_stack_lo,
                second.rax_stack_lo,
                second.rax_stack_hi,
                second.rcx_stack_lo,
                second.rcx_stack_hi,
            ),
            (
                GO_PAGE_CACHE_ALLOC_CALL_RIP,
                4,
                cache_base + 0xa000,
                0x20,
                0x20,
                0x20,
                0,
            )
        );
    }

    #[test]
    fn palloc_origin_tracker_retains_first_no_palloc_span_observation() {
        let tracker = PallocOriginTracker::new();
        let mut frame = CpuStateFrame::default();
        frame.gpr[gpr::R14] = 0x7000;
        tracker.record_stackpool_call(GO_STACKCACHE_REFILL_POOL_CALL_RIP, &frame);
        let refill = MorestackEvent {
            rip: GO_STACKCACHE_REFILL_LOOP_STATE_RIP,
            r14: 0x7000,
            r8: 0x8000,
            r14_stack_lo: 0x1c60_abe0_2000,
            ..MorestackEvent::default()
        };
        tracker.associate_refill(refill);

        frame.gpr[gpr::RAX] = 0x9000;
        frame.gpr[gpr::RBX] = 256;
        frame.gpr[gpr::RCX] = 2;
        tracker
            .record_palloc_range_with_reader(GO_PALLOC_DATA_ALLOC_RANGE_RIP, &frame, |_| Some(0x7));
        tracker.record_stackpool_call(GO_STACKCACHE_REFILL_POOL_CALL_RIP, &frame);
        tracker.associate_refill(refill);

        assert_eq!(tracker.origin_event(0x8000, 0x1c60_abe0_2000), None);
        let event = tracker
            .origin_miss_event(0x7000, 0x8000, 0x1c60_abe0_2000, 0x1c60_abe0_2000)
            .unwrap();
        assert_eq!(event.rax, 0);
        assert_eq!(event.rbx, 2);
        assert_eq!(event.rcx, 0);
        assert_eq!(event.rsp, 0);
        assert_eq!(event.rax_stack_lo, 1);
        assert_eq!(event.rax_stack_hi, 1);
        assert_eq!(event.rcx_stack_lo, INVALID_MORESTACK_MEMORY);
        assert_eq!(event.rcx_stack_hi, INVALID_MORESTACK_MEMORY);
    }

    #[test]
    fn palloc_origin_tracker_retains_different_g_association_failure() {
        let tracker = PallocOriginTracker::new();
        let mut frame = CpuStateFrame::default();
        frame.gpr[gpr::R14] = 0x7000;
        tracker.record_stackpool_call(GO_STACKCACHE_REFILL_POOL_CALL_RIP, &frame);
        frame.gpr[gpr::R14] = 0x7100;
        frame.gpr[gpr::RAX] = 0x9000;
        frame.gpr[gpr::RBX] = 256;
        frame.gpr[gpr::RCX] = 2;
        let memory = BTreeMap::from([(0x9020, 0x7)]);
        tracker.record_palloc_range_with_reader(
            GO_PALLOC_DATA_ALLOC_RANGE_RIP,
            &frame,
            |address| memory.get(&address).copied(),
        );
        tracker.associate_refill(MorestackEvent {
            rip: GO_STACKCACHE_REFILL_LOOP_STATE_RIP,
            r14: 0x7000,
            r8: 0x8000,
            r14_stack_lo: 0x1c60_abe0_2000,
            ..MorestackEvent::default()
        });
        assert_eq!(tracker.origin_event(0x8000, 0x1c60_abe0_2000), None);
        let event = tracker
            .origin_miss_event(0x7000, 0x8000, 0x1c60_abe0_2000, 0x1c60_abe0_2000)
            .unwrap();
        assert_eq!(event.rax, 0);
        assert_eq!(event.rbx, 7);
        assert_eq!(event.rcx, 1);
        assert_eq!(event.rsp, 0);
        assert_eq!(event.rax_stack_lo, 1);
        assert_eq!(event.rax_stack_hi, 1);
        assert_eq!(event.rcx_stack_lo, 1);
        assert_eq!(event.rcx_stack_hi, 256);
    }

    #[test]
    fn stackcache_link_watch_reports_fast_allocator_alias_before_mutation() {
        let watch = StackcacheLinkWatch::new();
        watch.arm_from_refill(MorestackEvent {
            rip: GO_STACKCACHE_REFILL_LOOP_STATE_RIP,
            rax: 0x4000,
            rax_stack_lo: 0,
            rcx_stack_lo: 0x4100,
            ..MorestackEvent::default()
        });
        let mut frame = CpuStateFrame::default();
        frame.gpr[gpr::R14] = 0x1000;
        frame.gpr[gpr::RAX] = 0x10;
        frame.gpr[gpr::RBX] = 0x2000;
        frame.gpr[gpr::RSP] = 0x3000;
        frame.gpr[gpr::RSI] = 0x5000;
        frame.gpr[gpr::R10] = 0x6000;
        frame.gpr[gpr::R13] = 0x4100;
        let memory = BTreeMap::from([
            (0x6018, 0x4100),
            (0x6030, 0x0020_0011),
            (0x6038, 0x55aa),
            (0x6060, 0x66bb),
            (0x6068, 0x10),
        ]);
        assert_eq!(
            watch.allocation_alias_event_with_reader(
                GO_MALLOCGC_SMALL_SCAN_FAST_RESULT_RIP - 1,
                &frame,
                |address| memory.get(&address).copied()
            ),
            None
        );
        let event = watch
            .allocation_alias_event_with_reader(
                GO_MALLOCGC_SMALL_SCAN_FAST_RESULT_RIP,
                &frame,
                |address| memory.get(&address).copied(),
            )
            .unwrap();
        assert_eq!(event.rip, GO_MALLOCGC_SMALL_SCAN_FAST_RESULT_RIP);
        assert_eq!(event.r14, 0x1000);
        assert_eq!(event.rax, 0x4100);
        assert_eq!(event.rbx, 0x6000);
        assert_eq!(event.rcx, 0x10);
        assert_eq!(event.rsp, 0x3000);
        assert_eq!(event.r8, 0x2000);
        assert_eq!(event.r14_stack_lo, 0x5000);
        assert_eq!(event.r14_stack_hi, 0x4100);
        assert_eq!(event.rax_stack_lo, 0x0020_0011);
        assert_eq!(event.rax_stack_hi, 0x55aa);
        assert_eq!(event.rcx_stack_lo, 0x66bb);
        assert_eq!(event.rcx_stack_hi, 0x10);
        assert_eq!(watch.address.load(Ordering::SeqCst), 0x4100);
    }

    #[test]
    fn stackcache_link_watch_reports_slow_allocator_alias_before_mutation() {
        let watch = StackcacheLinkWatch::new();
        watch.arm_from_refill(MorestackEvent {
            rip: GO_STACKCACHE_REFILL_LOOP_STATE_RIP,
            rax: 0x4000,
            rax_stack_lo: 0,
            rcx_stack_lo: 0x4100,
            ..MorestackEvent::default()
        });
        let mut frame = CpuStateFrame::default();
        frame.gpr[gpr::R14] = 0x1000;
        frame.gpr[gpr::RAX] = 0x4100;
        frame.gpr[gpr::RBX] = 0x6000;
        frame.gpr[gpr::RSP] = 0x3000;
        let memory = BTreeMap::from([
            (0x3030, 0x5000),
            (0x3060, 0x10),
            (0x3068, 0x2000),
            (0x6018, 0x4100),
            (0x6030, 0x0020_0011),
            (0x6038, 0x55aa),
            (0x6060, 0x66bb),
            (0x6068, 0x10),
        ]);
        let event = watch
            .allocation_alias_event_with_reader(
                GO_MALLOCGC_SMALL_SCAN_SLOW_RESULT_RIP,
                &frame,
                |address| memory.get(&address).copied(),
            )
            .unwrap();
        assert_eq!(event.rip, GO_MALLOCGC_SMALL_SCAN_SLOW_RESULT_RIP);
        assert_eq!(event.r14, 0x1000);
        assert_eq!(event.rax, 0x4100);
        assert_eq!(event.rbx, 0x6000);
        assert_eq!(event.rcx, 0x10);
        assert_eq!(event.rsp, 0x3000);
        assert_eq!(event.r8, 0x2000);
        assert_eq!(event.r14_stack_lo, 0x5000);
        assert_eq!(event.r14_stack_hi, 0x4100);
        assert_eq!(event.rax_stack_lo, 0x0020_0011);
        assert_eq!(event.rax_stack_hi, 0x55aa);
        assert_eq!(event.rcx_stack_lo, 0x66bb);
        assert_eq!(event.rcx_stack_hi, 0x10);
        assert_eq!(watch.address.load(Ordering::SeqCst), 0x4100);
    }

    #[test]
    fn morestack_trace_retains_recent_events_and_reports_once() {
        assert_eq!(std::mem::size_of::<MorestackTrace>(), 912);
        let trace = MorestackTrace::new();
        for rip in 0_u64..10 {
            trace.record(MorestackEvent {
                rip,
                ..MorestackEvent::default()
            });
        }
        let (events, count) = trace.recent();
        assert_eq!(count, RECENT_MORESTACK_EVENT_COUNT);
        assert_eq!(events.map(|event| event.rip), [2, 3, 4, 5, 6, 7, 8, 9]);
        assert_eq!(trace.take_recent(), Some((events, count)));
        assert_eq!(trace.take_recent(), None);
    }

    #[test]
    fn jit_pins_protect_only_live_mappings_across_threads_and_aliases() {
        use prisma_runtime::jit_memory::ExecBuffer;
        let executor = PrismaExecutor::default();
        let budget = 2 * ExecBuffer::alloc(1).unwrap().capacity();
        let publish = |rip, byte| {
            executor.publish_with_limit(rip, vec![byte], ExecBuffer::alloc(1).unwrap(), budget)
        };
        let first = publish(1, 1).unwrap();
        let alias = executor.lookup(99, &[1]).unwrap();
        assert_eq!(first.ptr, alias.ptr);
        drop(first);
        publish(2, 2).unwrap();
        std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    let third = publish(3, 3).unwrap();
                    assert!(executor.cached_entry(2, &[2]).is_none());
                    assert!(publish(4, 4).is_err());
                    assert!(publish(1, 9).is_err());
                    let mut attempts = 0;
                    assert!(executor
                        .allocate_with_retry(1, |_| {
                            attempts += 1;
                            Err(std::io::Error::from_raw_os_error(8))
                        })
                        .is_err());
                    assert_eq!(attempts, 1);
                    drop(third);
                })
                .join()
                .unwrap();
        });
        assert_eq!(executor.cached_entry(1, &[1]), Some(alias.ptr));
        drop(alias);
        publish(4, 4).unwrap();
        assert!(executor.cached_entry(1, &[1]).is_none());
        assert_eq!(executor.cache.lock().unwrap().active.len(), 0);
    }

    #[test]
    fn jit_allocation_retries_once_only_after_releasing_idle_mappings() {
        use prisma_runtime::jit_memory::ExecBuffer;
        use std::io::{Error, ErrorKind};

        let executor = PrismaExecutor::default();
        let fail = || Error::from_raw_os_error(8);
        for rip in 0..4_u8 {
            executor
                .publish_entry(u64::from(rip), vec![rip], ExecBuffer::alloc(1).unwrap())
                .unwrap();
        }
        let page = executor.cache.lock().unwrap().buffers[0].2.capacity();
        let mut calls = 0;
        let buffer = executor
            .allocate_with_retry(page + 1, |size| {
                calls += 1;
                if calls == 1 {
                    return Err(fail());
                }
                assert_eq!(executor.cache.lock().unwrap().bytes, 2 * page);
                ExecBuffer::alloc(size)
            })
            .unwrap();
        assert_eq!(calls, 2);
        assert_eq!(buffer.capacity(), 2 * page);
        drop(buffer);
        assert!(executor
            .allocate_with_retry(1, |_| Err(ErrorKind::InvalidInput.into()))
            .is_err());
        assert_eq!(executor.cache.lock().unwrap().bytes, 2 * page);
        calls = 0;
        let error = executor
            .allocate_with_retry(1, |_| {
                calls += 1;
                Err(fail())
            })
            .unwrap_err();
        assert_eq!(calls, 2);
        assert_eq!(executor.cache.lock().unwrap().bytes, page);
        assert_eq!(
            DispatchError::Execution {
                rip: 0,
                source: error
            }
            .diagnostic_marker(),
            b"prisma-error: execution-alloc-os\n"
        );
    }

    #[test]
    fn jit_eviction_reclaims_space_and_repairs_moved_slots() {
        use prisma_runtime::jit_memory::ExecBuffer;
        let executor = PrismaExecutor::default();
        let page = ExecBuffer::alloc(1).unwrap().capacity();
        let budget = 3 * page;
        let publish = |rip, byte, size| {
            executor.publish_with_limit(rip, vec![byte], ExecBuffer::alloc(size).unwrap(), budget)
        };
        for value in 1_u8..=3 {
            publish(u64::from(value), value, 1).unwrap();
        }
        assert!(publish(4, 4, budget + 1).is_err());
        assert!(executor.cached_entry(1, &[1]).is_some());
        publish(4, 4, 1).unwrap();
        assert!(executor.cached_entry(1, &[1]).is_none());
        assert!(executor.cached_entry(99, &[1]).is_none());
        assert!(executor.cached_entry(99, &[3]).is_some());
        publish(3, 9, page + 1).unwrap();
        assert!(executor.cached_entry(2, &[2]).is_none());
        assert!(executor.cached_entry(99, &[3]).is_none());
        assert!(executor.cached_entry(99, &[9]).is_some());
        assert!(executor.cached_entry(4, &[4]).is_some());
        for n in 5_u8..=100 {
            publish(u64::from(n), n, 1).unwrap();
            let cache = executor.cache.lock().unwrap();
            assert!(cache.bytes <= budget);
            assert_eq!(cache.slots.len(), cache.order.len());
            assert_eq!(cache.bodies.len(), cache.buffers.len());
            assert_eq!(
                cache.bytes,
                cache.buffers.iter().map(|x| x.2.capacity()).sum()
            );
            for (slot, (rip, body, _)) in cache.buffers.iter().enumerate() {
                assert_eq!(cache.slots[rip], slot);
                assert_eq!(cache.bodies[&JitCache::body_key(body)], slot);
            }
        }
    }

    #[test]
    fn jit_cache_rejects_capacity_overflow_and_budget_exhaustion() {
        let cache = JitCache::default();
        assert!(cache.checked_total(MAX_JIT_CACHE_BYTES + 1).is_err());

        let overflowed = JitCache {
            bytes: usize::MAX,
            ..JitCache::default()
        };
        assert!(overflowed.checked_total(1).is_err());
    }

    struct StackMemory {
        address: u64,
        bytes: Vec<u8>,
    }

    impl GuestMemory for StackMemory {
        fn read_code(&self, _rip: u64, _max_len: usize) -> Result<Vec<u8>, String> {
            Err("code read is not part of this fixture".to_owned())
        }

        fn read_data(&self, address: u64, length: usize) -> Result<Vec<u8>, String> {
            if address != self.address || length != self.bytes.len() {
                return Err("unexpected stack range".to_owned());
            }
            Ok(self.bytes.clone())
        }
    }

    #[test]
    fn generated_wine_11_14_syscall_table_is_dense_and_exact() {
        assert_eq!(WINE_SYSCALLS.len(), 264);
        assert_eq!(
            wine_syscall_entry(0x0f),
            Some(&WineSyscallEntry {
                name: b"NtClose\0",
                argument_bytes: 8,
            })
        );
        assert_eq!(
            wine_syscall_entry(0x55),
            Some(&WineSyscallEntry {
                name: b"NtCreateFile\0",
                argument_bytes: 88,
            })
        );
        assert!(wine_syscall_entry(264).is_none());
        assert!(wine_syscall_entry(u64::MAX).is_none());
        assert_eq!(
            WINE_SYSCALLS.iter().map(|entry| entry.argument_bytes).max(),
            Some(128)
        );
    }

    #[test]
    fn win64_syscall_arguments_use_r10_registers_then_rsp_shadow_space() {
        let mut frame = CpuStateFrame::default();
        frame.gpr[gpr::R10] = 10;
        frame.gpr[gpr::RDX] = 20;
        frame.gpr[gpr::R8] = 30;
        frame.gpr[gpr::R9] = 40;
        frame.gpr[gpr::RSP] = 0x2000;
        let stack_values = [50_u64, 60, 70];
        let bytes = stack_values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect::<Vec<_>>();
        let memory = StackMemory {
            address: 0x2028,
            bytes,
        };

        let arguments = marshal_win64_syscall_arguments(&memory, &frame, 7 * 8).unwrap();
        assert_eq!(arguments, [10, 20, 30, 40, 50, 60, 70]);
        assert!(marshal_win64_syscall_arguments(&memory, &frame, 17 * 8).is_err());
    }

    #[test]
    fn context_prefix_matches_wine_11_14_offsets() {
        assert_eq!(offset_of!(Arm64EcContext, context_flags), 0x30);
        assert_eq!(offset_of!(Arm64EcContext, e_flags), 0x44);
        assert_eq!(offset_of!(Arm64EcContext, x8_rax), 0x78);
        assert_eq!(offset_of!(Arm64EcContext, sp_rsp), 0x98);
        assert_eq!(offset_of!(Arm64EcContext, pc_rip), 0xf8);
        assert_eq!(offset_of!(Arm64EcContext, tail), 0x100);
        assert_eq!(offset_of!(Arm64EcContextTail, arm64_lr), 0x20);
        assert_eq!(offset_of!(Arm64EcContextTail, arm64_x9), 0x50);
        assert_eq!(offset_of!(Arm64EcContextTail, xmm), 0xa0);
        assert_eq!(offset_of!(Arm64EcContextTail, vector_register), 0x200);
        assert_eq!(
            offset_of!(Arm64EcContextTail, last_exception_from_rip),
            0x3c8
        );
        assert_eq!(size_of::<Arm64EcContext>(), 0x4d0);
        assert_eq!(offset_of!(ChpeV2CpuAreaInfo, context_amd64), 0x18);
        assert_eq!(size_of::<ChpeV2CpuAreaInfo>(), 0x58);
    }

    #[test]
    fn active_jit_frame_restores_the_wine_exception_context() {
        let mut frame = CpuStateFrame::default();
        frame.gpr[gpr::RAX] = 0x1_0000_1234;
        frame.gpr[gpr::R8] = 0x2_0000_5678;
        frame.gpr[gpr::RSP] = 0x3_0000_0000;
        frame.rflags = 0x246;
        frame.next_pc = 0x1_4000_2010;
        let mut context = Arm64EcContext::default();

        {
            let _guard = ActiveJitFrameGuard::enter(&mut frame, 0x1_4000_2000);
            // SAFETY: both test-owned objects remain live for the callback.
            assert!(unsafe { reset_active_exception_context(&raw mut context) });
            // Recovery consumes the publication because Wine can abandon the
            // Rust JIT stack after returning from this callback.
            assert!(!unsafe { reset_active_exception_context(&raw mut context) });
        }

        assert_eq!(context.x8_rax, frame.gpr[gpr::RAX]);
        assert_eq!(context.x2_r8, frame.gpr[gpr::R8]);
        assert_eq!(context.sp_rsp, frame.gpr[gpr::RSP]);
        assert_eq!(context.e_flags, u32::try_from(frame.rflags).unwrap());
        assert_eq!(context.pc_rip, frame.next_pc);
        // SAFETY: no guard is active after leaving the scope.
        assert!(!unsafe { reset_active_exception_context(&raw mut context) });
    }

    #[test]
    fn active_jit_frame_falls_back_to_the_block_start_before_first_marker() {
        let mut frame = CpuStateFrame::default();
        let mut context = Arm64EcContext::default();
        let block_start = 0x1_4000_3000;

        {
            let _guard = ActiveJitFrameGuard::enter(&mut frame, block_start);
            // SAFETY: both test-owned objects remain live for the callback.
            assert!(unsafe { reset_active_exception_context(&raw mut context) });
        }

        assert_eq!(context.pc_rip, block_start);
    }

    #[test]
    fn process_fetch_retries_only_the_accessible_page_tail() {
        let mut storage = [0xcc; 15];
        let ptr = storage.as_ptr();
        let mut lengths = Vec::new();
        let code = fetch_process_code(0x1ffb, &mut storage, |addr, out| {
            assert_eq!(addr, 0x1ffb);
            lengths.push(out.len());
            if out.len() > 5 {
                return Err(());
            }
            out.copy_from_slice(&[0xb8, 42, 0, 0, 0]);
            Ok(5)
        })
        .unwrap();
        assert_eq!(lengths, [15, 5]);
        assert_eq!(code.as_ptr(), ptr);
        assert_eq!(code, &[0xb8, 42, 0, 0, 0]);
        let block =
            translate_dispatch_block(&mut Translator::for_dispatch(), 0x1ffb, code, 1).unwrap();
        assert_eq!(block.guest_bytes, 5);
    }

    #[test]
    fn process_fetch_preserves_cross_page_reads_and_reports_rejected_ranges() {
        let mut storage = [0xcc; 15];
        let code = fetch_process_code(0x1fff, &mut storage, |_, out| {
            assert_eq!(out.len(), 15);
            out[..2].copy_from_slice(&[0x31, 0xc0]);
            Ok(2)
        })
        .unwrap();
        assert_eq!(code, &[0x31, 0xc0]);
        let mut attempts = 0;
        assert!(fetch_process_code(0x2000, &mut storage, |_, _| {
            attempts += 1;
            Err(())
        })
        .is_err());
        assert_eq!(attempts, 1);
        assert!(fetch_process_code(0x2fff, &mut storage, |_, _| Err(())).is_err());
        assert!(fetch_process_code(0x2000, &mut storage, |_, _| Ok(16)).is_err());
    }

    #[test]
    fn default_wine_dispatch_keeps_exact_guest_instruction_boundaries() {
        assert_eq!(DispatchLimits::default().max_fetch_bytes, 15);
        assert_eq!(DispatchLimits::default().max_blocks, 1_000_000);
        assert_eq!(DispatchLimits::default().max_instructions_per_block, 1);
    }

    #[test]
    fn wine_int_2e_uses_syscall_exit_and_stops_before_ret() {
        let mut translator = Translator::for_dispatch();
        let rip = 0x1000;
        let syscall = translate_dispatch_block(&mut translator, rip, &[0x0f, 0x05], 1).unwrap();
        for limit in [1, 4] {
            let fallback =
                translate_dispatch_block(&mut translator, rip, &[0xcd, 0x2e, 0xc3], limit).unwrap();
            assert_eq!(fallback.code, syscall.code);
            assert_eq!(fallback.guest_bytes, 2);
            assert_eq!(fallback.instruction_count, 1);
            assert!(fallback.ended_at_terminator);
        }
        let trap = translate_dispatch_block(&mut translator, rip, &[0xcd, 0x80], 1).unwrap();
        assert_ne!(trap.code, syscall.code);
        assert!(translate_dispatch_block(&mut translator, rip, &[0xcd], 1).is_err());
    }

    #[test]
    fn exact_boundary_dispatch_skips_unused_cfg_successors() {
        let rip = 0x1_4000_1000;
        let bytes = [0x48, 0x89, 0xd8];
        let mut dispatch_translator = Translator::new();
        let mut baseline_translator = Translator::new();

        let actual = translate_dispatch_block(&mut dispatch_translator, rip, &bytes, 1).unwrap();
        let expected = baseline_translator.translate_block(rip, &bytes, 1).unwrap();

        assert_eq!(actual.code, expected.code);
        assert_eq!(actual.instruction_count, expected.instruction_count);
        assert_eq!(actual.guest_bytes, expected.guest_bytes);
        assert_eq!(actual.ended_at_terminator, expected.ended_at_terminator);
        assert_eq!(actual.successors, [] as [u64; 0]);
    }

    #[test]
    fn dispatch_source_match_requires_the_exact_cached_prefix() {
        assert!(dispatch_source_matches(
            &[0x48, 0x89, 0xd8],
            &[0x48, 0x89, 0xd8, 0x90]
        ));
        assert!(!dispatch_source_matches(&[0x48, 0x89, 0xd8], &[0x48, 0x89]));
        assert!(!dispatch_source_matches(
            &[0x48, 0x89, 0xd8],
            &[0x48, 0x89, 0xd9]
        ));
    }

    #[test]
    fn thread_runtime_owns_single_instruction_cache_without_translator_duplicates() {
        let runtime = ThreadRuntime::new();
        let rip = 0x1_4000_2000;
        let bytes = [0xb8, 0x2a, 0, 0, 0];
        let mut first_translator = Translator::new();
        let first = runtime
            .translate_block_cached(&mut first_translator, rip, &bytes, 1)
            .unwrap();
        assert_eq!(first_translator.stats().total(), 0);

        let mut second_translator = Translator::new();
        let second = runtime
            .translate_block_cached(&mut second_translator, rip, &bytes, 1)
            .unwrap();
        assert_eq!(second, first);
        assert_eq!(second_translator.stats().total(), 0);

        runtime.clear_cache();
        let third = runtime
            .translate_block_cached(&mut second_translator, rip, &bytes, 1)
            .unwrap();
        assert_eq!(third, first);
        assert_eq!(second_translator.stats().total(), 0);
    }

    #[test]
    fn non_persistent_policy_retranslates_without_retaining_dispatch_entries() {
        let runtime = ThreadRuntime::new();
        let rip = 0x1_4000_2500;
        let bytes = [0xb8, 0x2a, 0, 0, 0];
        let mut first_translator = Translator::new();
        let first = runtime
            .translate_block_with_cache_policy(&mut first_translator, rip, &bytes, 1, false)
            .unwrap();
        assert_eq!(first_translator.stats().total(), 0);
        assert_eq!(first_translator.cached_count(), 0);
        assert_eq!(first_translator.cached_count(), 0);

        let mut second_translator = Translator::new();
        let second = runtime
            .translate_block_with_cache_policy(&mut second_translator, rip, &bytes, 1, false)
            .unwrap();
        assert_eq!(second, first);
        assert_eq!(second_translator.stats().total(), 0);
        assert_eq!(second_translator.cached_count(), 0);
        assert_eq!(second_translator.cached_count(), 0);
        for offset in 1..=32 {
            runtime
                .translate_block_with_cache_policy(
                    &mut second_translator,
                    rip + offset * 0x10,
                    &bytes,
                    1,
                    false,
                )
                .unwrap();
            assert_eq!(second_translator.cached_count(), 0);
        }
        let cache = runtime
            .translation_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        assert_eq!(cache.entries.keys().next(), None);
        drop(cache);
    }

    #[test]
    fn dispatch_cache_replaces_stale_guest_bytes_at_the_same_rip() {
        let runtime = ThreadRuntime::new();
        let rip = 0x1_4000_3000;
        let mut translator = Translator::new();
        let first = runtime
            .translate_block_cached(&mut translator, rip, &[0xb8, 0x2a, 0, 0, 0], 1)
            .unwrap();
        let replacement = runtime
            .translate_block_cached(&mut translator, rip, &[0xb8, 0x2b, 0, 0, 0], 1)
            .unwrap();

        assert_ne!(replacement.code, first.code);
        let cache = runtime
            .translation_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        assert_eq!(cache.entries.len(), 1);
        assert_eq!(
            cache.entries.get(&rip).unwrap().source,
            [0xb8, 0x2b, 0, 0, 0]
        );
        drop(cache);
    }

    #[test]
    fn repeated_rewrites_keep_only_live_eviction_records() {
        let mut cache = DispatchTranslationCache::default();
        let mut translator = Translator::for_dispatch();
        let source = [0x48, 0x89, 0xd8];
        let block = translate_dispatch_block(&mut translator, 0x1000, &source, 1).unwrap();
        for _ in 0..1000 {
            cache.insert(0x1000, &source, &block);
        }
        assert_eq!(cache.insertion_order.len(), 1);
        assert_eq!(cache.bytes, source.len() + block.code.len());
        cache.insert(0x2000, &source, &block);
        cache.insert(0x1000, &source, &block);
        cache.bytes = MAX_DISPATCH_CACHE_BYTES + 1;
        cache.evict_to_limits();
        assert!(cache.get(0x2000, &source).is_none());
        assert!(cache.get(0x1000, &source).is_some());
        cache.clear();
        assert!(cache.insertion_order.is_empty());
        assert_eq!(cache.bytes, 0);
    }

    #[test]
    fn single_register_move_keeps_sequential_control_flow() {
        let mut translator = Translator::new();
        let block = translate_dispatch_block(
            &mut translator,
            0x1_4008_99e3,
            &[0x48, 0x89, 0xf3, 0x48, 0x83, 0xec, 0x28],
            1,
        )
        .expect("register move must translate");
        assert_eq!(block.instruction_count, 1);
        assert_eq!(block.guest_bytes, 3);
        assert!(!block.ended_at_terminator);
    }

    #[test]
    fn arm64ec_stack_argument_area_starts_after_the_x64_return_address() {
        assert_eq!(arm64ec_stack_argument_base(0x1000).unwrap(), 0x1008);
        assert!(matches!(
            arm64ec_stack_argument_base(u64::MAX),
            Err(DispatchError::MemoryRead { rip: u64::MAX, .. })
        ));
    }

    #[test]
    fn loaded_module_return_updates_only_result_stack_and_control_flow() {
        let mut frame = CpuStateFrame::default();
        frame.gpr[gpr::RCX] = 0x1111;
        frame.gpr[gpr::RDX] = 0x2222;
        frame.gpr[gpr::RSP] = 0x3000;
        frame.rflags = 0x246;

        let next = complete_loaded_module_return(&mut frame, 0x3000, 0x4000, 0x5000)
            .expect("valid x64 stack must accept the native return");

        assert_eq!(next, 0x4000);
        assert_eq!(frame.gpr[gpr::RAX], 0x5000);
        assert_eq!(frame.gpr[gpr::RSP], 0x3008);
        assert_eq!(frame.gpr[gpr::RCX], 0x1111);
        assert_eq!(frame.gpr[gpr::RDX], 0x2222);
        assert_eq!(frame.rflags, 0x246);
    }

    #[test]
    fn loaded_module_reuse_accepts_only_normal_image_search_modes() {
        assert!(loaded_module_reuse_flags(0));
        assert!(loaded_module_reuse_flags(0x800));
        assert!(!loaded_module_reuse_flags(0x2));
        assert!(!loaded_module_reuse_flags(0x20));
        assert!(!loaded_module_reuse_flags(0x8000_0000));
    }

    #[test]
    fn dispatch_translation_falls_back_under_vector_pressure() {
        let bytes = [
            0x66, 0x0f, 0x7f, 0x44, 0x24, 0x20, // movdqa [rsp+20h], xmm0
            0x66, 0x0f, 0x7f, 0x4c, 0x24, 0x30, // movdqa [rsp+30h], xmm1
            0x66, 0x0f, 0x7f, 0x54, 0x24, 0x40, // movdqa [rsp+40h], xmm2
            0x66, 0x0f, 0x7f, 0x5c, 0x24, 0x50, // movdqa [rsp+50h], xmm3
        ];
        let mut translator = Translator::new();
        let block = translate_dispatch_block(&mut translator, 0x1_4000_168a, &bytes, 64)
            .expect("isolated instruction lowering should handle all four stores");
        assert_eq!(block.instruction_count, 4);
        assert_eq!(block.guest_bytes, bytes.len());
        assert!(!block.ended_at_terminator);
        assert_ne!(block.code, [] as [u8; 0]);
    }

    #[test]
    fn translates_go_runtime_write_compare_branch_block() {
        let bytes = [
            0x48, 0x89, 0x9a, 0x30, 0x05, 0x00, 0x00, 0x83, 0xba, 0xe0, 0x00, 0x00, 0x00, 0x00,
            0x74, 0x3a,
        ];
        let mut translator = Translator::new();
        let block = translate_dispatch_block(&mut translator, 0x1_4004_c009, &bytes, 64)
            .expect("Go runtime block must translate without host exceptions");
        assert_eq!(block.instruction_count, 3);
        assert_eq!(block.guest_bytes, bytes.len());
        assert!(block.ended_at_terminator);
    }

    #[test]
    fn translates_go_systemstack_argument_setup() {
        let bytes = [
            0x31, 0xc0, 0x48, 0x89, 0x54, 0x24, 0x20, 0x88, 0x44, 0x24, 0x1f, 0x48, 0x8b, 0x05,
            0x9b, 0x97, 0xd6, 0x00, 0x48, 0x89, 0x04, 0x24, 0x48, 0x8d, 0x82, 0x20, 0x05, 0x00,
            0x00, 0x48, 0x89, 0x44, 0x24, 0x08, 0xe8, 0xa6, 0xf4, 0x03, 0x00,
        ];
        let mut translator = Translator::new();
        let optimized = translator
            .optimize_fused_block(0x1_4004_c053, &bytes, 64)
            .expect("Go systemstack setup must optimize");
        assert_eq!(optimized.instruction_count, 8);
    }

    #[test]
    fn translates_go_morestack_guard_branch() {
        let bytes = [0x49, 0x3b, 0x66, 0x10, 0x0f, 0x86, 0x25, 0x01, 0x00, 0x00];
        let mut translator = Translator::new();
        let optimized = translator
            .optimize_fused_block(0x1_4004_c960, &bytes, 64)
            .expect("Go stack guard must optimize");
        assert_eq!(optimized.instruction_count, 2);
    }

    #[test]
    fn context_round_trip_preserves_integer_registers_and_rip() {
        let mut context = Arm64EcContext {
            x8_rax: 1,
            x0_rcx: 2,
            x22_r15: 15,
            e_flags: 0x203,
            pc_rip: 0x1234,
            ..Arm64EcContext::default()
        };
        context.tail.xmm = [XmmRegister {
            low: 0x1122_3344_5566_7788,
            high: 0x99aa_bbcc_ddee_ff00,
        }; XMM_REGISTER_COUNT];
        let mut frame = context.load_frame();
        frame.gpr[gpr::RAX] = 99;
        assert!(frame.set_xmm(7, [0x5a; 16]));
        context.store_frame(&frame, 0x5678);
        assert_eq!(context.x8_rax, 99);
        assert_eq!(context.x0_rcx, 2);
        assert_eq!(context.x22_r15, 15);
        assert_eq!(context.e_flags, 0x203);
        assert_eq!(context.pc_rip, 0x5678);
        assert_eq!(context.tail.xmm[0].low, 0x1122_3344_5566_7788);
        assert_eq!(context.tail.xmm[7], XmmRegister::from_bytes([0x5a; 16]));
    }

    #[test]
    fn cpu_area_requires_active_simulation_and_returns_exact_context() {
        let mut context = Arm64EcContext {
            pc_rip: 0x1234,
            ..Arm64EcContext::default()
        };
        let mut area = ChpeV2CpuAreaInfo {
            in_simulation: 0,
            in_syscall_callback: 0,
            padding: [0; 6],
            emulator_stack_base: 0,
            emulator_stack_limit: 0,
            context_amd64: &raw mut context,
            suspend_doorbell: std::ptr::null_mut(),
            loading_module_modflag: 0,
            emulator_data: [std::ptr::null_mut(); 4],
            emulator_data_inline: 0,
        };
        // SAFETY: `area` and `context` are live and uniquely owned here.
        assert!(unsafe { context_from_cpu_area(&raw mut area) }.is_err());
        area.in_simulation = 1;
        // SAFETY: active area and its unique context remain live for the borrow.
        let bound = unsafe { context_from_cpu_area(&raw mut area) }.unwrap();
        bound.pc_rip = 0x5678;
        assert_eq!(context.pc_rip, 0x5678);
    }

    #[test]
    fn provider_owned_mapping_guard_is_per_area_nested_and_restoring() {
        let mut first = ChpeV2CpuAreaInfo {
            in_simulation: 1,
            in_syscall_callback: 0,
            padding: [0; 6],
            emulator_stack_base: 0,
            emulator_stack_limit: 0,
            context_amd64: std::ptr::null_mut(),
            suspend_doorbell: std::ptr::null_mut(),
            loading_module_modflag: 0,
            emulator_data: [std::ptr::null_mut(); 4],
            emulator_data_inline: 0,
        };
        let mut second = ChpeV2CpuAreaInfo {
            in_simulation: 1,
            in_syscall_callback: 0,
            padding: [0; 6],
            emulator_stack_base: 0,
            emulator_stack_limit: 0,
            context_amd64: std::ptr::null_mut(),
            suspend_doorbell: std::ptr::null_mut(),
            loading_module_modflag: 0,
            emulator_data: [std::ptr::null_mut(); 4],
            emulator_data_inline: 0,
        };
        let original = 0x1234usize as *mut std::ffi::c_void;
        first.emulator_data[PROVIDER_OWNED_MAPPING_SLOT] = original;

        assert!(!provider_owned_mapping_active_in_area(&first));
        assert!(!provider_owned_mapping_active_in_area(&second));
        let outer = ProviderOwnedMappingGuard::enter_for_area(&mut first);
        assert!(provider_owned_mapping_active_in_area(&first));
        assert!(!provider_owned_mapping_active_in_area(&second));

        let nested = ProviderOwnedMappingGuard::enter_for_area(&mut first);
        assert!(provider_owned_mapping_active_in_area(&first));
        drop(nested);
        assert!(provider_owned_mapping_active_in_area(&first));

        let other_thread = ProviderOwnedMappingGuard::enter_for_area(&mut second);
        assert!(provider_owned_mapping_active_in_area(&first));
        assert!(provider_owned_mapping_active_in_area(&second));
        drop(other_thread);
        assert!(!provider_owned_mapping_active_in_area(&second));

        drop(outer);
        assert!(!provider_owned_mapping_active_in_area(&first));
        assert_eq!(first.emulator_data[PROVIDER_OWNED_MAPPING_SLOT], original);
    }
}
