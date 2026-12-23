//! i8254 counter 0 with GATE tied high, binary mode 2, low/high access.
//! The direct-boot profile starts with a running divisor of 65536.
use super::events::Error;

const DATA: u16 = 0x40;
const COMMAND: u16 = 0x43;

pub(super) fn handles(port: u16) -> bool {
    matches!(port, DATA | COMMAND)
}

pub(super) struct Pit {
    pub(super) deadline: u64,
    control: u8,
    period: u64,
    origin: u64,
    pending: Option<(u64, u64)>,
    low_write: Option<u8>,
    status: Option<u8>,
    count: Option<u16>,
    high_next: bool,
}

fn cycles_at(tick: u64) -> u64 {
    u64::try_from((u128::from(tick) * 100_000_000).div_ceil(1_193_182)).unwrap_or(u64::MAX)
}

fn ticks_at(cycles: u64) -> u64 {
    (u128::from(cycles) * 1_193_182 / 100_000_000) as u64
}

impl Default for Pit {
    fn default() -> Self {
        Self {
            deadline: cycles_at(65536),
            control: 0x34,
            period: 65536,
            origin: 0,
            pending: None,
            low_write: None,
            status: None,
            count: None,
            high_next: false,
        }
    }
}

impl Pit {
    pub(super) fn byte(&mut self, port: u16, value: Option<u8>, cycles: u64) -> Result<u8, Error> {
        // One virtual 100 MHz cycle per machine step, independent of JIT speed.
        let tick = ticks_at(cycles);
        self.access(port, value, tick)
    }

    fn update(&mut self, tick: u64) {
        if let Some((start, period)) = self.pending {
            if tick >= start {
                self.origin = start;
                self.period = period;
                self.pending = None;
            }
        }
    }
    pub(super) fn advance_edge(&mut self, cycles: u64) {
        let tick = ticks_at(cycles);
        self.update(tick);
        let remaining = self.period - (tick - self.origin) % self.period;
        self.deadline = cycles_at(tick + remaining);
    }

    fn access(&mut self, port: u16, value: Option<u8>, tick: u64) -> Result<u8, Error> {
        self.update(tick);
        let remaining = if self.period == 0 {
            0
        } else {
            self.period - (tick - self.origin) % self.period
        };
        match (port, value) {
            (COMMAND, Some(control @ (0x34 | 0x3c))) => {
                *self = Self {
                    control,
                    deadline: u64::MAX,
                    period: 0,
                    ..Self::default()
                };
            }
            (COMMAND, Some(cmd @ (0x00..=0x0f | 0xc2 | 0xd2 | 0xe2))) => {
                if matches!(cmd, 0xc2 | 0xe2) {
                    let out = u8::from(remaining != 1) << 7;
                    let null = u8::from(self.pending.is_some() || self.period == 0) << 6;
                    self.status.get_or_insert(out | null | self.control);
                }
                if cmd != 0xe2 && self.count.is_none() {
                    self.count = Some(remaining as u16);
                }
            }
            (DATA, Some(byte)) => {
                if let Some(low) = self.low_write {
                    let divisor = u16::from_le_bytes([low, byte]);
                    let period = match divisor {
                        0 => 65536,
                        1 => return Err(Error::Port(DATA)),
                        n => u64::from(n),
                    };
                    // A running rate generator finishes its current period.
                    self.pending = Some((tick + remaining.max(1), period));
                    if self.period == 0 {
                        self.deadline = cycles_at(tick + 1 + period);
                    }
                    self.low_write = None;
                } else {
                    self.low_write = Some(byte);
                }
            }
            (DATA, None) => {
                if let Some(status) = self.status.take() {
                    return Ok(status);
                }
                let count = self.count.unwrap_or(remaining as u16);
                let result = if self.high_next {
                    self.count = None;
                    (count >> 8) as u8
                } else {
                    count as u8
                };
                self.high_next = !self.high_next;
                return Ok(result);
            }
            _ => return Err(Error::Port(port)),
        }
        Ok(0)
    }
}

// Mode 3 alternates halves of a divisor. An odd extra tick belongs to OUT high.
#[derive(Default)]
struct Square {
    period: u64,
    origin: u64,
    starts_low: bool,
    pending: Option<(u64, u64, bool)>,
}

impl Square {
    fn update(&mut self, now: u64) {
        if let Some((edge, period, high)) = self.pending {
            if now >= edge {
                self.period = period;
                self.origin = edge;
                self.pending = None;
                self.starts_low = !high;
            }
        }
    }

    fn phase(&self, now: u64) -> (bool, u64) {
        if self.period == 0 || now < self.origin {
            return (true, 0);
        }
        let high = self.period.div_ceil(2);
        let offset = if self.starts_low { high } else { 0 };
        let tick = (now - self.origin + offset) % self.period;
        if tick < high {
            (true, high - tick)
        } else {
            (false, self.period - tick)
        }
    }

    fn load(&mut self, now: u64, period: u64, gate: bool) {
        let (high, left) = self.phase(now);
        if gate && left > 0 {
            // A new divisor takes effect at the end of the current half-cycle.
            self.pending = Some((now + left, period, !high));
        } else {
            *self = Self {
                period,
                origin: now + 1,
                ..Self::default()
            };
        }
    }

    fn restart(&mut self, now: u64) {
        if let Some((_, period, _)) = self.pending.take() {
            self.period = period;
        }
        self.starts_low = false;
        self.origin = now + 1;
    }
}

// Counter 2 is wired to the PC speaker gate on the EFI board. Binary mode
// zero counts only while GATE is high. OUT stays high after terminal count.
#[derive(Default)]
pub(super) struct Counter2 {
    port: u8,
    programmed: bool,
    square: Option<Square>,
    low: Option<u8>,
    remaining: Option<u64>,
    terminal: bool,
    high_next: bool,
    latched: Option<u16>,
    last: u64,
}

impl Counter2 {
    pub(super) fn access(
        &mut self,
        port: u16,
        value: Option<u8>,
        cycles: u64,
    ) -> Result<u8, Error> {
        let now = ticks_at(cycles);
        if self.port & 1 != 0 {
            if let Some(left) = &mut self.remaining {
                let ticks = now.saturating_sub(self.last);
                // Mode 0 keeps counting modulo 65536 after OUT rises.
                if ticks >= *left {
                    self.terminal = true;
                    *left = left.wrapping_sub(ticks) & 0xffff;
                } else {
                    *left -= ticks;
                }
            }
        }
        self.last = now;
        if let Some(s) = &mut self.square {
            s.update(now);
        }
        match (port, value) {
            (COMMAND, Some(cmd @ (0xb0 | 0xb6))) => {
                self.square = (cmd == 0xb6).then(Square::default);
                self.programmed = true;
                self.high_next = false;
                self.latched = None;
                self.terminal = false;
                self.low = None;
                self.remaining = None;
            }
            (COMMAND, Some(0x80..=0x8f)) if self.remaining.is_some() => {
                self.latched
                    .get_or_insert(self.remaining.ok_or(Error::Port(port))? as u16);
            }
            (0x42, None) if self.square.is_none() => {
                let count = self
                    .latched
                    .or(self.remaining.map(|n| n as u16))
                    .ok_or(Error::Port(port))?;
                // Without a latch, the two bytes sample separate clock instants.
                let byte = if self.high_next {
                    self.latched = None;
                    (count >> 8) as u8
                } else {
                    count as u8
                };
                self.high_next = !self.high_next;
                return Ok(byte);
            }
            (0x42, Some(v)) if self.programmed => {
                self.terminal = false;
                if let Some(low) = self.low.take() {
                    let n = u16::from_le_bytes([low, v]);
                    let period = if n == 0 { 65536 } else { u64::from(n) };
                    if let Some(s) = &mut self.square {
                        if period == 1 {
                            return Err(Error::Port(port));
                        }
                        s.load(now, period, self.port & 1 != 0);
                    } else {
                        self.remaining = Some(period);
                    }
                } else {
                    self.remaining = None;
                    self.low = Some(v);
                }
            }
            (0x61, Some(v)) => {
                if (v ^ self.port) & 1 != 0 {
                    if let Some(s) = &mut self.square {
                        s.restart(now);
                    }
                }
                self.port = v & 3;
            }
            (0x61, None) => {
                let high = match &self.square {
                    Some(s) => self.port & 1 == 0 || s.phase(now).0,
                    None => self.terminal,
                };
                return Ok(self.port | (u8::from(high) << 5));
            }
            _ => return Err(Error::Port(port)),
        }
        Ok(0)
    }
}

#[test]
fn efi_grub_speaker_square_wave_gate_reload_and_mode_switch() {
    let mut c = Counter2::default();
    let mut access = |port, value, tick| c.access(port, value, cycles_at(tick));
    access(COMMAND, Some(0xb6), 0).unwrap();
    access(0x42, Some(5), 0).unwrap();
    access(0x42, Some(0), 0).unwrap();
    assert_eq!(access(0x61, None, 8), Ok(32));
    access(0x61, Some(3), 10).unwrap();
    for (tick, out) in [(11, 35), (13, 35), (14, 3), (15, 3), (16, 35)] {
        assert_eq!(access(0x61, None, tick), Ok(out));
    }
    access(0x42, Some(4), 17).unwrap();
    access(0x42, Some(0), 17).unwrap();
    for (tick, out) in [(18, 35), (19, 3), (20, 3), (21, 35), (23, 3)] {
        assert_eq!(access(0x61, None, tick), Ok(out));
    }
    access(0x61, Some(2), 23).unwrap();
    assert_eq!(access(0x61, None, 23), Ok(34));
    access(0x61, Some(1), 25).unwrap();
    assert_eq!(access(0x61, None, 27), Ok(33));
    assert_eq!(access(0x61, None, 28), Ok(1));
    access(COMMAND, Some(0xb0), 29).unwrap();
    assert_eq!(access(0x61, None, 29), Ok(1));
    assert_eq!(access(COMMAND, Some(0xb4), 30), Err(Error::Port(COMMAND)));
}

#[test]
fn efi_counter_two_respects_gate_low_high_reload_and_terminal_count() {
    let mut c = Counter2::default();
    assert_eq!(c.access(0x42, Some(0), 0), Err(Error::Port(0x42)));
    for (port, value) in [(COMMAND, 0xb0), (0x42, 255), (0x42, 255)] {
        c.access(port, Some(value), 0).unwrap();
    }
    c.access(0x61, Some(1), cycles_at(200)).unwrap();
    c.access(0x61, Some(0), cycles_at(300)).unwrap();
    assert_eq!(c.access(0x61, None, cycles_at(80000)), Ok(0));
    c.access(0x61, Some(1), cycles_at(80000)).unwrap();
    assert_eq!(c.access(0x61, None, cycles_at(145435) - 1), Ok(1));
    assert_eq!(c.access(0x61, None, cycles_at(145435)), Ok(33));
    let cycle = cycles_at(150000);
    c.access(0x42, Some(0), cycle).unwrap();
    c.access(0x42, Some(0), cycle).unwrap();
    assert_eq!(c.access(0x61, None, cycles_at(215535)), Ok(1));
    assert_eq!(c.access(0x61, None, cycles_at(215536)), Ok(33));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{events::Machine, io::Width};

    impl Pit {
        fn read(&mut self, tick: u64) -> u8 {
            self.access(DATA, None, tick).unwrap()
        }
        fn command(&mut self, tick: u64, cmd: u8) {
            self.access(COMMAND, Some(cmd), tick).unwrap();
        }
        fn load(&mut self, tick: u64, divisor: u16) {
            for byte in divisor.to_le_bytes() {
                self.access(DATA, Some(byte), tick).unwrap();
            }
        }
    }

    #[test]
    fn read_back_retains_unread_status_and_count_independently() {
        let mut pit = Pit::default();
        pit.command(65535, 0xc2);
        pit.command(65536, 0xc2);
        assert_eq!(pit.read(65536), 0x34);
        pit.command(65537, 0xc2);
        assert_eq!(pit.read(65537), 0xb4);
        assert_eq!(pit.read(65537), 1);
        pit.command(65538, 0xd2);
        assert_eq!(pit.read(65538), 0);
        pit.command(65539, 0);
        assert_eq!(pit.read(65539), 0xfd);
        assert_eq!(pit.read(70000), 0xff);
    }

    #[test]
    fn mode_two_load_and_reload_obey_clock_boundaries() {
        let mut pit = Pit::default();
        pit.command(4, 0x34);
        pit.load(5, 3);
        pit.command(5, 0xe2);
        assert_eq!(pit.read(6), 0xf4);
        pit.load(7, 0);
        for (tick, status, expected) in [
            (7, 0xf4, 2u16),
            (8, 0x74, 1),
            (9, 0xb4, 0),
            (10, 0xb4, 65535),
        ] {
            pit.command(tick, 0xc2);
            assert_eq!(pit.read(tick), status);
            assert_eq!(
                u16::from_le_bytes([pit.read(tick), pit.read(tick)]),
                expected
            );
        }
    }

    #[test]
    fn unsupported_controls_and_io_permissions_leave_sample_intact() {
        let mut m = Machine::default();
        m.frame.gpr[0] = 0xabcdc2;
        m.control.cpl = 3;
        assert_eq!(m.port(COMMAND, Width::Byte, true), Err(Error::Privilege));
        m.control.cpl = 0;
        m.cycles = 100_000_000;
        m.port(COMMAND, Width::Byte, true).unwrap();
        for invalid in [0x35, 0x36, 0x74, 0xb4, 0xc4, 0xc6] {
            m.frame.gpr[0] = 0xabcd00 | invalid;
            assert_eq!(
                m.port(COMMAND, Width::Byte, true),
                Err(Error::Port(COMMAND))
            );
        }
        assert_eq!(
            m.port(COMMAND, Width::Byte, false),
            Err(Error::Port(COMMAND))
        );
        for width in [Width::Word, Width::Dword] {
            assert_eq!(m.port(DATA, width, false), Err(Error::Port(DATA)));
        }
        let mut other = Machine::default();
        other.port(DATA, Width::Byte, false).unwrap();
        assert_eq!(other.frame.gpr[0], 0);
        let [lo, hi] = (0u16.wrapping_sub(1_193_182u32 as u16)).to_le_bytes();
        for b in [0xb4, lo, hi] {
            m.cycles += 100_000;
            m.port(DATA, Width::Byte, false).unwrap();
            assert_eq!(m.frame.gpr[0], 0xabcd00 | u64::from(b));
        }
    }
}

#[test]
fn efi_linux_pit_channel_two_reads_live_or_latched_low_and_high_bytes() {
    let mut c = Counter2::default();
    let mut access = |port, value, tick| c.access(port, value, cycles_at(tick));
    assert_eq!(access(0x42, None, 0), Err(Error::Port(0x42)));
    for (p, v) in [(0x61, 1), (COMMAND, 0xb0), (0x42, 0xff), (0x42, 0xff)] {
        access(p, Some(v), 0).unwrap();
    }
    assert_eq!(access(0x42, None, 0), Ok(0xff));
    assert_eq!(access(0x42, None, 256), Ok(0xfe));
    access(COMMAND, Some(0x80), 257).unwrap();
    access(COMMAND, Some(0x80), 513).unwrap();
    assert_eq!(access(0x42, None, 514), Ok(0xfe));
    assert_eq!(access(0x42, None, 515), Ok(0xfe));
    access(0x61, Some(0), 516).unwrap();
    assert_eq!(access(0x42, None, 800), Ok(0xfb));
    assert_eq!(access(0x42, None, 900), Ok(0xfd));
    access(0x61, Some(1), 1000).unwrap();
    assert_eq!(access(0x61, None, 66019), Ok(0x21));
    assert_eq!(access(0x42, None, 66020), Ok(0xff));
    assert_eq!(access(0x42, None, 66020), Ok(0xff));
    assert_eq!(access(0x61, None, 66020), Ok(0x21));
    access(COMMAND, Some(0xb0), 66021).unwrap();
    assert_eq!(access(0x61, None, 66021), Ok(1));
}
