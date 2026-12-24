//! Keeps a controls mod (`omega_input.dll`, or a hand-installed
//! `native_input.dll`) from reading input while one
//! of our menus has it. The mod reads the keyboard and mouse itself and feeds
//! the game directly, past the input the menus hold back. While blocked, its
//! imports of `GetForegroundWindow`, `GetAsyncKeyState` and `GetRawInputData`
//! answer as for a background window with no key down and no mouse motion. The
//! window answer is what stops clicks: the mod takes those from window
//! messages, and feeds them only while it thinks the game is in front. A key
//! that closes a menu stays unread until it is let go; every other key counts
//! at once.

use std::ffi::{CStr, c_void};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows_sys::Win32::UI::Input::{GetRawInputData, HRAWINPUT};
use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

static BLOCKED: AtomicBool = AtomicBool::new(false);
/// The keys that close a menu: left click, Enter, Escape, Space, F10.
const CLOSING: [i32; 5] = [0x01, 0x0d, 0x1b, 0x20, 0x79];
/// Which of them (a bit per virtual key) were down when the menu closed.
static SWALLOWED: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

fn swallow(key: i32) {
    SWALLOWED[(key >> 6) as usize & 3].fetch_or(1 << (key & 63), Ordering::Relaxed);
}

/// What the mod reads for a key that is really `state`.
fn mods_view(key: i32, state: i16) -> i16 {
    let (word, bit) = (&SWALLOWED[(key >> 6) as usize & 3], 1u64 << (key & 63));
    if word.load(Ordering::Relaxed) & bit == 0 {
        return state;
    }
    if state < 0 {
        return 0;
    }
    word.fetch_and(!bit, Ordering::Relaxed);
    state
}

unsafe extern "system" fn foreground_window() -> HWND {
    if BLOCKED.load(Ordering::Relaxed) {
        return std::ptr::null_mut();
    }
    // SAFETY: a plain query.
    unsafe { GetForegroundWindow() }
}

unsafe extern "system" fn async_key_state(key: i32) -> i16 {
    if BLOCKED.load(Ordering::Relaxed) {
        return 0;
    }
    // SAFETY: a plain query.
    mods_view(key, unsafe { GetAsyncKeyState(key) })
}

unsafe extern "system" fn raw_input_data(input: HRAWINPUT, command: u32, data: *mut c_void, size: *mut u32, header: u32) -> u32 {
    if BLOCKED.load(Ordering::Relaxed) {
        // Nothing read: the mod takes no motion from it.
        return 0;
    }
    // SAFETY: the caller's own arguments.
    unsafe { GetRawInputData(input, command, data, size, header) }
}

/// Whether the native keys (or a hand-installed controls mod) are in the process.
pub(crate) fn loaded() -> bool {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    // SAFETY: plain queries with static, NUL-terminated names.
    unsafe {
        !GetModuleHandleW(windows_sys::w!("omega_input.dll")).is_null() || !GetModuleHandleW(windows_sys::w!("native_input.dll")).is_null()
    }
}

/// Called every poll. `menu` is whether a menu of ours has the input.
pub(crate) fn update(menu: bool) {
    static HOOKED: OnceLock<bool> = OnceLock::new();
    if menu && HOOKED.get().is_none() {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        // SAFETY: a plain query with a static, NUL-terminated name.
        let mut module = unsafe { GetModuleHandleW(windows_sys::w!("omega_input.dll")) };
        if module.is_null() {
            // SAFETY: as above.
            module = unsafe { GetModuleHandleW(windows_sys::w!("native_input.dll")) };
        }
        if !module.is_null() {
            // SAFETY: a loaded module, which the mod pins for the process.
            HOOKED.get_or_init(|| unsafe { hook(module.cast()) });
        }
    }
    if HOOKED.get() != Some(&true) {
        return;
    }
    if !menu && BLOCKED.load(Ordering::Relaxed) {
        // The key or button that closed the menu is not the game's.
        // SAFETY: plain queries.
        CLOSING.into_iter().filter(|&key| unsafe { GetAsyncKeyState(key) } < 0).for_each(swallow);
    }
    if BLOCKED.swap(menu, Ordering::Relaxed) != menu {
        tracing::info!(blocked = menu, "controls mod: input");
    }
}

/// Points the imports of `module` at the functions above.
///
/// # Safety
/// `module` is the base of a loaded 64-bit PE image.
unsafe fn hook(module: *mut u8) -> bool {
    let swaps: [(&CStr, usize); 3] = [
        (c"GetForegroundWindow", foreground_window as *const () as usize),
        (c"GetAsyncKeyState", async_key_state as *const () as usize),
        (c"GetRawInputData", raw_input_data as *const () as usize),
    ];
    let mut done = true;
    for (name, to) in swaps {
        // SAFETY: by the caller.
        match unsafe { import_slot(module, name) } {
            // SAFETY: a slot of that image's import address table.
            Some(slot) => done &= unsafe { write_slot(slot, to) },
            None => done = false,
        }
    }
    if done {
        tracing::info!("controls mod: its input is held back while a menu is open");
    } else {
        tracing::warn!("controls mod: could not hold back its input; keys may reach the game behind a menu");
    }
    // One that was swapped still obeys `BLOCKED`.
    true
}

/// The import address table entry for `user32.dll`'s `function`.
///
/// # Safety
/// `module` is the base of a mapped 64-bit PE image.
unsafe fn import_slot(module: *const u8, function: &CStr) -> Option<*mut usize> {
    // SAFETY: the offsets are the PE format's, inside the mapped image.
    unsafe {
        let u32_at = |offset: usize| module.add(offset).cast::<u32>().read_unaligned() as usize;
        let optional = u32_at(0x3c) + 24;
        let mut descriptor = u32_at(optional + 112 + 8);
        if descriptor == 0 {
            return None;
        }
        loop {
            let (names, dll, slots) = (u32_at(descriptor), u32_at(descriptor + 12), u32_at(descriptor + 16));
            if dll == 0 {
                return None;
            }
            descriptor += 20;
            let dll = CStr::from_ptr(module.add(dll).cast()).to_bytes();
            if !dll.eq_ignore_ascii_case(b"user32.dll") || names == 0 {
                continue;
            }
            for index in 0.. {
                let entry = module.add(names + index * 8).cast::<u64>().read_unaligned();
                if entry == 0 {
                    break;
                }
                // The high bit marks an import by ordinal, with no name.
                if entry >> 63 == 0 && CStr::from_ptr(module.add(entry as usize + 2).cast()) == function {
                    return Some(module.add(slots + index * 8).cast_mut().cast());
                }
            }
        }
    }
}

/// # Safety
/// `slot` is a mapped, aligned pointer-sized import entry.
unsafe fn write_slot(slot: *mut usize, value: usize) -> bool {
    use std::sync::atomic::AtomicUsize;
    use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};
    let mut old = 0;
    // SAFETY: the page of the entry, restored below; other threads may be
    // calling through it, so it is stored in one piece.
    unsafe {
        if VirtualProtect(slot.cast::<c_void>(), size_of::<usize>(), PAGE_READWRITE, &mut old) == 0 {
            return false;
        }
        AtomicUsize::from_ptr(slot).store(value, Ordering::SeqCst);
        VirtualProtect(slot.cast::<c_void>(), size_of::<usize>(), old, &mut old);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_held_as_the_menu_closed_waits_for_its_release_and_others_do_not() {
        swallow(0x0d);
        assert_eq!(mods_view(0x0d, i16::MIN), 0);
        assert_eq!(mods_view(0x57, i16::MIN), i16::MIN);
        assert_eq!(mods_view(0x0d, 0), 0);
        assert_eq!(mods_view(0x0d, i16::MIN), i16::MIN);
    }

    /// This test binary imports the function itself, so it stands in for the mod.
    #[test]
    fn a_hooked_import_answers_nothing_held_while_blocked() {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        // SAFETY: the running executable.
        let exe: *mut u8 = unsafe { GetModuleHandleW(std::ptr::null()) }.cast();
        // SAFETY: a plain query through the import under test.
        assert!(unsafe { GetAsyncKeyState(0x07) } >= 0);
        // SAFETY: the loaded executable's own import table.
        let slot = unsafe { import_slot(exe, c"GetAsyncKeyState") }.expect("imported");
        // SAFETY: that entry, put back below.
        unsafe {
            let real = slot.read();
            assert!(write_slot(slot, async_key_state as *const () as usize));
            assert_eq!(slot.read(), async_key_state as *const () as usize);
            assert!(write_slot(slot, real));
            assert!(import_slot(exe, c"NoSuchFunction").is_none());
        }
    }
}
