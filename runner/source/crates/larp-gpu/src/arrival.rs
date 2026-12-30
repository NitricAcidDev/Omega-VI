//! How long a finer texture takes to arrive: from the moment the game asks for it to the submission
//! that shows it, split by stage. Always on: a few clock reads and a short lock for each texture and
//! each read, never one for each frame. One line about every 30 seconds in which something arrived.
//!
//! The stages of one texture follow one another and add up to the whole:
//!
//! 1. `queue`: until a storage worker starts the read that lands last.
//! 2. `read`: that read's time in the file.
//! 3. `decode`: the rest of its work (unpacking, writing the buffer).
//! 4. `upload`: detiling, and queueing the copies to the card.
//! 5. `notice`: until the game's own streaming tick sees the read done and takes the levels.
//! 6. `drain`: until the next submission takes the copies and the new views to the card.
//!
//! A texture may be read in several pieces at once. The piece that lands last is the one that holds
//! the texture back, so the first four stages are that piece's.
//!
//! A texture the runner still had on the card needs no read. It counts as `cached` and only its
//! last two stages are kept, with everything before them in `notice`.
//!
//! Reads that are not a texture's levels (models, collision, packed resources) are on the same line
//! with their time in the queue and their time at work.

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(30);
/// The game dropped the texture before it arrived, or the levels it asked for were never taken.
const GIVEN_UP: Duration = Duration::from_secs(30);
/// Samples of other reads kept for a line, picked evenly from all of them.
const OTHERS_MOST: usize = 4096;
const STAGES: [&str; 6] = ["queue", "read", "decode", "upload", "notice", "drain"];

struct Landing {
    submitted: Instant,
    began: Instant,
    read_us: u64,
    decoded: Instant,
    landed: Instant,
}

struct Step {
    asked: Instant,
    frame: u64,
    buffers: Vec<usize>,
    last: Option<Landing>,
}

/// One texture that arrived.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Row {
    stages: [u64; 6],
    /// The part of `queue` before the game submitted the read: its own batching.
    batch: u64,
    frames: u64,
    cached: bool,
}

impl Row {
    fn total(&self) -> u64 {
        self.stages.iter().sum()
    }
}

struct Taken {
    step: Step,
    at: Instant,
}

struct State {
    steps: Option<HashMap<usize, Step>>,
    /// The read buffers of the open steps: start to (end, texture).
    buffers: BTreeMap<usize, (usize, usize)>,
    taken: Vec<Taken>,
    rows: Vec<Row>,
    others: Vec<[u64; 2]>,
    others_seen: u64,
    random: u64,
    replaced: u64,
    since: Option<Instant>,
}

static STATE: Mutex<State> = Mutex::new(State {
    steps: None,
    buffers: BTreeMap::new(),
    taken: Vec::new(),
    rows: Vec::new(),
    others: Vec::new(),
    others_seen: 0,
    random: 0x9E37_79B9_7F4A_7C15,
    replaced: 0,
    since: None,
});
/// Textures taken by the game and not yet sent: a submission without any looks no further.
static WAITING: AtomicUsize = AtomicUsize::new(0);
/// What the hook of the game's viewport size saw (`apps/larp` `stream_size`): width and height, and
/// the ones it answered with.
static VIEW: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

thread_local! {
    static READ_US: Cell<u64> = const { Cell::new(0) };
}

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn us(d: Duration) -> u64 {
    d.as_micros() as u64
}

impl State {
    fn forget(&mut self, key: usize) -> Option<Step> {
        let step = self.steps.as_mut()?.remove(&key)?;
        for at in &step.buffers {
            // An address can already be another texture's.
            if self.buffers.get(at).is_some_and(|&(_, owner)| owner == key) {
                self.buffers.remove(at);
            }
        }
        Some(step)
    }

    fn asked(&mut self, key: usize, now: Instant, frame: u64) {
        if self.forget(key).is_some() {
            self.replaced += 1;
        }
        let step = Step { asked: now, frame, buffers: Vec::new(), last: None };
        self.steps.get_or_insert_with(HashMap::new).insert(key, step);
    }

    fn buffer(&mut self, key: usize, at: usize, len: usize) {
        if let Some(step) = self.steps.as_mut().and_then(|s| s.get_mut(&key)) {
            step.buffers.push(at);
            self.buffers.insert(at, (at.saturating_add(len), key));
        }
    }

    fn owner(&self, at: usize) -> Option<(usize, Instant)> {
        let (_, &(end, key)) = self.buffers.range(..=at).next_back()?;
        let step = self.steps.as_ref()?.get(&key)?;
        (at < end).then_some((key, step.asked))
    }

    fn landed(&mut self, owner: (usize, Instant), landing: Landing) {
        if let Some(step) = self.steps.as_mut().and_then(|s| s.get_mut(&owner.0))
            && step.asked == owner.1
            && step.last.as_ref().is_none_or(|l| l.landed < landing.landed)
        {
            step.last = Some(landing);
        }
    }

    fn sent(&mut self, now: Instant, frame: u64) {
        for Taken { step, at } in self.taken.drain(..) {
            let drain = us(now.saturating_duration_since(at));
            let (stages, batch, cached) = match &step.last {
                Some(l) => {
                    let work = us(l.decoded.saturating_duration_since(l.began));
                    let read = l.read_us.min(work);
                    let queue = us(l.began.saturating_duration_since(step.asked));
                    let upload = us(l.landed.saturating_duration_since(l.decoded));
                    let notice = us(at.saturating_duration_since(l.landed));
                    ([queue, read, work - read, upload, notice, drain],
                        us(l.submitted.saturating_duration_since(step.asked)).min(queue), false)
                }
                None if step.buffers.is_empty() => {
                    ([0, 0, 0, 0, us(at.saturating_duration_since(step.asked)), drain], 0, true)
                }
                // Taken although no read of it was seen to land.
                None => {
                    self.replaced += 1;
                    continue;
                }
            };
            self.rows.push(Row { stages, batch, frames: frame.saturating_sub(step.frame), cached });
        }
    }

    fn other(&mut self, sample: [u64; 2]) {
        if self.others.len() < OTHERS_MOST {
            self.others.push(sample);
        } else {
            // Any sample of the stretch is kept with the same chance: the ones that waited in a
            // burst must not all give way to the calm after it.
            self.random ^= self.random << 13;
            self.random ^= self.random >> 7;
            self.random ^= self.random << 17;
            let to = self.random % (self.others_seen + 1);
            if let Some(slot) = self.others.get_mut(to as usize) {
                *slot = sample;
            }
        }
        self.others_seen += 1;
    }
}

/// The game asks for more levels of the texture `key`.
pub fn asked(key: usize) {
    state().asked(key, Instant::now(), crate::frame::current());
}

/// A read of that texture will land at `at`.
pub fn buffer(key: usize, at: usize, len: usize) {
    state().buffer(key, at, len);
}

/// The game took the texture's new levels.
pub fn taken(key: usize) {
    let mut s = state();
    if let Some(step) = s.forget(key) {
        s.taken.push(Taken { step, at: Instant::now() });
        WAITING.store(s.taken.len(), Relaxed);
    }
}

/// A submission is about to take the copies and views queued so far.
pub(crate) fn sent() {
    if WAITING.load(Relaxed) != 0 {
        let mut s = state();
        s.sent(Instant::now(), crate::frame::current());
        WAITING.store(0, Relaxed);
    }
}

/// A read a storage worker has started.
pub struct Began {
    at: Instant,
    submitted: Instant,
    texture: Option<(usize, Instant)>,
}

/// A worker starts a request that writes at `at`, `texture` if that is a buffer of the runner's.
pub fn began(at: usize, texture: bool, submitted: Instant) -> Began {
    READ_US.set(0);
    let texture = if texture { state().owner(at) } else { None };
    Began { at: Instant::now(), submitted, texture }
}

/// The request under way on this thread read its file for this long.
pub fn read_took(d: Duration) {
    READ_US.set(READ_US.get() + us(d));
}

/// The request's bytes are there (`decoded`) and, a texture's, on their way to the card (now).
pub fn landed(began: Began, decoded: Instant) {
    let mut s = state();
    if let Some(owner) = began.texture {
        let landing = Landing { submitted: began.submitted, began: began.at, read_us: READ_US.get(), decoded, landed: Instant::now() };
        s.landed(owner, landing);
    } else {
        let queue = us(began.at.saturating_duration_since(began.submitted));
        s.other([queue, us(decoded.saturating_duration_since(began.at))]);
    }
    let batch = s.batch(Instant::now());
    drop(s);
    // Sorting is not for a worker with reads behind it.
    if let Some(batch) = batch {
        let _ = std::thread::Builder::new().name("larp-arrival".into()).spawn(move || batch.say());
    }
}

/// The size of the picture the game's streaming goes by, and the one it is told.
pub fn view(real: (u32, u32), told: (u32, u32)) {
    for (to, (w, h)) in VIEW.iter().zip([real, told]) {
        to.store(u64::from(w) << 32 | u64::from(h), Relaxed);
    }
}

fn at(sorted: &[u64], percent: usize) -> u64 {
    sorted.get((sorted.len() * percent).div_ceil(100).saturating_sub(1)).copied().unwrap_or(0)
}

/// Median, p95 and longest.
fn spread(values: impl Iterator<Item = u64>) -> [u64; 3] {
    let mut v: Vec<u64> = values.collect();
    v.sort_unstable();
    [50, 95, 100].map(|p| at(&v, p))
}

struct Ms([u64; 3]);

impl std::fmt::Display for Ms {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [a, b, c] = self.0.map(|us| us as f64 / 1000.0);
        write!(f, "{a:.1}/{b:.1}/{c:.1}")
    }
}

/// The stage with the most time over all rows, with its share of the whole in percent.
fn dominant(rows: &[Row]) -> (&'static str, u64) {
    let sums: [u64; 6] = std::array::from_fn(|i| rows.iter().map(|r| r.stages[i]).sum());
    let all: u64 = sums.iter().sum();
    let (i, most) = sums.iter().enumerate().max_by_key(|&(_, s)| s).unwrap_or((0, &0));
    (STAGES[i], (most * 100).checked_div(all).unwrap_or(0))
}

/// What a line is made of.
struct Batch {
    rows: Vec<Row>,
    others: Vec<[u64; 2]>,
    others_seen: u64,
    replaced: u64,
    open: usize,
}

impl State {
    /// The samples since the last line, when the next one is due.
    fn batch(&mut self, now: Instant) -> Option<Batch> {
        let since = *self.since.get_or_insert(now);
        if now.saturating_duration_since(since) < EVERY {
            return None;
        }
        self.since = Some(now);
        let old: Vec<usize> = self.steps.iter().flatten()
            .filter_map(|(&key, step)| (now.saturating_duration_since(step.asked) >= GIVEN_UP).then_some(key))
            .collect();
        for key in old {
            self.forget(key);
            self.replaced += 1;
        }
        Some(Batch {
            open: self.steps.as_ref().map_or(0, HashMap::len),
            rows: std::mem::take(&mut self.rows),
            others: std::mem::take(&mut self.others),
            others_seen: std::mem::take(&mut self.others_seen),
            replaced: std::mem::take(&mut self.replaced),
        })
    }
}

impl Batch {
    fn say(&self) {
        let read: Vec<Row> = self.rows.iter().copied().filter(|r| !r.cached).collect();
        let stage = |i: usize| Ms(spread(read.iter().map(|r| r.stages[i])));
        let (slowest, share) = dominant(&read);
        let [frames, frames_p95, _] = spread(read.iter().map(|r| r.frames));
        let [real, told] = VIEW.each_ref().map(|v| v.load(Relaxed)).map(|v| (v >> 32, v & 0xffff_ffff));
        tracing::info!(
            textures = read.len(),
            total = %Ms(spread(read.iter().map(Row::total))),
            slowest, share, frames, frames_p95,
            queue = %stage(0), of_it_game_batching = %Ms(spread(read.iter().map(|r| r.batch))), read = %stage(1), decode = %stage(2), upload = %stage(3),
            notice = %stage(4), drain = %stage(5),
            cached = self.rows.len() - read.len(),
            cached_total = %Ms(spread(self.rows.iter().filter(|r| r.cached).map(Row::total))),
            dropped = self.replaced, open = self.open,
            other_reads = self.others_seen,
            other_queue = %Ms(spread(self.others.iter().map(|o| o[0]))),
            other_work = %Ms(spread(self.others.iter().map(|o| o[1]))),
            view = %format_args!("{}x{} as {}x{}", real.0, real.1, told.0, told.1),
            "texture arrival, ms as median/p95/longest"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty() -> State {
        State {
            steps: None,
            buffers: BTreeMap::new(),
            taken: Vec::new(),
            rows: Vec::new(),
            others: Vec::new(),
            others_seen: 0,
            random: 1,
            replaced: 0,
            since: None,
        }
    }

    #[test]
    fn the_piece_that_lands_last_sets_the_stages_and_they_add_up() {
        let t = Instant::now();
        let ms = |n| t + Duration::from_millis(n);
        let mut s = empty();
        s.asked(7, t, 10);
        s.buffer(7, 0x1000, 0x100);
        s.buffer(7, 0x3000, 0x100);
        let owner = s.owner(0x1040).unwrap();
        assert_eq!(owner, (7, t));
        assert!(s.owner(0x1100).is_none());
        let landing = |a, read_us, b, c| Landing { submitted: ms(1), began: ms(a), read_us, decoded: ms(b), landed: ms(c) };
        s.landed(owner, landing(4, 1000, 9, 11));
        s.landed(owner, landing(2, 1000, 3, 5));
        let step = s.forget(7).unwrap();
        s.taken.push(Taken { step, at: ms(41) });
        s.sent(ms(50), 12);
        assert_eq!(s.rows, [Row { stages: [4000, 1000, 4000, 2000, 30_000, 9000], batch: 1000, frames: 2, cached: false }]);
        assert_eq!(s.rows[0].total(), 50_000);
        assert_eq!(dominant(&s.rows), ("notice", 60));
        assert!(s.buffers.is_empty());
    }

    #[test]
    fn a_texture_from_the_card_is_cached_and_a_new_request_replaces_the_old_one() {
        let t = Instant::now();
        let mut s = empty();
        s.asked(1, t, 0);
        s.buffer(1, 0x1000, 16);
        let old = s.owner(0x1000).unwrap();
        s.asked(1, t + Duration::from_millis(1), 1);
        assert_eq!(s.replaced, 1);
        // The old request's read lands late: not the new one's.
        s.landed(old, Landing { submitted: t, began: t, read_us: 0, decoded: t, landed: t });
        let step = s.forget(1).unwrap();
        s.taken.push(Taken { step, at: t + Duration::from_millis(31) });
        s.sent(t + Duration::from_millis(33), 2);
        assert_eq!(s.rows, [Row { stages: [0, 0, 0, 0, 30_000, 2000], batch: 0, frames: 1, cached: true }]);
    }

    #[test]
    fn a_long_stretch_keeps_a_bounded_sample_of_other_reads() {
        let mut s = empty();
        for n in 0..OTHERS_MOST as u64 + 3 {
            s.other([n, 0]);
        }
        assert_eq!((s.others.len(), s.others_seen), (OTHERS_MOST, OTHERS_MOST as u64 + 3));
        for n in 0..OTHERS_MOST as u64 * 9 {
            s.other([1 << 40, n]);
        }
        // About a tenth of the samples are from the first tenth of the reads.
        let early = s.others.iter().filter(|o| o[0] < 1 << 40).count();
        assert!((OTHERS_MOST / 20..OTHERS_MOST / 5).contains(&early), "{early}");
        assert_eq!(spread([3, 1, 2].into_iter()), [2, 3, 3]);
        assert_eq!(spread(std::iter::empty()), [0; 3]);
        let t = Instant::now();
        assert!(s.batch(t).is_none());
        assert!(s.batch(t + EVERY / 2).is_none());
        assert_eq!(s.batch(t + EVERY).unwrap().others.len(), OTHERS_MOST);
        assert_eq!(s.batch(t + EVERY * 2).unwrap().others_seen, 0);
    }
}
