//! Omega: DLSS frame generation without the driver's hardware flip metering.
//!
//! On RTX 50 cards Streamline hands the spacing of generated frames to the
//! driver (`NvAPI_D3D12_SetFlipConfig`). The game crashed twice with an access
//! violation in driver 621.47 on the frame generation pacer's thread, inside a
//! present. Answering "no such function" for that one NVAPI call leaves
//! Streamline to space the frames itself. Not shown to stop the crash.
//! `LARP_FLIP_METERING=1` leaves the driver's metering on.

use std::ffi::{CStr, c_void};
use std::sync::atomic::{AtomicUsize, Ordering};

/// `NvAPI_D3D12_SetFlipConfig`, by its number for `nvapi_QueryInterface`.
const SET_FLIP_CONFIG: u32 = 0xF314_8C42;
/// `mov [rsp+8], rbx`, the whole first instruction of `nvapi_QueryInterface`
/// in driver 621.47. Another driver's other bytes are refused, not patched.
const FIRST_INSTRUCTION: [u8; 5] = [0x48, 0x89, 0x5C, 0x24, 0x08];
/// `LOAD_LIBRARY_SEARCH_SYSTEM32`.
const SYSTEM32_ONLY: u32 = 0x800;

type Query = extern "system" fn(u32) -> *const c_void;

static ORIGINAL: AtomicUsize = AtomicUsize::new(0);

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> usize;
}

extern "system" fn query(id: u32) -> *const c_void {
    if id == SET_FLIP_CONFIG {
        return std::ptr::null();
    }
    // SAFETY: the detour stores the function as it was before this can be
    // reached.
    let original: Query = unsafe { std::mem::transmute(ORIGINAL.load(Ordering::Acquire)) };
    original(id)
}

fn export(module: *mut c_void, name: &CStr) -> Option<usize> {
    // SAFETY: a loaded module and a terminated name.
    let found = unsafe { GetProcAddress(module, name.as_ptr().cast()) };
    (found != 0).then_some(found)
}

/// The driver's `nvapi_QueryInterface`.
fn query_interface() -> Option<usize> {
    let name: Vec<u16> = "nvapi64.dll\0".encode_utf16().collect();
    // SAFETY: a terminated name, looked for in System32 only.
    let module = unsafe { LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), SYSTEM32_ONLY) };
    (!module.is_null()).then(|| export(module, c"nvapi_QueryInterface")).flatten()
}

/// Call once, before anything sets Streamline up.
pub(crate) fn turn_off_unless_asked() {
    if std::env::var("LARP_FLIP_METERING").is_ok_and(|v| v.trim() == "1") {
        tracing::info!("flip metering: left to the driver (LARP_FLIP_METERING=1)");
        return;
    }
    let Some(target) = query_interface() else {
        // No NVIDIA driver: nothing meters flips.
        return;
    };
    // SAFETY: the start of an exported function whose first five bytes are
    // one instruction without a relative operand (compared before anything is
    // written); the hook has its signature and lives as long as the process.
    // Nothing of ours has called NVAPI yet.
    match unsafe { larp_loader::detour(target, &FIRST_INSTRUCTION, &[], query as *const () as usize, &ORIGINAL) } {
        Ok(()) => tracing::info!("flip metering: off; frame generation spaces its own frames"),
        Err(error) => tracing::warn!(%error, "flip metering: could not be turned off; left to the driver"),
    }
}

#[test]
fn only_the_flip_config_function_is_hidden() {
    let Some(target) = query_interface() else { return };
    // SAFETY: the driver's function, of this signature.
    let ask: Query = unsafe { std::mem::transmute(target) };
    // NvAPI_Initialize, then the flip config function, before the hook.
    let initialize = ask(0x0150_E828);
    let flip = ask(SET_FLIP_CONFIG);
    turn_off_unless_asked();
    assert_ne!(ORIGINAL.load(Ordering::Acquire), 0, "the hook was refused on this driver");
    assert_eq!(ask(0x0150_E828), initialize);
    assert!(ask(SET_FLIP_CONFIG).is_null());
    println!("flip config before the hook: {flip:?}");
}
