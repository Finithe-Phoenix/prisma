//! Inspect the pinned Parrot ISO without executing EFI code.
use prisma_cache::sha256::{sha256, to_hex};
use prisma_system::media::BootMedia;
use std::{fs::File, io};

fn main() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let (Some(path), None) = (args.next(), args.next()) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected ISO_PATH",
        ));
    };
    let media = BootMedia::read(&mut File::open(path)?)?;
    println!("EFI LBA={} block=2048", media.lba());
    for (name, bytes) in [
        ("BOOTX64.EFI", media.bootx64()),
        ("GRUBX64.EFI", media.grubx64()),
    ] {
        println!(
            "{} bytes={} sha256={}",
            name,
            bytes.len(),
            to_hex(sha256(bytes))
        );
    }
    Ok(())
}
