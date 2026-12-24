//! The launcher's input as ours (`crate::standalone`): its one gamepad and its keyboard, read
//! through the `IGameInput` its own `GameInputCreate` gives. The launcher goes on reading SDL,
//! XInput or HID and keeps its menu's keys and its rumble.
//!
//! Two things it does with no mouse and keyboard mode on have to be undone or noticed here:
//! - its fixed keyboard table ([`super::fallback`]) presses pad buttons from keys until a real pad
//!   has been used: those presses are taken out again ([`strip`]);
//! - while a menu of the runner has the input, the runner holds back this DLL's reads itself.

use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

use super::{FALLBACK_BUTTONS, GAMEPAD_KIND, KEYBOARD_KIND, KeyState, PadState, Rumbler, Source, fallback};

type Create = unsafe extern "system" fn(*mut *mut c_void) -> i32;

static CREATE: AtomicUsize = AtomicUsize::new(0);
/// The launcher's `IGameInput`; it lives as long as the process.
static INPUT: AtomicUsize = AtomicUsize::new(0);
/// The launcher's gamepad, for the rumble.
static PAD_DEVICE: AtomicUsize = AtomicUsize::new(0);
/// The launcher's own menu, or its wait for pipelines, has the input.
static TAKEN: AtomicBool = AtomicBool::new(false);

/// `create`: the address the launcher bound the title's `GameInputCreate` import to.
///
/// # Safety
/// It is that function.
pub unsafe fn set_create(create: usize) {
    CREATE.store(create, Relaxed);
}

/// Makes the launcher's input object and a reading now, right after the title's import was taken:
/// their methods are copied before another mod that took the launcher's `GameInputCreate` too can
/// put a wrapper in them ([`Methods`]; the reading's table is wrapped at the first one seen).
pub fn copy_methods() {
    let _ = input();
    drop(current(GAMEPAD_KIND));
}

/// Whether the launcher holds the input back.
pub(super) fn taken() -> bool {
    TAKEN.load(Relaxed)
}

/// Method `slot` (a byte offset) of the COM object at `object`.
///
/// # Safety
/// `object` is a live COM object whose table has that slot, of type `F`.
unsafe fn method<F: Copy>(object: usize, slot: usize) -> F {
    // SAFETY: the caller's object and slot; `F` is a function pointer.
    unsafe {
        let table = *(object as *const usize);
        std::mem::transmute_copy(&*((table + slot) as *const usize))
    }
}

/// The launcher's methods as its tables held them when we first met them, called from those
/// copies. Another mod that took the title's import before ours went in (PandaMart wraps the
/// readings' `GetGamepadState`) has its wrappers in the launcher's tables, and ours are read on the
/// hub's own thread: a wrapper that runs the title's code from there can crash it (PandaMart #20,
/// controls #14). Such a mod wants what the title reads, which it gets when it wraps ours.
struct Methods {
    table: usize,
    slots: Box<[usize]>,
}

/// `IGameInput` up to `GetCurrentReading` (0x20).
static INPUT_METHODS: OnceLock<Methods> = OnceLock::new();
/// `IGameInputReading` up to `GetGamepadState` (0xb0).
static READING_METHODS: OnceLock<Methods> = OnceLock::new();

impl Methods {
    /// Copies the first `count` slots of `object`'s table, and says once in the log if any of
    /// them is already outside the launcher's module (some other mod's wrapper).
    fn copy(object: usize, count: usize, what: &str) -> Self {
        // SAFETY: a live COM object whose table has `count` slots.
        let (table, slots) = unsafe {
            let table = *(object as *const usize);
            (table, std::slice::from_raw_parts(table as *const usize, count).into())
        };
        let methods = Self { table, slots };
        let home = module_of(CREATE.load(Relaxed));
        for (i, &f) in methods.slots.iter().enumerate() {
            if home != 0 && module_of(f) != home {
                tracing::warn!(
                    "the launcher's {what} method {:#x} is already another module's ({f:#x}): a mod took its input before ours went in; it may not see the mouse's presses",
                    i * 8
                );
                break;
            }
        }
        methods
    }

    /// Method `slot` (a byte offset) as copied, if `object` has the copied table.
    ///
    /// # Safety
    /// `object`'s slot is of type `F`.
    unsafe fn get<F: Copy>(&self, object: usize, slot: usize) -> F {
        // SAFETY: a live COM object.
        let table = unsafe { *(object as *const usize) };
        let f = if table == self.table && slot / 8 < self.slots.len() {
            self.slots[slot / 8]
        } else {
            // SAFETY: the caller's object and slot.
            unsafe { *((table + slot) as *const usize) }
        };
        // SAFETY: `F` is a function pointer of the slot's type.
        unsafe { std::mem::transmute_copy(&f) }
    }
}

/// The base of the module `address` is in, 0 if none.
fn module_of(address: usize) -> usize {
    use windows_sys::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleHandleExW,
    };
    let mut module = std::ptr::null_mut();
    // SAFETY: an address only looked up; the count of the module is not changed.
    let ok = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            address as *const u16,
            &mut module,
        )
    };
    if ok == 0 { 0 } else { module as usize }
}

/// Method `slot` of a reading of the launcher's, from the copy of its table.
///
/// # Safety
/// As [`method`].
unsafe fn reading_method<F: Copy>(reading: usize, slot: usize) -> F {
    let methods = READING_METHODS.get_or_init(|| Methods::copy(reading, 0xb0 / 8 + 1, "reading"));
    // SAFETY: the caller's.
    unsafe { methods.get(reading, slot) }
}

/// The launcher's input object, made on the first call.
fn input() -> Option<usize> {
    let made = INPUT.load(Relaxed);
    if made != 0 {
        return Some(made);
    }
    let create = CREATE.load(Relaxed);
    if create == 0 {
        return None;
    }
    // SAFETY: [`set_create`]'s promise.
    let create: Create = unsafe { std::mem::transmute(create) };
    let mut out = std::ptr::null_mut();
    // SAFETY: room for the pointer.
    let hr = unsafe { create(&mut out) };
    if hr < 0 || out.is_null() {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| tracing::error!("launcher's GameInputCreate failed: {hr:#x}"));
        return None;
    }
    INPUT_METHODS.get_or_init(|| Methods::copy(out as usize, 0x20 / 8 + 1, "input"));
    INPUT.store(out as usize, Relaxed);
    Some(out as usize)
}

/// A reading of the launcher's, given back when dropped.
struct Reading(usize);

impl Drop for Reading {
    fn drop(&mut self) {
        // SAFETY: the reference `current` was given; slot 0x10 is Release.
        unsafe { reading_method::<unsafe extern "system" fn(usize) -> u32>(self.0, 0x10)(self.0) };
    }
}

fn current(kind: u32) -> Option<Reading> {
    let input = input()?;
    let mut out = 0usize;
    // SAFETY: slot 0x20 is GetCurrentReading(kind, device, out), any device.
    let hr = unsafe {
        let get: unsafe extern "system" fn(usize, u32, *const c_void, *mut usize) -> i32 = match INPUT_METHODS.get() {
            Some(methods) => methods.get(input, 0x20),
            None => method(input, 0x20),
        };
        get(
            input,
            kind,
            std::ptr::null(),
            &mut out,
        )
    };
    (hr >= 0 && out != 0).then_some(Reading(out))
}

fn pad_now() -> Option<PadState> {
    let reading = current(GAMEPAD_KIND)?;
    if PAD_DEVICE.load(Relaxed) == 0 {
        let mut device = 0usize;
        // SAFETY: slot 0x30 is GetDevice(out).
        unsafe { reading_method::<unsafe extern "system" fn(usize, *mut usize)>(reading.0, 0x30)(reading.0, &mut device) };
        PAD_DEVICE.store(device, Relaxed);
    }
    let mut state = PadState::default();
    // SAFETY: slot 0xb0 is GetGamepadState(out), 28 bytes.
    let ok = unsafe { reading_method::<unsafe extern "system" fn(usize, *mut PadState) -> bool>(reading.0, 0xb0)(reading.0, &mut state) };
    ok.then_some(state)
}

fn keys_now() -> Option<Vec<KeyState>> {
    let reading = current(KEYBOARD_KIND)?;
    // SAFETY: slot 0x70 is GetKeyCount, 0x78 GetKeyState(count, out).
    unsafe {
        let count = reading_method::<unsafe extern "system" fn(usize) -> u32>(reading.0, 0x70)(reading.0).min(256);
        let mut keys = vec![KeyState::default(); count as usize];
        let got = reading_method::<unsafe extern "system" fn(usize, u32, *mut KeyState) -> u32>(reading.0, 0x78)(reading.0, count, keys.as_mut_ptr());
        keys.truncate(got as usize);
        Some(keys)
    }
}

/// The title's motor levels, passed on as it gave them.
pub(super) fn rumble(params: *const [f32; 4]) {
    let device = PAD_DEVICE.load(Relaxed);
    if device != 0 {
        // SAFETY: the launcher's gamepad (never freed); slot 0x50 is SetRumbleState.
        unsafe { method::<unsafe extern "system" fn(usize, *const [f32; 4])>(device, 0x50)(device, params) };
    }
}

/// Takes the keys' presses of the launcher's fixed table out of `pad`: every button, trigger and
/// stick axis a key in `recent` drives there.
fn strip(mut pad: PadState, recent: &[KeyState]) -> PadState {
    let typed = fallback(recent);
    pad.buttons &= !typed.buttons;
    // Both keys of an axis held give 0 in the table: look at the keys themselves.
    let any = |vks: [u8; 2]| recent.iter().any(|k| vks.contains(&k.virtual_key));
    for (value, vks) in [
        (&mut pad.left_trigger, [b'Z'; 2]),
        (&mut pad.right_trigger, [b'C'; 2]),
        (&mut pad.left_x, [b'A', b'D']),
        (&mut pad.left_y, [b'W', b'S']),
        (&mut pad.right_x, [b'J', b'L']),
        (&mut pad.right_y, [b'I', b'K']),
    ] {
        if any(vks) {
            *value = 0.0;
        }
    }
    pad
}

/// A key press of the launcher's table stays in its pad reading up to this long after the key.
const KEY_TAIL: Duration = Duration::from_millis(100);

#[derive(Default)]
pub(super) struct Launcher {
    keys: Vec<KeyState>,
    /// The keys seen lately, each with when it was last down.
    recent: Vec<(KeyState, Instant)>,
    /// A real pad has been used, so the launcher's table is off.
    real: bool,
}

impl Launcher {
    fn refresh(&mut self) {
        let front = super::host::focused();
        let down: Vec<u8> = if front {
            // SAFETY: plain queries.
            (0x08..=0xFE_u8).filter(|&vk| unsafe { GetAsyncKeyState(i32::from(vk)) } < 0).collect()
        } else {
            Vec::new()
        };
        self.keys = keys_now().unwrap_or_default();
        let now = Instant::now();
        // The table's keys, as held and as the launcher gives them.
        let table = |vk: u8| b"ZCWASDIJKL".contains(&vk) || FALLBACK_BUTTONS.iter().any(|b| b.0 == vk);
        let given = self.keys.iter().map(|k| k.virtual_key);
        for vk in down.into_iter().chain(given).filter(|&vk| table(vk)) {
            self.recent.retain(|(k, _)| k.virtual_key != vk);
            self.recent.push((KeyState { virtual_key: vk, ..Default::default() }, now));
        }
        self.recent.retain(|(_, at)| now.duration_since(*at) < KEY_TAIL);
    }
}

impl Source for Launcher {
    fn pad(&mut self, slot: usize) -> Option<(PadState, u32)> {
        if slot != 0 {
            return None;
        }
        self.refresh();
        let pad = pad_now()?;
        if self.real {
            return Some((pad, 0));
        }
        if pad.pressed() && self.recent.is_empty() {
            tracing::info!("a controller is in use");
            self.real = true;
            return Some((pad, 0));
        }
        let recent: Vec<KeyState> = self.recent.iter().map(|r| r.0).collect();
        Some((strip(pad, &recent), 0))
    }

    fn keys(&mut self) -> Vec<KeyState> {
        std::mem::take(&mut self.keys)
    }

    fn rumbler(&self) -> Rumbler {
        // [`rumble`] passes the title's levels straight on.
        Box::new(|_, _| {})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(vk: u8) -> KeyState {
        KeyState { virtual_key: vk, ..Default::default() }
    }

    #[test]
    fn the_launchers_keyboard_table_is_taken_out_and_a_pad_is_not() {
        let keys = [key(b'W'), key(b'Z'), key(0x1B)];
        assert_eq!(strip(fallback(&keys), &keys), PadState::default());
        // Beside the keys, a pad's other buttons and stick stay.
        let mut pad = fallback(&keys);
        pad.buttons |= super::super::X;
        pad.right_x = 0.5;
        let left = strip(pad, &keys);
        assert_eq!((left.buttons, left.right_x, left.left_y), (super::super::X, 0.5, 0.0));
    }

    #[test]
    fn opposite_keys_do_not_leave_an_axis_behind() {
        // The pad reading is a poll behind: W alone there, W and S held now.
        let pad = fallback(&[key(b'W')]);
        assert_eq!(strip(pad, &[key(b'W'), key(b'S')]), PadState::default());
    }
}
