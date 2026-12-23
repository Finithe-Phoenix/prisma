//! EFI Block I/O revision 1 for the optical drive and its El Torito partition.
use super::*;
use crate::media::{BootMedia, BLOCK, IMAGE_SIZE, ISO_LEN, SECTOR};

pub(super) const GUID: [u8; 16] = [
    0x21, 0x5b, 0x4e, 0x96, 0x59, 0x64, 0xd2, 0x11, 0x8e, 0x39, 0, 0xa0, 0xc9, 0x69, 0x72, 0x3b,
];
pub(super) const DRIVE: u64 = 0x11300;
pub(super) const PATH: u64 = 0x15900;
pub(super) const DISC: u64 = 0x15700;
pub(super) const PARTITION: u64 = 0x15800;
const RESET: u64 = 0x16500;
const READ: u64 = 0x16510;
const WRITE: u64 = 0x16520;
const FLUSH: u64 = 0x16530;
const MEDIA_ID: u32 = 1;
const BAD_BUFFER: u64 = (1 << 63) | 4;
const DEVICE_ERROR: u64 = (1 << 63) | 7;
const MEDIA_CHANGED: u64 = (1 << 63) | 13;
const MAX_TRANSFER: usize = 1 << 20;
// Prisma's hardware vendor node prefixes both device paths.
const NODE: [u8; 20] = [
    1, 4, 20, 0, 0xd8, 0xdb, 0x8d, 0xa5, 0x6a, 0xa1, 0xc3, 0x47, 0xa1, 0xdc, 0x76, 0x49, 0xb8,
    0x0a, 0xf9, 0x74,
];

pub(super) fn owns(pc: u64) -> bool {
    matches!(pc, RESET | READ | WRITE | FLUSH)
}

// The two extents are from /live on the pinned ISO. Count each sector once,
// even when the ISO filesystem prefetches or retries an overlapping range.
struct Extent {
    first: u64,
    seen: Box<[bool]>,
    covered: usize,
}
impl Extent {
    fn new(first: u64, bytes: usize) -> Self {
        Self {
            first,
            seen: vec![false; bytes.div_ceil(BLOCK)].into_boxed_slice(),
            covered: 0,
        }
    }
    fn record(&mut self, first: u64, end: u64) {
        let lo = first.max(self.first);
        let hi = end.min(self.first + self.seen.len() as u64);
        for block in lo..hi {
            let seen = &mut self.seen[(block - self.first) as usize];
            self.covered += usize::from(!*seen);
            *seen = true;
        }
    }
}

#[test]
fn efi_extent_counts_partial_tail_once_and_clips_readahead() {
    let mut area = Extent::new(11, 4097);
    for (lo, hi, n) in [
        (0, 11, 0),
        (13, 20, 1),
        (12, 15, 2),
        (10, 13, 3),
        (11, 14, 3),
    ] {
        area.record(lo, hi);
        assert_eq!(area.covered, n);
    }
}

pub(crate) struct Optical<'a> {
    kernel: Extent,
    initrd: Extent,
    source: &'a BootMedia,
    pub(crate) reads: usize,
    pub(crate) cfg_sectors: u8,
    pub(crate) bytes: usize,
    pub(crate) partition_reads: usize,
}

impl<'a> Optical<'a> {
    pub(super) fn mount(source: &'a BootMedia, m: &mut Machine) -> Result<Self> {
        let cd = m.ram.read::<28>(CD_PATH)?;
        m.ram.write(PATH, &NODE)?;
        m.ram.write(PATH + 20, &super::super::END_NODE)?;
        m.ram.write(CD_PATH, &NODE)?;
        m.ram.write(CD_PATH + 20, &cd)?;
        for (ptr, block, len) in [
            (DISC, BLOCK, ISO_LEN),
            (PARTITION, SECTOR, IMAGE_SIZE as u64),
        ] {
            let mut media = [0u8; 32];
            media[..4].copy_from_slice(&MEDIA_ID.to_le_bytes());
            media[4..8].copy_from_slice(&[1, 1, u8::from(ptr == PARTITION), 1]);
            media[12..16].copy_from_slice(&(block as u32).to_le_bytes());
            media[16..20].copy_from_slice(&1u32.to_le_bytes());
            media[24..32].copy_from_slice(&(len / block as u64 - 1).to_le_bytes());
            m.ram.write(ptr + 64, &media)?;
            for (i, val) in [0x10000, ptr + 64, RESET, READ, WRITE, FLUSH]
                .into_iter()
                .enumerate()
            {
                m.ram.write(ptr + i as u64 * 8, &val.to_le_bytes())?;
            }
        }
        for addr in [RESET, READ, WRITE, FLUSH] {
            m.ram.write(addr, &[0xc3])?;
        }
        Ok(Self {
            source,
            kernel: Extent::new(3_769_931, crate::linux::LENGTH),
            initrd: Extent::new(3_653_317, crate::linux::INITRD_SIZE),
            cfg_sectors: 0,
            reads: 0,
            bytes: 0,
            partition_reads: 0,
        })
    }

    pub(crate) fn coverage(&self) -> (usize, usize) {
        (self.kernel.covered, self.initrd.covered)
    }
    pub(crate) fn initrd_read(&self) -> bool {
        self.initrd.covered == self.initrd.seen.len()
    }
    pub(crate) fn kernel_read(&self) -> bool {
        self.kernel.covered == self.kernel.seen.len()
    }

    pub(super) fn dispatch(&mut self, m: &mut Machine) -> Result<u64> {
        let part = match m.frame.gpr[RCX] {
            DISC => false,
            PARTITION => true,
            _ => return Ok(INVALID),
        };
        if matches!(m.rip, RESET | FLUSH) {
            return Ok(0);
        }
        if m.frame.gpr[RDX] as u32 != MEDIA_ID {
            return Ok(MEDIA_CHANGED);
        }
        if m.rip == WRITE {
            return Ok(WRITE_PROTECTED);
        }
        let (block, capacity) = if part {
            (SECTOR, IMAGE_SIZE as u64)
        } else {
            (BLOCK, ISO_LEN)
        };
        let lba = m.frame.gpr[R8];
        let count = m.frame.gpr[R9];
        if count > MAX_TRANSFER as u64 || !count.is_multiple_of(block as u64) {
            return Ok(BAD_BUFFER);
        }
        let Some(start) = lba.checked_mul(block as u64) else {
            return Ok(INVALID);
        };
        if start >= capacity || count > capacity - start {
            return Ok(INVALID);
        }
        if count == 0 {
            return Ok(0);
        }
        let dest = fifth(m)?;
        if dest == 0 {
            return Ok(INVALID);
        }
        let len = count as usize;

        if part {
            copy_out(
                m,
                dest,
                &self.source.image[start as usize..start as usize + len],
            )?;
            self.partition_reads += 1;
        } else {
            let mut buf = vec![0; len];
            if self.source.read_blocks(lba as u32, &mut buf).is_err() {
                return Ok(DEVICE_ERROR);
            }
            copy_out(m, dest, &buf)?;
            // The pinned ISO's 3012-byte /boot/grub/grub.cfg spans these sectors.
            for (i, sector) in [2811, 2812].into_iter().enumerate() {
                if (lba..lba + count / BLOCK as u64).contains(&sector) {
                    self.cfg_sectors |= 1 << i;
                }
            }
            let end = lba + count / BLOCK as u64;
            self.kernel.record(lba, end);
            self.initrd.record(lba, end);
            self.reads += 1;
            self.bytes += len;
        }
        Ok(0)
    }
}

#[cfg(all(test, any(target_os = "linux", target_os = "android")))]
mod tests {
    use super::*;
    use std::{
        fs::File,
        io::{Read, Seek, SeekFrom},
        os::fd::AsRawFd,
        path::Path,
    };
    const DEST: u64 = 0x100fff;
    fn invoke(
        fw: &mut Services<'_>,
        m: &mut Machine,
        pc: u64,
        ptr: u64,
        lba: u64,
        count: u64,
    ) -> Result<u64> {
        m.rip = pc;
        m.frame.gpr[RCX] = ptr;
        m.frame.gpr[R8] = lba;
        m.frame.gpr[R9] = count;
        fw.dispatch(m)?;
        Ok(m.frame.gpr[RAX])
    }

    fn machine() -> Machine {
        let mut m = Machine::try_new(2 << 20).unwrap();
        m.identity64().unwrap();
        super::super::super::install(&mut m, 0x100000, 0xde000).unwrap();
        m.frame.gpr[RSP] = 0x1a000;
        m.frame.gpr[RDX] = u64::from(MEDIA_ID);
        m.ram.write(0x1a028, &DEST.to_le_bytes()).unwrap();
        m
    }

    #[test]
    fn efi_optical_limits_and_faults_are_atomic() {
        let media = BootMedia {
            image: vec![0xaf; IMAGE_SIZE].into_boxed_slice(),
            lba: 479,
            iso: None,
            boot: 0..0,
            grub: 0..0,
        };
        let mut m = machine();
        let mut fw = Services::new();
        fw.optical = Some(Optical::mount(&media, &mut m).unwrap());
        assert_eq!(m.ram.word(DISC + 64 + 24), Ok(ISO_LEN / 2048 - 1));
        assert_eq!(
            m.ram.word(PARTITION + 64 + 24),
            Ok(IMAGE_SIZE as u64 / 512 - 1)
        );
        for (pc, ptr, lba, size, status) in [
            (RESET, DISC, 0, 0, 0),
            (FLUSH, PARTITION, 0, 0, 0),
            (WRITE, DISC, 0, 2048, WRITE_PROTECTED),
            (WRITE, PARTITION, 0, 512, WRITE_PROTECTED),
            (READ, DISC, u64::MAX, 2048, INVALID),
            (READ, PARTITION, IMAGE_SIZE as u64 / 512 - 1, 1024, INVALID),
            (READ, DISC, ISO_LEN / 2048, 2048, INVALID),
            (READ, DISC, 0, 512, BAD_BUFFER),
            (READ, DISC, 0, 1 << 21, BAD_BUFFER),
            (READ, DISC, 0, 2048, DEVICE_ERROR),
            (READ, DISC + 1, 0, 0, INVALID),
            (READ, DISC, 0, 0, 0),
        ] {
            assert_eq!(invoke(&mut fw, &mut m, pc, ptr, lba, size), Ok(status));
        }
        m.frame.gpr[RDX] = 42;
        assert_eq!(
            invoke(&mut fw, &mut m, READ, PARTITION, 0, 512),
            Ok(MEDIA_CHANGED)
        );
        m.frame.gpr[RDX] = u64::from(MEDIA_ID);
        m.ram.write(0x1a028, &0x1fe001u64.to_le_bytes()).unwrap();
        assert!(matches!(
            invoke(&mut fw, &mut m, READ, PARTITION, 0, 8192),
            Err(Error::PageFault(_))
        ));
        assert_eq!(m.ram.read::<1>(0x1fe001), Ok([0]));
        assert_eq!(fw.optical.unwrap().partition_reads, 0);
    }

    #[test]
    fn verified_lab_image_efi_optical_sectors_match_the_iso_and_close() {
        let Some(path) = std::env::var_os("PRISMA_LAB_ISO") else {
            return;
        };
        let media = BootMedia::open_iso(Path::new(&path)).unwrap();
        let fd = media.iso.as_ref().unwrap().lock().unwrap().as_raw_fd();
        let link = format!("/proc/self/fd/{fd}");
        let name = std::fs::read_link(&link).unwrap();
        let mut source = File::open(path).unwrap();
        let mut m = machine();
        let mut fw = Services::new();
        fw.mount(&mut m, &media).unwrap();
        assert_eq!(m.ram.read::<20>(CD_PATH), Ok(NODE));
        assert_eq!(m.ram.read::<20>(PATH), Ok(NODE));
        for (ptr, lba, n, offset) in [
            (DISC, 16, 8192, 16 * 2048),
            (DISC, ISO_LEN / 2048 - 1, 2048, ISO_LEN - 2048),
            (DISC, 2811, 4096, 2811 * 2048),
            (PARTITION, 1, 512, 479 * 2048 + 512),
        ] {
            let mut buf = vec![0; n];
            source.seek(SeekFrom::Start(offset)).unwrap();
            source.read_exact(&mut buf).unwrap();
            assert_eq!(invoke(&mut fw, &mut m, READ, ptr, lba, n as u64), Ok(0));
            assert!(m.ram.region(DEST, n).unwrap() == buf);
        }
        let disc = fw.optical.as_ref().unwrap();
        assert_eq!(
            (disc.reads, disc.cfg_sectors, disc.partition_reads),
            (3, 3, 1)
        );
        drop(fw);
        drop(media);
        assert_ne!(std::fs::read_link(&link).ok(), Some(name));
    }
}
