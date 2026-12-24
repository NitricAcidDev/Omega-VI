//! A cash machine's screen by touch: the mouse is a finger on it.
//!
//! Its page is an `fwuiWidget` tree of its own, 1024 x 1024 (the canvas in it 3840 x 2880), but unlike the phone's no
//! focus controller works it: a script moves the highlight by the D-pad. Read live (24 Dec 2026): a button is a widget
//! with two parts, its frame ([`FRAME`]), shown only while it is the highlighted one, and its body ([`BODY`]). One that
//! cannot be picked is not visible in the title's terms. So where the buttons are and which is highlighted is read from
//! the tree each frame, and the D-pad is pressed ([`Walk`]) until the one under the finger is it. The dot is drawn on
//! the page itself, by a layer as large as the page that has nothing of its own to draw, as the phone's is.

use std::sync::{Mutex, PoisonError};

use super::phone::{ALL, CONTENT, DRAWS_NOTHING, SCALER, children, class, rect, top, u32_at, u64_at, usable, visible};
use super::*;

/// The names of a button's two parts.
const FRAME: u32 = 0x9d85_fc2d;
const BODY: u32 = 0xa40d_9538;
/// The page is looked through this often, and what was seen holds for so long.
const LOOK_US: u64 = 12_000;
const LASTS_US: u64 = 400_000;
/// More widgets than such a page has.
const MOST: usize = 600;
/// Mouse counts across the whole page.
const COUNTS: f32 = 1500.0;
/// The dot's radius in the canvas' units.
const DOT: f32 = 46.0;
/// A press of the D-pad, and how long the highlight has to follow it.
const PRESS_US: u64 = 50_000;
const FOLLOW_US: u64 = 260_000;

/// Up, down, left, right and select, as places in the phone's presses.
pub const SELECT: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Button {
    /// In the page's units.
    place: [f32; 4],
    highlighted: bool,
    /// It can be picked: not greyed out.
    pick: bool,
}

struct State {
    wanted: bool,
    looked: u64,
    seen: u64,
    screens: u64,
    layer: u64,
    /// The page's size, and the dot's radii, in its units.
    size: [f32; 2],
    radii: [f32; 2],
    buttons: Vec<Button>,
    finger: Option<[f32; 2]>,
    /// The mouse was used: the dot shows.
    used: bool,
    drawn: Option<([f32; 2], bool)>,
    held: bool,
    walk: Walk,
}

static STATE: Mutex<State> = Mutex::new(State {
    wanted: false,
    looked: 0,
    seen: 0,
    screens: 0,
    layer: 0,
    size: [0.0; 2],
    radii: [0.0; 2],
    buttons: Vec::new(),
    finger: None,
    used: false,
    drawn: None,
    held: false,
    walk: Walk::new(),
});

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Leads the highlight to the button under the finger, one press of the D-pad at a time, and presses it when tapped.
#[derive(Debug)]
struct Walk {
    /// The finger moved: the highlight is to follow it.
    follow: bool,
    tap: bool,
    /// The press on its way: which, since when, from which button.
    press: Option<(usize, u64, usize)>,
    /// Nothing moved for this press from this button.
    stuck: Vec<(usize, usize)>,
}

impl Walk {
    const fn new() -> Self {
        Self { follow: false, tap: false, press: None, stuck: Vec::new() }
    }

    /// The press to hold now. `on`: the button under the finger.
    fn step(&mut self, buttons: &[Button], on: Option<usize>, now: u64) -> Option<usize> {
        // A greyed out one keeps its frame after the highlight left it, but the page may open with the highlight on it.
        let at = buttons.iter().position(|b| b.highlighted && b.pick).or_else(|| buttons.iter().position(|b| b.highlighted));
        if let Some((press, since, from)) = self.press {
            let age = now.saturating_sub(since);
            if age < PRESS_US {
                return Some(press);
            }
            let moved = press == SELECT || at.is_some_and(|at| at != from);
            // A gap after each press, or the next is not one of its own.
            if age < PRESS_US * 2 || (!moved && age < FOLLOW_US) {
                return None;
            }
            self.press = None;
            if !moved {
                self.stuck.push((from, press));
            } else {
                self.stuck.clear();
            }
        }
        let (Some(on), Some(at)) = (on, at) else {
            self.tap = false;
            return None;
        };
        if on == at {
            self.follow = false;
            if !std::mem::take(&mut self.tap) {
                return None;
            }
            self.press = Some((SELECT, now, at));
            return Some(SELECT);
        }
        if !(self.follow || self.tap) {
            return None;
        }
        let centre = |b: &Button| [b.place[0] + b.place[2] / 2.0, b.place[1] + b.place[3] / 2.0];
        let ([x, y], [to_x, to_y]) = (centre(&buttons[at]), centre(&buttons[on]));
        let (across, along) = (to_x - x, to_y - y);
        let sideways = usize::from(across > 0.0) + 2;
        let upright = usize::from(along > 0.0);
        // Another row first; along a row only then.
        let rows = along.abs() > buttons[at].place[3] / 2.0;
        let columns = across.abs() > buttons[at].place[2] / 2.0;
        let ways = [(rows, upright), (columns, sideways)];
        let Some(press) = ways.iter().filter(|w| w.0).map(|w| w.1).find(|&w| !self.stuck.contains(&(at, w))) else {
            // The way there is not known: neither the highlight nor the tap goes on.
            (self.follow, self.tap) = (false, false);
            return None;
        };
        self.press = Some((press, now, at));
        Some(press)
    }
}

/// Each input update: such a page may be up now.
pub fn want(on: bool) {
    let mut st = state();
    if st.wanted == on {
        return;
    }
    st.wanted = on;
    (st.finger, st.used, st.drawn, st.held, st.walk) = (None, false, None, false, Walk::new());
    (st.seen, st.layer, st.screens) = (0, 0, 0);
    st.buttons.clear();
}

/// A page with buttons is on the screen.
pub fn up() -> bool {
    let st = state();
    st.wanted && !st.buttons.is_empty() && now_us().saturating_sub(st.seen) < LASTS_US
}

/// Each input update with the page up: the mouse's counts and its left button. The press to hold now.
pub fn finger((dx, dy): (i32, i32), pressed: bool) -> Option<usize> {
    let now = now_us();
    let mut st = state();
    let st = &mut *st;
    let middle = st.size.map(|v| v / 2.0);
    let mut at = st.finger.unwrap_or(middle);
    if (dx, dy) != (0, 0) {
        // The page is drawn 4 to 3: as far up as across on the screen.
        let scale = st.size[0] / COUNTS;
        at = [(at[0] + dx as f32 * scale).clamp(0.0, st.size[0]), (at[1] + dy as f32 * scale * 4.0 / 3.0).clamp(0.0, st.size[1])];
        st.used = true;
        st.walk.follow = true;
        st.walk.stuck.clear();
    }
    st.finger = Some(at);
    if pressed && !st.held {
        st.used = true;
        st.walk.tap = true;
        st.walk.stuck.clear();
    }
    st.held = pressed;
    let on = st.buttons.iter().position(|b| b.pick && rect_area_at(b.place, at[0], at[1]).is_some());
    st.walk.step(&st.buttons, on, now)
}

/// The dot to draw on `widget`, if it is the page's layer: its place, radii and whether it is pressed.
pub(super) fn dot_on(widget: u64) -> Option<Option<([f32; 2], [f32; 2], bool)>> {
    let mut st = state();
    if widget == 0 || widget != st.layer {
        return None;
    }
    let dot = st.finger.filter(|_| st.used && st.wanted).map(|at| (at, st.held));
    st.drawn = dot;
    Some(dot.map(|(at, held)| (at, st.radii, held)))
}

/// On the thread of `screens`, before their update: finds the page's buttons and has the dot drawn where it is now.
pub(super) fn look(base: usize, screens: u64) {
    let now = now_us();
    {
        let st = state();
        if !st.wanted || base == 0 || (st.screens == screens && now.saturating_sub(st.looked) < LOOK_US) {
            return;
        }
        // Another page's screens, while one is known.
        if st.screens != 0 && st.screens != screens && now.saturating_sub(st.seen) < LASTS_US {
            return;
        }
    }
    let count = u32_at(screens + 0x12e4) as usize;
    if count == 0 || count > MOST {
        return;
    }
    let first = u64_at(u64_at(screens + 0x12e8));
    if class(base, first).is_none() {
        return;
    }
    let root = top(base, first);
    let size = rect(root);
    // The HUD's screens are the whole screen's size.
    if !usable(size) || size[2..] == [3840.0, 2160.0] || !visible(root) {
        return;
    }
    let (buttons, canvas, layer) = read(base, root);
    if buttons.is_empty() {
        return;
    }
    let mut st = state();
    if !st.wanted {
        return;
    }
    if st.seen == 0 {
        tracing::info!(buttons = buttons.len(), layer = layer != 0, "page: buttons found, the mouse is a finger on it");
    }
    (st.looked, st.seen, st.screens, st.size) = (now, now, screens, [size[2], size[3]]);
    st.radii = [DOT * size[2] / canvas[0], DOT * size[3] / canvas[1]];
    if st.buttons.len() != buttons.len() || st.buttons.iter().zip(&buttons).any(|(a, b)| a.place != b.place) {
        // Another page: what was on its way is not for it.
        (st.walk.tap, st.walk.press) = (false, None);
        st.walk.stuck.clear();
    }
    st.buttons = buttons;
    let new = st.layer != layer;
    st.layer = layer;
    let dot = st.finger.filter(|_| st.used).map(|at| (at, st.held));
    let again = new || dot != st.drawn;
    drop(st);
    if layer != 0 && again {
        // SAFETY: a widget of these screens, on their thread, as for the phone's dot (`phone::look`).
        unsafe {
            (*((layer + 0x148) as *const AtomicU32)).fetch_and(!DRAWS_NOTHING, Ordering::Relaxed);
            super::phone::invalidate(base, layer, if new { ALL } else { CONTENT });
        }
    }
}

/// The buttons shown under `root` that can be picked, the canvas' size and the layer for the dot.
fn read(base: usize, root: u64) -> (Vec<Button>, [f32; 2], u64) {
    let page = rect(root);
    let (mut buttons, mut canvas, mut layer) = (Vec::new(), [page[2], page[3]], 0);
    let (mut level, mut seen) = (vec![(root, 0usize)], 0);
    while let Some((w, depth)) = level.pop() {
        seen += 1;
        if seen > MOST {
            break;
        }
        let parts = children(base, w);
        let part = |name: u32| parts.iter().copied().find(|&p| u32_at(p + 0x134) == name);
        if let (Some(frame), Some(body)) = (part(FRAME), part(BODY)) {
            let [x, y, wide, high] = rect(body);
            let place = [x, y, wide * page[2] / canvas[0], high * page[3] / canvas[1]];
            if place[2] > 1.0 && place[3] > 1.0 {
                buttons.push(Button { place, highlighted: visible(frame) && usable(rect(frame)), pick: visible(w) });
            }
            continue;
        }
        if !visible(w) {
            continue;
        }
        if class(base, w) == Some(SCALER) && let Some(size) = parts.iter().map(|&p| rect(p)).find(|&r| usable(r)) {
            canvas = [size[2], size[3]];
        }
        // As the phone's: right under the screen's one widget, as large as it, and it draws nothing.
        let own = rect(w);
        if depth == 2 && own[2..] == page[2..] && (u32_at(w + 0x148) & DRAWS_NOTHING != 0 || w == state().layer) {
            layer = w;
        }
        if depth < 16 {
            level.extend(parts.into_iter().rev().map(|p| (p, depth + 1)));
        }
    }
    (buttons, canvas, layer)
}

#[cfg(test)]
mod tests {
    use super::{Button, SELECT, Walk};

    /// The machine's first page: Withdraw, Transactions, Exit (Deposit cannot be picked).
    fn page(highlighted: usize) -> Vec<Button> {
        [514.3, 628.1, 901.7].iter().enumerate().map(|(n, &y)| Button { place: [326.4, y, 371.2, 85.3], highlighted: n == highlighted, pick: true }).collect()
    }

    /// Runs the walk on a page whose highlight follows up and down; the presses made and where it ended.
    fn run(walk: &mut Walk, mut at: usize, on: Option<usize>, stops: bool) -> (Vec<usize>, usize) {
        let (mut out, mut last) = (Vec::new(), None);
        for frame in 0..200u64 {
            let press = walk.step(&page(at), on, 1_000_000 + frame * 16_000);
            if press != last {
                if let Some(p) = press {
                    out.push(p);
                    if !stops {
                        at = match p {
                            0 => at.saturating_sub(1),
                            1 => (at + 1).min(2),
                            _ => at,
                        };
                    }
                }
                last = press;
            }
        }
        (out, at)
    }

    #[test]
    fn the_highlight_goes_to_the_button_under_the_finger() {
        let mut walk = Walk { follow: true, ..Walk::new() };
        assert_eq!(run(&mut walk, 0, Some(2), false), (vec![1, 1], 2));
        walk.follow = true;
        assert_eq!(run(&mut walk, 2, Some(0), false), (vec![0, 0], 0));
    }

    #[test]
    fn a_tap_presses_the_button_once_the_highlight_is_there() {
        let mut walk = Walk { tap: true, ..Walk::new() };
        assert_eq!(run(&mut walk, 0, Some(1), false), (vec![1, SELECT], 1));
        assert_eq!(run(&mut walk, 1, Some(1), false).0, [], "once");
    }

    #[test]
    fn a_tap_beside_the_buttons_is_nothing_and_the_keys_keep_the_highlight() {
        let mut walk = Walk { tap: true, follow: true, ..Walk::new() };
        assert_eq!(run(&mut walk, 0, None, false).0, []);
        let mut walk = Walk::new();
        assert_eq!(run(&mut walk, 0, Some(2), false).0, [], "the finger rests, the arrows moved it");
    }

    #[test]
    fn a_page_that_opens_on_a_greyed_out_button_is_left_from_there() {
        let mut buttons = page(9);
        buttons.insert(0, Button { place: [326.4, 400.6, 371.2, 85.3], highlighted: true, pick: false });
        let mut walk = Walk { follow: true, ..Walk::new() };
        assert_eq!(walk.step(&buttons, Some(1), 1_000_000), Some(1), "down");
        // The greyed out one's frame is still on when the highlight has moved.
        buttons[1].highlighted = true;
        assert_eq!(walk.step(&buttons, Some(1), 1_200_000), None);
        assert!(!walk.follow, "there");
    }

    #[test]
    fn a_highlight_that_does_not_follow_is_not_pressed_on_and_on() {
        let mut walk = Walk { tap: true, ..Walk::new() };
        assert_eq!(run(&mut walk, 0, Some(2), true).0, [1], "and nothing else is selected");
    }
}
