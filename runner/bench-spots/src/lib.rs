//! Kerosene add-on. No DllMain or script registration of our own.

// Share the native bindings without linking the scene plugin's DllMain.
#[cfg(windows)]
#[allow(dead_code)]
#[rustfmt::skip]
#[path = "../../test-scenes/src/game.rs"]
mod game;
#[cfg(any(windows, test))]
#[allow(dead_code)]
#[rustfmt::skip]
#[path = "../../test-scenes/src/scene.rs"]
mod scene;
#[cfg(windows)]
#[allow(dead_code)]
#[rustfmt::skip]
#[path = "../../test-scenes/src/vicehook.rs"]
mod vicehook;

#[cfg(windows)]
mod addon;
#[cfg(windows)]
mod platform;
#[cfg(any(windows, test))]
mod spot;
