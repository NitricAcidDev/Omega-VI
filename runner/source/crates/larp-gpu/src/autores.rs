//! Automatic resolution: the title's render size follows what the card can do, so that the
//! rendered frames (not generated ones) hold a target rate.
//!
//! The title has one render size, for its targets as well as for its viewports, dispatches and
//! the `1 / size` its shaders sample by, and sets it only in its frame reset (`crate::dlss`), which
//! makes all of them again. So a change is a short stop and the end of every history. It is made
//! only where the picture changes anyway: at a camera cut, or while a map, a menu or a loading
//! screen covers the world; one step at a time, and with at least [`APART`] seconds between two.
//!
//! What a frame needs is read from the card's working time and not from the time between presents
//! alone: VSync, the frame cap or a slow processor make frames long that a smaller picture would
//! not make shorter. Only seconds of play count. A step down is wanted once half of the last
//! minute was too slow with the card as the limit, a step up once the larger size is expected to
//! hold the target with room to spare, and each step up that had to be taken back doubles the
//! wait before the next.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard};
use std::time::Instant;

/// Render scales below the one chosen: the upscalers' own modes.
const SCALES: [f32; 5] = [0.77, 2.0 / 3.0, 0.58, 0.5, 1.0 / 3.0];
/// Seconds from one change to the next, at least.
const APART: u32 = 20;
/// Seconds of play left out after a change.
const SETTLE: u32 = 3;
/// Seconds of play a choice is made from: at least, and the most looked back.
const ENOUGH: usize = 20;
const LOOK_BACK: usize = 60;
/// A frame with fewer draws is a map, a menu or a loading screen (as `crate::playtest`).
const LEAST_DRAWS: u64 = 700;
/// A second with a longer frame is no play.
const LONGEST_US: u32 = 250_000;
/// So many covered frames in a row are a screen that stays.
const COVERED_FRAMES: u32 = 10;
/// The card is the limit where it works for this part of the frame.
const CARD_LIMIT: f32 = 0.70;
/// Of the frame's budget: above this it is too slow, and a larger size must stay below that.
const TOO_SLOW: f32 = 1.05;
const ROOMY: f32 = 0.93;
/// Seconds of play at one size before a step up, first and at most.
const CLIMB_AFTER: u32 = 120;
const CLIMB_AFTER_MOST: u32 = 1920;
/// A step up taken back within this many seconds of play was a wrong one.
const CLIMB_HOLDS: u32 = 300;
/// Seconds of play without a step down after one that did not help.
const NO_GAIN_FOR: u32 = 600;
/// The card's time is about this plus the square of the render scale (each side, of the output):
/// from 1080p rendered in full against 1440p rendered for 4K, 15 December 2026.
const FIXED_COST: f32 = 0.7;
/// Seconds of play in a line of the log.
const REPORT_EVERY: usize = 30;

static ON: AtomicBool = AtomicBool::new(false);
static TARGET_FPS: AtomicU32 = AtomicU32::new(40);
static LOWEST: AtomicU32 = AtomicU32::new(0.5f32.to_bits());
/// A camera cut was dispatched, not yet looked at.
static CUT: AtomicBool = AtomicBool::new(false);

static CONTROL: Mutex<Control> = Mutex::new(Control::new());

fn control() -> MutexGuard<'static, Control> {
    CONTROL.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Whether the player asked for it. All it costs while off is this load.
#[inline]
pub(crate) fn on() -> bool {
    ON.load(Relaxed)
}

pub fn ask(on: bool) {
    if ON.swap(on, Relaxed) != on {
        *control() = Control::new();
        CUT.store(false, Relaxed);
        // Back to the size chosen, at once: the player changed a setting.
        crate::dlss::auto_scale(None);
        tracing::info!(on, target_fps = TARGET_FPS.load(Relaxed), "automatic resolution");
    }
}

/// Rendered frames a second to hold.
pub fn ask_target(fps: u32) {
    TARGET_FPS.store(fps.clamp(20, 240), Relaxed);
}

/// The smallest render scale to go down to.
pub fn ask_lowest(scale: f32) {
    LOWEST.store(scale.clamp(0.2, 1.0).to_bits(), Relaxed);
}

/// For the settings menu: what it renders at and what it waits for.
pub fn status() -> String {
    if !on() {
        return String::new();
    }
    if crate::dlss::chosen_scale().is_none() {
        return "Needs DLSS, FSR or XeSS as the upscaler.".to_owned();
    }
    let control = control();
    let Some(&now) = control.steps.get(control.at) else { return "Waits for the game world.".to_owned() };
    if control.steps.len() < 2 {
        return "The upscaler mode is already at or below the lowest resolution.".to_owned();
    }
    let waits = match control.wanted() {
        Some(to) if to > control.at => " A lower one waits for a camera cut, map, menu or loading screen.",
        Some(_) => " A higher one waits for a camera cut, map, menu or loading screen.",
        None => "",
    };
    format!("Now {}.{waits}", name(now))
}

fn name(scale: f32) -> String {
    let named = [(1.0, "native"), (0.77, "ultra quality"), (2.0 / 3.0, "quality"), (0.58, "balanced"),
        (0.5, "performance"), (1.0 / 3.0, "ultra performance")];
    named.iter().find(|(of, _)| (of - scale).abs() < 0.005).map_or_else(|| format!("{scale:.2}"), |(_, name)| (*name).to_owned())
}

/// The title's upscale dispatch says that the camera cut.
#[inline]
pub(crate) fn camera_cut() {
    if on() {
        CUT.store(true, Relaxed);
    }
}

/// A frame of the title's was presented, `us` after the one before.
pub(crate) fn frame(us: u32, draws: u64, front: bool) {
    let change = {
        let mut control = control();
        control.frame(us, draws, front, CUT.swap(false, Relaxed))
    };
    let Some(change) = change else { return };
    // Taken by the title's render thread at the begin of its next frame (`dlss::render_frame_begins`).
    crate::dlss::auto_scale((change.at > 0).then_some(change.to));
    tracing::info!(
        from = name(change.from), to = name(change.to), moment = change.moment.word(),
        needs_ms = change.needs, expects_ms = change.expects, "automatic resolution: another render size"
    );
}

/// One second was counted: frames `ms` long, the card working `busy_percent` of it. `held_at`: the
/// rendered rate the screen or the frame cap holds the title at.
pub(crate) fn second(ms: f64, busy_percent: f64, held_at: f64) {
    let Some(highest) = crate::dlss::chosen_scale() else { return };
    let asked = Asked {
        highest,
        lowest: f32::from_bits(LOWEST.load(Relaxed)),
        target: TARGET_FPS.load(Relaxed) as f32,
    };
    let (report, scale) = {
        let mut control = control();
        let report = control.second(asked, ms as f32, (ms * busy_percent / 100.0) as f32, held_at as f32);
        (report, (control.at > 0).then(|| control.steps[control.at]))
    };
    // Changed settings may have moved the step.
    crate::dlss::auto_scale(scale);
    if let Some(report) = report {
        report.log();
    }
}

/// The title's frame reset begins; the time to its next upscale is what the change took.
static STOPPED: Mutex<Option<Instant>> = Mutex::new(None);

pub(crate) fn reset_begins() {
    if on() {
        *STOPPED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Instant::now());
    }
}

pub(crate) fn upscaled() {
    if !on() {
        return;
    }
    let Some(began) = STOPPED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take() else { return };
    let ms = began.elapsed().as_secs_f32() * 1e3;
    let mut control = control();
    control.report.longest_stop = control.report.longest_stop.max(ms);
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Asked {
    highest: f32,
    lowest: f32,
    target: f32,
}

/// A second of play, times in milliseconds a frame.
#[derive(Clone, Copy, Debug)]
struct Sample {
    card: f32,
    /// What the frame would take with nothing else holding it.
    needs: f32,
    draws: f32,
    limited: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Moment {
    Cut,
    Covered,
}

impl Moment {
    fn word(self) -> &'static str {
        match self {
            Moment::Cut => "camera cut",
            Moment::Covered => "map, menu or loading screen",
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Change {
    at: usize,
    from: f32,
    to: f32,
    moment: Moment,
    needs: f32,
    expects: f32,
}

/// The frames since the last second was counted.
#[derive(Debug, Default)]
struct Frames {
    count: u32,
    draws: u64,
    longest_us: u32,
    behind: bool,
}

/// What a step down was made from.
#[derive(Clone, Copy, Debug)]
struct Before {
    needs: f32,
    expects: f32,
    draws: f32,
}

#[derive(Debug, Default)]
struct Report {
    raw: Vec<f32>,
    card: Vec<f32>,
    at: Vec<(f32, u32)>,
    limited: u32,
    /// Seconds below the target with no smaller size left.
    short: u32,
    changes: u32,
    cuts: u32,
    covered: u32,
    longest_stop: f32,
    target: f32,
    wanted: Option<f32>,
}

#[derive(Debug)]
struct Control {
    asked: Option<Asked>,
    /// Render scales, the one chosen first.
    steps: Vec<f32>,
    at: usize,
    samples: VecDeque<Sample>,
    frames: Frames,
    /// Covered frames in a row.
    covered: u32,
    /// Seconds counted since the last change, in play or not.
    since_change: u32,
    settling: u32,
    /// Seconds of play since the last change, and since the start.
    played_here: u32,
    played: u32,
    climb_after: u32,
    climbed_at: Option<u32>,
    before: Option<Before>,
    /// The last step down did not help: it is taken back.
    take_back: bool,
    no_gain_until: u32,
    /// What a frame takes beside the card's work, where the card is the limit.
    beside: f32,
    /// The rate the screen or the frame cap holds the title at; 0: none.
    held_at: f32,
    report: Report,
}

fn cost(scale: f32) -> f32 {
    FIXED_COST + scale * scale
}

/// The value `share` of the way up a list.
fn at(values: &mut [f32], share: f32) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_unstable_by(f32::total_cmp);
    values[((values.len() - 1) as f32 * share).round() as usize]
}

impl Control {
    const fn new() -> Self {
        Self {
            asked: None,
            steps: Vec::new(),
            at: 0,
            samples: VecDeque::new(),
            frames: Frames { count: 0, draws: 0, longest_us: 0, behind: false },
            covered: 0,
            since_change: APART,
            settling: 0,
            played_here: 0,
            played: 0,
            climb_after: CLIMB_AFTER,
            climbed_at: None,
            before: None,
            take_back: false,
            no_gain_until: 0,
            beside: 4.0,
            held_at: 0.0,
            report: Report {
                raw: Vec::new(), card: Vec::new(), at: Vec::new(), limited: 0, short: 0, changes: 0, cuts: 0,
                covered: 0, longest_stop: 0.0, target: 0.0, wanted: None,
            },
        }
    }

    /// Milliseconds for a frame at the target, or at what the screen or the cap lets through.
    fn budget(&self) -> f32 {
        let target = self.asked.map_or(40.0, |asked| asked.target);
        1e3 / if self.held_at > 0.0 { target.min(self.held_at) } else { target }
    }

    /// Takes up changed settings.
    fn take(&mut self, asked: Asked) {
        let before = self.asked.replace(asked);
        if before == Some(asked) {
            return;
        }
        if before.is_none_or(|before| (before.highest, before.lowest) != (asked.highest, asked.lowest)) {
            let now = self.steps.get(self.at).copied();
            self.steps = std::iter::once(asked.highest)
                .chain(SCALES.into_iter().filter(|scale| *scale < asked.highest - 0.01 && *scale > asked.lowest - 0.01))
                .collect();
            // The step it is on where that is still one, else the nearest above it.
            self.at = now.and_then(|now| self.steps.iter().rposition(|scale| *scale >= now - 0.005)).unwrap_or(0);
        }
        self.climb_after = CLIMB_AFTER;
        self.climbed_at = None;
        self.before = None;
        self.take_back = false;
        self.no_gain_until = 0;
    }

    fn frame(&mut self, us: u32, draws: u64, front: bool, cut: bool) -> Option<Change> {
        let frames = &mut self.frames;
        frames.count += 1;
        frames.draws += draws;
        frames.longest_us = frames.longest_us.max(us);
        frames.behind |= !front;
        let covered = draws < LEAST_DRAWS;
        self.covered = if covered { self.covered.saturating_add(1) } else { 0 };
        self.report.cuts += u32::from(cut);
        self.report.covered += u32::from(self.covered == COVERED_FRAMES);
        let moment = if cut && !covered {
            Moment::Cut
        } else if self.covered >= COVERED_FRAMES {
            Moment::Covered
        } else {
            return None;
        };
        if self.since_change < APART {
            return None;
        }
        self.change(moment)
    }

    fn second(&mut self, asked: Asked, ms: f32, card: f32, held_at: f32) -> Option<Report> {
        self.take(asked);
        self.held_at = held_at;
        self.since_change = self.since_change.saturating_add(1);
        let frames = std::mem::take(&mut self.frames);
        let draws = frames.draws as f32 / frames.count.max(1) as f32;
        let play = frames.count >= 5
            && !frames.behind
            && frames.longest_us <= LONGEST_US
            && frames.draws >= LEAST_DRAWS * u64::from(frames.count)
            && ms > 0.0
            && card > 0.0;
        if !play {
            return None;
        }
        if self.settling > 0 {
            self.settling -= 1;
            return None;
        }
        self.played += 1;
        self.played_here += 1;
        // Held by the screen or the cap: a shorter frame would not come sooner.
        let held = held_at > 0.0 && 1e3 / ms > held_at * 0.96;
        let limited = !held && card >= ms * CARD_LIMIT;
        if limited {
            self.beside += (ms - card - self.beside) * 0.05;
        }
        let needs = if limited { ms } else { card + self.beside };
        if self.samples.len() == LOOK_BACK {
            self.samples.pop_front();
        }
        self.samples.push_back(Sample { card, needs, draws, limited });
        self.judge();
        self.count(ms, card, limited)
    }

    /// Whether the last steps were right.
    fn judge(&mut self) {
        if self.climbed_at.is_some_and(|climbed| self.played - climbed >= CLIMB_HOLDS) {
            self.climbed_at = None;
            self.climb_after = CLIMB_AFTER;
        }
        if self.samples.len() < ENOUGH {
            return;
        }
        let Some(before) = self.before.take() else { return };
        let draws = self.median(|sample| sample.draws);
        // Another place says nothing.
        if (draws - before.draws).abs() > before.draws * 0.2 {
            return;
        }
        if before.needs - self.median(|sample| sample.needs) < (before.needs - before.expects) * 0.3 {
            self.take_back = true;
            self.no_gain_until = self.played + NO_GAIN_FOR;
        }
    }

    fn median(&self, of: impl Fn(&Sample) -> f32) -> f32 {
        at(&mut self.samples.iter().map(of).collect::<Vec<_>>(), 0.5)
    }

    /// What frames like the last ones would need at step `to`.
    fn expected(&self, to: usize, share: f32) -> f32 {
        let ratio = cost(self.steps[to]) / cost(self.steps[self.at]);
        at(&mut self.samples.iter().map(|sample| sample.needs + sample.card * (ratio - 1.0)).collect::<Vec<_>>(), share)
    }

    /// The step to go to at the next moment that hides it.
    fn wanted(&self) -> Option<usize> {
        if self.samples.len() < ENOUGH {
            return None;
        }
        if self.take_back && self.at > 0 {
            return Some(self.at - 1);
        }
        let limited = self.samples.iter().filter(|sample| sample.limited).count();
        if self.at + 1 < self.steps.len()
            && self.played >= self.no_gain_until
            && limited * 2 >= self.samples.len()
            && self.median(|sample| sample.needs) > self.budget() * TOO_SLOW
        {
            return Some(self.at + 1);
        }
        (self.at > 0
            && self.played_here >= self.climb_after
            && self.expected(self.at - 1, 0.75) < self.budget() * ROOMY)
            .then(|| self.at - 1)
    }

    fn change(&mut self, moment: Moment) -> Option<Change> {
        let to = self.wanted()?;
        let needs = self.median(|sample| sample.needs);
        let expects = self.expected(to, 0.5);
        let change = Change { at: to, from: self.steps[self.at], to: self.steps[to], moment, needs, expects };
        if to > self.at {
            self.before = Some(Before { needs, expects, draws: self.median(|sample| sample.draws) });
            if self.climbed_at.take().is_some() {
                self.climb_after = (self.climb_after * 2).min(CLIMB_AFTER_MOST);
            }
        } else {
            self.before = None;
            // Taking a step back that did not help is no climb.
            self.climbed_at = (!self.take_back).then_some(self.played);
        }
        self.take_back = false;
        self.at = to;
        self.samples.clear();
        self.since_change = 0;
        self.settling = SETTLE;
        self.played_here = 0;
        self.report.changes += 1;
        Some(change)
    }

    fn count(&mut self, ms: f32, card: f32, limited: bool) -> Option<Report> {
        let scale = self.steps[self.at];
        let slow = ms > self.budget() * 1.02;
        let lowest = self.at + 1 == self.steps.len();
        let report = &mut self.report;
        report.raw.push(1e3 / ms);
        report.card.push(card);
        report.limited += u32::from(limited);
        report.short += u32::from(slow && lowest);
        match report.at.iter_mut().find(|(of, _)| *of == scale) {
            Some((_, seconds)) => *seconds += 1,
            None => report.at.push((scale, 1)),
        }
        if report.raw.len() < REPORT_EVERY {
            return None;
        }
        let wanted = self.wanted().map(|to| self.steps[to]);
        let target = self.asked.map_or(0.0, |asked| asked.target);
        Some(Report { target, wanted, ..std::mem::take(&mut self.report) })
    }
}

impl Report {
    fn log(mut self) {
        let seconds = self.raw.len();
        let sizes: Vec<String> =
            self.at.iter().map(|(scale, of)| format!("{} {}%", name(*scale), of * 100 / seconds as u32)).collect();
        let [raw, card] = [&mut self.raw, &mut self.card].map(|values| {
            [0.1, 0.5, 0.9].map(|share| format!("{:.1}", at(values, share))).join("/")
        });
        tracing::info!(
            seconds,
            target_fps = self.target,
            sizes = sizes.join(", "),
            changes = self.changes,
            raw_fps_p10_p50_p90 = raw,
            card_ms_p10_p50_p90 = card,
            card_limits_s = self.limited,
            below_target_at_lowest_s = self.short,
            waits_for = self.wanted.map(name),
            cuts = self.cuts,
            covered = self.covered,
            longest_stop_ms = format_args!("{:.0}", self.longest_stop),
            "automatic resolution: play"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASKED: Asked = Asked { highest: 2.0 / 3.0, lowest: 0.5, target: 40.0 };

    /// A game whose card needs `card` ms at Quality and 4 ms beside it, and whose processor needs `cpu`.
    struct Game {
        control: Control,
        card: f32,
        cpu: f32,
        held_at: f32,
        draws: u64,
        changes: Vec<f32>,
    }

    impl Game {
        fn new(card: f32) -> Self {
            Self { control: Control::new(), card, cpu: 8.0, held_at: 0.0, draws: 5000, changes: Vec::new() }
        }

        fn scale(&self) -> f32 {
            self.control.steps.get(self.control.at).copied().unwrap_or(ASKED.highest)
        }

        fn frame(&mut self, us: u32, draws: u64, cut: bool) {
            if let Some(change) = self.control.frame(us, draws, true, cut) {
                self.changes.push(change.to);
            }
        }

        /// Seconds of play, a camera cut at the end of every `cuts`th.
        fn play(&mut self, seconds: u32, cuts: u32) {
            for second in 1..=seconds {
                let card = self.card * cost(self.scale()) / cost(ASKED.highest);
                let mut ms = (card + 4.0).max(self.cpu);
                if self.held_at > 0.0 {
                    ms = ms.max(1e3 / self.held_at);
                }
                for _ in 0..(1e3 / ms) as u32 {
                    self.frame((ms * 1e3) as u32, self.draws, false);
                }
                self.control.second(ASKED, ms, card, self.held_at);
                if cuts != 0 && second % cuts == 0 {
                    self.frame((ms * 1e3) as u32, self.draws, true);
                }
            }
        }

        fn map(&mut self, seconds: u32) {
            for _ in 0..seconds {
                for _ in 0..60 {
                    self.frame(16_000, 100, false);
                }
                self.control.second(ASKED, 16.0, 4.0, self.held_at);
            }
        }
    }

    #[test]
    fn a_heavy_place_goes_down_a_step_at_a_time_and_only_where_it_is_hidden() {
        let mut game = Game::new(28.0);
        game.play(300, 0);
        assert!(game.changes.is_empty(), "no cut, no change");
        game.play(1, 1);
        assert_eq!(game.changes, [0.58]);
        game.play(15, 1);
        assert_eq!(game.changes, [0.58], "one step in {APART} s, cuts or not");
        game.play(60, 0);
        game.map(10);
        assert_eq!(game.changes, [0.58, 0.5], "a map hides one step, however long it stays");
        game.play(600, 5);
        assert_eq!(game.changes, [0.58, 0.5], "the lowest one asked for is the end");
    }

    #[test]
    fn a_place_that_holds_the_target_changes_nothing() {
        let mut game = Game::new(20.5);
        game.play(3600, 7);
        assert!(game.changes.is_empty());
    }

    #[test]
    fn it_climbs_back_slowly_and_does_not_swing() {
        let mut game = Game::new(28.0);
        game.play(60, 10);
        assert_eq!(game.scale(), 0.5);
        game.card = 14.0;
        game.play(100, 10);
        assert_eq!(game.scale(), 0.5, "not at the first light place");
        game.play(400, 10);
        assert_eq!(game.scale(), ASKED.highest);
        // Any steady load ends in one size.
        for card in 14..34 {
            let mut game = Game::new(card as f32);
            game.play(600, 10);
            let settled = game.changes.len();
            game.play(7200, 10);
            assert_eq!(game.changes.len(), settled, "{card} ms: {:?}", game.changes);
        }
    }

    #[test]
    fn a_load_that_comes_and_goes_changes_the_size_ever_less_often() {
        let mut game = Game::new(28.0);
        for _ in 0..20 {
            game.card = 28.0;
            game.play(150, 10);
            game.card = 13.0;
            game.play(150, 10);
        }
        let half = game.changes.len();
        for _ in 0..20 {
            game.card = 28.0;
            game.play(150, 10);
            game.card = 13.0;
            game.play(150, 10);
        }
        assert!(half <= 40 && game.changes.len() - half <= half, "{half}, then {}", game.changes.len() - half);
    }

    #[test]
    fn a_slow_processor_or_a_held_title_changes_nothing() {
        let mut game = Game::new(16.0);
        game.cpu = 40.0;
        game.play(1200, 10);
        assert!(game.changes.is_empty(), "the processor is the limit");
        let mut game = Game::new(20.0);
        game.held_at = 30.0;
        game.play(1200, 10);
        assert!(game.changes.is_empty(), "the screen is the limit");
    }

    #[test]
    fn a_step_that_does_not_help_is_taken_back() {
        // Held at 30 by something nobody told of: the card seems to be the limit.
        let mut game = Game::new(26.0);
        game.cpu = 33.3;
        game.play(150, 10);
        assert_eq!(game.changes, [0.58, 2.0 / 3.0]);
        game.play(400, 10);
        assert_eq!(game.changes.len(), 2, "and not tried again soon");
    }

    #[test]
    fn hitches_loads_and_other_windows_are_not_play() {
        let mut game = Game::new(20.0);
        game.play(5, 0);
        for _ in 0..200 {
            for _ in 0..20 {
                game.frame(30_000, 5000, false);
            }
            game.frame(400_000, 5000, false);
            game.control.second(ASKED, 50.0, 45.0, 0.0);
        }
        assert_eq!(game.control.samples.len(), 5);
        for _ in 0..200 {
            for _ in 0..20 {
                game.control.frame(50_000, 5000, false, false);
            }
            game.control.second(ASKED, 50.0, 45.0, 0.0);
        }
        assert_eq!(game.control.samples.len(), 5);
    }

    #[test]
    fn changed_settings_keep_the_nearest_step() {
        let mut control = Control::new();
        control.take(ASKED);
        assert_eq!(control.steps, [2.0 / 3.0, 0.58, 0.5]);
        control.at = 2;
        control.take(Asked { lowest: 0.58, ..ASKED });
        assert_eq!((control.steps.len(), control.at), (2, 1));
        control.take(Asked { highest: 1.0, lowest: 1.0 / 3.0, ..ASKED });
        assert_eq!(control.steps, [1.0, 0.77, 2.0 / 3.0, 0.58, 0.5, 1.0 / 3.0]);
        assert_eq!(control.at, 3);
        control.take(Asked { highest: 1.0 / 3.0, ..ASKED });
        assert_eq!((control.steps.as_slice(), control.at), ([1.0 / 3.0].as_slice(), 0), "nothing to do below the lowest");
    }

    #[test]
    fn half_a_minute_of_play_is_one_report() {
        let mut control = Control::new();
        let mut reports = Vec::new();
        for _ in 0..REPORT_EVERY {
            for _ in 0..30 {
                control.frame(33_000, 5000, true, false);
            }
            reports.extend(control.second(Asked { highest: 0.5, ..ASKED }, 33.0, 29.0, 0.0));
        }
        let [report] = reports.as_slice() else { panic!("{} reports", reports.len()) };
        assert_eq!((report.at.as_slice(), report.short, report.limited), ([(0.5, 30)].as_slice(), 30, 30));
    }
}
