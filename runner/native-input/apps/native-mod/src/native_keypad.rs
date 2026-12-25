//! A door's keypad, a cash machine and other screens with a highlight that the D-pad moves from key to key.
//!
//! The keys and the mouse went in as the left stick: two movement keys together moved the highlight both ways at
//! once, past the edges and round to the other side, and the mouse kept it running. Here everything becomes single
//! presses of the D-pad, one way at a time: the movement keys and arrows, typed digits, which walk to their key and
//! press it, and the mouse, a finger over the keys: the highlight walks to the key under it, a click presses that.
//! The dot of the finger is drawn over the game ([`on_screen`]), where a safe's keys are.
//!
//! Where the highlight is, is followed from the steps made here, from the first key (1) of a telephone's twelve, going
//! round at the edges. And it is looked at ([`Seen`], `crate::native_keypad_eyes`): what the picture shows wins over
//! the count, the dot goes to that key, and the keys' places are taken from where it was seen.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// The title's D-pad actions there, in the order of [`Step`].
pub const MOVES: [&str; 4] = ["INPUT_MINIGAME_MOVE_PAD_UP", "INPUT_MINIGAME_MOVE_PAD_DOWN", "INPUT_MINIGAME_MOVE_PAD_LEFT", "INPUT_MINIGAME_MOVE_PAD_RIGHT"];
/// Presses the highlighted key.
pub const PRESS: &str = "INPUT_MINIGAME_ACTION";
/// Games that use the same moves, with a stick that may lean.
pub const GAMES: [&str; 9] = [
    "INPUT_MINIGAME_ARCADE_TWINSHOOTER_WEAPON_NEXT",
    "INPUT_MINIGAME_ARCADE_TWINSHOOTER_RELOAD",
    "INPUT_MINIGAME_ARCADE_HUNTER_SHOOT",
    "INPUT_MINIGAME_ARCADE_HUNTER_RELOAD",
    "INPUT_MINIGAME_ARCADE_BEAT_EM_UP_PICKUP",
    "INPUT_MINIGAME_ARCADE_BEAT_EM_UP_DEFEND",
    "INPUT_MINIGAME_ARCADE_SURVIVOR_SPRINT",
    "INPUT_MINIGAME_ARCADE_PAUSE",
    "INPUT_MINIGAME_TOPDOWN_AIM_LR",
];

/// How long a press lasts, and the gap after it.
const PUSH: Duration = Duration::from_millis(66);
const REST: Duration = Duration::from_millis(66);
/// And so many frames at least: at 15 a second one would be over before the title looked.
const PUSH_FRAMES: u32 = 3;
const REST_FRAMES: u32 = 2;
/// After a key was pressed: the hand is on it for a moment, and a step then may be lost.
const PRESSED: Duration = Duration::from_millis(330);
/// A held key steps again after this, then at this pace.
const FIRST_REPEAT: Duration = Duration::from_millis(450);
const REPEAT: Duration = Duration::from_millis(180);
/// Two keys pressed within this are one move to the corner.
const TOGETHER: Duration = Duration::from_millis(60);
/// The view goes to the keypad first, and the title takes no step until it is there: a step then is lost, and every
/// key after it is one off. It is there once it was still for [`STILL`], [`OPENING`] at the earliest and [`LATEST`] at
/// the latest.
const OPENING: Duration = Duration::from_millis(700);
const STILL: Duration = Duration::from_millis(300);
const LATEST: Duration = Duration::from_millis(3000);
/// Mouse counts one step takes, with no finger.
const COUNTS: i32 = 90;
/// Mouse counts a key is wide and high for the finger.
const KEY: [f32; 2] = [90.0, 46.0];
/// A telephone's keys.
const COLUMNS: i32 = 3;
const ROWS: i32 = 4;

/// Where 1 is and the step from key to key, from the screen's middle in its heights: measured at a safe (25 Dec 2026)
/// with the camera's vertical view of [`FOV`] degrees, which it has unless it is zoomed. A lit key seen replaces it.
const FIRST: [f32; 2] = [-0.0292, -0.0949];
const PITCH: [f32; 2] = [0.0569, 0.0320];
const FOV: f32 = 17.945;
/// The step from key to key in lit outlines' widths and heights.
const APART: [f32; 2] = [1.28, 1.44];
/// The picture shows a step this long after it ended.
const SETTLE: Duration = Duration::from_millis(150);
/// A press waits this long at the most for a look, and a sight older than [`BLIND`] is none.
const LOOK: Duration = Duration::from_millis(600);
const BLIND: Duration = Duration::from_millis(1000);

/// The keys' boxes on the screen.
#[derive(Clone, Copy, Debug)]
pub struct Grid {
    first: [f32; 2],
    pitch: [f32; 2],
    /// The view's angle it holds for.
    fov: f32,
}

impl Grid {
    /// The measured one at a view of `fov` degrees.
    pub fn measured(fov: f32) -> Self {
        let fov = fov.clamp(1.0, 120.0);
        let nearer = (FOV.to_radians() / 2.0).tan() / (fov.to_radians() / 2.0).tan();
        Self { first: FIRST.map(|v| v * nearer), pitch: PITCH.map(|v| v * nearer), fov }
    }

    /// Where the finger is on the screen. `at`: in keys from the first one's corner.
    pub fn on_screen(&self, at: [f32; 2]) -> [f32; 2] {
        std::array::from_fn(|n| self.first[n] + (at[n] - 0.5) * self.pitch[n])
    }

    /// The key whose box `point` is in.
    fn key(&self, point: [f32; 2]) -> Option<(i32, i32)> {
        let [c, r] = std::array::from_fn(|n| ((point[n] - self.first[n]) / self.pitch[n]).round() as i32);
        ((0..COLUMNS).contains(&c) && (0..ROWS).contains(&r)).then_some((c, r))
    }
}

/// The lit key as the picture had it at `when`: its centre and size, as [`Grid`] counts.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    pub at: [f32; 2],
    pub size: [f32; 2],
    pub when: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Up,
    Down,
    Left,
    Right,
    Press,
}

impl Step {
    const WAYS: [Self; 4] = [Self::Up, Self::Down, Self::Left, Self::Right];

    fn way(self) -> (i32, i32) {
        match self {
            Self::Up => (0, -1),
            Self::Down => (0, 1),
            Self::Left => (-1, 0),
            Self::Right => (1, 0),
            Self::Press => (0, 0),
        }
    }

    /// As a stick, x + right, y + down. The idle axis is not an exact 0, which the title reads as no stick.
    pub fn stick(self) -> [f32; 2] {
        let (x, y) = self.way();
        if (x, y) == (0, 0) { [0.0; 2] } else { [x, y].map(|v| if v == 0 { 0.005 } else { v as f32 }) }
    }
}

/// What is held this frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    /// Up, down, left, right.
    pub ways: [bool; 4],
    /// Bit n: the digit n; 10 is * (clear) and 11 is #.
    pub digits: u16,
    /// Enter.
    pub press: bool,
    /// The left mouse button.
    pub click: bool,
    /// The mouse's counts.
    pub motion: (i32, i32),
    /// A controller moves the highlight itself.
    pub pad: bool,
    /// The view is still on its way ([`Opening`]): only typed digits count, and wait.
    pub opening: bool,
    /// The view's angle, and the last sight of the lit key.
    pub fov: f32,
    pub seen: Option<Seen>,
}

/// Whether the view is still on its way to the keypad.
#[derive(Debug, Default)]
pub struct Opening {
    since: Option<Instant>,
    /// The view's angle, and since when it has been that.
    still: Option<(f32, Instant)>,
    there: bool,
}

impl Opening {
    pub const fn new() -> Self {
        Self { since: None, still: None, there: false }
    }

    /// One frame, with the view's angle now.
    pub fn frame(&mut self, fov: f32, now: Instant) -> bool {
        let since = *self.since.get_or_insert(now);
        if self.still.is_none_or(|(was, _)| (was - fov).abs() > 0.01) {
            self.still = Some((fov, now));
        }
        let still = self.still.is_some_and(|(_, at)| now.duration_since(at) >= STILL);
        let age = now.duration_since(since);
        self.there |= age >= LATEST || age >= OPENING && still;
        !self.there
    }
}

#[derive(Debug)]
pub struct Keypad {
    queue: VecDeque<Step>,
    /// The press on its way, and how many frames it has had.
    now: Option<(Step, Instant)>,
    frames: u32,
    was: Input,
    /// When the last of the held ways went down, and when they step again.
    since: Option<Instant>,
    again: Option<Instant>,
    /// A key alone at an edge waits [`TOGETHER`] for a second one before it goes round.
    round: Option<(Step, Instant)>,
    moved: (i32, i32),
    /// Column and row once the queue is through; `None`: not known.
    at: Option<(i32, i32)>,
    /// The finger, in keys from the first one's corner, once the mouse was used; and whether the highlight follows it.
    finger: Option<[f32; 2]>,
    follow: bool,
    /// The keys' boxes from the last sight, when that was, and when the last step ended.
    grid: Option<Grid>,
    sight: Option<Instant>,
    done: Option<Instant>,
}

impl Default for Keypad {
    fn default() -> Self {
        Self::new()
    }
}

impl Keypad {
    pub const fn new() -> Self {
        let was = Input { ways: [false; 4], digits: 0, press: false, click: false, motion: (0, 0), pad: false, opening: false, fov: 0.0, seen: None };
        Self { queue: VecDeque::new(), now: None, frames: 0, was, since: None, again: None, round: None, moved: (0, 0), at: Some((0, 0)), finger: None, follow: false, grid: None, sight: None, done: None }
    }

    /// The keypad is left. The title keeps its highlight for the next look, so the place is kept too, without the
    /// steps that never went out. A place not known starts at 1 again.
    pub fn close(&mut self) {
        *self = Self { at: self.unqueued().or(Some((0, 0))), ..Self::new() };
    }

    /// The place without the steps still waiting.
    fn unqueued(&self) -> Option<(i32, i32)> {
        self.at.map(|at| {
            self.queue.iter().fold(at, |(c, r), step| {
                let (x, y) = step.way();
                ((c - x).rem_euclid(COLUMNS), (r - y).rem_euclid(ROWS))
            })
        })
    }

    /// The keys' boxes: where they were seen, at this view, else as measured.
    pub fn grid(&self, fov: f32) -> Grid {
        let fov = if fov > 0.0 { fov } else { FOV };
        self.grid.filter(|g| (g.fov - fov).abs() < 0.5).unwrap_or_else(|| Grid::measured(fov))
    }

    /// A sight not had before: it places the keys. The key it says, if it is from after the last step.
    fn sight(&mut self, seen: Option<Seen>, fov: f32) -> Option<(i32, i32)> {
        let seen = seen.filter(|s| self.sight.is_none_or(|was| s.when > was))?;
        let key = self.grid(fov).key(seen.at)?;
        self.sight = Some(seen.when);
        let pitch: [f32; 2] = std::array::from_fn(|n| seen.size[n] * APART[n]);
        let first = [seen.at[0] - key.0 as f32 * pitch[0], seen.at[1] - key.1 as f32 * pitch[1]];
        self.grid = Some(Grid { first, pitch, fov: if fov > 0.0 { fov } else { FOV } });
        (self.now.is_none() && self.done.is_none_or(|done| seen.when >= done + SETTLE)).then_some(key)
    }

    /// The highlight is on `key`, whatever was counted: the dot goes there.
    fn set_right(&mut self, key: (i32, i32)) {
        self.at = Some(key);
        if self.finger.is_some() {
            self.finger = Some([key.0 as f32 + 0.5, key.1 as f32 + 0.5]);
        }
        (self.follow, self.round) = (false, None);
    }

    fn push(&mut self, step: Step) {
        let (x, y) = step.way();
        self.at = self.at.map(|(c, r)| ((c + x).rem_euclid(COLUMNS), (r + y).rem_euclid(ROWS)));
        self.queue.push_back(step);
    }

    /// Whether `step` goes past the edge and round.
    fn wraps(&self, step: Step) -> bool {
        let (x, y) = step.way();
        self.at.is_some_and(|(c, r)| !(0..COLUMNS).contains(&(c + x)) || !(0..ROWS).contains(&(r + y)))
    }

    /// The held ways once each, none past an edge.
    fn step_held(&mut self, ways: [bool; 4]) {
        for (step, held) in Step::WAYS.into_iter().zip(ways) {
            if held && !self.wraps(step) {
                self.push(step);
            }
        }
    }

    fn type_digit(&mut self, digit: i32) {
        let Some((c, r)) = self.at else { return };
        self.follow = false;
        let (column, row) = match digit {
            0 => (1, 3),
            10 => (0, 3),
            11 => (2, 3),
            _ => ((digit - 1) % 3, (digit - 1) / 3),
        };
        self.walk((c, r), (column, row));
        self.push(Step::Press);
    }

    /// All the way to a key, not round the edges.
    fn walk(&mut self, (c, r): (i32, i32), (column, row): (i32, i32)) {
        for _ in 0..(row - r).abs() {
            self.push(if row > r { Step::Down } else { Step::Up });
        }
        for _ in 0..(column - c).abs() {
            self.push(if column > c { Step::Right } else { Step::Left });
        }
    }

    /// One frame: the press to hold now.
    pub fn frame(&mut self, input: Input, now: Instant) -> Option<Step> {
        let was = std::mem::replace(&mut self.was, input);
        if input.pad {
            self.at = None;
        }
        let looked = self.sight(input.seen, input.fov);
        if let Some(key) = looked.filter(|&key| !input.opening && self.queue.is_empty() && self.at != Some(key)) {
            self.set_right(key);
        }
        if input.opening {
            // What is held now was held for something else, and counts once it was let go.
            for digit in 0..12 {
                if input.digits & !was.digits & (1 << digit) != 0 {
                    self.type_digit(digit);
                }
            }
            return None;
        }
        let before = self.at;
        // Opposite keys are none.
        let [up, down, left, right] = input.ways;
        let ways = [up && !down, down && !up, left && !right, right && !left];
        let fresh: [bool; 4] = std::array::from_fn(|n| ways[n] && !was.ways[n]);
        let count = |ways: [bool; 4]| ways.iter().filter(|&&w| w).count();
        if count(fresh) > 0 {
            self.follow = false;
            // To a corner: neither may go round. One alone goes where the title takes it.
            let corner = count(ways) > 1 && (count(fresh) > 1 || self.since.is_some_and(|s| now.duration_since(s) < TOGETHER));
            for (step, new) in Step::WAYS.into_iter().zip(fresh) {
                if new && !self.wraps(step) {
                    self.push(step);
                } else if new && !corner {
                    self.round = Some((step, now));
                }
            }
            if corner {
                self.round = None;
            }
            (self.since, self.again) = (Some(now), Some(now + FIRST_REPEAT));
        } else if count(ways) == 0 {
            (self.since, self.again) = (None, None);
        } else if self.again.is_some_and(|at| now >= at) && self.queue.is_empty() {
            self.step_held(ways);
            self.again = Some(now + REPEAT * count(ways) as u32);
        }
        if let Some((step, _)) = self.round.filter(|r| now.duration_since(r.1) >= TOGETHER) {
            self.round = None;
            self.push(step);
        }
        for digit in 0..12 {
            if input.digits & !was.digits & (1 << digit) != 0 {
                self.type_digit(digit);
            }
        }
        if input.press && !was.press {
            self.push(Step::Press);
        }
        // The keys moved the highlight: the finger goes with it, or its dot is left on another key.
        if let Some((c, r)) = self.at.filter(|_| self.at != before && self.finger.is_some()) {
            self.finger = Some([c as f32 + 0.5, r as f32 + 0.5]);
        }
        self.point(input.motion);
        if input.click && !was.click {
            // On the key under the finger, wherever the highlight is.
            if let (Some(at), Some(on)) = (self.at, self.under()) {
                self.walk(at, on);
            }
            self.follow = false;
            self.push(Step::Press);
        }
        if let Some((step, since)) = self.now {
            let age = now.duration_since(since);
            self.frames += 1;
            if age < PUSH || self.frames < PUSH_FRAMES {
                return Some(step);
            }
            if age < PUSH + if step == Step::Press { PRESSED } else { REST } || self.frames < PUSH_FRAMES + REST_FRAMES {
                return None;
            }
            (self.now, self.done) = (None, Some(now));
        }
        // A press only where the highlight is seen to be: else it walks there first.
        if self.queue.front() == Some(&Step::Press) && self.sight.is_some_and(|at| now.duration_since(at) < BLIND) {
            let settled = self.done.map(|done| done + SETTLE);
            if settled.is_some_and(|from| self.sight < Some(from) && now < from + LOOK) {
                return None;
            }
            let seen = input.seen.and_then(|s| (settled.is_none_or(|from| s.when >= from)).then(|| self.grid(input.fov).key(s.at)).flatten());
            if let (Some((c, r)), Some(target)) = (seen, self.unqueued())
                && (c, r) != target
            {
                let ahead = self.queue.split_off(0);
                let at = self.at;
                self.walk((c, r), target);
                self.queue.extend(ahead);
                self.at = at;
            }
        }
        let step = self.queue.pop_front()?;
        self.now = Some((step, now));
        self.frames = 0;
        Some(step)
    }

    /// The key the highlight is taken to be on once every step is through, for the log.
    pub fn at(&self) -> Option<(i32, i32)> {
        self.at
    }

    /// The finger on the keypad, and whether it is pressed.
    pub fn finger(&self) -> Option<([f32; 2], bool)> {
        self.finger.filter(|_| self.at.is_some()).map(|at| (at, self.was.click))
    }

    /// The key under the finger.
    fn under(&self) -> Option<(i32, i32)> {
        self.finger.map(|[x, y]| ((x as i32).clamp(0, COLUMNS - 1), (y as i32).clamp(0, ROWS - 1)))
    }

    /// The mouse's motion moves the finger, and the highlight follows it, a step at a time so that it can turn back.
    fn point(&mut self, (dx, dy): (i32, i32)) {
        let Some((c, r)) = self.at else {
            self.finger = None;
            return self.drag((dx, dy));
        };
        if (dx, dy) != (0, 0) {
            // It starts on the highlighted key.
            let [x, y] = self.finger.unwrap_or([c as f32 + 0.5, r as f32 + 0.5]);
            self.finger = Some([(x + dx as f32 / KEY[0]).clamp(0.0, COLUMNS as f32), (y + dy as f32 / KEY[1]).clamp(0.0, ROWS as f32)]);
            self.follow = true;
        }
        if !self.follow || !self.queue.is_empty() {
            return;
        }
        let Some((column, row)) = self.under() else { return };
        match (row - r, column - c) {
            (0, 0) => self.follow = false,
            (0, across) => self.push(if across > 0 { Step::Right } else { Step::Left }),
            (down, _) => self.push(if down > 0 { Step::Down } else { Step::Up }),
        }
    }

    /// The mouse's motion with the highlight's place not known: a step along the way it went most, none waiting behind another and none past an edge.
    fn drag(&mut self, (dx, dy): (i32, i32)) {
        if !self.queue.is_empty() {
            self.moved = (0, 0);
            return;
        }
        self.moved = (self.moved.0.saturating_add(dx), self.moved.1.saturating_add(dy));
        let (x, y) = self.moved;
        if x.abs().max(y.abs()) < COUNTS {
            return;
        }
        self.moved = (0, 0);
        let step = match (x.abs() >= y.abs(), x > 0, y > 0) {
            (true, true, _) => Step::Right,
            (true, false, _) => Step::Left,
            (false, _, true) => Step::Down,
            (false, _, false) => Step::Up,
        };
        if !self.wraps(step) {
            self.push(step);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Step::{Down, Left, Press, Right, Up};
    use super::*;

    /// The presses made in `ms` with `input` held.
    fn run(k: &mut Keypad, now: &mut Instant, input: Input, ms: u64) -> Vec<Step> {
        let (mut out, mut last) = (Vec::new(), None);
        for _ in 0..ms / 10 {
            let step = k.frame(input, *now);
            if step != last {
                out.extend(step);
            }
            last = step;
            *now += Duration::from_millis(10);
        }
        out
    }

    fn ways(ways: [bool; 4]) -> Input {
        Input { ways, ..Input::default() }
    }

    #[test]
    fn two_keys_are_one_step_each_and_do_not_go_round() {
        let (mut k, mut now) = (Keypad::new(), Instant::now());
        let up_left = ways([true, false, true, false]);
        assert_eq!(run(&mut k, &mut now, up_left, 400), [], "in the corner already");
        run(&mut k, &mut now, Input::default(), 300);
        assert_eq!(run(&mut k, &mut now, ways([false, true, false, true]), 400), [Down, Right]);
        run(&mut k, &mut now, Input::default(), 300);
        assert_eq!(run(&mut k, &mut now, up_left, 3000), [Up, Left], "held: stops in the corner");
        assert_eq!(k.at, Some((0, 0)));
    }

    #[test]
    fn a_second_key_a_moment_later_does_not_go_round_either() {
        let (mut k, mut now) = (Keypad::new(), Instant::now());
        assert_eq!(run(&mut k, &mut now, ways([false, false, false, true]), 30), [Right]);
        assert_eq!(run(&mut k, &mut now, ways([true, false, false, true]), 300), [Right], "still that press, and none up from the top row");
        assert_eq!(k.at, Some((1, 0)));
    }

    #[test]
    fn two_keys_a_few_frames_apart_in_the_corner_stay_there() {
        let (mut k, mut now) = (Keypad::new(), Instant::now());
        assert_eq!(run(&mut k, &mut now, ways([true, false, false, false]), 40), []);
        assert_eq!(run(&mut k, &mut now, ways([true, false, true, false]), 1000), []);
        assert_eq!(k.at, Some((0, 0)));
    }

    #[test]
    fn one_key_alone_may_go_round() {
        let (mut k, mut now) = (Keypad::new(), Instant::now());
        assert_eq!(run(&mut k, &mut now, ways([true, false, false, false]), 200), [Up]);
        assert_eq!(k.at, Some((0, 3)));
    }

    #[test]
    fn a_held_key_steps_on_to_the_edge() {
        let (mut k, mut now) = (Keypad::new(), Instant::now());
        assert_eq!(run(&mut k, &mut now, ways([false, true, false, false]), 3000), [Down; 3]);
    }

    #[test]
    fn digits_walk_to_their_key_and_press_it() {
        let (mut k, mut now) = (Keypad::new(), Instant::now());
        let digit = |d: u16| Input { digits: 1 << d, ..Input::default() };
        assert_eq!(run(&mut k, &mut now, digit(1), 400), [Press]);
        assert_eq!(run(&mut k, &mut now, digit(9), 1000), [Down, Down, Right, Right, Press]);
        assert_eq!(run(&mut k, &mut now, digit(0), 1000), [Down, Left, Press]);
        // The same digit twice, let go between.
        run(&mut k, &mut now, Input::default(), 100);
        assert_eq!(run(&mut k, &mut now, digit(0), 400), [Press]);
    }

    #[test]
    fn clear_and_hash_have_keys_too() {
        let (mut k, mut now) = (Keypad::new(), Instant::now());
        assert_eq!(run(&mut k, &mut now, Input { digits: 1 << 10, ..Input::default() }, 1200), [Down, Down, Down, Press]);
        assert_eq!(run(&mut k, &mut now, Input { digits: 1 << 11, ..Input::default() }, 1200), [Right, Right, Press]);
    }

    #[test]
    fn typed_quickly_all_digits_arrive() {
        let (mut k, mut now) = (Keypad::new(), Instant::now());
        let mut out = Vec::new();
        for d in [2u16, 5, 8] {
            out.extend(run(&mut k, &mut now, Input { digits: 1 << d, ..Input::default() }, 50));
            out.extend(run(&mut k, &mut now, Input::default(), 10));
        }
        out.extend(run(&mut k, &mut now, Input::default(), 4000));
        out.dedup_by(|a, b| a == b && *a != Down);
        assert_eq!(out, [Right, Press, Down, Press, Down, Press]);
    }

    #[test]
    fn the_highlight_follows_the_finger_and_a_click_presses_its_key() {
        let (mut k, mut now) = (Keypad::new(), Instant::now());
        // From the middle of 1 to 9, at once.
        assert_eq!(k.frame(Input { motion: (180, 92), ..Input::default() }, now), Some(Down));
        assert_eq!(run(&mut k, &mut now, Input::default(), 1000), [Down, Down, Right, Right]);
        assert_eq!((k.at, k.under()), (Some((2, 2)), Some((2, 2))));
        assert_eq!(run(&mut k, &mut now, Input { click: true, ..Input::default() }, 500), [Press]);
        // The keys move the highlight, and the finger with it.
        run(&mut k, &mut now, ways([true, false, false, false]), 200);
        run(&mut k, &mut now, Input::default(), 200);
        assert_eq!((k.at, k.finger().map(|f| f.0)), (Some((2, 1)), Some([2.5, 1.5])));
        assert_eq!(run(&mut k, &mut now, Input { click: true, ..Input::default() }, 500), [Press]);
        run(&mut k, &mut now, Input { digits: 1, ..Input::default() }, 1000);
        assert_eq!(k.finger().map(|f| f.0), Some([1.5, 3.5]), "typed digits too");
    }

    #[test]
    fn two_keys_pressed_quickly_from_8_are_4() {
        let (mut k, mut now) = (Keypad::new(), Instant::now());
        run(&mut k, &mut now, Input { digits: 1 << 8, ..Input::default() }, 1000);
        run(&mut k, &mut now, Input::default(), 100);
        assert_eq!(k.at, Some((1, 2)));
        let mut out = run(&mut k, &mut now, ways([true, false, false, false]), 30);
        out.extend(run(&mut k, &mut now, ways([true, false, true, false]), 200));
        out.dedup();
        assert_eq!(out, [Up, Left]);
        assert_eq!(k.at, Some((0, 1)));
    }

    /// A sight of the key at (column, row) with the measured boxes.
    fn seen(column: i32, row: i32, when: Instant) -> Input {
        let grid = Grid::measured(FOV);
        let at = grid.on_screen([column as f32 + 0.5, row as f32 + 0.5]);
        Input { seen: Some(Seen { at, size: [PITCH[0] / APART[0], PITCH[1] / APART[1]], when }), ..Input::default() }
    }

    #[test]
    fn what_is_seen_wins_over_the_count_and_the_dot_goes_there() {
        let (mut k, mut now) = (Keypad::new(), Instant::now());
        run(&mut k, &mut now, Input { motion: (90, 0), ..Input::default() }, 10);
        run(&mut k, &mut now, Input::default(), 1000);
        k.frame(seen(1, 3, now), now);
        assert_eq!((k.at, k.finger().map(|f| f.0)), (Some((1, 3)), Some([1.5, 3.5])));
        assert_eq!(run(&mut k, &mut now, Input { click: true, ..Input::default() }, 500), [Press]);
    }

    #[test]
    fn a_press_walks_from_where_the_highlight_is_seen() {
        let (mut k, mut now) = (Keypad::new(), Instant::now());
        // 3 is typed; the second step Right is lost: the picture has 2.
        assert_eq!(k.frame(Input { digits: 1 << 3, ..seen(0, 0, now) }, now), Some(Right));
        let (mut out, mut last) = (vec![Right], Some(Right));
        for _ in 0..200 {
            now += Duration::from_millis(10);
            let rights = out.iter().filter(|&&s| s == Right).count();
            let step = k.frame(seen(if rights < 3 { 1 } else { 2 }, 0, now), now);
            if step != last {
                out.extend(step);
            }
            last = step;
        }
        assert_eq!(out, [Right, Right, Right, Press]);
        assert_eq!(k.at, Some((2, 0)));
    }

    #[test]
    fn the_dot_is_on_the_keys_of_the_picture() {
        // 1920 x 1080: 1 was at 928, 437, 0 at 990, 541 and # at 1050, 541.
        let grid = Grid::measured(FOV);
        for (at, x, y) in [([0.5, 0.5], 928.0, 437.0), ([1.5, 3.5], 990.0, 541.0), ([2.5, 3.5], 1050.0, 541.0)] {
            let [u, v] = grid.on_screen(at);
            let (px, py) = (960.0 + u * 1080.0, 540.0 + v * 1080.0);
            assert!((px - x).abs() < 3.0 && (py - y).abs() < 3.0, "{at:?}: {px} {py}");
        }
        assert!(Grid::measured(FOV / 2.0).pitch[0] > grid.pitch[0] * 1.9, "zoomed they are further apart");
    }

    #[test]
    fn at_a_low_frame_rate_a_press_still_lasts_frames() {
        let (mut k, start) = (Keypad::new(), Instant::now());
        let frames: Vec<_> = (0..12).map(|n| k.frame(Input { digits: 1 << 2, ..Input::default() }, start + Duration::from_millis(n * 100))).collect();
        assert_eq!(frames[..8], [Some(Right), Some(Right), Some(Right), None, None, Some(Press), Some(Press), Some(Press)]);
    }

    #[test]
    fn nothing_is_lost_while_the_view_goes_there() {
        let (mut k, mut now) = (Keypad::new(), Instant::now());
        // Walked up to it with the keys and the mouse moving.
        let walking = Input { motion: (60, 0), opening: true, ..ways([false, false, false, true]) };
        assert_eq!(run(&mut k, &mut now, walking, 500), []);
        assert_eq!(run(&mut k, &mut now, Input { digits: 1 << 2, ..walking }, 100), [], "typed: it waits");
        assert_eq!((k.at, k.finger()), (Some((1, 0)), None));
        assert_eq!(run(&mut k, &mut now, ways([false, false, false, true]), 1000), [Right, Press], "still held: no step of its own");
        run(&mut k, &mut now, Input::default(), 100);
        assert_eq!(run(&mut k, &mut now, ways([false, false, false, true]), 200), [Right]);
    }

    #[test]
    fn the_view_is_there_once_it_stands_still() {
        let (mut o, start) = (Opening::new(), Instant::now());
        let at = |ms: u64| start + Duration::from_millis(ms);
        assert!(o.frame(50.0, at(0)) && o.frame(40.0, at(400)) && o.frame(30.0, at(800)) && o.frame(17.9, at(1000)) && o.frame(17.9, at(1200)));
        assert!(!o.frame(17.9, at(1300)));
        assert!(!o.frame(25.0, at(1400)), "zoomed later: still there");
        let mut o = Opening::new();
        assert!((0..29).all(|n| o.frame(n as f32, at(n * 100))));
        assert!(!o.frame(1.0, at(3000)), "never still");
    }

    #[test]
    fn leaving_keeps_the_highlight_without_the_steps_not_made() {
        let (mut k, mut now) = (Keypad::new(), Instant::now());
        run(&mut k, &mut now, Input { digits: 1 << 8, ..Input::default() }, 1000);
        k.close();
        k.close();
        assert_eq!((k.at, k.finger()), (Some((1, 2)), None), "still on 8");
        assert_eq!(run(&mut k, &mut now, Input { digits: 1 << 7, ..Input::default() }, 1000), [Left, Press]);
        // Left with the walk to 3 hardly begun: only its first step went out.
        k.frame(Input::default(), now);
        now += Duration::from_millis(500);
        assert_eq!(k.frame(Input { digits: 1 << 3, ..Input::default() }, now), Some(Up));
        k.close();
        assert_eq!(k.at, Some((0, 1)));
    }

    #[test]
    fn after_a_controllers_move_digits_do_nothing() {
        let (mut k, mut now) = (Keypad::new(), Instant::now());
        k.frame(Input { pad: true, ..Input::default() }, now);
        assert_eq!(run(&mut k, &mut now, Input { digits: 1 << 5, ..Input::default() }, 500), []);
        assert_eq!(run(&mut k, &mut now, ways([true, false, false, false]), 200), [Up], "the keys still do");
    }
}
