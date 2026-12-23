//! Read-only El Torito inventory for the pinned Parrot 7.5 amd64 medium.
//! This authenticates the selected bytes against the lab fixture, not the whole ISO.
use prisma_cache::sha256::{sha256, to_hex};
use std::io::{self, Read, Seek, SeekFrom};

const ISO_LEN: u64 = 7_772_276_736;
const BLOCK: usize = 2048;
const SECTOR: usize = 512;
const IMAGE_SIZE: usize = 4_325_376;
const IMAGE_HASH: &str = "9b056904780d8c71d8399c00b1dc48266eb51941694a6f5d0571b3ff22c637db";
const CATALOG_HASH: &str = "cef69bf1ec7d5133043a99233d801a8f46cf4f81727dcf69afda9c8bd1a91be0";
const BOOT_HASH: &str = "e103c5d02657879f141b086ed703584d28bb9e2721b423333be085ee1b4d397b";
const GRUB_HASH: &str = "0c98c584e29a38d3c8a8d0e7b7fdf4e116a00f5786e53e2249ade017a8a6f72b";

/// Verified EFI binaries with optional read-only access to the original disc.
pub struct BootMedia {
    image: Box<[u8]>,
    iso: Option<std::sync::Mutex<std::fs::File>>,
    lba: u32,
    boot: std::ops::Range<usize>,
    grub: std::ops::Range<usize>,
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "unexpected Parrot EFI medium")
}

fn u16_at(data: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([data[i], data[i + 1]])
}
fn u32_at(data: &[u8], i: usize) -> u32 {
    u32::from(u16_at(data, i)) | (u32::from(u16_at(data, i + 2)) << 16)
}

fn catalog_lba(record: &[u8; BLOCK]) -> io::Result<u32> {
    if !record.starts_with(b"\0CD001\x01EL TORITO SPECIFICATION")
        || u32_at(record, 71) != 478
        || record[30..71].iter().any(|&v| v != 0)
    {
        return Err(invalid());
    }
    Ok(u32_at(record, 71))
}

fn efi_lba(cat: &[u8; BLOCK]) -> io::Result<u32> {
    // The initial entry boots the legacy path. Only the final section is EFI.
    let sum = (0..32)
        .step_by(2)
        .fold(0u16, |s, i| s.wrapping_add(u16_at(cat, i)));
    if sum != 0
        || cat[0] != 1
        || cat[30..32] != [0x55, 0xaa]
        || cat[64..68] != [0x91, 0xef, 1, 0]
        || cat[96..98] != [0x88, 0]
        || usize::from(u16_at(cat, 102)) * SECTOR != IMAGE_SIZE
        || to_hex(sha256(cat)) != CATALOG_HASH
    {
        return Err(invalid());
    }
    Ok(u32_at(cat, 104))
}

fn read_at<R: Read + Seek>(src: &mut R, lba: u32, out: &mut [u8]) -> io::Result<()> {
    let pos = u64::from(lba) * BLOCK as u64;
    if pos > ISO_LEN || out.len() as u64 > ISO_LEN - pos {
        return Err(invalid());
    }
    if src.seek(SeekFrom::Start(pos))? != pos {
        return Err(invalid());
    }
    src.read_exact(out)
}

fn lookup<'a>(dir: &'a [u8], name: &[u8; 11], directory: bool) -> io::Result<&'a [u8; 32]> {
    dir.as_chunks::<32>()
        .0
        .iter()
        .take_while(|e| e[0] != 0)
        .find(|e| &e[..11] == name && e[11] & 0x18 == if directory { 0x10 } else { 0 })
        .ok_or_else(invalid)
}

fn cluster_start(n: u16) -> io::Result<usize> {
    // The verified FAT12 volume has four reserved sectors, two eight-sector
    // FATs, 512 root entries and four sectors per cluster.
    Ok(52 * SECTOR + usize::from(n.checked_sub(2).ok_or_else(invalid)?) * BLOCK)
}

fn subdir<'a>(image: &'a [u8], dir: &[u8], name: &[u8; 11]) -> io::Result<&'a [u8]> {
    let offset = cluster_start(u16_at(lookup(dir, name, true)?, 26))?;
    image.get(offset..offset + BLOCK).ok_or_else(invalid)
}

fn file(
    image: &[u8],
    dir: &[u8],
    name: &[u8; 11],
    hash: &str,
) -> io::Result<std::ops::Range<usize>> {
    let entry = lookup(dir, name, false)?;
    let start = cluster_start(u16_at(entry, 26))?;
    let end = start
        .checked_add(u32_at(entry, 28) as usize)
        .ok_or_else(invalid)?;
    // Both files are contiguous in this exact image. Any other layout must
    // be rejected before returning a slice, including a fragmented update.
    let bytes = image.get(start..end).ok_or_else(invalid)?;
    if to_hex(sha256(bytes)) != hash {
        return Err(invalid());
    }
    Ok(start..end)
}

impl BootMedia {
    /// Attach a host-selected ISO. The caller verifies the complete file separately.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub fn open_iso(path: &std::path::Path) -> io::Result<Self> {
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)?;
        if !file.metadata()?.is_file() {
            return Err(invalid());
        }
        let mut medium = Self::read(&mut file)?;
        medium.iso = Some(std::sync::Mutex::new(file));
        Ok(medium)
    }

    // Duplicate the already-open read-only ISO. Positional VirtIO reads never
    // disturb the firmware cursor, even after the original path is replaced.
    #[cfg(all(
        any(target_os = "linux", target_os = "android"),
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    pub(crate) fn live_disk(&self) -> io::Result<crate::block::Disk> {
        let file = self
            .iso
            .as_ref()
            .ok_or_else(invalid)?
            .lock()
            .map_err(|_| invalid())?
            .try_clone()?;
        let disk = crate::block::Disk::medium_file(file)?;
        if disk.sectors() != ISO_LEN / crate::block::SECTOR_SIZE as u64 {
            return Err(invalid());
        }
        Ok(disk)
    }

    fn read_blocks(&self, lba: u32, out: &mut [u8]) -> io::Result<()> {
        let mut file = self
            .iso
            .as_ref()
            .ok_or_else(invalid)?
            .lock()
            .map_err(|_| invalid())?;
        read_at(&mut *file, lba, out)
    }

    /// Bounded read from the ISO. No writable media or host executable mappings.
    pub fn read(src: &mut (impl Read + Seek)) -> io::Result<Self> {
        if src.seek(SeekFrom::End(0))? != ISO_LEN {
            return Err(invalid());
        }
        let mut block = [0; BLOCK];
        read_at(src, 17, &mut block)?;
        let catalog = catalog_lba(&block)?;
        read_at(src, catalog, &mut block)?;
        let lba = efi_lba(&block)?;
        let mut image = vec![0; IMAGE_SIZE].into_boxed_slice();
        read_at(src, lba, &mut image)?;
        Self::from_image(lba, image)
    }

    fn from_image(lba: u32, image: Box<[u8]>) -> io::Result<Self> {
        if image.len() != IMAGE_SIZE || to_hex(sha256(&image)) != IMAGE_HASH {
            return Err(invalid());
        }
        let root = &image[20 * SECTOR..52 * SECTOR];
        let efi = subdir(&image, root, b"EFI        ")?;
        let dir = subdir(&image, efi, b"BOOT       ")?;
        let boot = file(&image, dir, b"BOOTX64 EFI", BOOT_HASH)?;
        let grub = file(&image, dir, b"GRUBX64 EFI", GRUB_HASH)?;
        Ok(Self {
            image,
            iso: None,
            lba,
            boot,
            grub,
        })
    }
    pub fn lba(&self) -> u32 {
        self.lba
    }
    pub fn bootx64(&self) -> &[u8] {
        &self.image[self.boot.clone()]
    }
    pub fn grubx64(&self) -> &[u8] {
        &self.image[self.grub.clone()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn efi_rejects_short_input_overrun_and_invalid_cluster() {
        let mut src = Cursor::new([0; 64]);
        assert!(BootMedia::read(&mut src).is_err());
        assert_eq!(
            read_at(&mut src, u32::MAX, &mut [0; 1]).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(
            read_at(&mut src, 0, &mut [0; 65]).unwrap_err().kind(),
            io::ErrorKind::UnexpectedEof
        );
        for id in [0, 1] {
            assert!(cluster_start(id).is_err());
        }
        let mut dir = [0; 32];
        dir[..11].copy_from_slice(b"BOOT       ");
        dir[11] = 0x10;
        dir[26..28].copy_from_slice(&u16::MAX.to_le_bytes());
        assert!(subdir(&[0; 32], &dir, b"BOOT       ").is_err());
        assert!(lookup(&dir, b"BOOT       ", false).is_err());
    }

    #[test]
    fn efi_record_requires_el_torito_and_rejects_legacy_only() {
        let mut block = [0; BLOCK];
        assert!(catalog_lba(&block).is_err());
        let id = b"\0CD001\x01EL TORITO SPECIFICATION";
        block[..id.len()].copy_from_slice(id);
        block[71..75].copy_from_slice(&478u32.to_le_bytes());
        assert_eq!(catalog_lba(&block).unwrap(), 478);
        block[71] ^= 1;
        assert!(catalog_lba(&block).is_err());
        block[71] ^= 1;
        block[50] = 1;
        assert!(catalog_lba(&block).is_err());
        assert!(efi_lba(&[0; BLOCK]).is_err());
    }

    #[test]
    fn verified_lab_image_efi_original_catalog_and_files() {
        let Some(path) = std::env::var_os("PRISMA_LAB_ISO") else {
            return;
        };
        let mut src = std::fs::File::open(path).unwrap();
        let m = BootMedia::read(&mut src).unwrap();
        assert_eq!(
            (m.lba(), m.bootx64().len(), m.grubx64().len()),
            (479, 1_036_152, 2_371_584)
        );
        for data in [m.bootx64(), m.grubx64()] {
            assert!(data.starts_with(b"MZ"));
        }
        let mut image = m.image;
        image[m.boot.start] ^= 1;
        assert!(BootMedia::from_image(m.lba, image).is_err());
        let mut cat = [0; BLOCK];
        read_at(&mut src, 478, &mut cat).unwrap();
        for off in [0, 30, 64, 65, 96, 102, 104, 512] {
            cat[off] ^= 1;
            assert!(efi_lba(&cat).is_err());
            cat[off] ^= 1;
        }
    }
}

mod shim;
pub(crate) use shim::Runtime;
pub use shim::Startup;
