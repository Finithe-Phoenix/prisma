//! Isolated Prisma system-mode test, separate from the Android application.
#[cfg(all(
    any(target_os = "linux", target_os = "android"),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn main() -> std::io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let (Some(dir), None) = (args.next(), args.next()) else {
        panic!("expected LAB_DIRECTORY")
    };

    prisma_system::linux::systemd_lab::run(std::path::Path::new(&dir))
}
#[cfg(not(all(
    any(target_os = "linux", target_os = "android"),
    any(target_arch = "x86_64", target_arch = "aarch64")
)))]
fn main() {
    panic!("unsupported host")
}
