//! Omega: the start waits only for the pipelines the game is known to use.
//!
//! The title creates about 84,000 pipelines and draws with a few thousand
//! of them. With nothing cached, making all of them before the world takes
//! the better part of an hour, and the start menu and the loading screen
//! stood until the last one was made. Now they stand for the ones that
//! count: every compute pipeline (a dispatch cannot do without its own),
//! the graphics pipelines this PC drew with before, and those in
//! `known_pipelines.txt`. The rest is made behind the game by one worker
//! below normal priority, and a draw that needs one of them first asks for
//! it ahead of the queue, as always (`super::ready`).
//!
//! `known_pipelines.txt` holds the first 8 hex digits of pipeline keys
//! (`super::key_of`: a hash over shader hashes and state, nothing of the
//! title's own can be read back from it). Two of the title's 84,000
//! pipelines sharing 8 digits only makes one more of them early.
//!
//! A launch with a warm cache is as before: its queue is empty before the
//! grace time ([`GRACE`]) is over. `OMEGA_PIPELINE_EARLY_START=0` waits for
//! every pipeline again. So does a title build whose pipelines are not in
//! the list ([`MIN_GRAPHICS`]), or one whose render phases have no wait of
//! ours (`super::super::PHASE_WAIT_INSTALLED`).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

const KNOWN: &str = include_str!("known_pipelines.txt");

/// How long the wait goes on for the other pipelines once the needed ones
/// are made: the title still creates some, and a warm cache is through
/// with all of them in that time.
const GRACE: Duration = Duration::from_secs(15);

/// Graphics pipelines of the list or of this PC's history that must have
/// come by before their being made means anything. With fewer, this title
/// build draws with others and the wait is for all.
const MIN_GRAPHICS: u64 = 500;

/// Free memory (physical and commit) the pipelines nobody asked for leave
/// to the game while it plays.
const ROOM_IN_PLAY: u64 = 4 << 30;

/// How long the title's watchdog is fed for the rest's sake once the title
/// goes on: it loads its world beside the compiles.
const FEED_AFTER: Duration = Duration::from_secs(5 * 60);

/// Needed pipelines ever queued, those not made yet, and the graphics ones
/// among them.
static NEEDED: AtomicU64 = AtomicU64::new(0);
static PENDING: AtomicU64 = AtomicU64::new(0);
static GRAPHICS: AtomicU64 = AtomicU64::new(0);

/// Needed ones made when the start menu opened: the count on screen starts
/// anew for the second batch.
static SHOWN_FROM: AtomicU64 = AtomicU64::new(0);

/// The start menu may go on, with the startup workers still at the rest.
static MENU_OPEN: AtomicBool = AtomicBool::new(false);

/// The title went on past its render phases with pipelines still queued.
static BACKLOG: AtomicBool = AtomicBool::new(false);
static WENT_ON: OnceLock<Instant> = OnceLock::new();

fn switched_on(value: Option<&str>) -> bool {
    value.is_none_or(|v| !matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false"))
}

/// Whether the known pipelines are marked and waited for. Lazy mode queues
/// only needed pipelines in the first place.
pub(super) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = switched_on(std::env::var("OMEGA_PIPELINE_EARLY_START").ok().as_deref())
            && !super::lazy_pipelines();
        tracing::info!(on, known = list().len(), "pipelines: start with the known ones made");
        on
    })
}

/// The first 8 hex digits of a pipeline key.
fn prefix(key: &str) -> Option<u32> {
    u32::from_str_radix(key.get(..8)?, 16).ok()
}

fn parse(text: &str) -> Vec<u32> {
    let mut list: Vec<u32> = text
        .lines()
        .filter(|line| !line.starts_with('#'))
        .flat_map(str::split_ascii_whitespace)
        .filter(|word| word.len() == 8)
        .filter_map(prefix)
        .collect();
    list.sort_unstable();
    list.dedup();
    list
}

fn list() -> &'static [u32] {
    static LIST: OnceLock<Vec<u32>> = OnceLock::new();
    LIST.get_or_init(|| parse(KNOWN))
}

/// Whether the pipeline with `key` is in the list that comes with the runner.
pub(super) fn listed(key: &str) -> bool {
    prefix(key).is_some_and(|key| list().binary_search(&key).is_ok())
}

/// [`listed`], with the early start on.
pub(super) fn known(key: &str) -> bool {
    enabled() && listed(key)
}

/// A needed pipeline came new to the queue (under the queue's lock, before
/// a worker can take it).
pub(super) fn queued(graphics: bool) {
    NEEDED.fetch_add(1, Ordering::Relaxed);
    PENDING.fetch_add(1, Ordering::Relaxed);
    GRAPHICS.fetch_add(u64::from(graphics), Ordering::Relaxed);
}

/// One of them left it.
pub(super) fn made() {
    PENDING.fetch_sub(1, Ordering::Relaxed);
}

/// What the waits look at.
#[derive(Clone, Copy)]
pub(super) struct Sample {
    pub(super) on: bool,
    /// The reader of the earlier runs' list is still at it.
    pub(super) listing: bool,
    pub(super) pending: u64,
    pub(super) graphics: u64,
}

pub(super) fn sample(listing: bool) -> Sample {
    Sample {
        on: enabled() && super::super::render_phase_wait_is_installed(),
        listing,
        pending: PENDING.load(Ordering::Relaxed),
        graphics: GRAPHICS.load(Ordering::Relaxed),
    }
}

impl Sample {
    /// Whether the needed ones are what the wait is for.
    fn counts(self) -> bool {
        self.on && self.graphics >= MIN_GRAPHICS
    }
}

/// One wait's view of the needed pipelines: since when they are all made.
#[derive(Default)]
pub(super) struct Ready(Option<Instant>);

impl Ready {
    /// Whether the wait can end with other pipelines still queued.
    pub(super) fn check(&mut self, s: Sample, now: Instant, grace: Duration) -> bool {
        if !s.counts() || s.listing || s.pending != 0 {
            self.0 = None;
            return false;
        }
        now.duration_since(*self.0.get_or_insert(now)) >= grace
    }
}

/// The time the other pipelines get once the needed ones are made. Render
/// phases built again later in the run are not held for the rest once more.
pub(super) fn grace() -> Duration {
    if backlog() { Duration::ZERO } else { GRACE }
}

pub(super) fn open_menu() {
    if !MENU_OPEN.swap(true, Ordering::Relaxed) {
        SHOWN_FROM.store(made_of().0, Ordering::Relaxed);
    }
}

pub(super) fn menu_open() -> bool {
    MENU_OPEN.load(Ordering::Relaxed)
}

/// The title goes on with `waiting` pipelines still to make.
pub(super) fn go_on() {
    let _ = WENT_ON.set(Instant::now());
    BACKLOG.store(true, Ordering::Relaxed);
}

/// Whether the rest is being made behind the game.
pub(super) fn backlog() -> bool {
    BACKLOG.load(Ordering::Relaxed)
}

/// The queue is empty: nothing is left behind the game.
pub(super) fn drained() {
    BACKLOG.store(false, Ordering::Relaxed);
}

/// Whether a pipeline nobody asked for can be made beside the game now.
pub(super) fn room_in_play(headroom: Option<(u64, u64)>) -> bool {
    headroom.is_none_or(|(commit, physical)| commit.min(physical) >= ROOM_IN_PLAY)
}

/// Whether only the rest is queued, long after the title went on: hours of
/// it must not keep the title's watchdog from seeing a freeze.
pub(super) fn only_the_rest() -> bool {
    backlog()
        && PENDING.load(Ordering::Relaxed) == 0
        && WENT_ON.get().is_some_and(|at| at.elapsed() >= FEED_AFTER)
}

/// Needed pipelines made and ever queued.
fn made_of() -> (u64, u64) {
    let pending = PENDING.load(Ordering::Relaxed);
    let of = NEEDED.load(Ordering::Relaxed).max(pending);
    (of - pending, of)
}

/// The count on screen while the needed ones are what the wait is for.
pub(super) fn shown(s: Sample) -> Option<(u64, u64)> {
    let (made, of) = made_of();
    let from = SHOWN_FROM.load(Ordering::Relaxed).min(made);
    s.counts().then_some((made - from, of - from))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEEDED_MADE: Sample = Sample { on: true, listing: false, pending: 0, graphics: MIN_GRAPHICS };

    #[test]
    fn the_shipped_list_parses_whole_and_finds_its_own_keys() {
        let words = KNOWN.lines().filter(|l| !l.starts_with('#')).flat_map(str::split_ascii_whitespace);
        let mut count = 0;
        for word in words {
            assert_eq!(word.len(), 8, "{word}");
            assert!(listed(&format!("{word}00000000ffffffff00000000")), "{word}");
            count += 1;
        }
        assert_eq!(count, list().len(), "sorted, none twice");
        assert!(count as u64 > 4 * MIN_GRAPHICS);
    }

    #[test]
    fn keys_are_matched_by_their_first_eight_digits() {
        let list = parse("# a comment 11111111\n0000000a ffffffff\n\n0000000a 123 nothex!!\n");
        assert_eq!(list, [10, u32::MAX]);
        assert_eq!(prefix("0000000a5555"), Some(10));
        assert_eq!(prefix("000a"), None);
        assert_eq!(prefix("zzzzzzzz"), None);
    }

    #[test]
    fn the_wait_ends_a_grace_time_after_the_last_needed_one() {
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        let grace = Duration::from_secs(15);
        let mut ready = Ready::default();
        assert!(!ready.check(NEEDED_MADE, at(0), grace));
        assert!(!ready.check(NEEDED_MADE, at(14), grace));
        // The title created one more: the grace time starts over.
        assert!(!ready.check(Sample { pending: 1, ..NEEDED_MADE }, at(16), grace));
        assert!(!ready.check(NEEDED_MADE, at(20), grace));
        assert!(!ready.check(NEEDED_MADE, at(34), grace));
        assert!(ready.check(NEEDED_MADE, at(35), grace));
        assert!(Ready::default().check(NEEDED_MADE, at(0), Duration::ZERO));
    }

    #[test]
    fn everything_is_waited_for_unless_the_known_ones_came_by() {
        let now = Instant::now();
        for s in [
            Sample { on: false, ..NEEDED_MADE },
            Sample { listing: true, ..NEEDED_MADE },
            Sample { graphics: MIN_GRAPHICS - 1, ..NEEDED_MADE },
            Sample { pending: 1, ..NEEDED_MADE },
        ] {
            assert!(!Ready::default().check(s, now, Duration::ZERO));
        }
        assert!(shown(Sample { graphics: 0, ..NEEDED_MADE }).is_none());
        assert!(shown(Sample { on: false, ..NEEDED_MADE }).is_none());
    }

    #[test]
    fn the_switch_is_on_unless_told_off() {
        assert!(switched_on(None));
        assert!(switched_on(Some("1")));
        for off in ["0", " off ", "FALSE"] {
            assert!(!switched_on(Some(off)));
        }
    }

    #[test]
    fn the_rest_leaves_the_game_its_memory() {
        assert!(room_in_play(None));
        assert!(room_in_play(Some((ROOM_IN_PLAY, ROOM_IN_PLAY))));
        assert!(!room_in_play(Some((ROOM_IN_PLAY - 1, 64 << 30))));
        assert!(!room_in_play(Some((64 << 30, ROOM_IN_PLAY - 1))));
    }
}
