//! Sector storage for a single system guest. Only the host chooses trusted private paths.
use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind};
use std::os::unix::fs::{FileExt, MetadataExt, OpenOptionsExt};
use std::path::Path;

pub const SECTOR_SIZE: usize = 512;
pub const MAX_IO_BYTES: usize = 1 << 20;
const SECTOR: u64 = SECTOR_SIZE as u64;
const IMAGE: &str = "prisma-guest.disk";
const NOFOLLOW_NONBLOCK: i32 = libc::O_NOFOLLOW | libc::O_NONBLOCK;

fn invalid() -> io::Error {
    io::Error::new(
        ErrorKind::InvalidInput,
        "invalid sector range or disk capacity",
    )
}

fn header(sectors: u64) -> [u8; SECTOR_SIZE] {
    let mut bytes = [0; SECTOR_SIZE];
    bytes[..16].copy_from_slice(b"PRISMA-DISK\0\x01\0\0\0");
    bytes[16..24].copy_from_slice(&sectors.to_le_bytes());
    bytes
}

fn image_len(sectors: u64, budget_bytes: u64) -> io::Result<u64> {
    sectors
        .checked_mul(SECTOR)
        .filter(|&bytes| bytes > 0 && bytes <= budget_bytes)
        .and_then(|bytes| bytes.checked_add(SECTOR))
        .filter(|&len| len <= i64::MAX as u64)
        .ok_or_else(invalid)
}

/// One locked file. Call close to report delayed write errors to the machine.
pub struct Disk {
    file: File,
    sectors: u64,
    read_only: bool,
    dirty: bool,
}

impl Disk {
    /// The caller supplies an existing application-private directory.
    /// The budget excludes the fixed header. Never replace an existing image.
    pub fn create(dir: &Path, sectors: u64, budget_bytes: u64) -> io::Result<Self> {
        let len = image_len(sectors, budget_bytes)?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(dir.join(IMAGE))?;
        file.try_lock()?;
        // Publish the header last. A failed creation leaves a detectable
        // incomplete file, never an instruction to truncate and try again.
        file.set_len(len)?;
        file.write_all_at(&header(sectors), 0)?;
        file.sync_all()?;
        File::open(dir)?.sync_all()?;
        Ok(Self {
            file,
            sectors,
            read_only: false,
            dirty: false,
        })
    }

    pub fn reopen(dir: &Path, budget_bytes: u64) -> io::Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(NOFOLLOW_NONBLOCK)
            .open(dir.join(IMAGE))?;
        file.try_lock()?;
        let meta = file.metadata()?;
        if !meta.is_file() || meta.nlink() != 1 || meta.mode() & 0o077 != 0 {
            return Err(ErrorKind::PermissionDenied.into());
        }
        let mut bytes = [0; SECTOR_SIZE];
        file.read_exact_at(&mut bytes, 0)?;
        let sectors = u64::from_le_bytes(bytes[16..24].try_into().unwrap());
        if header(sectors) != bytes || image_len(sectors, budget_bytes)? != meta.len() {
            return Err(ErrorKind::InvalidData.into());
        }
        Ok(Self {
            file,
            sectors,
            read_only: false,
            dirty: false,
        })
    }

    /// Raw sector-aligned installation medium, verified separately by the host.
    pub fn medium(path: &Path) -> io::Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(NOFOLLOW_NONBLOCK)
            .open(path)?;
        Self::medium_file(file)
    }

    pub(crate) fn medium_file(file: File) -> io::Result<Self> {
        file.try_lock_shared()?;
        let meta = file.metadata()?;
        if !meta.is_file() || meta.len() == 0 || !meta.len().is_multiple_of(SECTOR) {
            return Err(ErrorKind::InvalidData.into());
        }
        Ok(Self {
            file,
            sectors: meta.len() / SECTOR,
            read_only: true,
            dirty: false,
        })
    }

    pub fn sectors(&self) -> u64 {
        self.sectors
    }

    pub fn read_only(&self) -> bool {
        self.read_only
    }

    fn offset(&self, sector: u64, len: usize) -> io::Result<u64> {
        if len == 0 || len > MAX_IO_BYTES || !len.is_multiple_of(SECTOR_SIZE) {
            return Err(invalid());
        }
        let end = sector
            .checked_add(len as u64 / SECTOR)
            .ok_or_else(invalid)?;
        if end > self.sectors {
            return Err(invalid());
        }
        // Capacity was validated at open. The host header is never guest-addressable.
        Ok((sector + u64::from(!self.read_only)) * SECTOR)
    }

    pub fn read(&self, sector: u64, dst: &mut [u8]) -> io::Result<()> {
        let offset = self.offset(sector, dst.len())?;
        self.file.read_exact_at(dst, offset)
    }

    pub fn write(&mut self, sector: u64, src: &[u8]) -> io::Result<()> {
        if self.read_only {
            return Err(ErrorKind::PermissionDenied.into());
        }
        let offset = self.offset(sector, src.len())?;
        // A short write may have changed the backing store even on error.
        self.dirty = true;
        self.file.write_all_at(src, offset)
    }

    pub fn flush(&mut self) -> io::Result<()> {
        if self.dirty {
            self.file.sync_data()?;
            self.dirty = false;
        }
        Ok(())
    }

    pub fn close(mut self) -> io::Result<()> {
        self.flush()
    }
}

impl Drop for Disk {
    fn drop(&mut self) {
        // Unexpected cancellation still flushes before File drops the lock and fd.
        let _ = self.flush();
    }
}

#[cfg(test)]
pub(crate) mod tests;
