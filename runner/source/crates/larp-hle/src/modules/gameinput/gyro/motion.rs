//! The arithmetic of gyro aiming: a sensor's clock, its rest offset, which way
//! is up, how much of a pad's rotation turns the view, and the steady hand.
//! Nothing here reads a pad or a setting.
//!
//! Axes are a pad's lying flat in front of the player, as SDL and Linux give
//! them: x to the right, y up, z towards the player. A positive rotation is
//! counter-clockwise seen from the axis' positive end, so +x tilts the front up,
//! +y turns left and +z leans left. Rates are degrees a second.

use std::time::Instant;

/// One reading of a pad's motion sensors.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(in super::super) struct Sample {
    /// Degrees a second about x, y, z.
    pub gyro: [f32; 3],
    /// What the pad feels, in g: up while it is still. Zeros where not known.
    pub accel: [f32; 3],
    /// Seconds this reading stands for.
    pub dt: f32,
}

/// The longest one reading may stand for. More is a pad that was away.
const LONGEST: f32 = 0.1;
/// Readings in a row with a sensor clock that stands still before the time
/// they arrive is taken instead.
const STUCK: u8 = 8;

/// Seconds between readings by the sensor's own counter.
#[derive(Debug)]
pub(in super::super) struct Clock {
    /// Nanoseconds, times 3, a count is.
    third_ns: u32,
    /// The counter's bits.
    bits: u32,
    last: Option<(u32, Instant)>,
    stuck: u8,
}

impl Clock {
    /// The DualSense's: 32 bits of a third of a microsecond.
    pub const DUALSENSE: Self = Self { third_ns: 1_000, bits: 32, last: None, stuck: 0 };
    /// The DualShock 4's: 16 bits of 16/3 microseconds.
    pub const DUALSHOCK4: Self = Self { third_ns: 16_000, bits: 16, last: None, stuck: 0 };

    /// The seconds since the reading before, for one stamped `count` that came
    /// at `now`. 0 for the first one, a repeated one and one after a gap.
    pub fn step(&mut self, count: u32, now: Instant) -> f32 {
        let Some((last, came)) = self.last.replace((count, now)) else {
            return 0.0;
        };
        let arrived = now.saturating_duration_since(came).as_secs_f32();
        // A gap the counter may have gone round in.
        if arrived > LONGEST {
            return 0.0;
        }
        let ticks = count.wrapping_sub(last) & (u32::MAX >> (32 - self.bits));
        if ticks == 0 {
            // Some copies of the pads send no time.
            self.stuck = self.stuck.saturating_add(1);
            return if self.stuck > STUCK { arrived } else { 0.0 };
        }
        self.stuck = 0;
        let seconds = (f64::from(ticks) * f64::from(self.third_ns) / 3e9) as f32;
        if seconds > LONGEST { 0.0 } else { seconds }
    }

    pub fn reset(&mut self) {
        self.last = None;
        self.stuck = 0;
    }
}

/// How long the pad must lie still for its rest offset to be measured.
const STILL_FOR: f32 = 1.0;
/// The most a still pad's readings differ within that time: each gyro axis in
/// degrees a second, each accelerometer axis in g. A hand moves more.
const STILL_GYRO: f32 = 1.0;
const STILL_ACCEL: f32 = 0.03;
/// No sensor is this far off at rest: a slow, even turn.
const MOST_OFFSET: f32 = 10.0;
/// A new measurement this near the offset only nudges it.
const NEAR: f32 = 1.0;
const NUDGE: f32 = 0.3;
/// Still measurements in a row that must agree on an offset that is not near.
const AGREE: u8 = 4;

/// The gyro's rest offset, measured whenever the pad lies still.
#[derive(Debug, Default)]
pub(in super::super) struct Rest {
    offset: [f32; 3],
    /// Still times measured so far.
    measured: u32,
    /// Still times in a row far from the offset, and their mean.
    other: u8,
    time: f32,
    count: u32,
    sum: [f64; 3],
    gyro: [(f32, f32); 3],
    accel: [(f32, f32); 3],
}

impl Rest {
    pub fn offset(&self) -> [f32; 3] {
        self.offset
    }

    pub fn measured(&self) -> u32 {
        self.measured
    }

    /// Without the offset.
    pub fn level(&self, gyro: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|i| gyro[i] - self.offset[i])
    }

    /// Starts the measurement over: the pad moved, or is in use.
    pub fn disturb(&mut self) {
        self.time = 0.0;
        self.count = 0;
    }

    /// Takes a raw reading; true when a still time ended with it and changed
    /// the offset.
    pub fn feed(&mut self, sample: &Sample) -> bool {
        if self.count == 0 {
            self.begin(sample);
            return false;
        }
        let spread = |ranges: &mut [(f32, f32); 3], values: [f32; 3], most: f32| {
            ranges.iter_mut().zip(values).fold(true, |still, (range, v)| {
                *range = (range.0.min(v), range.1.max(v));
                still && range.1 - range.0 <= most
            })
        };
        let still = spread(&mut self.gyro, sample.gyro, STILL_GYRO)
            & spread(&mut self.accel, sample.accel, STILL_ACCEL);
        if !still {
            self.begin(sample);
            return false;
        }
        self.time += sample.dt;
        self.count += 1;
        for (sum, v) in self.sum.iter_mut().zip(sample.gyro) {
            *sum += f64::from(v);
        }
        if self.time < STILL_FOR {
            return false;
        }
        let mean: [f32; 3] = std::array::from_fn(|i| (self.sum[i] / f64::from(self.count)) as f32);
        self.disturb();
        self.learn(mean)
    }

    fn begin(&mut self, sample: &Sample) {
        self.time = 0.0;
        self.count = 1;
        self.sum = sample.gyro.map(f64::from);
        self.gyro = sample.gyro.map(|v| (v, v));
        self.accel = sample.accel.map(|v| (v, v));
    }

    fn learn(&mut self, mean: [f32; 3]) -> bool {
        if mean.iter().any(|v| !v.is_finite() || v.abs() > MOST_OFFSET) {
            return false;
        }
        let near = mean.iter().zip(self.offset).all(|(m, o)| (m - o).abs() <= NEAR);
        if self.measured == 0 {
            self.offset = mean;
        } else if near {
            self.other = 0;
            for (o, m) in self.offset.iter_mut().zip(mean) {
                *o += (m - *o) * NUDGE;
            }
        } else {
            self.other += 1;
            if self.other < AGREE {
                return false;
            }
            self.other = 0;
            self.offset = mean;
        }
        self.measured += 1;
        true
    }
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn length(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// How long the accelerometer takes to correct [`Up`].
const UP_SECONDS: f32 = 0.5;

/// Which way is up, seen from the pad: turned along with the gyro, and drawn
/// towards what the accelerometer feels while the pad is not shaken.
#[derive(Debug)]
pub(in super::super) struct Up {
    up: [f32; 3],
    known: bool,
}

impl Default for Up {
    fn default() -> Self {
        // Flat, until the accelerometer says otherwise.
        Up { up: [0.0, 1.0, 0.0], known: false }
    }
}

impl Up {
    /// The direction after a reading whose gyro is `gyro` without its offset.
    pub fn feed(&mut self, sample: &Sample, gyro: [f32; 3]) -> [f32; 3] {
        let g = length(sample.accel);
        let felt = (0.5..2.0).contains(&g).then(|| sample.accel.map(|v| v / g));
        if !self.known {
            if let Some(felt) = felt {
                self.up = felt;
                self.known = true;
            }
            return self.up;
        }
        // A direction fixed in the world turns the other way for the pad.
        let turned = cross(self.up, gyro.map(|v| v.to_radians() * sample.dt));
        let mut up: [f32; 3] = std::array::from_fn(|i| self.up[i] + turned[i]);
        if let Some(felt) = felt {
            let share = 1.0 - (-sample.dt / UP_SECONDS).exp();
            for (u, f) in up.iter_mut().zip(felt) {
                *u += (f - *u) * share;
            }
        }
        let l = length(up);
        if l.is_finite() && l > 1e-3 {
            self.up = up.map(|v| v / l);
        }
        self.up
    }
}

/// Which rotation of the pad turns the view sideways.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum Axis {
    /// Turning it like a steering column seen from above.
    Yaw,
    /// Leaning it like a steering wheel.
    Roll,
    /// Whatever the player does about the world's up, however the pad is held.
    Both,
}

/// How far from upright the turn may be before it counts less (about 45
/// degrees), as "player space" does in GyroWiki and JoyShockMapper.
const RELAX: f32 = std::f32::consts::SQRT_2;

/// How fast the view should turn left, for the pad's rates and `up`.
pub(in super::super) fn turn_left(axis: Axis, gyro: [f32; 3], up: [f32; 3]) -> f32 {
    let [_, yaw, roll] = gyro;
    match axis {
        Axis::Yaw => yaw,
        Axis::Roll => roll,
        Axis::Both => {
            let world = yaw * up[1] + roll * up[2];
            (world.abs() * RELAX).min(yaw.hypot(roll)).copysign(world)
        }
    }
}

/// How long the smoothing of slow motion lasts.
const SMOOTH_SECONDS: f32 = 0.03;

/// The steady hand. Motion slower than its strength (degrees a second) is
/// smoothed a little and made slower still, the more the slower it is, so there
/// is no edge to feel; motion of twice the strength and more passes untouched
/// and at once.
#[derive(Debug, Default)]
pub(in super::super) struct Steady {
    smooth: [f32; 2],
}

impl Steady {
    pub fn step(&mut self, rate: [f32; 2], strength: f32, dt: f32) -> [f32; 2] {
        if strength <= 0.0 {
            self.smooth = [0.0; 2];
            return rate;
        }
        let direct = ((rate[0].hypot(rate[1]) - strength) / strength).clamp(0.0, 1.0);
        let share = 1.0 - (-dt / SMOOTH_SECONDS).exp();
        let mut out = [0.0; 2];
        for i in 0..2 {
            self.smooth[i] += (rate[i] * (1.0 - direct) - self.smooth[i]) * share;
            out[i] = rate[i] * direct + self.smooth[i];
        }
        let speed = out[0].hypot(out[1]);
        if speed < strength {
            out = out.map(|v| v * speed / strength);
        }
        out
    }

    pub fn reset(&mut self) {
        self.smooth = [0.0; 2];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn near(a: f32, b: f32, by: f32) {
        assert!((a - b).abs() <= by, "{a} is not {b}");
    }

    #[test]
    fn each_pads_clock_gives_seconds_and_goes_round() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut clock = Clock::DUALSENSE;
        assert_eq!(clock.step(u32::MAX - 5_999, at(0)), 0.0);
        // 4 ms are 12000 thirds of a microsecond, over the counter's end.
        near(clock.step(6_000, at(4)), 0.004, 1e-7);
        near(clock.step(18_000, at(8)), 0.004, 1e-7);
        let mut clock = Clock::DUALSHOCK4;
        assert_eq!(clock.step(65_000, at(0)), 0.0);
        // 750 counts of 16/3 microseconds.
        near(clock.step(65_000 + 750 - 65_536, at(4)), 0.004, 1e-7);
        // A pad that was away: the counter may have gone round.
        assert_eq!(clock.step(900, at(900)), 0.0);
        near(clock.step(1_650, at(904)), 0.004, 1e-7);
        clock.reset();
        assert_eq!(clock.step(2_400, at(908)), 0.0);
    }

    #[test]
    fn a_clock_that_stands_still_is_replaced_by_the_time_of_arrival() {
        let start = Instant::now();
        let mut clock = Clock::DUALSENSE;
        let total: f32 = (0..1_000u64).map(|i| clock.step(7, start + Duration::from_millis(4 * i))).sum();
        // The first few are lost, then every one counts.
        near(total, 4.0 - 0.036, 0.005);
        // The same report twice does not count twice.
        let mut clock = Clock::DUALSENSE;
        let total: f32 = (0..500u32)
            .map(|i| clock.step(i / 2 * 12_000, start + Duration::from_millis(u64::from(2 * i))))
            .sum();
        near(total, 249.0 * 0.004, 1e-4);
    }

    /// `seconds` of a pad at 250 readings a second, by the reading's number.
    fn hold(rest: &mut Rest, seconds: f32, gyro: impl Fn(u32) -> [f32; 3]) -> u32 {
        (0..(seconds * 250.0) as u32)
            .filter(|&i| rest.feed(&Sample { gyro: gyro(i), accel: [0.0, 1.0, 0.0], dt: 0.004 }))
            .count() as u32
    }

    fn noise(i: u32) -> f32 {
        ((i.wrapping_mul(2_654_435_761) >> 16) as f32 / 65_535.0 - 0.5) * 0.4
    }

    #[test]
    fn a_pad_lying_still_loses_its_offset() {
        let mut rest = Rest::default();
        let off = [0.8, -1.4, 0.3];
        assert_eq!(hold(&mut rest, 0.9, |i| off.map(|v| v + noise(i))), 0);
        assert_eq!(rest.offset(), [0.0; 3]);
        assert!(hold(&mut rest, 2.0, |i| off.map(|v| v + noise(i))) >= 1);
        for (got, want) in rest.offset().iter().zip(off) {
            near(*got, want, 0.05);
        }
        near(rest.level([0.8, -1.4, 10.3])[2], 10.0, 0.05);
        // It warms up: the offset follows.
        let warm = [1.2, -1.0, 0.3];
        hold(&mut rest, 20.0, |i| warm.map(|v| v + noise(i)));
        for (got, want) in rest.offset().iter().zip(warm) {
            near(*got, want, 0.05);
        }
    }

    #[test]
    fn a_hand_or_a_slow_turn_is_not_a_rest_offset() {
        let mut rest = Rest::default();
        // A hand trembles more than a table.
        assert_eq!(hold(&mut rest, 10.0, |i| [(i as f32 * 0.2).sin(), 3.0, 0.0]), 0);
        // An even turn, too fast for any offset.
        assert_eq!(hold(&mut rest, 10.0, |_| [0.0, 25.0, 0.0]), 0);
        assert_eq!(rest.offset(), [0.0; 3]);
        hold(&mut rest, 1.1, |_| [0.1, 0.1, 0.1]);
        near(rest.offset()[1], 0.1, 1e-3);
        // Once it is known, a short even turn does not move it, a long rest does.
        hold(&mut rest, 2.5, |_| [0.1, 4.0, 0.1]);
        near(rest.offset()[1], 0.1, 1e-3);
        hold(&mut rest, 3.0, |_| [0.1, 4.0, 0.1]);
        near(rest.offset()[1], 4.0, 1e-3);
        // Moving the pad about without turning it is not lying still either.
        let mut rest = Rest::default();
        for i in 0..2_000 {
            let accel = [(i as f32 * 0.05).sin() * 0.1, 1.0, 0.0];
            assert!(!rest.feed(&Sample { gyro: [1.0; 3], accel, dt: 0.004 }));
        }
    }

    #[test]
    fn up_follows_the_pad_and_the_accelerometer() {
        let mut up = Up::default();
        let flat = Sample { gyro: [0.0; 3], accel: [0.0, 1.0, 0.0], dt: 0.004 };
        assert_eq!(up.feed(&flat, [0.0; 3]), [0.0, 1.0, 0.0]);
        // The front raised by 90 degrees in half a second, nothing felt that counts.
        let mut got = [0.0; 3];
        for _ in 0..125 {
            got = up.feed(&Sample { accel: [0.0; 3], ..flat }, [180.0, 0.0, 0.0]);
        }
        near(got[1], 0.0, 0.01);
        near(got[2], -1.0, 0.01);
        // A shake has no say; at rest the accelerometer has the last word.
        got = up.feed(&Sample { accel: [0.0, 5.0, 0.0], ..flat }, [0.0; 3]);
        near(got[2], -1.0, 0.01);
        for _ in 0..1_500 {
            got = up.feed(&flat, [0.0; 3]);
        }
        near(got[1], 1.0, 1e-3);
    }

    #[test]
    fn turning_left_is_left_however_the_pad_is_held() {
        let flat = [0.0, 1.0, 0.0];
        assert_eq!(turn_left(Axis::Yaw, [5.0, 10.0, 3.0], flat), 10.0);
        assert_eq!(turn_left(Axis::Roll, [5.0, 10.0, 3.0], flat), 3.0);
        near(turn_left(Axis::Both, [5.0, 10.0, 0.0], flat), 10.0, 1e-4);
        near(turn_left(Axis::Both, [5.0, -10.0, 0.0], flat), -10.0, 1e-4);
        // Tilting up and down never turns.
        assert_eq!(turn_left(Axis::Both, [90.0, 0.0, 0.0], flat), 0.0);
        // Held at every tilt from flat to upright, a turn about the world's up is
        // the whole turn.
        for degrees in (0..=90).step_by(5) {
            let (sin, cos) = (degrees as f32).to_radians().sin_cos();
            let up = [0.0, cos, -sin];
            near(turn_left(Axis::Both, up.map(|v| v * 30.0), up), 30.0, 1e-3);
            near(turn_left(Axis::Both, up.map(|v| v * -30.0), up), -30.0, 1e-3);
        }
        // A pad half upright: leaning it counts in full too.
        let half = [0.0, std::f32::consts::FRAC_1_SQRT_2, std::f32::consts::FRAC_1_SQRT_2];
        near(turn_left(Axis::Both, [0.0, 0.0, 20.0], half), 20.0, 1e-3);
    }

    #[test]
    fn the_steady_hand_has_no_edge_and_leaves_fast_motion_alone() {
        let settled = |rate: f32, strength: f32| {
            let mut steady = Steady::default();
            (0..1_000).map(|_| steady.step([rate, 0.0], strength, 0.004)[0]).last().unwrap()
        };
        // Off: as it comes.
        assert_eq!(settled(0.01, 0.0), 0.01);
        // Slower and slower below the strength, the whole above it, no jump between.
        near(settled(1.0, 2.0), 0.5, 1e-3);
        near(settled(0.2, 2.0), 0.02, 1e-4);
        near(settled(2.0, 2.0), 2.0, 1e-2);
        near(settled(-3.0, 2.0), -3.0, 1e-2);
        let mut last = 0.0;
        for i in 0..1_000 {
            let now = settled(i as f32 * 0.01, 2.0);
            assert!(now >= last - 1e-4 && now - last < 0.03, "a jump at {i}");
            last = now;
        }
        // Fast motion comes through at once, on its very first reading.
        for rate in [4.0, 50.0, 700.0] {
            assert_eq!(Steady::default().step([0.0, rate], 2.0, 0.004), [0.0, rate]);
        }
        // Direction is kept.
        let mut steady = Steady::default();
        let out = (0..500).map(|_| steady.step([0.6, 0.8], 2.0, 0.004)).last().unwrap();
        near(out[0] / out[1], 0.75, 1e-3);
    }
}
