use std::io::Read;

fn main() {
    let mut args = std::env::args_os().skip(1);
    let (report, prefix) = match (args.next(), args.next(), args.next()) {
        (None, None, None) => (prisma_android::run_execution_probe(), "REAL|"),
        (Some(flag), Some(path), None) if flag == "--posh" => {
            let mut bytes = Vec::new();
            let read = std::fs::File::open(path).and_then(|file| {
                file.take(prisma_orchestrator::posh_probe::SIZE as u64 + 1)
                    .read_to_end(&mut bytes)
            });
            if read.is_err() {
                eprintln!("FAILED|stage=read");
                std::process::exit(1);
            }
            (prisma_android::run_posh_probe(&bytes), "BOOTSTRAP|")
        }
        _ => {
            eprintln!("usage: prisma-arm64-probe [--posh path]");
            std::process::exit(64);
        }
    };
    println!("{report}");
    if !report.starts_with(prefix) {
        std::process::exit(1);
    }
}
