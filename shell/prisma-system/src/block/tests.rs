use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{env, fs, path::PathBuf, process};

const BUDGET: u64 = 64 << 20;

pub(crate) struct Sandbox(pub(crate) PathBuf);
impl Sandbox {
    pub(crate) fn new() -> Self {
        static ID: AtomicUsize = AtomicUsize::new(0);
        let path = env::temp_dir().join(format!(
            "prisma-disk-{}-{}",
            process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn private_capacity_is_sparse_bounded_and_never_truncated_on_reopen() {
    let dir = Sandbox::new();
    let n = BUDGET / SECTOR;
    for size in [0, n + 1, u64::MAX, u64::MAX / SECTOR] {
        assert!(Disk::create(&dir.0, size, BUDGET).is_err());
    }
    let mut disk = Disk::create(&dir.0, n, BUDGET).unwrap();
    assert!(!disk.read_only());
    assert_eq!(disk.sectors(), n);
    let meta = disk.file.metadata().unwrap();
    assert_eq!(meta.mode() & 0o777, 0o600);
    assert_eq!(meta.len(), BUDGET + SECTOR);
    assert!(meta.blocks() * 512 < BUDGET);
    let mut buf = [0xaa; 512];
    disk.read(n - 1, &mut buf).unwrap();
    assert_eq!(buf, [0; 512]);
    disk.write(n - 1, &[0x3c; 512]).unwrap();
    disk.flush().unwrap();
    disk.flush().unwrap();
    assert!(Disk::reopen(&dir.0, BUDGET).is_err());
    assert!(Disk::create(&dir.0, 1, BUDGET).is_err());
    drop(disk);
    assert!(Disk::reopen(&dir.0, BUDGET - 1).is_err());
    let disk = Disk::reopen(&dir.0, BUDGET).unwrap();
    disk.read(n - 1, &mut buf).unwrap();
    assert_eq!(buf, [0x3c; 512]);
    disk.close().unwrap();
}

#[test]
fn last_sector_overruns_and_bad_lengths_leave_the_image_intact() {
    let dir = Sandbox::new();
    let mut disk = Disk::create(&dir.0, 3, BUDGET).unwrap();
    disk.write(0, &[0x5a; 1536]).unwrap();
    let path = dir.0.join(IMAGE);
    let before = fs::read(&path).unwrap();
    assert_eq!(before[..512], header(3));
    for (sector, len) in [
        (0, 0),
        (1, 1),
        (2, 511),
        (0, 513),
        (2, 1024),
        (3, 512),
        (u64::MAX, 512),
        (u64::MAX / 512, 512),
    ] {
        let mut buf = vec![0x81; len];
        assert!(disk.write(sector, &buf).is_err());
        assert!(disk.read(sector, &mut buf).is_err());
        assert!(buf.iter().all(|&x| x == 0x81));
    }
    disk.close().unwrap();
    assert_eq!(fs::read(path).unwrap(), before);
}

#[test]
fn cancellation_releases_the_file_and_respects_the_transfer_limit() {
    let dir = Sandbox::new();
    let max = MAX_IO_BYTES;
    {
        let mut disk = Disk::create(&dir.0, 4096, BUDGET).unwrap();
        disk.write(0, &vec![0x45; max]).unwrap();
        assert!(disk.write(0, &vec![0x44; max + 512]).is_err());
    }
    let disk = Disk::reopen(&dir.0, BUDGET).unwrap();
    let mut buf = vec![0; max];
    disk.read(0, &mut buf).unwrap();
    assert!(buf.iter().all(|&x| x == 0x45));
}

// Android's shell domain on the tablet cannot create a hard link.
#[cfg(target_os = "linux")]
#[test]
fn multiple_hard_links_prevent_writable_open() {
    let dir = Sandbox::new();
    Disk::create(&dir.0, 4, BUDGET).unwrap().close().unwrap();
    let alias = dir.0.join("other");
    fs::hard_link(dir.0.join(IMAGE), &alias).unwrap();
    assert!(matches!(Disk::reopen(&dir.0, BUDGET),Err(e) if e.kind()==ErrorKind::PermissionDenied));
    fs::remove_file(alias).unwrap();
    Disk::reopen(&dir.0, BUDGET).unwrap().close().unwrap();
}

#[test]
fn corrupt_or_symlinked_files_never_become_guest_disks() {
    use std::os::unix::fs::PermissionsExt;
    let dir = Sandbox::new();
    let path = dir.0.join(IMAGE);
    let other = dir.0.join("other");
    Disk::create(&dir.0, 4, BUDGET).unwrap().close().unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(matches!(Disk::reopen(&dir.0, BUDGET),Err(e) if e.kind()==ErrorKind::PermissionDenied));
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    fs::rename(&path, &other).unwrap();
    std::os::unix::fs::symlink(&other, &path).unwrap();
    assert!(Disk::reopen(&dir.0, BUDGET).is_err());
    assert!(Disk::medium(&path).is_err());
    fs::remove_file(&path).unwrap();
    fs::rename(&other, &path).unwrap();
    let original = fs::read(&path).unwrap();
    for i in [0, 12, 16, 511] {
        let mut changed = original.clone();
        changed[i] ^= 1;
        fs::write(&path, &changed).unwrap();
        assert!(Disk::reopen(&dir.0, BUDGET).is_err());
        assert_eq!(fs::read(&path).unwrap(), changed);
    }
    for len in [0, 1, 511, 512, original.len() - 1] {
        fs::write(&path, &original[..len]).unwrap();
        assert!(Disk::reopen(&dir.0, BUDGET).is_err());
    }
}

#[test]
fn raw_medium_starts_at_sector_zero_and_refuses_all_writes() {
    let dir = Sandbox::new();
    let path = dir.0.join("media");
    for len in [0, 511, 513] {
        fs::write(&path, vec![5; len]).unwrap();
        assert!(Disk::medium(&path).is_err());
    }
    let expected = [[7; 512], [9; 512]].concat();
    fs::write(&path, &expected).unwrap();
    let mut medium = Disk::medium(&path).unwrap();
    assert!(medium.read_only());
    assert_eq!(medium.sectors(), 2);
    let second = Disk::medium(&path).unwrap();
    let mut buf = [0; 1024];
    second.read(0, &mut buf).unwrap();
    assert_eq!(buf.as_slice(), expected);
    assert_eq!(
        medium.write(0, &[1; 512]).unwrap_err().kind(),
        ErrorKind::PermissionDenied
    );
    medium.close().unwrap();
    assert_eq!(fs::read(&path).unwrap(), expected);
}

#[test]
fn reopen_in_another_process_after_explicit_close() {
    const KEY: &str = "PRISMA_DISK_TEST_READER";
    if let Some(path) = env::var_os(KEY) {
        let locked = env::var_os("PRISMA_DISK_TEST_BUSY").is_some();
        let result = Disk::reopen(Path::new(&path), BUDGET);
        if locked {
            assert!(matches!(result,Err(e) if e.kind()==ErrorKind::WouldBlock));
        } else {
            let disk = result.unwrap();
            let mut buf = [0; 512];
            disk.read(17, &mut buf).unwrap();
            assert_eq!(&buf, [0x98; 512].as_slice());
            disk.close().unwrap();
        }
        return;
    }
    let dir = Sandbox::new();
    let mut disk = Disk::create(&dir.0, 18, BUDGET).unwrap();
    disk.write(17, &[0x98; 512]).unwrap();
    let mut child = process::Command::new(env::current_exe().unwrap());
    child
        .args([
            "--exact",
            "block::tests::reopen_in_another_process_after_explicit_close",
            "--nocapture",
        ])
        .env(KEY, &dir.0);
    let result = child.env("PRISMA_DISK_TEST_BUSY", "1").output().unwrap();
    assert!(
        result.status.success() && String::from_utf8_lossy(&result.stdout).contains("1 passed"),
        "{result:?}"
    );
    disk.close().unwrap();
    let result = child.env_remove("PRISMA_DISK_TEST_BUSY").output().unwrap();
    assert!(
        result.status.success() && String::from_utf8_lossy(&result.stdout).contains("1 passed"),
        "{result:?}"
    );
}
