//! Kerosene's include/kerosene_addon.h, ABI 1.3 (MIT). The opaque callback
//! argument is the host's API pointer, valid until the add-on is shut down.
use std::ffi::{CStr, CString, c_char, c_void};
use std::mem::{offset_of, size_of};
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, OnceLock};

use crate::spot::{Spot, WEATHER, slug};
use crate::{game, platform, vicehook};

const UNSUPPORTED_ABI: i32 = 5;
const MINOR: u32 = 3;

#[repr(C)]
struct Info {
    size: u32,
    major: u32,
    minor: u32,
    flags: u32,
    id: [u8; 65],
    name: [u8; 97],
    version: [u8; 33],
}

#[unsafe(no_mangle)]
unsafe extern "C" fn kerosene_addon_info(out: *mut Info) -> i32 {
    if out.is_null() {
        return UNSUPPORTED_ABI;
    }
    fn field<const N: usize>(s: &str) -> [u8; N] {
        let mut data = [0; N];
        let n = s.len().min(N - 1);
        data[..n].copy_from_slice(&s.as_bytes()[..n]);
        data
    }
    let info = Info {
        size: size_of::<Info>() as u32,
        major: 1,
        minor: MINOR,
        flags: 0,
        id: field("omega.bench-spots"),
        name: field("Bench spots"),
        version: field(env!("CARGO_PKG_VERSION")),
    };
    // SAFETY: the caller provides writable space for KeroseneAddonInfoV1.
    unsafe { out.write(info) };
    0
}

type Text = *const c_char;
type Context = *mut c_void;
type Menu = u32;
type Item = u32;
type Action = extern "C" fn(&Api);
type Select = extern "C" fn(&Api, i32);
type Edit = extern "C" fn(&Api, Text);
type Tick = extern "C" fn(&Api, f64);
type AddList =
    extern "C" fn(Context, Menu, Text, Text, *const Text, u32, i32, Select, &Api) -> Item;
type AddInput = extern "C" fn(Context, Menu, Text, Text, Text, Text, Edit, &Api) -> Item;

#[repr(C)]
struct Hotkey {
    size: u32,
    id: Text,
    name: Text,
    description: Text,
    key: u32,
    mods: u32,
    pad: u32,
    flags: u32,
    callback: extern "C" fn(&Api, u32, u32),
    user: *const Api,
}

// Only the prefix through register_hotkey. Unused function slots have pointer size.
#[repr(C)]
struct Api {
    size: u32,
    major: u32,
    minor: u32,
    init_reason: u32,
    version: [u32; 3],
    game_build: u32,
    version_string: Text,
    context: Context,
    register_tick: Option<extern "C" fn(Context, Option<Tick>, &Api) -> i32>,
    unregister_addon: usize,
    post_job: Option<extern "C" fn(Context, Text, Action, &Api) -> i32>,
    menu_create: Option<extern "C" fn(Context, Text) -> Menu>,
    menu_set_visible: usize,
    add_action: Option<extern "C" fn(Context, Menu, Text, Text, Action, &Api) -> Item>,
    toggle_int_float: [usize; 3],
    add_list: Option<AddList>,
    link_through_remove: [usize; 9],
    notify: Option<extern "C" fn(Context, Text)>,
    log_through_location: [usize; 10],
    add_header: usize,
    add_text_input: Option<AddInput>,
    item_set_text: Option<extern "C" fn(Context, Item, Text) -> i32>,
    saved_through_workshop: [usize; 10],
    hud_through_font: [usize; 27],
    register_hotkey: Option<extern "C" fn(Context, *const Hotkey) -> u32>,
}

const _: () = {
    assert!(size_of::<Info>() == 212);
    assert!(offset_of!(Info, name) == 81);
    assert!(offset_of!(Info, version) == 178);
    assert!(size_of::<Hotkey>() == 64);
    assert!(offset_of!(Hotkey, callback) == 48);
    assert!(offset_of!(Api, add_list) == 120);
    assert!(offset_of!(Api, notify) == 200);
    assert!(offset_of!(Api, add_text_input) == 296);
    assert!(offset_of!(Api, register_hotkey) == 608);
    assert!(size_of::<Api>() == 616);
};

impl Api {
    fn say(&self, message: &str) {
        if let (Some(notify), Ok(text)) = (self.notify, CString::new(message)) {
            notify(self.context, text.as_ptr());
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn kerosene_addon_init(raw: *const Api) -> i32 {
    // SAFETY: read only the leading size until we know the whole prefix is present.
    if raw.is_null() || unsafe { raw.cast::<u32>().read() } < size_of::<Api>() as u32 {
        return UNSUPPORTED_ABI;
    }
    // SAFETY: Kerosene owns the full prefix and keeps the table for our callbacks.
    let api = unsafe { &*raw };
    if api.major != 1 || api.minor < MINOR || api.notify.is_none() || api.post_job.is_none() {
        return UNSUPPORTED_ABI;
    }
    let (
        Some(menu_create),
        Some(add_action),
        Some(add_list),
        Some(add_input),
        Some(register),
        Some(on_tick),
    ) = (
        api.menu_create,
        api.add_action,
        api.add_list,
        api.add_text_input,
        api.register_hotkey,
        api.register_tick,
    )
    else {
        return UNSUPPORTED_ABI;
    };
    // Re-enabling an add-on calls init again without reloading its DLL.
    static CONNECTED: OnceLock<bool> = OnceLock::new();
    if !*CONNECTED.get_or_init(vicehook::connect) {
        api.say("Bench spots needs ViceHook.");
        return 1;
    }
    let ctx = api.context;
    let menu = menu_create(ctx, c"Bench spots".as_ptr());
    if menu == 0 {
        return 1;
    }
    let description = c"Save the rendered camera and copy the coordinates.".as_ptr();
    let options = [c"sunny".as_ptr(), c"overcast".as_ptr(), c"fog".as_ptr()];
    let save = add_action(
        ctx,
        menu,
        c"Save spot here".as_ptr(),
        description,
        save_here,
        api,
    );
    let list = add_list(
        ctx,
        menu,
        c"Weather for the benchmark".as_ptr(),
        c"Used when flying this spot.".as_ptr(),
        options.as_ptr(),
        options.len() as u32,
        0,
        weather,
        api,
    );
    let label = c"Name of the next spot".as_ptr();
    let input = add_input(
        ctx,
        menu,
        label,
        c"Leave blank for the date and time.".as_ptr(),
        label,
        c"".as_ptr(),
        name,
        api,
    );
    let copy = add_action(
        ctx,
        menu,
        c"Copy last coordinates".as_ptr(),
        c"Copy the last spot saved this session.".as_ptr(),
        copy_last,
        api,
    );
    if [save, list, input, copy].contains(&0) {
        return 1;
    }
    if let Ok(mut state) = STATE.try_lock() {
        *state = State {
            input,
            ..State::default()
        };
    } else {
        return 1;
    }
    let key = Hotkey {
        size: size_of::<Hotkey>() as u32,
        id: c"save-spot".as_ptr(),
        name: c"Save bench spot".as_ptr(),
        description,
        key: u32::from(b'B'),
        mods: 1 | 4, // Ctrl + Shift
        pad: 0,
        flags: 0,
        callback: hotkey,
        user: raw,
    };
    if register(ctx, &key) == 0 || on_tick(ctx, Some(tick), api) != 0 {
        return 1;
    }
    0
}

#[derive(Default)]
struct State {
    units: game::CameraUnits,
    input: Item,
    next_name: String,
    weather: usize,
    last: Option<String>,
    pending: Option<Job>,
}

enum Job {
    Save(String, Spot),
    Copy(String),
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::default()));

extern "C" fn tick(api: &Api, _: f64) {
    // Calibrate over gameplay frames only. Never call scriptWait from a UI callback.
    let Ok(mut state) = STATE.try_lock() else {
        return;
    };
    if state.units.ready() {
        return;
    }
    let Some(player) = game::player() else { return };
    state.units.observe(player);
    if state.units.ready() {
        let early_save = state.pending.is_some();
        drop(state);
        // No per-frame work after we know this build's units.
        if let Some(register) = api.register_tick {
            register(api.context, None, api);
        }
        if early_save {
            post(api);
        }
    }
}

extern "C" fn weather(_: &Api, index: i32) {
    if let Ok(mut state) = STATE.try_lock()
        && (index as usize) < WEATHER.len()
    {
        state.weather = index as usize;
    }
}

extern "C" fn name(_: &Api, text: Text) {
    if !text.is_null()
        && let Ok(mut state) = STATE.try_lock()
    {
        // SAFETY: Kerosene gives this callback a terminated UTF-8 string.
        state.next_name = slug(&unsafe { CStr::from_ptr(text) }.to_string_lossy());
    }
}

extern "C" fn hotkey(api: &Api, _: u32, event: u32) {
    if event == 1 {
        save_here(api);
    }
}

fn xyz(v: vicehook::Vector3) -> [f32; 3] {
    [v.x, v.y, v.z]
}

extern "C" fn save_here(api: &Api) {
    let Some(ped) = game::player() else {
        api.say("Wait for your character to load.");
        return;
    };
    // Snapshot everything now, before the worker runs. Free camera and gameplay
    // camera need not be anywhere near one another.
    let camera = xyz(game::camera_position());
    let rot = game::to_vector(vicehook::native(0x7A22_D935_9FD9_7A42, &[2]));
    let player = xyz(game::position(ped));
    let hour = vicehook::native(0x3D4E_6E66_37D3_0DF7, &[])[0] as u32;
    let minute = vicehook::native(0x47DC_2440_B1E9_DDCE, &[])[0] as u32;
    if hour > 23
        || minute > 59
        || !camera
            .into_iter()
            .chain(player)
            .chain([rot.x, rot.z])
            .all(f32::is_finite)
    {
        api.say("The camera or game clock is not ready.");
        return;
    }
    let Ok(state) = STATE.try_lock() else { return };
    let spot = Spot {
        camera,
        player,
        hour,
        weather: state.weather,
        pitch: rot.x,
        yaw: rot.z,
    };
    let base = if state.next_name.is_empty() {
        platform::timestamp()
    } else {
        state.next_name.clone()
    };
    drop(state);
    enqueue(api, Job::Save(base, spot));
}

extern "C" fn copy_last(api: &Api) {
    let last = STATE.try_lock().ok().and_then(|state| state.last.clone());
    if let Some(text) = last {
        enqueue(api, Job::Copy(text));
    } else {
        api.say("Save a spot first.");
    }
}

// One outstanding job. Kerosene can discard queued jobs on disable, so callbacks
// never own heap pointers that would need to be reclaimed at unload.
fn enqueue(api: &Api, job: Job) {
    let Ok(mut state) = STATE.try_lock() else {
        return;
    };
    if state.pending.is_some() {
        api.say("Bench spots is busy. Try again in a moment.");
        return;
    }
    state.pending = Some(job);
    // A save pressed just after loading still uses the full calibration. Its
    // camera, time and player position are already captured.
    if !state.units.ready() {
        return;
    }
    drop(state);
    post(api);
}

fn post(api: &Api) {
    if api
        .post_job
        .is_none_or(|post| post(api.context, c"Bench spots".as_ptr(), work, api) != 0)
    {
        if let Ok(mut state) = STATE.try_lock() {
            state.pending = None;
        }
        api.say("Could not queue the job. Try again in a moment.");
    }
}

extern "C" fn work(api: &Api) {
    let Ok(mut state) = STATE.try_lock() else {
        return;
    };
    let job = state.pending.take();
    let degrees = state.units.degrees();
    drop(state);
    match job {
        Some(Job::Copy(text)) => api.say(if platform::copy(&text) {
            "Coordinates copied."
        } else {
            "Clipboard busy. Try copying again."
        }),
        Some(Job::Save(base, mut spot)) => {
            if !degrees && spot.pitch.abs() <= 1.6 && spot.yaw.abs() <= 6.4 {
                spot.pitch = spot.pitch.to_degrees();
                spot.yaw = spot.yaw.to_degrees();
            }
            let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|s| !s.is_empty()) else {
                api.say("Could not find Local AppData.");
                return;
            };
            let root = PathBuf::from(local).join("Omega/benchmarks/spots");
            match spot.save(&root, &base) {
                Ok(saved) => {
                    let copied = platform::copy(&saved.text);
                    if let Ok(mut state) = STATE.try_lock() {
                        state.last = Some(saved.text);
                        if state.next_name == base {
                            state.next_name.clear();
                            if let Some(set) = api.item_set_text {
                                set(api.context, state.input, c"".as_ptr());
                            }
                        }
                    }
                    let status = if copied { "Copied." } else { "Clipboard busy." };
                    api.say(&format!(
                        "Saved {} at {}. {status}",
                        saved.name,
                        spot.camera_line()
                    ));
                }
                Err(error) => api.say(&format!("Could not save {base}. {error}")),
            }
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_v13_and_rejects_short_tables_before_connecting() {
        let mut out = std::mem::MaybeUninit::<Info>::uninit();
        // SAFETY: info writes the full record on success. The truncated API
        // contains exactly its leading size, which init must reject by itself.
        unsafe {
            assert_eq!(kerosene_addon_info(out.as_mut_ptr()), 0);
            let info = out.assume_init();
            assert_eq!((info.size, info.major, info.minor), (212, 1, 3));
            assert!(info.name.starts_with(b"Bench spots\0"));
            let short = offset_of!(Api, register_hotkey) as u32;
            assert_eq!(
                kerosene_addon_init(std::ptr::from_ref(&short).cast()),
                UNSUPPORTED_ABI
            );
        }
    }
}
