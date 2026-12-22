//! Direct-boot CMOS profile. Deterministic UTC calendar, BCD and 24-hour mode.
use super::events::Error;

const HZ: u64 = 100_000_000;
const DAY: u64 = 86400;
const START_YEAR: u64 = 2026;
// December 22 at 00:00:00 UTC, zero-based day in a non-leap year.
const START_DAY: u64 = 355;

pub(super) struct Rtc {
    selector: u8,
    cmos: [u8; 128],
    last_ack: u64,
}

impl Default for Rtc {
    fn default() -> Self {
        Self {
            selector: 0,
            cmos: [0; 128],
            last_ack: 0,
        }
    }
}

fn bcd(n: u64) -> u8 {
    ((n / 10) * 16 + n % 10) as u8
}

fn date(days: u64) -> (u64, u64, u64) {
    // Gregorian years repeat after 146097 days.
    let total = START_DAY + days;
    let mut year = START_YEAR + total / 146097 * 400;
    let mut day = total % 146097;
    loop {
        let leap = match year % 400 {
            0 => true,
            100 | 200 | 300 => false,
            n => n & 3 == 0,
        };
        let span = 365 + u64::from(leap);
        if day < span {
            let months = [
                31,
                28 + u64::from(leap),
                31,
                30,
                31,
                30,
                31,
                31,
                30,
                31,
                30,
                31,
            ];
            let mut month = 1;
            for size in months {
                if day < size {
                    break;
                }
                day -= size;
                month += 1;
            }
            return (year, month, day + 1);
        }
        day -= span;
        year += 1;
    }
}

impl Rtc {
    pub(super) fn byte(&mut self, port: u16, value: Option<u8>, cycles: u64) -> Result<u8, Error> {
        if port == 0x70 {
            // Retain the NMI mask bit separately from the seven address bits.
            self.selector = value.ok_or(Error::Port(port))?;
            return Ok(0);
        }
        if port != 0x71 {
            return Err(Error::Port(port));
        }
        let index = usize::from(self.selector & 0x7f);
        if let Some(data) = value {
            match index {
                0x0a if data & 0x7f == 0x26 => (),
                0x0b if data == 2 => (),
                0x0c | 0x0d => (),
                0x0e..=0x31 | 0x33..=0x7f => self.cmos[index] = data,
                _ => return Err(Error::Port(port)),
            }
            return Ok(0);
        }
        let secs = cycles / HZ;
        let days = secs / DAY;
        Ok(match index {
            0 => bcd(secs % 60),
            2 => bcd(secs / 60 % 60),
            4 => bcd(secs / 3600 % 24),
            6 => bcd((2 + days) % 7 + 1),
            7 | 8 | 9 | 0x32 => {
                let (y, m, d) = date(days);
                bcd(match index {
                    7 => d,
                    8 => m,
                    9 => y % 100,
                    _ => y / 100 % 100,
                })
            }
            0x0a => 0x26 | if cycles % HZ >= HZ - 24400 { 0x80 } else { 0 },
            0x0b => 2,
            0x0c => {
                let old = std::mem::replace(&mut self.last_ack, cycles);
                // The alarm registers start at zero (midnight). IRQ8 is disabled.
                let periodic = |c: u64| u128::from(c) * 1024 / u128::from(HZ);
                (u8::from(periodic(cycles) > periodic(old)) << 6)
                    | (u8::from(days > old / HZ / DAY) << 5)
                    | (u8::from(secs > old / HZ) << 4)
            }
            0x0d => 0x80,
            _ => self.cmos[index],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{events::Machine, io::Width};

    impl Rtc {
        fn read(&mut self, index: u8, cycles: u64) -> u8 {
            self.byte(0x70, Some(index), cycles).unwrap();
            self.byte(0x71, None, cycles).unwrap()
        }
    }

    #[test]
    fn calendar_rolls_through_midnight_leap_day_and_centuries() {
        let mut rtc = Rtc::default();
        let mut calendar = |seconds| [0x32, 9, 8, 7, 6, 4, 2, 0].map(|r| rtc.read(r, seconds * HZ));
        assert_eq!(calendar(0), [0x20, 0x26, 0x12, 0x22, 3, 0, 0, 0]);
        assert_eq!(
            calendar(10 * DAY - 1),
            [0x20, 0x26, 0x12, 0x31, 5, 0x23, 0x59, 0x59]
        );
        assert_eq!(calendar(10 * DAY), [0x20, 0x27, 1, 1, 6, 0, 0, 0]);
        assert_eq!(calendar(434 * DAY), [0x20, 0x28, 2, 0x29, 3, 0, 0, 0]);
        assert_eq!(calendar(26732 * DAY), [0x21, 0, 3, 1, 2, 0, 0, 0]);
        assert_eq!(date(146097), (2426, 12, 22));
    }

    #[test]
    fn update_window_and_flags_are_derived_from_virtual_time() {
        let mut r = Rtc::default();
        assert_eq!(r.read(0x8a, HZ - 24401), 0x26);
        assert_eq!(r.read(0x0a, HZ - 24400), 0xa6);
        assert_eq!(r.read(0x0a, HZ), 0x26);
        assert_eq!(r.read(0x0c, HZ), 0x50);
        assert_eq!(r.read(0x0c, HZ), 0);
        assert_eq!(r.read(0x0c, HZ + 97657), 0x40);
        assert_eq!(r.read(0x0c, DAY * HZ), 0x70);
        assert_eq!(r.read(0x0b, DAY * HZ), 2);
        assert_eq!(r.read(0x0d, DAY * HZ), 0x80);
    }

    #[test]
    fn local_cmos_never_forwards_ports_or_accepts_unimplemented_alarm_modes() {
        let mut m = Machine::default();
        m.frame.gpr[0] = 0x94;
        m.port(0x70, Width::Byte, true).unwrap();
        m.frame.gpr[0] = 0x5a;
        m.port(0x71, Width::Byte, true).unwrap();
        assert_eq!(m.rtc.read(0x14, 0), 0x5a);
        assert_eq!(Rtc::default().read(0x14, 0), 0);
        assert_eq!(m.port(0x70, Width::Byte, false), Err(Error::Port(0x70)));
        assert_eq!(m.port(0x71, Width::Word, false), Err(Error::Port(0x71)));
        m.rtc.read(0x0b, 0);
        assert_eq!(m.port(0x71, Width::Byte, true), Err(Error::Port(0x71)));
        m.control.cpl = 3;
        assert_eq!(m.port(0x71, Width::Byte, false), Err(Error::Privilege));
    }
}
