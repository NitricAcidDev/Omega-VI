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

pub use sampler::set_stats_in_bar;
pub(crate) use sampler::{frame, paint_bar, set_bar};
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
    use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
    use std::time::{Duration, Instant};

    use super::super::{Band, CornerOutput, Panel, Place as OverlayPlace, Prepared, Row, Span, Tone, mark_shown, prepare_corner};
    use super::super::side_bar::{self, Bitmap};
    use crate::hostmem::{Place, Pool};
    use larp_overlay::perf::{Cpu, FrameGeneration, FrameWarp, Full, Lows, PerfView, Pipelines};
    use super::{AtomicU64, COPIED, Ordering, PRESENTS, Size, TOGGLES, toggles};

    /// The panel's width in characters. The graph has a bar for each three
    /// pixels of it before scaling ([`GRAPH`] frames).
    const COLUMNS: u16 = 30;
    const GRAPH: usize = COLUMNS as usize * 4;
    /// The frames the full card's graph is of.
    const CARD_FRAMES: usize = 480;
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
        bar: Option<(u32, u32)>,
        bar_disabled: bool,
        bitmap: Option<Arc<Bitmap>>,
        changed: bool,
    }

    impl Work {
        fn target_bar(&self) -> Option<(u32, u32)> {
            if self.bar_disabled { None } else { self.bar }
        }
    }

    static WORK: Mutex<Work> = Mutex::new(Work {
        session: 0,
        output: None,
        pending: None,
        spare: None,
        drawn: None,
        bar: None,
        bar_disabled: false,
        bitmap: None,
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
            // Hiding stats doesn't change the window fit or the F1 preference.
            let empty = Work {
                bar: work.bar,
                bar_disabled: work.bar_disabled,
                ..Work::default()
            };
            std::mem::replace(&mut *work, empty)
        };
        if let Some(old) = previous.bitmap {
            side_bar::invalidate(Some(&old), None);
        }
    }

    pub fn set_stats_in_bar(enabled: bool) {
        refit(|work| work.bar_disabled = !enabled);
    }

    pub(crate) fn set_bar(area: Option<(u32, u32)>) {
        refit(|work| work.bar = area);
    }

    fn refit(change: impl FnOnce(&mut Work)) {
        let old = {
            let mut work = WORK.lock().unwrap_or_else(|e| e.into_inner());
            let before = work.target_bar();
            change(&mut work);
            if before == work.target_bar() {
                return;
            }
            if work.output.is_some() {
                work.changed = true;
                WAKE.notify_one();
            }
            work.bitmap.take()
        };
        if let Some(old) = old {
            side_bar::invalidate(Some(&old), None);
        }
    }

    pub(crate) fn paint_bar(hwnd: windows::Win32::Foundation::HWND) {
        let current = || WORK.lock().unwrap_or_else(|e| e.into_inner()).bitmap.clone();
        if !side_bar::paint(hwnd, current) {
            // Use the usual upload until the next successful window fit.
            set_bar(None);
        }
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
            let (session, output, bar, figures) = {
                let work = WORK.lock().unwrap_or_else(|e| e.into_inner());
                let mut work = WAKE.wait_while(work, |work| !work.changed).unwrap_or_else(|e| e.into_inner());
                work.changed = false;
                (work.session, work.output, work.target_bar(), work.pending.take())
            };
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if let Some(figures) = &figures {
                    panel = Some((session, figures.panel()));
                }
                let (made_for, panel) = panel.as_ref()?;
                if *made_for != session {
                    return None;
                }
                let output = output?;
                if let Some(bitmap) = bar.and_then(|area| side_bar::draw(panel, area)) {
                    return Some((None, Some(Arc::new(bitmap))));
                }
                Some((prepare_corner(panel, output), None))
            }));
            let (ready, bitmap) = result
                .unwrap_or_else(|_| {
                    tracing::warn!("performance overlay: drawing panicked");
                    None
                })
                .unwrap_or_default();
            let (_previous, old) = {
                let mut work = WORK.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(figures) = figures
                    && work.spare.is_none()
                {
                    work.spare = Some(figures);
                }
                // A larger panel can fail to fit at the same output size.
                // Clear the previous upload even when preparation returns None.
                if work.session != session || work.output != output || work.target_bar() != bar {
                    continue;
                }
                // Normal and generated frames both read drawn. Publish exactly one
                // destination and leave all window calls outside the present lock.
                (
                    std::mem::replace(&mut work.drawn, ready),
                    std::mem::replace(&mut work.bitmap, bitmap.clone()),
                )
            };
            if (old.is_some() || bitmap.is_some())
                && !side_bar::invalidate(old.as_deref(), bitmap.as_deref())
            {
                set_bar(None);
            }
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

    /// The panel's groups the launcher can leave out.
    struct Groups {
        fps: bool,
        picture: bool,
        gpu: bool,
        memory: bool,
        cpu: bool,
    }

    fn shown_groups() -> &'static Groups {
        static GROUPS: std::sync::OnceLock<Groups> = std::sync::OnceLock::new();
        GROUPS.get_or_init(|| {
            let [fps, picture, gpu, memory, cpu] = ["FPS", "PICTURE", "GPU", "MEMORY", "CPU"]
                .map(|group| std::env::var_os(format!("OMEGA_PANEL_{group}")).is_none_or(|value| value != "0"));
            Groups { fps, picture, gpu, memory, cpu }
        })
    }

    /// The legend under the VRAM bar, largest first. What the driver holds
    /// and no pool accounts for is "Other".
    fn vram_pools(used: u64) -> Vec<larp_overlay::Pool> {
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
                (name, bytes)
            }).collect();
        let free = memory.free[Place::Card as usize];
        if free > 0 { pools.push(("Free", free)); }
        let unnamed = used.saturating_sub(memory.total(Place::Card));
        if unnamed > 0 { pools.push(("Other", unnamed)); }
        pools.sort_by_key(|&(_, bytes)| std::cmp::Reverse(bytes));
        pools.into_iter()
            .map(|(name, bytes)| larp_overlay::Pool { name: name.into(), bytes })
            .collect()
    }

    fn frame_warp() -> Option<FrameWarp> {
        use crate::framewarp::WarpState;
        let fw = crate::framewarp::overlay_stats()?;
        let note = |text: &str, problem| Some(FrameWarp::Note { text: text.into(), problem });
        match fw.state {
            WarpState::Ready => note("Ready", false),
            WarpState::MissingDll => note("No latewarp DLL", true),
            WarpState::NgxFailed => note("NVIDIA failed", true),
            WarpState::BlockedByFg if !fw.with_fg => note("Off with frame generation", false),
            WarpState::BlockedByFg => note("Other frame generation on", true),
            WarpState::FieldRefused => note("Warp rejected", true),
            WarpState::Stretched => note("Off: picture stretched", false),
            WarpState::NoUiPlane => note("Off: no UI plane", false),
            WarpState::CalibratingMouse => note("Calibrating", false),
            WarpState::Active => Some(FrameWarp::Active {
                input_age_ms: fw.age_ms as f32,
                gpu_ms: fw.gpu_us as f32 / 1000.0,
                degrees: fw.warp_deg as f32,
            }),
        }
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
            let view = self.view(n, sum, shown, each, xess);
            Panel { columns: COLUMNS, rows: vec![Row { band: Band::Card(Box::new(view)), spans: Vec::new() }] }
        }

        /// The full card's figures, from the last second's `n` frames of
        /// `sum` milliseconds.
        fn view(&self, n: u32, sum: f32, shown: Option<f64>, each: u32, xess: Option<u32>) -> PerfView {
            let groups = shown_groups();
            let version = build_name();
            let version = version.trim_start_matches("Omega").trim().to_owned();
            let mut view = PerfView {
                version,
                brand: Some("OMEGA"),
                fps: (n > 0).then(|| n as f32 * 1000.0 / sum),
                ..PerfView::default()
            };
            if groups.fps {
                view.frame_ms = (n > 0).then(|| sum / n as f32);
                let from = self.minute.len().saturating_sub(CARD_FRAMES);
                view.frames_ms = self.minute.range(from..).copied().collect();
                view.lows = super::frame_lows(self.minute.iter().copied()).map(|[one, tenth, longest]| Lows {
                    one_percent_ms: one,
                    tenth_percent_ms: tenth,
                    longest_ms: longest,
                });
            }
            if groups.picture {
                view.render = crate::dlss::dispatch_sizes().map(|[rw, rh, ow, oh]| ([rw, rh], [ow, oh]));
                let multiplier = xess.or_else(|| (each > 0).then_some(each + 1));
                view.frame_generation = multiplier.zip(shown).map(|(count, fps)| FrameGeneration {
                    backend: if xess.is_some() { "XeSS" } else { "" }.into(),
                    ratio: count as f32,
                    fps: fps as f32,
                });
            }
            view.limiter = super::super::advisor::panel_diagnosis(Size::Full).and_then(|d| d.limiter());

            let mut full = Full::default();
            if groups.gpu {
                full.gpu_percent = super::gpu_busy();
                full.copied_mb = Some(f32::from_bits(COPIED.load(Ordering::Relaxed))).filter(|mb| mb.is_finite());
            }
            if groups.cpu {
                full.cpu = super::cpu_percent().map(|(own, pc, busiest_thread)| Cpu { own, pc, busiest_thread });
                let [made, loaded, making, waiting] = crate::pipeline::host_counts().map(|v| v as u64);
                full.pipelines = Pipelines {
                    ready: made + loaded,
                    making: making.min(waiting),
                    queued: waiting.saturating_sub(making),
                };
                full.frame_warp = frame_warp();
            }
            if groups.memory {
                full.ram = crate::host::private_resident();
                full.ram_total = crate::host::pc_memory().map_or(0, |(_, total, _)| total);
                if let Some([local, shared]) = crate::host::host().and_then(|h| h.video_memory_groups()) {
                    let [budget, used, ..] = local;
                    let target = crate::cardmem::figures().map(|f| f.target());
                    full.vram = Some(larp_overlay::Vram { used, target, budget, pools: vram_pools(used) });
                    full.shared = Some((shared[1], shared[0]));
                }
            }
            view.full = Some(Box::new(full));
            view
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn only_an_enabled_and_fitted_bar_redirects_stats() {
            let mut work = Work::default();
            assert_eq!(work.target_bar(), None);
            work.bar = Some((440, 1440));
            assert_eq!(work.target_bar(), work.bar);
            work.bar_disabled = true;
            assert_eq!(work.target_bar(), None);
        }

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
    }
}
