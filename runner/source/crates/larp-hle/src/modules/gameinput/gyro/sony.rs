//! The motion sensors in the DualSense's and DualShock 4's reports, and the
//! calibration each pad was given in the factory. The layouts are the ones
//! Linux's `hid-playstation` reads.

use std::time::Instant;

use super::super::playstation::Sony;
use super::motion::{Clock, Sample};

/// Degrees a second a count of the gyro is without a calibration: both pads
/// measure 2000 degrees a second over the range of 16 bits.
const NOMINAL: f32 = 2000.0 / 32768.0;
/// g a count of the accelerometer is.
const G: f32 = 1.0 / 8192.0;

/// What a report says, in the sensor's own counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) struct Counts {
    pub gyro: [i16; 3],
    pub accel: [i16; 3],
    pub clock: u32,
}

fn le16(bytes: &[u8], at: usize) -> Option<i16> {
    Some(i16::from_le_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]))
}

fn three(bytes: &[u8], at: usize) -> Option<[i16; 3]> {
    Some([le16(bytes, at)?, le16(bytes, at + 2)?, le16(bytes, at + 4)?])
}

/// The motion sensors in one input report; `None` from the short report a pad
/// on Bluetooth sends at first, and from anything else without them.
pub(in super::super) fn counts(pad: Sony, report: &[u8], bluetooth: bool) -> Option<Counts> {
    // Where the pad's own part starts, past the ids.
    let (at, whole) = match (pad, report.first()?, bluetooth) {
        (Sony::DualSense, 0x01, false) => (1, 64),
        (Sony::DualSense, 0x31, true) => (2, 78),
        (Sony::DualShock4, 0x01, false) => (1, 64),
        (Sony::DualShock4, 0x11, _) => (3, 78),
        _ => return None,
    };
    if report.len() < whole {
        return None;
    }
    let u16_at = |at: usize| le16(report, at).map(|v| u32::from(v as u16));
    Some(match pad {
        Sony::DualSense => Counts {
            gyro: three(report, at + 15)?,
            accel: three(report, at + 21)?,
            clock: u16_at(at + 27)? | u16_at(at + 29)? << 16,
        },
        Sony::DualShock4 => Counts {
            gyro: three(report, at + 12)?,
            accel: three(report, at + 18)?,
            clock: u16_at(at + 9)?,
        },
    })
}

/// Degrees a second for each count of the three axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in super::super) struct Scale {
    pub per_count: [f32; 3],
    /// The pad's own calibration, not [`NOMINAL`].
    pub factory: bool,
}

impl Default for Scale {
    fn default() -> Self {
        Scale { per_count: [NOMINAL; 3], factory: false }
    }
}

/// The calibration feature report (0x05; the DualShock 4's over USB 0x02): what
/// each axis read while the pad was turned one way and the other at a known
/// speed. The DualShock 4 orders these six by direction over Bluetooth and by
/// axis over USB, as the DualSense always does. A pad that gives nothing
/// sensible, as copies do, has the nominal scale. The rest offsets in it are
/// part of these readings; the offset of the day is measured instead
/// ([`super::motion::Rest`]).
pub(in super::super) fn factory(report: &[u8]) -> Scale {
    let read = |order: [usize; 6]| -> Option<[f32; 3]> {
        let speed = i32::from(le16(report, 19)?) + i32::from(le16(report, 21)?);
        let mut per_count = [0.0; 3];
        for (axis, scale) in per_count.iter_mut().enumerate() {
            let offset = i32::from(le16(report, 1 + 2 * axis)?);
            let plus = i32::from(le16(report, order[2 * axis])?) - offset;
            let minus = i32::from(le16(report, order[2 * axis + 1])?) - offset;
            if plus <= 0 || minus >= 0 {
                return None;
            }
            *scale = speed as f32 / (plus - minus) as f32;
            if !(0.5..2.0).contains(&(*scale / NOMINAL)) {
                return None;
            }
        }
        Some(per_count)
    };
    // The wrong order puts readings of one direction in both places, which the
    // signs show.
    read([7, 9, 11, 13, 15, 17])
        .or_else(|| read([7, 13, 9, 15, 11, 17]))
        .map_or_else(Scale::default, |per_count| Scale { per_count, factory: true })
}

/// Turns a pad's reports into readings.
#[derive(Debug)]
pub(in super::super) struct Reader {
    pad: Sony,
    scale: Scale,
    clock: Clock,
}

impl Reader {
    pub fn new(pad: Sony, scale: Scale) -> Self {
        let clock = match pad {
            Sony::DualSense => Clock::DUALSENSE,
            Sony::DualShock4 => Clock::DUALSHOCK4,
        };
        Reader { pad, scale, clock }
    }

    pub fn sample(&mut self, report: &[u8], bluetooth: bool, now: Instant) -> Option<Sample> {
        let counts = counts(self.pad, report, bluetooth)?;
        Some(Sample {
            gyro: std::array::from_fn(|i| f32::from(counts.gyro[i]) * self.scale.per_count[i]),
            accel: counts.accel.map(|v| f32::from(v) * G),
            dt: self.clock.step(counts.clock, now),
        })
    }

    pub fn reset(&mut self) {
        self.clock.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const COUNTS: Counts = Counts { gyro: [100, -200, 300], accel: [-4_096, 8_192, 77], clock: 0x1234 };

    fn put(report: &mut [u8], at: usize, values: &[i16]) {
        for (i, v) in values.iter().enumerate() {
            report[at + 2 * i..at + 2 * i + 2].copy_from_slice(&v.to_le_bytes());
        }
    }

    /// A report of `pad` that says `counts`, with 0x5A everywhere else.
    fn report(pad: Sony, bluetooth: bool, counts: Counts) -> Vec<u8> {
        let (id, len, clock, gyro, accel) = match (pad, bluetooth) {
            (Sony::DualSense, false) => (0x01, 64, 28, 16, 22),
            (Sony::DualSense, true) => (0x31, 78, 29, 17, 23),
            (Sony::DualShock4, false) => (0x01, 64, 10, 13, 19),
            (Sony::DualShock4, true) => (0x11, 78, 12, 15, 21),
        };
        let mut report = vec![0x5A; len];
        report[0] = id;
        put(&mut report, gyro, &counts.gyro);
        put(&mut report, accel, &counts.accel);
        let clock_bytes = counts.clock.to_le_bytes();
        let bytes = if pad == Sony::DualSense { 4 } else { 2 };
        report[clock..clock + bytes].copy_from_slice(&clock_bytes[..bytes]);
        report
    }

    #[test]
    fn the_sensors_are_read_from_both_pads_over_both_connections() {
        for pad in [Sony::DualSense, Sony::DualShock4] {
            for bluetooth in [false, true] {
                let mut wanted = COUNTS;
                if pad == Sony::DualSense {
                    wanted.clock = 0x89AB_CDEF;
                }
                let mut bytes = report(pad, bluetooth, wanted);
                assert_eq!(counts(pad, &bytes, bluetooth), Some(wanted), "{pad:?} {bluetooth}");
                // Windows hands over the longest report's room.
                bytes.resize(547, 0);
                assert_eq!(counts(pad, &bytes, bluetooth), Some(wanted));
                assert_eq!(counts(pad, &bytes[..40], bluetooth), None);
            }
        }
    }

    #[test]
    fn the_short_bluetooth_reports_have_no_sensors() {
        for pad in [Sony::DualSense, Sony::DualShock4] {
            let mut short = vec![0; 78];
            short[0] = 0x01;
            assert_eq!(counts(pad, &short, true), None);
            assert_eq!(counts(pad, &[], true), None);
            assert_eq!(counts(pad, &[0x05; 64], false), None);
        }
    }

    /// A calibration as a real pad's: 540 degrees a second either way.
    fn calibration(offset: [i16; 3], plus: [i16; 3], minus: [i16; 3], by_axis: bool) -> Vec<u8> {
        let mut report = vec![0; 41];
        report[0] = 0x05;
        put(&mut report, 1, &offset);
        for i in 0..3 {
            let (p, m) = if by_axis { (7 + 4 * i, 9 + 4 * i) } else { (7 + 2 * i, 13 + 2 * i) };
            put(&mut report, p, &[plus[i]]);
            put(&mut report, m, &[minus[i]]);
        }
        put(&mut report, 19, &[540, 540]);
        report
    }

    #[test]
    fn the_factory_calibration_is_read_in_both_orders() {
        let (offset, plus, minus) = ([-3, 5, 1], [8_837, 8_905, 8_861], [-8_843, -8_895, -8_859]);
        for by_axis in [true, false] {
            let scale = factory(&calibration(offset, plus, minus, by_axis));
            assert!(scale.factory);
            for i in 0..3 {
                let wanted = 1_080.0 / (f32::from(plus[i]) - f32::from(minus[i]));
                assert!((scale.per_count[i] - wanted).abs() < 1e-7, "{by_axis} {i}");
            }
        }
    }

    #[test]
    fn a_pad_without_a_sensible_calibration_gets_the_nominal_scale() {
        let good = calibration([0; 3], [8_800; 3], [-8_800; 3], true);
        assert!(factory(&good).factory);
        assert_eq!(factory(&[]), Scale::default());
        assert_eq!(factory(&good[..20]), Scale::default());
        assert_eq!(factory(&vec![0; 41]), Scale::default());
        assert_eq!(factory(&vec![0xFF; 41]), Scale::default());
        // Ten times too fast.
        let odd = calibration([0; 3], [880; 3], [-880; 3], true);
        assert_eq!(factory(&odd), Scale::default());
        // 2000 degrees a second at the end of the range.
        assert!((Scale::default().per_count[0] * 32_768.0 - 2_000.0).abs() < 0.01);
    }

    #[test]
    fn a_quarter_turn_in_reports_adds_up_to_a_quarter_turn() {
        for (pad, tick) in [(Sony::DualSense, 1.0 / 3.0), (Sony::DualShock4, 16.0 / 3.0)] {
            for (bluetooth, period_us) in [(false, 4_000u32), (true, 1_250)] {
                let mut reader = Reader::new(pad, Scale::default());
                let start = Instant::now();
                // 90 degrees a second for a second, about y.
                let count = (90.0 / Scale::default().per_count[1]) as i16;
                let turned: f32 = (0..=1_000_000 / period_us)
                    .map(|i| {
                        let us = i * period_us;
                        let clock = (f64::from(us) / tick) as u32;
                        let clock = if pad == Sony::DualShock4 { clock & 0xFFFF } else { clock };
                        let bytes = report(pad, bluetooth, Counts { gyro: [0, count, 0], accel: [0, 8_192, 0], clock });
                        // Reports arrive in clumps; only the sensor's clock counts.
                        let came = start + Duration::from_micros(u64::from(us / 8_000 * 8_000));
                        let sample = reader.sample(&bytes, bluetooth, came).unwrap();
                        assert!((sample.accel[1] - 1.0).abs() < 1e-3);
                        sample.gyro[1] * sample.dt
                    })
                    .sum();
                assert!((turned - 90.0).abs() < 0.1, "{pad:?} {bluetooth}: {turned}");
            }
        }
    }
}
