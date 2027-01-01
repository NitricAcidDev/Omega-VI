//! Reads of the title's sound archive.
//!
//! Sounds share the storage queue with models and textures. While driving, hundreds of those can
//! wait at once, and a sound that comes behind them is silent until it is read. The title's sounds
//! are small, so a waiting one is taken first, whatever its queue's class, with the reads that stand
//! before it in its own queue: the title is told of it only after those (`OMEGA_SOUND_FIRST=0`: in
//! the title's order). One line about every 30 seconds says how long they waited, and how long until
//! the title was told.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Sound reads taken ahead of others in a row, before one in the ordinary order.
pub(super) const MOST_IN_A_ROW: u8 = 8;
const EVERY: Duration = Duration::from_secs(30);
/// Waits kept for a line. The longest and the count go by all of them.
const KEPT: usize = 4096;

/// Reads of other files taken early because a sound stood behind them.
static STOOD_BEFORE: AtomicU32 = AtomicU32::new(0);
/// Status entries behind a sound: how many came late, and the longest, in microseconds.
static TOLD_LATE: AtomicU32 = AtomicU32::new(0);
static TOLD_LONGEST: AtomicU64 = AtomicU64::new(0);
/// Longer than this counts as late. In play, streams ran dry in the stretches with waits above 500 ms.
const LATE: Duration = Duration::from_millis(200);

pub(super) fn stood_before() {
    STOOD_BEFORE.fetch_add(1, Relaxed);
}

/// The title was told that a sound is read, this long after it was submitted. Called with the
/// scheduler locked.
pub(super) fn told(after: Duration) {
    TOLD_LONGEST.fetch_max(after.as_micros() as u64, Relaxed);
    if after >= LATE {
        TOLD_LATE.fetch_add(1, Relaxed);
    }
}

/// Whether the file at `name` is a sound archive (`audio.rpf`).
pub(super) fn archive(name: &str) -> bool {
    let base = name.rsplit(['\\', '/']).next().unwrap_or(name).to_ascii_lowercase();
    base.starts_with("audio") && base.ends_with(".rpf")
}

fn on(value: Option<&str>) -> bool {
    value.is_none_or(|v| v.trim() != "0")
}

pub(super) fn first() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| on(std::env::var("OMEGA_SOUND_FIRST").ok().as_deref()))
}

/// The least priority of a worker while it reads a sound. With every core busy, a helper below
/// normal, or a primary among the frame's threads, can stand still for longer than the read takes.
pub(super) fn priority(worker: i32) -> i32 {
    if first() { lifted(worker) } else { worker }
}

fn lifted(worker: i32) -> i32 {
    worker.max(windows_sys::Win32::System::Threading::THREAD_PRIORITY_ABOVE_NORMAL)
}

#[derive(Default)]
struct Waits {
    since: Option<Instant>,
    reads: usize,
    bytes: u64,
    failed: usize,
    queue_us: Vec<u32>,
    longest_queue: Duration,
    longest_work: Duration,
}

impl Waits {
    fn add(&mut self, now: Instant, queue: Duration, work: Duration, bytes: u32, ok: bool) -> Option<Waits> {
        let since = *self.since.get_or_insert(now);
        if self.queue_us.len() < KEPT {
            self.queue_us.push(queue.as_micros().min(u128::from(u32::MAX)) as u32);
        }
        self.reads += 1;
        self.bytes += u64::from(bytes);
        self.failed += usize::from(!ok);
        self.longest_queue = self.longest_queue.max(queue);
        self.longest_work = self.longest_work.max(work);
        (now.duration_since(since) >= EVERY).then(|| std::mem::take(self))
    }

    /// The median and the 95th of a hundred, in ms.
    fn spread(&mut self) -> (f32, f32) {
        self.queue_us.sort_unstable();
        let at = |of: usize| self.queue_us.get((self.queue_us.len().max(1) - 1) * of / 100).map_or(0.0, |&us| us as f32 / 1000.0);
        (at(50), at(95))
    }
}

/// A read of a sound archive has landed: its time in the queue and at work.
pub(super) fn landed(queue: Duration, work: Duration, bytes: u32, ok: bool) {
    static WAITS: Mutex<Option<Waits>> = Mutex::new(None);
    let full = WAITS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_default()
        .add(Instant::now(), queue, work, bytes, ok);
    let Some(mut w) = full else { return };
    let (median, p95) = w.spread();
    let ms = |d: Duration| d.as_secs_f32() * 1000.0;
    tracing::info!(
        reads = w.reads,
        mb = w.bytes >> 20,
        failed = w.failed,
        queue_ms = format_args!("{median:.1}/{p95:.1}/{:.1}", ms(w.longest_queue)),
        longest_work_ms = format_args!("{:.1}", ms(w.longest_work)),
        told_late = TOLD_LATE.swap(0, Relaxed),
        told_longest_ms = format_args!("{:.1}", TOLD_LONGEST.swap(0, Relaxed) as f32 / 1000.0),
        stood_before = STOOD_BEFORE.swap(0, Relaxed),
        first = first(),
        "sound reads, queue as median/p95/longest"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_sound_archive_counts() {
        assert!(archive(r"G:\audio.rpf"));
        assert!(archive("game:/AUDIO.RPF"));
        assert!(!archive(r"G:\audio\levels.rpf"));
        assert!(!archive(r"G:\data.rpf"));
        assert!(!archive(r"G:\audio.dat"));
    }

    #[test]
    fn sound_goes_first_unless_told() {
        assert!(on(None) && on(Some("1")) && on(Some("")));
        assert!(!on(Some(" 0 ")));
    }

    #[test]
    fn a_sound_read_is_lifted_and_never_lowered() {
        assert_eq!([lifted(-1), lifted(0), lifted(1), lifted(2)], [1, 1, 1, 2]);
    }

    #[test]
    fn a_line_holds_thirty_seconds_and_starts_over() {
        let (mut waits, start) = (Waits::default(), Instant::now());
        let ms = Duration::from_millis;
        for i in 0..99 {
            assert!(waits.add(start, ms(i), ms(1), 1 << 20, true).is_none());
        }
        let mut full = waits.add(start + EVERY, ms(900), ms(7), 1 << 20, false).unwrap();
        assert_eq!((full.reads, full.bytes >> 20, full.failed), (100, 100, 1));
        assert_eq!((full.longest_queue, full.longest_work), (ms(900), ms(7)));
        assert_eq!(full.spread(), (49.0, 94.0));
        assert_eq!((waits.reads, waits.since), (0, None));
    }
}
