//! Isolated Prisma system-mode test, separate from the Android application.
#[cfg(all(
    any(target_os = "linux", target_os = "android"),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn main() -> std::io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let (Some(op), Some(dir), None) = (args.next(), args.next(), args.next()) else {
        panic!("expected write|reopen|debian LAB_DIRECTORY")
    };
    if op == "debian" {
        return prisma_system::linux::disk_lab::debian(std::path::Path::new(&dir));
    }
    assert!(op == "write" || op == "reopen");
    prisma_system::linux::disk_lab::run(std::path::Path::new(&dir), op == "reopen")
}
#[cfg(not(all(
    any(target_os = "linux", target_os = "android"),
    any(target_arch = "x86_64", target_arch = "aarch64")
)))]
fn main() {
    panic!("unsupported host")
}
