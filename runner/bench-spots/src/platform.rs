use std::ffi::c_void;
use std::mem::size_of_val;
use std::ptr;

type Handle = *mut c_void;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLocalTime(time: *mut [u16; 8]);
    fn GlobalAlloc(flags: u32, bytes: usize) -> Handle;
    fn GlobalFree(memory: Handle) -> Handle;
    fn GlobalLock(memory: Handle) -> Handle;
    fn GlobalUnlock(memory: Handle) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetForegroundWindow() -> Handle;
    fn GetWindowThreadProcessId(window: Handle, process: *mut u32) -> u32;
    fn OpenClipboard(owner: Handle) -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, memory: Handle) -> Handle;
    fn CloseClipboard() -> i32;
}

pub fn timestamp() -> String {
    let mut time = [0; 8];
    // SAFETY: SYSTEMTIME consists of these eight WORDs in order.
    unsafe { GetLocalTime(&mut time) };
    let [year, month, _, day, hour, minute, second, _] = time;
    format!("spot-{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}")
}

/// Use the game window as the clipboard owner. A busy clipboard never delays a save.
pub fn copy(text: &str) -> bool {
    const GMEM_MOVEABLE: u32 = 2;
    const CF_UNICODETEXT: u32 = 13;
    let data: Vec<_> = text.encode_utf16().chain([0]).collect();
    // SAFETY: inspect the foreground handle before borrowing it. Copy a terminated
    // string into locked movable memory. Only a successful SetClipboardData takes it.
    unsafe {
        let owner = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(owner, &mut pid);
        if pid != std::process::id() {
            return false;
        }
        let memory = GlobalAlloc(GMEM_MOVEABLE, size_of_val(data.as_slice()));
        if memory.is_null() {
            return false;
        }
        let dest = GlobalLock(memory);
        let mut copied = false;
        if !dest.is_null() {
            ptr::copy_nonoverlapping(data.as_ptr(), dest.cast(), data.len());
            GlobalUnlock(memory);
            if OpenClipboard(owner) != 0 {
                copied =
                    EmptyClipboard() != 0 && !SetClipboardData(CF_UNICODETEXT, memory).is_null();
                CloseClipboard();
            }
        }
        if !copied {
            GlobalFree(memory);
        }
        copied
    }
}
