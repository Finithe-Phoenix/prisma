//! Virtual COM1 for early boot. All ports are virtual and private to one machine.
use super::events::Error;
use super::pic::Pics;
use std::collections::VecDeque;

pub(super) fn handles(port: u16) -> bool {
    (BASE..BASE + 8).contains(&port)
        || matches!(port, 0x2f9 | 0x3e9 | 0x2e9 | 0x2ff | 0x3ef | 0x2ef)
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
    rx: VecDeque<u8>,
    overrun: bool,
    trigger: u8,
    timeout: Option<u64>,
    timed_out: bool,
    irq_high: bool,
    thre_pending: bool,
    pub(super) tx: Vec<u8>,
    pub(super) dropped: usize,
}

impl Serial {
    fn cause(&self) -> u8 {
        if self.overrun && self.ier & 4 != 0 {
            6
        } else if self.ier & 1 != 0 && self.rx.len() >= usize::from(self.trigger.max(1)) {
            4
        } else if self.ier & 1 != 0 && self.timed_out {
            12
        } else if self.ier & 2 != 0 && self.thre_pending {
            2
        } else {
            1
        }
    }

    fn signal(&mut self, pics: &mut Pics) {
        let high = self.mcr & 8 != 0 && self.cause() != 1;
        if high && !self.irq_high {
            pics.serial_edge();
        }
        self.irq_high = high;
    }

    fn restart_timeout(&mut self, now: u64) {
        self.timed_out = false;
        self.timeout = None;
        if self.fifo && !self.rx.is_empty() && self.rx.len() < usize::from(self.trigger) {
            // Four character times at the programmed baud, in 100 MHz guest cycles.
            let data = 5 + u64::from(self.lcr & 3);
            let parity = u64::from(self.lcr & 8 != 0);
            let stop_halves = if self.lcr & 4 == 0 {
                2
            } else if data == 5 {
                3
            } else {
                4
            };
            let half_bits = 2 * (1 + data + parity) + stop_halves;
            let divisor = u64::from(u16::from_le_bytes(self.divisor).max(1));
            let cycles = (2 * half_bits * divisor * 100_000_000).div_ceil(115_200);
            self.timeout = now.checked_add(cycles);
        }
    }

    pub(super) fn wake_deadline(&self) -> Option<u64> {
        self.timeout
            .filter(|_| self.ier & 1 != 0 && self.mcr & 8 != 0)
    }

    #[inline]
    pub(super) fn tick(&mut self, now: u64, pics: &mut Pics) {
        if self.timeout.is_some_and(|due| now >= due) {
            self.timeout = None;
            self.timed_out = true;
            self.signal(pics);
        }
    }

    pub(super) fn input_room(&self) -> usize {
        if self.mcr & 16 != 0 {
            return 0;
        }
        (if self.fifo { 16 } else { 1 }) - self.rx.len()
    }

    pub(super) fn receive(&mut self, byte: u8, now: u64, pics: &mut Pics) {
        if self.rx.len() == if self.fifo { 16 } else { 1 } {
            self.overrun = true;
        } else {
            self.rx.push_back(byte);
            self.restart_timeout(now);
        }
        self.signal(pics);
    }

    #[cfg(test)]
    fn byte(&mut self, port: u16, write: Option<u8>) -> Result<u8, Error> {
        self.access(port, write, 0, &mut Pics::default())
    }

    pub(super) fn access(
        &mut self,
        port: u16,
        write: Option<u8>,
        now: u64,
        pics: &mut Pics,
    ) -> Result<u8, Error> {
        if !handles(port) {
            return Err(Error::Port(port));
        }
        // Absent UARTs cannot retain the Linux IER or GRUB scratch probe.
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
                0 if self.mcr & 16 != 0 => self.receive(v, now, pics),
                0 if self.tx.len() < CAP => self.tx.push(v),
                0 => self.dropped = self.dropped.saturating_add(1),
                1 => {
                    if (self.ier ^ v) & 2 != 0 {
                        self.thre_pending = v & 2 != 0;
                    }
                    self.ier = v & 15;
                }
                2 => {
                    let enabled = v & 1 != 0;
                    if self.fifo != enabled || v & 2 != 0 {
                        self.rx.clear();
                        self.overrun = false;
                    }
                    self.fifo = enabled;
                    self.trigger = if enabled {
                        [1, 4, 8, 14][usize::from(v >> 6)]
                    } else {
                        1
                    };
                    self.restart_timeout(now);
                }
                3 => self.lcr = v,
                4 => self.mcr = v & 31,
                7 => self.scratch = v,
                _ => {}
            }
            // The console drains synchronously. A write consumes the old
            // THRE indication, then the empty transmitter can interrupt again.
            if reg == 0 {
                self.thre_pending = false;
                self.signal(pics);
                self.thre_pending = true;
            }
            self.signal(pics);
            return Ok(0);
        }
        let value = match reg {
            0 => {
                let byte = self.rx.pop_front().unwrap_or_default();
                self.restart_timeout(now);
                byte
            }
            1 => self.ier,
            2 => {
                let cause = self.cause();
                if cause == 2 {
                    self.thre_pending = false;
                }
                cause | if self.fifo { 0xc0 } else { 0 }
            }
            3 => self.lcr,
            4 => self.mcr,
            5 => {
                let status = 0x60 | u8::from(!self.rx.is_empty()) | u8::from(self.overrun) << 1;
                self.overrun = false;
                status
            }
            6 if self.mcr & 16 != 0 => {
                ((self.mcr & 2) << 3) | ((self.mcr & 1) << 5) | ((self.mcr & 12) << 4)
            }
            6 => 0xb0,
            _ => self.scratch,
        };
        self.signal(pics);
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{events::Machine, io::Width};

    #[test]
    fn tx_empty_rearms_on_write_but_not_on_poll_or_divisor_change() {
        let mut s = Serial::default();
        let mut pics = Pics::default();
        for (port, value) in [
            (0x20, 0x11),
            (0x21, 0x30),
            (0x21, 4),
            (0x21, 1),
            (0x21, 0xef),
        ] {
            pics.byte(port, Some(value)).unwrap();
        }
        s.access(BASE + 2, Some(1), 0, &mut pics).unwrap();
        s.access(BASE + 1, Some(2), 0, &mut pics).unwrap();
        assert_eq!(pics.acknowledge(), None);
        s.access(BASE + 4, Some(8), 0, &mut pics).unwrap();
        for i in 0..3 {
            assert_eq!(pics.acknowledge(), Some(0x34));
            assert_eq!(s.access(BASE + 5, None, 0, &mut pics), Ok(0x60));
            assert_eq!(s.access(BASE + 2, None, 0, &mut pics), Ok(0xc2));
            assert_eq!(s.access(BASE + 2, None, 0, &mut pics), Ok(0xc1));
            pics.byte(0x20, Some(0x64)).unwrap();
            assert_eq!(pics.acknowledge(), None);
            for (reg, v) in [(1, 2), (3, 0x83), (0, 1), (1, 0), (3, 3)] {
                s.access(BASE + reg, Some(v), 0, &mut pics).unwrap();
            }
            assert_eq!(pics.acknowledge(), None);
            if i < 2 {
                for v in 0..16 {
                    s.access(BASE, Some(v), 0, &mut pics).unwrap();
                }
            }
        }
        assert_eq!(s.tx.len(), 32);
        assert_eq!(s.dropped, 0);
    }

    #[test]
    fn iir_only_clears_thre_when_it_is_the_reported_cause() {
        let mut s = Serial::default();
        for (reg, v) in [(1, 7), (4, 16), (0, b'x'), (0, b'y')] {
            s.byte(BASE + reg, Some(v)).unwrap();
        }
        assert_eq!(s.byte(BASE + 2, None), Ok(6));
        assert_eq!(s.byte(BASE + 5, None), Ok(0x63));
        assert_eq!(s.byte(BASE + 2, None), Ok(4));
        assert_eq!(s.byte(BASE, None), Ok(b'x'));
        assert_eq!(s.byte(BASE + 2, None), Ok(2));
        assert_eq!(s.byte(BASE + 2, None), Ok(1));
        s.byte(BASE + 1, Some(5)).unwrap();
        assert_eq!(s.byte(BASE + 2, None), Ok(1));
        s.byte(BASE + 1, Some(7)).unwrap();
        assert_eq!(s.byte(BASE + 2, None), Ok(2));
        assert!(s.tx.is_empty());
    }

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
    fn efi_grub_scratch_probe_finds_only_the_primary_uart() {
        let mut m = Machine::default();
        for port in [0x3ff, 0x2ff, 0x3ef, 0x2ef] {
            for byte in [0x55, 0xaa] {
                m.frame.gpr[0] = byte;
                m.port(port, Width::Byte, true).unwrap();
                m.frame.gpr[0] = 0xdead_0000;
                m.port(port, Width::Byte, false).unwrap();
                assert_eq!(
                    m.frame.gpr[0],
                    0xdead_0000 | if port == 0x3ff { byte } else { 255 }
                );
                if port != 0x3ff {
                    assert_eq!(m.serial.byte(BASE + 7, None), Ok(0xaa));
                }
            }
        }
        assert!(m.serial.tx.is_empty());
    }

    #[test]
    fn absent_uart_ier_preserves_permission_width_and_neighbor_checks() {
        let mut m = Machine::default();
        for port in [0x2f9, 0x3e9, 0x2e9, 0x2ff, 0x3ef, 0x2ef] {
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
