//! The few ViceHook functions the scenes need (its SDK's `main.h`, MIT), found by name in the
//! `ViceHook.dll` that loaded this plugin.

use std::ffi::{CStr, CString, c_void};
use std::sync::OnceLock;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vector3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

/// The game's reference to an object, vehicle or ped; all zero is none.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Entity {
    pub a: u64,
    pub b: u64,
}

#[repr(C)]
#[derive(Default)]
struct RayHit {
    pos: Vector3,
    normal: Vector3,
    entity: Entity,
}

type Main = extern "C" fn();

struct Api {
    script_register: unsafe extern "C" fn(*mut c_void, Main),
    script_unregister: unsafe extern "C" fn(*mut c_void),
    script_wait: unsafe extern "C" fn(u32),
    native_init: unsafe extern "C" fn(u64),
    native_push: unsafe extern "C" fn(u64),
    native_call: unsafe extern "C" fn() -> *const u64,
    native_exists: unsafe extern "C" fn(u64) -> i32,
    key_is_down: unsafe extern "C" fn(i32) -> i32,
    show_notification: unsafe extern "C" fn(*const std::ffi::c_char),
    spawn_object: unsafe extern "C" fn(u64, Vector3, *mut Entity) -> i32,
    spawn_vehicle: unsafe extern "C" fn(u64, Vector3, f32, *mut Entity) -> i32,
    /// Since ViceHook 0.32.0.
    raycast: Option<unsafe extern "C" fn(*const Vector3, *const Vector3, i32, Entity, i32, *mut RayHit) -> i32>,
}

static API: OnceLock<Api> = OnceLock::new();

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const std::ffi::c_char) -> *const c_void;
}

/// Finds ViceHook's functions. Each type to turn an address into is the field's own, in [`Api`].
/// False without ViceHook, or with one too old to have them.
#[allow(clippy::missing_transmute_annotations)]
pub fn connect() -> bool {
    let name: Vec<u16> = "ViceHook.dll\0".encode_utf16().collect();
    // SAFETY: a terminated name.
    let module = unsafe { GetModuleHandleW(name.as_ptr()) };
    if module.is_null() {
        return false;
    }
    let find = |name: &CStr| {
        // SAFETY: a loaded module and a terminated name.
        let at = unsafe { GetProcAddress(module, name.as_ptr()) };
        (!at.is_null()).then_some(at)
    };
    // SAFETY: each type is the one ViceHook's SDK declares for that export.
    let api = unsafe {
        macro_rules! export {
            ($name:literal) => {
                match find($name) {
                    Some(at) => std::mem::transmute(at),
                    None => return false,
                }
            };
        }
        Api {
            script_register: export!(c"scriptRegister"),
            script_unregister: export!(c"scriptUnregister"),
            script_wait: export!(c"scriptWait"),
            native_init: export!(c"nativeInit"),
            native_push: export!(c"nativePush64"),
            native_call: export!(c"nativeCall"),
            native_exists: export!(c"nativeExists"),
            key_is_down: export!(c"keyIsDown"),
            show_notification: export!(c"showNotification"),
            spawn_object: export!(c"spawnObject"),
            spawn_vehicle: export!(c"spawnVehicle"),
            raycast: find(c"raycast").map(|at| {
                std::mem::transmute::<
                    *const c_void,
                    unsafe extern "C" fn(*const Vector3, *const Vector3, i32, Entity, i32, *mut RayHit) -> i32,
                >(at)
            }),
        }
    };
    API.set(api).is_ok()
}

fn api() -> &'static Api {
    API.get().expect("the script only runs once ViceHook was found")
}

pub fn register(module: *mut c_void, main: Main) {
    // SAFETY: allowed from DllMain; `main` never returns, as a script must not.
    unsafe { (api().script_register)(module, main) }
}

pub fn unregister(module: *mut c_void) {
    if let Some(api) = API.get() {
        // SAFETY: allowed from DllMain.
        unsafe { (api.script_unregister)(module) }
    }
}

// What follows is only called from the script.

/// Gives the frame back to the game, for at least `ms`.
pub fn wait(ms: u32) {
    // SAFETY: on the script's own fiber.
    unsafe { (api().script_wait)(ms) }
}

/// Calls a native with its raw argument cells. All zeros when this game build does not have it.
pub fn native(id: u64, cells: &[u64]) -> [u64; 2] {
    let api = api();
    // SAFETY: on the script's fiber; ViceHook returns up to 16 result cells.
    unsafe {
        if (api.native_exists)(id) == 0 {
            return [0; 2];
        }
        (api.native_init)(id);
        for &cell in cells {
            (api.native_push)(cell);
        }
        let result = (api.native_call)();
        if result.is_null() { [0; 2] } else { [result.read(), result.add(1).read()] }
    }
}

pub fn key_down(key: i32) -> bool {
    // SAFETY: a plain query.
    unsafe { (api().key_is_down)(key) != 0 }
}

pub fn notify(text: &str) {
    if let Ok(text) = CString::new(text) {
        // SAFETY: a terminated string, copied by ViceHook.
        unsafe { (api().show_notification)(text.as_ptr()) }
    }
}

pub fn spawn_object(model: u64, at: Vector3) -> Option<Entity> {
    let mut made = Entity::default();
    // SAFETY: on the script's fiber, with room for the result.
    (unsafe { (api().spawn_object)(model, at, &mut made) } != 0 && made != Entity::default()).then_some(made)
}

/// `heading` in radians.
pub fn spawn_vehicle(model: u64, at: Vector3, heading: f32) -> Option<Entity> {
    let mut made = Entity::default();
    // SAFETY: on the script's fiber, with room for the result.
    (unsafe { (api().spawn_vehicle)(model, at, heading, &mut made) } != 0 && made != Entity::default()).then_some(made)
}

/// The first thing between two points, where the game has loaded what can be hit.
pub fn ray(from: Vector3, to: Vector3) -> Option<Vector3> {
    const EVERYTHING: i32 = -1;
    const GLASS_STOPS: i32 = 4;
    let raycast = api().raycast?;
    let mut hit = RayHit::default();
    // SAFETY: on the script's fiber, with room for the result.
    let answer = unsafe { raycast(&from, &to, EVERYTHING, Entity::default(), GLASS_STOPS, &mut hit) };
    (answer == 1).then_some(hit.pos)
}
