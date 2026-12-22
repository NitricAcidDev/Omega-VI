//! Home opens Meritline (`Achievements.dll`).
//!
//! The Meritline release only takes F-keys or Ctrl/Shift/Alt chords as its
//! open shortcut, so it cannot store Home. The mod reads keys with
//! `GetAsyncKeyState` through its own import table; the runner points that one
//! slot (in that module only) at [`key_state`], which reports the mod's stored
//! shortcut as held while Home is down. The game and other mods see nothing.
//! `OMEGA_MERITLINE_HOME=0` turns it off.

/// Meritline's modifier flags in its packed shortcut code.
const CTRL: usize = 0x100;
const SHIFT: usize = 0x200;
const ALT: usize = 0x400;
/// Meritline's own default: Ctrl + Shift + F8.
const DEFAULT_SHORTCUT: usize = CTRL | SHIFT | 0x77;
const VK_HOME: i32 = 0x24;

/// The shortcut stored in Meritline's `PreferencesV6` value (24 bytes), or
/// `None` when it is not a current, sane record.
fn stored_shortcut(bytes: &[u8]) -> Option<usize> {
    let head = u64::from_le_bytes(bytes.get(..8)?.try_into().ok()?);
    let nav = u64::from_le_bytes(bytes.get(16..24)?.try_into().ok()?);
    if head >> 56 != 0x4f || nav >> 48 != 0x4f07 {
        return None;
    }
    let code = ((head >> 13) & 0x7ff) as usize;
    (code & 0xff != 0).then_some(code)
}

/// Whether `vk` reads as held when Home stands in for `shortcut`: its key and
/// its modifiers are down, the other modifiers are up.
fn home_answer(vk: i32, shortcut: usize) -> Option<bool> {
    let modifier = |flag: usize| Some(shortcut & flag != 0);
    match vk {
        0x11 | 0xA2 | 0xA3 => modifier(CTRL),
        0x10 | 0xA0 | 0xA1 => modifier(SHIFT),
        0x12 | 0xA4 | 0xA5 => modifier(ALT),
        _ if vk == (shortcut & 0xff) as i32 => Some(true),
        _ => None,
    }
}

/// The 11-bit shortcut field Meritline packs at bit 13.
#[cfg(test)]
fn pack(code: usize) -> [u8; 24] {
    let mut b = [0u8; 24];
    b[..8].copy_from_slice(&(0x4f00_0000_0000_0000u64 | (code as u64) << 13).to_le_bytes());
    b[16..].copy_from_slice(&0x4f07_0000_0000_0000u64.to_le_bytes());
    b
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
    use std::time::{Duration, Instant};
    use std::sync::Mutex;

    static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
    static SHORTCUT: AtomicUsize = AtomicUsize::new(DEFAULT_SHORTCUT);
    static DONE: AtomicBool = AtomicBool::new(false);
    static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    static NEXT: Mutex<Option<Instant>> = Mutex::new(None);

    fn original(vk: i32) -> i16 {
        let f = ORIGINAL.load(Relaxed);
        if f == 0 {
            return 0;
        }
        // SAFETY: the import slot's own `GetAsyncKeyState`.
        let f: unsafe extern "system" fn(i32) -> i16 = unsafe { std::mem::transmute(f) };
        unsafe { f(vk) }
    }

    unsafe extern "system" fn key_state(vk: i32) -> i16 {
        let real = original(vk);
        if vk != VK_HOME && original(VK_HOME) as u16 & 0x8000 != 0 {
            match home_answer(vk, SHORTCUT.load(Relaxed)) {
                Some(true) => return real | i16::MIN,
                Some(false) => return 0,
                None => {}
            }
        }
        real
    }

    fn read_shortcut() -> usize {
        use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW};
        let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let mut data = [0u8; 24];
        let mut size = 24u32;
        // SAFETY: fixed buffer and its size.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                wide("Software\\Meritline").as_ptr(),
                wide("PreferencesV6").as_ptr(),
                RRF_RT_REG_BINARY,
                std::ptr::null_mut(),
                data.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if status == 0 && size == 24 { stored_shortcut(&data) } else { None }
            .unwrap_or(DEFAULT_SHORTCUT)
    }

    /// The `GetAsyncKeyState` import slot of the loaded module at `base`.
    ///
    /// # Safety
    /// `base` must be a mapped PE image.
    unsafe fn import_slot(base: usize) -> Option<*mut usize> {
        let rd32 = |at: usize| unsafe { std::ptr::read_unaligned((base + at) as *const u32) } as usize;
        let nt = rd32(0x3c);
        if rd32(nt) != 0x4550 {
            return None;
        }
        let imports = rd32(nt + 24 + 120);
        if imports == 0 {
            return None;
        }
        let cstr = |at: usize| unsafe { std::ffi::CStr::from_ptr((base + at) as *const _) }.to_bytes();
        let mut d = imports;
        loop {
            let (names, name, iat) = (rd32(d), rd32(d + 12), rd32(d + 16));
            if name == 0 {
                return None;
            }
            if cstr(name).eq_ignore_ascii_case(b"user32.dll") {
                let names = if names != 0 { names } else { iat };
                for i in 0.. {
                    // SAFETY: the thunk arrays end with a zero entry.
                    let e = unsafe { std::ptr::read_unaligned((base + names + i * 8) as *const u64) };
                    if e == 0 {
                        break;
                    }
                    if e >> 63 == 0 && cstr(e as usize + 2) == b"GetAsyncKeyState" {
                        return Some((base + iat + i * 8) as *mut usize);
                    }
                }
            }
            d += 20;
        }
    }

    /// Called once a frame from the keyboard sampler. Looks for the mod once
    /// a second (it may load late), patches its import once, then keeps the
    /// stored shortcut current.
    pub fn poll() {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};
        let now = Instant::now();
        {
            let mut next = NEXT.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if next.is_some_and(|t| now < t) {
                return;
            }
            *next = Some(now + Duration::from_secs(if DONE.load(Relaxed) { 2 } else { 1 }));
        }
        if DONE.load(Relaxed) {
            if ORIGINAL.load(Relaxed) != 0 {
                SHORTCUT.store(read_shortcut(), Relaxed);
            }
            return;
        }
        if *OFF.get_or_init(|| std::env::var("OMEGA_MERITLINE_HOME").is_ok_and(|v| v.trim() == "0")) {
            return;
        }
        let name: Vec<u16> = "Achievements.dll".encode_utf16().chain(Some(0)).collect();
        // SAFETY: plain module lookup.
        let base = unsafe { GetModuleHandleW(name.as_ptr()) } as usize;
        if base == 0 {
            return;
        }
        DONE.store(true, Relaxed);
        // SAFETY: a loaded module.
        let Some(slot) = (unsafe { import_slot(base) }) else {
            tracing::warn!("Meritline Home key: no GetAsyncKeyState import found");
            return;
        };
        SHORTCUT.store(read_shortcut(), Relaxed);
        let mut old = 0;
        // SAFETY: the slot is inside the mapped module.
        if unsafe { VirtualProtect(slot.cast(), 8, PAGE_READWRITE, &mut old) } == 0 {
            tracing::warn!("Meritline Home key: import slot not writable");
            return;
        }
        // SAFETY: writable now; the original is kept before the swap.
        unsafe {
            ORIGINAL.store(std::ptr::read_volatile(slot), Relaxed);
            std::ptr::write_volatile(slot, key_state as *const () as usize);
            VirtualProtect(slot.cast(), 8, old, &mut old);
        }
        tracing::info!("Meritline Home key: Home opens Meritline (OMEGA_MERITLINE_HOME=0 turns it off)");
    }
}

#[cfg(windows)]
pub use imp::poll;
#[cfg(not(windows))]
pub fn poll() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stored_shortcut_is_read_from_meritline_preferences() {
        assert_eq!(stored_shortcut(&pack(DEFAULT_SHORTCUT)), Some(DEFAULT_SHORTCUT));
        assert_eq!(stored_shortcut(&pack(CTRL | 0x7b)), Some(CTRL | 0x7b));
        assert_eq!(stored_shortcut(&pack(0x78)), Some(0x78));
        let mut old = pack(0x78);
        old[22] = 0x06;
        assert_eq!(stored_shortcut(&old), None, "older record");
        assert_eq!(stored_shortcut(&[0u8; 24]), None);
        assert_eq!(stored_shortcut(&[0u8; 8]), None);
    }

    #[test]
    fn home_holds_exactly_the_shortcut_chord() {
        let s = DEFAULT_SHORTCUT;
        assert_eq!(home_answer(0x77, s), Some(true));
        assert_eq!(home_answer(0x11, s), Some(true));
        assert_eq!(home_answer(0x10, s), Some(true));
        assert_eq!(home_answer(0x12, s), Some(false), "Alt stays up");
        assert_eq!(home_answer(0x41, s), None, "other keys read as they are");
        let bare = 0x78;
        assert_eq!(home_answer(0x78, bare), Some(true));
        assert_eq!(home_answer(0x11, bare), Some(false));
        assert_eq!(home_answer(0x10, bare), Some(false));
    }
}
