//! Bounded execution of the pinned BOOTX64.EFI in guest RAM.
#[cfg(test)]
use super::IMAGE_SIZE;
use super::{u16_at, u32_at, BootMedia};
use crate::cpu::Step;
use crate::events::{Error, Machine};
use prisma_runtime::executor::gpr::{RAX, RCX, RDX, RSP};
#[cfg(test)]
use prisma_runtime::executor::gpr::{RDI, RSI};
use prisma_translator::Translator;
#[cfg(test)]
use std::{fs::File, io::Read};

const BASE: u64 = 0x20_0000;
#[cfg(test)]
const MAIN: u64 = BASE + 0x274a3;
const SP: u64 = 0x7f_ffd8;
mod firmware;
mod grub;
mod modules;
mod stub;
pub(crate) use firmware::Runtime;
use firmware::{HANDLE, TABLE};

#[cfg(test)]
fn load(media: &BootMedia) -> Result<Machine, Error> {
    load_with_ram(media, 64 << 20)
}

fn load_with_ram(media: &BootMedia, ram: usize) -> Result<Machine, Error> {
    // Only BootMedia can supply these bytes. This shim uses a single ABSOLUTE
    // PE relocation and performs its own dynamic relocation in _start.
    let raw = media.bootx64();
    let pe = u32_at(raw, 0x3c) as usize;
    let opt = pe + 24;
    let count = u16_at(raw, pe + 6) as usize;
    let entry = u32_at(raw, opt + 16);
    let size = u32_at(raw, opt + 56);
    if raw.get(pe..pe + 4) != Some(b"PE\0\0")
        || u16_at(raw, pe + 4) != 0x8664
        || u16_at(raw, pe + 20) != 240
        || u16_at(raw, opt) != 0x20b
        || u16_at(raw, opt + 68) != 10
        || size != 0xde000
        || entry != 0x25000
        || u32_at(raw, opt + 60) != 4096
        || count != 10
        || raw[opt + 24..opt + 32] != [0; 8]
    {
        return Err(Error::Image);
    }
    // GRUB requests 32 MiB for its first heap in addition to the firmware and images.
    let mut m = Machine::try_new(ram)?;
    m.identity64()?;
    m.efi_timer = Some(Default::default());
    // EFI x64 callers preserve XMM6..15. Enable FXSAVE and SSE exceptions
    // before entering the image, without changing Linux's direct entry state.
    let cr4 = m.control.paging.read(4);
    m.control
        .paging
        .write(4, cr4 | (1 << 9) | (1 << 10))
        .map_err(Error::Control)?;
    m.ram.write(BASE, &raw[..4096])?;
    let mut end = 4096u32;
    let mut executable = false;
    for s in raw[opt + 240..opt + 240 + count * 40].as_chunks::<40>().0 {
        let len = u32_at(s, 8);
        let rva = u32_at(s, 12);
        let offset = u32_at(s, 20) as usize;
        if rva < end || rva > size || len > size - rva {
            return Err(Error::Image);
        }
        end = rva + len;
        executable |= (rva..end).contains(&entry) && u32_at(s, 36) & 0x2000_0000 != 0;
        let n = len.min(u32_at(s, 16)) as usize;
        let section = raw
            .get(offset..)
            .and_then(|r| r.get(..n))
            .ok_or(Error::Image)?;
        m.ram.write(BASE + u64::from(rva), section)?;
    }
    if !executable || m.ram.read::<10>(BASE + 0x89000)? != [0, 0, 0, 0, 10, 0, 0, 0, 0, 0] {
        return Err(Error::Image);
    }
    firmware::install(&mut m, BASE, size)?;
    m.frame.gpr[RSP] = SP;
    m.frame.gpr[RCX] = HANDLE;
    m.frame.gpr[RDX] = TABLE;
    m.frame.rflags = 2;
    m.rip = BASE + u64::from(entry);
    m.interpret_only = !cfg!(target_arch = "aarch64");
    Ok(m)
}

#[cfg(test)]
fn fixture() -> Option<BootMedia> {
    if let Some(iso) = std::env::var_os("PRISMA_LAB_ISO") {
        return Some(BootMedia::read(&mut File::open(iso).unwrap()).unwrap());
    }
    // Android can exercise the same verified partition without copying a 7 GiB ISO.
    let mut src = File::open(std::env::var_os("PRISMA_LAB_ESP")?).unwrap();
    assert_eq!(src.metadata().unwrap().len(), IMAGE_SIZE as u64);
    let mut image = vec![0; IMAGE_SIZE].into_boxed_slice();
    src.read_exact(&mut image).unwrap();
    Some(BootMedia::from_image(479, image).unwrap())
}

#[test]
fn verified_lab_image_efi_shim_reaches_main() {
    let Some(media) = fixture() else { return };
    let mut m = load(&media).unwrap();
    let mut translator = Translator::for_dispatch();
    let mut jit = 0;
    let mut steps = 0;
    while m.rip != MAIN {
        let pc = m.rip;
        assert!(
            steps < 60_000 && (BASE + 0x25000..BASE + 0x88abb).contains(&pc),
            "steps={steps} rip={pc:#x}"
        );
        match m.step(&mut translator) {
            Ok(Step::Translated) => jit += 1,
            Ok(Step::System) => {}
            other => panic!("steps={steps} rip={pc:#x} {other:?}"),
        }
        steps += 1;
    }
    assert_eq!(m.frame.gpr[RAX], 0);
    assert_eq!(m.frame.gpr[RDI], HANDLE);
    assert_eq!(m.frame.gpr[RSI], TABLE);
    assert_eq!(m.frame.gpr[RSP], SP - 16);
    assert_eq!(m.ram.word(SP - 16).unwrap(), BASE + 0x25024);
    // Compare guest results with the pristine addends in the original file.
    let (rela, tail) = media.bootx64()[0xbc000..0xd7ff0].as_chunks::<24>();
    assert_eq!((rela.len(), tail.len()), (4778, 0));
    for r in rela {
        let word = |i: usize| u64::from_le_bytes(r[i..i + 8].try_into().unwrap());
        assert_eq!(word(8), 8);
        assert_eq!(m.ram.word(BASE + word(0)).unwrap(), BASE + word(16));
    }
    #[cfg(target_arch = "aarch64")]
    assert!(jit > 0);
    println!(
        "shim steps={steps} jit={jit} rip={MAIN:#x} checked={}",
        rela.len()
    );
}

#[test]
fn efi_identity_map_rejects_partial_pages_and_keeps_stack_mapped() {
    for size in [0, 0x6000, (2 << 20) + 1] {
        assert_eq!(
            Machine::try_new(size).unwrap().identity64(),
            Err(Error::Limit)
        );
    }
    let mut m = Machine::try_new(8 << 20).unwrap();
    m.identity64().unwrap();
    m.store(SP, &HANDLE.to_le_bytes(), 0).unwrap();
    assert_eq!(m.ram.word(SP), Ok(HANDLE));
    assert!(m.store(8 << 20, &[1], 0).is_err());
}

#[test]
fn verified_lab_image_efi_shim_consumes_loaded_image() {
    let Some(media) = fixture() else { return };
    let mut m = load(&media).unwrap();
    let mut t = Translator::for_dispatch();
    assert_eq!(m.ram.read::<4>(BASE + 0xbbf8c), Ok(4u32.to_le_bytes()));
    let mut calls = 0;
    let mut jit = 0;
    let mut steps = 0;
    while m.rip != BASE + 0x8600b {
        let pc = m.rip;
        assert!(steps < 60_000, "steps={steps} rip={pc:#x}");
        if pc == firmware::HANDLE_PROTOCOL {
            assert_eq!(m.ram.word(m.frame.gpr[RSP]), Ok(BASE + 0x85ff4));
            assert_eq!(m.frame.gpr[RCX], HANDLE);
            assert_eq!(m.frame.gpr[RDX], BASE + 0xbbf30);
            firmware::Services::new().dispatch(&mut m).unwrap();
            assert_eq!(m.frame.gpr[RAX], 0);
            calls += 1;
        } else {
            assert!(
                (BASE + 0x25000..BASE + 0x88abb).contains(&pc),
                "steps={steps} rip={pc:#x}"
            );
        }
        match m.step(&mut t) {
            Ok(Step::Translated) => jit += 1,
            Ok(Step::System) => {}
            other => panic!("steps={steps} rip={pc:#x} {other:?}"),
        }
        steps += 1;
    }
    assert_eq!(calls, 1);
    assert_eq!(m.ram.word(BASE + 0xbd948), Ok(TABLE));
    assert_eq!(m.ram.word(BASE + 0xbd950), Ok(HANDLE));
    // InitializeLib copies ImageDataType from the returned protocol.
    assert_eq!(m.ram.read::<4>(BASE + 0xbbf8c), Ok(2u32.to_le_bytes()));
    #[cfg(target_arch = "aarch64")]
    assert!(jit > 0);
    println!(
        "shim HandleProtocol calls={calls} steps={steps} jit={jit} rip={:#x}",
        m.rip
    );
}

/// Measurements from BOOTX64.EFI entry to the selected guest checkpoint.
#[derive(Default, Debug)]
pub struct Startup {
    pub steps: usize,
    pub jit: usize,
    pub variables: usize,
    pub updates: usize,
    pub found: usize,
    pub allocations: usize,
    pub releases: usize,
    pub lookups: usize,
    pub rip: u64,
    pub outstanding: usize,
    pub opens: usize,
    pub missing: usize,
    pub file_bytes: usize,
    pub grub_bytes: usize,
    pub pages: usize,
    pub tables: usize,
    pub protocols: usize,
    pub grub_entry: u64,
    pub grub_steps: usize,
    pub maps: usize,
    pub map_accepted: bool,
    pub grub_heap_pages: u64,
    pub clock_scale: u32,
    pub modules: usize,
    pub module_steps: usize,
    pub console_output: String,
    pub disc_reads: usize,
    pub disc_bytes: usize,
    pub partition_reads: usize,
    pub cfg_sectors: u8,
    pub kernel_sectors: usize,
    pub initrd_sectors: usize,
    pub verified_kernel: Option<u64>,
    pub initrd_loader: Option<u64>,
    pub initrd_calls: usize,
    pub load_status: Option<u64>,
    pub load_size: Option<u64>,
    pub verified_initrd: Option<u64>,
    pub failed_pages: Option<(u64, u64)>,
    pub initrd_located: bool,
    pub stub_entry: u64,
    pub stub_steps: usize,
    pub stub_handle: u64,
    pub exit_map_key: Option<u64>,
    pub linux_entry: Option<u64>,
    pub boot_params: Option<u64>,
}
#[derive(Clone, Copy)]
enum Checkpoint {
    Address(u64),
    GrubRva(u64),
    Console,
    Menu,
    KernelRead,
    InitrdRead,
    ExitBootServices,
    Handoff,
    Live,
    Loader,
    Stub,
}

const INITIALIZED: u64 = BASE + 0x27560;
const RETURN: u64 = 0x1f000;
impl BootMedia {
    /// Run only the hash-checked shim in the same isolated CPU as direct Linux.
    pub fn initialize_shim(&self) -> std::io::Result<Startup> {
        self.run_to(INITIALIZED, firmware::Services::new())
    }

    /// Continue until the pinned shim returns or a missing operation stops execution.
    pub fn trace_shim(&self) -> std::io::Result<Startup> {
        self.run_to(RETURN, firmware::Services::new())
    }

    /// Keep nonvolatile shim variables in a trusted, dedicated 0700 guest directory.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub fn trace_shim_with_store(&self, dir: &std::path::Path) -> std::io::Result<Startup> {
        self.run_to(RETURN, firmware::Services::with_store(dir)?)
    }

    /// Stop after the original GRUB has saved both EFI arguments and called its main routine.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub fn start_grub_with_store(&self, dir: &std::path::Path) -> std::io::Result<Startup> {
        self.run_until(
            Checkpoint::GrubRva(0x8e92),
            firmware::Services::with_store(dir)?,
        )
    }

    /// Check the first memory map and GRUB's return from heap initialization.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub fn grub_heap_with_store(&self, dir: &std::path::Path) -> std::io::Result<Startup> {
        self.run_until(
            Checkpoint::GrubRva(0x640e),
            firmware::Services::with_store(dir)?,
        )
    }

    /// Stop at the end of the embedded object loop, before GRUB opens the live medium.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub fn grub_modules_with_store(&self, dir: &std::path::Path) -> std::io::Result<Startup> {
        self.run_until(
            Checkpoint::GrubRva(0x9007),
            firmware::Services::with_store(dir)?,
        )
    }

    /// Run a fixed read-only query through the guest's own GRUB command interpreter.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub fn grub_console_with_store(&self, dir: &std::path::Path) -> std::io::Result<Startup> {
        self.run_until(Checkpoint::Console, firmware::Services::with_store(dir)?)
    }

    /// Require the original medium, both configuration sectors and the guest's menu.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub fn grub_menu_with_store(&self, dir: &std::path::Path) -> std::io::Result<Startup> {
        if self.iso.is_none() {
            return Err(std::io::Error::other("EFI requires full ISO"));
        }
        self.run_until(Checkpoint::Menu, firmware::Services::with_store(dir)?)
    }

    /// Select the live entry and stop after delivery of all vmlinuz sectors.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub fn grub_kernel_with_store(&self, dir: &std::path::Path) -> std::io::Result<Startup> {
        if self.iso.is_none() {
            return Err(std::io::Error::other("EFI requires full ISO"));
        }
        self.run_until(Checkpoint::KernelRead, firmware::Services::with_store(dir)?)
    }
    /// Stop after GRUB registers its EFI LoadFile2 callback for Linux.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub fn grub_loader_with_store(&self, dir: &std::path::Path) -> std::io::Result<Startup> {
        if self.iso.is_none() {
            return Err(std::io::Error::other("EFI requires full ISO"));
        }
        self.run_until(Checkpoint::Loader, firmware::Services::with_store(dir)?)
    }

    /// Require the first call made by the Linux EFI stub loaded by GRUB.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub fn grub_stub_with_store(&self, dir: &std::path::Path) -> std::io::Result<Startup> {
        if self.iso.is_none() {
            return Err(std::io::Error::other("EFI requires full ISO"));
        }
        self.run_until(Checkpoint::Stub, firmware::Services::with_store(dir)?)
    }

    /// Verify both complete images after Linux receives the initrd from GRUB.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub fn grub_initrd_with_store(&self, dir: &std::path::Path) -> std::io::Result<Startup> {
        if self.iso.is_none() {
            return Err(std::io::Error::other("EFI requires full ISO"));
        }
        self.run_until(Checkpoint::InitrdRead, firmware::Services::with_store(dir)?)
    }

    /// Follow Linux through its successful return from ExitBootServices.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub fn grub_exit_with_store(&self, dir: &std::path::Path) -> std::io::Result<Startup> {
        if self.iso.is_none() {
            return Err(std::io::Error::other("EFI requires full ISO"));
        }
        self.run_until(
            Checkpoint::ExitBootServices,
            firmware::Services::with_store(dir)?,
        )
    }

    /// Let the pinned EFI stub jump to the decompressed Linux ELF entry.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub fn grub_handoff_with_store(&self, dir: &std::path::Path) -> std::io::Result<Startup> {
        if self.iso.is_none() {
            return Err(std::io::Error::other("EFI requires full ISO"));
        }
        self.run_until(Checkpoint::Handoff, firmware::Services::with_store(dir)?)
    }

    /// Boot the original Live filesystem through GRUB's serial diagnostic path.
    #[cfg(all(
        any(target_os = "linux", target_os = "android"),
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    pub fn grub_live_with_store(&self, dir: &std::path::Path) -> std::io::Result<Startup> {
        self.run_until(Checkpoint::Live, firmware::Services::with_store(dir)?)
    }

    fn run_to<'a>(&'a self, stop: u64, fw: firmware::Services<'a>) -> std::io::Result<Startup> {
        self.run_until(Checkpoint::Address(stop), fw)
    }

    fn run_until<'a>(
        &'a self,
        target: Checkpoint,
        mut fw: firmware::Services<'a>,
    ) -> std::io::Result<Startup> {
        let mut code = 0..0;
        let mut modules = modules::Modules::default();
        let mut stop = match target {
            Checkpoint::Address(addr) => addr,
            Checkpoint::GrubRva(_)
            | Checkpoint::Console
            | Checkpoint::Menu
            | Checkpoint::KernelRead
            | Checkpoint::InitrdRead
            | Checkpoint::ExitBootServices
            | Checkpoint::Handoff
            | Checkpoint::Live
            | Checkpoint::Loader
            | Checkpoint::Stub => RETURN,
        };
        let loader = matches!(target, Checkpoint::Loader);
        let stub_only = matches!(target, Checkpoint::Stub);
        let mut kernel_code = 0..0;
        let mut stub_return = 0;
        let mut load_return = 0;
        let mut size_ptr = 0;
        let mut buffer = 0;
        let mount_live = matches!(target, Checkpoint::Live);
        let handoff = mount_live || matches!(target, Checkpoint::Handoff);
        let mut commands = [
            "linux /live/vmlinuz-7.2.11+parrot7.1-amd64 boot=live hostname=parrot components noautomount noeject console=ttyS0 earlyprintk=serial nokaslr rootfstype=ramfs break=bottom",
            "initrd /live/initrd.img-7.2.11+parrot7.1-amd64",
            "boot",
        ].into_iter();
        let exit = handoff || matches!(target, Checkpoint::ExitBootServices);
        let live = exit || matches!(target, Checkpoint::InitrdRead);
        let initrd = stub_only || live || loader;
        let boot = initrd || matches!(target, Checkpoint::KernelRead);
        let limit = if live {
            6_000_000_000u64
        } else if initrd {
            4_000_000_000
        } else {
            900_000_000
        };
        // Linux needs 58,230 contiguous pages for the initrd after kernel relocation.
        let ram = if live {
            crate::linux::LIVE_RAM
        } else if boot {
            512 << 20
        } else {
            64 << 20
        };
        let mut m = load_with_ram(self, ram)
            .map_err(|e| std::io::Error::other(format!("EFI load {e:?}")))?;
        fw.mount(&mut m, self)?;
        if mount_live {
            m.baseline = true;
        }
        let mut report = Startup::default();
        let mut submitted = false;
        let mut delivered = false;
        let mut checked_kernel = false;
        let mut loaded_modules = false;
        let mut t = Translator::for_dispatch();
        m.ram
            .write(SP, &RETURN.to_le_bytes())
            .map_err(|_| std::io::Error::other("EFI stack"))?;
        while m.rip != stop {
            report.rip = m.rip;
            report.outstanding = fw.outstanding();
            let pc = m.rip;
            if fw.expired(m.cycles) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    format!("EFI watchdog {report:?}"),
                ));
            }
            if report.steps as u64 >= limit {
                return Err(std::io::Error::other(format!(
                    "EFI limit {report:?} screen={:?}",
                    fw.screen.text()
                )));
            }
            if code.is_empty() && pc >= 8 << 20 && report.grub_bytes == self.grubx64().len() {
                code = grub::admit(&m, self)
                    .map_err(|e| std::io::Error::other(format!("GRUB entry {e:?} {report:?}")))?;
                modules = modules::Modules::index(self)
                    .map_err(|e| std::io::Error::other(format!("GRUB modules {e:?}")))?;
                report.grub_entry = pc;
                if let Checkpoint::GrubRva(rva) = target {
                    stop = pc - 0x1000 + rva;
                }
            }
            let in_grub = code.contains(&pc);
            if in_grub && pc == code.start + (0x6d54 - 0x1000) {
                report.map_accepted = report.maps > 0 && m.frame.gpr[RAX] as u32 == 1;
            }
            // GRUB clears the module base at RVA 0x941d before entering its shell.
            if in_grub && pc == code.start + (0x9007 - 0x1000) {
                let base = code.start - 0x1000;
                loaded_modules = report.modules == 100
                    && report.module_steps > 0
                    && m.ram.word(base + 0x1d1e8) == Ok(base + 0x1f000);
            }
            // At this return point the guest has resolved the ELF and has
            // yet to load the module's init pointer into RAX.
            if in_grub && pc == code.start + (0x4940 - 0x1000) && m.frame.gpr[RAX] != 0 {
                modules
                    .register(&m, code.start - 0x1000, m.frame.gpr[RAX])
                    .map_err(|e| std::io::Error::other(format!("GRUB link {e:?} {report:?}")))?;
                report.modules += 1;
            }
            let in_module = !in_grub && pc >= 8 << 20 && modules.contains(pc);
            if !in_grub
                && !in_module
                && pc >= 8 << 20
                && kernel_code.is_empty()
                && report.initrd_loader.is_some()
            {
                let caller = m.ram.word(m.frame.gpr[RSP]).unwrap_or(0);
                if !modules.contains(caller) {
                    return Err(std::io::Error::other(format!(
                        "invalid stub caller {caller:#x} {report:?}"
                    )));
                }
                kernel_code =
                    stub::admit(&m, report.verified_kernel.unwrap_or(0)).map_err(|e| {
                        std::io::Error::other(format!(
                            "Linux stub {e:?} image={:#x} table={:#x} {report:?}",
                            m.frame.gpr[RCX], m.frame.gpr[RDX]
                        ))
                    })?;
                stub_return = caller;
                report.stub_entry = pc;
                report.stub_handle = m.frame.gpr[RCX];
            }
            if in_module && report.initrd_loader == Some(pc) && report.initrd_located {
                report.initrd_calls += 1;
                load_return = m
                    .ram
                    .word(m.frame.gpr[RSP])
                    .map_err(|_| std::io::Error::other("invalid LoadFile2 stack"))?;
                size_ptr = m.frame.gpr[prisma_runtime::executor::gpr::R9];
                buffer = m.frame.gpr[RSP]
                    .checked_add(40)
                    .and_then(|p| m.ram.word(p).ok())
                    .ok_or_else(|| std::io::Error::other("invalid LoadFile2 buffer argument"))?;
            }
            let in_stub = kernel_code.contains(&pc);
            // Linux reports the firmware status here before returning to GRUB,
            // which clears the screen on the way back to its menu.
            if exit && in_stub && pc == report.stub_entry - 0x13 {
                return Err(std::io::Error::other(format!(
                    "Linux EFI exit failed status={:#x} {report:?} screen={:?}",
                    m.frame.gpr[prisma_runtime::executor::gpr::RBX],
                    fw.screen.text()
                )));
            }
            if in_stub && pc == load_return {
                report.load_status = Some(m.frame.gpr[RAX]);
                report.load_size = m.ram.word(size_ptr).ok();
                load_return = 0;
                if live && m.frame.gpr[RAX] == 0 {
                    if !fw
                        .optical
                        .as_ref()
                        .is_some_and(|d| d.kernel_read() && d.initrd_read())
                        || report.load_size != Some(crate::linux::INITRD_SIZE as u64)
                        || !stub::initrd_matches(&m, buffer)
                    {
                        return Err(std::io::Error::other(format!(
                            "Linux initrd mismatch {report:?}"
                        )));
                    }
                    report.verified_initrd = Some(buffer);
                    if !exit {
                        report.console_output = fw.screen.text();
                        stop = pc;
                        delivered = true;
                        break;
                    }
                }
            }
            if in_module && pc == stub_return && report.stub_steps > 0 {
                return Err(std::io::Error::other(format!(
                    "Linux EFI returned {:#x} {report:?} screen={:?}",
                    m.frame.gpr[RAX],
                    fw.screen.text()
                )));
            }
            if stub_only && in_stub && report.stub_steps == 7 {
                if !stub::first_call(&m, report.stub_entry, report.stub_handle) {
                    return Err(std::io::Error::other(format!(
                        "Linux EFI first call {report:?}"
                    )));
                }
                stop = pc;
                delivered = true;
                break;
            }
            if !in_stub && !in_grub && !in_module && !(BASE + 0x25000..BASE + 0x88abb).contains(&pc)
            {
                if pc == firmware::READ_KEY && fw.keyboard.empty() {
                    let screen = fw.screen.text();
                    if live
                        && submitted
                        && report.stub_steps > 0
                        && screen.contains("Try / Install")
                    {
                        return Err(std::io::Error::other(format!(
                            "Linux returned to GRUB {report:?} screen={screen:?}"
                        )));
                    }
                    if (matches!(target, Checkpoint::Menu) || boot && !submitted)
                        && report.cfg_sectors == 3
                        && screen.contains("*Try / Install")
                        && screen.contains("Advanced Modes")
                    {
                        if boot {
                            if report.kernel_sectors != 0 {
                                return Err(std::io::Error::other(
                                    "unexpected kernel read before menu",
                                ));
                            }
                            if mount_live {
                                fw.keyboard.command_line()?;
                            } else {
                                fw.keyboard.enter()?;
                            }
                            submitted = true;
                        } else {
                            report.console_output = screen;
                            stop = pc;
                            break;
                        }
                    }
                    if initrd && submitted && screen.contains("Press any key to continue") {
                        return Err(std::io::Error::other(format!(
                            "GRUB halted {report:?} screen={screen:?}"
                        )));
                    }
                    if screen.ends_with("grub>") {
                        if mount_live && submitted {
                            let command = commands.next().ok_or_else(|| {
                                std::io::Error::other(format!("GRUB returned to prompt {screen:?}"))
                            })?;
                            fw.keyboard.submit(command)?;
                        } else if !matches!(target, Checkpoint::Console) {
                            return Err(std::io::Error::new(
                                std::io::ErrorKind::WouldBlock,
                                format!("EFI awaiting input {report:?} screen={screen:?}"),
                            ));
                        } else if submitted {
                            report.console_output = screen;
                            stop = pc;
                            break;
                        } else {
                            fw.keyboard.submit("echo $grub_cpu $grub_platform")?;
                            submitted = true;
                        }
                    }
                }
                fw.dispatch(&mut m).map_err(|e| {
                    std::io::Error::other(format!(
                        "EFI dispatch {e:?} {report:?} screen={:?} return={:#x}",
                        fw.screen.text(),
                        m.ram.word(m.frame.gpr[RSP]).unwrap_or(0)
                    ))
                })?;
                if matches!(
                    pc,
                    firmware::ALLOCATE_PAGES | firmware::FREE_PAGES | firmware::INSTALL_TABLE
                ) {
                    (report.pages, report.tables) = fw.usage();
                }
                if pc == firmware::EXIT_BOOT_SERVICES && m.frame.gpr[RAX] == 0 {
                    let ret = m.ram.word(m.frame.gpr[RSP]).unwrap_or(0);
                    if !exit
                        || report.verified_initrd.is_none()
                        || !kernel_code.contains(&ret)
                        || m.frame.gpr[RCX] != report.stub_handle
                    {
                        return Err(std::io::Error::other(format!(
                            "unexpected EFI exit {ret:#x} {report:?}"
                        )));
                    }
                    report.exit_map_key = Some(m.frame.gpr[RDX]);
                    report.console_output = fw.screen.text();
                    // Execute the firmware RET through the guest CPU before declaring success.
                    if !handoff {
                        stop = ret;
                        delivered = true;
                    }
                }
                if initrd && submitted && pc == firmware::ADD_PROTOCOLS {
                    report.verified_kernel = grub::kernel_in_ram(&m);
                    if m.frame.gpr[RAX] != 0 {
                        return Err(std::io::Error::other(format!(
                            "GRUB protocol install {:#x} {report:?}",
                            m.frame.gpr[RAX]
                        )));
                    }
                    let entry = fw
                        .initrd_loader(&mut m)
                        .map_err(|_| std::io::Error::other("invalid initrd loader"))?;
                    if let Some(callback) = entry {
                        if !modules.contains(callback) {
                            return Err(std::io::Error::other(format!(
                                "GRUB callback outside linked code {callback:#x} {report:?}"
                            )));
                        }
                        report.initrd_loader = Some(callback);
                    }
                }
                if pc == firmware::ALLOCATE_PAGES && m.frame.gpr[RAX] != 0 {
                    report.failed_pages = Some((
                        m.frame.gpr[prisma_runtime::executor::gpr::R8],
                        m.frame.gpr[RAX],
                    ));
                }
                report.protocols = fw.installed();
                if pc == firmware::LOCATE_DEVICE_PATH && m.frame.gpr[RAX] == 0 {
                    report.initrd_located = true;
                }
                if let Some(d) = &fw.optical {
                    report.disc_reads = d.reads;
                    report.cfg_sectors = d.cfg_sectors;
                    report.disc_bytes = d.bytes;
                    report.partition_reads = d.partition_reads;
                    (report.kernel_sectors, report.initrd_sectors) = d.coverage();
                    if initrd
                        && d.kernel_read()
                        && !checked_kernel
                        && report.initrd_calls > 1
                        && report.verified_kernel.is_none()
                    {
                        report.verified_kernel = grub::kernel_in_ram(&m);
                        checked_kernel = true;
                    }
                    if boot
                        && submitted
                        && d.kernel_read()
                        && (!initrd || loader && report.initrd_loader.is_some())
                    {
                        if initrd && report.verified_kernel.is_none() {
                            report.verified_kernel = grub::kernel_in_ram(&m);
                        }
                        report.console_output = fw.screen.text();
                        stop = pc;
                        delivered = true;
                        break;
                    }
                }
                if let Some(f) = &fw.files {
                    report.opens = f.opens;
                    report.missing = f.missing;
                    report.file_bytes = f.bytes;
                    report.grub_bytes = f.grub_bytes;
                }
                match pc {
                    firmware::SET_VARIABLE => report.updates += usize::from(m.frame.gpr[RAX] == 0),
                    firmware::GET_VARIABLE => {
                        report.variables += 1;
                        report.found += usize::from(m.frame.gpr[RAX] == 0);
                    }
                    firmware::ALLOCATE_POOL => {
                        report.allocations += usize::from(m.frame.gpr[RAX] == 0)
                    }
                    firmware::FREE_POOL => report.releases += usize::from(m.frame.gpr[RAX] == 0),
                    // The pinned GRUB heap uses AllocateAddress and EfiLoaderCode.
                    firmware::ALLOCATE_PAGES
                        if report.map_accepted
                            && m.frame.gpr[RAX] == 0
                            && m.frame.gpr[RCX] as u32 == 2
                            && m.frame.gpr[RDX] as u32 == 1 =>
                    {
                        report.grub_heap_pages += m.frame.gpr[prisma_runtime::executor::gpr::R8];
                    }
                    firmware::GET_MAP => report.maps += usize::from(m.frame.gpr[RAX] == 0),
                    firmware::LOCATE_HANDLE | firmware::LOCATE_BUFFER => report.lookups += 1,
                    _ => {}
                }
            }
            match m.step(&mut t) {
                Ok(Step::Translated) => report.jit += 1,
                Ok(Step::System) => {}
                other => {
                    return Err(std::io::Error::other(format!(
                        "EFI step {other:?} {report:?} pc={pc:#x} screen={:?}",
                        fw.screen.text()
                    )))
                }
            }
            report.steps += 1;
            report.grub_steps += usize::from(in_grub);
            report.module_steps += usize::from(in_module);
            report.stub_steps += usize::from(in_stub);
            // Final indirect jump at RVA 0xd9c060 in the pinned vmlinuz.
            if handoff && in_stub && report.exit_map_key.is_some() && pc == report.stub_entry - 0x1f
            {
                let entry = m.rip;
                let params = stub::check_handoff(&mut m, buffer).map_err(|e| {
                    std::io::Error::other(format!(
                        "Linux entry {e:?} rip={entry:#x} params={:#x} {report:?}",
                        m.frame.gpr[prisma_runtime::executor::gpr::RSI]
                    ))
                })?;
                report.linux_entry = Some(entry);
                report.boot_params = Some(params);
                match m.step(&mut t) {
                    Ok(Step::Translated) => report.jit += 1,
                    Ok(Step::System) => {}
                    other => {
                        return Err(std::io::Error::other(format!(
                            "Linux first step {other:?} {report:?}"
                        )))
                    }
                }
                report.steps += 1;
                if m.rip != entry + 3 || m.frame.gpr[prisma_runtime::executor::gpr::R15] != params {
                    return Err(std::io::Error::other(format!("Linux entry MOV {report:?}")));
                }
                stop = m.rip;
                delivered = true;
                break;
            }
        }
        if matches!(target, Checkpoint::Console) {
            let output = &report.console_output;
            if !loaded_modules
                || report.modules != 100
                || !submitted
                || !output.lines().any(|l| l.trim() == "x86_64 efi")
                || !output.ends_with("grub>")
            {
                return Err(std::io::Error::other(format!("GRUB command {report:?}")));
            }
        }
        if matches!(target, Checkpoint::Menu)
            && (!loaded_modules || report.console_output.is_empty())
        {
            return Err(std::io::Error::other(format!("GRUB menu {report:?}")));
        }
        if boot
            && (!loaded_modules
                || !delivered
                || exit && report.exit_map_key.is_none()
                || report.cfg_sectors != 3
                || initrd && report.verified_kernel.is_none())
        {
            return Err(std::io::Error::other(format!(
                "GRUB kernel read {report:?}"
            )));
        }
        let checks = match target {
            Checkpoint::Console
            | Checkpoint::Menu
            | Checkpoint::KernelRead
            | Checkpoint::InitrdRead
            | Checkpoint::ExitBootServices
            | Checkpoint::Handoff
            | Checkpoint::Live
            | Checkpoint::Loader
            | Checkpoint::Stub => Checkpoint::GrubRva(0x9007),
            other => other,
        };
        if let Checkpoint::GrubRva(rva) = checks {
            let base = report.grub_entry.saturating_sub(0x1000);
            if matches!(rva, 0x8eb9 | 0x9007) {
                report.clock_scale = u32::from_le_bytes(
                    m.ram
                        .read(base + 0x1dea0)
                        .map_err(|_| std::io::Error::other("GRUB clock"))?,
                );
            }
            let module_base = if matches!(
                target,
                Checkpoint::Console
                    | Checkpoint::Menu
                    | Checkpoint::KernelRead
                    | Checkpoint::InitrdRead
                    | Checkpoint::ExitBootServices
                    | Checkpoint::Handoff
                    | Checkpoint::Live
                    | Checkpoint::Loader
                    | Checkpoint::Stub
            ) {
                0
            } else {
                base + 0x1f000
            };
            if report.grub_steps == 0
                || m.ram.word(base + 0x1d1d0) != Ok(HANDLE)
                || m.ram.word(base + 0x1d1c8) != Ok(TABLE)
                || rva == 0x8e92 && m.ram.word(m.frame.gpr[RSP]) != Ok(base + 0x1017)
                || matches!(rva, 0x8eb9 | 0x9007) && report.clock_scale == 0
                || rva == 0x9007 && (report.module_steps == 0 || report.modules != 100)
                || matches!(rva, 0x640e | 0x8eb9 | 0x9007)
                    && (!report.map_accepted
                        || report.grub_heap_pages < 8192
                        || report.pages < 8192
                        || m.ram.word(base + 0x1d1e8) != Ok(module_base))
            {
                return Err(std::io::Error::other(format!("GRUB handoff {report:?}")));
            }
        }
        // The pinned start_image stores length at RSP and buffer at RSP+40.
        #[cfg(test)]
        if stop == BASE + 0x25c9d {
            let sp = m.frame.gpr[RSP];
            assert_eq!(m.frame.gpr[RAX], 0);
            assert_eq!(
                m.ram.read::<4>(sp),
                Ok((self.grubx64().len() as u32).to_le_bytes())
            );
            let ptr = m.ram.word(sp + 40).unwrap();
            assert!(m.ram.region(ptr, self.grubx64().len()).unwrap() == self.grubx64());
        }
        report.rip = m.rip;
        report.outstanding = fw.outstanding();
        if stop == RETURN && (m.frame.gpr[RSP] != SP + 8 || m.frame.gpr[RAX] != 0) {
            return Err(std::io::Error::other(format!(
                "EFI returned {:#x} {report:?}",
                m.frame.gpr[RAX]
            )));
        }
        if stop == INITIALIZED && report.outstanding != 0 {
            return Err(std::io::Error::other(format!(
                "EFI pool still in use {report:?}"
            )));
        }
        #[cfg(all(
            any(target_os = "linux", target_os = "android"),
            any(target_arch = "x86_64", target_arch = "aarch64")
        ))]
        if mount_live {
            if report.linux_entry.is_none() || commands.len() != 0 {
                return Err(std::io::Error::other("incomplete Live handoff"));
            }
            m.efi_runtime = Some(fw.into_runtime(&m)?);
            drop(t);
            let disk = self.live_disk()?;
            println!("GRUB Linux {report:?} ISO sectors={}", disk.sectors());
            m.pci.disk = Some(crate::virtio::Device::new(disk));
            crate::linux::parrot_lab::run_live(m)?;
        }
        Ok(report)
    }
}

#[test]
fn verified_lab_image_efi_shim_initializes_library() {
    let Some(media) = fixture() else { return };
    let report = media.initialize_shim().unwrap();
    println!("shim {report:?}");
    assert_eq!(report.rip, INITIALIZED);
    assert_eq!((report.variables, report.found), (2, 1));
    assert!(report.allocations > 0);
    assert_eq!(report.allocations, report.releases);
    assert_eq!(report.lookups, 1);
    #[cfg(target_arch = "aarch64")]
    assert!(report.jit > 0);
}

#[test]
fn verified_lab_image_efi_shim_formats_boot_diagnostics() {
    let Some(media) = fixture() else { return };
    // Enter the first policy update only after the shim has formatted its own log.
    let report = media
        .run_to(BASE + 0x27644, firmware::Services::new())
        .unwrap();
    assert_eq!(report.rip, BASE + 0x27644);
    assert!(report.steps > 48_317);
    assert_eq!(report.allocations - report.releases, report.outstanding);
    println!("shim before variable update {report:?}");
}

#[test]
#[cfg(all(
    any(target_os = "linux", target_os = "android"),
    any(target_arch = "aarch64", target_arch = "x86_64")
))]
fn verified_lab_image_efi_shim_reopens_its_private_variables() {
    use std::{fs, os::unix::fs::PermissionsExt};
    let Some(media) = fixture() else { return };
    let dir = crate::block::tests::Sandbox::new();
    fs::set_permissions(&dir.0, fs::Permissions::from_mode(0o700)).unwrap();
    let boot = || {
        media
            .run_to(
                BASE + 0x2794e,
                firmware::Services::with_store(&dir.0).unwrap(),
            )
            .unwrap()
    };
    let first = boot();
    let file = dir.0.join("prisma-efi.vars");
    let saved = fs::read(&file).unwrap();
    assert!(saved.len() > 40);
    let second = boot();
    println!("shim boot1 {first:?} boot2 {second:?}");
    assert_eq!(first.rip, second.rip);
    assert!(first.updates > 0 && second.found > first.found);
    assert_eq!(fs::read(file).unwrap(), saved);
    #[cfg(target_arch = "aarch64")]
    assert!(first.jit > 0 && second.jit > 0);
}

// This checkpoint exercises millions of guest instructions. Use the release
// harness with the verified ISO (or its exact EFI partition on Android).
#[cfg(all(not(debug_assertions), any(target_os = "linux", target_os = "android")))]
#[test]
fn verified_lab_image_efi_shim_reads_original_grub() {
    use std::{fs, os::unix::fs::PermissionsExt};
    let Some(media) = fixture() else { return };
    let dir = crate::block::tests::Sandbox::new();
    fs::set_permissions(&dir.0, fs::Permissions::from_mode(0o700)).unwrap();
    let report = media
        .run_to(
            BASE + 0x25c9d,
            firmware::Services::with_store(&dir.0).unwrap(),
        )
        .unwrap();
    println!("shim read_image {report:?}");
    assert_eq!(report.grub_bytes, media.grubx64().len());
    assert_eq!(report.protocols, 2);
    assert_eq!(report.tables, 1);
    assert!(report.pages > 0);
    assert_eq!(report.allocations - report.releases, report.outstanding);
    #[cfg(target_arch = "aarch64")]
    assert!(report.jit > 0);
}
