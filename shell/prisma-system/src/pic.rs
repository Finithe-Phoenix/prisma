//! Cascaded 8259A pair. Edge-triggered, fixed priority, 8086 vectors.
use super::events::Error;

pub(super) fn handles(port: u16) -> bool {
    matches!(port, 0x20 | 0x21 | 0xa0 | 0xa1)
}

#[derive(Default, PartialEq)]
enum Init {
    #[default]
    Ready,
    Vector,
    Cascade,
    Mode,
}

#[derive(Default)]
struct Unit {
    init: Init,
    base: u8,
    mask: u8,
    irr: u8,
    isr: u8,
    read_service: bool,
    auto_eoi: bool,
}

impl Unit {
    fn masked(base: u8) -> Self {
        Self {
            base,
            mask: 0xff,
            ..Self::default()
        }
    }

    fn request(&self, extra: u8) -> Option<u8> {
        let pending = ((self.irr | extra) & !self.mask).trailing_zeros();
        (self.init == Init::Ready && pending < self.isr.trailing_zeros()).then_some(pending as u8)
    }

    fn accept(&mut self, line: u8) -> u8 {
        self.irr &= !(1 << line);
        if !self.auto_eoi {
            self.isr |= 1 << line;
        }
        self.base | line
    }

    fn write(&mut self, port: u16, byte: u8) -> Result<(), Error> {
        if port & 1 == 1 {
            match self.init {
                Init::Vector => {
                    self.base = byte & 0xf8;
                    self.init = Init::Cascade;
                }
                Init::Cascade if byte == if port == 0x21 { 4 } else { 2 } => self.init = Init::Mode,
                Init::Mode if matches!(byte, 1 | 3) => {
                    self.auto_eoi = byte == 3;
                    self.init = Init::Ready;
                }
                Init::Ready => self.mask = byte,
                _ => return Err(Error::Port(port)),
            }
        } else if byte == 0x11 {
            *self = Self {
                init: Init::Vector,
                ..Self::default()
            };
        } else if self.init != Init::Ready {
            return Err(Error::Port(port));
        } else {
            match byte {
                0x0a | 0x0b => self.read_service = byte == 0x0b,
                0x20 => self.isr &= self.isr.wrapping_sub(1),
                0x60..=0x67 => self.isr &= !(1 << (byte & 7)),
                _ => return Err(Error::Port(port)),
            }
        }
        Ok(())
    }
}

pub(super) struct Pics {
    primary: Unit,
    secondary: Unit,
}

impl Default for Pics {
    fn default() -> Self {
        Self {
            primary: Unit::masked(8),
            secondary: Unit::masked(0x70),
        }
    }
}

impl Pics {
    fn cascade(&self) -> u8 {
        u8::from(self.secondary.request(0).is_some()) << 2
    }

    pub(super) fn byte(&mut self, port: u16, value: Option<u8>) -> Result<u8, Error> {
        let extra = if port == 0x20 { self.cascade() } else { 0 };
        let unit = match port {
            0x20 | 0x21 => &mut self.primary,
            0xa0 | 0xa1 => &mut self.secondary,
            _ => return Err(Error::Port(port)),
        };
        if let Some(byte) = value {
            unit.write(port, byte)?;
            Ok(0)
        } else if port & 1 == 1 {
            Ok(unit.mask)
        } else if unit.read_service {
            Ok(unit.isr)
        } else {
            Ok(unit.irr | extra)
        }
    }

    #[cfg(all(
        any(target_os = "linux", target_os = "android"),
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    pub(super) fn disk_edge(&mut self) {
        if self.secondary.init == Init::Ready {
            self.secondary.irr |= 1 << 3;
        }
    }
    pub(super) fn timer_edge(&mut self) {
        if self.primary.init == Init::Ready {
            self.primary.irr |= 1;
        }
    }

    pub(super) fn serial_edge(&mut self) {
        if self.primary.init == Init::Ready {
            self.primary.irr |= 1 << 4;
        }
    }

    pub(super) fn can_wake(&self, possible: u8) -> bool {
        self.primary.request(self.cascade() | possible).is_some()
    }

    pub(super) fn acknowledge(&mut self) -> Option<u8> {
        let line = self.primary.request(self.cascade())?;
        let vector = self.primary.accept(line);
        if line == 2 {
            let irq = self.secondary.request(0)?;
            Some(self.secondary.accept(irq))
        } else {
            Some(vector)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{events::Machine, io::Width};

    #[test]
    fn masks_are_private_and_privilege_checked_on_both_ports() {
        let mut m = Machine::default();
        for (port, mask) in [(0xa1, 0xff), (0x21, 0xfb), (0xa1, 0x8f)] {
            m.frame.gpr[0] = mask;
            m.port(port, Width::Byte, true).unwrap();
            m.frame.gpr[0] = u64::MAX;
            m.control.cpl = 3;
            assert_eq!(m.port(port, Width::Byte, true), Err(Error::Privilege));
            m.control.cpl = 0;
            assert_eq!(m.port(port, Width::Word, false), Err(Error::Port(port)));
            m.port(port, Width::Byte, false).unwrap();
            assert_eq!(m.frame.gpr[0], u64::MAX - 255 + mask);
            assert_eq!(Machine::default().pics.byte(port, None), Ok(0xff));
        }
        assert_eq!(m.pics.byte(0x21, None), Ok(0xfb));
        m.frame.gpr[0] = 0x5a;
        m.port(0x80, Width::Byte, true).unwrap();
        assert_eq!(m.post, 0x5a);
        assert_eq!(m.port(0x80, Width::Byte, false), Err(Error::Port(0x80)));
    }

    #[test]
    fn cascade_masks_nested_priority_service_and_both_eois() {
        let mut p = Pics::default();
        for (cmd, base, link) in [(0x20, 0x30, 4), (0xa0, 0x38, 2)] {
            p.byte(cmd, Some(0x11)).unwrap();
            for b in [base, link, 1, 0xff] {
                p.byte(cmd + 1, Some(b)).unwrap();
            }
        }
        p.secondary.irr = 0x48;
        p.byte(0xa1, Some(0)).unwrap();
        assert_eq!(p.byte(0x20, None), Ok(4));
        assert_eq!(p.acknowledge(), None);
        p.byte(0x21, Some(0xfa)).unwrap();
        assert_eq!(p.acknowledge(), Some(0x3b));
        p.timer_edge();
        assert_eq!(p.acknowledge(), Some(0x30));
        p.timer_edge();
        assert_eq!(p.acknowledge(), None);
        p.byte(0x20, Some(0x0b)).unwrap();
        assert_eq!(p.byte(0x20, None), Ok(5));
        p.byte(0x20, Some(0x20)).unwrap();
        assert_eq!(p.byte(0x20, None), Ok(4));
        assert_eq!(p.acknowledge(), Some(0x30));
        p.byte(0x20, Some(0x60)).unwrap();
        p.byte(0xa0, Some(0x63)).unwrap();
        assert_eq!(p.acknowledge(), None);
        p.byte(0x20, Some(0x62)).unwrap();
        assert_eq!(p.acknowledge(), Some(0x3e));
    }

    #[test]
    fn initialization_clears_stale_edges_and_rejects_unsupported_modes() {
        let mut p = Pics::default();
        p.timer_edge();
        assert_eq!(p.byte(0x20, None), Ok(1));
        p.byte(0x20, Some(0x11)).unwrap();
        assert_eq!(p.byte(0x20, None), Ok(0));
        p.byte(0x21, Some(0x27)).unwrap();
        assert_eq!(p.byte(0x21, Some(2)), Err(Error::Port(0x21)));
        p.byte(0x21, Some(4)).unwrap();
        assert_eq!(p.byte(0x21, Some(0)), Err(Error::Port(0x21)));
        p.byte(0x21, Some(3)).unwrap();
        p.timer_edge();
        assert_eq!(p.acknowledge(), Some(32));
        p.byte(0x20, Some(0x0b)).unwrap();
        assert_eq!(p.byte(0x20, None), Ok(0));
        assert_eq!(p.byte(0x20, Some(0xa0)), Err(Error::Port(0x20)));
    }
}
