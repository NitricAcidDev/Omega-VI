//! The title's first-person view, which no control of its reaches
//! (`larp_game::hooks::FirstPerson`): the settings' `first_person`, its
//! row of the menu, or F5.
//!
//! The title's own test for that view is true when its view mode is 2; its
//! camera selector then picks the first-person camera. While the option is
//! on, the mode is kept at 2 from the selector's entry ([`selecting`]),
//! which runs on the title's camera thread; switched off, the value found
//! there is put back. A short black cut, as when the title changes view.
//! The hook: `apps/larp` `hooks.rs` `first_person`.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

const FIRST_PERSON: u32 = 2;

static ON: AtomicBool = AtomicBool::new(false);
static AVAILABLE: AtomicBool = AtomicBool::new(false);
/// The mode is ours, and what the title's was.
static HELD: AtomicBool = AtomicBool::new(false);
static SAVED: AtomicU32 = AtomicU32::new(0);

/// Called after the build's camera detour is installed.
pub fn mark_available() {
    AVAILABLE.store(true, Ordering::Release);
}

pub fn available() -> bool {
    AVAILABLE.load(Ordering::Acquire)
}

/// The option's value (`crate::settings`).
pub fn set(on: bool) {
    let was = ON.swap(on, Ordering::AcqRel);
    if was != on {
        WATCH_LEFT.store(WATCH_LINES, Ordering::Release);
    }
    if was && !on && (HELD.load(Ordering::Relaxed) || REQUESTED.load(Ordering::Relaxed)) && hush_enabled() {
        // The view is given back once the game's sound is muted (or after a cap).
        WAIT_FROM.store(0, Ordering::Relaxed);
        LEAVE_AT.store(0, Ordering::Release);
        std::thread::Builder::new()
            .name("first-person-hush".into())
            .spawn(hush)
            .ok();
    } else {
        LEAVE_AT.store(1, Ordering::Release);
    }
    larp_gpu::framewarp::set_first_person(on);
}

/// Omega: leaving first person plays a splash every time: the title cuts its
/// camera to the third-person one, and the sound follows that cut. Muting the
/// whole game for a moment around the change hides it, but the owner does not
/// want any of the game's sound cut: off unless `OMEGA_FIRST_PERSON_HUSH=1`.
fn hush_enabled() -> bool {
    if cfg!(test) {
        return false;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("OMEGA_FIRST_PERSON_HUSH").is_ok_and(|v| v.trim() == "1"))
}

/// When the wait for the mute began (0: not yet).
static WAIT_FROM: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// 0 while the give-back waits for the mute; else when it may happen.
static LEAVE_AT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
static STARTED: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

fn now_ms() -> u64 {
    STARTED.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 2
}

const HUSH_MS: u64 = 450;
const HUSH_WAIT_CAP_MS: u64 = 120;

fn hush() {
    let asked = now_ms();
    // SAFETY: COM on this thread of our own.
    let muted = unsafe { set_session_mute(true) };
    LEAVE_AT.store(now_ms(), Ordering::Release);
    tracing::info!(muted, waited_ms = now_ms() - asked, "first person: sound muted for the change of view");
    if muted > 0 {
        std::thread::sleep(std::time::Duration::from_millis(HUSH_MS));
        // SAFETY: as above.
        unsafe { set_session_mute(false) };
    }
}

/// Mutes or unmutes this process's sound sessions on the default output; how many.
unsafe fn set_session_mute(mute: bool) -> u32 {
    use windows::Win32::Media::Audio::{
        IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume,
        MMDeviceEnumerator, eConsole, eRender,
    };
    use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
    use windows::core::Interface;
    // SAFETY: COM calls with parameters built here.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let run = || -> windows::core::Result<u32> {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
            let sessions = manager.GetSessionEnumerator()?;
            let pid = std::process::id();
            let mut done = 0;
            for i in 0..sessions.GetCount()? {
                let Ok(control) = sessions.GetSession(i) else { continue };
                let Ok(control2) = control.cast::<IAudioSessionControl2>() else { continue };
                if control2.GetProcessId().ok() != Some(pid) {
                    continue;
                }
                if let Ok(volume) = control.cast::<ISimpleAudioVolume>()
                    && volume.SetMute(mute, std::ptr::null()).is_ok()
                {
                    done += 1;
                }
            }
            Ok(done)
        };
        run().unwrap_or_else(|error| {
            tracing::warn!(%error, mute, "first person: could not change the sound session");
            0
        })
    }
}

fn may_leave() -> bool {
    let at = LEAVE_AT.load(Ordering::Acquire);
    at != 0 || {
        // Capped: the mute never answered.
        let now = now_ms();
        let from = match WAIT_FROM.compare_exchange(0, now, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => now,
            Err(f) => f,
        };
        if now - from >= HUSH_WAIT_CAP_MS {
            WAIT_FROM.store(0, Ordering::Relaxed);
            LEAVE_AT.store(now, Ordering::Release);
            true
        } else {
            false
        }
    }
}

pub fn on() -> bool {
    ON.load(Ordering::Acquire)
}

/// Omega: the title's own view switch. The object that holds the view mode
/// also holds a requested mode 16 bytes after it (-1: none); the title's
/// per-frame switch (title+0xAA00F0) compares the two and, when they
/// differ, runs its own change of view: the leave logic included. Writing
/// the mode itself skipped that logic, and leaving first person then played
/// a splash (and made a sprinting character jump). As Kerosene's first person
/// does (ACDevkit/Kerosene `firstperson.cpp`, MIT), the view is now asked
/// for there; the direct hold stays for where the title does not follow
/// the request (in vehicles). `OMEGA_FIRST_PERSON_GAME_SWITCH=0`: the
/// direct hold only, as before.
const REQUEST_AT: usize = 0x10;
const NO_REQUEST: u32 = u32::MAX;
/// Camera updates the title gets to follow the request before the direct
/// hold takes over (about a second), and to leave before the mode is
/// written back.
const FOLLOW_UPDATES: u32 = 30;
const LEAVE_UPDATES: u32 = 30;

/// The request is ours, and what the title's was.
static REQUESTED: AtomicBool = AtomicBool::new(false);
static REQUEST_SAVED: AtomicU32 = AtomicU32::new(NO_REQUEST);
/// Updates since the request was made with the mode not yet first person.
static WAITED: AtomicU32 = AtomicU32::new(0);
/// Leaving: updates since third person was asked for (0: not leaving).
static LEAVING: AtomicU32 = AtomicU32::new(0);
static LEAVE_TO: AtomicU32 = AtomicU32::new(0);

fn game_switch_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !std::env::var("OMEGA_FIRST_PERSON_GAME_SWITCH").is_ok_and(|v| v.trim() == "0"))
}

/// At the entry of the title's camera selector: first person is asked of
/// the title's view switch while the option is on (the mode at `mode` held
/// at it if the title does not follow), and third person once it is off,
/// the title's own request put back after the change.
///
/// # Safety
/// `mode` is the title's view mode, readable and writable, with its
/// requested mode at `REQUEST_AT` bytes after it, on the thread that
/// selects the camera.
pub unsafe fn selecting(mode: *mut u32) {
    // SAFETY: the caller's view mode and the request beside it.
    let request = unsafe { mode.byte_add(REQUEST_AT) };
    // SAFETY: as above.
    let (now, asked) = unsafe { (mode.read_unaligned(), request.read_unaligned()) };
    let by_request = game_switch_enabled();
    if on() {
        LEAVING.store(0, Ordering::Relaxed);
        if by_request {
            if !REQUESTED.swap(true, Ordering::Relaxed) {
                REQUEST_SAVED.store(if asked == FIRST_PERSON { NO_REQUEST } else { asked }, Ordering::Relaxed);
                WAITED.store(0, Ordering::Relaxed);
                tracing::info!(mode = now, request = asked as i32, "first person: asked of the game's view switch");
            }
            if asked != FIRST_PERSON {
                // SAFETY: as above.
                unsafe { request.write_unaligned(FIRST_PERSON) };
            }
        }
        if now != FIRST_PERSON {
            let waited = WAITED.fetch_add(1, Ordering::Relaxed) + 1;
            if !by_request || HELD.load(Ordering::Relaxed) || waited > FOLLOW_UPDATES {
                if !HELD.swap(true, Ordering::Relaxed) {
                    SAVED.store(now, Ordering::Relaxed);
                    if by_request {
                        tracing::info!(mode = now, "first person: the game's switch did not follow; view mode held");
                    }
                }
                // SAFETY: as above.
                unsafe { mode.write_unaligned(FIRST_PERSON) };
            }
        } else {
            WAITED.store(0, Ordering::Relaxed);
        }
        return;
    }
    let held = HELD.load(Ordering::Relaxed);
    let requested = REQUESTED.load(Ordering::Relaxed);
    if !(held || requested) || !may_leave() {
        return;
    }
    let saved = SAVED.load(Ordering::Relaxed);
    let back = if held && saved != FIRST_PERSON { saved } else { 0 };
    if !by_request {
        HELD.store(false, Ordering::Relaxed);
        tracing::info!(from = now, to = saved, "first person: view mode given back");
        // SAFETY: as above.
        unsafe { mode.write_unaligned(saved) };
        return;
    }
    let leaving = LEAVING.fetch_add(1, Ordering::Relaxed);
    if leaving == 0 {
        HELD.store(false, Ordering::Relaxed);
        LEAVE_TO.store(back, Ordering::Relaxed);
    }
    let to = LEAVE_TO.load(Ordering::Relaxed);
    if now == FIRST_PERSON && leaving < LEAVE_UPDATES {
        if asked != to {
            // SAFETY: as above.
            unsafe { request.write_unaligned(to) };
        }
        return;
    }
    if now == FIRST_PERSON {
        tracing::info!(to, "first person: the game's switch did not leave; view mode given back");
        // SAFETY: as above.
        unsafe { mode.write_unaligned(to) };
    } else {
        tracing::info!(from = FIRST_PERSON, to = now, updates = leaving, "first person: left by the game's view switch");
    }
    let saved_request = REQUEST_SAVED.load(Ordering::Relaxed);
    if asked == to || asked == FIRST_PERSON {
        // SAFETY: as above.
        unsafe { request.write_unaligned(saved_request) };
    }
    REQUESTED.store(false, Ordering::Relaxed);
    LEAVING.store(0, Ordering::Relaxed);
}

/// Omega: the splash heard on leaving first person. What the title's camera
/// director holds around each change of view, logged for a few camera
/// updates after it (`OMEGA_FIRST_PERSON_WATCH=0` off): its camera and the
/// one before, their kind and both of their frames' positions, so a frame
/// that starts somewhere else (under the water) shows in the play log.
static WATCH_LEFT: AtomicU32 = AtomicU32::new(0);
const WATCH_LINES: u32 = 40;
static WATCH_SEEN: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn watch_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !std::env::var("OMEGA_FIRST_PERSON_WATCH").is_ok_and(|v| v.trim() == "0"))
}

/// Reads `N` bytes at `at` of this process without faulting; None if unreadable.
fn peek<const N: usize>(at: usize) -> Option<[u8; N]> {
    if at < 0x10000 {
        return None;
    }
    let mut out = [0u8; N];
    let mut got = 0usize;
    // SAFETY: the kernel copies from our own address space and reports a
    // range it cannot read instead of faulting.
    let ok = unsafe {
        windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory(
            windows_sys::Win32::System::Threading::GetCurrentProcess(),
            at as *const _,
            out.as_mut_ptr().cast(),
            N,
            &mut got,
        )
    };
    (ok != 0 && got == N).then_some(out)
}

fn peek_usize(at: usize) -> usize {
    peek::<8>(at).map_or(0, usize::from_le_bytes)
}

fn peek_u32(at: usize) -> u32 {
    peek::<4>(at).map_or(0, u32::from_le_bytes)
}

fn peek_vec3(at: usize) -> String {
    match peek::<12>(at) {
        Some(b) => {
            let f = |i: usize| f32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
            format!("({:.1}, {:.1}, {:.1})", f(0), f(4), f(8))
        }
        None => "-".into(),
    }
}

/// One camera of the director: its kind (the hash the selector names) and
/// its two frames' positions, the one the title takes marked by its flag.
fn describe_camera(camera: usize) -> String {
    if camera == 0 {
        return "none".into();
    }
    let kind = peek_u32(peek_usize(camera + 0x10) + 8);
    let flags = peek::<1>(camera + 0x29C).map_or(0, |b| b[0]);
    format!(
        "{kind:#010x} at {:#x} frame {} other {} flags {flags:#x}",
        camera,
        peek_vec3(camera + 0x50),
        peek_vec3(camera + 0x100)
    )
}

/// At the selector's entry with the title's camera director: logs it while
/// a change of view is being watched.
pub fn watch(director: usize) {
    if cfg!(test) || director == 0 || WATCH_LEFT.load(Ordering::Acquire) == 0 || !watch_enabled() {
        return;
    }
    let mode = peek_u32(director + 0xA68);
    let line = format!(
        "camera {}; before {}; switch state {mode}; requested {}, leaving {}",
        describe_camera(peek_usize(director + 0x910)),
        describe_camera(peek_usize(director + 0x918)),
        REQUESTED.load(Ordering::Relaxed),
        LEAVING.load(Ordering::Relaxed)
    );
    let mut seen = WATCH_SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if seen.as_deref() == Some(line.as_str()) {
        return;
    }
    let left = WATCH_LEFT.fetch_sub(1, Ordering::AcqRel).saturating_sub(1);
    tracing::info!(on = on(), left, "first person watch: {line}");
    *seen = Some(line);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The view mode and, 16 bytes on, the request, as the title has them.
    #[repr(C)]
    struct View {
        mode: u32,
        rest: [u32; 3],
        request: u32,
    }

    #[test]
    fn asks_the_titles_switch_and_holds_where_it_does_not_follow() {
        let mut v = View { mode: 0, rest: [0; 3], request: NO_REQUEST };
        // SAFETY: a view of the test's own.
        let select = |v: &mut View| unsafe { selecting(&mut v.mode) };
        select(&mut v);
        assert_eq!((v.mode, v.request), (0, NO_REQUEST));
        // On foot: asked for, then the title switches.
        set(true);
        select(&mut v);
        assert_eq!((v.mode, v.request), (0, FIRST_PERSON));
        v.mode = FIRST_PERSON;
        select(&mut v);
        // Off: third person asked for, the mode left to the title.
        set(false);
        select(&mut v);
        assert_eq!((v.mode, v.request), (FIRST_PERSON, 0));
        v.mode = 0;
        select(&mut v);
        assert_eq!((v.mode, v.request), (0, NO_REQUEST));
        select(&mut v);
        assert_eq!((v.mode, v.request), (0, NO_REQUEST));
        // A title that does not follow (a vehicle): held after a while,
        // and written back once leaving is not followed either.
        set(true);
        for _ in 0..=FOLLOW_UPDATES {
            select(&mut v);
        }
        assert_eq!(v.mode, FIRST_PERSON);
        select(&mut v);
        assert_eq!(v.mode, FIRST_PERSON);
        set(false);
        select(&mut v);
        assert_eq!((v.mode, v.request), (FIRST_PERSON, 0));
        for _ in 0..LEAVE_UPDATES {
            select(&mut v);
        }
        assert_eq!((v.mode, v.request), (0, NO_REQUEST));
    }
}
