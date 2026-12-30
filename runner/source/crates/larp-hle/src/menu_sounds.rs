//! Omega's menu sounds, played by the title itself from its own sound sets. Omega reads and
//! ships no audio, only the sounds' hashes ([`DEFAULTS`]). `%LOCALAPPDATA%\Omega\menu-sounds.txt`:
//!
//! - a line `record` logs each sound set sound the title's scripts play, once for each menu
//!   button pressed before it;
//! - a line of four hexadecimal hashes (set, move, select, back) plays those instead of the
//!   defaults.
//!
//! `OMEGA_MENU_SOUNDS=0` turns all of it off.
//!
//! The three calls are the title's own script functions, called on its input update thread.
//! Their hashes are in the handlers, which is checked before anything is hooked or called.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use larp_loader::callhook::{self, Regs};

/// A function of build 1.0.2.1: its place in the title and the hash its first bytes hold.
type Native = (usize, u64);
const SET_CREATE: Native = (0x4bf_1a10, 0x4b41_572d_497c_c750);
const SET_CLEANUP: Native = (0x4bf_19c0, 0xdd9c_fced_8ac3_ad81);
const SOUND_CREATE: Native = (0x4bf_1b10, 0x89d2_db8b_713e_6164);
const SOUND_PLAY: Native = (0x4bf_1b70, 0x313c_5835_5fad_caea);
const SOUND_CLEANUP: Native = (0x4bf_1ac0, 0xea13_7115_9a8f_a03d);
const PROLOGUE: [u8; 6] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x28];

/// The set and the move, select and back sounds every player hears. None until a recording
/// has shown which of the title's sounds they are.
const DEFAULTS: Option<[u32; 4]> = None;

/// How long a played sound keeps its place before it is given back: the title has four places
/// for sets and sixteen for sounds.
const KEEP: Duration = Duration::from_secs(2);

#[derive(Default, PartialEq, Eq, Debug)]
struct Config {
    record: bool,
    /// The set, then the sounds for move, select and back.
    ids: Option<[u32; 4]>,
}

fn parse(text: &str) -> Config {
    let mut config = Config::default();
    for line in text.lines().map(str::trim).filter(|line| !line.starts_with('#')) {
        if line == "record" {
            config.record = true;
            continue;
        }
        let ids: Vec<u32> = line.split_whitespace()
            .filter_map(|word| u32::from_str_radix(word.trim_start_matches("0x"), 16).ok())
            .collect();
        if let Ok(ids) = <[u32; 4]>::try_from(ids) {
            config.ids = Some(ids);
        }
    }
    config
}

fn config() -> &'static Config {
    static CONFIG: OnceLock<Config> = OnceLock::new();
    CONFIG.get_or_init(|| {
        if std::env::var_os("OMEGA_MENU_SOUNDS").is_some_and(|v| v == "0") {
            return Config::default();
        }
        let mut config = std::env::var_os("LOCALAPPDATA")
            .and_then(|local| std::fs::read_to_string(std::path::Path::new(&local).join("Omega").join("menu-sounds.txt")).ok())
            .map(|text| parse(&text))
            .unwrap_or_default();
        config.ids = config.ids.or(DEFAULTS);
        config
    })
}

/// Menu actions by their bits in the poll's `held`, for the recording.
const PRESSES: [(u32, &str); 6] = {
    use crate::settings as menu;
    [(menu::UP, "up"), (menu::DOWN, "down"), (menu::LEFT, "left"), (menu::RIGHT, "right"),
        (menu::CONFIRM, "confirm"), (menu::BACK, "back")]
};
/// The most lines a run's recording adds to the log.
const MOST_LINES: usize = 500;

static RECORDING: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
struct Recorder {
    /// Which set, by its hash, is in each of the title's places.
    sets: HashMap<i32, u32>,
    /// The set and sound hashes in each place for a sound.
    sounds: HashMap<i32, (u32, u32)>,
    /// What was logged: set, sound, the button before it.
    seen: HashSet<(u32, u32, &'static str)>,
    held: u32,
    press: Option<(&'static str, Instant)>,
}

fn recorder() -> std::sync::MutexGuard<'static, Recorder> {
    static RECORDER: OnceLock<Mutex<Recorder>> = OnceLock::new();
    RECORDER.get_or_init(Default::default).lock().unwrap_or_else(PoisonError::into_inner)
}

impl Recorder {
    fn pressed(&mut self, held: u32, now: Instant) {
        let fresh = held & !self.held;
        self.held = held;
        if let Some(&(_, name)) = PRESSES.iter().find(|(bit, _)| fresh & bit != 0) {
            self.press = Some((name, now));
        }
    }

    /// The line for a play of the sound in `place`, the first time after its kind of button.
    fn played(&mut self, place: i32, now: Instant) -> Option<String> {
        let &(set, sound) = self.sounds.get(&place)?;
        let after = self.press.filter(|(_, at)| now.duration_since(*at) < Duration::from_millis(300));
        let button = after.map_or("none", |(name, _)| name);
        if self.seen.len() >= MOST_LINES || !self.seen.insert((set, sound, button)) {
            return None;
        }
        let since = after.map_or(0, |(_, at)| now.duration_since(at).as_millis());
        Some(format!("menu sounds: played set {set:08x} sound {sound:08x}, button {button} {since} ms before"))
    }
}

/// The poll's menu actions, so a recording says which button a sound followed.
pub(crate) fn note_input(held: u32) {
    if RECORDING.load(Ordering::Relaxed) {
        recorder().pressed(held, Instant::now());
    }
}

static READY: AtomicBool = AtomicBool::new(false);
static PENDING: AtomicU8 = AtomicU8::new(0);

/// Asks for move (1), select (2) or back (3).
pub(crate) fn request(sound: u8) {
    if READY.load(Ordering::Relaxed) {
        PENDING.store(sound, Ordering::Relaxed);
    }
}

fn fits(base: usize, (at, hash): Native) -> bool {
    // SAFETY: inside the mapped image of the build the caller checked.
    let code = unsafe { std::slice::from_raw_parts((base + at) as *const u8, 0x60) };
    code.starts_with(&PROLOGUE) && code.windows(8).any(|bytes| bytes == hash.to_le_bytes())
}

/// Call before the title starts running, for its verified build only.
pub(crate) fn install(base: usize) {
    let config = config();
    if *config == Config::default() {
        return;
    }
    if ![SET_CREATE, SET_CLEANUP, SOUND_CREATE, SOUND_PLAY, SOUND_CLEANUP].into_iter().all(|native| fits(base, native)) {
        tracing::warn!("menu sounds: the title's sound calls are not the expected ones; off");
        return;
    }
    if config.record && callhook::after_stub(made_set).is_ok() && callhook::after_stub(made_sound).is_ok() {
        let hooks: [(Native, callhook::Before); 3] =
            [(SET_CREATE, saw_set), (SOUND_CREATE, saw_sound), (SOUND_PLAY, saw_play)];
        for ((at, _), before) in hooks {
            // SAFETY: the prologue was checked above and no title thread runs yet.
            if let Err(error) = unsafe { callhook::hook_entry(base + at, &PROLOGUE, before) } {
                tracing::warn!(%error, "menu sounds: a recording hook failed");
            }
        }
        RECORDING.store(true, Ordering::Relaxed);
    }
    READY.store(config.ids.is_some(), Ordering::Relaxed);
    tracing::info!(record = config.record, play = config.ids.is_some(), "menu sounds: on");
}

/// What a native handler is given.
#[repr(C)]
struct Call {
    args: *mut u64,
    result: *mut u64,
    count: i32,
}

/// The first two arguments of the call a hook saw, unless it only asks for the handler's hash.
unsafe fn arguments(regs: *mut Regs) -> Option<(u32, u32, *mut u64)> {
    // SAFETY: a handler's first argument is its call; this runs before the handler.
    unsafe {
        let call = (*regs).rcx as *const Call;
        if call.is_null() || (*call).count < 1 {
            return None;
        }
        let second = if (*call).count > 1 { *(*call).args.add(1) as u32 } else { 0 };
        Some((*(*call).args as u32, second, (*call).result))
    }
}

thread_local! {
    /// The return address, result, and set and sound hashes of the creating calls under way.
    static MAKING: RefCell<Vec<(u64, *mut u64, u32, u32)>> = const { RefCell::new(Vec::new()) };
}

/// Takes the return of the call a hook saw, to read the place it gives.
unsafe fn follow(regs: *mut Regs, after: callhook::After, result: *mut u64, set: u32, sound: u32) {
    let Ok(stub) = callhook::after_stub(after) else { return };
    // SAFETY: the hook's saved registers; the return address is writable and `after` puts
    // it back.
    unsafe {
        MAKING.with_borrow_mut(|making| making.push(((*regs).ret, result, set, sound)));
        (*regs).ret = stub as u64;
    }
}

/// Gives the call its return address back; the place it made, if any, and the hashes.
unsafe fn returned(back: *mut u64) -> Option<(i32, u32, u32)> {
    let (ret, result, set, sound) = MAKING.with_borrow_mut(Vec::pop)?;
    // SAFETY: the stub's slot for the real return address, and the call's result cell.
    unsafe {
        *back = ret;
        (!result.is_null()).then(|| (*result as i32, set, sound))
    }
}

unsafe extern "C" fn saw_set(regs: *mut Regs) {
    // SAFETY: the hook's saved registers.
    if let Some((set, _, result)) = unsafe { arguments(regs) } {
        // SAFETY: as above.
        unsafe { follow(regs, made_set, result, set, 0) };
    }
}

unsafe extern "C" fn made_set(_rax: u64, back: *mut u64) {
    // SAFETY: the stub's slot.
    if let Some((place, set, _)) = unsafe { returned(back) } {
        recorder().sets.insert(place, set);
    }
}

unsafe extern "C" fn saw_sound(regs: *mut Regs) {
    // SAFETY: the hook's saved registers.
    if let Some((set_place, sound, result)) = unsafe { arguments(regs) } {
        let set = recorder().sets.get(&(set_place as i32)).copied();
        if let Some(set) = set {
            // SAFETY: as above.
            unsafe { follow(regs, made_sound, result, set, sound) };
        }
    }
}

unsafe extern "C" fn made_sound(_rax: u64, back: *mut u64) {
    // SAFETY: the stub's slot.
    if let Some((place, set, sound)) = unsafe { returned(back) } {
        recorder().sounds.insert(place, (set, sound));
    }
}

unsafe extern "C" fn saw_play(regs: *mut Regs) {
    // SAFETY: the hook's saved registers.
    if let Some((place, _, _)) = unsafe { arguments(regs) } {
        let line = recorder().played(place as i32, Instant::now());
        if let Some(line) = line {
            tracing::info!("{line}");
        }
    }
}

fn call(base: usize, (at, _): Native, args: &mut [u64]) -> i32 {
    let mut result = [u64::MAX; 4];
    let mut call = Call { args: args.as_mut_ptr(), result: result.as_mut_ptr(), count: args.len() as i32 };
    // SAFETY: a handler of this build (`fits`), with its own number of arguments, on the
    // title's update thread. It takes the title's script lock itself.
    unsafe {
        let handler: unsafe extern "win64" fn(*mut Call) = std::mem::transmute(base + at);
        handler(&raw mut call);
    }
    result[0] as i32
}

struct Playing {
    since: Instant,
    set: i32,
    sound: i32,
}

thread_local! {
    static PLAYING: RefCell<Vec<Playing>> = const { RefCell::new(Vec::new()) };
}

/// Plays what was asked for and gives back what has had its time. The title's update thread only.
pub(crate) fn pump(base: usize) {
    if !READY.load(Ordering::Relaxed) {
        return;
    }
    static RAN: AtomicBool = AtomicBool::new(false);
    if !RAN.swap(true, Ordering::Relaxed) {
        tracing::info!("menu sounds: the title's update thread runs");
    }
    PLAYING.with_borrow_mut(|playing| {
        playing.retain(|one| {
            let keep = one.since.elapsed() < KEEP;
            if !keep {
                call(base, SOUND_CLEANUP, &mut [one.sound as u64]);
                call(base, SET_CLEANUP, &mut [one.set as u64]);
            }
            keep
        });
        let asked = usize::from(PENDING.swap(0, Ordering::Relaxed));
        let Some(ids) = config().ids else { return };
        // Three at once leaves the title most of its places.
        if !(1..=3).contains(&asked) || playing.len() >= 3 {
            return;
        }
        let set = call(base, SET_CREATE, &mut [u64::from(ids[0])]);
        if set < 0 {
            tracing::info!("menu sounds: the title has no such set yet");
            return;
        }
        let sound = call(base, SOUND_CREATE, &mut [set as u64, u64::from(ids[asked])]);
        if sound < 0 {
            call(base, SET_CLEANUP, &mut [set as u64]);
            return;
        }
        call(base, SOUND_PLAY, &mut [sound as u64]);
        tracing::info!(asked, "menu sounds: asked the title to play");
        playing.push(Playing { since: Instant::now(), set, sound });
    });
}

#[test]
fn a_recorded_play_is_logged_once_for_each_button() {
    let mut recorder = Recorder::default();
    let now = Instant::now();
    assert_eq!(recorder.played(3, now), None);
    recorder.sounds.insert(3, (0xaa, 0xbb));
    recorder.pressed(crate::settings::UP, now);
    let line = recorder.played(3, now).unwrap();
    assert!(line.contains("set 000000aa sound 000000bb, button up"));
    assert_eq!(recorder.played(3, now), None);
    assert!(recorder.played(3, now + Duration::from_secs(1)).unwrap().contains("button none"));
}

#[test]
fn menu_sound_file_lines() {
    assert_eq!(parse(""), Config::default());
    assert_eq!(parse("# record\n"), Config::default());
    assert!(parse("record\r\n").record);
    assert_eq!(parse("0x1 2 3 ffffffff").ids, Some([1, 2, 3, u32::MAX]));
    assert_eq!(parse("1 2 3").ids, None);
}
