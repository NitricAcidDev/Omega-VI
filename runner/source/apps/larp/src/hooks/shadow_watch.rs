//! A line a minute of play about the sun's shadows, to tell from the log whether they pop in.
//!
//! The game draws the sun's shadows into four cascades, each a phase of the frame. This counts
//! how often each is drawn and the longest it went undrawn, and samples how far the cascades
//! reach: the game stretches that distance as the camera rises, and hands the shadows to ray
//! tracing alone in some places. It reads the game's own numbers and changes nothing.
//! `OMEGA_SHADOW_WATCH=0` turns it off.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(60);
/// The phase that opens a frame's draws.
const FRAME: u32 = 62;
/// Cascades 0 to 3.
const CASCADES: std::ops::RangeInclusive<u32> = 23..=26;
/// Ray-traced shadows of the lamps and of the sun.
const TRACED: std::ops::RangeInclusive<u32> = 46..=47;

struct Place {
    splits: usize,
    flags: usize,
    cascades_on: u8,
}

static ON: AtomicBool = AtomicBool::new(false);
static PLACE: OnceLock<Place> = OnceLock::new();
static COUNTS: Mutex<Counts> = Mutex::new(Counts::new());

pub(super) fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Whether the summary is to be made: known build, not switched off.
pub(super) fn arm(hash: &str, base: usize) -> bool {
    if std::env::var("OMEGA_SHADOW_WATCH").is_ok_and(|v| v.trim() == "0") {
        return false;
    }
    let Some(s) = larp_game::hooks::hooks(hash).and_then(|h| h.sun_shadows) else { return false };
    let _ = PLACE.set(Place { splits: base + s.splits, flags: base + s.flags, cascades_on: s.cascades_on });
    ON.store(true, Ordering::Relaxed);
    true
}

/// The title is about to record phase `id`.
pub(super) fn phase(id: u32) {
    if id != FRAME && !CASCADES.contains(&id) && !TRACED.contains(&id) {
        return;
    }
    let line = {
        let mut counts = COUNTS.lock().unwrap_or_else(|e| e.into_inner());
        if id == FRAME {
            let Some(p) = PLACE.get() else { return };
            // SAFETY: the exact build's mapped, aligned globals (`arm` checked the image's hash).
            let (reach, flags) = unsafe {
                (((p.splits + 16) as *const f32).read_volatile(), (p.flags as *const u8).read_volatile())
            };
            counts.frame((flags & p.cascades_on != 0).then_some(reach));
            counts.due(Instant::now())
        } else {
            counts.drawn(id);
            None
        }
    };
    if let Some(line) = line {
        tracing::info!("shadow watch: {line}");
    }
}

struct Counts {
    since: Option<Instant>,
    frames: u32,
    /// Frames in which ray tracing alone made the sun's shadows.
    without: u32,
    cascades: [u32; 4],
    /// Frames since each was last drawn, and the longest that was.
    age: [u32; 4],
    longest: [u32; 4],
    traced: [u32; 2],
    reach: Vec<f32>,
}

impl Counts {
    const fn new() -> Self {
        Self {
            since: None,
            frames: 0,
            without: 0,
            cascades: [0; 4],
            age: [0; 4],
            longest: [0; 4],
            traced: [0; 2],
            reach: Vec::new(),
        }
    }

    /// A frame begins; `reach` is how far the cascades go, none while they are off.
    fn frame(&mut self, reach: Option<f32>) {
        self.frames += 1;
        match reach {
            Some(r) => {
                if r.is_finite() {
                    self.reach.push(r);
                }
                for (age, longest) in self.age.iter_mut().zip(&mut self.longest) {
                    *age += 1;
                    *longest = (*longest).max(*age);
                }
            }
            None => {
                self.without += 1;
                self.age = [0; 4];
            }
        }
    }

    fn drawn(&mut self, id: u32) {
        if CASCADES.contains(&id) {
            let i = (id - CASCADES.start()) as usize;
            self.cascades[i] += 1;
            self.age[i] = 0;
        } else {
            self.traced[(id - TRACED.start()) as usize] += 1;
        }
    }

    /// The summary, when a minute has passed.
    fn due(&mut self, now: Instant) -> Option<String> {
        let since = *self.since.get_or_insert(now);
        if now.duration_since(since) < EVERY {
            return None;
        }
        let line = self.line();
        let age = self.age;
        *self = Self::new();
        self.since = Some(now);
        self.age = age;
        Some(line)
    }

    fn line(&mut self) -> String {
        self.reach.sort_unstable_by(f32::total_cmp);
        let at = |part: f32| self.reach.get(((self.reach.len() as f32 - 1.0).max(0.0) * part) as usize).copied().unwrap_or(0.0);
        let a_frame = |n: u32| f64::from(n) / f64::from(self.frames.max(1));
        let drawn = self.cascades.map(|n| format!("{:.2}", a_frame(n))).join(" / ");
        let longest = self.longest.map(|n| n.to_string()).join(" / ");
        format!(
            "{} frames; cascades 0 to 3 drawn a frame {drawn}, the longest undrawn in frames {longest}; they reach \
             {:.0} m (lowest tenth {:.0}, highest {:.0}); frames without cascades {:.1} %; ray-traced passes a frame: \
             lamps {:.2}, sun {:.2}",
            self.frames,
            at(0.5),
            at(0.1),
            at(1.0),
            100.0 * a_frame(self.without),
            a_frame(self.traced[0]),
            a_frame(self.traced[1]),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cascade_left_undrawn_shows() {
        let mut c = Counts::new();
        for frame in 0..10 {
            c.frame(Some(170.0 + frame as f32));
            for id in CASCADES {
                if id != 26 || frame % 5 == 0 {
                    c.drawn(id);
                }
            }
            c.drawn(47);
        }
        assert_eq!(c.longest, [1, 1, 1, 5]);
        let line = c.line();
        assert!(line.contains("1.00 / 1.00 / 1.00 / 0.20"), "{line}");
        assert!(line.contains("reach 174 m (lowest tenth 170, highest 179)"), "{line}");
        assert!(line.contains("lamps 0.00, sun 1.00"), "{line}");
    }

    #[test]
    fn a_stretch_with_ray_tracing_alone_is_no_gap() {
        let mut c = Counts::new();
        for _ in 0..50 {
            c.frame(None);
        }
        assert_eq!((c.without, c.longest), (50, [0; 4]));
        assert!(c.line().contains("frames without cascades 100.0 %"));
    }

    #[test]
    fn one_line_a_minute() {
        let mut c = Counts::new();
        let start = Instant::now();
        assert!(c.due(start).is_none());
        c.frame(Some(170.0));
        assert!(c.due(start + Duration::from_secs(59)).is_none());
        assert!(c.due(start + EVERY).is_some_and(|l| l.starts_with("1 frames;")));
        assert!(c.reach.is_empty() && c.due(start + EVERY).is_none());
    }
}
