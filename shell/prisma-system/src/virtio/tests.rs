use super::*;
use crate::{block::tests::Sandbox, events::Machine};
use Width::*;

const BASE: u64 = 0x1000;
const BAR: u16 = 0xc000;
const STATUS: u64 = 0x5000;

fn board(dir: &Sandbox) -> Machine {
    let mut m = Machine::new(0x10000);
    m.pci.disk = Some(Device::new(Disk::create(&dir.0, 8, 4096).unwrap()));
    m
}
fn out(m: &mut Machine, port: u16, width: Width, v: u32) {
    m.frame.gpr[0] = v.into();
    m.port(port, width, true).unwrap();
}
fn input(m: &mut Machine, port: u16, width: Width) -> u32 {
    m.port(port, width, false).unwrap();
    m.frame.gpr[0] as u32 & width.mask()
}
fn config(m: &mut Machine, addr: u32) {
    out(m, 0xcf8, Dword, 0x80000000 | addr);
}
fn start(m: &mut Machine) {
    config(m, 0x804);
    out(m, 0xcfc, Word, 5);
    out(m, BAR + 18, Byte, 1);
    out(m, BAR + 18, Byte, 3);
    out(m, BAR + 4, Dword, SEG_MAX | FLUSH);
    out(m, BAR + 8, Dword, 1);
    out(m, BAR + 18, Byte, 7);
    out(m, 0x21, Byte, 0xfb);
    out(m, 0xa1, Byte, 0xf7);
}
fn desc(ram: &mut Ram, id: u16, addr: u64, len: u32, flags: u16, next: u16) {
    let at = BASE + 16 * u64::from(id);
    ram.write(at, &addr.to_le_bytes()).unwrap();
    ram.write(at + 8, &len.to_le_bytes()).unwrap();
    ram.write(at + 12, &flags.to_le_bytes()).unwrap();
    ram.write(at + 14, &next.to_le_bytes()).unwrap();
}
fn submit(m: &mut Machine, op: u32, sector: u64) {
    let ram = &mut m.ram;
    ram.write(0x3000, &op.to_le_bytes()).unwrap();
    ram.write(0x3008, &sector.to_le_bytes()).unwrap();
    ram.write(STATUS, &[0xff]).unwrap();
    desc(ram, 0, 0x3000, 16, 1, if op == 4 { 3 } else { 1 });
    let flags = if op == 0 { 3 } else { 1 };
    desc(ram, 1, 0x3600, 256, flags, 2);
    desc(ram, 2, 0x3400, 256, flags, 3);
    desc(ram, 3, STATUS, 1, 2, 0);
    let idx = short(ram, BASE + AVAIL + 2).unwrap().wrapping_add(1);
    ram.write(BASE + AVAIL + 2, &idx.to_le_bytes()).unwrap();
}
fn kick(m: &mut Machine) -> Result<()> {
    m.frame.gpr[0] = 0;
    m.port(BAR + 16, Word, true)
}

#[test]
fn enumeration_sizing_lane_merges_and_reset_are_local() {
    let dir = Sandbox::new();
    let mut m = board(&dir);
    config(&mut m, 8);
    assert_eq!(input(&mut m, 0xcfe, Word), 0x600);
    config(&mut m, 0x800);
    assert_eq!(input(&mut m, 0xcfc, Dword), 0x10011af4);
    config(&mut m, 0x900);
    assert_eq!(input(&mut m, 0xcfc, Dword), u32::MAX);
    config(&mut m, 0x810);
    out(&mut m, 0xcfc, Dword, u32::MAX);
    assert_eq!(input(&mut m, 0xcfc, Dword), 0xffff_ffc1);
    out(&mut m, 0xcfc, Dword, 0xc000);
    assert_eq!(input(&mut m, 0xcfd, Byte), 0xc0);
    assert_eq!(m.port(BAR, Dword, false), Err(Error::Port(BAR)));
    start(&mut m);
    assert_eq!(input(&mut m, BAR, Dword), SEG_MAX | FLUSH);
    assert_eq!(input(&mut m, BAR + 20, Dword), 8);
    assert_eq!(input(&mut m, BAR + 32, Dword), 126);
    assert_eq!(input(&mut m, BAR + 12, Word), 128);
    out(&mut m, BAR + 14, Word, 1);
    assert_eq!(input(&mut m, BAR + 12, Word), 0);
    out(&mut m, BAR + 18, Byte, 0);
    assert_eq!(input(&mut m, BAR + 8, Dword), 0);
    assert_eq!(kick(&mut m), Err(Error::Port(BAR + 16)));
    m.frame.gpr[0] = u32::MAX.into();
    assert_eq!(m.port(BAR + 8, Dword, true), Err(Error::Address));
    assert_eq!(input(&mut m, BAR + 8, Dword), 0);
}

#[test]
fn split_write_flush_and_read_survive_close_and_latch_irq11() {
    let dir = Sandbox::new();
    let mut m = board(&dir);
    start(&mut m);
    m.ram.write(0x3600, &[1; 256]).unwrap();
    m.ram.write(0x3400, &[2; 256]).unwrap();
    submit(&mut m, 1, 7);
    kick(&mut m).unwrap();
    assert_eq!(m.ram.read(STATUS), Ok([0]));
    assert_eq!(short(&m.ram, BASE + USED + 2), Ok(1));
    assert_eq!(m.ram.word(BASE + USED + 4), Ok(1 << 32));
    assert_eq!(m.pics.acknowledge(), Some(0x73));
    assert_eq!(input(&mut m, BAR + 19, Byte), 1);
    assert_eq!(input(&mut m, BAR + 19, Byte), 0);
    submit(&mut m, 4, 0);
    kick(&mut m).unwrap();
    assert_eq!(m.ram.read(STATUS), Ok([0]));
    m.pci.disk.take().unwrap().close().unwrap();
    let mut m = Machine::new(0x10000);
    m.pci.disk = Some(Device::new(Disk::reopen(&dir.0, 4096).unwrap()));
    start(&mut m);
    submit(&mut m, 0, 7);
    kick(&mut m).unwrap();
    assert_eq!(m.ram.read(STATUS), Ok([0]));
    assert_eq!(m.ram.read(0x3600), Ok([1; 256]));
    assert_eq!(m.ram.read(0x3400), Ok([2; 256]));
    assert_eq!(m.ram.word(BASE + USED + 4), Ok(513 << 32));
}

#[test]
fn invalid_chains_never_touch_status_used_ring_or_disk() {
    let dir = Sandbox::new();
    let mut m = board(&dir);
    start(&mut m);
    m.ram.write(0x3600, &[0xaa; 256]).unwrap();
    submit(&mut m, 1, 1);
    for (addr, len, flags, next) in [
        (0x3400, 256, 1, 0),
        (0x3400, 256, 1, N),
        (0x3400, 256, 5, 3),
        (BASE + USED, 256, 1, 3),
        (0x3601, 256, 1, 3),
        (0x3400, 256, 3, 3),
        (0x3400, 0, 1, 3),
        (0x3400, u32::MAX, 1, 3),
        (0x3400, 256, 0, 3),
        (STATUS, 256, 1, 3),
        (0x3400, 256, 1, 2),
        (0x3000, 256, 1, 3),
    ] {
        desc(&mut m.ram, 2, addr, len, flags, next);
        assert_eq!(kick(&mut m), Err(Error::Descriptor));
    }
    for addr in [0xff80, u64::MAX] {
        desc(&mut m.ram, 2, addr, 256, 1, 3);
        assert_eq!(kick(&mut m), Err(Error::Address));
    }
    assert_eq!(short(&m.ram, BASE + USED + 2), Ok(0));
    assert_eq!(m.ram.read(STATUS), Ok([0xff]));
    assert_eq!(m.pics.acknowledge(), None);
    let mut bytes = [0xff; 512];
    m.pci
        .disk
        .as_ref()
        .unwrap()
        .disk
        .read(1, &mut bytes)
        .unwrap();
    assert_eq!(bytes, [0; 512]);
}

#[test]
fn wraps_indices_suppresses_interrupts_and_reports_ioerr_or_unsupported() {
    let dir = Sandbox::new();
    let mut m = board(&dir);
    start(&mut m);
    m.pci.disk.as_mut().unwrap().queue.next = u16::MAX;
    m.ram.write(BASE + USED + 2, &[255; 2]).unwrap();
    m.ram.write(BASE + AVAIL, &[1, 0, 255, 255]).unwrap();
    submit(&mut m, 0, u64::MAX);
    kick(&mut m).unwrap();
    assert_eq!(short(&m.ram, BASE + USED + 2), Ok(0));
    assert_eq!(m.ram.read(STATUS), Ok([1]));
    assert_eq!(input(&mut m, BAR + 19, Byte), 0);
    m.ram.write(BASE + AVAIL, &[0]).unwrap();
    out(&mut m, 0xcfd, Byte, 4);
    submit(&mut m, 17, 0);
    kick(&mut m).unwrap();
    assert_eq!(m.ram.read(STATUS), Ok([2]));
    assert_eq!(m.pics.acknowledge(), None);
    out(&mut m, 0xcfd, Byte, 0);
    assert_eq!(m.pics.acknowledge(), Some(0x73));
    m.ram
        .write(BASE + AVAIL + 2, &(N + 2).to_le_bytes())
        .unwrap();
    assert_eq!(kick(&mut m), Err(Error::Descriptor));
}

#[test]
fn verified_lab_image_efi_live_iso_survives_firmware_drop_and_rejects_guest_writes() {
    let Some(path) = std::env::var_os("PRISMA_LAB_ISO") else {
        return;
    };
    let media = crate::media::BootMedia::open_iso(std::path::Path::new(&path)).unwrap();
    let disk = media.live_disk().unwrap();
    drop(media);
    let mut m = Machine::new(65536);
    m.pci.disk = Some(Device::new(disk));
    start(&mut m);
    assert_eq!(input(&mut m, BAR, Dword) & RO, RO);
    assert_eq!(input(&mut m, BAR + 20, Dword), 15_180_228);
    // The ISO9660 primary volume descriptor is the first sector of block 16.
    submit(&mut m, 0, 16 * 4);
    kick(&mut m).unwrap();
    assert_eq!(m.ram.read(STATUS), Ok([0]));
    assert_eq!(m.ram.read(0x3600), Ok(*b"\x01CD001\x01"));
    m.ram.write(0x3600, &[0; 7]).unwrap();
    submit(&mut m, 1, 16 * 4);
    kick(&mut m).unwrap();
    assert_eq!(m.ram.read(STATUS), Ok([1]));
    submit(&mut m, 0, 16 * 4);
    kick(&mut m).unwrap();
    assert_eq!(m.ram.read(0x3600), Ok(*b"\x01CD001\x01"));
    m.pci.disk.take().unwrap().close().unwrap();
}

#[test]
fn bus_master_required_and_read_only_media_reject_writes() {
    let dir = Sandbox::new();
    let mut m = Machine::new(65536);
    let path = dir.0.join("raw");
    std::fs::write(&path, [9; 512]).unwrap();
    m.pci.disk = Some(Device::new(Disk::medium(&path).unwrap()));
    start(&mut m);
    assert_eq!(input(&mut m, BAR, Dword) & RO, RO);
    submit(&mut m, 1, 0);
    out(&mut m, 0xcfc, Byte, 1);
    assert_eq!(kick(&mut m), Err(Error::Port(BAR + 16)));
    out(&mut m, 0xcfc, Byte, 5);
    kick(&mut m).unwrap();
    assert_eq!(m.ram.read(STATUS), Ok([1]));
    assert_eq!(std::fs::read(path).unwrap(), [9; 512]);
}
