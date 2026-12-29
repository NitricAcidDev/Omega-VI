//! Gyro aiming: turning a pad turns the view, as a mouse does. Each pad's own
//! thread ([`super::playstation`], [`super::sdl`]) gives its readings to a
//! [`Tracker`], which turns them into degrees of view; the title's look takes
//! those on its own thread ([`take`], `crate::mouselook`), so the camera moves
//! by the pad's rotation whatever the frame rate, past the stick's dead zone.
//! Nothing is pressed on the pad the title sees, so its prompts stay the
//! controller's.
//!
//! Where the title's look could not be hooked (another build of the game, or
//! another tool holding that code) the rotation goes to the right stick
//! instead ([`stick_addition`]). `OMEGA_GYRO=0` turns all of this off.

mod motion;
mod sony;

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use larp_game::settings::ControllerOption;

pub(super) use motion::Sample;
pub(super) use sony::{Reader, Scale, factory};

use motion::{Axis, Rest, Steady, Up, turn_left};
use super::options;

/// The left trigger this far down is aiming.
const AIMING: f32 = 0.2;
/// The right stick this far out is being used.
const STICK_USED: f32 = 0.25;
/// Degrees a second the right stick's full travel stands for, and where its
/// travel starts past the title's dead zone (the fallback alone).
const STICK_FULL: f32 = 180.0;
const STICK_START: f32 = 0.24;
/// How often the line of use is written.
const LINE_EVERY: Duration = Duration::from_secs(60);

/// `OMEGA_GYRO=0`: no gyro aiming at all.
pub(crate) fn allowed() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !std::env::var("OMEGA_GYRO").is_ok_and(|v| v.trim() == "0"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Active {
    Off,
    Aiming,
    Always,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pause {
    None,
    Touch,
    Stick,
}

/// The player's choices.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Config {
    pub active: Active,
    pub sensitivity: f32,
    /// Up and down, of the sideways sensitivity.
    pub vertical: f32,
    pub axis: Axis,
    pub invert: bool,
    pub pause: Pause,
    /// Degrees a second under which motion is tightened; 0 off.
    pub steady: f32,
}

/// The defaults of what is not chosen.
pub(super) const SENSITIVITY: f32 = 2.0;
pub(super) const STEADY: f32 = 2.0;

pub(super) fn config() -> Config {
    use ControllerOption::*;
    let pick = |option| options::chosen(option);
    Config {
        active: match pick(GyroAim) {
            _ if !allowed() => Active::Off,
            Some(v) if v == 1.0 => Active::Aiming,
            Some(v) if v == 2.0 => Active::Always,
            _ => Active::Off,
        },
        sensitivity: pick(GyroSensitivity).unwrap_or(SENSITIVITY).clamp(0.5, 10.0),
        vertical: pick(GyroVertical).unwrap_or(1.0).clamp(0.0, 2.0),
        axis: match pick(GyroAxis) {
            Some(v) if v == 1.0 => Axis::Yaw,
            Some(v) if v == 2.0 => Axis::Roll,
            _ => Axis::Both,
        },
        invert: pick(GyroInvert) == Some(1.0),
        pause: match pick(GyroPause) {
            Some(v) if v == 1.0 => Pause::Touch,
            Some(v) if v == 2.0 => Pause::Stick,
            _ => Pause::None,
        },
        steady: pick(GyroSteady).unwrap_or(STEADY).clamp(0.0, 5.0),
    }
}

/// What the player does with the pad, for when the gyro counts.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Hold {
    pub left_trigger: f32,
    pub right_stick: [f32; 2],
    pub touching: bool,
}

pub(super) fn active(config: &Config, hold: &Hold) -> bool {
    let wanted = match config.active {
        Active::Off => false,
        Active::Aiming => hold.left_trigger > AIMING,
        Active::Always => true,
    };
    wanted
        && !match config.pause {
            Pause::None => false,
            Pause::Touch => hold.touching,
            Pause::Stick => hold.right_stick[0].hypot(hold.right_stick[1]) > STICK_USED,
        }
}

/// Degrees of view waiting for the title's look: left, up.
static WAITING: Mutex<[f32; 2]> = Mutex::new([0.0; 2]);
/// Degrees the view was given, in thousandths, since the last line.
static GIVEN: AtomicU64 = AtomicU64::new(0);
/// The title's look takes [`WAITING`].
static DIRECT: AtomicBool = AtomicBool::new(false);
/// Pads with a gyro, and pads without one, now open.
static WITH: AtomicU32 = AtomicU32::new(0);
static WITHOUT: AtomicU32 = AtomicU32::new(0);

pub(crate) fn set_direct(on: bool) {
    DIRECT.store(on, Ordering::Release);
}

/// The view's degrees (left, up) since the last call.
pub(crate) fn take() -> [f32; 2] {
    std::mem::take(&mut *WAITING.lock().unwrap_or_else(PoisonError::into_inner))
}

/// When a pad read straight from HID last gave a reading (ms since the first).
static HID_AT: AtomicU64 = AtomicU64::new(0);

fn ms() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

/// The HID reader has a reading.
pub(super) fn hid_read() {
    HID_AT.store(ms(), Ordering::Relaxed);
}

/// The HID reader gave readings just now: SDL's view of a PlayStation pad is
/// the same pad, and is left out.
pub(super) fn hid_reading() -> bool {
    let at = HID_AT.load(Ordering::Relaxed);
    at != 0 && ms().saturating_sub(at) < 1_000
}

/// Counts degrees the title's look was given.
pub(crate) fn given(degrees: [f32; 2]) {
    GIVEN.fetch_add((degrees[0].hypot(degrees[1]) * 1000.0) as u64, Ordering::Relaxed);
}

/// Why the options do nothing with the pads now open; `None` while one of
/// them has a gyro.
pub(crate) fn unavailable() -> Option<&'static str> {
    if !allowed() {
        Some("Unavailable: turned off by OMEGA_GYRO=0.")
    } else if WITH.load(Ordering::Relaxed) > 0 {
        None
    } else if WITHOUT.load(Ordering::Relaxed) > 0 {
        Some("Unavailable: the connected controller has no gyroscope.")
    } else {
        Some("Unavailable: no controller with a gyroscope is connected.")
    }
}

/// Counts an open pad that has no gyro, for [`unavailable`], while kept.
#[derive(Debug)]
pub(super) struct NoGyro;

impl NoGyro {
    pub fn new() -> Self {
        WITHOUT.fetch_add(1, Ordering::Relaxed);
        NoGyro
    }
}

impl Drop for NoGyro {
    fn drop(&mut self) {
        WITHOUT.fetch_sub(1, Ordering::Relaxed);
    }
}

#[derive(Debug, Default)]
struct Line {
    since: Option<Instant>,
    samples: u32,
    time: f32,
    active: f32,
}

/// One pad's gyro. Its thread gives it every reading.
#[derive(Debug)]
pub(super) struct Tracker {
    pad: String,
    factory: bool,
    rest: Rest,
    up: Up,
    steady: Steady,
    line: Line,
    /// The right stick to add in the fallback.
    stick: [f32; 2],
}

impl Tracker {
    pub fn new(pad: &str, factory: bool) -> Self {
        let pad = pad.to_owned();
        WITH.fetch_add(1, Ordering::Relaxed);
        tracing::info!(pad, factory_calibration = factory, "gyro: found");
        Tracker {
            pad,
            factory,
            rest: Rest::default(),
            up: Up::default(),
            steady: Steady::default(),
            line: Line::default(),
            stick: [0.0; 2],
        }
    }

    /// Takes a reading: learns the rest offset and which way is up, and gives
    /// the view what of the rotation counts.
    pub fn feed(&mut self, sample: Sample, hold: Hold, now: Instant) {
        let config = config();
        let degrees = self.step(&config, sample, hold);
        if DIRECT.load(Ordering::Acquire) {
            self.stick = [0.0; 2];
            if degrees != [0.0; 2] {
                let mut waiting = WAITING.lock().unwrap_or_else(PoisonError::into_inner);
                waiting[0] += degrees[0];
                waiting[1] += degrees[1];
            }
        } else if sample.dt > 0.0 {
            self.stick = stick_for(degrees.map(|v| v / sample.dt));
        }
        self.write_line(&config, sample.dt, now);
    }

    /// The degrees (left, up) of view this reading asks for.
    fn step(&mut self, config: &Config, sample: Sample, hold: Hold) -> [f32; 2] {
        if self.rest.feed(&sample) && self.rest.measured() == 1 {
            tracing::info!(
                pad = self.pad.as_str(),
                factory_calibration = self.factory,
                offset = ?self.rest.offset(),
                "gyro: calibrated at rest (degrees a second)"
            );
        }
        let gyro = self.rest.level(sample.gyro);
        let up = self.up.feed(&sample, gyro);
        let on = active(config, &hold);
        self.line.samples += 1;
        self.line.time += sample.dt;
        if !on {
            self.steady.reset();
            return [0.0; 2];
        }
        self.line.active += sample.dt;
        let pitch = if config.invert { -gyro[0] } else { gyro[0] };
        let rate = [turn_left(config.axis, gyro, up), pitch];
        let rate = self.steady.step(rate, config.steady, sample.dt);
        let scale = config.sensitivity * sample.dt;
        [rate[0] * scale, rate[1] * scale * config.vertical]
    }

    fn write_line(&mut self, config: &Config, dt: f32, now: Instant) {
        if config.active == Active::Off {
            self.line = Line::default();
            return;
        }
        let since = *self.line.since.get_or_insert(now);
        let elapsed = now.saturating_duration_since(since);
        if elapsed < LINE_EVERY || dt < 0.0 {
            return;
        }
        let offset = self.rest.offset();
        tracing::info!(
            pad = self.pad.as_str(),
            samples_a_second = self.line.samples as f32 / elapsed.as_secs_f32(),
            offset = ?offset,
            rests_measured = self.rest.measured(),
            active_share = self.line.active / self.line.time.max(0.001),
            degrees_to_view = GIVEN.swap(0, Ordering::Relaxed) as f32 / 1000.0,
            through = if DIRECT.load(Ordering::Relaxed) { "look" } else { "right stick" },
            "gyro: in use"
        );
        self.line = Line { since: Some(now), ..Line::default() };
    }

    /// The pad stopped reporting: nothing is held over.
    pub fn quiet(&mut self) {
        self.stick = [0.0; 2];
        self.steady.reset();
        self.rest.disturb();
    }

    /// What to add to the right stick where the look is not hooked.
    pub fn stick_addition(&self) -> [f32; 2] {
        self.stick
    }
}

impl Drop for Tracker {
    fn drop(&mut self) {
        WITH.fetch_sub(1, Ordering::Relaxed);
    }
}

/// The right stick (x right, y up) for a turn of `rate` degrees a second
/// (left, up).
fn stick_for(rate: [f32; 2]) -> [f32; 2] {
    let speed = rate[0].hypot(rate[1]);
    if speed < 0.5 {
        return [0.0; 2];
    }
    let out = STICK_START + (speed / STICK_FULL).min(1.0) * (1.0 - STICK_START);
    [-rate[0] / speed * out, rate[1] / speed * out]
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: Config = Config {
        active: Active::Always,
        sensitivity: 3.0,
        vertical: 0.5,
        axis: Axis::Both,
        invert: false,
        pause: Pause::None,
        steady: 0.0,
    };

    #[test]
    fn the_gyro_counts_when_the_rules_say() {
        let idle = Hold::default();
        let aiming = Hold { left_trigger: 0.9, ..idle };
        assert!(!active(&Config { active: Active::Off, ..CONFIG }, &aiming));
        let while_aiming = Config { active: Active::Aiming, ..CONFIG };
        assert!(!active(&while_aiming, &idle));
        assert!(active(&while_aiming, &aiming));
        assert!(active(&CONFIG, &idle));
        let touching = Hold { touching: true, ..aiming };
        let stick = Hold { right_stick: [0.6, 0.0], ..aiming };
        for (pause, stops, keeps) in [(Pause::Touch, touching, stick), (Pause::Stick, stick, touching)] {
            let config = Config { pause, ..CONFIG };
            assert!(!active(&config, &stops) && active(&config, &keeps), "{pause:?}");
        }
        assert!(active(&CONFIG, &touching) && active(&CONFIG, &stick));
    }

    #[test]
    fn a_turn_of_the_pad_is_the_same_turn_at_any_report_rate() {
        for hertz in [60.0f32, 250.0, 800.0, 1_000.0] {
            let mut tracker = Tracker::new("test", false);
            let sample = Sample { gyro: [20.0, 40.0, 0.0], accel: [0.0, 1.0, 0.0], dt: 1.0 / hertz };
            let mut turned = [0.0f32; 2];
            for _ in 0..hertz as u32 {
                let step = tracker.step(&CONFIG, sample, Hold::default());
                turned = [turned[0] + step[0], turned[1] + step[1]];
            }
            // 40 degrees left and 20 up in a second, at 3x, up at half.
            assert!((turned[0] - 120.0).abs() < 0.1, "{hertz}: {turned:?}");
            assert!((turned[1] - 30.0).abs() < 0.1, "{hertz}: {turned:?}");
            let inverted = tracker.step(&Config { invert: true, ..CONFIG }, sample, Hold::default());
            assert!(inverted[1] < 0.0);
        }
    }

    #[test]
    fn the_fallback_stick_starts_past_the_dead_zone_and_points_the_way() {
        assert_eq!(stick_for([0.0, 0.0]), [0.0; 2]);
        let slow = stick_for([2.0, 0.0]);
        assert!(slow[0] < -STICK_START && slow[0] > -0.3 && slow[1] == 0.0, "{slow:?}");
        assert_eq!(stick_for([0.0, 900.0]), [-0.0, 1.0]);
    }
}
