//! Polling-only text input for the isolated EFI guest.
use super::{Error, Machine, INVALID};
use prisma_runtime::executor::gpr::{RCX, RDX};
use std::collections::VecDeque;

pub(super) const GUID: [u8; 16] = [
    0xc1, 0x77, 0x74, 0x38, 0xc7, 0x69, 0xd2, 0x11, 0x8e, 0x39, 0, 0xa0, 0xc9, 0x69, 0x72, 0x3b,
];
pub(super) const HANDLE: u64 = 0x11200;
pub(super) const PROTOCOL: u64 = 0x15600;
pub(super) const RESET: u64 = 0x16470;
pub(crate) const READ_KEY: u64 = 0x16480;
const NOT_READY: u64 = 1 << 63 | 6;

pub(super) fn install(m: &mut Machine, system: &mut [u8; 120]) -> Result<(), Error> {
    system[40..48].copy_from_slice(&HANDLE.to_le_bytes());
    system[48..56].copy_from_slice(&PROTOCOL.to_le_bytes());
    m.ram.write(PROTOCOL, &RESET.to_le_bytes())?;
    m.ram.write(PROTOCOL + 8, &READ_KEY.to_le_bytes())?;
    m.ram.write(RESET, &[0xc3])?;
    m.ram.write(READ_KEY, &[0xc3])?;
    Ok(())
}

#[derive(Default)]
pub(crate) struct Keyboard(VecDeque<u16>);
impl Keyboard {
    pub(crate) fn empty(&self) -> bool {
        self.0.is_empty()
    }
    pub(crate) fn command_line(&mut self) -> std::io::Result<()> {
        if !self.empty() {
            return Err(std::io::Error::other("EFI keyboard busy"));
        }
        self.0.push_back(u16::from(b'c'));
        Ok(())
    }
    pub(crate) fn enter(&mut self) -> std::io::Result<()> {
        if !self.empty() {
            return Err(std::io::Error::other("EFI keyboard busy"));
        }
        self.0.push_back(13);
        Ok(())
    }
    pub(crate) fn submit(&mut self, line: &str) -> std::io::Result<()> {
        if !self.empty()
            || line.is_empty()
            || line.len() > 255
            || !line.bytes().all(|b| matches!(b, 32..=126))
        {
            return Err(std::io::Error::other("invalid EFI diagnostic input"));
        }
        self.0.extend(line.encode_utf16().chain([13]));
        Ok(())
    }
    pub(super) fn dispatch(&mut self, m: &mut Machine) -> Result<u64, Error> {
        if m.frame.gpr[RCX] != PROTOCOL {
            return Ok(INVALID);
        }
        if m.rip == RESET {
            self.0.clear();
            return Ok(0);
        }
        let dest = m.frame.gpr[RDX];
        if dest == 0 {
            return Ok(INVALID);
        }
        let Some(&key) = self.0.front() else {
            return Ok(NOT_READY);
        };
        // EFI_INPUT_KEY contains a zero scan code followed by CHAR16.
        m.store(dest, &(u32::from(key) << 16).to_le_bytes(), 0)?;
        self.0.pop_front();
        Ok(0)
    }
}

#[test]
fn efi_keyboard_preserves_a_key_on_fault_and_resets_pending_input() {
    use super::{Services, TABLE};
    use prisma_runtime::executor::gpr::RAX;
    let mut m = Machine::try_new(2 << 20).unwrap();
    m.identity64().unwrap();
    super::install(&mut m, 0x100000, 0xde000).unwrap();
    let mut fw = Services::new();
    m.frame.gpr[RCX] = m.ram.word(TABLE + 48).unwrap();
    m.rip = m.ram.word(PROTOCOL + 8).unwrap();
    m.frame.gpr[RDX] = 0x1fffff;
    assert!(fw.keyboard.submit("a\nb").is_err());
    fw.keyboard.submit("x").unwrap();
    assert!(matches!(fw.dispatch(&mut m), Err(Error::PageFault(_))));
    m.frame.gpr[RDX] = 0x1afff;
    for key in [120u8, 13] {
        fw.dispatch(&mut m).unwrap();
        assert_eq!(m.frame.gpr[RAX], 0);
        assert_eq!(m.ram.read::<4>(0x1afff), Ok([0, 0, key, 0]));
    }
    fw.dispatch(&mut m).unwrap();
    assert_eq!(m.frame.gpr[RAX], NOT_READY);
    fw.keyboard.submit("x").unwrap();
    m.rip = RESET;
    fw.dispatch(&mut m).unwrap();
    assert!(fw.keyboard.empty());
    fw.keyboard.enter().unwrap();
    assert!(fw.keyboard.enter().is_err());
    m.rip = READ_KEY;
    fw.dispatch(&mut m).unwrap();
    assert_eq!(m.ram.read::<4>(0x1afff), Ok([0, 0, 13, 0]));
}
