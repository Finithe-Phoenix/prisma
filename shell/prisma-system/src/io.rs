//! Local port I/O for a single machine. No ports are forwarded to the host.
use super::events::{Error, Machine};

const ADDRESS: u16 = 0xcf8;
const FORWARD: u16 = 0xcfa;
const SELECT: u16 = 0xcfb;
const DATA: u16 = 0xcfc;
const ENABLE: u32 = 1 << 31;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Width {
    Byte,
    Word,
    Dword,
}

impl Width {
    pub(super) fn mask(self) -> u32 {
        match self {
            Self::Byte => 0xff,
            Self::Word => 0xffff,
            Self::Dword => u32::MAX,
        }
    }
}

/// Legacy mechanism 1. Empty until an explicit disk attachment.
#[derive(Default)]
pub(super) struct PciConfig {
    address: u32,
    #[cfg(all(
        any(target_os = "linux", target_os = "android"),
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    pub(super) disk: Option<super::virtio::Device>,
}

impl PciConfig {
    fn access(&mut self, port: u16, width: Width, write: Option<u32>) -> Result<u32, Error> {
        if port == ADDRESS && width == Width::Dword {
            if let Some(value) = write {
                // Conventional 256-byte space. The data port selects the lane.
                self.address = value & (ENABLE | 0x00ff_fffc);
            }
            return Ok(self.address);
        }
        // The bridge has a fixed mechanism 1. Linux also probes legacy
        // byte ports. An absent mechanism 2 does not latch those writes.
        if width == Width::Byte {
            match (port, write) {
                (SELECT, Some(0 | 1)) | (ADDRESS | FORWARD, _) => return Ok(width.mask()),
                _ => {}
            }
        }
        let lane = port.wrapping_sub(DATA);
        let valid = match width {
            Width::Byte => lane < 4,
            Width::Word => matches!(lane, 0 | 2),
            Width::Dword => lane == 0,
        };
        if !valid || self.address & ENABLE == 0 {
            return Err(Error::Port(port));
        }
        // An absent function drives all ones on reads and ignores writes.
        Ok(width.mask())
    }
}

impl Machine {
    fn pci_port(&mut self, port: u16, width: Width, value: Option<u32>) -> Result<u32, Error> {
        #[cfg(all(
            any(target_os = "linux", target_os = "android"),
            any(target_arch = "x86_64", target_arch = "aarch64")
        ))]
        if let Some(disk) = &mut self.pci.disk {
            if disk.handles(port) {
                return disk.access(port, width, value, &mut self.ram, &mut self.pics);
            }
        }
        let absent = self.pci.access(port, width, value)?;
        #[cfg(all(
            any(target_os = "linux", target_os = "android"),
            any(target_arch = "x86_64", target_arch = "aarch64")
        ))]
        if (DATA..DATA + 4).contains(&port) {
            if let Some(disk) = &mut self.pci.disk {
                let shift = (port - DATA) * 8;
                let word = disk.config(
                    self.pci.address & !ENABLE,
                    width.mask() << shift,
                    value.map(|v| v << shift),
                    &mut self.pics,
                );
                return Ok((word >> shift) & width.mask());
            }
        }
        Ok(absent)
    }

    pub(super) fn port(&mut self, port: u16, width: Width, write: bool) -> Result<(), Error> {
        let iopl = ((self.frame.rflags >> 12) & 3) as u8;
        if self.control.cpl > iopl {
            return Err(Error::Privilege);
        }
        let a = self.frame.gpr[0];
        let value = write.then_some(a as u32 & width.mask());
        let data = if width == Width::Byte && super::serial::handles(port) {
            u32::from(self.serial.access(
                port,
                value.map(|b| b as u8),
                self.cycles,
                &mut self.pics,
            )?)
        } else if width == Width::Byte
            && self.efi_timer.is_some()
            && (matches!(port, 0x42 | 0x61) || port == 0x43 && value.is_some_and(|v| v >> 6 == 2))
        {
            u32::from(self.efi_timer.as_mut().ok_or(Error::Port(port))?.access(
                port,
                value.map(|v| v as u8),
                self.cycles,
            )?)
        } else if width == Width::Byte && super::pit::handles(port) {
            u32::from(self.pit.byte(port, value.map(|b| b as u8), self.cycles)?)
        } else if width == Width::Byte && super::pic::handles(port) {
            u32::from(self.pics.byte(port, value.map(|b| b as u8))?)
        } else if matches!(port, 0x70 | 0x71) && width == Width::Byte {
            u32::from(self.rtc.byte(port, value.map(|b| b as u8), self.cycles)?)
        } else if width == Width::Byte && matches!(port, 0x2e | 0x2f | 0x4e | 0x4f) {
            // No Super I/O chip is attached to either legacy configuration pair.
            match (port & 1, value) {
                (0, Some(0xaa | 0x77 | 0xa0 | 0x87 | 0x67 | 0x23)) => 0,
                (1, None) => 0xff,
                _ => return Err(Error::Port(port)),
            }
        } else if matches!(port, 0x60 | 0x64 | 0x87) && width == Width::Byte && !write {
            // No i8042 (data/status) or ISA i8237 (DMA_PAGE_0) on this board.
            0xff
        } else if port == 0x80 && width == Width::Byte && write {
            // Legacy POST latch, also used for Linux I/O delays.
            self.post = a as u8;
            0
        } else {
            self.pci_port(port, width, value)?
        };
        if !write {
            // IN EAX zero-extends, whereas IN AL and IN AX merge into RAX.
            let high = if width == Width::Dword {
                0
            } else {
                a & !u64::from(width.mask())
            };
            self.frame.gpr[0] = high | u64::from(data);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absent_super_io_accepts_only_byte_probe_and_never_returns_a_fintek_id() {
        let mut m = Machine::default();
        for port in [0x2e, 0x4e] {
            for key in [0x77, 0xa0, 0x87, 0x67] {
                for byte in [0xaa, key, key, 0x23] {
                    m.frame.gpr[0] = 0xa000 | byte;
                    m.port(port, Width::Byte, true).unwrap();
                    assert_eq!(m.frame.gpr[0], 0xa000 | byte);
                }
                m.port(port + 1, Width::Byte, false).unwrap();
                assert_eq!(m.frame.gpr[0], 0xa0ff);
            }
            for (p, write) in [(port, false), (port, true), (port + 1, true)] {
                assert_eq!(m.port(p, Width::Byte, write), Err(Error::Port(p)));
            }
            m.frame.gpr[0] = 0x87;
            for (p, write) in [(port, true), (port + 1, false)] {
                for w in [Width::Word, Width::Dword] {
                    assert_eq!(m.port(p, w, write), Err(Error::Port(p)));
                }
                m.control.cpl = 3;
                assert_eq!(m.port(p, Width::Byte, write), Err(Error::Privilege));
                m.control.cpl = 0;
            }
            assert_eq!(m.frame.gpr[0], 0x87);
        }
    }

    #[test]
    fn config_address_is_private_and_only_accepts_dword_access() {
        let mut a = Machine::default();
        let mut b = Machine::default();
        a.frame.gpr[0] = u64::MAX;
        a.port(ADDRESS, Width::Dword, true).unwrap();
        assert_eq!(a.frame.gpr[0], u64::MAX);
        for write in [false, true] {
            assert_eq!(
                a.port(ADDRESS, Width::Word, write),
                Err(Error::Port(ADDRESS))
            );
        }
        a.port(ADDRESS, Width::Dword, false).unwrap();
        assert_eq!(a.frame.gpr[0], 0x80ff_fffc);
        b.port(ADDRESS, Width::Dword, false).unwrap();
        assert_eq!(b.frame.gpr[0], 0);
        assert_eq!(b.port(DATA, Width::Word, false), Err(Error::Port(DATA)));
        drop(a);
        assert_eq!(Machine::default().pci.address, 0);
    }

    #[test]
    fn legacy_selector_does_not_modify_the_config_address_or_enable_type_two() {
        let mut cfg = PciConfig::default();
        for address in [0, 0x8000_0010, 0x80ff_fffc] {
            cfg.access(ADDRESS, Width::Dword, Some(address)).unwrap();
            for value in [1, 0] {
                cfg.access(SELECT, Width::Byte, Some(value)).unwrap();
                for port in [ADDRESS, FORWARD] {
                    cfg.access(port, Width::Byte, Some(0)).unwrap();
                    assert_eq!(cfg.access(port, Width::Byte, None), Ok(0xff));
                    assert_eq!(cfg.access(port, Width::Word, None), Err(Error::Port(port)));
                }
                assert_eq!(cfg.access(ADDRESS, Width::Dword, None), Ok(address));
            }
        }
        for port in [0xcf7, 0xcf9, 0xc000, 0xcfff] {
            assert_eq!(cfg.access(port, Width::Byte, None), Err(Error::Port(port)));
            assert_eq!(
                cfg.access(port, Width::Byte, Some(0)),
                Err(Error::Port(port))
            );
        }
        assert_eq!(
            cfg.access(SELECT, Width::Word, Some(1)),
            Err(Error::Port(SELECT))
        );
        assert_eq!(
            cfg.access(SELECT, Width::Byte, Some(2)),
            Err(Error::Port(SELECT))
        );
    }

    #[test]
    fn empty_bus_checks_enabled_lanes_and_never_echoes_writes() {
        let mut cfg = PciConfig::default();
        for address in [0x8000_0000, 0x8001_2b04, 0x80ff_fffc] {
            cfg.access(ADDRESS, Width::Dword, Some(address)).unwrap();
            for lane in 0..=4 {
                for (width, align, mask) in [
                    (Width::Byte, 1, 0xff),
                    (Width::Word, 2, 0xffff),
                    (Width::Dword, 4, u32::MAX),
                ] {
                    let port = DATA + lane;
                    if lane < 4 && lane % align == 0 {
                        cfg.access(port, width, Some(0)).unwrap();
                        assert_eq!(cfg.access(port, width, None), Ok(mask));
                    } else {
                        assert_eq!(cfg.access(port, width, None), Err(Error::Port(port)));
                        assert_eq!(cfg.access(port, width, Some(0)), Err(Error::Port(port)));
                    }
                }
            }
            assert_eq!(cfg.address, address);
        }
        cfg.access(ADDRESS, Width::Dword, Some(0)).unwrap();
        assert_eq!(cfg.access(DATA, Width::Dword, None), Err(Error::Port(DATA)));
    }
}
