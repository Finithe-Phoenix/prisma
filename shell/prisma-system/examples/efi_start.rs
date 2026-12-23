//! Run the bounded EFI library initialization from the original Parrot ISO.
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
    let media = BootMedia::read(&mut File::open(path)?)?;
    let Some(mode) = mode else {
        let report = media.initialize_shim()?;
        println!(
            "BOOTX64.EFI InitializeLib returned at {:#x} {report:?}",
            report.rip
        );
        return Ok(());
    };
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
