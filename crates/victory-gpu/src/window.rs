// HWND is an opaque window handle passed to Win32, never dereferenced here.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows_sys::Win32::UI::{
    Input::KeyboardAndMouse::{VK_F11, VK_RETURN},
    WindowsAndMessaging as wm,
};

/// The game's desktop window name.
pub const TITLE: &str = "Omega VI";

/// The NVIDIA runner's mouse look (`omega_kbm`, adapted from mandy) holds the mouse: no cursor over the
/// picture while it does.
pub static MOUSE_LOOK_HELD: AtomicBool = AtomicBool::new(false);

/// Set the caption and icons of the top-level window on its owning thread.
pub fn brand(hwnd: HWND) {
    const PNG: &[u8] = include_bytes!("../assets/omega.png");
    #[repr(align(4))]
    struct Aligned([u8; PNG.len()]);
    static IMAGE: Aligned = Aligned(*include_bytes!("../assets/omega.png"));
    static ICONS: OnceLock<[usize; 2]> = OnceLock::new();
    // SAFETY: a live window on its owner thread and a static, aligned PNG.
    unsafe {
        if wm::GetWindowLongW(hwnd, wm::GWL_STYLE) as u32 & wm::WS_CHILD != 0 {
            return;
        }
        let title: Vec<u16> = TITLE.encode_utf16().chain([0]).collect();
        wm::SetWindowTextW(hwnd, title.as_ptr());
        // The same handles are shared by the windows for the process lifetime.
        let icons = ICONS.get_or_init(|| {
            [
                (wm::SM_CXSMICON, wm::SM_CYSMICON),
                (wm::SM_CXICON, wm::SM_CYICON),
            ]
            .map(|(width, height)| {
                wm::CreateIconFromResourceEx(
                    IMAGE.0.as_ptr(),
                    PNG.len() as u32,
                    1,
                    0x0003_0000,
                    wm::GetSystemMetrics(width),
                    wm::GetSystemMetrics(height),
                    0,
                ) as usize
            })
        });
        for (size, icon) in [wm::ICON_SMALL, wm::ICON_BIG].into_iter().zip(icons) {
            if *icon != 0 {
                wm::SendMessageW(hwnd, wm::WM_SETICON, size as usize, *icon as isize);
            }
        }
    }
}

struct Windowed {
    style: u32,
    extended_style: u32,
    placement: wm::WINDOWPLACEMENT,
}

thread_local! {
    static WINDOWED: RefCell<HashMap<usize, Windowed>> = RefCell::new(HashMap::new());
}

const SET_FULLSCREEN: u32 = wm::WM_APP + 0x4f;
static FULLSCREEN_SHORTCUT: AtomicU8 = AtomicU8::new(0);

/// The latest change made with a shortcut, for the NVIDIA runner's F1 menu.
pub fn take_fullscreen_shortcut() -> Option<bool> {
    match FULLSCREEN_SHORTCUT.swap(0, Ordering::Relaxed) {
        1 => Some(false),
        2 => Some(true),
        _ => None,
    }
}

/// Queue a borderless mode change on the window's owner thread.
pub fn request_fullscreen(hwnd: HWND, enabled: bool) -> bool {
    // SAFETY: the message carries only a boolean and does not borrow memory.
    unsafe { wm::PostMessageW(hwnd, SET_FULLSCREEN, usize::from(enabled), 0) != 0 }
}

pub fn handle_fullscreen_message(hwnd: HWND, message: u32, state: WPARAM) -> bool {
    if message == wm::WM_NCDESTROY {
        WINDOWED.with(|windows| windows.borrow_mut().remove(&(hwnd as usize)));
    }
    if message == SET_FULLSCREEN {
        set_fullscreen(hwnd, state != 0);
        return true;
    }
    if message == wm::WM_SETCURSOR && MOUSE_LOOK_HELD.load(Ordering::Relaxed) {
        // SAFETY: a null cursor hides it while it is over this window.
        unsafe { wm::SetCursor(std::ptr::null_mut()) };
        return true;
    }
    false
}

fn fullscreen_key(message: u32, key: WPARAM, f11: bool) -> bool {
    f11 && key == usize::from(VK_F11) && matches!(message, wm::WM_KEYDOWN | wm::WM_KEYUP)
}

fn is_alt_enter(message: u32, key: WPARAM, flags: LPARAM) -> bool {
    key == usize::from(VK_RETURN)
        && flags & (1 << 29) != 0
        && matches!(message, wm::WM_SYSKEYDOWN | wm::WM_SYSKEYUP | wm::WM_SYSCHAR)
}

/// Handle F11 on the window's own thread. Borderless mode keeps the
/// swap chain windowed while Windows scales the picture to the monitor.
pub fn handle_message(hwnd: HWND, message: u32, key: WPARAM, flags: LPARAM) -> bool {
    if handle_fullscreen_message(hwnd, message, key) {
        return true;
    }
    // Eat Alt+Enter before the title or the default window procedure sees it.
    if is_alt_enter(message, key, flags) {
        return true;
    }
    static F11: OnceLock<bool> = OnceLock::new();
    let f11 = *F11.get_or_init(|| {
        std::env::var_os("VICTORY_F11_FULLSCREEN").is_none_or(|value| value != "0")
    });
    if !fullscreen_key(message, key, f11) {
        return false;
    }
    if message == wm::WM_KEYDOWN && flags & (1 << 30) == 0 {
        let enabled = || WINDOWED.with(|windows| windows.borrow().contains_key(&(hwnd as usize)));
        let before = enabled();
        set_fullscreen(hwnd, !before);
        let after = enabled();
        if after != before {
            FULLSCREEN_SHORTCUT.store(if after { 2 } else { 1 }, Ordering::Relaxed);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_f11_can_toggle_fullscreen() {
        let f11 = usize::from(VK_F11);
        let enter = usize::from(VK_RETURN);
        assert!(fullscreen_key(wm::WM_KEYDOWN, f11, true));
        assert!(fullscreen_key(wm::WM_KEYUP, f11, true));
        assert!(!fullscreen_key(wm::WM_KEYDOWN, f11, false));
        for message in [wm::WM_SYSKEYDOWN, wm::WM_SYSKEYUP, wm::WM_SYSCHAR] {
            assert!(!fullscreen_key(message, enter, true));
            assert!(is_alt_enter(message, enter, 1 << 29));
        }
        assert!(!is_alt_enter(wm::WM_KEYDOWN, enter, 0));
        assert!(!fullscreen_key(wm::WM_KEYDOWN, enter, true));
    }
}

/// Apply borderless mode from the window's owner thread.
pub fn set_fullscreen(hwnd: HWND, enabled: bool) {
    let window = hwnd as usize;
    let is_fullscreen = WINDOWED.with(|windows| windows.borrow().contains_key(&window));
    if is_fullscreen == enabled {
        return;
    }
    // SAFETY: the caller is handling a message for this window and all
    // placement and monitor information is read into local structures.
    unsafe {
        let style = wm::GetWindowLongW(hwnd, wm::GWL_STYLE) as u32;
        if style & wm::WS_CHILD != 0 {
            return;
        }
        if !enabled {
            let Some(saved) = WINDOWED.with(|windows| windows.borrow_mut().remove(&window)) else {
                return;
            };
            wm::SetWindowLongW(hwnd, wm::GWL_STYLE, saved.style as i32);
            wm::SetWindowLongW(hwnd, wm::GWL_EXSTYLE, saved.extended_style as i32);
            wm::SetWindowPlacement(hwnd, &saved.placement);
            wm::SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                0,
                0,
                wm::SWP_FRAMECHANGED
                    | wm::SWP_NOZORDER
                    | wm::SWP_NOACTIVATE
                    | wm::SWP_NOMOVE
                    | wm::SWP_NOSIZE,
            );
            return;
        }

        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..std::mem::zeroed()
        };
        let mut placement = wm::WINDOWPLACEMENT {
            length: size_of::<wm::WINDOWPLACEMENT>() as u32,
            ..std::mem::zeroed()
        };
        if GetMonitorInfoW(monitor, &mut info) == 0
            || wm::GetWindowPlacement(hwnd, &mut placement) == 0
        {
            return;
        }
        let extended_style = wm::GetWindowLongW(hwnd, wm::GWL_EXSTYLE) as u32;
        WINDOWED.with(|windows| {
            windows.borrow_mut().insert(
                window,
                Windowed {
                    style,
                    extended_style,
                    placement,
                },
            )
        });
        // Keep the taskbar's minimize/restore command available in borderless mode.
        let frame = wm::WS_CAPTION | wm::WS_THICKFRAME | wm::WS_MAXIMIZEBOX | wm::WS_MAXIMIZE;
        let borderless = style & !frame | wm::WS_POPUP;
        wm::SetWindowLongW(hwnd, wm::GWL_STYLE, borderless as i32);
        let edges = wm::WS_EX_CLIENTEDGE
            | wm::WS_EX_WINDOWEDGE
            | wm::WS_EX_DLGMODALFRAME
            | wm::WS_EX_STATICEDGE;
        wm::SetWindowLongW(hwnd, wm::GWL_EXSTYLE, (extended_style & !edges) as i32);
        let area = info.rcMonitor;
        let (width, height) = std::env::var("VICTORY_FULLSCREEN_RES")
            .ok()
            .and_then(|value| {
                let (width, height) = value.trim().split_once(['x', 'X'])?;
                let (width, height) = (
                    width.trim().parse::<i32>().ok()?,
                    height.trim().parse::<i32>().ok()?,
                );
                (width > 0 && height > 0).then_some((width, height))
            })
            .unwrap_or((area.right - area.left, area.bottom - area.top));
        wm::SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            area.left,
            area.top,
            width,
            height,
            wm::SWP_FRAMECHANGED | wm::SWP_NOZORDER | wm::SWP_NOACTIVATE,
        );
    }
}
