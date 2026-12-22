//! Records active gameplay across sessions and carries its time into each save.
#![cfg_attr(not(windows), allow(dead_code))]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The file, in the title's data folder.
pub const FILE: &str = "omega-playtime.txt";
/// The title's save slots: containers whose names start so (`SARC0015`: the autosave).
const SLOTS: &str = "SARC";
/// A blob read at least this big is a save's data: the save is being loaded (its header
/// blob is a few hundred bytes, read for the load list).
pub const DATA_BLOB: usize = 16 << 10;
/// Write accumulated play time every minute.
const WRITE_EVERY: u64 = 60;

/// Whether play time is counted (`OMEGA_PLAYTIME`, on unless `0`, and never in a
/// scripted run).
pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let set = |v: &str| std::env::var_os(v).is_some_and(|v| !v.is_empty());
        std::env::var_os("OMEGA_PLAYTIME").is_none_or(|v| v != "0")
            && !["LARP_INPUT_SCRIPT", "LARP_CAPTURE", "LARP_CAPTURE_WORLD"]
                .iter()
                .any(|v| set(v))
    })
}

/// No input for this long: the player is away, or the game sits paused.
fn idle() -> Duration {
    static IDLE: OnceLock<Duration> = OnceLock::new();
    *IDLE.get_or_init(|| {
        let s = std::env::var("OMEGA_PLAYTIME_IDLE_S")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or(120);
        Duration::from_secs(s.clamp(15, 1800))
    })
}

fn epoch() -> Instant {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The host pads at the last poll, as [`note_pads`] got them.
static PAD_SIGN: AtomicU64 = AtomicU64::new(0);
/// Milliseconds after [`epoch`] (plus 1) that the pads last changed; 0: never.
static PAD_AT: AtomicU64 = AtomicU64::new(0);

/// At each input poll: the host pads as one number that changes with a button or a stick
/// or trigger moved well past its rest. A change is input.
pub fn note_pads(sign: u64) {
    if PAD_SIGN.swap(sign, Relaxed) != sign {
        PAD_AT.store(epoch().elapsed().as_millis() as u64 + 1, Relaxed);
    }
}

/// One save's count.
#[derive(Clone, Debug, PartialEq)]
struct Save {
    name: String,
    /// Seconds of play in the game this save continues.
    seconds: u64,
    /// The count goes back to a new game (not to a save from before the count).
    whole: bool,
    /// When it was written (Unix seconds).
    at: u64,
}

#[derive(Debug, Default)]
struct Book {
    /// The file; none until the title opens its saves.
    path: Option<PathBuf>,
    /// Seconds played in all, since `since`.
    total: u64,
    /// When the count began (Unix seconds).
    since: u64,
    saves: Vec<Save>,
    /// The game played now: what it held when loaded (0 for a new game) and whether that
    /// is whole, plus the seconds played since.
    base: u64,
    whole: bool,
    run: u64,
    /// Seconds played and not yet in the file.
    unwritten: u64,
}

impl Book {
    fn new() -> Book {
        Book {
            whole: true,
            ..Book::default()
        }
    }

    fn read(&mut self, text: &str) {
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            match f.as_slice() {
                ["total", n, ..] => self.total = n.parse().unwrap_or(0),
                ["since", n, ..] => self.since = n.parse().unwrap_or(0),
                ["save", name, seconds, whole, at, ..] if !name.is_empty() => {
                    let save = Save {
                        name: (*name).to_owned(),
                        seconds: seconds.parse().unwrap_or(0),
                        whole: *whole == "1",
                        at: at.parse().unwrap_or(0),
                    };
                    self.saves.retain(|s| s.name != save.name);
                    self.saves.push(save);
                }
                _ => {}
            }
        }
    }

    fn text(&self) -> String {
        let mut out = String::from(
            "# Omega play time, in seconds of active play: in the world, the game's window in front,\n\
             # input in the last two minutes, the F1 menu closed. One save line per save slot:\n\
             # save <name> <seconds in the game it continues> <1: counted from a new game, 0: from a save made before the count> <saved at, Unix time>\n",
        );
        out += &format!("total\t{}\nsince\t{}\n", self.total, self.since);
        let mut saves = self.saves.clone();
        saves.sort_by(|a, b| a.name.cmp(&b.name));
        for s in &saves {
            out += &format!(
                "save\t{}\t{}\t{}\t{}\n",
                s.name,
                s.seconds,
                u8::from(s.whole),
                s.at
            );
        }
        out
    }

    fn write(&mut self) {
        let Some(path) = &self.path else { return };
        let text = self.text();
        let part = path.with_extension("txt.part");
        let written = std::fs::write(&part, text).and_then(|()| std::fs::rename(&part, path));
        match written {
            Ok(()) => self.unwritten = 0,
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "play time: could not write the file")
            }
        }
    }

    fn loaded(&mut self, name: &str) {
        let (base, whole) = self
            .saves
            .iter()
            .find(|s| s.name == name)
            .map_or((0, false), |s| (s.seconds, s.whole));
        (self.base, self.whole, self.run) = (base, whole, 0);
    }

    fn saved(&mut self, name: &str, at: u64) {
        let seconds = self.base + self.run;
        self.saves.retain(|s| s.name != name);
        self.saves.push(Save {
            name: name.to_owned(),
            seconds,
            whole: self.whole,
            at,
        });
        (self.base, self.run) = (seconds, 0);
    }

    fn played(&mut self, seconds: u64) {
        self.total += seconds;
        self.run += seconds;
        self.unwritten += seconds;
    }
}

fn book() -> MutexGuard<'static, Book> {
    static BOOK: OnceLock<Mutex<Book>> = OnceLock::new();
    BOOK.get_or_init(|| Mutex::new(Book::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

pub fn flush() {
    let mut meter = book();
    if meter.unwritten > 0 {
        meter.write();
    }
}

/// The title opened its saves in `title` (`<data>\<title id>`): the count is read from there
/// and starts. Later calls change nothing.
pub fn attach(title: &Path) {
    if !on() {
        return;
    }
    {
        let mut b = book();
        if b.path.is_some() {
            return;
        }
        let path = title.join(FILE);
        if let Ok(text) = std::fs::read_to_string(&path) {
            b.read(&text);
        }
        if b.since == 0 {
            b.since = unix_now();
        }
        tracing::info!(path = %path.display(), total_s = b.total, saves = b.saves.len(), "play time: counting (OMEGA_PLAYTIME=0: off)");
        b.path = Some(path);
    }
    let spawned = std::thread::Builder::new()
        .name("omega-playtime".into())
        .spawn(|| {
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let playing = playing();
                let mut b = book();
                if playing {
                    b.played(1);
                }
                if b.unwritten >= WRITE_EVERY || (!playing && b.unwritten > 0) {
                    b.write();
                }
            }
        });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "play time: no thread to count it");
    }
}

/// The title read a save's data: the play goes on from that save.
pub fn loaded(name: &str) {
    if !name.starts_with(SLOTS) {
        return;
    }
    let mut b = book();
    if b.path.is_none() {
        return;
    }
    b.loaded(name);
    tracing::info!(
        save = name,
        seconds = b.base,
        whole = b.whole,
        "play time: a save was loaded"
    );
}

/// The title wrote a save: it gets the play time of the game played now.
pub fn saved(name: &str) {
    if !name.starts_with(SLOTS) {
        return;
    }
    let mut b = book();
    if b.path.is_none() {
        return;
    }
    b.saved(name, unix_now());
    b.write();
}

/// The title deleted a save.
pub fn deleted(name: &str) {
    let mut b = book();
    if b.path.is_none() || !b.saves.iter().any(|s| s.name == name) {
        return;
    }
    b.saves.retain(|s| s.name != name);
    b.write();
}

/// `seconds` as `12 H 05 M`.
fn hours(seconds: u64) -> String {
    format!("{} H {:02} M", seconds / 3600, seconds / 60 % 60)
}

/// The F1 menu's line: the time played in all and in the game played now. None before the
/// title opened its saves, or when the count is off.
pub fn line() -> Option<String> {
    let b = book();
    b.path.as_ref()?;
    let game = hours(b.base + b.run);
    let game = if b.whole {
        format!("{game} THIS SAVE")
    } else {
        format!("AT LEAST {game} THIS SAVE")
    };
    Some(format!("PLAY TIME {} IN ALL, {game}", hours(b.total)))
}

/// Whether this second is play.
#[cfg(windows)]
fn playing() -> bool {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };
    if !crate::mouselook::playtime_in_world()
        || crate::modules::gameinput::mnk::menu_open()
        || larp_gpu::overlay::start::showing()
    {
        return false;
    }
    let mut process = 0u32;
    // SAFETY: plain calls; `process` is ours.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
    if process == 0 || process != unsafe { GetCurrentProcessId() } {
        return false;
    }
    let idle = idle().as_millis() as u64;
    let pad = PAD_AT.load(Relaxed);
    if pad != 0 && (epoch().elapsed().as_millis() as u64 + 1).saturating_sub(pad) <= idle {
        return true;
    }
    let mut last = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: `last` is ours, its size set.
    if unsafe { GetLastInputInfo(&mut last) } == 0 {
        return false;
    }
    // SAFETY: a plain call. Both wrap at 49 days alike.
    let since = unsafe { GetTickCount() }.wrapping_sub(last.dwTime);
    u64::from(since) <= idle
}

#[cfg(not(windows))]
fn playing() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_carries_the_game_it_continues() {
        let mut b = Book::new();
        b.played(100);
        b.saved("SARC0015", 1);
        b.played(50);
        b.saved("SARC0003", 2);
        assert_eq!(
            b.saves
                .iter()
                .map(|s| (s.name.as_str(), s.seconds, s.whole))
                .collect::<Vec<_>>(),
            [("SARC0015", 100, true), ("SARC0003", 150, true)]
        );
        // Loading the autosave goes back to its 100 s; the total keeps everything.
        b.loaded("SARC0015");
        b.played(10);
        b.saved("SARC0015", 3);
        assert_eq!(
            b.saves
                .iter()
                .find(|s| s.name == "SARC0015")
                .unwrap()
                .seconds,
            110
        );
        assert_eq!(b.total, 160);
    }

    #[test]
    fn a_save_from_before_the_count_is_at_least() {
        let mut b = Book::new();
        b.loaded("SARC0005");
        b.played(30);
        b.saved("SARC0015", 1);
        assert_eq!(
            b.saves,
            [Save {
                name: "SARC0015".into(),
                seconds: 30,
                whole: false,
                at: 1
            }]
        );
    }

    #[test]
    fn the_file_reads_back() {
        let mut b = Book::new();
        b.since = 7;
        b.played(3725);
        b.saved("SARC0001", 9);
        let mut c = Book::new();
        c.read(&b.text());
        assert_eq!(
            (c.total, c.since, c.saves.clone()),
            (3725, 7, b.saves.clone())
        );
        assert_eq!(hours(3725), "1 H 02 M");
    }
}
