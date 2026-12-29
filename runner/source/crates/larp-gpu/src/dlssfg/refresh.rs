//! Fewer generated pictures where VSync leaves no room for them.
//!
//! With VSync each picture on the screen takes a refresh, a generated one too, so the title can
//! render at most the refresh rate over the multiplier: 4x on a 60 Hz screen holds it at 15 frames
//! a second, whatever the card could do. Where it is held that way fewer pictures are generated
//! to each of its frames. The screen shows as many as before, and more of them are rendered.
//! Where the card no longer fills the screen the count goes back up, never over what the player
//! asked for, and at least one picture stays.
//!
//! `OMEGA_FG_REFRESH=0` leaves the count as it was asked for.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};

/// Seconds in a row the title is held before one picture goes.
const HELD_FOR: u32 = 2;
/// Seconds in a row the screen is not filled before one comes back.
const SHORT_FOR: u32 = 5;

/// Pictures taken from the count asked for.
static LESS: AtomicU32 = AtomicU32::new(0);

pub(super) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| crate::enabled_by_default("OMEGA_FG_REFRESH"))
}

/// `count`, within what the screen leaves room for.
pub(super) fn within(count: u32) -> u32 {
    if count == 0 { 0 } else { count.saturating_sub(LESS.load(Relaxed)).max(1) }
}

/// One second of play: `fps` frames of the title's, `count` pictures asked for to each, on a
/// screen of `refresh` hertz (none: nothing waits for it), under the title's own limit of `cap`.
pub(super) fn second(fps: f64, count: u32, refresh: Option<f64>, cap: f64) {
    static ROOM: Mutex<Room> = Mutex::new(Room { less: 0, held: 0, short: 0 });
    let mut room = ROOM.lock().unwrap_or_else(PoisonError::into_inner);
    room.second(fps, count, refresh, cap);
    if LESS.swap(room.less, Relaxed) != room.less {
        tracing::info!(
            asked = count + 1, now = count + 1 - room.less, refresh = refresh.unwrap_or_default(), fps,
            "frame generation: the multiplier follows what VSync leaves room for (OMEGA_FG_REFRESH=0 turns this off)"
        );
    }
}

#[derive(Debug, Default)]
struct Room {
    less: u32,
    held: u32,
    short: u32,
}

/// The rendered rate at which a screen of `refresh` hertz holds a title with `count` pictures to
/// each frame. Reflex stays a little under the refresh rate on a screen with a variable one.
fn holds_at(refresh: f64, count: u32) -> f64 {
    (refresh - refresh * refresh / 3600.0) * 0.985 / f64::from(count + 1)
}

impl Room {
    fn second(&mut self, fps: f64, asked: u32, refresh: Option<f64>, cap: f64) {
        let Some(refresh) = refresh.filter(|refresh| *refresh >= 24.0 && asked > 1) else {
            *self = Self::default();
            return;
        };
        self.less = self.less.min(asked - 1);
        let count = asked - self.less;
        let most = refresh / f64::from(count + 1);
        // More than the screen has room for: none were generated (a menu, a pause).
        if fps > most * 1.1 {
            (self.held, self.short) = (0, 0);
            return;
        }
        let held = count > 1 && fps >= holds_at(refresh, count) && most < cap * 0.97;
        let short = self.less > 0 && fps < holds_at(refresh, count + 1) * 0.95;
        self.held = if held { self.held + 1 } else { 0 };
        self.short = if short { self.short + 1 } else { 0 };
        if self.held >= HELD_FOR {
            self.less += 1;
        } else if self.short >= SHORT_FOR {
            self.less -= 1;
        } else {
            return;
        }
        (self.held, self.short) = (0, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The multiplier after `seconds` of a card that can render `able` frames a second.
    fn after(room: &mut Room, seconds: u32, able: f64, asked: u32, refresh: f64) -> u32 {
        for _ in 0..seconds {
            let count = asked - room.less;
            room.second(able.min(refresh / f64::from(count + 1)).min(60.0), asked, Some(refresh), 60.0);
        }
        asked - room.less + 1
    }

    #[test]
    fn a_60_hertz_screen_no_longer_holds_the_title_at_15() {
        assert_eq!(after(&mut Room::default(), 20, 38.0, 3, 60.0), 2);
        assert_eq!(after(&mut Room::default(), 20, 38.0, 3, 59.94), 2);
    }

    #[test]
    fn the_multiplier_is_the_least_that_fills_the_screen() {
        for (refresh, able, multiplier) in [(120.0, 38.0, 4), (120.0, 29.0, 4), (144.0, 38.0, 4), (120.0, 45.0, 3), (165.0, 45.0, 4)] {
            let filled = after(&mut Room::default(), 60, able, 3, refresh);
            assert!(filled <= multiplier, "{refresh} Hz, {able} able: {filled}x");
            assert!(able.min(refresh / f64::from(filled)) * f64::from(filled) >= able.min(refresh / 4.0) * 3.0);
        }
    }

    #[test]
    fn a_fast_screen_changes_nothing() {
        for able in [15.0, 28.6, 45.0, 90.0] {
            assert_eq!(after(&mut Room::default(), 60, able, 3, 239.0), 4, "{able}");
        }
    }

    #[test]
    fn it_comes_back_when_the_card_cannot_fill_the_screen_and_does_not_swing() {
        let mut room = Room::default();
        assert_eq!(after(&mut room, 30, 55.0, 3, 120.0), 2);
        let mut seen = Vec::new();
        for _ in 0..120 {
            seen.push(after(&mut room, 1, 25.0, 3, 120.0));
        }
        assert_eq!(seen.last(), Some(&4));
        assert!(seen.windows(2).filter(|w| w[0] != w[1]).count() <= 2, "{seen:?}");
    }

    #[test]
    fn menus_no_vsync_and_a_changed_choice_are_not_mistaken_for_a_held_title() {
        let mut room = Room::default();
        for _ in 0..30 {
            room.second(60.0, 3, Some(60.0), 60.0);
        }
        assert_eq!(room.less, 0, "a menu without generated pictures");
        assert_eq!(after(&mut room, 20, 38.0, 3, 60.0), 2);
        room.second(38.0, 1, Some(60.0), 60.0);
        assert_eq!(room.less, 0, "2x was asked for");
        assert_eq!(after(&mut room, 20, 38.0, 3, 60.0), 2);
        room.second(38.0, 3, None, 60.0);
        assert_eq!(room.less, 0, "VSync off");
    }
}
