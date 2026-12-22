//! Shared file and serial handling for isolated ARM64 test programs.
use super::{trace_console, Error, Machine, Report};
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

pub(super) fn read(dir: &Path, name: &str, size: usize) -> io::Result<Vec<u8>> {
    let f = File::open(dir.join(name))?;
    if !f.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut data = Vec::with_capacity(size + 1);
    f.take(size as u64 + 1).read_to_end(&mut data)?;
    if data.len() != size {
        return Err(io::Error::new(io::ErrorKind::InvalidData, name.to_owned()));
    }
    Ok(data)
}

pub(super) fn invalid(e: Error) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("{e:?}"))
}

pub(super) fn run_serial(m: Machine, stop: impl Fn(&[u8]) -> bool) -> Report {
    let mut shown = 0;
    let r = trace_console(m, 4 * u32::MAX as usize, |steps, pc, jit, _, tx, _| {
        if steps.is_multiple_of(1 << 28) {
            println!("steps={steps} pc={pc:#x} jit={jit}");
        }
        if tx.len() > shown {
            print!("{}", String::from_utf8_lossy(&tx[shown..]));
            shown = tx.len();
            if stop(tx) {
                return Ok(None);
            }
        }
        Ok(Some(0))
    });
    print!("{}", r.serial.get(shown..).unwrap_or_default());
    println!(
        "steps={} jit={} pc={:#x} op={:02x?} path={:016x} reason={:?}",
        r.steps, r.jit, r.pc, r.op, r.path, r.reason
    );
    r
}
