//! Exercise the pinned Parrot EFI chain on the Prisma guest CPU.
use prisma_system::media::BootMedia;
use std::{fs::File, io};

fn main() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let (Some(path), mode, None) = (args.next(), args.next(), args.next()) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected ISO_PATH",
        ));
    };
    #[cfg(any(target_os = "linux", target_os = "android"))]
    if matches!(
        mode.as_deref().and_then(|s| s.to_str()),
        Some(
            "--grub-live"
                | "--grub-handoff"
                | "--grub-exit"
                | "--grub-iso"
                | "--grub-kernel"
                | "--grub-initrd"
                | "--grub-loader"
                | "--grub-stub"
        )
    ) {
        let media = BootMedia::open_iso(std::path::Path::new(&path))?;
        let dir = std::env::var_os("PRISMA_LAB_EFI_STATE").ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "expected PRISMA_LAB_EFI_STATE")
        })?;
        if mode.as_deref() == Some(std::ffi::OsStr::new("--grub-live")) {
            #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
            {
                media.grub_live_with_store(std::path::Path::new(&dir))?;
                println!("Parrot Live root verified");
                return Ok(());
            }
            #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
            return Err(io::ErrorKind::Unsupported.into());
        }
        let report = if mode.as_deref() == Some(std::ffi::OsStr::new("--grub-stub")) {
            media.grub_stub_with_store(std::path::Path::new(&dir))?
        } else if mode.as_deref() == Some(std::ffi::OsStr::new("--grub-loader")) {
            media.grub_loader_with_store(std::path::Path::new(&dir))?
        } else if mode.as_deref() == Some(std::ffi::OsStr::new("--grub-handoff")) {
            media.grub_handoff_with_store(std::path::Path::new(&dir))?
        } else if mode.as_deref() == Some(std::ffi::OsStr::new("--grub-exit")) {
            media.grub_exit_with_store(std::path::Path::new(&dir))?
        } else if mode.as_deref() == Some(std::ffi::OsStr::new("--grub-initrd")) {
            media.grub_initrd_with_store(std::path::Path::new(&dir))?
        } else if mode.as_deref() == Some(std::ffi::OsStr::new("--grub-kernel")) {
            media.grub_kernel_with_store(std::path::Path::new(&dir))?
        } else {
            media.grub_menu_with_store(std::path::Path::new(&dir))?
        };
        println!("GRUB ISO {report:?}");
        return Ok(());
    }
    let media = BootMedia::read(&mut File::open(path)?)?;
    let Some(mode) = mode else {
        let report = media.initialize_shim()?;
        println!(
            "BOOTX64.EFI InitializeLib returned at {:#x} {report:?}",
            report.rip
        );
        return Ok(());
    };
    #[cfg(any(target_os = "linux", target_os = "android"))]
    if mode == "--grub"
        || mode == "--grub-heap"
        || mode == "--grub-modules"
        || mode == "--grub-console"
    {
        let dir = std::env::var_os("PRISMA_LAB_EFI_STATE").ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "expected PRISMA_LAB_EFI_STATE")
        })?;
        if mode == "--grub-console" {
            let report = media.grub_console_with_store(std::path::Path::new(&dir))?;
            println!("GRUB command {report:?}");
            return Ok(());
        }
        if mode == "--grub-modules" {
            let report = media.grub_modules_with_store(std::path::Path::new(&dir))?;
            println!("GRUB modules={:#x} {report:?}", report.rip);
            return Ok(());
        }
        if mode == "--grub-heap" {
            let report = media.grub_heap_with_store(std::path::Path::new(&dir))?;
            println!("GRUB heap={:#x} {report:?}", report.rip);
            return Ok(());
        }
        let report = media.start_grub_with_store(std::path::Path::new(&dir))?;
        println!(
            "GRUB entry={:#x} main={:#x} {report:?}",
            report.grub_entry, report.rip
        );
        return Ok(());
    }
    if mode != "--trace" {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected --trace",
        ));
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    let report = if let Some(dir) = std::env::var_os("PRISMA_LAB_EFI_STATE") {
        media.trace_shim_with_store(std::path::Path::new(&dir))?
    } else {
        media.trace_shim()?
    };
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    let report = media.trace_shim()?;
    println!("BOOTX64.EFI returned at {:#x} {report:?}", report.rip);
    Ok(())
}
