//! The performance panel, in the output's top left corner
//! ([`super::show_in_corner`]): the title's frame rate and frame time over
//! the last second (with the rate frame generation presents at, while it
//! runs, in brackets after the title's) and a graph of the last frames'
//! times, the same pair
//! for the slowest hundredth and thousandth of the last minute's frames and
//! for its longest frame, how busy the card is and what a frame copies, how
//! busy the processors are (this process and the whole PC), the
//! process's and the card's memory (VRAM use, streaming target and DXGI
//! budget), what of the card's memory each of the layer's
//! pools holds (`crate::hostmem`), and the host pipelines made and being
//! made. Toggled with F3 (`larp_hle`'s
//! gameinput), shown from the start with `LARP_PERF_OVERLAY=1`. The
//! settings menu, in the middle, shows beside it.
//!
//! Hidden, a present reads one atomic here. Shown, each of the title's
//! frames at the host's present notes its time ([`frame`]), and four times a
//! second a worker makes and draws the panel from the recorded times, the
//! frame line's figures ([`second`]), and the system's memory queries.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// The panel's size: off, compact (FPS, and the rate with frame generation),
/// simple (FPS, frame time, 1% low), or full.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Size {
    Off = 0,
    Compact = 1,
    Simple = 2,
    Full = 3,
}

impl Size {
    pub fn from_env(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "0" | "off" | "false" | "no" => Some(Self::Off),
            "compact" | "mini" | "small" => Some(Self::Compact),
            "simple" => Some(Self::Simple),
            "1" | "on" | "true" | "yes" | "full" | "2" => Some(Self::Full),
            _ => None,
        }
    }

    pub fn of(n: u32) -> Size {
        match n % 4 {
            1 => Size::Compact,
            2 => Size::Simple,
            3 => Size::Full,
            _ => Size::Off,
        }
    }
}

/// Presses of F3 so far (`Size::of(TOGGLES)` cycles Off -> Compact -> Simple
/// -> Full -> Off);
/// [`UNREAD`] until the environment was read.
static TOGGLES: AtomicU32 = AtomicU32::new(UNREAD);
const UNREAD: u32 = u32::MAX;

/// [`TOGGLES`], read from the environment the first time.
fn toggles() -> u32 {
    let t = TOGGLES.load(Ordering::Acquire);
    if t != UNREAD {
        return t;
    }
    let start = std::env::var("LARP_PERF_OVERLAY").ok()
        .and_then(|text| Size::from_env(&text)).unwrap_or(Size::Off);
    let _ = TOGGLES.compare_exchange(UNREAD, start as u32, Ordering::AcqRel, Ordering::Acquire);
    TOGGLES.load(Ordering::Acquire)
}

/// Whether the panel shows (compact, simple or full).
pub(super) fn panel_open() -> bool {
    Size::of(toggles()) != Size::Off
}

pub fn size() -> Size {
    Size::of(toggles())
}

/// Keep the sampler generation increasing even when selecting a smaller panel.
pub fn set_size(target: Size) {
    toggles();
    let mut held = sampler::lock();
    let current = TOGGLES.load(Ordering::Acquire);
    let step = (target as u32 + 4 - current % 4) % 4;
    if step == 0 {
        return;
    }
    let next = TOGGLES.fetch_add(step, Ordering::AcqRel).wrapping_add(step);
    match target {
        Size::Off => {
            *held = None;
            sampler::clear();
            super::hide_corner();
        }
        Size::Compact | Size::Simple | Size::Full => {
            // Preserve collected frame history when switching Simple -> Full
            // and force an immediate redraw on the next frame.
            if let Some(s) = held.as_mut() {
                s.switch_session(next);
            }
        }
    }
}

/// Swap chain presents so far, on either path (the title's frames, and
/// frame generation's own with them).
static PRESENTS: AtomicU64 = AtomicU64::new(0);

/// A swap chain present was made.
pub(crate) fn presented() {
    PRESENTS.fetch_add(1, Ordering::Relaxed);
}

/// Frames shown by a present beyond the one it was given: those Streamline's
/// frame generation adds to it.
pub(crate) fn presented_more(n: u64) {
    PRESENTS.fetch_add(n, Ordering::Relaxed);
}

/// The frame line's figures of its last second, as f32 bits (NaN before
/// the first): the card's busy time in milliseconds, and the megabytes of title
/// memory a frame copied.
static BUSY: AtomicU32 = AtomicU32::new(u32::MAX);
static COPIED: AtomicU32 = AtomicU32::new(u32::MAX);
// Reuse the per-second meter. Never drain the renderer's counters from F3.
static SUBMISSION: [AtomicU32; 5] = [const { AtomicU32::new(u32::MAX) }; 5];

/// The card's busy share of that second, percent.
static BUSY_PERCENT: AtomicU32 = AtomicU32::new(u32::MAX);

/// The frame line's figures of the second just counted (`host`'s meter), its
/// frames `frame_ms` long. Starts the advisor's worker the first time.
pub(crate) fn second(busy_percent: f64, frame_ms: f64, copied_mb: f64, submission: [f64; 5]) {
    let busy_ms = frame_ms * busy_percent / 100.0;
    BUSY_PERCENT.store((busy_percent as f32).to_bits(), Ordering::Relaxed);
    super::advisor::start();
    for (counter, value) in SUBMISSION.iter().zip(submission) {
        counter.store((value as f32).to_bits(), Ordering::Relaxed);
    }
    BUSY.store((busy_ms as f32).to_bits(), Ordering::Relaxed);
    COPIED.store((copied_mb as f32).to_bits(), Ordering::Relaxed);
}

/// The card's busy share of the last second, percent; `None` before the
/// first.
pub(super) fn gpu_busy() -> Option<f32> {
    Some(f32::from_bits(BUSY_PERCENT.load(Ordering::Relaxed))).filter(|b| !b.is_nan())
}

/// Thread IDs and kernel + user times from a Windows x64 SystemProcessInformation snapshot.
#[cfg(any(test, all(windows, target_arch = "x86_64")))]
fn process_threads(mut buf: &[u8], me: u32) -> Vec<(u32, u64)> {
    const HEADER: usize = 0x100;
    const THREAD: usize = 0x50;
    while buf.len() >= HEADER {
        let next = u32::from_le_bytes(buf[..4].try_into().unwrap()) as usize;
        let end = if next == 0 { buf.len() } else { next };
        if !(HEADER..=buf.len()).contains(&end) {
            break;
        }
        // UniqueProcessId is at +0x50. +0x68 is the process key (#315).
        let pid = u64::from_le_bytes(buf[0x50..0x58].try_into().unwrap());
        if pid == u64::from(me) {
            let count = u32::from_le_bytes(buf[4..8].try_into().unwrap()) as usize;
            let mut out = Vec::with_capacity(count.min((end - HEADER) / THREAD));
            for thread in buf[HEADER..end].chunks_exact(THREAD).take(count) {
                let tid = u64::from_le_bytes(thread[0x30..0x38].try_into().unwrap()) as u32;
                if tid != 0 {
                    let kernel = i64::from_le_bytes(thread[..8].try_into().unwrap()).max(0) as u64;
                    let user = i64::from_le_bytes(thread[8..16].try_into().unwrap()).max(0) as u64;
                    out.push((tid, kernel + user));
                }
            }
            return out;
        }
        buf = &buf[end..];
    }
    Vec::new()
}

#[cfg(test)]
#[test]
fn thread_sample_matches_the_process_id_and_stays_within_its_record() {
    let mut buf = [0u8; 0x350];
    buf[..4].copy_from_slice(&0x100u32.to_le_bytes());
    buf[0x68..0x70].copy_from_slice(&42u64.to_le_bytes()); // Decoy process key.
    let process = &mut buf[0x100..];
    process[..4].copy_from_slice(&0x150u32.to_le_bytes());
    process[4..8].copy_from_slice(&2u32.to_le_bytes()); // Only one complete thread fits.
    process[0x50..0x58].copy_from_slice(&42u64.to_le_bytes());
    process[0x100..0x108].copy_from_slice(&7i64.to_le_bytes());
    process[0x108..0x110].copy_from_slice(&11i64.to_le_bytes());
    process[0x130..0x138].copy_from_slice(&17u64.to_le_bytes());
    process[0x180..0x188].copy_from_slice(&99u64.to_le_bytes()); // In the next process.
    assert_eq!(process_threads(&buf, 42), [(17, 18)]);
    assert!(process_threads(&buf, 43).is_empty());
}

type CpuPercentages = (f32, f32, Option<f32>);

/// CPU use over the last second or more: this process's and the whole PC's,
/// in percent of all the PC's logical processors, and the busiest thread of
/// this process, in percent of one processor (near 100% that thread is what
/// holds the frame rate back). `None` until two readings a second apart.
/// The thread percentage needs at least one thread common to both readings.
fn cpu_percent() -> Option<CpuPercentages> {
    use std::sync::Mutex;
    use std::time::Instant;

    /// One reading: when, this process's kernel + user time, and the PC's
    /// idle and kernel + user time (all in 100 ns units).
    #[derive(Clone, Copy)]
    struct Reading {
        at: Instant,
        process: u64,
        idle: u64,
        total: u64,
    }
    /// The last reading, the figures of the last full second, and each
    /// thread's kernel + user time at the last reading.
    static LAST: Mutex<(Option<Reading>, Option<CpuPercentages>, Vec<(u32, u64)>)> = Mutex::new((None, None, Vec::new()));

    /// Each thread of this process: its id and kernel + user time (100 ns units).
    /// Uses `NtQuerySystemInformation(SystemProcessInformation)` directly instead
    /// of `CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD)` so it avoids mapping and
    /// unmapping a kernel section (`ZwUnmapViewOfSection`) and ~100 OpenThread
    /// syscalls every second while the F9 overlay is open.
    #[cfg(all(windows, target_arch = "x86_64"))]
    fn threads() -> Vec<(u32, u64)> {
        use std::ffi::c_void;
        use windows_sys::Win32::System::Threading::GetCurrentProcessId;

        #[link(name = "ntdll", kind = "raw-dylib")]
        unsafe extern "system" {
            fn NtQuerySystemInformation(
                class: u32,
                info: *mut c_void,
                len: u32,
                ret_len: *mut u32,
            ) -> i32;
        }

        const SYSTEM_PROCESS_INFORMATION: u32 = 5;
        const STATUS_INFO_LENGTH_MISMATCH: i32 = -1073741820; // 0xC0000004
        static BUF: Mutex<Vec<u8>> = Mutex::new(Vec::new());
        let mut buf = BUF.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if buf.len() < 256 * 1024 {
            buf.resize(256 * 1024, 0);
        }
        let mut ret_len = 0u32;
        for _ in 0..4 {
            // SAFETY: querying SystemProcessInformation into a reusable buffer.
            let st = unsafe {
                NtQuerySystemInformation(
                    SYSTEM_PROCESS_INFORMATION,
                    buf.as_mut_ptr().cast(),
                    buf.len() as u32,
                    &mut ret_len,
                )
            };
            if st >= 0 {
                // SAFETY: plain process ID query.
                let me = unsafe { GetCurrentProcessId() };
                return process_threads(&buf[..ret_len as usize], me);
            }
            if st == STATUS_INFO_LENGTH_MISMATCH {
                let next_len = (ret_len as usize).max(buf.len() * 2).min(32 * 1024 * 1024);
                buf.resize(next_len, 0);
            } else {
                break;
            }
        }
        Vec::new()
    }
    #[cfg(not(all(windows, target_arch = "x86_64")))]
    fn threads() -> Vec<(u32, u64)> {
        Vec::new()
    }

    #[cfg(windows)]
    fn read() -> Option<Reading> {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes, GetSystemTimes};
        let ticks = |f: FILETIME| (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime);
        let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
        let (mut idle, mut sys_kernel, mut sys_user) = (zero, zero, zero);
        // SAFETY: plain queries filling the FILETIMEs given.
        let ok = unsafe {
            GetProcessTimes(GetCurrentProcess(), &mut created, &mut exited, &mut kernel, &mut user) != 0
                && GetSystemTimes(&mut idle, &mut sys_kernel, &mut sys_user) != 0
        };
        // The PC's kernel time includes its idle time.
        ok.then(|| Reading {
            at: Instant::now(),
            process: ticks(kernel) + ticks(user),
            idle: ticks(idle),
            total: ticks(sys_kernel) + ticks(sys_user),
        })
    }
    #[cfg(not(windows))]
    fn read() -> Option<Reading> {
        None
    }

    let mut last = LAST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let now = read()?;
    match last.0 {
        Some(before) if now.at.duration_since(before.at).as_secs_f32() >= 1.0 => {
            let total = now.total.saturating_sub(before.total);
            let wall = now.at.duration_since(before.at).as_secs_f64() * 1e7;
            let threads = threads();
            if total > 0 {
                let busy = total.saturating_sub(now.idle.saturating_sub(before.idle));
                let process = now.process.saturating_sub(before.process);
                let pct = |part: u64| (part as f64 * 100.0 / total as f64).clamp(0.0, 100.0) as f32;
                let busiest = threads
                    .iter()
                    .filter_map(|&(id, t)| last.2.iter().find(|p| p.0 == id).map(|p| t.saturating_sub(p.1)))
                    .max();
                let one_core = busiest.map(|t| (t as f64 * 100.0 / wall).clamp(0.0, 100.0) as f32);
                last.1 = Some((pct(process), pct(busy), one_core));
            }
            last.0 = Some(now);
            last.2 = threads;
        }
        Some(_) => {}
        None => {
            last.0 = Some(now);
            last.2 = threads();
        }
    }
    last.1
}

pub(crate) use sampler::frame;
pub(super) use sampler::{drawn, off_present};

/// Frame times (ms) for the 1% low, 0.1% low, and longest frame. Uses
/// `select_nth_unstable_by` for the mean duration of the slowest fraction.
pub(super) fn frame_lows(times: impl ExactSizeIterator<Item = f32>) -> Option<[f32; 3]> {
    let count = times.len();
    if count < 100 {
        return None;
    }
    let mut samples: Vec<_> = times.collect();
    let one = count.div_ceil(100);
    let tenth = count.div_ceil(1000);
    let descending = |a: &f32, b: &f32| b.total_cmp(a);
    samples.select_nth_unstable_by(one - 1, descending);
    let tail = &mut samples[..one];
    tail.sort_unstable_by(descending);
    Some([
        tail.iter().sum::<f32>() / one as f32,
        tail[..tenth].iter().sum::<f32>() / tenth as f32,
        tail[0],
    ])
}

#[cfg(test)]
#[test]
fn frame_lows_match_the_sorted_tail_across_cutoffs_and_ties() {
    for n in [0usize, 99, 100, 101, 200, 999, 1000, 1001, 3600] {
        let mut times: Vec<_> = (0..n).map(|i| (i * 37 % 53 + 5) as f32).collect();
        let got = frame_lows(times.iter().copied());
        if n < 100 {
            assert_eq!(got, None);
            continue;
        }
        times.sort_by(|a, b| b.total_cmp(a));
        let mean = |k: usize| times[..k].iter().sum::<f32>() / k as f32;
        assert_eq!(got, Some([mean(n.div_ceil(100)), mean(n.div_ceil(1000)), times[0]]));
    }
}

/// The launcher's release number, which it passes on the Stable channel only.
pub(super) fn release_name() -> Option<String> {
    std::env::var("OMEGA_RELEASE_VERSION").ok().filter(|value| {
        !value.is_empty() && value.len() <= 14 && value.bytes().all(|c| c.is_ascii_digit() || c == b'.')
    })
}

mod sampler {
    use std::collections::VecDeque;
    use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
    use std::time::{Duration, Instant};

    use super::super::{Band, CornerOutput, Panel, Place as OverlayPlace, Prepared, Row, Span, Tone, mark_shown, prepare_corner};
    use crate::hostmem::{Place, Pool};
    use super::{AtomicU64, BUSY, COPIED, Ordering, PRESENTS, Size, TOGGLES, toggles};

    /// The panel's width in characters. The graph has a bar for each three
    /// pixels of it before scaling ([`GRAPH`] frames).
    const COLUMNS: u16 = 30;
    const GRAPH: usize = COLUMNS as usize * 4;
    /// How often the panel is made anew.
    const REFRESH: Duration = Duration::from_millis(250);
    /// The frames the rate and the time are of: the last second's.
    const RATE_OVER_MS: f32 = 1000.0;
    /// The frames the lows and the longest frame are of: the last minute's.
    const LOWS_OVER_MS: f32 = 60_000.0;
    /// The samples of the presents' count the presented rate is over (the
    /// last second's, at [`REFRESH`]).
    const PRESENT_SAMPLES: usize = 5;

    /// What the panel is made from, kept while it shows.
    pub(super) struct Sampler {
        /// The [`TOGGLES`] it was started at: shown again, it starts anew.
        toggles: u32,
        last: Instant,
        /// The last frames' times, milliseconds, oldest first.
        times: VecDeque<f32>,
        /// The times of the last [`LOWS_OVER_MS`] of frames, oldest first,
        /// and their sum.
        minute: VecDeque<f32>,
        minute_ms: f32,
        refreshed: Option<Instant>,
        /// The presents' count at the last refreshes, oldest first.
        presents: VecDeque<(Instant, u64)>,
    }

    impl Sampler {
        fn new(toggles: u32, now: Instant) -> Self {
            Self {
                toggles,
                last: now,
                times: VecDeque::with_capacity(GRAPH + 1),
                minute: VecDeque::new(),
                minute_ms: 0.0,
                refreshed: None,
                presents: VecDeque::with_capacity(PRESENT_SAMPLES + 1),
            }
        }

        pub(super) fn switch_session(&mut self, toggles: u32) {
            self.toggles = toggles;
            // Force refresh on the very next present without discarding samples.
            self.refreshed = Some(self.last.checked_sub(REFRESH).unwrap_or(self.last));
        }

        /// Copies into previously used buffers when the worker has returned them.
        fn copy_from(&mut self, from: &Self) {
            self.toggles = from.toggles;
            self.last = from.last;
            self.minute_ms = from.minute_ms;
            self.refreshed = from.refreshed;
            self.times.clone_from(&from.times);
            self.minute.clone_from(&from.minute);
            self.presents.clone_from(&from.presents);
        }
    }

    static SAMPLER: Mutex<Option<Sampler>> = Mutex::new(None);

    pub(super) fn lock() -> MutexGuard<'static, Option<Sampler>> {
        SAMPLER.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The latest work and last prepared upload for the current show of F3.
    /// Rasterization, memory queries, and D3D12 allocation all run outside
    /// this lock.
    #[derive(Default)]
    struct Work {
        session: u32,
        output: Option<CornerOutput>,
        pending: Option<Sampler>,
        spare: Option<Sampler>,
        drawn: Option<Prepared>,
        changed: bool,
    }

    static WORK: Mutex<Work> = Mutex::new(Work {
        session: 0,
        output: None,
        pending: None,
        spare: None,
        drawn: None,
        changed: false,
    });
    static WAKE: Condvar = Condvar::new();
    static WORKER: OnceLock<bool> = OnceLock::new();

    pub(in crate::overlay) fn off_present() -> bool {
        WORKER.get().copied().unwrap_or(false)
    }

    fn start_worker() -> bool {
        *WORKER.get_or_init(|| {
            match std::thread::Builder::new().name("larp-perf-overlay".into()).spawn(draw_panels) {
                Ok(_) => true,
                Err(error) => {
                    tracing::warn!(%error, "performance overlay: falling back to drawing on present");
                    false
                }
            }
        })
    }

    static PRESENT_SIZE: AtomicU64 = AtomicU64::new(0);

    pub(in crate::overlay) fn drawn(output: CornerOutput) -> Option<Prepared> {
        let (width, height) = output.size();
        PRESENT_SIZE.store(u64::from(width) << 32 | u64::from(height), Ordering::Relaxed);
        let mut work = WORK.lock().unwrap_or_else(|e| e.into_inner());
        if Size::of(work.session) == Size::Off {
            return None;
        }
        if work.output == Some(output) {
            return work.drawn.clone();
        }
        work.output = Some(output);
        let previous = work.drawn.take();
        work.changed = true;
        WAKE.notify_one();
        drop(work);
        drop(previous);
        None
    }

    pub(super) fn clear() {
        let previous = {
            let mut work = WORK.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut *work)
        };
        drop(previous);
    }

    fn stage(sampler: &Sampler) {
        let mut work = WORK.lock().unwrap_or_else(|e| e.into_inner());
        let new_session = work.session != sampler.toggles;
        work.session = sampler.toggles;
        let mut figures = work.pending.take().or_else(|| work.spare.take())
            .unwrap_or_else(|| Sampler::new(sampler.toggles, sampler.last));
        figures.copy_from(sampler);
        work.pending = Some(figures);
        work.changed = true;
        WAKE.notify_one();
        drop(work);
        if new_session {
            mark_shown(OverlayPlace::Corner);
        }
    }

    fn draw_panels() {
        let mut panel = None;
        loop {
            let (session, output, figures) = {
                let work = WORK.lock().unwrap_or_else(|e| e.into_inner());
                let mut work = WAKE.wait_while(work, |work| !work.changed).unwrap_or_else(|e| e.into_inner());
                work.changed = false;
                (work.session, work.output, work.pending.take())
            };
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if let Some(figures) = &figures {
                    panel = Some((session, figures.panel()));
                }
                let (made_for, panel) = panel.as_ref()?;
                if *made_for != session {
                    return None;
                }
                prepare_corner(panel, output?)
            }));
            let ready = result.unwrap_or_else(|_| {
                tracing::warn!("performance overlay: drawing panicked");
                None
            });
            let previous = {
                let mut work = WORK.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(figures) = figures
                    && work.spare.is_none()
                {
                    work.spare = Some(figures);
                }
                // A larger panel can fail to fit at the same output size.
                // Clear the previous upload even when preparation returns None.
                if work.session == session && work.output == output {
                    std::mem::replace(&mut work.drawn, ready)
                } else {
                    ready
                }
            };
            drop(previous);
        }
    }

    /// One of the title's frames reached the host's present (on either
    /// path).
    pub(crate) fn frame(now: Instant) {
        super::super::advisor::frame();
        if Size::of(toggles()) == Size::Off {
            return;
        }
        let mut held = lock();
        let t = TOGGLES.load(Ordering::Acquire);
        if Size::of(t) == Size::Off {
            return;
        }
        if held.as_ref().is_none_or(|s| s.toggles != t) {
            *held = Some(Sampler::new(t, now));
        }
        let s = held.as_mut().expect("made above");
        if s.refreshed.is_some() {
            let ms = now.duration_since(s.last).as_secs_f32() * 1000.0;
            s.times.push_back(ms);
            if s.times.len() > GRAPH {
                s.times.pop_front();
            }
            s.minute.push_back(ms);
            s.minute_ms += ms;
            while s.minute.len() > 1 && s.minute_ms - s.minute[0] >= LOWS_OVER_MS {
                s.minute_ms -= s.minute.pop_front().unwrap_or(0.0);
            }
        }
        s.last = now;
        if s.refreshed.is_some_and(|at| now.duration_since(at) < REFRESH) {
            return;
        }
        s.refreshed = Some(now);
        s.presents.push_back((now, PRESENTS.load(Ordering::Relaxed)));
        if s.presents.len() > PRESENT_SAMPLES {
            s.presents.pop_front();
        }
        if start_worker() {
            stage(s);
        } else {
            super::super::show_in_corner(s.panel());
        }
    }

    fn span(column: u16, text: impl Into<String>, tone: Tone) -> Span {
        Span {
            column,
            text: text.into(),
            tone,
        }
    }

    /// A span that ends at the panel's right edge.
    fn right(text: impl Into<String>, tone: Tone) -> Span {
        let text = text.into();
        span(COLUMNS.saturating_sub(text.chars().count() as u16), text, tone)
    }

    /// A row of a label at the left and its value at the right.
    fn line(label: &str, value: impl Into<String>, tone: Tone) -> Row {
        Row {
            band: Band::Plain,
            spans: vec![span(0, label, Tone::Dim), right(value, tone)],
        }
    }

    /// A frame time as the rate it makes and itself, in the columns every
    /// such row shares: "<rate> fps  <time> ms", the time with a decimal
    /// under 100 ms.
    fn rate_and_time(ms: f32) -> String {
        let time = if ms < 99.95 { format!("{ms:.1}") } else { format!("{ms:.0}") };
        format!("{:>3.0} fps {time:>6} ms", 1000.0 / ms.max(0.001))
    }

    fn gb(bytes: u64) -> f64 {
        bytes as f64 / f64::from(1u32 << 30)
    }

    fn vram_rows(used: u64, target: Option<u64>, budget: u64) -> [Row; 2] {
        let tone = if used > budget { Tone::Fixed } else { Tone::Value };
        let used = gb(used);
        let usage = match target.map(gb) {
            Some(target) => {
                // Keep both figures within four columns, even on cards over 99 GB.
                let precision = usize::from(used.max(target) < 99.95);
                format!("used {used:.precision$}  target {target:.precision$} GB")
            }
            None => format!("used {used:.1} GB"),
        };
        [line("VRAM", usage, tone), line("DXGI budget", format!("{:.1} GB", gb(budget)), Tone::Value)]
    }

    /// The measured pools in Vodka's allocator, labeled using Omega's
    /// colors and abbreviations where the groups match.
    fn pool_look(pool: Pool) -> (&'static str, [u8; 3]) {
        match pool {
            Pool::Streamed => ("TEX", [93, 235, 255]),
            Pool::Textures => ("TXO", [70, 160, 255]),
            Pool::Copies => ("CPY", [255, 140, 70]),
            Pool::FedHeap => ("HEP", [255, 230, 100]),
            Pool::Geometry => ("GEO", [170, 155, 255]),
            Pool::RayTracing => ("BVH", [90, 255, 186]),
            Pool::Bind => ("BND", [200, 190, 160]),
            Pool::FrameGen => ("FG", [235, 130, 180]),
            Pool::Sharpen => ("SHP", [200, 120, 255]),
            Pool::RayReconstruction => ("RR", [190, 140, 255]),
            Pool::Upload => ("UPL", [255, 184, 94]),
            Pool::ReadBack => ("RDB", [160, 240, 205]),
            Pool::Diagnostics => ("DIA", [190, 176, 200]),
            Pool::AliasPool => ("ALI", [255, 110, 170]),
        }
    }

    fn meter(pieces: Vec<(&str, u16, [u8; 3])>, mark: Option<u16>) -> Row {
        // Include each label only if the segment has enough space for it.
        let mut spans = Vec::new();
        let mut start = 0u32;
        let mut parts = Vec::with_capacity(pieces.len());
        let whole = u32::from(u16::MAX);
        let columns = u32::from(COLUMNS);
        for (label, length, color) in pieces {
            let end = (start + u32::from(length)).min(whole);
            let left = (start * columns).div_ceil(whole);
            let right = end * columns / whole;
            if right >= left + label.len() as u32 {
                let luminance = 3 * u16::from(color[0]) + 6 * u16::from(color[1]) + u16::from(color[2]);
                let ink = if luminance >= 1350 { [19, 14, 28] } else { [250, 248, 255] };
                spans.push(span(left as u16, label, Tone::Rgb(ink)));
            }
            parts.push((length, color));
            start = end;
        }
        Row { band: Band::Meter { parts, mark, thick: 18 }, spans }
    }

    /// The measured frame-average submit preparation and GPU wait. Copy
    /// preparation can overlap them and is reported in its own text row.
    fn submit_meter(prep: f32, wait: f32) -> Option<Row> {
        const TARGET_MS: f32 = 1000.0 / 30.0;
        if !prep.is_finite() || !wait.is_finite() { return None; }
        let (prep, wait) = (prep.max(0.0), wait.max(0.0));
        let scale = (prep + wait).max(TARGET_MS);
        let share = |ms: f32| (ms / scale * f32::from(u16::MAX)).round() as u16;
        let prep_share = share(prep);
        let wait_share = share(wait).min(u16::MAX - prep_share);
        Some(meter(vec![("PREP", prep_share, [93, 235, 255]), ("WAIT", wait_share, [255, 154, 94])],
            Some(share(TARGET_MS))))
    }

    fn vram_meter(budget: u64, used: u64) -> Row {
        let memory = crate::hostmem::now();
        let named = memory.total(Place::Card);
        let unnamed = used.saturating_sub(named);
        let scale = budget.max(used).max(named).max(1);
        let share = |bytes: u64| (u128::from(bytes) * u128::from(u16::MAX) / u128::from(scale)) as u16;
        let mut parts: Vec<_> = memory.largest(Place::Card).into_iter()
            .map(|(pool, bytes)| {
                let (label, color) = pool_look(pool);
                (label, share(bytes), color)
            }).collect();
        let free = memory.free[Place::Card as usize];
        if free > 0 { parts.push(("FREE", share(free), super::super::free_rgb())); }
        if unnamed > 0 { parts.push(("DRV", share(unnamed), super::super::unnamed_rgb())); }
        meter(parts, Some(share(budget)))
    }

    /// Each pool of the VRAM bar by name and size, under it.
    fn vram_legend(used: u64) -> Vec<Row> {
        let memory = crate::hostmem::now();
        let mut pools: Vec<_> = memory.largest(Place::Card).into_iter()
            .map(|(pool, bytes)| {
                let name = match pool {
                    Pool::Streamed => "Streamed",
                    Pool::Textures => "Textures",
                    Pool::Copies => "Copies",
                    Pool::FedHeap => "Heaps",
                    Pool::Geometry => "Geometry",
                    Pool::RayTracing => "Ray tracing",
                    Pool::Bind => "Bindings",
                    Pool::FrameGen => "Frame gen",
                    Pool::Sharpen => "Sharpening",
                    Pool::RayReconstruction => "Ray recon",
                    Pool::Upload => "Uploads",
                    Pool::ReadBack => "Readback",
                    Pool::Diagnostics => "Diagnostics",
                    Pool::AliasPool => "Alias pool",
                };
                (name, bytes, pool_look(pool).1)
            }).collect();
        let free = memory.free[Place::Card as usize];
        if free > 0 { pools.push(("Free", free, super::super::free_rgb())); }
        let unnamed = used.saturating_sub(memory.total(Place::Card));
        if unnamed > 0 { pools.push(("Driver", unnamed, super::super::unnamed_rgb())); }
        pools.into_iter()
            .map(|(name, bytes, color)| legend(name, format!("{:.1} GB", gb(bytes)), color))
            .collect()
    }

    /// A bar segment's name and value; the card marks it with its colour.
    fn legend(name: &str, value: String, color: [u8; 3]) -> Row {
        Row { band: Band::Plain, spans: vec![span(0, name, Tone::Rgb(color)), right(value, Tone::Value)] }
    }

    /// The last frames' times as a graph, a bar's full height 100 ms.
    fn frame_history(times: &VecDeque<f32>) -> Row {
        let from = times.len().saturating_sub(GRAPH * 2);
        let bars = times.range(from..)
            .map(|ms| ((ms.clamp(0.0, 100.0) * 2.55) as u8, Tone::Rgb([255, 79, 163])))
            .collect();
        Row { band: Band::History(bars), spans: vec![span(0, "Frame time", Tone::Text)] }
    }

    /// "Omega v2.1.0" on Stable; otherwise "Omega Nightly v431 (abc1234)", as far as each part is known.
    fn build_name() -> String {
        if let Some(release) = super::release_name() {
            return format!("Omega v{release}");
        }
        let id = option_env!("VODKA_BUILD_ID").and_then(|value| value.strip_prefix("omega-"));
        static VERSION: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
        let version = VERSION.get_or_init(|| {
            std::env::var("OMEGA_RUNNER_VERSION").ok().filter(|value| {
                !value.is_empty() && value.len() <= 9 && value.bytes().all(|c| c.is_ascii_digit())
            })
        });
        let mut build = version.as_ref().map_or_else(|| "Omega".to_owned(), |v| format!("Omega Nightly v{v}"));
        if let Some(id) = id {
            use std::fmt::Write;
            let _ = write!(build, " ({})", id.chars().take(7).collect::<String>());
        }
        build
    }

    fn upscale_mode(render: u32, output: u32) -> &'static str {
        let scale = render as f32 / output.max(1) as f32;
        if scale >= 0.95 { "DLAA" }
        else if scale >= 0.72 { "Ultra quality" }
        else if scale >= 0.65 { "Quality" }
        else if scale >= 0.57 { "Balanced" }
        else if scale >= 0.49 { "Performance" }
        else { "Ultra performance" }
    }

    fn graphics_mode(sizes: Option<[u32; 4]>) -> (&'static str, &'static str) {
        match (crate::dlss::upscaler(), sizes) {
            (crate::dlss::DLSS, Some([rw, _, ow, _])) => ("DLSS", upscale_mode(rw, ow)),
            (crate::dlss::DLSS, None) => ("Upscaler", "DLSS selected"),
            (crate::dlss::FSR, _) => ("Upscaler", "FSR"),
            (crate::dlss::XESS, _) => ("Upscaler", "XeSS"),
            _ => ("Upscaler", "Game"),
        }
    }

    #[derive(Default)]
    struct History {
        session: u32,
        at: Option<Instant>,
        bars: VecDeque<[Option<f32>; 4]>,
        specs_at: Option<Instant>,
        specs: Vec<String>,
    }

    impl History {
        fn append(&mut self, session: u32, at: Instant, samples: [Option<f32>; 4], rows: &mut Vec<Row>) {
            if self.session != session {
                self.session = session;
                self.bars.clear();
                self.at = None;
            }
            if self.at != Some(at) {
                self.at = Some(at);
                if self.bars.len() >= GRAPH { self.bars.pop_front(); }
                self.bars.push_back(samples);
            }
            for (index, (label, color)) in [
                ("FPS/60", [93, 235, 255]), ("CPU", [255, 79, 163]),
                ("RAM/PC", [255, 184, 94]), ("VRAM", [90, 255, 186]),
            ].into_iter().enumerate() {
                if self.bars.iter().all(|sample| sample[index].is_none()) { continue; }
                let bars = self.bars.iter().map(|sample| {
                    ((sample[index].unwrap_or(0.0).clamp(0.0, 1.0) * 255.0) as u8, Tone::Rgb(color))
                }).collect();
                rows.push(Row { band: Band::History(bars), spans: vec![span(0, label, Tone::Text)] });
            }
        }

        fn specs(&mut self, at: Instant, rows: &mut Vec<Row>) {
            if self.specs_at.is_none_or(|last| at.saturating_duration_since(last) >= Duration::from_secs(1))
                && let Some(host) = crate::host::host()
            {
                self.specs_at = Some(at);
                self.specs = crate::host::specs::lines(host, COLUMNS as usize);
            }
            rows.extend(self.specs.iter().map(|text| Row {
                band: Band::Plain, spans: vec![span(0, text, Tone::Dim)],
            }));
        }
    }

    thread_local! {
        static HISTORY: std::cell::RefCell<History> = std::cell::RefCell::new(History::default());
    }

    #[test]
    fn meter_labels_do_not_cross_segment_edges() {
        let row = meter(vec![
            ("TEX", u16::MAX / 2, [93, 235, 255]),
            ("TINY", 100, [93, 235, 255]),
            ("CPY", u16::MAX / 2 - 100, [93, 235, 255]),
        ], None);
        assert_eq!(row.spans.iter().map(|span| span.text.as_str()).collect::<Vec<_>>(), ["TEX", "CPY"]);
        assert!(row.spans[1].column >= COLUMNS / 2);
    }

    #[test]
    fn dlss_mode_uses_dispatched_sizes() {
        assert_eq!(upscale_mode(1920, 1920), "DLAA");
        assert_eq!(upscale_mode(1478, 1920), "Ultra quality");
        assert_eq!(upscale_mode(1280, 1920), "Quality");
        assert_eq!(upscale_mode(1114, 1920), "Balanced");
        assert_eq!(upscale_mode(960, 1920), "Performance");
    }

    #[test]
    fn submit_meter_scales_to_the_target_and_grows_when_over_budget() {
        assert!(submit_meter(f32::NAN, 1.0).is_none());
        let Row { band: Band::Meter { parts, mark, .. }, .. } = submit_meter(20.0, 30.0).unwrap()
            else { panic!("expected a meter") };
        assert_eq!(u32::from(parts[0].0) + u32::from(parts[1].0), u32::from(u16::MAX));
        assert!(mark.unwrap() < u16::MAX);
        let Row { band: Band::Meter { mark, .. }, .. } = submit_meter(10.0, 5.0).unwrap()
            else { panic!("expected a meter") };
        assert_eq!(mark, Some(u16::MAX));
    }

    fn shown_groups() -> &'static [bool; 8] {
        static GROUPS: std::sync::OnceLock<[bool; 8]> = std::sync::OnceLock::new();
        GROUPS.get_or_init(|| [
            "FPS", "GAME", "PICTURE", "GPU", "MEMORY", "CPU", "SPECS", "GRAPHS",
        ].map(|group| std::env::var_os(format!("OMEGA_PANEL_{group}")).is_none_or(|value| value != "0")))
    }

    /// Ends a group: drops it if not shown, else heads it with its title.
    fn finish_group(rows: &mut Vec<Row>, start: &mut usize, shown: bool, title: &str) {
        if !shown { rows.truncate(*start); }
        if rows.len() > *start && !title.is_empty() {
            rows.insert(*start, Row { band: Band::Rule, spans: vec![span(0, title, Tone::Dim)] });
        }
        *start = rows.len();
    }

    impl Sampler {
        fn panel(&self) -> Panel {
            // The title's frames: the last second's rate, large, and its
            // frame time; after the rate, in brackets, what the swap chain
            // was given while frame generation runs.
            let each = crate::dlssfg::generated_each();
            let xess = crate::xefg::status().map(|(_, shown_each)| shown_each);
            let shown = match (self.presents.front(), self.presents.back()) {
                (Some(&(t0, c0)), Some(&(t1, c1))) if (each > 0 || xess.is_some()) && t1 > t0 => {
                    let rate = (c1 - c0) as f64 / t1.duration_since(t0).as_secs_f64();
                    Some(match xess {
                        Some(shown_each) => rate * f64::from(shown_each),
                        None => rate,
                    })
                }
                _ => None,
            };
            let (mut n, mut sum) = (0u32, 0.0f32);
            // At high frame rates the graph covers less than one second.
            for &ms in self.minute.iter().rev() {
                if sum >= RATE_OVER_MS {
                    break;
                }
                (n, sum) = (n + 1, sum + ms);
            }
            let longest = self.times.iter().copied().fold(0.0f32, f32::max);
            let mut head = Vec::new();
            if n > 0 {
                let rate = format!("{:.1}", n as f32 * 1000.0 / sum);
                let mut after = rate.chars().count() as u16 * 2 + 1;
                head.push(span(0, rate, Tone::Heading));
                if let Some(shown) = shown {
                    let shown = format!("FG {shown:.0}");
                    let width = shown.chars().count() as u16;
                    head.push(span(after, shown, Tone::Rgb(super::super::ok_rgb())));
                    after += width + 1;
                }
                if after + 4 <= COLUMNS - 10 {
                    head.push(span(after, "fps", Tone::Dim));
                }
                head.push(right(format!("{:.1} ms", sum / n as f32), Tone::Value));
            } else {
                head.push(span(0, "-", Tone::Dim));
                head.push(span(3, "fps", Tone::Dim));
            }
            // The compact card is the headline alone.
            if Size::of(self.toggles) == Size::Compact {
                return Panel { columns: COLUMNS, rows: vec![Row { band: Band::Head, spans: head }] };
            }
            if Size::of(self.toggles) == Size::Simple {
                let mut rows = vec![Row { band: Band::Head, spans: head }, frame_history(&self.minute)];
                if let Some([rw, rh, ow, oh]) = crate::dlss::dispatch_sizes() {
                    rows.push(line("Scene", format!("{rw}x{rh}"), Tone::Text));
                    rows.push(line("Output", format!("{ow}x{oh}"), Tone::Text));
                }
                if let Some([one, _, _]) = super::frame_lows(self.minute.iter().copied()) {
                    rows.push(line("1% low", rate_and_time(one), Tone::Value));
                }
                rows.push(line("Build", build_name(), Tone::Dim));
                return Panel { columns: COLUMNS, rows };
            }
            let groups = shown_groups();
            let mut group_start = 0;
            let frame_ms = if n > 0 { sum / n as f32 } else { 0.0 };
            let mut rows = vec![Row { band: Band::Head, spans: head }, frame_history(&self.minute)];
            if let Some([one, tenth, _]) = super::frame_lows(self.minute.iter().copied()) {
                rows.push(line("1% low", rate_and_time(one), Tone::Value));
                rows.push(line("0.1% low", rate_and_time(tenth), Tone::Dim));
            }
            rows.push(line("Longest", format!("{longest:.0} ms"), Tone::Dim));
            finish_group(&mut rows, &mut group_start, groups[0], "");
            rows.push(line("Console", crate::console::current().name(), Tone::Text));
            rows.push(line("Build", build_name(), Tone::Dim));
            finish_group(&mut rows, &mut group_start, groups[1], "Game");

            let sizes = crate::dlss::dispatch_sizes();
            if let Some([rw, rh, _, _]) = sizes {
                rows.push(line("Scene", format!("{rw}x{rh}"), Tone::Text));
            }
            let output = sizes.map(|[_, _, w, h]| (w, h)).or_else(|| {
                let size = PRESENT_SIZE.load(Ordering::Relaxed);
                (size != 0).then_some(((size >> 32) as u32, size as u32))
            });
            if let Some((ow, oh)) = output {
                let hdr = if crate::hdr::hdr_active() { " HDR" } else { "" };
                rows.push(line("Output", format!("{ow}x{oh}{hdr}"), Tone::Text));
            }
            let (label, mode) = graphics_mode(sizes);
            rows.push(line(label, mode, Tone::Value));

            let multiplier = xess.or_else(|| (each > 0).then_some(each + 1));
            let framegen = match (multiplier, shown) {
                (Some(count), Some(rate)) => format!("{count}x  {rate:.1} FPS"),
                (Some(count), None) => format!("{count}x"),
                _ => "Off".to_owned(),
            };
            rows.push(line("Frame gen", framegen, if multiplier.is_some() { Tone::Now } else { Tone::Dim }));

            use crate::reflex::Mode;
            let (reflex, tone) = match crate::reflex::applied_mode() {
                Some(Mode::Off) => ("Off", Tone::Dim),
                Some(Mode::On) => ("On", Tone::Now),
                Some(Mode::Boost) => ("On + boost", Tone::Now),
                None => ("-", Tone::Dim),
            };
            let reflex = if matches!(tone, Tone::Now) {
                crate::streamline::reflex_latency_us().map_or_else(
                    || reflex.to_owned(),
                    |us| format!("{reflex} {:.1} ms", us as f64 / 1000.0),
                )
            } else {
                reflex.to_owned()
            };
            rows.push(line("Reflex", reflex, tone));

            let (rt, tone) = if crate::rt::off() { ("Off", Tone::Dim) }
                else if crate::rt::hardware_ready() { ("Hardware (DXR)", Tone::Rgb([255, 79, 163])) }
                else { ("Requested", Tone::Dim) };
            rows.push(line("Ray tracing", rt, tone));
            finish_group(&mut rows, &mut group_start, groups[2], "Picture");

            let [busy, copied] = [&BUSY, &COPIED].map(|v| f32::from_bits(v.load(Ordering::Relaxed)));
            let [draws, dropped, prep, wait, copies] =
                super::SUBMISSION.each_ref().map(|v| f32::from_bits(v.load(Ordering::Relaxed)));
            if busy.is_finite() {
                rows.push(line("GPU busy", format!("{busy:.1} ms"), Tone::Value));
            }
            if draws.is_finite() {
                rows.push(line("Waits for GPU", format!("{wait:.1} ms"), Tone::Text));
                rows.push(line("Draws", format!("{draws:.0}"), Tone::Text));
                let lost = if dropped > 0.0 && dropped < 0.1 {
                    "<0.1".to_owned()
                } else if dropped < 1.0 {
                    format!("{dropped:.1}")
                } else {
                    format!("{dropped:.0}")
                };
                rows.push(line("Dropped/frame", lost, if dropped > 0.0 { Tone::Fixed } else { Tone::Now }));
                if copied.is_finite() {
                    rows.push(line("Copy prep", format!("{copies:.1} ms  {copied:.0} MB"), Tone::Dim));
                }
            }
            if groups[7] && let Some(submit) = submit_meter(prep, wait) {
                rows.push(submit);
                rows.push(legend("Prep", format!("{prep:.1} ms"), [93, 235, 255]));
                rows.push(legend("GPU wait", format!("{wait:.1} ms"), [255, 154, 94]));
            }
            finish_group(&mut rows, &mut group_start, groups[3], "GPU");

            let game_ram = crate::host::private_resident();
            rows.push(line("Game RAM", format!("{:.1} GB", gb(game_ram)), Tone::Value));
            let mut memory = None;
            if let Some([local, shared]) = crate::host::host().and_then(|h| h.video_memory_groups()) {
                let [budget, used, ..] = local;
                let target = crate::cardmem::figures().map(|f| f.target());
                rows.extend(vram_rows(used, target, budget));
                rows.push(line("Shared", format!("{:.1} GB", gb(shared[1])), Tone::Dim));
                memory = Some((used, budget));
            }
            if groups[7] && let Some((used, budget)) = memory {
                rows.push(vram_meter(budget, used));
                rows.extend(vram_legend(used));
            }
            finish_group(&mut rows, &mut group_start, groups[4], "Memory");

            let cpu = super::cpu_percent();
            if let Some((own, pc, busiest)) = cpu {
                let tone = if pc >= 90.0 { Tone::Fixed } else { Tone::Value };
                rows.push(line("CPU game", format!("{own:.0}%"), Tone::Text));
                rows.push(line("CPU PC", format!("{pc:.0}%"), tone));
                if let Some(busiest) = busiest {
                    let tone = if busiest >= 90.0 { Tone::Fixed } else { Tone::Dim };
                    rows.push(line("Busiest thread", format!("{busiest:.0}%"), tone));
                }
            }
            let memory_pc = crate::host::pc_memory();
            if let Some((free, total, commit)) = memory_pc {
                let tone = if free < (3 << 30) { Tone::Fixed } else { Tone::Text };
                rows.push(line("Free RAM", format!("{:.1}/{:.0} GB", gb(free), gb(total)), tone));
                rows.push(line("RAM + page file left", format!("{:.1} GB", gb(commit)), Tone::Dim));
            }
            let [made, loaded, making, waiting] = crate::pipeline::host_counts();
            let (shaders, tone) = if waiting > 0 {
                (format!("{making} + {} queued", waiting.saturating_sub(making)), Tone::Fixed)
            } else { ("Ready".to_owned(), Tone::Dim) };
            rows.push(line("Shaders", shaders, tone));
            rows.push(line("Pipelines", format!("{}", made + loaded), Tone::Dim));

            // Reflex 2 Frame Warp metrics (only shown in the expanded panel when enabled).
            if let Some(fw) = crate::framewarp::overlay_stats() {
                for (label, value, tone) in framewarp_rows(fw) {
                    rows.push(line(label, value, tone));
                }
            }
            finish_group(&mut rows, &mut group_start, groups[5], "CPU");
            let ratio = |used, total| (total > 0).then_some(used as f32 / total as f32);
            HISTORY.with_borrow_mut(|history| {
                if groups[6] { history.specs(self.last, &mut rows); }
                finish_group(&mut rows, &mut group_start, groups[6], "Specs");
                if !groups[7] { return; }
                let samples = [
                    (frame_ms > 0.0).then_some(1000.0 / frame_ms / 60.0),
                    cpu.map(|(game, _, _)| game / 100.0),
                    memory_pc.and_then(|(_, total, _)| ratio(game_ram, total)),
                    memory.and_then(|(used, total)| ratio(used, total)),
                ];
                history.append(self.toggles, self.last, samples, &mut rows);
            });
            finish_group(&mut rows, &mut group_start, groups[7], "Graphs");
            if rows.is_empty() {
                rows.push(Row { band: Band::Plain, spans: vec![span(0, "No stats selected", Tone::Dim)] });
            }
            Panel { columns: COLUMNS, rows }
        }
    }

    /// Formats 1–2 compact Reflex 2 Frame Warp rows guaranteed to fit in [`COLUMNS`] (30).
    fn framewarp_rows(fw: crate::framewarp::OverlayStats) -> Vec<(&'static str, String, Tone)> {
        use crate::framewarp::WarpState;
        let mut out = Vec::with_capacity(3);
        let (text, tone) = match fw.state {
            WarpState::Ready => ("Reflex 2 ready", Tone::Dim),
            WarpState::MissingDll => ("no latewarp DLL", Tone::Fixed),
            WarpState::NgxFailed => ("NVIDIA failed", Tone::Fixed),
            WarpState::BlockedByFg if !fw.with_fg => ("off with FG", Tone::Dim),
            WarpState::BlockedByFg => ("other FG on", Tone::Fixed),
            WarpState::FieldRefused => ("warp rejected", Tone::Fixed),
            WarpState::Stretched => ("off: stretched", Tone::Dim),
            WarpState::NoUiPlane => ("off: no UI plane", Tone::Dim),
            WarpState::CalibratingMouse => ("calibrating", Tone::Dim),
            WarpState::Active => ("Reflex 2", Tone::Rgb(super::super::ok_rgb())),
        };
        out.push(("frame warp", text.into(), tone));
        if fw.state != WarpState::Active {
            return out;
        }
        out.push(("input age", format!("{:.1} ms", fw.age_ms), Tone::Value));
        let gpu_ms = fw.gpu_us as f64 / 1000.0;
        out.push(("warp gpu", format!("{gpu_ms:.2} ms  {:.1} deg", fw.warp_deg), Tone::Value));
        out
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::framewarp::OverlayStats;

        #[test]
        fn set_size_advances_toggles_monotonically_and_clears_when_off() {
            const CHILD: &str = "LARP_TEST_PERF_SET_SIZE";
            if std::env::var_os(CHILD).is_none() {
                let output = std::process::Command::new(std::env::current_exe().unwrap())
                    .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
                    .env(CHILD, "1")
                    .env_remove("LARP_PERF_OVERLAY")
                    .output()
                    .unwrap();
                let stdout = String::from_utf8_lossy(&output.stdout);
                assert!(
                    output.status.success() && stdout.contains("1 passed;"),
                    "{stdout}{}",
                    String::from_utf8_lossy(&output.stderr)
                );
                return;
            }

            assert_eq!(super::super::size(), Size::Off);
            let t0 = toggles();
            super::super::set_size(Size::Off);
            assert_eq!(TOGGLES.load(Ordering::Acquire), t0);

            super::super::set_size(Size::Full);
            assert_eq!(super::super::size(), Size::Full);
            let t1 = TOGGLES.load(Ordering::Acquire);
            assert!(t1 > t0);

            {
                let mut held = lock();
                *held = Some(Sampler::new(t1, Instant::now()));
            }
            super::super::set_size(Size::Simple);
            assert_eq!(super::super::size(), Size::Simple);
            let t2 = TOGGLES.load(Ordering::Acquire);
            assert!(t2 > t1);
            assert_eq!(lock().as_ref().unwrap().toggles, t2);

            super::super::set_size(Size::Simple);
            assert_eq!(TOGGLES.load(Ordering::Acquire), t2);

            super::super::set_size(Size::Full);
            assert_eq!(super::super::size(), Size::Full);
            let t3 = TOGGLES.load(Ordering::Acquire);
            assert!(t3 > t2);
            assert_eq!(lock().as_ref().unwrap().toggles, t3);

            super::super::set_size(Size::Off);
            assert_eq!(super::super::size(), Size::Off);
            let t4 = TOGGLES.load(Ordering::Acquire);
            assert!(t4 > t3);
            assert!(lock().is_none());
        }

        #[test]
        fn vram_rows_distinguish_target_from_dxgi_budget() {
            let rows = vram_rows(10 << 30, Some(8 << 30), 9 << 30);
            assert_eq!(rows[0], line("VRAM", "used 10.0  target 8.0 GB", Tone::Fixed));
            assert_eq!(rows[1], line("DXGI budget", "9.0 GB", Tone::Value));
            let rows = vram_rows(9 << 30, Some(8 << 30), 9 << 30);
            assert_eq!(rows[0].spans[1].tone, Tone::Value);
            let rows = vram_rows(8 << 30, None, 9 << 30);
            assert_eq!(rows[0], line("VRAM", "used 8.0 GB", Tone::Value));
        }

        #[test]
        fn vram_rows_fit_columns() {
            for capacity in [96u64, 128, 192] {
                for row in vram_rows(capacity << 30, Some((capacity - 6) << 30), (capacity - 1) << 30) {
                    let value = &row.spans[1];
                    assert!(row.spans[0].text.len() < value.column as usize);
                    assert_eq!(value.column as usize + value.text.len(), COLUMNS as usize);
                }
            }
        }

        #[test]
        fn headline_uses_a_second_even_when_the_graph_holds_less() {
            let mut s = Sampler::new(Size::Simple as u32, Instant::now());
            // A 100 ms outlier immediately before the window must stay out.
            s.minute.push_back(100.0);
            s.minute.extend([10.0; 40]);
            s.minute.extend([5.0; 120]);
            s.times.extend([5.0; GRAPH]);
            let panel = s.panel();
            let head = &panel.rows[0].spans;
            // Omega shows the headline rate with one decimal.
            assert_eq!(head[0].text, "160.0");
            assert_eq!(head.last().unwrap().text, "6.2 ms");

            // At startup only the available intervals contribute.
            s.minute = VecDeque::from([20.0, 30.0]);
            s.times.clone_from(&s.minute);
            let panel = s.panel();
            assert_eq!(panel.rows[0].spans[0].text, "40.0");
        }

        #[test]
        fn framewarp_overlay_rows_fit_columns() {
            use crate::framewarp::WarpState as W;
            let states = [
                W::Ready, W::MissingDll, W::NgxFailed, W::BlockedByFg, W::FieldRefused, W::Stretched,
                W::NoUiPlane, W::CalibratingMouse, W::Active,
            ];
            let cases = states.into_iter().flat_map(|state| {
                [false, true].map(|with_fg| OverlayStats { state, with_fg, gpu_us: 120, age_ms: 21.6, warp_deg: 1.4 })
            });
            for stats in cases {
                for (label, value, _) in framewarp_rows(stats) {
                    assert!(
                        label.len() + 1 + value.len() <= COLUMNS as usize,
                        "row too wide: '{label}' + '{value}' > {COLUMNS}"
                    );
                }
            }
        }
    }
}
