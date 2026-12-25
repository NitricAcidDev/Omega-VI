//! A door's keypad, a safe and other screens with a highlight that the D-pad moves from key to key.
//!
//! The keys went in as the left stick: two movement keys together moved the highlight both ways at once, past the
//! edges and round to the other side. Here the movement keys and arrows are single presses of the D-pad, and Enter is
//! the press. The mouse and the number keys do nothing to the keys: where the highlight is can't be read from the
//! title, and following it by counting the steps went wrong.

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
    /// Enter.
    pub press: bool,
}

#[derive(Debug, Default)]
pub struct Keypad {
    queue: VecDeque<Step>,
    /// The press on its way, and how many frames it has had.
    now: Option<(Step, Instant)>,
    frames: u32,
    /// What was held a frame ago; `None` before the first.
    was: Option<Input>,
    /// When the held ways step again.
    again: Option<Instant>,
}

impl Keypad {
    pub const fn new() -> Self {
        Self { queue: VecDeque::new(), now: None, frames: 0, was: None, again: None }
    }

    /// One frame: the press to hold now.
    pub fn frame(&mut self, input: Input, now: Instant) -> Option<Step> {
        // What is held on the first frame was held for something else, and counts once it was let go.
        let was = self.was.replace(input).unwrap_or(input);
        // Opposite keys are none.
        let [up, down, left, right] = input.ways;
        let ways = [up && !down, down && !up, left && !right, right && !left];
        let fresh: [bool; 4] = std::array::from_fn(|n| ways[n] && !was.ways[n]);
        let held = ways.iter().filter(|&&w| w).count() as u32;
        if fresh.contains(&true) {
            self.queue.extend(Step::WAYS.into_iter().zip(fresh).filter_map(|(step, new)| new.then_some(step)));
            self.again = Some(now + FIRST_REPEAT);
        } else if held == 0 {
            self.again = None;
        } else if self.again.is_some_and(|at| now >= at) && self.queue.is_empty() {
            self.queue.extend(Step::WAYS.into_iter().zip(ways).filter_map(|(step, on)| on.then_some(step)));
            self.again = Some(now + REPEAT * held);
        }
        if input.press && !was.press {
            self.queue.push_back(Step::Press);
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
            self.now = None;
        }
        let step = self.queue.pop_front()?;
        self.now = Some((step, now));
        self.frames = 0;
        Some(step)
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

    /// A keypad that has had a frame with nothing held.
    fn idle() -> (Keypad, Instant) {
        let (mut k, now) = (Keypad::new(), Instant::now());
        k.frame(Input::default(), now);
        (k, now)
    }

    #[test]
    fn a_key_is_one_step_and_a_held_one_steps_on() {
        let (mut k, mut now) = idle();
        assert_eq!(run(&mut k, &mut now, ways([false, true, false, false]), 300), [Down]);
        run(&mut k, &mut now, Input::default(), 300);
        assert_eq!(run(&mut k, &mut now, ways([true, false, false, false]), 600), [Up, Up]);
    }

    #[test]
    fn two_keys_step_once_each_and_opposite_ones_not_at_all() {
        let (mut k, mut now) = idle();
        assert_eq!(run(&mut k, &mut now, ways([true, false, true, false]), 300), [Up, Left]);
        run(&mut k, &mut now, Input::default(), 300);
        assert_eq!(run(&mut k, &mut now, ways([false, false, true, true]), 1000), []);
        run(&mut k, &mut now, Input::default(), 100);
        assert_eq!(run(&mut k, &mut now, ways([false, false, false, true]), 200), [Right]);
    }

    #[test]
    fn enter_presses_once() {
        let (mut k, mut now) = idle();
        assert_eq!(run(&mut k, &mut now, Input { press: true, ..Input::default() }, 2000), [Press]);
    }

    #[test]
    fn what_was_held_on_the_way_there_does_nothing() {
        let (mut k, mut now) = (Keypad::new(), Instant::now());
        let held = Input { press: true, ..ways([true, false, false, false]) };
        assert_eq!(run(&mut k, &mut now, held, 1000), []);
        run(&mut k, &mut now, Input::default(), 100);
        assert_eq!(run(&mut k, &mut now, ways([true, false, false, false]), 200), [Up]);
    }

    #[test]
    fn at_a_low_frame_rate_a_press_still_lasts_frames() {
        let (mut k, start) = idle();
        let input = Input { press: true, ..ways([false, false, false, true]) };
        let frames: Vec<_> = (1..13).map(|n| k.frame(input, start + Duration::from_millis(n * 100))).collect();
        assert_eq!(frames[..8], [Some(Right), Some(Right), Some(Right), None, None, Some(Press), Some(Press), Some(Press)]);
    }
}
