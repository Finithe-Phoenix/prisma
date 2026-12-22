//! Guest-side Linux/amd64 check for MAP_SHARED, COW and wait4 without a libc.
#![no_std]
#![no_main]
#![deny(unsafe_op_in_unsafe_fn)]

use core::arch::{asm, global_asm};
use core::sync::atomic::{AtomicU32, Ordering};

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
compile_error!("Build this guest probe for x86_64 Linux");

// Linux supplies a 16-byte aligned initial stack. CALL enters the Rust ABI.
global_asm!(".global _start", "_start:", "call probe", "ud2");

fn exit(code: i32) -> ! {
    // SAFETY: SYS_exit terminates this single-threaded process without pointers.
    unsafe { asm!("syscall", "ud2", in("rax") 60usize, in("rdi") code as usize, options(noreturn)) }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    exit(99)
}

struct Page(*mut AtomicU32);

impl Page {
    fn new(shared: bool) -> Option<Self> {
        let addr: isize;
        let flags = if shared { 0x21usize } else { 0x22usize };
        // SAFETY: anonymous RW mapping, no fixed address, file or offset.
        unsafe {
            asm!("syscall", inlateout("rax") 9usize => addr, in("rdi") 0usize,
                in("rsi") 4096usize, in("rdx") 3usize, in("r10") flags,
                in("r8") usize::MAX, in("r9") 0usize, lateout("rcx") _, lateout("r11") _);
        }
        if addr < 0 {
            return None;
        }
        // A successful mapping at zero must still be released, never dereferenced.
        let mapping = Self(addr as *mut AtomicU32);
        (!mapping.0.is_null()).then_some(mapping)
    }

    fn word(&self) -> &AtomicU32 {
        // SAFETY: the kernel zeroed this aligned page. Both processes use
        // atomic accesses only, and each mapping lives for its own borrow.
        unsafe { &*self.0 }
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        let rc: isize;
        // SAFETY: this process owns the full mapping and no live borrows remain.
        unsafe {
            asm!("syscall", inlateout("rax") 11usize => rc, in("rdi") self.0,
                in("rsi") 4096usize, lateout("rcx") _, lateout("r11") _);
        }
        if rc != 0 {
            exit(98);
        }
    }
}

fn check() -> i32 {
    let Some(shared) = Page::new(true) else {
        return 10;
    };
    let Some(private) = Page::new(false) else {
        return 11;
    };
    shared.word().store(7, Ordering::Release);
    private.word().store(13, Ordering::Release);

    let pid: isize;
    // SAFETY: single thread, no allocator, runtime locks or other resources.
    unsafe {
        asm!("syscall", inlateout("rax") 57usize => pid, lateout("rcx") _, lateout("r11") _);
    }
    if pid < 0 {
        return 12;
    }
    if pid == 0 {
        if shared.word().load(Ordering::Acquire) != 7
            || private.word().load(Ordering::Acquire) != 13
        {
            return 22;
        }
        private.word().store(37, Ordering::Release);
        shared.word().store(41, Ordering::Release);
        return 23;
    }

    let mut status = 0i32;
    loop {
        let result: isize;
        // SAFETY: wait4 selects only our child, with writable status and no rusage.
        unsafe {
            asm!("syscall", inlateout("rax") 61usize => result, in("rdi") pid,
                in("rsi") &mut status, in("rdx") 0usize, in("r10") 0usize,
                lateout("rcx") _, lateout("r11") _);
        }
        if result == -4 {
            continue;
        }
        if result != pid {
            return 14;
        }
        break;
    }
    if status != 23 << 8 {
        return 15;
    }
    if shared.word().load(Ordering::Acquire) != 41 {
        return 16;
    }
    if private.word().load(Ordering::Acquire) != 13 {
        return 17;
    }
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn probe() -> ! {
    exit(check())
}
