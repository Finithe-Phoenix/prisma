//! Index the short names and contiguous FAT12 chains of this exact, verified ESP.
use crate::media::{cluster_start, invalid, u16_at, u32_at, BootMedia, BLOCK, SECTOR};
use std::io;

pub(super) struct Node<'a> {
    pub(super) name: String,
    pub(super) parent: usize,
    pub(super) data: &'a [u8],
    pub(super) directory: bool,
    entry: [u8; 32],
}

fn stamp(date: u16, time: u16, buf: &mut [u8]) {
    if date == 0 {
        return;
    }
    buf[..2].copy_from_slice(&(1980 + (date >> 9)).to_le_bytes());
    buf[2] = ((date >> 5) & 15) as u8;
    buf[3] = (date & 31) as u8;
    buf[4] = (time >> 11) as u8;
    buf[5] = ((time >> 5) & 63) as u8;
    buf[6] = ((time & 31) * 2) as u8;
    buf[12..14].copy_from_slice(&2047i16.to_le_bytes());
}

impl Node<'_> {
    pub(super) fn info(&self) -> Vec<u8> {
        let mut b = vec![0; 80];
        for unit in self.name.encode_utf16().chain([0]) {
            b.extend_from_slice(&unit.to_le_bytes());
        }
        let len = b.len() as u64;
        b[..8].copy_from_slice(&len.to_le_bytes());
        if !self.directory {
            b[8..16].copy_from_slice(&(self.data.len() as u64).to_le_bytes());
        }
        b[16..24].copy_from_slice(&(self.data.len().next_multiple_of(BLOCK) as u64).to_le_bytes());
        let e = &self.entry;
        stamp(u16_at(e, 16), u16_at(e, 14), &mut b[24..40]);
        stamp(u16_at(e, 18), 0, &mut b[40..56]);
        stamp(u16_at(e, 24), u16_at(e, 22), &mut b[56..72]);
        b[72] = e[11] & 0x37;
        b
    }
}

fn short_name(e: &[u8; 32]) -> io::Result<String> {
    let part = |bytes: &[u8], mask| -> io::Result<String> {
        let mut s = std::str::from_utf8(bytes)
            .map_err(|_| invalid())?
            .trim_end()
            .to_owned();
        if e[12] & mask != 0 {
            s.make_ascii_lowercase();
        }
        Ok(s)
    };
    let mut name = part(&e[..8], 8u8)?;
    let ext = part(&e[8..11], 16u8)?;
    if !ext.is_empty() {
        name.push('.');
        name.push_str(&ext);
    }
    Ok(name)
}

fn chain(image: &[u8], start: u16, len: usize) -> io::Result<&[u8]> {
    let offset = cluster_start(start)?;
    let data = image
        .get(offset..offset.checked_add(len).ok_or_else(invalid)?)
        .ok_or_else(invalid)?;
    let fat = &image[4 * SECTOR..12 * SECTOR];
    let blocks = len.div_ceil(BLOCK);
    for i in 0..blocks {
        let n = usize::from(start) + i;
        let at = n + n / 2;
        let entry = u16_at(fat.get(at..at + 2).ok_or_else(invalid)?, 0);
        let next = if n % 2 == 0 {
            entry & 0xfff
        } else {
            entry >> 4
        };
        if i + 1 == blocks {
            if next < 0xff8 {
                return Err(invalid());
            }
        } else if usize::from(next) != n + 1 {
            return Err(invalid());
        }
    }
    Ok(data)
}

pub(super) fn index(media: &BootMedia) -> io::Result<Vec<Node<'_>>> {
    let image = &media.image;
    let mut root = [0; 32];
    root[11] = 0x10;
    let mut nodes = vec![Node {
        name: String::new(),
        parent: 0,
        directory: true,
        data: &image[20 * SECTOR..52 * SECTOR],
        entry: root,
    }];
    let mut parent = 0;
    while parent < nodes.len() {
        if nodes[parent].directory {
            let dir = nodes[parent].data;
            for e in dir.as_chunks::<32>().0 {
                match e[0] {
                    0 => break,
                    0xe5 | b'.' => continue,
                    _ => {}
                }
                if e[11] & 8 != 0 {
                    continue;
                }
                if nodes.len() >= 32 {
                    return Err(invalid());
                }
                let directory = e[11] & 16 != 0;
                let len = if directory {
                    BLOCK
                } else {
                    u32_at(e, 28) as usize
                };
                let data = chain(image, u16_at(e, 26), len)?;
                nodes.push(Node {
                    name: short_name(e)?,
                    parent,
                    directory,
                    data,
                    entry: *e,
                });
            }
        }
        parent += 1;
    }
    Ok(nodes)
}
