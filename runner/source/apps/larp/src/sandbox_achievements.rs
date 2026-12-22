//! Omega: no achievements in Sandbox. The title reports achievement progress as
//! `"action":"progressUpdate"` request bodies handed to libHttpClient's
//! `HCHttpCallRequestSetRequestBodyBytes` / `...String`; an achievements mod
//! (Meritline) puts its own function in the title's import slots for those two
//! and unlocks from what it reads. Meritline only hooks a slot that still holds
//! libHttpClient's own function, so the runner cannot go first. Instead, in a
//! Sandbox run, a watcher waits until something else has taken a slot and then
//! puts this module's function in front of it: progress bodies go straight to
//! libHttpClient (the game still sends them, nothing reads them), every other
//! body goes on to the mod as before. The mod's list still opens and shows the
//! story's progress; nothing unlocks and no unlock pop-up shows.
//!
//! Sandbox is the Single Player page's Sandbox (`OMEGA_SINGLE_MODE=sandbox`) and
//! Kerosene MP's Sandbox (`OMEGA_SANDBOX=1`). `OMEGA_SANDBOX_ACHIEVEMENTS_LOCK=0`
//! turns it off.

use std::ffi::{CStr, c_char, c_void};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

const DLL: &str = "libhttpclient";
const BYTES: &str = "HCHttpCallRequestSetRequestBodyBytes";
const STRING: &str = "HCHttpCallRequestSetRequestBodyString";

/// libHttpClient's own functions, as the title's imports were bound.
static REAL_BYTES: AtomicUsize = AtomicUsize::new(0);
static REAL_STRING: AtomicUsize = AtomicUsize::new(0);
/// What the slot held when this module went in front of it (the mod's hook).
static NEXT_BYTES: AtomicUsize = AtomicUsize::new(0);
static NEXT_STRING: AtomicUsize = AtomicUsize::new(0);
static HELD: AtomicU64 = AtomicU64::new(0);

/// Whether this run holds achievement progress back, from the three variables.
fn wanted(single_mode: Option<&str>, kerosene_sandbox: Option<&str>, switch: Option<&str>) -> bool {
    switch != Some("0") && (single_mode == Some("sandbox") || kerosene_sandbox == Some("1"))
}

pub fn active() -> bool {
    let var = |name| std::env::var(name).ok();
    wanted(
        var("OMEGA_SINGLE_MODE").as_deref(),
        var("OMEGA_SANDBOX").as_deref(),
        var("OMEGA_SANDBOX_ACHIEVEMENTS_LOCK").as_deref(),
    )
}

/// An achievement progress body (the same test Meritline makes).
fn progress_body(body: &[u8]) -> bool {
    memchr::memmem::find(body, b"progressUpdate").is_some()
}

fn held(kind: &str) {
    if HELD.fetch_add(1, Ordering::Relaxed) == 0 {
        tracing::info!("sandbox achievements: held back the first progress report ({kind}); nothing unlocks in Sandbox");
        println!("sandbox achievements: progress held back (Sandbox run)");
    }
}

unsafe extern "system" fn body_bytes(call: *mut c_void, body: *const u8, size: u32) -> i32 {
    // SAFETY: the title passes a buffer of `size` bytes, as libHttpClient's contract says.
    let progress = !body.is_null() && progress_body(unsafe { std::slice::from_raw_parts(body, size as usize) });
    let to = if progress {
        held("bytes");
        REAL_BYTES.load(Ordering::Acquire)
    } else {
        NEXT_BYTES.load(Ordering::Acquire)
    };
    // SAFETY: both are functions with libHttpClient's signature (its own, or the mod's hook of it).
    let f: unsafe extern "system" fn(*mut c_void, *const u8, u32) -> i32 = unsafe { std::mem::transmute(to) };
    unsafe { f(call, body, size) }
}

unsafe extern "system" fn body_string(call: *mut c_void, body: *const c_char) -> i32 {
    // SAFETY: the title passes a NUL-terminated string.
    let progress = !body.is_null() && progress_body(unsafe { CStr::from_ptr(body) }.to_bytes());
    let to = if progress {
        held("string");
        REAL_STRING.load(Ordering::Acquire)
    } else {
        NEXT_STRING.load(Ordering::Acquire)
    };
    // SAFETY: as in `body_bytes`.
    let f: unsafe extern "system" fn(*mut c_void, *const c_char) -> i32 = unsafe { std::mem::transmute(to) };
    unsafe { f(call, body) }
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn VirtualProtect(address: *const c_void, size: usize, protect: u32, old: *mut u32) -> i32;
}

/// Puts `ours` in the slot if it still holds `expected`.
#[cfg(windows)]
unsafe fn swap_slot(slot: usize, expected: usize, ours: usize) -> bool {
    const PAGE_READWRITE: u32 = 0x04;
    let mut old = 0;
    // SAFETY: an IAT slot of the mapped title image, 8-byte aligned.
    if unsafe { VirtualProtect(slot as *const c_void, 8, PAGE_READWRITE, &mut old) } == 0 {
        return false;
    }
    // SAFETY: as above, now writable.
    let swapped = unsafe { AtomicUsize::from_ptr(slot as *mut usize) }
        .compare_exchange(expected, ours, Ordering::AcqRel, Ordering::Acquire)
        .is_ok();
    let mut ignored = 0;
    // SAFETY: restoring the protection just changed.
    unsafe { VirtualProtect(slot as *const c_void, 8, old, &mut ignored) };
    swapped
}

/// libHttpClient's own two body functions, from the one loaded module that exports both.
/// Not from the title's import slots: Meritline can hook those before the runner gets here
/// (it watches for the title image on its own thread), and then the slots hold its hooks.
#[cfg(windows)]
fn library_exports() -> Option<(usize, usize)> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn K32EnumProcessModules(process: *mut c_void, modules: *mut *mut c_void, size: u32, needed: *mut u32) -> i32;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> usize;
    }
    let mut modules = vec![std::ptr::null_mut::<c_void>(); 2048];
    let mut needed = 0u32;
    // SAFETY: a buffer of the size given; the pseudo handle needs no closing.
    let ok = unsafe {
        K32EnumProcessModules(GetCurrentProcess(), modules.as_mut_ptr(), (modules.len() * 8) as u32, &mut needed)
    };
    if ok == 0 {
        return None;
    }
    let count = (needed as usize / 8).min(modules.len());
    let mut found = modules[..count].iter().filter_map(|&module| {
        // SAFETY: loaded module handles and NUL-terminated names.
        let bytes = unsafe { GetProcAddress(module, b"HCHttpCallRequestSetRequestBodyBytes\0".as_ptr()) };
        let string = unsafe { GetProcAddress(module, b"HCHttpCallRequestSetRequestBodyString\0".as_ptr()) };
        (bytes != 0 && string != 0).then_some((bytes, string))
    });
    let first = found.next()?;
    // Two libraries with these exports: no telling which is the title's.
    found.next().is_none().then_some(first)
}

#[cfg(not(windows))]
fn library_exports() -> Option<(usize, usize)> {
    None
}

/// In a Sandbox run, starts the watcher for the title's two body imports. Call once
/// imports are bound.
pub fn install(image: &larp_loader::LoadedImage) {
    if !active() {
        println!("sandbox achievements: not a Sandbox run (or OMEGA_SANDBOX_ACHIEVEMENTS_LOCK=0)");
        return;
    }
    let (Some((bytes_rva, bound_bytes)), Some((string_rva, bound_string))) =
        (image.bound_import(DLL, BYTES), image.bound_import(DLL, STRING))
    else {
        println!("sandbox achievements: the title imports no libHttpClient body calls; nothing to hold back");
        return;
    };
    let Some((real_bytes, real_string)) = library_exports() else {
        println!("sandbox achievements: NOT locked, libHttpClient's exports were not found");
        return;
    };
    REAL_BYTES.store(real_bytes, Ordering::Release);
    REAL_STRING.store(real_string, Ordering::Release);
    println!(
        "sandbox achievements: watching (slots hold {}, {})",
        if bound_bytes == real_bytes { "libHttpClient" } else { "a hook" },
        if bound_string == real_string { "libHttpClient" } else { "a hook" },
    );
    let base = image.base();
    watch([
        (base + bytes_rva as usize, real_bytes, body_bytes as *const () as usize, &NEXT_BYTES),
        (base + string_rva as usize, real_string, body_string as *const () as usize, &NEXT_STRING),
    ]);
}

#[cfg(windows)]
fn watch(slots: [(usize, usize, usize, &'static AtomicUsize); 2]) {
    let spawned = std::thread::Builder::new().name("omega-sandbox-achievements".into()).spawn(move || {
        let mut done = [false; 2];
        loop {
            for (i, &(slot, real, ours, next)) in slots.iter().enumerate() {
                if done[i] {
                    continue;
                }
                // SAFETY: an aligned IAT slot inside the mapped image.
                let now = unsafe { AtomicUsize::from_ptr(slot as *mut usize) }.load(Ordering::Acquire);
                if now == real || now == ours || now == 0 {
                    continue;
                }
                // Something hooked the call: the mod's function goes behind ours.
                next.store(now, Ordering::Release);
                // SAFETY: as above.
                if unsafe { swap_slot(slot, now, ours) } {
                    done[i] = true;
                    println!("sandbox achievements: in front of the hook at {now:#x} (slot {i})");
                }
            }
            if done.iter().all(|&d| d) {
                println!("sandbox achievements: locked (the achievements list still opens)");
                return;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    });
    if let Err(error) = spawned {
        tracing::warn!("sandbox achievements: watcher not started: {error}");
    }
}

#[cfg(not(windows))]
fn watch(_: [(usize, usize, usize, &'static AtomicUsize); 2]) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_sandbox_runs_and_the_switch_turns_it_off() {
        assert!(wanted(Some("sandbox"), None, None));
        assert!(wanted(Some("story"), Some("1"), None));
        assert!(!wanted(Some("story"), Some("0"), None));
        assert!(!wanted(None, None, None));
        assert!(!wanted(Some("sandbox"), None, Some("0")));
        assert!(!wanted(Some("story"), Some("1"), Some("0")));
        assert!(wanted(Some("sandbox"), None, Some("1")));
    }

    #[test]
    fn progress_bodies_only() {
        assert!(progress_body(br#"{"action":"progressUpdate","achievements":[{"id":"37","percentComplete":100}]}"#));
        assert!(!progress_body(br#"{"action":"titleStorage"}"#));
        assert!(!progress_body(b""));
    }
}
