//! Measures switches while the game is played, so that nobody has to run one scene twice.
//!
//! A [`Trial`] is a switch that code asks with [`Trial::on`]. On its own it is what its variable
//! says, else its default. With `OMEGA_PLAY_TEST=1` (or the names to test, with commas between)
//! the switches nobody set are turned off and on while the player plays, one at a time, in four
//! short stretches: off, on, on, off, or the other way round. The four are a round. They show
//! nearly the same place, and a place that gets heavier on the way weighs on both sides alike, so
//! what is left of the difference is the switch's.
//!
//! A round counts only if it was play all through: enough draws, no loading, the window in front,
//! and about the same draws on both sides. Each round that counts is a line in the play log, with
//! the sum so far: milliseconds a frame between on and off, and that number's standard error.
//! Nothing is shown on the screen and no input is taken.
//!
//! Only a switch that keeps the picture may be a [`Trial::live`] one. One that acts on what is
//! made after it (a build flag, a pipeline) is a [`Trial::per_start`]: one side for a whole run,
//! the other in the next. One that changes the picture is a [`Trial::by_hand`]: never measured, but
//! as live as the first kind.
//!
//! A live switch can also be set by hand while the game runs ([`set_by_hand`]; `larp_hle::live`
//! reads the file and F1 lists them). It then stays there, also against its variable, and is not
//! measured until it is let go.

use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, OnceLock};

/// Left out at the start of each stretch: frames under way still have the other side.
const SETTLE_US: u64 = 700_000;
/// Measured in each stretch.
const STRETCH_US: u64 = 4_000_000;
/// A frame with fewer draws is a menu, a map or a loading screen.
const LEAST_DRAWS: u64 = 700;
/// A longer frame is a load or a pause, not play.
const LONGEST_US: u32 = 250_000;
/// The two sides of a round may differ this much in draws (one part in).
const DRAWS_ONE_IN: f64 = 8.0;
/// Rounds before a difference is called one.
const ENOUGH: u32 = 8;
/// Rounds after which a switch is left alone: sooner once the difference is clear.
const CLEAR_AFTER: u32 = 30;
const AT_MOST: u32 = 120;

const UNASKED: u8 = 0;
const OFF: u8 = 1;
const ON: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Live,
    PerStart,
    ByHand,
}

/// A switch that can be measured while the game is played (module comment).
pub struct Trial {
    name: &'static str,
    variable: &'static str,
    default: bool,
    kind: Kind,
    now: AtomicU8,
}

impl Trial {
    /// One that may change between any two frames and leaves the picture as it is.
    pub const fn live(name: &'static str, variable: &'static str, default: bool) -> Self {
        Self { name, variable, default, kind: Kind::Live, now: AtomicU8::new(UNASKED) }
    }

    /// One that holds for a whole run.
    pub const fn per_start(name: &'static str, variable: &'static str, default: bool) -> Self {
        Self { name, variable, default, kind: Kind::PerStart, now: AtomicU8::new(UNASKED) }
    }

    /// One that may change between any two frames and changes the picture: for comparing by eye.
    pub const fn by_hand(name: &'static str, variable: &'static str, default: bool) -> Self {
        Self { name, variable, default, kind: Kind::ByHand, now: AtomicU8::new(UNASKED) }
    }

    /// Whether it is on now. Cheap enough for a hot path.
    #[inline(always)]
    pub fn on(&'static self) -> bool {
        match self.now.load(Relaxed) {
            OFF => false,
            ON => true,
            _ => self.first(),
        }
    }

    fn set(&self, on: bool) {
        self.now.store(if on { ON } else { OFF }, Relaxed);
    }

    #[cold]
    #[inline(never)]
    fn first(&'static self) -> bool {
        let mut tests = tests();
        // Another thread may have come first.
        match self.now.load(Relaxed) {
            OFF => return false,
            ON => return true,
            _ => {}
        }
        let forced = std::env::var(self.variable).ok().and_then(|value| word(&value));
        let tested = forced.is_none() && asked().is_some_and(|names| wants(names, self.name));
        let rest = match (forced, self.kind) {
            (Some(on), _) => on,
            (None, Kind::PerStart) if tested => other_side(self.name, self.default),
            _ => self.default,
        };
        // The file may name a switch before the code first asks for it.
        let on = if self.kind == Kind::PerStart { rest } else { tests.hand(self.name).unwrap_or(rest) };
        tests.known.push(Known { trial: self, rest });
        self.set(on);
        if tested && self.kind == Kind::Live {
            tests.trials.push(Tested { trial: self, tally: Tally::default() });
        }
        tracing::info!(
            name = self.name, variable = self.variable, on, set = forced.is_some(), measured = tested,
            whole_run = self.kind == Kind::PerStart, "play test: switch"
        );
        on
    }
}

fn word(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "on" | "true" | "yes" => Some(true),
        "0" | "off" | "false" | "no" => Some(false),
        _ => None,
    }
}

/// What `OMEGA_PLAY_TEST` asks for: nothing, all (an empty list), or the names.
fn asked() -> Option<&'static [String]> {
    static ASKED: OnceLock<Option<Vec<String>>> = OnceLock::new();
    ASKED
        .get_or_init(|| {
            // A build for the owner's own tests measures by itself, whichever launcher starts it.
            let asked = std::env::var("OMEGA_PLAY_TEST").ok();
            names_of(asked.as_deref().or(option_env!("OMEGA_PLAY_TEST_DEFAULT")).unwrap_or_default())
        })
        .as_deref()
}

fn names_of(value: &str) -> Option<Vec<String>> {
    match word(value) {
        Some(true) => Some(Vec::new()),
        Some(false) => None,
        None => {
            let names: Vec<String> =
                value.split(',').map(|name| name.trim().to_ascii_lowercase()).filter(|name| !name.is_empty()).collect();
            (!names.is_empty()).then_some(names)
        }
    }
}

fn wants(names: &[String], name: &str) -> bool {
    names.is_empty() || names.iter().any(|asked| asked == name)
}

/// The side the run before did not have, kept in `play-test.txt` beside the settings.
fn other_side(name: &str, default: bool) -> bool {
    let Some(path) = std::env::var_os("LOCALAPPDATA").map(|dir| std::path::Path::new(&dir).join("Omega/play-test.txt")) else {
        return default;
    };
    let (text, on) = turned(&std::fs::read_to_string(&path).unwrap_or_default(), name, default);
    if let Err(error) = std::fs::write(&path, text) {
        tracing::warn!(%error, "play test: the side of this run could not be kept");
    }
    on
}

fn turned(text: &str, name: &str, default: bool) -> (String, bool) {
    let mut on = default;
    let mut lines = Vec::new();
    for line in text.lines() {
        match line.split_once(' ') {
            Some((of, side)) if of == name => on = side.trim() != "on",
            _ => lines.push(line.to_owned()),
        }
    }
    lines.push(format!("{name} {}", if on { "on" } else { "off" }));
    (lines.join("\n") + "\n", on)
}

/// The frames of one stretch.
#[derive(Clone, Copy, Debug, Default)]
struct Stretch {
    frames: u32,
    us: u64,
    draws: u64,
    /// Frames over one and a half times the stretch's mean when they came.
    slow: u32,
    /// Microseconds the card had nothing of ours to do.
    still: u64,
}

impl Stretch {
    fn add(&mut self, us: u32, draws: u64) {
        if self.frames >= 8 && u64::from(us) * 2 * u64::from(self.frames) > self.us * 3 {
            self.slow += 1;
        }
        self.frames += 1;
        self.us += u64::from(us);
        self.draws += draws;
    }

    fn ms(&self) -> f64 {
        self.us as f64 / 1e3 / f64::from(self.frames.max(1))
    }

    fn draws(&self) -> f64 {
        self.draws as f64 / f64::from(self.frames.max(1))
    }

    fn still_ms(&self) -> f64 {
        self.still as f64 / 1e3 / f64::from(self.frames.max(1))
    }
}

/// The rounds of one switch so far (Welford's running mean).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Tally {
    rounds: u32,
    /// On less off, milliseconds a frame.
    mean: f64,
    squares: f64,
    off_ms: f64,
}

impl Tally {
    fn add(&mut self, off_ms: f64, on_ms: f64) {
        self.rounds += 1;
        let n = f64::from(self.rounds);
        let difference = on_ms - off_ms;
        let before = difference - self.mean;
        self.mean += before / n;
        self.squares += before * (difference - self.mean);
        self.off_ms += (off_ms - self.off_ms) / n;
    }

    fn error(&self) -> f64 {
        if self.rounds < 2 { return f64::INFINITY }
        let n = f64::from(self.rounds);
        (self.squares / (n - 1.0) / n).sqrt()
    }

    fn clear(&self) -> bool {
        self.rounds >= ENOUGH && self.mean.abs() > 2.5 * self.error()
    }

    fn done(&self) -> bool {
        self.rounds >= AT_MOST || (self.rounds >= CLEAR_AFTER && self.clear())
    }

    fn verdict(&self) -> &'static str {
        match self.clear() {
            true if self.mean < 0.0 => "faster on",
            true => "slower on",
            false if self.done() => "no difference found",
            false => "not clear yet",
        }
    }
}

struct Tested {
    trial: &'static Trial,
    tally: Tally,
}

/// Four stretches of one switch: off, on, on, off, or on, off, off, on.
struct Round {
    of: usize,
    on_first: bool,
    at: usize,
    settling_us: u64,
    stretches: [Stretch; 4],
}

impl Round {
    fn side(&self, stretch: usize) -> bool {
        self.on_first == matches!(stretch, 0 | 3)
    }

    /// The off and the on side, if the two show the same.
    fn sides(&self) -> Option<[Stretch; 2]> {
        let mut sides = [Stretch::default(); 2];
        for (at, stretch) in self.stretches.iter().enumerate() {
            let side = &mut sides[usize::from(self.side(at))];
            side.frames += stretch.frames;
            side.us += stretch.us;
            side.draws += stretch.draws;
            side.slow += stretch.slow;
            side.still += stretch.still;
        }
        let [off, on] = sides.map(|side| side.draws());
        ((off - on).abs() * DRAWS_ONE_IN <= off.max(on)).then_some(sides)
    }
}

/// A switch the code has asked for, and its side when nobody holds or measures it.
struct Known {
    trial: &'static Trial,
    rest: bool,
}

struct Tests {
    trials: Vec<Tested>,
    known: Vec<Known>,
    /// The switches set by hand, by name.
    hand: Vec<(String, bool)>,
    round: Option<Round>,
    seed: u64,
    /// The card's idle time since the start, at the frame before.
    still: u64,
}

static TESTS: Mutex<Tests> = Mutex::new(Tests { trials: Vec::new(), known: Vec::new(), hand: Vec::new(), round: None, seed: 0, still: 0 });

fn tests() -> MutexGuard<'static, Tests> {
    TESTS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Tests {
    fn coin(&mut self) -> bool {
        if self.seed == 0 {
            self.seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(1, |since| since.as_nanos() as u64 | 1);
        }
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        self.seed & 0x10 != 0
    }

    fn hand(&self, name: &str) -> Option<bool> {
        self.hand.iter().find(|(of, _)| of == name).map(|&(_, on)| on)
    }

    /// Holds the switches of `wanted` and lets the others go.
    fn set_by_hand(&mut self, wanted: Vec<(String, bool)>) {
        // A round under way would set its switch again, and has seen another one change.
        if self.hand != wanted {
            self.end();
        }
        let before = std::mem::replace(&mut self.hand, wanted);
        for known in &self.known {
            let trial = known.trial;
            let was = before.iter().find(|(of, _)| of == trial.name).map(|&(_, on)| on);
            let now = self.hand(trial.name);
            if was == now || trial.kind == Kind::PerStart {
                continue;
            }
            trial.set(now.unwrap_or(known.rest));
            tracing::info!(name = trial.name, on = now.unwrap_or(known.rest), held = now.is_some(), "live switch: set");
        }
    }

    /// Gives the switch back to its default.
    fn end(&mut self) -> Option<Round> {
        let round = self.round.take()?;
        let trial = self.trials[round.of].trial;
        trial.set(trial.default);
        Some(round)
    }

    fn begin(&mut self) {
        let next = (0..self.trials.len())
            .filter(|&at| !self.trials[at].tally.done() && self.hand(self.trials[at].trial.name).is_none())
            .min_by_key(|&at| self.trials[at].tally.rounds);
        let Some(of) = next else { return };
        let round = Round { of, on_first: self.coin(), at: 0, settling_us: 0, stretches: Default::default() };
        self.trials[of].trial.set(round.side(0));
        self.round = Some(round);
    }

    fn frame(&mut self, us: u32, draws: u64, front: bool, still: u64) {
        let stood = still.saturating_sub(std::mem::replace(&mut self.still, still));
        if !front || us > LONGEST_US || draws < LEAST_DRAWS {
            self.end();
            return;
        }
        if self.round.is_none() {
            self.begin();
        }
        let Some(round) = &mut self.round else { return };
        if round.settling_us < SETTLE_US {
            round.settling_us += u64::from(us);
            return;
        }
        let stretch = &mut round.stretches[round.at];
        stretch.add(us, draws);
        stretch.still += stood;
        if stretch.us < STRETCH_US {
            return;
        }
        round.at += 1;
        round.settling_us = 0;
        if round.at < 4 {
            let on = round.side(round.at);
            self.trials[round.of].trial.set(on);
            return;
        }
        let Some(round) = self.end() else { return };
        let Some([off, on]) = round.sides() else { return };
        let tested = &mut self.trials[round.of];
        tested.tally.add(off.ms(), on.ms());
        let tally = tested.tally;
        tracing::info!(
            name = tested.trial.name, rounds = tally.rounds,
            off_ms = format_args!("{:.2}", off.ms()), on_ms = format_args!("{:.2}", on.ms()),
            off_slow = off.slow, on_slow = on.slow,
            off_still_ms = format_args!("{:.2}", off.still_ms()), on_still_ms = format_args!("{:.2}", on.still_ms()),
            draws = format_args!("{:.0}", off.draws()),
            mean_ms = format_args!("{:+.2}", tally.mean), error_ms = format_args!("{:.2}", tally.error()),
            off_fps = format_args!("{:.1}", 1e3 / tally.off_ms.max(0.001)),
            on_fps = format_args!("{:.1}", 1e3 / (tally.off_ms + tally.mean).max(0.001)),
            verdict = tally.verdict(), "play test: round"
        );
    }
}

/// A switch that can be set while the game runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Switch {
    pub name: &'static str,
    pub variable: &'static str,
    /// Its side when nobody holds it.
    pub rest: bool,
    /// The side it is held on by hand.
    pub held: Option<bool>,
}

/// The switches the code has asked for so far that can change while the game runs, by name.
pub fn switches() -> Vec<Switch> {
    let tests = tests();
    let mut all: Vec<Switch> = tests
        .known
        .iter()
        .filter(|known| known.trial.kind != Kind::PerStart)
        .map(|known| Switch {
            name: known.trial.name,
            variable: known.trial.variable,
            rest: known.rest,
            held: tests.hand(known.trial.name),
        })
        .collect();
    all.sort_by_key(|switch| switch.name);
    all
}

/// Holds the switches of `wanted` on the side given with each, and lets all others go.
pub fn set_by_hand(wanted: Vec<(String, bool)>) {
    tests().set_by_hand(wanted);
}

/// Whether any switch may be measured in this run.
#[inline]
pub(crate) fn running() -> bool {
    asked().is_some()
}

/// The title presented a frame `us` after the one before, with `draws` draws. `front`: its window
/// is the one the player is at. `still`: microseconds since the start that the card had nothing of
/// ours to do.
pub(crate) fn frame(us: u32, draws: u64, front: bool, still: u64) {
    tests().frame(us, draws, front, still);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(trials: &[&'static Trial]) -> Tests {
        let known = trials.iter().map(|&trial| Known { trial, rest: trial.default }).collect();
        let trials = trials.iter().map(|&trial| {
            trial.set(trial.default);
            Tested { trial, tally: Tally::default() }
        }).collect();
        Tests { trials, known, hand: Vec::new(), round: None, seed: 7, still: 0 }
    }

    /// Plays `seconds` in a place whose frames take what `cost` says for the time and the switches.
    fn play(tests: &mut Tests, seconds: f64, cost: impl Fn(f64) -> f64, draws: impl Fn(f64) -> u64) {
        let mut at = 0.0;
        while at < seconds {
            let ms = cost(at);
            // The card has nothing to do for a tenth of each frame.
            let still = tests.still + (ms * 100.0) as u64;
            tests.frame((ms * 1e3) as u32, draws(at), true, still);
            at += ms / 1e3;
        }
    }

    #[test]
    fn finds_what_a_switch_saves_while_the_place_gets_heavier() {
        static SAVES: Trial = Trial::live("saves", "OMEGA_TEST_UNSET", false);
        let mut tests = with(&[&SAVES]);
        play(&mut tests, 400.0, |at| 28.0 + at * 0.02 - if SAVES.on() { 1.5 } else { 0.0 }, |_| 5000);
        let tally = tests.trials[0].tally;
        assert!(tally.rounds >= 15, "{tally:?}");
        assert!((tally.mean + 1.5).abs() < 0.1, "{tally:?}");
        assert_eq!(tally.verdict(), "faster on");
    }

    #[test]
    fn the_cards_idle_time_goes_to_the_side_it_came_with() {
        static IDLES: Trial = Trial::live("idles", "OMEGA_TEST_UNSET", false);
        let mut tests = with(&[&IDLES]);
        // Two whole stretches, each behind its settling time.
        play(&mut tests, 9.6, |_| if IDLES.on() { 20.0 } else { 40.0 }, |_| 5000);
        let round = tests.round.as_ref().unwrap();
        assert_eq!(round.at, 2);
        for at in 0..2 {
            let expected = if round.side(at) { 2.0 } else { 4.0 };
            assert!((round.stretches[at].still_ms() - expected).abs() < 0.01, "{:?}", round.stretches[at]);
        }
    }

    #[test]
    fn a_switch_without_effect_is_not_called_one() {
        static NOTHING: Trial = Trial::live("nothing", "OMEGA_TEST_UNSET", true);
        let mut tests = with(&[&NOTHING]);
        let noise = |at: f64| 30.0 + 4.0 * (at * 1.7).sin() + 2.0 * (at * 23.0).sin();
        play(&mut tests, 900.0, noise, |_| 5000);
        let tally = tests.trials[0].tally;
        assert!(tally.rounds >= ENOUGH && !tally.clear(), "{tally:?}");
    }

    #[test]
    fn menus_loads_and_other_windows_end_a_round_and_give_the_default_back() {
        static KEPT: Trial = Trial::live("kept", "OMEGA_TEST_UNSET", true);
        for (us, draws, front) in [(16_000, 20, true), (900_000, 5000, true), (30_000, 5000, false)] {
            let mut tests = with(&[&KEPT]);
            play(&mut tests, 7.0, |_| 30.0, |_| 5000);
            assert!(tests.round.is_some());
            tests.frame(us, draws, front, 0);
            assert!(tests.round.is_none() && KEPT.on());
            assert_eq!(tests.trials[0].tally, Tally::default());
        }
    }

    #[test]
    fn a_round_over_two_different_places_does_not_count() {
        static PLACES: Trial = Trial::live("places", "OMEGA_TEST_UNSET", false);
        let mut tests = with(&[&PLACES]);
        play(&mut tests, 60.0, |_| 30.0, |_| if PLACES.on() { 9000 } else { 4000 });
        assert_eq!(tests.trials[0].tally.rounds, 0);
    }

    #[test]
    fn switches_take_turns_and_only_one_is_ever_away_from_its_default() {
        static FIRST: Trial = Trial::live("first", "OMEGA_TEST_UNSET", false);
        static SECOND: Trial = Trial::live("second", "OMEGA_TEST_UNSET", false);
        let mut tests = with(&[&FIRST, &SECOND]);
        play(&mut tests, 300.0, |_| 30.0 + f64::from(u8::from(FIRST.on() && SECOND.on())) * 100.0, |_| 5000);
        let rounds = [0, 1].map(|at: usize| tests.trials[at].tally.rounds);
        assert!(rounds[0] >= 5 && rounds[0].abs_diff(rounds[1]) <= 1, "{rounds:?}");
        assert!(tests.trials.iter().all(|tested| tested.tally.mean.abs() < 0.2), "both were on at once");
    }

    #[test]
    fn a_switch_set_by_hand_stays_and_is_not_measured_until_let_go() {
        static HELD: Trial = Trial::live("held", "OMEGA_TEST_UNSET", true);
        static OTHER: Trial = Trial::live("other", "OMEGA_TEST_UNSET", false);
        let mut tests = with(&[&HELD, &OTHER]);
        play(&mut tests, 7.0, |_| 30.0, |_| 5000);
        tests.set_by_hand(vec![("held".to_owned(), false)]);
        assert!(!HELD.on() && !OTHER.on() && tests.round.is_none());
        play(&mut tests, 100.0, |_| 30.0, |_| 5000);
        assert!(!HELD.on());
        assert_eq!(tests.trials[0].tally.rounds, 0);
        assert!(tests.trials[1].tally.rounds > 0);
        tests.set_by_hand(Vec::new());
        assert!(HELD.on() && !OTHER.on());
        play(&mut tests, 100.0, |_| 30.0, |_| 5000);
        assert!(tests.trials[0].tally.rounds > 0);
    }

    #[test]
    fn a_switch_for_the_whole_run_does_not_change_by_hand() {
        static RUN: Trial = Trial::per_start("run", "OMEGA_TEST_UNSET", true);
        let mut tests = with(&[&RUN]);
        tests.set_by_hand(vec![("run".to_owned(), false)]);
        assert!(RUN.on());
    }

    #[test]
    fn a_whole_run_switch_takes_the_other_side_next_time() {
        let (text, on) = turned("", "blas", false);
        assert_eq!((text.as_str(), on), ("blas off\n", false));
        let (text, on) = turned("other on\nblas off\n", "blas", false);
        assert_eq!((text.as_str(), on), ("other on\nblas on\n", true));
        assert_eq!(turned(&text, "blas", false), ("other on\nblas off\n".to_owned(), false));
    }

    #[test]
    fn the_variable_names_what_is_tested() {
        assert_eq!(names_of(""), None);
        assert_eq!(names_of("0"), None);
        assert_eq!(names_of("1"), Some(Vec::new()));
        let names = names_of(" Raw_Rays, blas ,").unwrap();
        assert!(wants(&names, "raw_rays") && wants(&names, "blas") && !wants(&names, "other"));
        assert!(wants(&[], "other"));
    }
}
