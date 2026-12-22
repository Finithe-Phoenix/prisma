//! Polled COM1 for early boot. All ports are virtual and private to one machine.
use super::events::Error;

pub(super) fn handles(port: u16) -> bool {
    (BASE..BASE + 8).contains(&port) || matches!(port, 0x2f9 | 0x3e9 | 0x2e9)
}

const BASE: u16 = 0x3f8;
const CAP: usize = 64 * 1024;

#[derive(Default)]
pub(super) struct Serial {
    divisor: [u8; 2],
    lcr: u8,
    ier: u8,
    mcr: u8,
    scratch: u8,
    fifo: bool,
    loopback: Option<u8>,
    pub(super) tx: Vec<u8>,
    pub(super) dropped: usize,
}

impl Serial {
    pub(super) fn byte(&mut self, port: u16, write: Option<u8>) -> Result<u8, Error> {
        if !handles(port) {
            return Err(Error::Port(port));
        }
        // Only the IER probe of the three missing legacy UARTs is wired.
        // An open bus cannot retain Linux's test pattern.
        if port < BASE {
            return Ok(0xff);
        }
        let reg = usize::from(port - BASE);
        if self.lcr & 128 != 0 && reg < 2 {
            if let Some(v) = write {
                self.divisor[reg] = v;
            }
            return Ok(self.divisor[reg]);
        }
        if let Some(v) = write {
            match reg {
                0 if self.mcr & 16 != 0 => self.loopback = Some(v),
                0 if self.tx.len() < CAP => self.tx.push(v),
                0 => self.dropped = self.dropped.saturating_add(1),
                1 => self.ier = v & 15,
                2 => {
                    self.fifo = v & 1 != 0;
                    if v & 2 != 0 {
                        self.loopback = None;
                    }
                }
                3 => self.lcr = v,
                4 => self.mcr = v & 31,
                7 => self.scratch = v,
                _ => {}
            }
            return Ok(0);
        }
        Ok(match reg {
            0 => self.loopback.take().unwrap_or_default(),
            1 => self.ier,
            2 => {
                if self.fifo {
                    0xc1
                } else {
                    1
                }
            }
            3 => self.lcr,
            4 => self.mcr,
            5 => 0x60 | u8::from(self.loopback.is_some()),
            6 if self.mcr & 16 != 0 => {
                ((self.mcr & 2) << 3) | ((self.mcr & 1) << 5) | ((self.mcr & 12) << 4)
            }
            6 => 0xb0,
            _ => self.scratch,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{events::Machine, io::Width};

    #[test]
    fn linux_ier_probe_finds_only_com1_and_cannot_change_it_via_absent_uarts() {
        let mut m = Machine::default();
        m.serial.byte(BASE + 1, Some(5)).unwrap();
        for port in [BASE + 1, 0x2f9, 0x3e9, 0x2e9] {
            m.frame.gpr[0] = 0xfeed_0000;
            m.port(port, Width::Byte, false).unwrap();
            let saved = m.frame.gpr[0];
            assert_eq!(saved, 0xfeed_0000 | if port == BASE + 1 { 5 } else { 0xff });
            for byte in [0, 15] {
                m.frame.gpr[0] = byte;
                m.port(port, Width::Byte, true).unwrap();
                assert_eq!(m.frame.gpr[0], byte);
                m.frame.gpr[0] = 0x9000;
                m.port(port, Width::Byte, false).unwrap();
                assert_eq!(
                    m.frame.gpr[0],
                    0x9000 | if port == BASE + 1 { byte } else { 0xff }
                );
            }
            m.frame.gpr[0] = saved;
            m.port(port, Width::Byte, true).unwrap();
            assert_eq!(m.serial.byte(BASE + 1, None), Ok(5));
            assert!(m.serial.tx.is_empty());
        }
    }

    #[test]
    fn absent_uart_ier_preserves_permission_width_and_neighbor_checks() {
        let mut m = Machine::default();
        for port in [0x2f9, 0x3e9, 0x2e9] {
            for write in [true, false] {
                for width in [Width::Dword, Width::Word] {
                    assert_eq!(m.port(port, width, write), Err(Error::Port(port)));
                }
                for p in [port - 1, port + 1] {
                    assert_eq!(m.port(p, Width::Byte, write), Err(Error::Port(p)));
                }
                m.control.cpl = 3;
                assert_eq!(m.port(port, Width::Byte, write), Err(Error::Privilege));
                m.control.cpl = 0;
            }
        }
    }

    #[test]
    fn baud_divisor_and_loopback_do_not_emit_text() {
        let mut s = Serial::default();
        for (reg, b) in [(3, 0x83), (0, 1), (1, 0), (3, 3), (4, 16), (0, b'x')] {
            s.byte(BASE + reg, Some(b)).unwrap();
        }
        assert!(s.tx.is_empty());
        assert_eq!(s.divisor, [1, 0]);
        assert_eq!(s.byte(BASE + 5, None), Ok(0x61));
        assert_eq!(s.byte(BASE, None), Ok(b'x'));
        assert_eq!(s.byte(BASE + 5, None), Ok(0x60));
        s.byte(BASE + 4, Some(0)).unwrap();
        for _ in 0..CAP + 3 {
            s.byte(BASE, Some(b'A')).unwrap();
        }
        assert_eq!((s.tx.len(), s.dropped), (CAP, 3));
        assert_eq!(s.tx[4096], b'A');
        assert_eq!(s.tx.last(), Some(&b'A'));
        let next = Serial::default();
        assert_eq!((next.tx.capacity(), next.dropped), (0, 0));
    }

    #[test]
    fn io_checks_permissions_and_preserves_high_bits() {
        let mut m = Machine::default();
        m.frame.gpr[0] = u64::MAX;
        m.control.cpl = 3;
        assert_eq!(m.port(BASE, Width::Byte, true), Err(Error::Privilege));
        assert!(m.serial.tx.is_empty());
        m.control.cpl = 0;
        assert_eq!(m.port(0x1234, Width::Byte, false), Err(Error::Port(0x1234)));
        m.port(BASE + 5, Width::Byte, false).unwrap();
        assert_eq!(m.frame.gpr[0], 0xffff_ffff_ffff_ff60);
    }
}
