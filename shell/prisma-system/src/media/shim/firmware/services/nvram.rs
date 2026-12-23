//! One private, locked variable store. The guest never selects host paths.
use super::{Variable, MAX_DATA, MAX_NAME, MAX_VARS, SHIM};
use prisma_cache::sha256::sha256;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 8] = b"PRSMVAR\x01";
const FILE: &str = "prisma-efi.vars";
const MAX_BYTES: usize = 40 + MAX_VARS * (8 + 2 * MAX_NAME + MAX_DATA);

pub(super) struct Store {
    root: PathBuf,
    lock: File,
}

fn invalid() -> io::Error {
    ErrorKind::InvalidData.into()
}

fn take<'a>(bytes: &mut &'a [u8], n: usize) -> io::Result<&'a [u8]> {
    let (a, b) = bytes.split_at_checked(n).ok_or_else(invalid)?;
    *bytes = b;
    Ok(a)
}

fn parse(bytes: &[u8]) -> io::Result<Vec<Variable>> {
    if !(40..=MAX_BYTES).contains(&bytes.len()) || !bytes.starts_with(MAGIC) {
        return Err(invalid());
    }
    let (body, sum) = bytes.split_at(bytes.len() - 32);
    if sha256(body) != sum {
        return Err(invalid());
    }
    let mut entries = Vec::<Variable>::new();
    let mut input = &body[8..];
    while !input.is_empty() {
        let attributes = u32::from_le_bytes(take(&mut input, 4)?.try_into().unwrap());
        let names = u16::from_le_bytes(take(&mut input, 2)?.try_into().unwrap()) as usize;
        let size = u16::from_le_bytes(take(&mut input, 2)?.try_into().unwrap()) as usize;
        if entries.len() >= MAX_VARS
            || !matches!(attributes, 3 | 7)
            || !(1..=MAX_NAME).contains(&names)
            || !(1..=MAX_DATA).contains(&size)
        {
            return Err(invalid());
        }
        let name: Vec<u16> = take(&mut input, names * 2)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|a| u16::from_le_bytes(*a))
            .collect();
        if name.contains(&0) || entries.iter().any(|v| v.name == name) {
            return Err(invalid());
        }
        let data = take(&mut input, size)?.to_vec();
        entries.push(Variable {
            vendor: SHIM,
            name,
            attributes,
            data,
        });
    }
    Ok(entries)
}

impl Store {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub(super) fn open(dir: &Path) -> io::Result<(Self, Vec<Variable>)> {
        use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
        let lock = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(dir)?;
        if lock.metadata()?.mode() & 0o077 != 0 {
            return Err(ErrorKind::PermissionDenied.into());
        }
        lock.try_lock()?;
        let root = dir.to_path_buf();
        let entries = match OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(root.join(FILE))
        {
            Ok(file) => {
                let meta = file.metadata()?;
                if !meta.is_file() || meta.nlink() != 1 || meta.mode() & 0o077 != 0 {
                    return Err(ErrorKind::PermissionDenied.into());
                }
                let mut bytes = Vec::new();
                file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes)?;
                parse(&bytes)?
            }
            Err(e) if e.kind() == ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e),
        };
        Ok((Self { root, lock }, entries))
    }

    pub(super) fn save(&self, entries: &[Variable]) -> io::Result<()> {
        let mut buf = MAGIC.to_vec();
        for v in entries.iter().filter(|v| v.attributes & 1 != 0) {
            if v.vendor != SHIM {
                return Err(invalid());
            }
            buf.extend_from_slice(&v.attributes.to_le_bytes());
            buf.extend_from_slice(&(v.name.len() as u16).to_le_bytes());
            buf.extend_from_slice(&(v.data.len() as u16).to_le_bytes());
            for unit in &v.name {
                buf.extend_from_slice(&unit.to_le_bytes());
            }
            buf.extend_from_slice(&v.data);
        }
        buf.extend_from_slice(&sha256(&buf));
        parse(&buf)?;
        let mut options = OpenOptions::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let tmp = self
            .root
            .join(format!(".prisma-efi.{}.new", std::process::id()));
        let mut staged = options.write(true).create_new(true).open(&tmp)?;
        let publish = (|| {
            staged.write_all(&buf)?;
            staged.sync_all()?;
            drop(staged);
            fs::rename(&tmp, self.root.join(FILE))
        })();
        if let Err(e) = publish {
            let _ = fs::remove_file(tmp);
            return Err(e);
        }
        self.lock.sync_all()
    }
}
