//! What the title's single sounds went through, about every 30 seconds in the log.
//!
//! A sound that stops while others play on leaves no trace of its own: its data came late, its
//! decoder fell behind or refused a packet, or the title never started it. The decoders count
//! those here, and a thread of its own writes the line, so no audio thread waits for the log
//! (`OMEGA_SOUND_HEALTH=0`: no counting, no line).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(30);
/// An Opus stream still active whose next packet comes this much later has most likely run out.
/// A packet holds 120 ms at most, and the title decodes ahead.
const OPUS_GAP: Duration = Duration::from_millis(250);
/// A packet decoded this long after it was asked for came late for a mixer block.
const OPUS_LATE: Duration = Duration::from_millis(20);
/// How often the line's thread wakes to see how late a thread of normal priority runs.
const PROBE: Duration = Duration::from_millis(100);

/// How many, and the longest of them in microseconds.
pub(super) struct Longest {
    count: AtomicU32,
    us: AtomicU64,
}

impl Longest {
    const fn new() -> Self {
        Self { count: AtomicU32::new(0), us: AtomicU64::new(0) }
    }

    fn add(&self, took: Duration) {
        self.count.fetch_add(1, Relaxed);
        self.us.fetch_max(took.as_micros() as u64, Relaxed);
    }

    fn take(&self) -> (u32, f32) {
        (self.count.swap(0, Relaxed), self.us.swap(0, Relaxed) as f32 / 1000.0)
    }
}

static XMA_STARTED: AtomicU32 = AtomicU32::new(0);
static XMA_BAD_FRAMES: AtomicU32 = AtomicU32::new(0);
/// Contexts that ran out of data and got more later: the sound had a hole.
static XMA_DATA_LATE: Longest = Longest::new();
/// The title emptied a ring that still had data to decode: our decoder was behind.
static XMA_DECODER_LATE: AtomicU32 = AtomicU32::new(0);
static OPUS_STARTED: AtomicU32 = AtomicU32::new(0);
static OPUS_PACKETS: AtomicU32 = AtomicU32::new(0);
static OPUS_FAILED: AtomicU32 = AtomicU32::new(0);
static OPUS_REFUSED: AtomicU32 = AtomicU32::new(0);
static OPUS_LATE_PACKETS: Longest = Longest::new();
static OPUS_GAPS: Longest = Longest::new();

/// Whether to count. The first call starts the line's thread.
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        if cfg!(test) || std::env::var("OMEGA_SOUND_HEALTH").is_ok_and(|v| v.trim() == "0") {
            return false;
        }
        std::thread::Builder::new().name("omega sound health".into()).spawn(report).is_ok()
    })
}

fn add(counter: &AtomicU32) {
    if on() {
        counter.fetch_add(1, Relaxed);
    }
}

pub(super) fn xma_started() {
    add(&XMA_STARTED);
}

pub(super) fn xma_bad_frame() {
    add(&XMA_BAD_FRAMES);
}

pub(super) fn xma_decoder_late() {
    add(&XMA_DECODER_LATE);
}

pub(super) fn xma_data_late(gap: Duration) {
    if on() {
        XMA_DATA_LATE.add(gap);
    }
}

pub(crate) fn opus_started() {
    add(&OPUS_STARTED);
}

/// The stream had no room for a command.
pub(crate) fn opus_refused() {
    add(&OPUS_REFUSED);
}

/// A packet asked for at `asked` has been decoded, or was not `ok`. `before` is when the same
/// stream's last packet was asked for, if it has played since it was activated or reset.
pub(crate) fn opus_packet(before: Option<Instant>, asked: Instant, ok: bool) {
    if !on() {
        return;
    }
    OPUS_PACKETS.fetch_add(1, Relaxed);
    OPUS_FAILED.fetch_add(u32::from(!ok), Relaxed);
    let took = asked.elapsed();
    if took >= OPUS_LATE {
        OPUS_LATE_PACKETS.add(took);
    }
    if let Some(gap) = opus_gap(before, asked) {
        OPUS_GAPS.add(gap);
    }
}

fn opus_gap(before: Option<Instant>, asked: Instant) -> Option<Duration> {
    before.map(|at| asked.saturating_duration_since(at)).filter(|&gap| gap >= OPUS_GAP)
}

fn report() {
    let mut since = Instant::now();
    let mut late_wake = Duration::ZERO;
    loop {
        let at = Instant::now();
        std::thread::sleep(PROBE);
        late_wake = late_wake.max(at.elapsed().saturating_sub(PROBE));
        if since.elapsed() < EVERY {
            continue;
        }
        since = Instant::now();
        let take = |counter: &AtomicU32| counter.swap(0, Relaxed);
        let (xma_started, bad_frames, decoder_late) = (take(&XMA_STARTED), take(&XMA_BAD_FRAMES), take(&XMA_DECODER_LATE));
        let (data_late, data_late_ms) = XMA_DATA_LATE.take();
        let (opus_started, packets, failed, refused) =
            (take(&OPUS_STARTED), take(&OPUS_PACKETS), take(&OPUS_FAILED), take(&OPUS_REFUSED));
        let (late, late_ms) = OPUS_LATE_PACKETS.take();
        let (gaps, gap_ms) = OPUS_GAPS.take();
        let late_wake_ms = std::mem::take(&mut late_wake).as_secs_f32() * 1000.0;
        tracing::info!(
            xma = format_args!(
                "started={xma_started} data_late={data_late} longest_ms={data_late_ms:.0} decoder_late={decoder_late} bad_frames={bad_frames}"
            ),
            opus = format_args!(
                "started={opus_started} packets={packets} gaps={gaps} longest_ms={gap_ms:.0} decoded_late={late} longest_ms={late_ms:.0} failed={failed} refused={refused}"
            ),
            late_wake_ms = format_args!("{late_wake_ms:.0}"),
            "single sounds over 30 s (a pause of the game counts as a gap)"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_longest_is_kept_until_taken() {
        let longest = Longest::new();
        longest.add(Duration::from_millis(30));
        longest.add(Duration::from_millis(900));
        longest.add(Duration::from_millis(4));
        assert_eq!(longest.take(), (3, 900.0));
        assert_eq!(longest.take(), (0, 0.0));
    }

    #[test]
    fn only_a_long_wait_on_a_playing_stream_is_a_gap() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        assert_eq!(opus_gap(None, at(900)), None);
        assert_eq!(opus_gap(Some(start), at(120)), None);
        assert_eq!(opus_gap(Some(start), at(900)), Some(Duration::from_millis(900)));
        assert_eq!(opus_gap(Some(at(900)), start), None);
    }
}
