//! A door's keypad, a cash machine and other screens with a highlight that the D-pad moves from key to key.
//!
//! The keys and the mouse went in as the left stick: two movement keys together moved the highlight both ways at
//! once, past the edges and round to the other side, and the mouse kept it running. Here everything becomes single
//! presses of the D-pad, one way at a time: the movement keys and arrows, the mouse's motion (as a finger dragging
//! the highlight; its left button presses the key), and typed digits, which walk to their key and press it.
//!
//! The title says nowhere where the highlight is. It is followed from the steps made here, from the first key (1) of
//! a telephone's twelve, going round at the edges. A controller's own D-pad or stick is not followed: after it, typed
//! digits do nothing until the screen is opened again.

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
const PUSH: Duration = Duration::from_millis(70);
const REST: Duration = Duration::from_millis(70);
/// A held key steps again after this, then at this pace.
const FIRST_REPEAT: Duration = Duration::from_millis(450);
const REPEAT: Duration = Duration::from_millis(180);
/// Two keys pressed within this are one move to the corner.
const TOGETHER: Duration = Duration::from_millis(60);
/// Mouse counts one step takes.
const COUNTS: i32 = 90;
/// A telephone's keys.
const COLUMNS: i32 = 3;
const ROWS: i32 = 4;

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
    /// Bit n: the digit n.
    pub digits: u16,
    /// The left mouse button or Enter.
    pub press: bool,
    /// The mouse's counts.
    pub motion: (i32, i32),
    /// A controller moves the highlight itself.
    pub pad: bool,
}

#[derive(Debug)]
pub struct Keypad {
    queue: VecDeque<Step>,
    /// The press on its way.
    now: Option<(Step, Instant)>,
    was: Input,
    /// When the last of the held ways went down, and when they step again.
    since: Option<Instant>,
    again: Option<Instant>,
    /// A key alone at an edge waits [`TOGETHER`] for a second one before it goes round.
    round: Option<(Step, Instant)>,
    moved: (i32, i32),
    /// Column and row once the queue is through; `None`: not known.
    at: Option<(i32, i32)>,
}

impl Default for Keypad {
    fn default() -> Self {
        Self::new()
    }
}

impl Keypad {
    pub const fn new() -> Self {
        let was = Input { ways: [false; 4], digits: 0, press: false, motion: (0, 0), pad: false };
        Self { queue: VecDeque::new(), now: None, was, since: None, again: None, round: None, moved: (0, 0), at: Some((0, 0)) }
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
        let (column, row) = if digit == 0 { (1, 3) } else { ((digit - 1) % 3, (digit - 1) / 3) };
        for _ in 0..(row - r).abs() {
            self.push(if row > r { Step::Down } else { Step::Up });
        }
        for _ in 0..(column - c).abs() {
            self.push(if column > c { Step::Right } else { Step::Left });
        }
        self.push(Step::Press);
    }

    /// One frame: the press to hold now.
    pub fn frame(&mut self, input: Input, now: Instant) -> Option<Step> {
        let was = std::mem::replace(&mut self.was, input);
        if input.pad {
            self.at = None;
        }
        // Opposite keys are none.
        let [up, down, left, right] = input.ways;
        let ways = [up && !down, down && !up, left && !right, right && !left];
        let fresh: [bool; 4] = std::array::from_fn(|n| ways[n] && !was.ways[n]);
        let count = |ways: [bool; 4]| ways.iter().filter(|&&w| w).count();
        if count(fresh) > 0 {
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
        for digit in 0..10 {
            if input.digits & !was.digits & (1 << digit) != 0 {
                self.type_digit(digit);
            }
        }
        if input.press && !was.press {
            self.push(Step::Press);
        }
        self.drag(input.motion);
        if let Some((step, since)) = self.now {
            let age = now.duration_since(since);
            if age < PUSH {
                return Some(step);
            }
            if age < PUSH + REST {
                return None;
            }
            self.now = None;
        }
        let step = self.queue.pop_front()?;
        self.now = Some((step, now));
        Some(step)
    }

    /// The mouse's motion: a step along the way it went most, none waiting behind another and none past an edge.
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
    fn typed_quickly_all_digits_arrive() {
        let (mut k, mut now) = (Keypad::new(), Instant::now());
        let mut out = Vec::new();
        for d in [2u16, 5, 8] {
            out.extend(run(&mut k, &mut now, Input { digits: 1 << d, ..Input::default() }, 50));
            out.extend(run(&mut k, &mut now, Input::default(), 10));
        }
        out.extend(run(&mut k, &mut now, Input::default(), 2000));
        out.dedup_by(|a, b| a == b && *a != Down);
        assert_eq!(out, [Right, Press, Down, Press, Down, Press]);
    }

    #[test]
    fn the_mouse_moves_one_way_at_a_time_and_clicks() {
        let (mut k, mut now) = (Keypad::new(), Instant::now());
        let motion = |motion| Input { motion, ..Input::default() };
        assert_eq!(k.frame(motion((-400, -300)), now), None, "not past the edge");
        assert_eq!(k.frame(motion((100, 60)), now), Some(Right));
        assert_eq!(run(&mut k, &mut now, Input::default(), 1000), [Right], "and no further");
        assert_eq!(run(&mut k, &mut now, Input { press: true, ..Input::default() }, 500), [Press]);
        assert_eq!(k.at, Some((1, 0)));
    }

    #[test]
    fn after_a_controllers_move_digits_do_nothing() {
        let (mut k, mut now) = (Keypad::new(), Instant::now());
        k.frame(Input { pad: true, ..Input::default() }, now);
        assert_eq!(run(&mut k, &mut now, Input { digits: 1 << 5, ..Input::default() }, 500), []);
        assert_eq!(run(&mut k, &mut now, ways([true, false, false, false]), 200), [Up], "the keys still do");
    }
}
