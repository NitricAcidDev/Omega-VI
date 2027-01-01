//! Omega's graphics test scenes: a ViceHook plugin that puts props (glass, leaves, chrome, lights)
//! in front of a fixed camera, so that the same picture can be compared between two builds or
//! settings. The scenes are the text files in `scenes`; README.md has their format.
//!
//! It does nothing unless the launcher asks for it with these variables:
//!
//! - `OMEGA_TEST_SCENES`: the folder with the scene files.
//! - `OMEGA_TEST_SCENE`: the scene to show, by its file name.
//! - `OMEGA_TEST_SCENE_BENCH=0`: the plugin controls the camera and hour, including in A/B tests.
//!   Ctrl+Shift with Page Down, Page Up, Home and End changes scenes. The external-camera mode
//!   (`1`) cannot work under VIrage's direct boot because ViceHook gets no script tick.
//! - `OMEGA_TEST_SCENE_STATUS`: a file that says what was placed, for the launcher and for people.

// Public for the tests and so that nothing in it counts as unused.
pub mod scene;

#[cfg(windows)]
mod game;
#[cfg(windows)]
mod stage;
#[cfg(windows)]
mod vicehook;

#[cfg(windows)]
mod entry {
    use std::ffi::c_void;

    use crate::{stage, vicehook};

    const PROCESS_DETACH: u32 = 0;
    const PROCESS_ATTACH: u32 = 1;

    /// Windows calls this under the loader lock: it only finds ViceHook and registers the script.
    #[unsafe(no_mangle)]
    extern "system" fn DllMain(module: *mut c_void, reason: u32, reserved: *mut c_void) -> i32 {
        match reason {
            PROCESS_ATTACH if std::env::var_os("OMEGA_TEST_SCENES").is_some() => {
                if vicehook::connect() {
                    vicehook::register(module, script);
                }
            }
            // Not when the whole process ends: ViceHook may already be gone then.
            PROCESS_DETACH if reserved.is_null() => vicehook::unregister(module),
            _ => {}
        }
        1
    }

    extern "C" fn script() {
        stage::run()
    }
}
