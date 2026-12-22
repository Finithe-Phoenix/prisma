//! Unmounted ext4 round trip in a new host-controlled test directory.
#[cfg(all(
    any(target_os = "linux", target_os = "android"),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn main() -> std::io::Result<()> {
    use prisma_system::block::{Disk, SECTOR_SIZE};
    use std::{env, fs::OpenOptions, io::Write, os::unix::fs::OpenOptionsExt, path::PathBuf};

    const CHUNK: usize = 64 << 10;
    let mut args = env::args_os().skip(1);
    let (Some(op), Some(dir), None) = (args.next(), args.next(), args.next()) else {
        panic!("usage: block_lab import|import-debian|export TEST_DIRECTORY");
    };
    let dir = PathBuf::from(dir);
    let source = Disk::medium(&dir.join("source.ext4"))?;
    let bytes = if op == "import-debian" {
        prisma_system::linux::disk_lab::DEBIAN_BYTES
    } else {
        16 << 20
    };
    let sectors = bytes / SECTOR_SIZE as u64;
    assert_eq!(source.sectors(), sectors);
    let mut buf = vec![0; CHUNK];
    source.read(0, &mut buf)?;
    assert_eq!(&buf[1080..1082], &[0x53, 0xef]);
    let range = (0..sectors).step_by(CHUNK / SECTOR_SIZE);
    if op == "import" || op == "import-debian" {
        let mut disk = Disk::create(&dir, sectors, bytes)?;
        for sector in range {
            source.read(sector, &mut buf)?;
            disk.write(sector, &buf)?;
        }
        disk.flush()?;
        disk.close()?;
    } else if op == "export" {
        let disk = Disk::reopen(&dir, bytes)?;
        assert_eq!(disk.sectors(), sectors);
        let mut out = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(dir.join("recovered.ext4"))?;
        let mut original = vec![0; CHUNK];
        for sector in range {
            disk.read(sector, &mut buf)?;
            source.read(sector, &mut original)?;
            assert!(buf == original, "mismatch at sector {sector}");
            out.write_all(&buf)?;
        }
        out.sync_all()?;
        disk.close()?;
    } else {
        panic!("expected import, import-debian or export");
    }
    source.close()?;
    println!("{} sectors={sectors} bytes={bytes}", op.to_string_lossy());
    Ok(())
}

#[cfg(not(all(
    any(target_os = "linux", target_os = "android"),
    any(target_arch = "x86_64", target_arch = "aarch64")
)))]
fn main() {
    panic!("requires Linux or Android on x86_64 or aarch64");
}
