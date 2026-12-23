//! Guest-only UEFI mode 0. Capture text without sending terminal controls to the host.
use super::{Error, Machine, INVALID, UNSUPPORTED};
use prisma_runtime::executor::gpr::{R8, R9, RCX, RDX};

pub(super) const HANDLE: u64 = 0x11100;
pub(super) const PROTOCOL: u64 = 0x15300;
pub(super) const GUID: [u8; 16] = [
    0xc2, 0x77, 0x74, 0x38, 0xc7, 0x69, 0xd2, 0x11, 0x8e, 0x39, 0, 0xa0, 0xc9, 0x69, 0x72, 0x3b,
];
const MODE: u64 = 0x15400;
const ENTRY: u64 = 0x16100;
const WIDTH: usize = 80;
const HEIGHT: usize = 25;
const CELLS: usize = WIDTH * HEIGHT;

pub(super) fn install(m: &mut Machine, system: &mut [u8; 120]) -> Result<(), Error> {
    for offset in [56, 72] {
        system[offset..offset + 8].copy_from_slice(&HANDLE.to_le_bytes());
        system[offset + 8..offset + 16].copy_from_slice(&PROTOCOL.to_le_bytes());
    }
    for i in 0..9 {
        let pc = ENTRY + i * 16;
        m.ram.write(PROTOCOL + i * 8, &pc.to_le_bytes())?;
        m.ram.write(pc, &[0xc3])?;
    }
    m.ram.write(PROTOCOL + 72, &MODE.to_le_bytes())?;
    Console::default().publish(m)
}

pub(crate) struct Console {
    cells: Box<[(u16, u8); CELLS]>,
    x: usize,
    y: usize,
    attr: u8,
    visible: bool,
}

impl Default for Console {
    fn default() -> Self {
        Self {
            cells: Box::new([(32, 7); CELLS]),
            x: 0,
            y: 0,
            attr: 7,
            visible: true,
        }
    }
}

pub(super) fn owns(pc: u64) -> bool {
    (ENTRY..=ENTRY + 128).contains(&pc) && (pc - ENTRY).is_multiple_of(16)
}

impl Console {
    fn publish(&self, m: &mut Machine) -> Result<(), Error> {
        let mut mode = [0u8; 24];
        mode[0] = 1;
        mode[8] = self.attr;
        mode[12] = self.x as u8;
        mode[16] = self.y as u8;
        mode[20] = u8::from(self.visible);
        m.ram.write(MODE, &mode)
    }

    fn clear(&mut self) {
        self.cells.fill((32, self.attr));
        self.x = 0;
        self.y = 0;
    }

    fn put(&mut self, c: u16) {
        match c {
            8 => self.x = self.x.saturating_sub(1),
            10 => self.y += 1,
            13 => self.x = 0,
            _ => {
                self.cells[self.y * WIDTH + self.x] = (c, self.attr);
                self.x += 1;
                if self.x == WIDTH {
                    self.x = 0;
                    self.y += 1;
                }
            }
        }
        if self.y == HEIGHT {
            self.cells.copy_within(WIDTH.., 0);
            self.cells[CELLS - WIDTH..].fill((32, self.attr));
            self.y -= 1;
        }
    }

    pub(crate) fn text(&self) -> String {
        let mut screen = String::new();
        for row in self.cells.as_chunks::<WIDTH>().0 {
            let end = row.iter().rposition(|c| c.0 != 32).map_or(0, |i| i + 1);
            for &(unit, _) in &row[..end] {
                screen.push(char::from_u32(unit.into()).unwrap_or(char::REPLACEMENT_CHARACTER));
            }
            screen.push('\n');
        }
        screen.truncate(screen.trim_end().len());
        screen
    }

    pub(super) fn dispatch(&mut self, m: &mut Machine) -> Result<u64, Error> {
        if m.frame.gpr[RCX] != PROTOCOL {
            return Ok(INVALID);
        }
        let arg = m.frame.gpr[RDX];
        let third = m.frame.gpr[R8];
        let op = (m.rip - ENTRY) / 16;
        match op {
            0 => {
                self.attr = 7;
                self.visible = true;
                self.clear();
            }
            1 | 2 => {
                if arg == 0 {
                    return Ok(INVALID);
                }
                let mut units = Vec::new();
                for i in 0..4096 {
                    let at = arg.checked_add(i * 2).ok_or(Error::Address)?;
                    let unit = u16::from_le_bytes(m.load(at, 0)?);
                    if unit == 0 {
                        break;
                    }
                    units.push(unit);
                }
                if units.len() == 4096 {
                    return Ok(INVALID);
                }
                if op == 1 {
                    for u in units {
                        self.put(u);
                    }
                }
            }
            3 => {
                if arg != 0 {
                    return Ok(UNSUPPORTED);
                }
                let fourth = m.frame.gpr[R9];
                if third == 0 || fourth == 0 {
                    return Ok(INVALID);
                }
                m.check_write(third, 8)?;
                m.check_write(fourth, 8)?;
                m.store(third, &(WIDTH as u64).to_le_bytes(), 0)?;
                m.store(fourth, &(HEIGHT as u64).to_le_bytes(), 0)?;
            }
            4 if arg == 0 => self.clear(),
            5 if arg <= 127 => self.attr = arg as u8,
            6 => self.clear(),
            7 if arg < WIDTH as u64 && third < HEIGHT as u64 => {
                self.x = arg as usize;
                self.y = third as usize;
            }
            8 => self.visible = arg as u8 != 0,
            _ => return Ok(UNSUPPORTED),
        }
        self.publish(m)?;
        Ok(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::shim::firmware::Services;

    #[test]
    fn efi_console_wrap_scroll_and_reset() {
        let mut c = Console::default();
        for _ in 0..WIDTH {
            c.put(65);
        }
        assert_eq!((c.x, c.y), (0, 1));
        for _ in 0..HEIGHT - 1 {
            c.put(10);
        }
        assert_eq!(c.text(), "");
        c.put(66);
        c.put(8);
        c.put(67);
        assert!(c.text().ends_with("C"));
        c.clear();
        assert_eq!((c.x, c.y), (0, 0));
        assert_eq!(c.text(), "");
    }

    #[test]
    fn efi_console_publishes_cursor_and_preserves_it_on_an_invalid_argument() {
        let mut m = Machine::try_new(2 << 20).unwrap();
        m.identity64().unwrap();
        super::super::install(&mut m, 0x100000, 0xde000).unwrap();
        let mut svc = Services::new();
        m.frame.gpr[RCX] = PROTOCOL;
        m.frame.gpr[RDX] = 0x20000;
        m.ram.write(0x20000, b"H\0i\0\r\0\n\0!\0\0\0").unwrap();
        m.rip = m.ram.word(PROTOCOL + 8).unwrap();
        svc.dispatch(&mut m).unwrap();
        assert_eq!(svc.screen.text(), "Hi\n!");
        assert_eq!(m.ram.read::<4>(MODE + 12), Ok(1u32.to_le_bytes()));
        assert_eq!(m.ram.read::<4>(MODE + 16), Ok(1u32.to_le_bytes()));
        m.frame.gpr[RDX] = (2 << 20) - 2;
        m.ram.write((2 << 20) - 2, b"A\0").unwrap();
        assert!(matches!(svc.dispatch(&mut m), Err(Error::PageFault(_))));
        assert_eq!(svc.screen.text(), "Hi\n!");
        m.rip = m.ram.word(PROTOCOL + 24).unwrap();
        m.frame.gpr[RDX] = 0;
        m.frame.gpr[R8] = 0x20000;
        m.frame.gpr[R9] = 0x20008;
        svc.dispatch(&mut m).unwrap();
        assert_eq!(m.ram.word(0x20000), Ok(80));
        assert_eq!(m.ram.word(0x20008), Ok(25));
    }
}
