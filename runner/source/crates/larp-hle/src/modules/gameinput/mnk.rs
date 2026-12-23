//! Mouse and keyboard as a pad, from `bindings.ini` (`LARP_MNK_BINDINGS`,
//! the file's path; unset or a file that does not read: off). Ported from
//! Darner's `mnk.rs` (v2026.12.04.01): keys and mouse buttons press the
//! pad's buttons, triggers and left stick as the file binds them; the
//! mouse's motion is the right stick (the cursor kept at the window's
//! centre and hidden while the game window has the focus); each wheel notch
//! is a short press of `WheelUp` or `WheelDown`.
//!
//! Keys are read from the keyboard state the poll already has, so the F10
//! menu, which takes the keys while open, takes these too; the mouse's look
//! rests while it is open.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering::Acquire, Ordering::Relaxed, Ordering::Release};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows_sys::Win32::UI::WindowsAndMessaging as wm;

use super::menumouse::UiMode;
pub(crate) mod kbm;
use super::taps::Taps;
use super::{
    A, B, DOWN, KeyState, LEFT, LEFT_SHOULDER, LEFT_STICK, MENU, PadState, RIGHT, RIGHT_SHOULDER, RIGHT_STICK, UP,
    VIEW, X, Y,
};
use crate::native_actions::{PadLayout, StickContext, TriggerContext};
use crate::vehicle::{AutoCenterMode, Seat};

/// F10 owns input, including the poll that consumes the closing press.
pub(super) static MENU_OPEN: AtomicBool = AtomicBool::new(false);
// Native actions poll virtual keys separately from GameInput's filtered list.
pub(crate) static CLOSING_INPUTS: AtomicU32 = AtomicU32::new(0);

pub(crate) fn closing_key(vk: u8, closing: u32) -> bool {
    match vk {
        _ if vk == super::menu_key() => closing & crate::settings::TOGGLE != 0,
        0x1b => closing & crate::settings::BACK != 0,
        _ => false,
    }
}

/// `F5` toggles Force On-Foot Mode live (disables vehicle/aircraft overrides).
static FORCE_ON_FOOT_MODE: AtomicBool = AtomicBool::new(false);
/// `F6` toggles manual cursor unlock so the player can free the mouse anytime.
static USER_UNLOCKED: AtomicBool = AtomicBool::new(false);
/// True while F10 is listening for a new binding.
static REBIND_CAPTURING: AtomicBool = AtomicBool::new(false);
/// Captures a Mouse1..Mouse5 click (VK 1, 2, 4, 5, 6) during `REBIND_CAPTURING`.
static REBIND_MOUSE_VK: AtomicU8 = AtomicU8::new(0);
/// Monotonic revision incremented on every live edit to `bindings.ini`.
static CONFIG_REV: AtomicU64 = AtomicU64::new(1);

pub(super) fn capturing_rebind() -> bool {
    REBIND_CAPTURING.load(Acquire)
}

pub(crate) fn set_capturing_rebind(on: bool) {
    REBIND_MOUSE_VK.store(0, Relaxed);
    REBIND_CAPTURING.store(on, Release);
}

pub(crate) fn take_rebind_mouse_vk() -> Option<u8> {
    match REBIND_MOUSE_VK.swap(0, Acquire) {
        0 => None,
        vk => Some(vk),
    }
}

/// Whether `vk` names a mouse button (`Mouse1`..`Mouse5` are the virtual
/// keys 1, 2, 4, 5 and 6).
pub(crate) fn is_mouse_button(vk: u8) -> bool {
    matches!(vk, 1 | 2 | 4..=6)
}

// Keep down edges separately for the 8 ms pad poll and the title's native
// vehicle aim update. A release between reads only clears the held bit.
const PAD_PRESS: u32 = 8;
const AIM_PRESS: u32 = 16;
// Keep a short, per-button deadline for clicks across hitches (#532).
// A stale click must not affect the next scene, while a hold has no deadline.
const TAP_KEEP_US: u64 = 500_000;

#[derive(Default)]
struct MouseButtons {
    bits: AtomicU32,
    pressed_at: [AtomicU64; 7],
    focus_lost: AtomicBool,
}

static LATCHED: MouseButtons = MouseButtons {
    bits: AtomicU32::new(0),
    pressed_at: [const { AtomicU64::new(0) }; 7],
    focus_lost: AtomicBool::new(false),
};

impl MouseButtons {
    fn note(&self, vk: u8, held: bool, now: u64) {
        let bit = 1u32 << vk;
        if held {
            self.pressed_at[usize::from(vk)].store(now, Relaxed);
            self.bits.fetch_or(bit | (bit << PAD_PRESS) | (bit << AIM_PRESS), Release);
        } else {
            self.bits.fetch_and(!bit, Relaxed);
        }
    }

    fn take(&self, shift: u32, now: u64) -> u32 {
        let bits = self.bits.fetch_and(!(0xff << shift), Acquire);
        let mut held = bits & 0xff;
        let mut pending = (bits >> shift) & 0xff & !held;
        while pending != 0 {
            let vk = pending.trailing_zeros() as usize;
            if now.saturating_sub(self.pressed_at[vk].load(Relaxed)) <= TAP_KEEP_US {
                held |= 1 << vk;
            }
            pending &= pending - 1;
        }
        held
    }

    /// A release outside the client area may never reach the window (#1125,
    /// Kal0s-design). Reconcile holds for both readers with the pad poll's
    /// sample in logical button order. Each reader still owns its unread clicks.
    fn poll_pad(&self, held: u32, now: u64) -> u32 {
        self.bits.fetch_and(!0xff | held, Relaxed);
        held | self.take(PAD_PRESS, now)
    }

    fn clear(&self) {
        self.bits.store(0, Relaxed);
    }

    fn lose_focus(&self) {
        self.clear();
        self.focus_lost.store(true, Release);
    }
}

pub(crate) fn take_aim_presses() -> u32 {
    LATCHED.take(AIM_PRESS, super::now())
}

/// Forgets every button: the focus is gone, so no button-up is coming.
pub(crate) fn forget_buttons() {
    LATCHED.clear();
}

/// A mouse button's message: its virtual key and whether it went down.
fn button_message(message: u32, wparam: usize) -> Option<(u8, bool)> {
    Some(match message {
        wm::WM_LBUTTONDOWN | wm::WM_LBUTTONDBLCLK => (1u8, true),
        wm::WM_LBUTTONUP => (1u8, false),
        wm::WM_RBUTTONDOWN | wm::WM_RBUTTONDBLCLK => (2, true),
        wm::WM_RBUTTONUP => (2, false),
        wm::WM_MBUTTONDOWN | wm::WM_MBUTTONDBLCLK => (4, true),
        wm::WM_MBUTTONUP => (4, false),
        // The high word of `wparam`: XBUTTON1 is Mouse4, XBUTTON2 Mouse5.
        wm::WM_XBUTTONDOWN | wm::WM_XBUTTONDBLCLK | wm::WM_XBUTTONUP => {
            let which = ((wparam >> 16) & 0xffff) as u16;
            (if which == 2 { 6 } else { 5 }, message != wm::WM_XBUTTONUP)
        }
        _ => return None,
    })
}

// This branch consumes the window message before note_button. Keep the
// click out of gameplay even if F10 closes the menu while it is still down.
fn rebind_button(message: u32, wparam: usize, swallowed: &AtomicU32, captured: &AtomicU8) -> bool {
    let Some((vk, true)) = button_message(message, wparam) else {
        return false;
    };
    swallowed.fetch_or(1 << vk, Relaxed);
    let _ = captured.compare_exchange(0, vk, Release, Relaxed);
    true
}

/// A mouse message from the window's loop. Returns whether it was a button's.
pub(crate) fn note_button(message: u32, wparam: usize) -> bool {
    let Some((vk, held)) = button_message(message, wparam) else {
        return false;
    };
    if held && (MENU_OPEN.load(Relaxed) || larp_gpu::pipeline::holding_input()) {
        // The menu or hold may end before the next poll sees this press.
        SWALLOWED.fetch_or(1 << vk, Relaxed);
        return true;
    }
    LATCHED.note(vk, held, super::now());
    if !held {
        SWALLOWED.fetch_and(!(1 << vk), Relaxed);
    }
    true
}

const BUTTONS: &[(&str, u32)] = &[
    ("A", A),
    ("B", B),
    ("X", X),
    ("Y", Y),
    ("LB", LEFT_SHOULDER),
    ("RB", RIGHT_SHOULDER),
    ("LS", LEFT_STICK),
    ("RS", RIGHT_STICK),
    ("Menu", MENU),
    ("View", VIEW),
    ("DpadUp", UP),
    ("DpadDown", DOWN),
    ("DpadLeft", LEFT),
    ("DpadRight", RIGHT),
];
/// Triggers, movement, look and optional aircraft-only pitch/roll directions.
const AXES: [&str; 14] = [
    "LT", "RT", "MoveLeft", "MoveRight", "MoveDown", "MoveUp", "LookLeft", "LookRight", "LookDown", "LookUp",
    "AircraftPitchForward", "AircraftPitchBack",
    "AircraftRollLeft", "AircraftRollRight",
];

/// The wheel as two pseudo virtual keys (0x0E and 0x0F are unassigned).
const WHEEL_UP: u8 = 0x0E;
const WHEEL_DOWN: u8 = 0x0F;
/// One notch, as `WM_MOUSEWHEEL` counts.
const WHEEL_DELTA: i32 = 120;
/// A notch presses its key this long, then lets go this long.
const WHEEL_PULSE_MS: u64 = 70;
const WHEEL_GAP_MS: u64 = 40;
/// Notches waiting, at most.
const WHEEL_QUEUE_MAX: usize = 16;

/// Wheel deltas as presses: each whole notch one short press, one after
/// another.
#[derive(Default)]
struct Wheel {
    /// Delta short of a whole notch.
    rest: i32,
    queue: VecDeque<u8>,
    /// The key being pressed, and until when (ms).
    now: Option<(u8, u64)>,
    /// No new press before this (ms).
    free_at: u64,
}

impl Wheel {
    /// A delta (positive: up); a turn the other way drops what was left.
    fn scroll(&mut self, delta: i32) {
        if delta != 0 && self.rest != 0 && (delta < 0) != (self.rest < 0) {
            self.rest = 0;
        }
        // Reversing also drops the presses of the direction just left.
        if delta != 0 {
            let dir = if delta > 0 { WHEEL_UP } else { WHEEL_DOWN };
            if self.queue.front().is_some_and(|&queued| queued != dir) {
                self.queue.clear();
            }
        }
        self.rest = self.rest.saturating_add(delta);
        let key = if self.rest > 0 { WHEEL_UP } else { WHEEL_DOWN };
        let n = (self.rest / WHEEL_DELTA).unsigned_abs() as usize;
        self.rest %= WHEEL_DELTA;
        for _ in 0..n {
            if self.queue.len() < WHEEL_QUEUE_MAX {
                self.queue.push_back(key);
            }
        }
    }

    /// The pseudo key pressed at `ms`, if any.
    fn poll(&mut self, ms: u64) -> Option<u8> {
        if let Some((key, until)) = self.now {
            if ms < until {
                return Some(key);
            }
            self.now = None;
            // A late poll sees the release itself: the next notch waits for
            // a later poll, or it would merge into this press.
            self.free_at = (until + WHEEL_GAP_MS).max(ms + 1);
        }
        if ms >= self.free_at
            && let Some(key) = self.queue.pop_front()
        {
            self.now = Some((key, ms + WHEEL_PULSE_MS));
            return Some(key);
        }
        None
    }
}

fn wheel() -> MutexGuard<'static, Wheel> {
    static WHEEL: OnceLock<Mutex<Wheel>> = OnceLock::new();
    WHEEL.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

fn clear_wheel_inputs() {
    *wheel() = Wheel::default();
    crate::native_actions::clear_wheel();
}

/// A `WM_MOUSEWHEEL` delta from the window procedure: counted while mouse
/// and keyboard is on, the window has the focus and F10 is closed.
pub(crate) fn wheel_scroll(hwnd: HWND, delta: i32) {
    if enabled() && !MENU_OPEN.load(Relaxed) && unsafe { wm::GetForegroundWindow() } == hwnd {
        wheel().scroll(delta);
        crate::native_actions::note_wheel(delta);
    }
}

/// Omega: left click is held with no gun out (the grab, RT on the pad): F is the
/// choke then. A gun out (reload live) or no click leaves F as Y (pick up, car in/out).
pub(crate) fn choke_grab_held() -> bool {
    mouse_button_held(0x01, 0) && !crate::native_actions::reload_active()
}

/// Omega: F chokes while grabbing (`choke_grab_held`); `OMEGA_CONTEXT_F=0` leaves F as Y always.
fn choke_f_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("OMEGA_CONTEXT_F").is_ok_and(|v| v.trim() == "0"))
}

/// Omega: the pad buttons F presses while grabbing: the jump button of the layout (the
/// X line's button: A in Default 1/3, X in Classic), which the game reads as the choke
/// while it holds someone. Space presses that same button.
fn choke_buttons(layout: PadLayout) -> u32 {
    route_bits(layout, X)
}

/// Window messages carry the *logical* button (with the primary and secondary
/// buttons swapped, the physical right button sends `WM_LBUTTONDOWN`), while
/// `GetAsyncKeyState(VK_LBUTTON)` always reports the *physical* left button
/// regardless of that setting. Every latch here is fed by messages, so a
/// sampled mask is converted once, here, before it meets any of them. Only the
/// Mouse1/Mouse2 bits trade places; the rest are untouched.
fn logical_buttons(physical: u32, swapped: bool) -> u32 {
    if !swapped {
        return physical;
    }
    (physical & !0b110) | ((physical & 0b010) << 1) | ((physical & 0b100) >> 1)
}

/// Whether the user swapped the primary and secondary mouse buttons.
fn buttons_swapped() -> bool {
    // SAFETY: plain Win32 query with no arguments to validate.
    unsafe { wm::GetSystemMetrics(wm::SM_SWAPBUTTON) != 0 }
}

/// Whether the OS reports logical button `vk` (`1..=6`) down right now.
pub(crate) fn os_button_down(vk: u8) -> bool {
    let physical = logical_buttons(1 << vk, buttons_swapped()).trailing_zeros();
    // SAFETY: plain Win32 query.
    (unsafe { GetAsyncKeyState(physical as i32) }) < 0
}

/// True while mouse button `vk` (`1..=6`) is held in-world (combining `WM_*BUTTONDOWN`
/// latching with live `GetAsyncKeyState` while respecting `SWALLOWED`, a click
/// that brought the window to the front (`FOCUS_CLICK`) and UI focus).
pub(crate) fn mouse_button_held(vk: u8, presses: u32) -> bool {
    if !is_mouse_button(vk) || MENU_OPEN.load(Relaxed) || crate::mouselook::ui_mode() != UiMode::None {
        return false;
    }
    if larp_gpu::pipeline::holding_input() || ignored_buttons() & (1 << vk) != 0 {
        return false;
    }
    (presses | LATCHED.bits.load(Relaxed)) & (1 << vk) != 0 || os_button_down(vk)
}

pub(crate) fn force_on_foot_mode() -> bool {
    FORCE_ON_FOOT_MODE.load(Relaxed)
}

pub(crate) fn user_unlocked() -> bool {
    USER_UNLOCKED.load(Relaxed)
}

pub(crate) fn menu_open() -> bool {
    MENU_OPEN.load(Acquire)
}

fn held_buttons() -> u32 {
    let physical = [1u8, 2, 4, 5, 6]
        .into_iter()
        // SAFETY: plain Win32 queries for physical mouse buttons.
        .filter(|vk| unsafe { GetAsyncKeyState((*vk).into()) } < 0)
        .fold(0u32, |v, vk| v | 1 << vk);
    logical_buttons(physical, buttons_swapped())
}

/// The menu owns the mouse through the poll that consumes its closing press.
/// The panels take their pointer from `omega_menu` and `start`, so opening only
/// frees the cursor.
pub(super) fn set_menu_open(open: bool) {
    // SAFETY: releases a pin set outside mouselook, with bindings off.
    set_menu_open_with(open, || unsafe {
        wm::ClipCursor(std::ptr::null());
    });
}

fn set_menu_open_with(open: bool, release_cursor: impl FnOnce()) {
    if open == menu_open() {
        return;
    }
    if open {
        MENU_OPEN.store(true, Release);
        super::menumouse::cancel();
        forget_buttons();
        crate::mouselook::set_captured(std::ptr::null_mut(), false);
        release_cursor();
    } else {
        // Include buttons already down at open, or pressed outside the client.
        // Both the pad and native aim read these independently of messages.
        SWALLOWED.fetch_or(held_buttons(), Relaxed);
        crate::mouselook::clear_motion();
        MENU_OPEN.store(false, Release);
    }
}

/// The native look's settings (`crate::mouselook`): `NativeAim` (1, or 0
/// for the right stick only), `AimSensitivity` (radians per mouse count,
/// unset: 0.0015), `InvertY` (0 or 1) and `MenuMouse` (1, or 0 for the
/// pad's way on menus and the map).
#[derive(Clone, Copy, Debug)]
pub(crate) struct AimSettings {
    pub native: bool,
    pub sensitivity: Option<f32>,
    pub invert_y: bool,
    pub menus: bool,
}

impl Default for AimSettings {
    fn default() -> Self {
        Self { native: true, sensitivity: None, invert_y: false, menus: true }
    }
}

/// On-screen button prompt style (`Prompts` in `bindings.ini`, read at startup).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PromptMode {
    /// Keyboard key caps while `bindings.ini` is active, stock Xbox icons otherwise.
    #[default]
    Auto,
    /// Force PC keyboard & mouse key caps matching `bindings.ini`.
    Keys,
    /// Keep stock Xbox icons.
    Xbox,
    /// PlayStation DualSense / DualShock symbols.
    PlayStation,
}

impl PromptMode {
    pub(crate) const ALL: [Self; 4] = [Self::Auto, Self::Keys, Self::Xbox, Self::PlayStation];

    /// Only a recognized override takes precedence over bindings.ini.
    pub fn from_env() -> Option<Self> {
        std::env::var("LARP_PROMPTS").ok().as_deref().and_then(Self::parse_env)
    }

    fn parse_env(s: &str) -> Option<Self> {
        let value = s.trim();
        if ["0", "off", "none"].iter().any(|alias| value.eq_ignore_ascii_case(alias)) {
            Some(Self::Xbox)
        } else {
            Self::parse(value)
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Keys => "keys",
            Self::Xbox => "xbox",
            Self::PlayStation => "playstation",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        Some(match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Self::Auto,
            "keys" | "keycaps" | "keyboard" | "kb" => Self::Keys,
            "xbox" => Self::Xbox,
            "playstation" | "ps" | "dualsense" => Self::PlayStation,
            _ => return None,
        })
    }
}

#[test]
fn prompt_overrides_preserve_aliases_and_unknown_values_fall_through() {
    use PromptMode::*;
    for (values, mode) in [
        (&[" auto "][..], Auto),
        (&["keys", "keycaps", "Keyboard", "kb"], Keys),
        (&["xbox", "0", " OFF ", "none"], Xbox),
        (&["playstation", "ps", "DualSense"], PlayStation),
    ] {
        for value in values {
            assert_eq!(PromptMode::parse_env(value), Some(mode));
        }
    }
    assert_eq!(PromptMode::parse_env("unknown"), None);
    assert_eq!(PromptMode::parse_env(""), None);
    assert_eq!(PromptMode::parse("off"), None);
}

/// Vehicle controls settings (`crate::vehicle`), from `bindings.ini`:
/// `KeyboardDriving` (default 1) and `VehicleAutoCenter` (`auto` / `off` / `on`, default `auto`).
/// `GasRiseMs` (default 0, off) eases the keyboard gas from 0 to full over that many
/// milliseconds while the key is held. `GasFallMs` (default 250, 0 snaps) eases it back down.
#[derive(Clone, Copy, Debug)]
pub(crate) struct VehicleSettings {
    pub keyboard_driving: bool,
    pub auto_center: AutoCenterMode,
    pub gas_rise_ms: u16,
    pub gas_fall_ms: u16,
}

/// Longest gas ramp `bindings.ini` may ask for.
const GAS_RAMP_MAX_MS: u16 = 5000;

impl Default for VehicleSettings {
    fn default() -> Self {
        Self { keyboard_driving: true, auto_center: AutoCenterMode::Auto, gas_rise_ms: 0, gas_fall_ms: 250 }
    }
}

/// Surgical native RAGE action bridge settings (`crate::native_actions`), from `bindings.ini`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NativeActionSettings {
    pub enabled: bool,
    pub wheel_weapon_switch: bool,
    pub aircraft_bumper_yaw: bool,
    // Per-poll pilot overrides. The saved wheel setting applies to both directions.
    pub reserve_wheel_up: bool,
    pub reserve_wheel_down: bool,
    pub headlights: u8,
    pub quick_throw: u8,
    pub switch_shoulder: u8,
    pub dive: u8,
    pub vehicle_aim: u8,
    /// Omega: extra native keys (patch 152). 0 = off.
    pub camera_view: u8,
    pub look_behind: u8,
    pub radio_next: u8,
    pub radio_prev: u8,
    pub holster: u8,
    pub prev_weapon: u8,
    // Filled only for the current pilot seat, never persisted as fixed keys.
    pub aircraft_yaw_left: u8,
    pub aircraft_yaw_right: u8,
}

impl Default for NativeActionSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            wheel_weapon_switch: true,
            aircraft_bumper_yaw: false,
            reserve_wheel_up: false,
            reserve_wheel_down: false,
            headlights: b'H',
            quick_throw: b'G',
            switch_shoulder: b'X',
            dive: 0x11, // Ctrl
            vehicle_aim: 2, // Mouse2
            camera_view: b'V',
            look_behind: b'B',
            radio_next: 0xBE, // Period
            radio_prev: 0xBC, // Comma
            holster: b'Z',
            prev_weapon: 5, // Mouse4
            aircraft_yaw_left: 0,
            aircraft_yaw_right: 0,
        }
    }
}

/// Metadata for each live-rebindable control shown in `F10 -> Key bindings`.
#[derive(Clone, Copy)]
pub(crate) struct ControlMeta {
    pub key: &'static str,
    pub aliases: &'static [&'static str],
    pub label: &'static str,
    pub about: &'static str,
    pub default_text: &'static str,
}

pub(crate) const CONTROLS: &[ControlMeta] = &[
    ControlMeta { key: "SettingsMenu", aliases: &[], label: "Open Omega settings", about: "Opens and closes this menu. Choose a function key.", default_text: "F1" },
    ControlMeta { key: "StatsOverlay", aliases: &[], label: "Toggle performance stats", about: "Shows or hides the performance overlay. Choose a different function key from Settings.", default_text: "F3" },
    ControlMeta { key: "MoveUp", aliases: &[], label: "Move forward / Accelerate", about: "Move forward on foot, accelerate in vehicles when KeyboardDriving=1.", default_text: "W" },
    ControlMeta { key: "MoveDown", aliases: &[], label: "Move backward / Brake", about: "Move backward on foot, brake/reverse in vehicles when KeyboardDriving=1.", default_text: "S" },
    ControlMeta { key: "MoveLeft", aliases: &[], label: "Move / Steer left", about: "Left stick left.", default_text: "A" },
    ControlMeta { key: "MoveRight", aliases: &[], label: "Move / Steer right", about: "Left stick right.", default_text: "D" },
    ControlMeta { key: "Sprint", aliases: &[], label: "Sprint", about: "Sprint on foot while moving, never crouch. Console style: press once to jog, again to sprint (Sprint mode).", default_text: "Shift" },
    ControlMeta { key: "RT", aliases: &[], label: "Fire", about: "Hold O for half RT. Add Alt (RightStickMouse) outside paired prompts or in vehicles. Top-row 9/0 lower/raise. Release O to reset. Free keys only.", default_text: "Mouse1" },
    ControlMeta { key: "LT", aliases: &[], label: "Aim", about: "Hold U for half LT. Add Alt (RightStickMouse) outside paired prompts or in vehicles. Top-row 7/8 lower/raise. Release U to reset. Free keys only.", default_text: "Mouse2" },
    ControlMeta { key: "A", aliases: &[], label: "Confirm", about: "Confirm in game menus.", default_text: "Enter" },
    ControlMeta { key: "B", aliases: &[], label: "Reload / Back", about: "Xbox B button (reload, cancel/back).", default_text: "R, Backspace, C" },
    ControlMeta { key: "X", aliases: &[], label: "Jump / Melee", about: "Xbox X button (jump, climb, boat jump, Auto Drive, Camera 1/2/3 on Hold Down, drive-by weapon switch).", default_text: "Space" },
    ControlMeta { key: "Y", aliases: &[], label: "Enter / Exit vehicle", about: "Xbox Y button.", default_text: "F" },
    ControlMeta { key: "LB", aliases: &[], label: "Weapon wheel", about: "Xbox Left Bumper.", default_text: "Tab" },
    ControlMeta { key: "RB", aliases: &[], label: "Take cover / Gesture", about: "Right Bumper. While focusing on a person, use it for the middle-finger gesture.", default_text: "Q" },
    ControlMeta { key: "LS", aliases: &[], label: "Crouch and B", about: "Crouch on foot. Driving uses Shift/Ctrl to lean. In flight dedicated pitch keys take priority.", default_text: "C" },
    ControlMeta { key: "Block", aliases: &[], label: "Block / Counter", about: "Fist-fight block and counter on foot (the pad's A in a fight). While focused on someone E is B instead.", default_text: "E" },
    ControlMeta { key: "Crouch", aliases: &[], label: "Crouch only", about: "Crouches on foot and nothing else; LS prompts show the LS key (C). Ctrl on the LS line counts as this unless a Crouch line is given.", default_text: "Ctrl" },
    ControlMeta { key: "RS", aliases: &[], label: "Look behind", about: "Xbox Right Stick click.", default_text: "Mouse3" },
    ControlMeta { key: "Focus", aliases: &[], label: "Focus / Special (LS+RS)", about: "1-button LS + RS press simultaneously.", default_text: "CapsLock" },
    ControlMeta { key: "Menu", aliases: &[], label: "Pause game", about: "Open pause menu.", default_text: "Esc" },
    ControlMeta { key: "View", aliases: &[], label: "Map / View", about: "Map and camera controls through the game’s View button.", default_text: "M" },
    ControlMeta { key: "DpadUp", aliases: &[], label: "Phone / Focus from vehicle", about: "Hold while driving and looking at a person to open their dialogue prompts.", default_text: "Up" },
    ControlMeta { key: "ShowHud", aliases: &[], label: "Show game HUD / minimap", about: "Reveals the game HUD with the same D-Pad Down action used by the Down arrow.", default_text: "Backslash" },
    ControlMeta { key: "DpadDown", aliases: &[], label: "D-Pad Down", about: "D-Pad Down / Quick Navigation.", default_text: "Down" },
    ControlMeta { key: "DpadLeft", aliases: &[], label: "D-Pad Left", about: "D-Pad Left / Vehicle Menu.", default_text: "Left" },
    ControlMeta { key: "DpadRight", aliases: &[], label: "D-Pad Right / Interact", about: "Hold to open the partner menu. To switch characters when available, hold it and press the RB binding (Q by default).", default_text: "Right" },
    ControlMeta { key: "Horn", aliases: &[], label: "Horn", about: "Sound the horn while driving. Ctrl and Shift are reserved for leaning by default.", default_text: "N" },
    ControlMeta { key: "Handbrake", aliases: &[], label: "Driving Handbrake (A)", about: "Land-vehicle handbrake when KeyboardDriving=1 (boats keep Space=X to jump).", default_text: "Space" },
    ControlMeta { key: "AircraftYawLeft", aliases: &["aircraft_yaw_left", "YawLeft"], label: "Aircraft Yaw Left (X)", about: "Yaw left in aircraft when KeyboardDriving=1 (Space fires RB when Q is yaw).", default_text: "Q" },
    ControlMeta { key: "AircraftYawRight", aliases: &["aircraft_yaw_right", "YawRight"], label: "Aircraft Yaw Right (B)", about: "Yaw right in aircraft when KeyboardDriving=1 (default E; Delete disables).", default_text: "E" },
    ControlMeta { key: "AircraftPitchForward", aliases: &["AircraftPitchDown"], label: "Aircraft Throttle Up / Pitch Forward", about: "Shift is throttle (right trigger) while Ctrl is brake (left trigger) and W/S pitch. Bind other keys here and below to make these two pitch (lower/raise the nose) and W/S the throttle.", default_text: "Shift" },
    ControlMeta { key: "AircraftPitchBack", aliases: &["AircraftPitchUp"], label: "Aircraft Throttle Down / Pitch Back", about: "With the default Shift and Ctrl this is the brake (left trigger). Other keys raise the nose. Clear either to restore W/S for pitch.", default_text: "Ctrl" },
    ControlMeta { key: "AircraftRollLeft", aliases: &[], label: "Aircraft Roll Left", about: "Pilot-only bank left. Bind both roll directions to replace the shared movement axis in flight.", default_text: "none" },
    ControlMeta { key: "AircraftRollRight", aliases: &[], label: "Aircraft Roll Right", about: "Pilot-only bank right. Unbound keeps the shared movement axis; walking and driving never change.", default_text: "none" },
    ControlMeta { key: "AircraftFire", aliases: &[], label: "Aircraft Fire Override", about: "Pilot-only weapon fire (RB), independent of yaw keys. None keeps the original fire mapping.", default_text: "none" },
    ControlMeta { key: "AircraftGear", aliases: &["aircraft_gear", "LandingGear"], label: "Aircraft Landing Gear (LS)", about: "Toggle landing gear while piloting. This key takes priority over Quick Throw.", default_text: "G" },
    ControlMeta { key: "Headlights", aliases: &["headlights"], label: "Vehicle Headlights (Native)", about: "Native PC headlights toggle in cars without ducking (requires NativeActions=1).", default_text: "H" },
    ControlMeta { key: "QuickThrow", aliases: &["quick_throw"], label: "Detonate explosives", about: "Detonate placed explosives directly (requires NativeActions=1). The bindings file uses QuickThrow for this setting.", default_text: "G" },
    ControlMeta { key: "SwitchShoulder", aliases: &["switch_shoulder"], label: "Switch Shoulder (Aiming)", about: "Native PC camera shoulder swap while aiming on foot without jumping (requires NativeActions=1).", default_text: "X" },
    ControlMeta { key: "Dive", aliases: &["dive"], label: "Swim Dive (Native)", about: "Native PC underwater dive key while swimming (requires NativeActions=1).", default_text: "Ctrl" },
    ControlMeta { key: "VehicleAim", aliases: &["vehicle_aim"], label: "Vehicle Drive-By Aim", about: "Native PC car/boat drive-by aim without braking or opening Weapon Wheel (requires NativeActions=1).", default_text: "Mouse2" },
    ControlMeta { key: "CameraView", aliases: &["camera_view"], label: "Camera View / Cinematic (hold)", about: "Native PC camera view change; hold for the cinematic camera (requires NativeActions=1; none turns it off).", default_text: "V" },
    ControlMeta { key: "LookBehind", aliases: &["look_behind"], label: "Look Behind (Vehicle)", about: "Native PC look behind in vehicles (requires NativeActions=1; none turns it off).", default_text: "B" },
    ControlMeta { key: "RadioNext", aliases: &["radio_next"], label: "Radio Next Station", about: "Native PC next radio station in vehicles (requires NativeActions=1; none turns it off).", default_text: "Period" },
    ControlMeta { key: "RadioPrev", aliases: &["radio_prev"], label: "Radio Previous Station", about: "Native PC previous radio station in vehicles (requires NativeActions=1; none turns it off).", default_text: "Comma" },
    ControlMeta { key: "Holster", aliases: &["holster"], label: "Holster / Unholster Weapon", about: "Native PC holster toggle on foot (requires NativeActions=1; none turns it off).", default_text: "Z" },
    ControlMeta { key: "PrevWeapon", aliases: &["prev_weapon"], label: "Previous Weapon (Quick Select)", about: "Native PC previous-weapon tap, same as wheel up on foot (requires NativeActions=1; none turns it off).", default_text: "Mouse4" },
    ControlMeta { key: "RightStickMouse", aliases: &["right_stick_mouse"], label: "Mouse -> Right Stick", about: "Hold under NativeAim=1 for a steady 360-degree Right Stick with mouse (hotwiring/lockpicking/fishing).", default_text: "Alt" },
    ControlMeta { key: "LookUp", aliases: &[], label: "Right Stick Up (Minigame)", about: "Keyboard Right Stick up fallback. Hold the mouse right-stick modifier (default Alt) for full WASD in vehicles.", default_text: "I" },
    ControlMeta { key: "LookDown", aliases: &[], label: "Right Stick Down (Minigame)", about: "Keyboard Right Stick down fallback (hotwiring/lockpicking).", default_text: "K" },
    ControlMeta { key: "LookLeft", aliases: &[], label: "Right Stick Left (Minigame)", about: "Keyboard Right Stick left fallback (hotwiring/lockpicking).", default_text: "J" },
    ControlMeta { key: "LookRight", aliases: &[], label: "Right Stick Right (Minigame)", about: "Keyboard Right Stick right fallback (hotwiring/lockpicking).", default_text: "L" },
];

// Native look's default when a live edit removes AimSensitivity.
const DEFAULT_AIM_SENSITIVITY: f32 = 0.0015;

const DEFAULT_BINDINGS_INI: &str = "\
# Save to reload bindings while playing, or use F1 -> Controls.
# Restart to change Enabled, NativeAim, MenuMouse or prompt icons.
# Ctrl+Alt+F5 = on-foot mode, Ctrl+Alt+F6 = cursor lock, Ctrl+Alt+F8 = auto-center.
# [ and ] adjust AimSensitivity.
Sensitivity = 0.135
NativeAim = 1
AimSensitivity = 0.0015
InvertY = 0
MenuMouse = 1
Prompts = auto
# Omega keys press literal pad buttons. 1 follows the game's controller preset instead.
AutoPadLayout = 1
SettingsMenu = F1
StatsOverlay = F3
KeyboardDriving = 1
VehicleAutoCenter = auto
NativeActions = 1
WheelWeaponSwitch = 1
Headlights = H
QuickThrow = G
SwitchShoulder = X
Dive = Ctrl
VehicleAim = Mouse2
CameraView = V
LookBehind = B
RadioNext = Period
RadioPrev = Comma
Holster = Z
PrevWeapon = Mouse4
Handbrake = Space
AircraftYawLeft = Q
AircraftYawRight = E
AircraftPitchForward = Shift
AircraftPitchBack = Ctrl
AircraftGear = G
Focus = CapsLock
RightStickMouse = Alt
MoveUp = W
MoveDown = S
MoveLeft = A
MoveRight = D
Sprint = Shift
SprintMode = console
RT = Mouse1
LT = Mouse2
A = Enter
B = R, Backspace, C
X = Space
Y = F
LB = Tab
RB = Q
LS = C
Crouch = Ctrl
Block = E
RS = Mouse3
Horn = E
Menu = Esc
View = M
DpadUp = Up
DpadDown = Down
ShowHud = Backslash
DpadLeft = Left
DpadRight = Right
LookUp = I
LookDown = K
LookLeft = J
LookRight = L
";

/// Vodka's own default keys. A file without `AutoPadLayout` follows the
/// game's controller preset only when its keys are these (the upstream rule).
const UPSTREAM_BINDINGS_INI: &str = "\
# Save to reload bindings while playing, or use F10 -> Key bindings.
# Restart to change Enabled, NativeAim, MenuMouse or prompt icons.
# Live hotkeys: F5 = on-foot mode, F6 = cursor lock, F8 = auto-center, [/] = AimSensitivity
Sensitivity = 0.135
NativeAim = 1
AimSensitivity = 0.0015
InvertY = 0
MenuMouse = 1
Prompts = auto
# Set to 0 when your on-foot bindings already match the game controller layout.
AutoPadLayout = 1
KeyboardDriving = 1
VehicleAutoCenter = auto
# Keyboard gas ramp: milliseconds for W to reach full throttle (0 = off, full gas at once).
# 700 is a good starting point.
GasRiseMs = 0
# Milliseconds for the gas to ease back to zero after release (0 = at once).
GasFallMs = 250
NativeActions = 1
AircraftTenkeyless = 0
WheelWeaponSwitch = 1
Headlights = H
QuickThrow = G
SwitchShoulder = X
Dive = Ctrl
VehicleAim = Mouse2
Horn = N
Handbrake = Space
AircraftYawLeft = Q
AircraftYawRight = E
AircraftPitchForward = Shift
AircraftPitchBack = Ctrl
AircraftGear = G
Focus = CapsLock, Mouse4
RightStickMouse = Alt
MoveUp = W
MoveDown = S
MoveLeft = A
MoveRight = D
Sprint = none
SprintMode = tap
RT = Mouse1
LT = Mouse2
A = Shift, Enter
B = R, Backspace
X = Space, X
Y = F
LB = Tab
RB = Q, Mouse5
LS = Ctrl
RS = C, Mouse3
Menu = Esc
View = V
DpadUp = Up
DpadDown = Down
DpadLeft = Left
DpadRight = E, Right
LookUp = I
LookDown = K
LookLeft = J
LookRight = L
";

/// The native look's settings; `None` while mouse and keyboard is off.
pub(crate) fn aim_settings() -> Option<AimSettings> {
    load_bindings().map(|b| b.aim)
}

/// Vehicle driving and camera auto-center settings; `None` while mouse and keyboard is off.
pub(crate) fn vehicle_settings() -> Option<VehicleSettings> {
    load_bindings().map(|b| b.vehicle)
}

/// Surgical native-action bridge settings; `None` while mouse and keyboard is off.
pub(crate) fn native_action_settings() -> Option<NativeActionSettings> {
    let cfg = load_bindings().map(|b| b.native_actions)?;
    Some(match kbm::active() {
        Some(profile) => native_own_keys(&profile, cfg),
        None => cfg,
    })
}

/// The native slots poll independently from the virtual pad. Apply the
/// same pilot overrides there so G cannot toggle gear and QuickThrow together.
pub(crate) fn pilot_native_actions(cfg: NativeActionSettings, seat: Seat, held: impl Fn(u8) -> bool) -> NativeActionSettings {
    if kbm::active().is_some() {
        return cfg;
    }
    let Some(b) = load_bindings() else { return cfg };
    let manual = manual_stick_held(&b, user_unlocked(), &held);
    let seat = control_seat(
        seat, crate::vehicle::keyboard_driving(), force_on_foot_mode() || manual,
        crate::native_actions::right_stick_context(|| seat),
    );
    pilot_native_settings(&b, cfg, seat, held)
}

fn pilot_native_settings(b: &Bindings, cfg: NativeActionSettings, seat: Seat, held: impl Fn(u8) -> bool) -> NativeActionSettings {
    if !seat.is_aircraft() { return cfg }
    let quick_nav = b.buttons.iter().any(|&(vk, bit)| bit == DOWN && held(vk));
    let overlay = quick_nav || (b.tenkeyless_flight.is_some() && crate::mouselook::radial_wheel_active());
    let flight = b.flight_for(seat, overlay);
    let mut cfg = flight.native(cfg);
    if !quick_nav {
        [cfg.aircraft_yaw_left, cfg.aircraft_yaw_right] = flight.yaw;
    }
    cfg
}

fn flag(input: &str) -> Option<bool> {
    match input.trim().to_ascii_lowercase().as_str() {
        "1" | "on" | "true" | "yes" => Some(true),
        "0" | "off" | "false" | "no" => Some(false),
        _ => None,
    }
}

fn is_unbound(input: &str) -> bool {
    matches!(input.trim().to_ascii_lowercase().as_str(), "" | "none" | "unbound" | "off")
}

#[derive(Clone)]
struct Bindings {
    enabled: bool,
    buttons: Vec<(u8, u32)>,
    /// Directly reachable digital buttons and triggers, before layout routing.
    bound_pad: u32,
    axes: [Vec<u8>; AXES.len()],
    sensitivity: f32,
    /// Optional auto-sprint keys, independent of the direct A binding.
    sprint: Vec<u8>,
    show_hud: u8,
    sprint_mode: SprintMode,
    aim: AimSettings,
    vehicle: VehicleSettings,
    native_actions: NativeActionSettings,
    prompts: PromptMode,
    /// Follow the game's on-foot button layout unless the user mapped it directly.
    auto_pad_layout: bool,
    /// 1-button Focus / Special (`LS + RS` simultaneously; default CapsLock).
    focus: Vec<u8>,
    /// Omega: Focus keys toggle the press (`FocusMode = toggle`, default) instead of
    /// holding it (`hold`).
    focus_toggle: bool,
    /// Omega: fist-fight block and counter keys (`Block`, default E).
    block: Vec<u8>,
    /// Omega: crouch-only keys (`Crouch`; by default the Ctrl keys of the `LS`
    /// line): native crouch on foot, never another LS action, and no LS prompt cap.
    crouch: Vec<u8>,
    /// Land-vehicle handbrake key (`Seat::Driver` -> `A`; default Space; yields to `X`
    /// on boats for boat-to-boat jump and in Cinematic Camera for Auto Drive).
    handbrake: u8,
    /// Buttons needing filtered keys when no driving action claims them.
    land_literals: Vec<u8>,
    boat_literals: Vec<u8>,
    horn: u8,
    /// Aircraft yaw left / right keys (`Seat::AircraftPilot` -> `X` / `B`; default Q / E).
    aircraft_yaw_left: u8,
    aircraft_yaw_right: u8,
    aircraft_gear: u8,
    aircraft_fire: u8,
    flight: FlightControls,
    /// Drones keep the stock flight controls even when `flight` is customized.
    drone_flight: FlightControls,
    aircraft_tenkeyless: bool,
    tenkeyless_flight: Option<FlightControls>,
    /// Modifier held under `NativeAim = 1` to steer the analog Right Stick with the mouse
    /// (carjacking / lockpicking / fishing; default Alt).
    right_stick_mouse: u8,
    /// LT/RT holds and their top-row decrease/increase keys. Zero means unavailable.
    light_triggers: [u8; 2],
    trigger_trim: [[u8; 2]; 2],
    hotkeys: [u8; 2],
    /// Held on foot to push the left stick only part way, so the character
    /// strolls instead of walking briskly (`Walk`; default none). Zero means unbound.
    walk: u8,
    /// How far the left stick goes while `walk` is held (`WalkScale`, 0.1..=1.0 or
    /// 10%..=100%, default 0.3).
    walk_scale: f32,
}

impl Bindings {
    fn resolve_flight(&mut self) {
        self.flight = FlightControls::resolve(self, FlightLayout::Pilot);
        self.drone_flight = FlightControls::resolve(self, FlightLayout::Drone);
        self.tenkeyless_flight = None;
        if self.native_actions.aircraft_bumper_yaw && self.aircraft_tenkeyless {
            let alternate = FlightControls::resolve(self, FlightLayout::Tenkeyless);
            if !alternate.pitch[0].is_empty() && !alternate.roll[0].is_empty() {
                self.tenkeyless_flight = Some(alternate);
            } else {
                tracing::warn!("AircraftTenkeyless needs four compatible keyboard look directions; using the regular aircraft bindings");
            }
        }
    }

    fn flight_for(&self, seat: Seat, overlay: bool) -> &FlightControls {
        if seat == Seat::DronePilot {
            return &self.drone_flight;
        }
        if !overlay && let Some(flight) = &self.tenkeyless_flight {
            return flight;
        }
        &self.flight
    }
}

const STOCK_AIRCRAFT_YAW: [u8; 2] = [b'Q', b'E'];
const STOCK_AIRCRAFT_PITCH: [u8; 2] = [0x10, 0x11]; // Shift, Ctrl
const STOCK_AIRCRAFT_GEAR: u8 = b'G';

/// Resolve collisions once per bindings revision. Keep the original lists for
/// F10, including alternates that may become available after another edit.
#[derive(Clone, Default)]
struct FlightControls {
    pitch: [Vec<u8>; 2],
    yaw: [u8; 2],
    roll: [Vec<u8>; 2],
    fire: u8,
    gear: u8,
    consumed: Vec<u8>,
    fire_fallback: u8,
    caps: larp_game::prompts::KeyCapLayout,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FlightLayout {
    Drone,
    Pilot,
    Tenkeyless,
}

impl FlightControls {
    fn resolve(b: &Bindings, layout: FlightLayout) -> Self {
        let drone = layout == FlightLayout::Drone;
        let tenkeyless = layout == FlightLayout::Tenkeyless;
        let extras = !drone && b.native_actions.aircraft_bumper_yaw;
        let yaw = if drone { STOCK_AIRCRAFT_YAW } else { [b.aircraft_yaw_left, b.aircraft_yaw_right] };
        let gear = if drone { STOCK_AIRCRAFT_GEAR } else { b.aircraft_gear };
        let fire = if extras { b.aircraft_fire } else { 0 };
        let overlaps = |a, b| key_sides(a).iter().any(|side| key_sides(b).contains(side));
        let occupied = |vk, include_look| {
            // Host shortcuts and the sensitivity brackets run before gameplay sampling
            // or change modes. They cannot supply a reliable flight control.
            if matches!(vk, 0x74..=0x77 | 0x79 | 0xDB | 0xDD) || super::shortcut(vk) {
                return true;
            }
            yaw.into_iter().chain([b.right_stick_mouse])
                .chain(b.axes[..if include_look { 10 } else { 6 }].iter().flatten().copied())
                .chain(b.focus.iter().copied())
                .any(|other| overlaps(vk, other))
        };
        let axis_occupied = |vk| occupied(vk, !tenkeyless)
            || tenkeyless && (is_mouse_button(vk) || matches!(vk, WHEEL_UP | WHEEL_DOWN));
        // LookUp/Down and LookLeft/Right supply the alternate axes by direction.
        let (pitch, roll): ([&[u8]; 2], [&[u8]; 2]) = if drone {
            ([&STOCK_AIRCRAFT_PITCH[..1], &STOCK_AIRCRAFT_PITCH[1..]], [&[], &[]])
        } else if tenkeyless {
            ([&b.axes[9], &b.axes[8]], [&b.axes[6], &b.axes[7]])
        } else if extras {
            ([&b.axes[10], &b.axes[11]], [&b.axes[12], &b.axes[13]])
        } else {
            ([&b.axes[10], &b.axes[11]], [&[], &[]])
        };
        // Don't take a custom exit, camera or other button for landing gear.
        let mut flight = Self::default();
        // An explicit fire key can replace X/RB on the aircraft, but never
        // take exit, camera, throttle, look, pitch, roll or landing gear.
        if fire != 0 && !occupied(fire, true)
            && !overlaps(fire, gear)
            && !b.axes[10..].iter().flatten().any(|&vk| overlaps(vk, fire))
            && !b.buttons.iter().any(|&(vk, bit)| bit != X && bit != RIGHT_SHOULDER && overlaps(vk, fire))
        {
            flight.fire = fire;
        }
        if !occupied(gear, true)
            && !b.buttons.iter().any(|&(key, bit)| bit != LEFT_STICK && overlaps(key, gear))
        {
            flight.gear = gear;
        }
        for (direction, keys) in flight.pitch.iter_mut().enumerate() {
            for &vk in pitch[direction] {
                // Stock Shift/A and Ctrl/LS yield only the side used for pitch.
                let conflicts = b.buttons.iter().any(|&(key, bit)| {
                    overlaps(vk, key) && !(bit == A && overlaps(vk, 0x10))
                        && !(bit == LEFT_STICK && overlaps(vk, 0x11) && flight.gear != 0)
                });
                if !conflicts && !axis_occupied(vk) && !overlaps(vk, flight.gear)
                    && !pitch[1 - direction].iter().any(|&other| overlaps(vk, other))
                    && !(tenkeyless && roll.iter().copied().flatten().any(|&other| overlaps(vk, other)))
                {
                    keys.push(vk);
                }
            }
        }
        if flight.pitch.iter().any(Vec::is_empty) {
            // A missing or unusable direction keeps the original stick and triggers.
            flight.pitch = Default::default();
        } else {
            for &vk in b.axes[4..6].iter().chain(&flight.pitch).flatten() {
                flight.consumed.extend(key_sides(vk));
            }
        }
        if flight.gear != 0 {
            flight.consumed.extend(key_sides(flight.gear));
        }
        // Apply legacy pitch, throttle and gear exclusions before claiming the
        // shared steering keys for separate roll. A/D can then still supply yaw.
        flight.yaw = yaw.map(|vk| flight.remaining(vk));
        for (direction, keys) in flight.roll.iter_mut().enumerate() {
            for &vk in roll[direction] {
                if !axis_occupied(vk) && !overlaps(vk, flight.gear) && !overlaps(vk, flight.fire)
                    && !pitch.iter().copied().flatten().any(|&other| overlaps(vk, other))
                    && !roll[1 - direction].iter().any(|&other| overlaps(vk, other))
                    && !b.buttons.iter().any(|&(other, _)| overlaps(vk, other))
                {
                    keys.push(vk);
                }
            }
        }
        if flight.roll.iter().any(Vec::is_empty) {
            flight.roll = Default::default();
        } else {
            // Consume the old steering axis only in the pilot seat. Its
            // A/D keys may now supply yaw without simultaneously banking.
            for &vk in b.axes[2..4].iter().chain(&flight.roll).flatten() {
                flight.consumed.extend(key_sides(vk));
            }
        }
        // Resolve the existing pilot-only Space fallback once, so its
        // prompt and its button use the same decision (#1164, cf. #1084).
        let yaw_stole_rb = b.buttons.iter().any(|&(vk, bit)| {
            bit == RIGHT_SHOULDER && vk != 0 && yaw.contains(&vk)
        });
        let space_is_only_x = b.buttons.contains(&(0x20, X))
            && !b.buttons.iter().any(|&(vk, bit)| vk == 0x20 && bit != X);
        if flight.fire == 0 && yaw_stole_rb && space_is_only_x && !yaw.contains(&0x20) {
            flight.fire_fallback = 0x20;
            // The stock X and RB caps already carry Space and Q. Swap them
            // only when those exact primary keys trade places in flight.
            let first = |bit| b.buttons.iter().find(|&&(_, button)| button == bit).map(|&(vk, _)| vk);
            if first(X) == Some(0x20) && first(RIGHT_SHOULDER) == Some(yaw[0])
                && flight.remaining(0x20) != 0 && flight.remaining(yaw[0]) != 0
            {
                flight.caps = larp_game::prompts::KeyCapLayout::foot(|source| match source {
                    7 => 11, 11 => 7, other => other,
                });
            }
        }
        flight
    }

    /// Omega: the pitch keys are the old default pair (Shift and Ctrl), which now fly the
    /// throttle (right and left trigger) while W and S pitch (the left stick's up and down):
    /// the helicopter and plane layout. Any other pitch keys keep the old layout, W and S
    /// the throttle and those keys the pitch. `OMEGA_AIRCRAFT_THROTTLE_KEYS=0` keeps the old
    /// layout for the default pair too.
    fn throttle(&self) -> bool {
        static ON: OnceLock<bool> = OnceLock::new();
        *ON.get_or_init(|| !std::env::var("OMEGA_AIRCRAFT_THROTTLE_KEYS").is_ok_and(|v| v.trim() == "0"))
            && self.pitch[0] == [0x10] && self.pitch[1] == [0x11]
    }

    /// Remove only claimed physical keys, e.g. RShift still works for a
    /// generic Shift action when only LShift is used for pitch.
    fn remaining(&self, vk: u8) -> u8 {
        let [l, r] = key_sides(vk);
        match (self.consumed.contains(&l), self.consumed.contains(&r)) {
            (true, true) => 0,
            (true, false) => r,
            (false, true) => l,
            (false, false) => vk,
        }
    }

    fn native(&self, mut cfg: NativeActionSettings) -> NativeActionSettings {
        let remaining = |vk| if self.fire != 0 && vk == self.fire { 0 } else { self.remaining(vk) };
        cfg.quick_throw = remaining(cfg.quick_throw);
        cfg.headlights = remaining(cfg.headlights);
        cfg.switch_shoulder = remaining(cfg.switch_shoulder);
        cfg.dive = remaining(cfg.dive);
        cfg.reserve_wheel_up = remaining(WHEEL_UP) == 0;
        cfg.reserve_wheel_down = remaining(WHEEL_DOWN) == 0;
        cfg
    }
}

fn key(name: &str) -> Option<u8> {
    let name = name.trim().to_ascii_uppercase();
    if name.len() == 1 && name.as_bytes()[0].is_ascii_alphanumeric() {
        return Some(name.as_bytes()[0]);
    }
    if let Some(hex) = name.strip_prefix("0X") {
        // `from_str_radix` takes a leading sign, so `0x+41` would read as 0x41.
        if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        return u8::from_str_radix(hex, 16).ok().filter(|v| *v > 0 && *v < 255);
    }
    Some(match name.as_str() {
        "MOUSE1" | "LMB" | "LEFTMOUSE" => 1,
        "MOUSE2" | "RMB" | "RIGHTMOUSE" => 2,
        "MOUSE3" | "MMB" => 4,
        "MOUSE4" | "MB4" | "XBUTTON1" => 5,
        "MOUSE5" | "MB5" | "XBUTTON2" => 6,
        "WHEELUP" => WHEEL_UP,
        "WHEELDOWN" => WHEEL_DOWN,
        "BACKSPACE" | "BKSP" | "BACK" => 8,
        "TAB" => 9,
        "ENTER" | "RETURN" => 13,
        "SHIFT" => 16,
        "LSHIFT" | "LEFT_SHIFT" | "LEFTSHIFT" => 0xA0,
        "RSHIFT" | "RIGHT_SHIFT" | "RIGHTSHIFT" => 0xA1,
        "CTRL" | "CONTROL" => 17,
        "LCTRL" | "LCONTROL" | "LEFT_CTRL" | "LEFTCTRL" => 0xA2,
        "RCTRL" | "RCONTROL" | "RIGHT_CTRL" | "RIGHTCTRL" => 0xA3,
        "ALT" | "MENU" => 18,
        "LALT" | "LMENU" | "LEFT_ALT" | "LEFTALT" => 0xA4,
        "RALT" | "RMENU" | "RIGHT_ALT" | "RIGHTALT" => 0xA5,
        "CAPSLOCK" | "CAPS" => 0x14,
        "ESC" | "ESCAPE" => 27,
        "SPACE" | "SPACEBAR" => 32,
        "PAGEUP" | "PGUP" => 0x21,
        "PAGEDOWN" | "PGDN" => 0x22,
        "END" => 0x23,
        "HOME" => 0x24,
        "LEFT" | "ARROW_LEFT" => 37,
        "UP" | "ARROW_UP" => 38,
        "RIGHT" | "ARROW_RIGHT" => 39,
        "DOWN" | "ARROW_DOWN" => 40,
        "INSERT" | "INS" => 0x2D,
        "DELETE" | "DEL" => 0x2E,
        "NUM0" | "NUMPAD0" => 0x60,
        "NUM1" | "NUMPAD1" => 0x61,
        "NUM2" | "NUMPAD2" => 0x62,
        "NUM3" | "NUMPAD3" => 0x63,
        "NUM4" | "NUMPAD4" => 0x64,
        "NUM5" | "NUMPAD5" => 0x65,
        "NUM6" | "NUMPAD6" => 0x66,
        "NUM7" | "NUMPAD7" => 0x67,
        "NUM8" | "NUMPAD8" => 0x68,
        "NUM9" | "NUMPAD9" => 0x69,
        "F1" => 0x70,
        "F2" => 0x71,
        "F3" => 0x72,
        "F4" => 0x73,
        "F5" => 0x74,
        "F6" => 0x75,
        "F7" => 0x76,
        "F8" => 0x77,
        "F9" => 0x78,
        "F10" => 0x79,
        "F11" => 0x7A,
        "F12" => 0x7B,
        "SEMICOLON" => 0xBA,
        "EQUALS" | "PLUS" => 0xBB,
        "COMMA" => 0xBC,
        "MINUS" => 0xBD,
        "PERIOD" | "DOT" => 0xBE,
        "SLASH" => 0xBF,
        "GRAVE" | "TILDE" => 0xC0,
        "LBRACKET" => 0xDB,
        "BACKSLASH" | "\\" => 0xDC,
        "RBRACKET" => 0xDD,
        "QUOTE" | "APOSTROPHE" => 0xDE,
        _ => return None,
    })
}

pub(crate) fn vk_name(vk: u8) -> String {
    if vk.is_ascii_uppercase() || vk.is_ascii_digit() {
        return (vk as char).to_string();
    }
    match vk {
        1 => "Mouse1".to_owned(),
        2 => "Mouse2".to_owned(),
        4 => "Mouse3".to_owned(),
        5 => "Mouse4".to_owned(),
        6 => "Mouse5".to_owned(),
        WHEEL_UP => "WheelUp".to_owned(),
        WHEEL_DOWN => "WheelDown".to_owned(),
        8 => "Backspace".to_owned(),
        9 => "Tab".to_owned(),
        13 => "Enter".to_owned(),
        16 => "Shift".to_owned(),
        0xA0 => "LShift".to_owned(),
        0xA1 => "RShift".to_owned(),
        17 => "Ctrl".to_owned(),
        0xA2 => "LCtrl".to_owned(),
        0xA3 => "RCtrl".to_owned(),
        18 => "Alt".to_owned(),
        0xA4 => "LAlt".to_owned(),
        0xA5 => "RAlt".to_owned(),
        0x14 => "CapsLock".to_owned(),
        27 => "Esc".to_owned(),
        32 => "Space".to_owned(),
        0x21 => "PageUp".to_owned(),
        0x22 => "PageDown".to_owned(),
        0x23 => "End".to_owned(),
        0x24 => "Home".to_owned(),
        37 => "Left".to_owned(),
        38 => "Up".to_owned(),
        39 => "Right".to_owned(),
        40 => "Down".to_owned(),
        0x2D => "Insert".to_owned(),
        0x2E => "Delete".to_owned(),
        0x60..=0x69 => format!("Num{}", vk - 0x60),
        0x70..=0x7B => format!("F{}", vk - 0x6F),
        0xBA => "Semicolon".to_owned(),
        0xBB => "Equals".to_owned(),
        0xBC => "Comma".to_owned(),
        0xBD => "Minus".to_owned(),
        0xBE => "Period".to_owned(),
        0xBF => "Slash".to_owned(),
        0xC0 => "Grave".to_owned(),
        0xDB => "LBracket".to_owned(),
        0xDC => "Backslash".to_owned(),
        0xDD => "RBracket".to_owned(),
        0xDE => "Quote".to_owned(),
        _ => format!("0x{vk:02X}"),
    }
}

fn axis_index(name: &str) -> Option<usize> {
    AXES.iter().position(|key| key.eq_ignore_ascii_case(name)).or_else(|| {
        let meta = CONTROLS.iter().find(|m| m.aliases.iter().any(|alias| alias.eq_ignore_ascii_case(name)))?;
        AXES.iter().position(|&key| key == meta.key)
    })
}

fn upsert_ini_key(text: &str, key_name: &str, aliases: &[&str], value: &str) -> String {
    let matches_target = |k: &str| {
        k.eq_ignore_ascii_case(key_name) || aliases.iter().any(|a| k.eq_ignore_ascii_case(a))
    };
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out_lines: Vec<String> = Vec::new();
    let mut replaced = false;
    for raw_line in text.trim_start_matches('\u{FEFF}').lines() {
        let code = raw_line.split('#').next().unwrap_or("").trim();
        if !code.is_empty()
            && let Some((lhs, _)) = code.split_once('=')
            && matches_target(lhs.trim())
        {
            if !replaced {
                out_lines.push(format!("{key_name} = {value}"));
                replaced = true;
            }
            continue;
        }
        out_lines.push(raw_line.to_owned());
    }
    if !replaced {
        out_lines.push(format!("{key_name} = {value}"));
        // F10 shows both defaults for files predating pitch controls. Keep
        // the other displayed key when writing the first explicit direction.
        let other_pitch = match axis_index(key_name) {
            Some(10) => Some(11),
            Some(11) => Some(10),
            _ => None,
        };
        if let Some(index) = other_pitch {
            let counterpart = AXES[index];
            if !out_lines.iter().any(|line| {
                line.split_once('=').is_some_and(|(lhs, _)| axis_index(lhs.trim()) == Some(index))
            }) && let Some(meta) = CONTROLS.iter().find(|m| m.key == counterpart) {
                out_lines.push(format!("{counterpart} = {}", meta.default_text));
            }
        }
    }
    let mut joined = out_lines.join(eol);
    joined.push_str(eol);
    joined
}

fn ensure_parent(path: &Path) -> std::io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    Ok(())
}

#[cfg(test)]
fn save_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    ensure_parent(path)?;
    let tmp = path.with_extension("ini.new");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

/// Older builds wrote their upstream defaults to disk, which took priority
/// over the later Classic defaults. Only migrate the complete stock layout.
fn migrate_stock_bindings(text: &str) -> Option<String> {
    const CHANGES: [(&str, &str, &str); 8] = [
        ("X", "Space, X", "Space"),
        ("RB", "Q, Mouse5", "Q"),
        ("RS", "C, Mouse3", "Mouse3"),
        ("DpadRight", "E, Right", "Right"),
        ("LookUp", "I", "I"),
        ("LookDown", "K", "K"),
        ("LookLeft", "J", "J"),
        ("LookRight", "L", "L"),
    ];
    let mut matches = [0; CHANGES.len()];
    for line in text.trim_start_matches('\u{FEFF}').lines() {
        let code = line.split('#').next().unwrap_or("");
        if let Some((name, value)) = code.split_once('=')
            && let Some(index) = CHANGES.iter().position(|(key, _, _)| name.trim().eq_ignore_ascii_case(key))
        {
            let expected = CHANGES[index].1;
            if !value.split(',').map(str::trim).zip(expected.split(", "))
                .all(|(a, b)| a.eq_ignore_ascii_case(b))
                || value.split(',').count() != expected.split(',').count()
            {
                return None;
            }
            matches[index] += 1;
        }
    }
    if matches.iter().any(|&count| count != 1) {
        return None;
    }
    Some(CHANGES.iter().fold(text.to_owned(), |ini, &(key, _, value)| {
        upsert_ini_key(&ini, key, &[], value)
    }))
}

fn parse(file: &str) -> Result<Bindings, String> {
    parse_bindings(file, false)
}

fn parse_bindings(file: &str, live: bool) -> Result<Bindings, String> {
    let (mut b, has_actions, explicit_layout) = decode_bindings(file)?;
    if has_actions && !explicit_layout {
        // Old custom files may already encode the player's preset. Compare
        // effective keys after legacy defaults, independently of INI order,
        // key aliases and unrelated preferences such as mouse sensitivity.
        static STOCK: OnceLock<Bindings> = OnceLock::new();
        let stock = STOCK.get_or_init(|| decode_bindings(UPSTREAM_BINDINGS_INI).expect("stock bindings").0);
        b.auto_pad_layout = b.same_keys(stock);
    }
    if live && !b.enabled {
        return Err("disabling keyboard input requires a restart".to_owned());
    }
    if has_actions || !b.enabled {
        add_t_dpad_right(file, &mut b, t_dpad_right_on());
        // After the layout check: a narrowed stick modifier is not a custom layout.
        resolve_walk(&mut b);
        return Ok(b);
    }
    if live {
        return Err("no action assignments yet".to_owned());
    }
    tracing::warn!("bindings.ini has no actions, using default keys for this session");
    let file = with_default_keys(file);
    decode_bindings(&file).map(|(mut bindings, ..)| {
        add_t_dpad_right(&file, &mut bindings, t_dpad_right_on());
        resolve_walk(&mut bindings);
        bindings
    })
}

/// `OMEGA_T_DPAD_RIGHT=0` leaves T unbound.
fn t_dpad_right_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("OMEGA_T_DPAD_RIGHT").is_ok_and(|v| v.trim() == "0"))
}

/// T is an extra D-Pad Right key next to WASD (character switch), on top of
/// the arrow keys. It is added only while D-Pad Right has a key and no other
/// line of bindings.ini names T, so a player's own T binding always wins.
fn add_t_dpad_right(file: &str, b: &mut Bindings, on: bool) {
    if !on || !b.enabled || !b.buttons.iter().any(|&(_, bit)| bit == RIGHT) {
        return;
    }
    let names_t = file.trim_start_matches('\u{FEFF}').lines().any(|line| {
        let line = line.split('#').next().unwrap_or("");
        let Some((out, keys)) = line.split_once('=') else { return false };
        !out.trim().eq_ignore_ascii_case("DpadRight")
            && keys.split([',', '+']).any(|key| key.trim().eq_ignore_ascii_case("T"))
    });
    if names_t || b.buttons.iter().any(|&(vk, _)| vk == b'T') {
        return;
    }
    b.buttons.push((b'T', RIGHT));
}

/// `Walk` and `RightStickMouse` can share a modifier (the stock stick
/// modifier is the generic Alt). When Walk is one side of it, the stick
/// modifier keeps the other side. When nothing is left to split, Walk is off.
fn resolve_walk(b: &mut Bindings) {
    if b.walk == 0 || b.right_stick_mouse == 0 {
        return;
    }
    let walk = key_sides(b.walk);
    let stick = key_sides(b.right_stick_mouse);
    if !walk.iter().any(|vk| stick.contains(vk)) {
        return;
    }
    if walk[0] == walk[1] && stick[0] != stick[1] {
        b.right_stick_mouse = if walk[0] == stick[0] { stick[1] } else { stick[0] };
        tracing::warn!("bindings.ini: RightStickMouse keeps the other side of its key so Walk can use this one");
    } else {
        tracing::warn!("bindings.ini: Walk shares its key with RightStickMouse and stays off");
        b.walk = 0;
    }
}

/// Startup has no earlier map to keep, so one unreadable line must not turn
/// keyboard and mouse off. Leave those lines out, but keep the readable keys of
/// a list. An unreadable `Enabled` still counts as off.
fn parse_at_startup(file: &str) -> Result<Bindings, String> {
    let error = match parse(file) {
        Ok(b) => return Ok(b),
        Err(error) => error,
    };
    let mut kept = String::new();
    for (i, line) in file.trim_start_matches('\u{FEFF}').lines().enumerate() {
        if decode_bindings(line).is_ok() {
            kept.push_str(line);
        } else {
            let (out, input) = line.split('#').next().and_then(|l| l.split_once('=')).unwrap_or((line, ""));
            if out.trim().eq_ignore_ascii_case("Enabled") {
                return Err(error);
            }
            let keys: Vec<_> = input.split(',').filter(|k| key(k).is_some()).collect();
            let readable = format!("{out}={}", keys.join(","));
            // Only actions take key lists. Never shorten another setting's value.
            if !keys.is_empty() && matches!(decode_bindings(&readable), Ok((_, true, _))) {
                kept.push_str(&readable);
            }
            tracing::warn!(line = i + 1, text = line.trim(), "bindings.ini: ignoring what does not read on this line");
        }
        kept.push('\n');
    }
    parse(&kept)
}

impl Bindings {
    fn active_axis_count(&self) -> usize {
        if self.native_actions.aircraft_bumper_yaw { AXES.len() } else { 12 }
    }

    fn same_keys(&self, stock: &Self) -> bool {
        let single = |b: &Self| [
            b.horn, b.handbrake, b.aircraft_yaw_left, b.aircraft_yaw_right, b.aircraft_gear,
            b.right_stick_mouse, b.native_actions.headlights, b.native_actions.quick_throw,
            b.native_actions.switch_shoulder, b.native_actions.dive, b.native_actions.vehicle_aim,
            b.native_actions.camera_view, b.native_actions.look_behind, b.native_actions.radio_next,
            b.native_actions.radio_prev, b.native_actions.holster, b.native_actions.prev_weapon,
        ];
        fn unique(keys: impl Iterator<Item = u8>) -> impl Iterator<Item = u8> {
            let mut seen = [false; 256];
            keys.filter(move |&vk| !std::mem::replace(&mut seen[usize::from(vk)], true))
        }
        fn buttons(b: &Bindings, bit: u32) -> impl Iterator<Item = u8> + '_ {
            b.buttons.iter().filter_map(move |&(vk, mask)| (bit == mask).then_some(vk))
        }
        single(self) == single(stock)
            && unique(self.focus.iter().copied()).eq(stock.focus.iter().copied())
            && unique(self.sprint.iter().copied()).eq(stock.sprint.iter().copied())
            && (!self.native_actions.aircraft_bumper_yaw || self.aircraft_fire == stock.aircraft_fire)
            && self.axes[..self.active_axis_count()].iter().zip(&stock.axes).all(|(keys, default)| {
                unique(keys.iter().copied()).eq(default.iter().copied())
            })
            && BUTTONS.iter().all(|&(_, bit)| unique(buttons(self, bit)).eq(buttons(stock, bit)))
    }
}

// Only seed a file that declares no actions at all. A partial mapping or an
// explicit unbind is a real layout. Existing preferences take precedence.
fn with_default_keys(file: &str) -> String {
    format!("{DEFAULT_BINDINGS_INI}\n{}", file.trim_start_matches('\u{FEFF}'))
}

// Older launchers could save several keys for an action with only one slot.
// Validate every token so a partial write cannot replace a good live map.
fn primary_key(input: &str) -> Option<u8> {
    if is_unbound(input) {
        return Some(0);
    }
    let mut parts = input.split(',');
    let first = key(parts.next()?)?;
    parts.all(|part| key(part).is_some()).then_some(first)
}

fn decode_bindings(file: &str) -> Result<(Bindings, bool, bool), String> {
    let mut has_actions = false;
    let mut explicit_layout = false;
    let mut b = Bindings {
        enabled: true,
        buttons: Vec::new(),
        bound_pad: 0,
        axes: Default::default(),
        sensitivity: 0.045,
        sprint: Vec::new(),
        show_hud: 0xDC,
        sprint_mode: SprintMode::default(),
        aim: AimSettings::default(),
        vehicle: VehicleSettings::default(),
        native_actions: NativeActionSettings::default(),
        prompts: PromptMode::default(),
        auto_pad_layout: true,
        focus: vec![0x14],
        focus_toggle: true,
        crouch: Vec::new(),
        block: vec![b'E'],
        handbrake: 0x20,
        land_literals: Vec::new(),
        boat_literals: Vec::new(),
        horn: b'N',
        aircraft_yaw_left: STOCK_AIRCRAFT_YAW[0],
        aircraft_yaw_right: STOCK_AIRCRAFT_YAW[1],
        aircraft_gear: STOCK_AIRCRAFT_GEAR,
        aircraft_fire: 0,
        flight: FlightControls::default(),
        drone_flight: FlightControls::default(),
        aircraft_tenkeyless: false,
        tenkeyless_flight: None,
        right_stick_mouse: 0x12,
        light_triggers: [0; 2],
        trigger_trim: [[0; 2]; 2],
        hotkeys: DEFAULT_HOTKEYS,
        walk: 0,
        walk_scale: 0.3,
    };
    let mut focus_explicit = false;
    let mut crouch_explicit: Option<Vec<u8>> = None;
    let mut block_explicit = false;
    let mut horn_explicit = false;
    let mut pitch_explicit = false;
    for (i, line) in file.trim_start_matches('\u{FEFF}').lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() || (line.starts_with('[') && line.ends_with(']')) {
            continue;
        }
        let err = || format!("line {}: {}", i + 1, line);
        let (out, input) = line.split_once('=').ok_or_else(err)?;
        let out = out.trim();
        if let Some(index) = hotkey_index(out) {
            b.hotkeys[index] = key(input).filter(|vk| (0x70..=0x7B).contains(vk))
                .ok_or_else(|| format!("{} must be a function key", HOTKEY_NAMES[index]))?;
            continue;
        }
        if out.eq_ignore_ascii_case("Enabled") {
            b.enabled = flag(input).ok_or_else(err)?;
            continue;
        }
        if out.eq_ignore_ascii_case("Sensitivity") {
            b.sensitivity =
                input.trim().parse::<f32>().ok().filter(|s| s.is_finite() && *s > 0.0).ok_or_else(err)?;
            continue;
        }
        if out.eq_ignore_ascii_case("AimSensitivity") || out.eq_ignore_ascii_case("MouseSensitivity") {
            b.aim.sensitivity = Some(
                input.trim().parse::<f32>().ok().filter(|s| s.is_finite() && *s > 0.0).ok_or_else(err)?,
            );
            continue;
        }
        if out.eq_ignore_ascii_case("NativeAim") {
            b.aim.native = flag(input).ok_or_else(err)?;
            continue;
        }
        if out.eq_ignore_ascii_case("MenuMouse") {
            b.aim.menus = flag(input).ok_or_else(err)?;
            continue;
        }
        if out.eq_ignore_ascii_case("SprintMode") {
            b.sprint_mode = SprintMode::parse(input).ok_or_else(err)?;
            continue;
        }
        if out.eq_ignore_ascii_case("FocusMode") {
            b.focus_toggle = match input.trim().to_ascii_lowercase().as_str() {
                "toggle" | "1" | "on" => true,
                "hold" | "0" | "off" => false,
                _ => return Err(err()),
            };
            continue;
        }
        if out.eq_ignore_ascii_case("Block") {
            if !block_explicit {
                b.block.clear();
                block_explicit = true;
            }
            if !is_unbound(input) {
                let keys = input.split(',').map(|k| key(k).ok_or_else(err)).collect::<Result<Vec<_>, _>>()?;
                b.block.extend(keys);
            }
            continue;
        }
        if out.eq_ignore_ascii_case("Crouch") {
            has_actions = true;
            let list = crouch_explicit.get_or_insert_with(Vec::new);
            if !is_unbound(input) {
                let keys = input.split(',').map(|k| key(k).ok_or_else(err)).collect::<Result<Vec<_>, _>>()?;
                list.extend(keys);
            }
            continue;
        }
        if out.eq_ignore_ascii_case("InvertY") {
            b.aim.invert_y = flag(input).ok_or_else(err)?;
            continue;
        }
        if out.eq_ignore_ascii_case("Prompts") {
            b.prompts = PromptMode::parse(input).ok_or_else(err)?;
            continue;
        }
        if out.eq_ignore_ascii_case("AutoPadLayout") || out.eq_ignore_ascii_case("auto_pad_layout") {
            b.auto_pad_layout = flag(input).ok_or_else(err)?;
            explicit_layout = true;
            continue;
        }
        if out.eq_ignore_ascii_case("KeyboardDriving") || out.eq_ignore_ascii_case("keyboard_driving") {
            b.vehicle.keyboard_driving = flag(input).ok_or_else(err)?;
            continue;
        }
        if out.eq_ignore_ascii_case("GasRiseMs") || out.eq_ignore_ascii_case("gas_rise_ms") {
            b.vehicle.gas_rise_ms =
                input.trim().parse::<u16>().ok().filter(|ms| *ms <= GAS_RAMP_MAX_MS).ok_or_else(err)?;
            continue;
        }
        if out.eq_ignore_ascii_case("GasFallMs") || out.eq_ignore_ascii_case("gas_fall_ms") {
            b.vehicle.gas_fall_ms =
                input.trim().parse::<u16>().ok().filter(|ms| *ms <= GAS_RAMP_MAX_MS).ok_or_else(err)?;
            continue;
        }
        if out.eq_ignore_ascii_case("VehicleAutoCenter") || out.eq_ignore_ascii_case("vehicle_auto_center") {
            b.vehicle.auto_center = AutoCenterMode::parse(input).ok_or_else(err)?;
            continue;
        }
        if out.eq_ignore_ascii_case("NativeActions") || out.eq_ignore_ascii_case("native_actions") {
            b.native_actions.enabled = flag(input).ok_or_else(err)?;
            continue;
        }
        if out.eq_ignore_ascii_case("AircraftBumperYaw") {
            b.native_actions.aircraft_bumper_yaw = flag(input).ok_or_else(err)?;
            continue;
        }
        if out.eq_ignore_ascii_case("AircraftTenkeyless") {
            b.aircraft_tenkeyless = flag(input).ok_or_else(err)?;
            continue;
        }
        if out.eq_ignore_ascii_case("WheelWeaponSwitch") || out.eq_ignore_ascii_case("wheel_weapon_switch") {
            b.native_actions.wheel_weapon_switch = flag(input).ok_or_else(err)?;
            continue;
        }
        if out.eq_ignore_ascii_case("WalkScale") || out.eq_ignore_ascii_case("walk_scale") {
            // A fraction, or a percentage with `%`. Never reject the whole
            // file over this optional setting: clamp or keep the default.
            let text = input.trim();
            let (number, percent) = match text.strip_suffix('%') {
                Some(number) => (number.trim_end(), true),
                None => (text, false),
            };
            match number.parse::<f32>().ok().filter(|s| s.is_finite()) {
                Some(value) => {
                    let value = if percent { value / 100.0 } else { value };
                    if !(0.1..=1.0).contains(&value) {
                        tracing::warn!(line = i + 1, "bindings.ini: WalkScale is kept between 0.1 and 1.0 (10% and 100%)");
                    }
                    b.walk_scale = value.clamp(0.1, 1.0);
                }
                None => tracing::warn!(line = i + 1, "bindings.ini: ignoring an unreadable WalkScale"),
            }
            continue;
        }
        let mut single = || {
            has_actions = true;
            let value = primary_key(input).ok_or_else(err)?;
            if input.contains(',') {
                tracing::warn!(action = out, "bindings.ini: using the first key for a single-key action");
            }
            Ok::<u8, String>(value)
        };
        if out.eq_ignore_ascii_case("Walk") {
            // A modifier, not an action: a file with only Walk still gets the
            // default keys. An unreadable key leaves Walk off.
            match primary_key(input) {
                Some(vk) => b.walk = vk,
                None => tracing::warn!(line = i + 1, "bindings.ini: ignoring an unreadable Walk key"),
            }
            continue;
        }
        if out.eq_ignore_ascii_case("Headlights") {
            b.native_actions.headlights = single()?;
            continue;
        }
        if out.eq_ignore_ascii_case("QuickThrow") || out.eq_ignore_ascii_case("quick_throw") {
            b.native_actions.quick_throw = single()?;
            continue;
        }
        if out.eq_ignore_ascii_case("SwitchShoulder") || out.eq_ignore_ascii_case("switch_shoulder") {
            b.native_actions.switch_shoulder = single()?;
            continue;
        }
        if out.eq_ignore_ascii_case("Dive") || out.eq_ignore_ascii_case("dive") {
            b.native_actions.dive = single()?;
            continue;
        }
        if out.eq_ignore_ascii_case("VehicleAim") || out.eq_ignore_ascii_case("vehicle_aim") {
            b.native_actions.vehicle_aim = single()?;
            continue;
        }
        if out.eq_ignore_ascii_case("CameraView") || out.eq_ignore_ascii_case("camera_view") {
            b.native_actions.camera_view = single()?;
            continue;
        }
        if out.eq_ignore_ascii_case("LookBehind") || out.eq_ignore_ascii_case("look_behind") {
            b.native_actions.look_behind = single()?;
            continue;
        }
        if out.eq_ignore_ascii_case("RadioNext") || out.eq_ignore_ascii_case("radio_next") {
            b.native_actions.radio_next = single()?;
            continue;
        }
        if out.eq_ignore_ascii_case("RadioPrev") || out.eq_ignore_ascii_case("radio_prev") {
            b.native_actions.radio_prev = single()?;
            continue;
        }
        if out.eq_ignore_ascii_case("Holster") || out.eq_ignore_ascii_case("holster") {
            b.native_actions.holster = single()?;
            continue;
        }
        if out.eq_ignore_ascii_case("PrevWeapon") || out.eq_ignore_ascii_case("prev_weapon") {
            b.native_actions.prev_weapon = single()?;
            continue;
        }
        if out.eq_ignore_ascii_case("Focus") {
            has_actions = true;
            if !focus_explicit {
                b.focus.clear();
                focus_explicit = true;
            }
            if !is_unbound(input) {
                let keys = input.split(',').map(|k| key(k).ok_or_else(err)).collect::<Result<Vec<_>, _>>()?;
                b.focus.extend(keys);
            }
            continue;
        }
        if out.eq_ignore_ascii_case("Horn") {
            b.horn = single()?;
            horn_explicit = true;
            continue;
        }
        if out.eq_ignore_ascii_case("Handbrake") {
            b.handbrake = single()?;
            continue;
        }
        if out.eq_ignore_ascii_case("AircraftYawLeft")
            || out.eq_ignore_ascii_case("aircraft_yaw_left")
            || out.eq_ignore_ascii_case("YawLeft")
        {
            b.aircraft_yaw_left = single()?;
            continue;
        }
        if out.eq_ignore_ascii_case("AircraftYawRight")
            || out.eq_ignore_ascii_case("aircraft_yaw_right")
            || out.eq_ignore_ascii_case("YawRight")
        {
            b.aircraft_yaw_right = single()?;
            continue;
        }
        if out.eq_ignore_ascii_case("AircraftGear")
            || out.eq_ignore_ascii_case("aircraft_gear")
            || out.eq_ignore_ascii_case("LandingGear")
        {
            b.aircraft_gear = single()?;
            continue;
        }
        if out.eq_ignore_ascii_case("AircraftFire") {
            b.aircraft_fire = single()?;
            continue;
        }
        if out.eq_ignore_ascii_case("RightStickMouse") || out.eq_ignore_ascii_case("right_stick_mouse") {
            b.right_stick_mouse = single()?;
            continue;
        }
        if out.eq_ignore_ascii_case("ShowHud") {
            b.show_hud = single()?;
            continue;
        }
        let target_is_sprint = out.eq_ignore_ascii_case("Sprint");
        let target_btn = BUTTONS.iter().find(|(name, _)| name.eq_ignore_ascii_case(out)).map(|(_, bit)| *bit);
        let target_axis = axis_index(out);
        if !target_is_sprint && target_btn.is_none() && target_axis.is_none() {
            tracing::warn!(line = i + 1, key = out, "bindings.ini: ignoring unknown key");
            continue;
        }
        has_actions = true;
        let keys = if is_unbound(input) {
            Vec::new()
        } else {
            input.split(',').map(|k| key(k).ok_or_else(err)).collect::<Result<Vec<_>, _>>()?
        };
        if target_is_sprint {
            b.sprint.extend(keys);
        } else if let Some(bit) = target_btn {
            b.buttons.extend(keys.into_iter().map(|k| (k, bit)));
        } else if let Some(index) = target_axis {
            pitch_explicit |= (10..12).contains(&index);
            b.axes[index].extend(keys);
        }
    }
    // Legacy files get both defaults. A partial custom pair must not silently
    // claim a second key or make it impossible to pitch in one direction.
    if !pitch_explicit {
        b.axes[10].push(STOCK_AIRCRAFT_PITCH[0]);
        b.axes[11].push(STOCK_AIRCRAFT_PITCH[1]);
    }
    if !cfg!(test) {
        force_console_sprint(&mut b);
    }
    migrate_sprint_on_ls(&mut b);
    split_crouch_keys(&mut b, crouch_explicit, crouch_key_enabled());
    b.bound_pad = b.buttons.iter().fold(0, |mask, &(_, bit)| mask | bit)
        | if b.axes[0].is_empty() { 0 } else { LT }
        | if b.axes[1].is_empty() { 0 } else { RT };
    b.resolve_flight();
    let axes = &b.axes[..b.active_axis_count()];
    let occupied = |key| {
        b.buttons.iter().any(|&(vk, _)| vk == key)
            || axes.iter().any(|axis| axis.contains(&key))
            || (b.native_actions.aircraft_bumper_yaw && b.aircraft_fire == key)
            || b.sprint.contains(&key)
            || b.focus.contains(&key)
            || [
                b.handbrake, b.aircraft_yaw_left, b.aircraft_yaw_right, b.aircraft_gear, b.right_stick_mouse,
                b.native_actions.headlights, b.native_actions.quick_throw, b.native_actions.switch_shoulder,
                b.native_actions.dive, b.native_actions.vehicle_aim,
                b.native_actions.camera_view, b.native_actions.look_behind, b.native_actions.radio_next,
                b.native_actions.radio_prev, b.native_actions.holster, b.native_actions.prev_weapon,
                b.walk,
            ].contains(&key)
    };
    // Older files do not declare Horn. Never take N from another action
    // (especially Y, which exits the vehicle). Honour an explicit choice.
    if !horn_explicit && occupied(b'N') {
        b.horn = 0;
    }
    // Leave explicitly disabled triggers and custom bindings alone.
    let light_key = |axis: usize, key| {
        if b.axes[axis].is_empty() || key == b.horn || occupied(key) { 0 } else { key }
    };
    b.light_triggers = [light_key(0, b'U'), light_key(1, b'O')];
    b.trigger_trim = [
        [light_key(0, b'7'), light_key(0, b'8')],
        [light_key(1, b'9'), light_key(1, b'0')],
    ];
    // Lean and horn consume keys on both seats. Boats keep the land
    // handbrake key (normally Space for X). Only substitute a filtered
    // cap on a boat if the usual first key really is taken there.
    for (bit, source) in [(A, 6), (B, 5), (X, 7)] {
        let first = b.buttons.iter().find(|&&(_, button)| button == bit).map(|&(vk, _)| vk);
        let has_literal = literal_keys(&b, bit).next().is_some();
        let taken_on_both = first.is_some_and(|vk| lean_key(vk) || vk == b.horn);
        if has_literal && taken_on_both {
            b.boat_literals.push(source);
        }
        if bit == A {
            if has_literal && (b.handbrake != 0 || taken_on_both) {
                b.land_literals.push(source);
            }
        } else if b.buttons.iter().any(|&(vk, button)| button == bit && reserved_land_key(&b, vk)) {
            b.land_literals.push(source);
        }
    }
    Ok((b, has_actions, explicit_layout))
}

struct LiveStore {
    path: PathBuf,
    // Serialize writers separately. Polls refreshing their snapshot never wait on file I/O.
    raw_text: Mutex<String>,
    bindings: Mutex<Arc<Bindings>>,
    /// As loaded: what the parts read only at startup run with.
    started: Arc<Bindings>,
}

/// Resolves an existing `bindings.ini` (env override -> package root -> exe dir ->
/// `%LOCALAPPDATA%\larp`), or picks where to auto-create one when none exists.
fn resolve_bindings_path(
    env_path: Option<PathBuf>,
    exe_dir: Option<&Path>,
    local_app_data: Option<&Path>,
) -> (PathBuf, bool) {
    if let Some(p) = env_path
        && !p.as_os_str().is_empty()
    {
        let exists = p.is_file();
        return (p, exists);
    }
    let in_bin_dir = exe_dir
        .and_then(|d| d.file_name())
        .is_some_and(|n| n.eq_ignore_ascii_case("bin"));
    let parent_root = if in_bin_dir { exe_dir.and_then(|d| d.parent()) } else { None };
    let mut candidates: Vec<PathBuf> = Vec::with_capacity(4);
    if let Some(root) = parent_root {
        candidates.push(root.join("bindings.ini"));
    }
    if let Some(dir) = exe_dir {
        candidates.push(dir.join("bindings.ini"));
    }
    if let Some(lad) = local_app_data {
        candidates.push(lad.join("larp").join("bindings.ini"));
    }
    for cand in &candidates {
        if cand.is_file() {
            return (cand.clone(), true);
        }
    }
    // None exist yet: prefer package root if `vodka.exe` lives in `bin\` beside
    // `options.ini` or `series-x.cmd`, else beside `vodka.exe`, else `%LOCALAPPDATA%\larp`.
    if let Some(root) = parent_root
        && (root.join("options.ini").is_file() || root.join("series-x.cmd").is_file())
    {
        return (root.join("bindings.ini"), false);
    }
    if let Some(dir) = exe_dir {
        return (dir.join("bindings.ini"), false);
    }
    if let Some(lad) = local_app_data {
        return (lad.join("larp").join("bindings.ini"), false);
    }
    (PathBuf::from("bindings.ini"), false)
}

fn fallback_base() -> Option<PathBuf> {
    std::env::var_os("LARP_DATA_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from))
}

/// Omega: the launcher passed the active profile's file as `DARNER_MNK_BINDINGS`
/// since v658, which this runner never read, so a default file was made
/// beside the exe and the profile's keys were ignored. Accept both names,
/// `LARP_MNK_BINDINGS` first. `OMEGA_DARNER_BINDINGS_ENV=0` reads only it.
fn bindings_env(larp: Option<std::ffi::OsString>, darner: Option<std::ffi::OsString>, accept_darner: bool) -> Option<PathBuf> {
    larp.filter(|p| !p.is_empty())
        .or_else(|| darner.filter(|p| accept_darner && !p.is_empty()))
        .map(PathBuf::from)
}

fn configured_path() -> (PathBuf, bool) {
    let env_path = bindings_env(
        std::env::var_os("LARP_MNK_BINDINGS"),
        std::env::var_os("DARNER_MNK_BINDINGS"),
        !std::env::var("OMEGA_DARNER_BINDINGS_ENV").is_ok_and(|v| v.trim() == "0"),
    );
    let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
    resolve_bindings_path(env_path, exe_dir.as_deref(), fallback_base().as_deref())
}

fn controller_prompts(b: &Bindings) -> PromptMode {
    match b.prompts {
        PromptMode::Keys => PromptMode::Auto,
        other => other,
    }
}

static STORE: OnceLock<Option<LiveStore>> = OnceLock::new();

/// Only the flight layouts cache reserved keys. Refresh an existing
/// snapshot without initializing M&K or touching the bindings file.
pub(super) fn refresh_flight_keys() {
    let Some(Some(live)) = STORE.get() else { return };
    // Serialize with a bindings edit that may already be resolving the old key.
    let _writer = live.raw_text.lock().unwrap_or_else(|e| e.into_inner());
    let mut snapshot = live.bindings.lock().unwrap_or_else(|e| e.into_inner());
    Arc::make_mut(&mut snapshot).resolve_flight();
    CONFIG_REV.fetch_add(1, Release);
}

fn create_default_bindings(path: &Path) -> bool {
    // A saved Legacy preset is the local default, including after reset.
    match ensure_parent(path).and_then(|_| crate::settings::save_ini(path, None, &local_default_bindings(path)))
    {
        Ok(()) => {
            tracing::info!(file = %path.display(), "mouse and keyboard: created default bindings.ini");
            true
        }
        Err(e) => {
            tracing::warn!(file = %path.display(), "mouse and keyboard: could not create bindings.ini: {e}");
            false
        }
    }
}

fn store() -> Option<&'static LiveStore> {
    STORE
        .get_or_init(|| {
            if std::env::var("LARP_MNK")
                .ok()
                .and_then(|v| flag(&v))
                == Some(false)
            {
                tracing::info!("mouse and keyboard: off (LARP_MNK=0)");
                return None;
            }
            let (mut path, mut exists) = configured_path();
            if !exists
                && !create_default_bindings(&path)
                && let Some(base) = fallback_base()
            {
                // An explicit override bypasses the normal search. Only seed a missing
                // fallback. An existing profile must go through the usual read and parse.
                let fallback = base.join("larp").join("bindings.ini");
                match std::fs::metadata(&fallback) {
                    Ok(meta) if meta.is_dir() => {} // Neither path is usable. Keep defaults in memory.
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        if create_default_bindings(&fallback) {
                            path = fallback;
                        }
                    }
                    _ => {
                        path = fallback;
                        exists = true;
                    }
                }
            }
            let raw_text = if exists {
                match std::fs::read_to_string(&path) {
                    Ok(text) => {
                        if let Some(classic) = migrate_stock_bindings(&text).filter(|ini| parse(ini).is_ok()) {
                            match crate::settings::save_ini(&path, Some(&text), &classic) {
                                Ok(()) => {
                                    tracing::info!(file = %path.display(), "mouse and keyboard: restored Classic bindings");
                                    classic
                                }
                                Err(error) => {
                                    tracing::warn!(%error, "could not save the Classic bindings");
                                    text
                                }
                            }
                        } else {
                            text
                        }
                    }
                    Err(e) => {
                        tracing::warn!(file = %path.display(), "mouse and keyboard: off, bindings.ini does not read: {e}");
                        return None;
                    }
                }
            } else {
                local_default_bindings(&path)
            };
            match parse_at_startup(&raw_text) {
                Ok(b) if !b.enabled => {
                    tracing::info!(file = %path.display(), "mouse and keyboard: off (Enabled = 0 in bindings.ini)");
                    None
                }
                Ok(b) => {
                    tracing::info!(
                        file = %path.display(),
                        buttons = b.buttons.len(),
                        sensitivity = b.sensitivity,
                        sprint = ?b.sprint_mode,
                        "mouse and keyboard: on, as bindings.ini binds them"
                    );
                    watch_bindings();
                    let started = Arc::new(b);
                    Some(LiveStore {
                        path,
                        raw_text: Mutex::new(raw_text),
                        bindings: Mutex::new(started.clone()),
                        started,
                    })
                }
                Err(e) => {
                    tracing::warn!(file = %path.display(), "mouse and keyboard: off, bindings.ini failed to parse: {e}");
                    None
                }
            }
        })
        .as_ref()
}

/// Thread-local cached bindings snapshot (never locks `store()` on the 8 ms poll
/// unless the file or in-game controls changed).
fn load_bindings() -> Option<Arc<Bindings>> {
    let live = store()?;
    thread_local! {
        static CACHE: std::cell::RefCell<Option<(u64, Arc<Bindings>)>> = const { std::cell::RefCell::new(None) };
    }
    let rev = CONFIG_REV.load(Acquire);
    CACHE.with(|cell| {
        if let Some((cached_rev, ref b)) = *cell.borrow()
            && cached_rev == rev
        {
            return Some(Arc::clone(b));
        }
        let guard = live.bindings.lock().unwrap_or_else(|e| e.into_inner());
        let b = Arc::clone(&guard);
        let cur_rev = CONFIG_REV.load(Acquire);
        drop(guard);
        *cell.borrow_mut() = Some((cur_rev, Arc::clone(&b)));
        Some(b)
    })
}

impl LiveStore {
    // Called with the writer lock held. Release the new revision only after the
    // snapshot and the settings read directly by native hooks are ready.
    fn publish(&self, raw: &mut String, text: String, b: Bindings) {
        *raw = text;
        let mut snapshot = self.bindings.lock().unwrap_or_else(|e| e.into_inner());
        if b.aim.sensitivity != snapshot.aim.sensitivity {
            crate::mouselook::set_sensitivity(b.aim.sensitivity.unwrap_or(DEFAULT_AIM_SENSITIVITY));
        }
        crate::mouselook::set_invert_y(b.aim.invert_y);
        crate::vehicle::set_keyboard_driving(b.vehicle.keyboard_driving);
        crate::vehicle::set_auto_center_mode(b.vehicle.auto_center);
        *snapshot = Arc::new(b);
        CONFIG_REV.fetch_add(1, Release);
    }
}

// A missing file interrupts the sequence. Two equal reads debounce editor saves
// without relying on timestamp granularity or file length.
#[derive(Default)]
struct BindingWatch {
    revision: u64,
    previous: Option<String>,
    pending: bool,
}

impl BindingWatch {
    fn observe(&mut self, revision: u64, text: Option<String>) -> Option<&str> {
        // A quick external undo can match the previous poll even though an
        // in-game save changed the live settings in between.
        if revision != self.revision || text != self.previous {
            self.revision = revision;
            self.pending = text.is_some();
            self.previous = text;
            return None;
        }
        if std::mem::take(&mut self.pending) {
            self.previous.as_deref()
        } else {
            None
        }
    }
}

#[cfg(test)]
const HOTKEY_TEST_CHILD: &str = "LARP_TEST_BINDING_HOTKEYS";

fn watch_bindings() {
    // Keep external edits pending until the isolated hotkey tests press a key.
    #[cfg(test)]
    if std::env::var_os(HOTKEY_TEST_CHILD).is_some() {
        return;
    }
    let worker = std::thread::Builder::new().name("bindings-watch".into()).spawn(move || {
        let Some(live) = store() else { return };
        let path = &live.path;
        let mut watch = BindingWatch::default();
        loop {
            std::thread::sleep(Duration::from_millis(300));
            let revision = CONFIG_REV.load(Acquire);
            let Some(text) = watch.observe(revision, std::fs::read_to_string(path).ok()) else {
                continue;
            };
            let mut raw = live.raw_text.lock().unwrap_or_else(|e| e.into_inner());
            // If an in-game save raced this read, the next disk sample wins.
            if CONFIG_REV.load(Acquire) != revision || text == raw.as_str() {
                continue;
            }
            match parse_bindings(text, true) {
                Ok(b) => {
                    live.publish(&mut raw, text.to_owned(), b);
                    tracing::info!(file = %path.display(), "reloaded keyboard and mouse bindings");
                }
                Err(error) => tracing::warn!(%error, "keeping previous keyboard and mouse bindings"),
            }
        }
    });
    if let Err(error) = worker {
        tracing::warn!(%error, "could not watch keyboard and mouse bindings");
    }
}

// Merge edits with the latest external save, even before it has been
// debounced. Never publish a new snapshot if saving failed.
fn save_edit(edit: impl FnOnce(&str) -> Result<String, String>) -> Result<PathBuf, String> {
    let live = store().ok_or("bindings.ini not active")?;
    let mut raw = live.raw_text.lock().unwrap_or_else(|e| e.into_inner());
    let previous = crate::settings::read_ini(&live.path).map_err(|e| e.to_string())?;
    let disk = previous.as_deref().unwrap_or(&raw);
    // Only expand the unchanged settings-only file that was loaded at boot.
    // An external editor may currently be writing a different, incomplete map.
    let text = if disk == *raw && matches!(decode_bindings(disk), Ok((_, false, _))) {
        edit(&with_default_keys(disk))?
    } else {
        edit(disk)?
    };
    let bindings = parse_bindings(&text, true)?;
    // A launcher or editor can change the file while we prepare the edit.
    // Keep an absent file distinct from the in-memory text used to rebuild it.
    if previous.is_none() {
        ensure_parent(&live.path).map_err(|e| e.to_string())?;
    }
    crate::settings::save_ini(&live.path, previous.as_deref(), &text).map_err(|e| e.to_string())?;
    live.publish(&mut raw, text, bindings);
    Ok(live.path.clone())
}

#[cfg(test)]
pub(crate) fn block_binding_save(path: &Path) -> std::fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
    // Allow a fresh read but deny replacement of the destination.
    std::fs::File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)
        .unwrap()
}

fn mutate_key(key_name: &str, aliases: &[&str], value: &str) -> Result<PathBuf, String> {
    save_edit(|text| {
        parse_bindings(text, true)?;
        Ok(upsert_ini_key(text, key_name, aliases, value))
    })
}

pub fn enabled() -> bool {
    store().is_some()
}

pub fn prompt_mode() -> PromptMode {
    if let Some(b) = load_bindings() {
        return b.prompts;
    }
    // Controller-only play still uses the saved icon preference. Never create a binding file here.
    static PAD_PROMPTS: OnceLock<PromptMode> = OnceLock::new();
    *PAD_PROMPTS.get_or_init(|| {
        let (path, exists) = configured_path();
        if !exists {
            return PromptMode::Auto;
        }
        std::fs::read_to_string(path).ok()
            .and_then(|text| parse(&text).ok())
            .map_or(PromptMode::Auto, |b| controller_prompts(&b))
    })
}

/// The icon style and the auto-center mode this run started with.
pub(crate) fn started_with() -> Option<(PromptMode, AutoCenterMode)> {
    store().map(|live| (live.started.prompts, live.started.vehicle.auto_center))
}

pub(crate) fn set_prompt_mode(mode: PromptMode) -> Result<PathBuf, String> {
    mutate_key("Prompts", &[], mode.as_str())
}

/// Maps `bindings.ini` bindings to `PadControl` (first choice first) for
/// `larp_game::prompts::use_bound_keys`. Right-stick directions are omitted
/// so camera-look prompts keep the stick/mouse picture.
pub fn bound_keys() -> Vec<(larp_core::pad::PadControl, Vec<u8>)> {
    let Some(b) = load_bindings() else {
        return Vec::new();
    };
    if let Some(profile) = kbm::active() {
        larp_game::prompts::use_driving_keys(kbm::prompt_keys(&profile, kbm::Ctx::Drive));
        if omega_prompt_routes() {
            larp_game::prompts::use_route_keys(native_route_keys());
        }
        return kbm::prompt_keys(&profile, kbm::Ctx::Foot);
    }
    larp_game::prompts::use_driving_keys(driving_keys_of(&b));
    if omega_prompt_routes() {
        larp_game::prompts::use_route_keys(route_keys_of(&b));
    }
    bound_keys_of(&b)
}

/// Omega: prompts name the key Omega's own routes press a pad button with
/// (sprint, focused dialogue, contextual X, weapon-wheel categories) instead of
/// the bindings' pad line. `OMEGA_PROMPT_ROUTES=0` turns this and the
/// press-based device switch for prompts off.
pub(crate) fn omega_prompt_routes() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("OMEGA_PROMPT_ROUTES").is_ok_and(|v| v.trim() == "0"))
}

// Route slots of `larp_game::prompts::RouteCaps`, and the keys they show.
const ROUTE_SPRINT: usize = 0;
const ROUTE_R: usize = 1;
const ROUTE_F: usize = 2;
const ROUTE_E: usize = 3;
const ROUTE_X: usize = 4;
const ROUTE_LEFT: usize = 5;
const ROUTE_RIGHT: usize = 6;
/// Back (B in menus and the phone) shows Backspace.
const ROUTE_BACK: usize = 7;
/// Omega: the Focus key, and a blank cap (see `larp_game::prompts::focus_pair_look`).
const ROUTE_FOCUS: usize = larp_game::prompts::ROUTE_FOCUS;
const ROUTE_BLANK: usize = larp_game::prompts::ROUTE_BLANK;
/// Omega: flying with the throttle keys (Shift and Ctrl): the right and left triggers.
const ROUTE_AIRCRAFT_GEAR: usize = larp_game::prompts::ROUTE_AIRCRAFT_GEAR;
const ROUTE_THROTTLE_UP: usize = larp_game::prompts::ROUTE_THROTTLE_UP;
const ROUTE_THROTTLE_DOWN: usize = larp_game::prompts::ROUTE_THROTTLE_DOWN;
// Physical pad sources (`0x3000 + n`).
const SOURCE_Y: u8 = 4;
const SOURCE_B: u8 = 5;
const SOURCE_A: u8 = 6;
const SOURCE_X: u8 = 7;
const SOURCE_LT: u8 = 9;
const SOURCE_LS: u8 = 10;
const SOURCE_RB: u8 = 11;
const SOURCE_RT: u8 = 12;
const SOURCE_RS: u8 = 13;

fn route_keys_of(b: &Bindings) -> [Option<u8>; larp_game::prompts::ROUTE_SLOTS] {
    let first = |keys: &[u8]| keys.iter().copied().find(|&vk| vk != 0);
    let mut keys = [None; larp_game::prompts::ROUTE_SLOTS];
    keys[ROUTE_SPRINT] = first(&b.sprint);
    keys[ROUTE_R] = Some(b'R');
    keys[ROUTE_F] = Some(b'F');
    keys[ROUTE_E] = Some(b'E');
    keys[ROUTE_X] = Some(b'X');
    keys[ROUTE_LEFT] = first(&b.axes[2]);
    keys[ROUTE_RIGHT] = first(&b.axes[3]);
    if b.flight.throttle() || dedicated_plane_controls() {
        keys[ROUTE_THROTTLE_UP] = Some(0x10);
        keys[ROUTE_THROTTLE_DOWN] = Some(0x11);
    }
    keys[ROUTE_AIRCRAFT_GEAR] = Some(b.flight.gear).filter(|&vk| vk != 0 && larp_game::prompts::key_has_label(vk));
    keys[ROUTE_BACK] = b.buttons.iter().any(|&(vk, bit)| bit == B && vk == 0x08).then_some(0x08);
    // Omega: a prompt naming both stick clicks (Focus) shows the Focus key
    // alone. OMEGA_FOCUS_PAIR=0 leaves the two stick caps.
    static FOCUS_PAIR: OnceLock<bool> = OnceLock::new();
    if *FOCUS_PAIR.get_or_init(|| !std::env::var("OMEGA_FOCUS_PAIR").is_ok_and(|v| v.trim() == "0")) {
        keys[ROUTE_FOCUS] = b.focus.iter().copied().find(|&vk| vk != 0 && larp_game::prompts::key_has_label(vk));
        if keys[ROUTE_FOCUS].is_some() {
            keys[ROUTE_BLANK] = Some(larp_game::prompts::BLANK_KEY);
        }
    }
    keys
}

/// Omega: after an F1 rebind or a saved `bindings.ini`, tells the prompts
/// the keys bound now, so a cap drawn for an old key stops showing. Once per
/// bindings revision; part of `OMEGA_PROMPT_ROUTES`.
fn follow_live_keys(b: &Bindings) {
    static SEEN: AtomicU64 = AtomicU64::new(0);
    let rev = CONFIG_REV.load(Acquire);
    if SEEN.swap(rev, Relaxed) == rev {
        return;
    }
    larp_game::prompts::use_live_keys(&live_keys_of(b));
}

fn live_keys_of(b: &Bindings) -> larp_game::prompts::LiveKeys {
    larp_game::prompts::LiveKeys {
        bound: bound_keys_of(b),
        driving: driving_keys_of(b),
        routes: route_keys_of(b),
    }
}

/// What the input path does this poll, as far as prompts need it.
#[derive(Clone, Copy, Debug, Default)]
struct RouteState {
    /// The weapon or item wheel is open (not the radio).
    equipment_wheel: bool,
    /// In that wheel Space and X press X, Enter and a click confirm.
    wheel_keys: bool,
    /// Focused on someone on foot: R, F and E press A/Y, X and B.
    dialogue: bool,
    /// On foot in the world with the bindings' own layout.
    on_foot: bool,
    /// On foot in the world with the keys routed to the game's layout (Default 1/3).
    routed_foot: bool,
    /// The on-foot layout in use (identity unless `routed_foot`).
    layout: PadLayout,
    /// There is a sprint key to show.
    sprint_key: bool,
    /// Enter goes to the title's in-world menu accept.
    menu_accept: bool,
    /// The sprint keys sprint through A.
    sprint_on_a: bool,
    /// A contextual X prompt is offered; the X key does it.
    context_x: bool,
    /// On foot with left click held unarmed (the grab): F presses the jump button (choke).
    choke: bool,
    /// Driving with X sending the pad's X.
    drive_x: bool,
    /// A menu or the phone is up: B is Back there.
    back_menu: bool,
    /// The pause map: the Focus key presses the right stick click (2D view).
    map: bool,
    /// Flying with the throttle keys: Shift and Ctrl are the right and left trigger.
    flying_throttle: bool,
    /// Aircraft gear is routed to the left-stick click in flight.
    flying_gear: bool,
    quick_nav_camera: bool,
}

/// Which pad sources show a route's key, from the routes `state` takes. Each
/// mirrors a branch of the input path, so a prompt never names a key that
/// does not press its button in that context.
fn route_caps(state: RouteState) -> larp_game::prompts::RouteCaps {
    let mut caps = larp_game::prompts::RouteCaps::default();
    if state.equipment_wheel {
        caps = caps.with(SOURCE_LT, ROUTE_LEFT).with(SOURCE_RT, ROUTE_RIGHT).with(SOURCE_RB, ROUTE_R)
            // R is RB in the wheel, so a B prompt shows Backspace, which still presses B.
            .with(SOURCE_B, ROUTE_BACK);
        // Omega: X uses the selected item (Zombix heals); the X key does it.
        if state.wheel_keys {
            caps = caps.with(SOURCE_X, ROUTE_X);
        }
        return caps;
    }
    if state.back_menu {
        caps = caps.with(SOURCE_B, ROUTE_BACK);
    }
    if state.quick_nav_camera {
        return caps.with(SOURCE_X, ROUTE_R).with(SOURCE_B, ROUTE_BACK);
    }
    if state.dialogue {
        return caps.with(SOURCE_A, ROUTE_R).with(SOURCE_Y, ROUTE_X).with(SOURCE_X, ROUTE_F).with(SOURCE_B, ROUTE_E);
    }
    if state.on_foot {
        // Omega: Shift is sprint only, so A prompts show A's own key (Enter).
        // Classic: the jump button's contextual actions take the X key.
        if state.context_x {
            caps = caps.with(SOURCE_X, ROUTE_X);
        }
    }
    if state.routed_foot && state.sprint_key {
        // Default 1/3: the button the A line goes to is the left stick click, the
        // game's sprint; the sprint key (Shift) presses it, never Enter.
        caps = caps.with(state.layout.source(SOURCE_A), ROUTE_SPRINT);
    }
    if (state.on_foot || state.routed_foot) && state.choke {
        // Omega: while grabbing, F presses the jump button (the choke), see `choke_buttons`.
        caps = caps.with(state.layout.source(SOURCE_X), ROUTE_F);
        // F is not Y then, and no other key is: a Y prompt shows a blank cap, not F.
        caps = caps.with(SOURCE_Y, ROUTE_BLANK);
    }
    if state.drive_x {
        caps = caps.with(SOURCE_X, ROUTE_X);
    }
    if state.flying_throttle {
        caps = caps.with(SOURCE_RT, ROUTE_THROTTLE_UP).with(SOURCE_LT, ROUTE_THROTTLE_DOWN);
    }
    if state.flying_gear {
        caps = caps.with(SOURCE_LS, ROUTE_AIRCRAFT_GEAR);
    }
    if state.map {
        // Omega: the map's right stick click (2D view) is the Focus key there; the mouse
        // buttons, Mouse3 included, are the map's own.
        caps = caps.with(SOURCE_RS, ROUTE_FOCUS);
    }
    caps
}

/// Omega: B prompts show the Back key (Backspace) in menus and the phone. On foot with
/// the keys routed to the game's layout (Default 1/3) the in-world accept context is up
/// during play too (aiming a throwable: Plant), so B keeps its own cap there: C, which
/// presses B through the LS line (Backspace does too).
fn back_menu_caps(ui_open: bool, menu_accept: bool, routed_foot: bool) -> bool {
    ui_open || (menu_accept && !routed_foot)
}

fn on_foot_layout(b: &Bindings, layout: PadLayout) -> PadLayout {
    // Even a valid permutation can move a deliberate unbind onto a required
    // button. Preserve literal controls instead of losing that button.
    const PRIMARY: u32 = A | B | X | LEFT_STICK;
    if !b.auto_pad_layout || route_bits(layout, b.bound_pad) & PRIMARY != PRIMARY {
        return PadLayout::default();
    }
    layout
}

// Invert the snapshot selected for this poll, including any held-key deferral.
fn foot_caps(layout: PadLayout) -> larp_game::prompts::KeyCapLayout {
    use larp_game::prompts::KeyCapLayout;
    if layout == PadLayout::default() {
        return KeyCapLayout::default();
    }
    KeyCapLayout::foot(|source| layout.source(source))
}

fn driving_caps(b: &Bindings, seat: Seat, layout: PadLayout) -> larp_game::prompts::KeyCapLayout {
    // Boats free the handbrake binding. If it becomes the first usable fire
    // key, reuse its prebuilt cap at the actual fire destination.
    let boat_fire = seat == Seat::BoatDriver && b.handbrake != 0
        && driving_fire_keys(b, 0).next() == Some(b.handbrake);
    // The inverse considers these only after reserving all action destinations.
    let literal = if seat == Seat::Driver { &b.land_literals } else { &b.boat_literals };
    larp_game::prompts::KeyCapLayout::driving_with_literals(|source| match source {
        6 if boat_fire => Some(layout.source(11)),
        11 if boat_fire => None,
        // Raw stick bindings are not routed through the dedicated Horn action.
        10 if b.horn == 0 => Some(10),
        6 if seat == Seat::BoatDriver || b.handbrake == 0 => None,
        _ => Some(layout.source(source)),
    }, literal)
}

fn lean_key(vk: u8) -> bool {
    matches!(vk, 0x10 | 0x11 | 0xA0..=0xA3)
}

// Mouse RT fires while driving. Keyboard RT accelerates instead, with
// ordinary bumper bindings also available for fire.
fn driving_fire_keys(b: &Bindings, handbrake: u8) -> impl Iterator<Item = u8> + '_ {
    b.axes[1].iter().copied().filter(|&vk| is_mouse_button(vk))
        .chain(b.buttons.iter().filter_map(|&(vk, bit)| (bit == RIGHT_SHOULDER).then_some(vk)))
        .filter(move |&vk| vk != 0 && vk != b.horn && vk != handbrake && !lean_key(vk))
}

fn reserved_land_key(b: &Bindings, vk: u8) -> bool {
    vk == b.handbrake || vk == b.horn || lean_key(vk)
}

fn literal_keys(b: &Bindings, bit: u32) -> impl Iterator<Item = u8> + '_ {
    b.buttons.iter().filter_map(move |&(vk, button)| {
        (button == bit && vk != 0 && !reserved_land_key(b, vk)
            && !matches!(vk, WHEEL_UP | WHEEL_DOWN)).then_some(vk)
    })
}

fn driving_keys_of(b: &Bindings) -> Vec<(larp_core::pad::PadControl, Vec<u8>)> {
    use larp_core::pad::PadControl as C;
    let key = |vk| if vk == 0 { Vec::new() } else { vec![vk] };
    let mut horn = key(b.horn);
    if horn.is_empty() {
        horn.extend(b.buttons.iter().filter_map(|&(vk, button)| {
            (button == LEFT_STICK && !lean_key(vk)).then_some(vk)
        }));
    }
    let mut fire = Vec::new();
    for vk in driving_fire_keys(b, b.handbrake) {
        if !fire.contains(&vk) {
            fire.push(vk);
        }
    }
    let literal = |bit| literal_keys(b, bit).collect();
    vec![
        (C::LeftStick, horn),
        (C::A, key(b.handbrake)),
        (larp_game::prompts::LITERAL_A_SLOT, literal(A)),
        (C::X, literal(X)),
        (C::B, literal(B)),
        (C::LeftTrigger, b.axes[4].clone()),
        (C::RightTrigger, b.axes[5].clone()),
        (C::RightShoulder, fire),
        // Omega: seated, the left stick's up and down are the lean keys (eval_pad_with's
        // lean_held: Shift forward, Ctrl back), never W and S (the pedals).
        (C::LeftStickUp, vec![0x10]),
        (C::LeftStickDown, vec![0x11]),
    ]
}

fn bound_keys_of(b: &Bindings) -> Vec<(larp_core::pad::PadControl, Vec<u8>)> {
    use larp_core::pad::PadControl as C;
    let dedup = |iter: Vec<u8>| -> Vec<u8> {
        let mut out = Vec::new();
        for vk in iter {
            if vk != 0 && !out.contains(&vk) {
                out.push(vk);
            }
        }
        // Prefer an existing key or click prompt when scrolling is an alternate.
        out.sort_by_key(|&vk| matches!(vk, WHEEL_UP | WHEEL_DOWN));
        out
    };
    let btn = |bit: u32| -> Vec<u8> {
        dedup(
            b.buttons
                .iter()
                .filter(|&&(_, bt)| bt == bit)
                .map(|&(vk, _)| vk)
                .collect(),
        )
    };
    let axis = |idx: usize| -> Vec<u8> { dedup(b.axes[idx].clone()) };
    // The same cap names menu Confirm and on-foot A. Only direct A keys
    // work in menus, so keep movement-only sprint keys as label fallbacks.
    let mut a_keys = btn(A);
    if !b.sprint.is_empty() && matches!(b.sprint_mode, SprintMode::TapA | SprintMode::HoldA) {
        a_keys.extend_from_slice(&b.sprint);
        a_keys = dedup(a_keys);
    }
    vec![
        (C::Menu, btn(MENU)),
        (C::View, btn(VIEW)),
        (C::A, a_keys),
        (C::B, btn(B)),
        (C::X, btn(X)),
        (C::Y, btn(Y)),
        (C::Up, btn(UP)),
        (C::Down, btn(DOWN)),
        (C::Left, btn(LEFT)),
        (C::Right, btn(RIGHT)),
        (C::LeftShoulder, btn(LEFT_SHOULDER)),
        (C::RightShoulder, btn(RIGHT_SHOULDER)),
        (C::LeftStick, btn(LEFT_STICK)),
        (C::RightStick, btn(RIGHT_STICK)),
        (C::LeftTrigger, axis(0)),
        (C::RightTrigger, axis(1)),
        (C::LeftStickLeft, axis(2)),
        (C::LeftStickRight, axis(3)),
        (C::LeftStickDown, axis(4)),
        (C::LeftStickUp, axis(5)),
    ]
}

pub(crate) fn bindings_path() -> Option<PathBuf> {
    store().map(|live| live.path.clone())
}

pub(crate) fn aim_sensitivity() -> f32 {
    load_bindings()
        .and_then(|b| b.aim.sensitivity)
        .unwrap_or_else(crate::mouselook::sensitivity)
}

pub(crate) fn set_aim_sensitivity(rad: f32) -> Result<PathBuf, String> {
    let clamped = if rad.is_finite() { rad } else { DEFAULT_AIM_SENSITIVITY }.clamp(0.00005, 0.05);
    mutate_key("AimSensitivity", &["MouseSensitivity"], &clamped.to_string())
}

fn step_aim_sensitivity(factor: f32) -> Result<PathBuf, String> {
    // Read and scale under the same writer lock as F10. Only publish the
    // new sensitivity to the camera after the atomic file write succeeds.
    save_edit(|text| {
        let current = parse_bindings(text, true)?.aim.sensitivity.unwrap_or(DEFAULT_AIM_SENSITIVITY);
        let next = (current.clamp(0.00005, 0.05) * factor).clamp(0.00005, 0.05);
        Ok(upsert_ini_key(text, "AimSensitivity", &["MouseSensitivity"], &next.to_string()))
    })
}

pub(crate) fn stick_sensitivity() -> f32 {
    load_bindings().map_or(0.135, |b| b.sensitivity)
}

pub(crate) fn set_stick_sensitivity(sens: f32) -> Result<PathBuf, String> {
    let clamped = if sens.is_finite() { sens } else { 0.135 }.clamp(0.02, 0.50);
    mutate_key("Sensitivity", &[], &format!("{clamped:.3}"))
}

pub(crate) fn invert_y() -> bool {
    load_bindings().is_some_and(|b| b.aim.invert_y)
}

pub(crate) fn set_invert_y(on: bool) -> Result<PathBuf, String> {
    mutate_key("InvertY", &[], if on { "1" } else { "0" })
}

pub(crate) fn sprint_mode() -> SprintMode {
    load_bindings().map_or_else(SprintMode::default, |b| b.sprint_mode)
}

pub(crate) fn set_sprint_mode(mode: SprintMode) -> Result<PathBuf, String> {
    mutate_key("SprintMode", &[], mode.as_str())
}

/// Milliseconds the held keyboard gas takes to reach full throttle (`GasRiseMs`, 0 = off).
pub(crate) fn gas_rise_ms() -> u16 {
    load_bindings().map_or(0, |b| b.vehicle.gas_rise_ms)
}

pub(crate) fn set_gas_rise_ms(ms: u16) -> Result<PathBuf, String> {
    mutate_key("GasRiseMs", &["gas_rise_ms"], &ms.min(GAS_RAMP_MAX_MS).to_string())
}

pub(crate) fn keyboard_driving_setting() -> bool {
    load_bindings().is_some_and(|b| b.vehicle.keyboard_driving)
}

pub(crate) fn set_keyboard_driving(on: bool) -> Result<PathBuf, String> {
    mutate_key("KeyboardDriving", &["keyboard_driving"], if on { "1" } else { "0" })
}

pub(crate) fn vehicle_auto_center_mode() -> AutoCenterMode {
    load_bindings().map_or_else(AutoCenterMode::default, |b| b.vehicle.auto_center)
}

pub(crate) fn set_vehicle_auto_center_mode(mode: AutoCenterMode) -> Result<PathBuf, String> {
    edit_vehicle_auto_center(|_| mode)
}

fn edit_vehicle_auto_center(
    update: impl FnOnce(AutoCenterMode) -> AutoCenterMode,
) -> Result<PathBuf, String> {
    save_edit(|text| {
        let current = parse_bindings(text, true)?.vehicle.auto_center;
        Ok(upsert_ini_key(
            text,
            "VehicleAutoCenter",
            &["vehicle_auto_center"],
            update(current).as_str(),
        ))
    })
}

pub(crate) fn native_actions_enabled() -> bool {
    load_bindings().is_some_and(|b| b.native_actions.enabled)
}

pub(crate) fn set_native_actions_enabled(on: bool) -> Result<PathBuf, String> {
    mutate_key("NativeActions", &["native_actions"], if on { "1" } else { "0" })
}

/// Omega: whether the title's in-world menu-accept mapping still blocks the
/// on-foot keys (jump, sprint, crouch) and the driving handbrake.
/// That mapping can stay active in ordinary play, which left Space, Shift,
/// Ctrl and the Space handbrake dead. Off by default;
/// `OMEGA_FOOT_KEYS_UNGATED=0` restores the earlier gate.
pub(crate) fn menu_accept_gates_foot_keys() -> bool {
    static GATE: OnceLock<bool> = OnceLock::new();
    *GATE.get_or_init(|| {
        std::env::var("OMEGA_FOOT_KEYS_UNGATED").is_ok_and(|v| v.trim() == "0")
    })
}

/// Omega: in minigames and locked-camera vehicle scenes the native actions may
/// not be read, so Space, Shift, Ctrl/C and Enter also press the emulated pad
/// there. `OMEGA_MINIGAME_PAD_FALLBACK=0` turns this off.
static PAD_FALLBACK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn minigame_pad_fallback_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("OMEGA_MINIGAME_PAD_FALLBACK").is_ok_and(|v| v.trim() == "0"))
}

/// Whether the keys go to the emulated pad instead of native actions this frame.
pub(crate) fn pad_fallback_active() -> bool {
    PAD_FALLBACK.load(Relaxed)
}

/// Omega: Space confirms like Enter wherever the title's menu-accept action is
/// active (phone, menus), alongside its native jump. The weapon and item
/// wheels follow [`wheel_keys_enabled`]. `OMEGA_SPACE_CONFIRM=0` turns it off.
pub(crate) fn space_confirm_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("OMEGA_SPACE_CONFIRM").is_ok_and(|v| v.trim() == "0"))
}

/// Omega: while aiming with a gun in hand (the title's reload is live) R
/// reloads instead of greeting, which sent the pad's A and jumped.
/// `OMEGA_AIM_R_RELOAD=0` keeps the aim key's dialogue keys always.
pub(crate) fn aim_r_reload_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("OMEGA_AIM_R_RELOAD").is_ok_and(|v| v.trim() == "0"))
}

/// Omega: in the weapon and item wheels Space and X press the pad's X (item
/// use, such as healing), and Enter or a left click confirm (A).
/// `OMEGA_WHEEL_KEYS=0` gives Space back to confirm there.
pub(crate) fn wheel_keys_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("OMEGA_WHEEL_KEYS").is_ok_and(|v| v.trim() == "0"))
}

/// Omega: in the radio wheel a wheel notch pulses the left (up) or right
/// (down) trigger, the pad's way to step through stations, instead of the
/// weapon wheel's native quick-select. `OMEGA_RADIO_SCROLL_TRIGGERS=0`
/// restores the quick-select.
pub(crate) fn radio_scroll_triggers() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("OMEGA_RADIO_SCROLL_TRIGGERS").is_ok_and(|v| v.trim() == "0"))
}

/// Omega: in the radio wheel the mouse wheel and W and S move up and down through its
/// rows (right stick up and down); the stations stay on A and D (the triggers).
/// `OMEGA_RADIO_WHEEL_ROWS=0` gives the wheel back the triggers.
pub(crate) fn radio_wheel_rows() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("OMEGA_RADIO_WHEEL_ROWS").is_ok_and(|v| v.trim() == "0"))
}

/// The right stick's vertical value for the radio's rows: up is +1, down -1.
fn radio_row_stick(up: bool, down: bool) -> f32 {
    f32::from(u8::from(up)) - f32::from(u8::from(down))
}

/// Omega: F5 toggles Omega's first-person camera and is kept from the
/// title's keyboard, which otherwise sees the same press.
/// `OMEGA_FIRST_PERSON_KEEP_F5=0` passes it to the title again.
fn first_person_f5_kept() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("OMEGA_FIRST_PERSON_KEEP_F5").is_ok_and(|v| v.trim() == "0"))
}

/// Omega: X sends the pad's X while driving when no binding claims the X key.
/// `OMEGA_DRIVE_X=0` turns this off.
fn drive_x_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("OMEGA_DRIVE_X").is_ok_and(|v| v.trim() == "0"))
}

pub(crate) fn aircraft_bumper_yaw_enabled() -> bool {
    load_bindings().is_some_and(|b| b.native_actions.aircraft_bumper_yaw)
}

pub(crate) fn set_aircraft_bumper_yaw_enabled(on: bool) -> Result<PathBuf, String> {
    mutate_key("AircraftBumperYaw", &[], if on { "1" } else { "0" })
}

pub(crate) fn aircraft_tenkeyless_enabled() -> bool {
    load_bindings().is_some_and(|b| b.aircraft_tenkeyless)
}

pub(crate) fn set_aircraft_tenkeyless_enabled(on: bool) -> Result<PathBuf, String> {
    mutate_key("AircraftTenkeyless", &[], if on { "1" } else { "0" })
}

/// The physical-pad option also yields to Quick Navigation opened from the keyboard.
pub(super) fn aircraft_bumper_yaw_requested(keys: &[KeyState]) -> bool {
    load_bindings().is_some_and(|b| {
        b.native_actions.enabled && b.native_actions.aircraft_bumper_yaw
            && !b.buttons.iter().any(|&(vk, bit)| bit == DOWN && key_held(keys, vk))
    })
}

pub(crate) fn wheel_weapon_switch_enabled() -> bool {
    load_bindings().is_some_and(|b| b.native_actions.wheel_weapon_switch)
}

pub(crate) fn set_wheel_weapon_switch_enabled(on: bool) -> Result<PathBuf, String> {
    mutate_key("WheelWeaponSwitch", &["wheel_weapon_switch"], if on { "1" } else { "0" })
}

pub(crate) fn auto_pad_layout_enabled() -> bool {
    load_bindings().is_some_and(|b| b.auto_pad_layout)
}

pub(crate) fn set_auto_pad_layout(on: bool) -> Result<PathBuf, String> {
    mutate_key("AutoPadLayout", &["auto_pad_layout"], if on { "1" } else { "0" })
}

pub(crate) fn menu_mouse_enabled() -> bool {
    load_bindings().is_some_and(|b| b.aim.menus)
}

pub(crate) fn set_menu_mouse(on: bool) -> Result<PathBuf, String> {
    mutate_key("MenuMouse", &["menu_mouse"], if on { "1" } else { "0" })
}

const HOTKEY_NAMES: [&str; 2] = ["SettingsMenu", "StatsOverlay"];
const DEFAULT_HOTKEYS: [u8; 2] = [0x70, 0x72];

fn hotkey_index(name: &str) -> Option<usize> {
    HOTKEY_NAMES.iter().position(|key| key.eq_ignore_ascii_case(name))
}

fn overlay_hotkey_allowed(vk: u8) -> bool {
    // F4-F8 and F11 belong to other runner and mod shortcuts.
    (0x70..=0x7B).contains(&vk) && !matches!(vk, 0x73..=0x77 | 0x7A)
}

fn six_m_shortcuts() -> bool {
    static ACTIVE: OnceLock<bool> = OnceLock::new();
    *ACTIVE.get_or_init(|| {
        if std::env::var_os("OMEGA_SIXM_KEYS").is_some_and(|value| value == "0") {
            return false;
        }
        std::env::current_exe().is_ok_and(|exe| {
            exe.file_name().is_some_and(|name| name.eq_ignore_ascii_case("vodka.exe"))
                && exe.ancestors().nth(3).is_some_and(|root| root.join("sixm-host-profile.json").is_file())
        })
    })
}

fn six_m_overlay_hotkeys(mut keys: [u8; 2]) -> [u8; 2] {
    let six_m_key = |key| matches!(key, 0x71..=0x75);
    if six_m_key(keys[0]) { keys[0] = 0x70; } // F1
    if six_m_key(keys[1]) { keys[1] = 0x78; } // F9
    if keys[0] == keys[1] { [0x70, 0x78] } else { keys }
}

#[test]
fn six_m_leaves_f2_through_f6_available() {
    assert_eq!(six_m_overlay_hotkeys([0x71, 0x72]), [0x70, 0x78]);
    assert_eq!(six_m_overlay_hotkeys([0x79, 0x7B]), [0x79, 0x7B]);
    assert_eq!(six_m_overlay_hotkeys([0x78, 0x72]), [0x70, 0x78]);
}

pub(crate) fn overlay_hotkeys() -> [u8; 2] {
    let keys = load_bindings().map_or(DEFAULT_HOTKEYS, |b| {
        let mut keys = b.hotkeys;
        for (key, default) in keys.iter_mut().zip(DEFAULT_HOTKEYS) {
            if !overlay_hotkey_allowed(*key) {
                *key = default;
            }
        }
        if keys[0] == keys[1] { DEFAULT_HOTKEYS } else { keys }
    });
    if six_m_shortcuts() { six_m_overlay_hotkeys(keys) } else { keys }
}

pub(crate) fn format_binding(control_key: &str) -> String {
    let Some(b) = load_bindings() else {
        return "(off)".to_owned();
    };
    let fmt_list = |vks: &[u8]| -> String {
        if vks.is_empty() {
            "(unbound)".to_owned()
        } else {
            vks.iter().copied().map(vk_name).collect::<Vec<_>>().join(", ")
        }
    };
    let fmt_one = |vk: u8| -> String {
        if vk == 0 { "(unbound)".to_owned() } else { vk_name(vk) }
    };
    if let Some(index) = hotkey_index(control_key) {
        return fmt_one(overlay_hotkeys()[index]);
    }
    if control_key.eq_ignore_ascii_case("Sprint") {
        return fmt_list(&b.sprint);
    }
    if control_key.eq_ignore_ascii_case("ShowHud") {
        return fmt_one(b.show_hud);
    }
    if control_key.eq_ignore_ascii_case("Focus") {
        return fmt_list(&b.focus);
    }
    if control_key.eq_ignore_ascii_case("Crouch") {
        return fmt_list(&b.crouch);
    }
    if control_key.eq_ignore_ascii_case("Block") {
        return fmt_list(&b.block);
    }
    if control_key.eq_ignore_ascii_case("Horn") {
        return fmt_one(b.horn);
    }
    if control_key.eq_ignore_ascii_case("Handbrake") {
        return fmt_one(b.handbrake);
    }
    if control_key.eq_ignore_ascii_case("AircraftYawLeft") {
        return fmt_one(b.aircraft_yaw_left);
    }
    if control_key.eq_ignore_ascii_case("AircraftYawRight") {
        return fmt_one(b.aircraft_yaw_right);
    }
    if control_key.eq_ignore_ascii_case("AircraftGear") {
        return fmt_one(b.aircraft_gear);
    }
    if control_key.eq_ignore_ascii_case("AircraftFire") {
        return fmt_one(b.aircraft_fire);
    }
    if control_key.eq_ignore_ascii_case("Headlights") {
        return fmt_one(b.native_actions.headlights);
    }
    if control_key.eq_ignore_ascii_case("QuickThrow") {
        return fmt_one(b.native_actions.quick_throw);
    }
    if control_key.eq_ignore_ascii_case("SwitchShoulder") {
        return fmt_one(b.native_actions.switch_shoulder);
    }
    if control_key.eq_ignore_ascii_case("Dive") {
        return fmt_one(b.native_actions.dive);
    }
    if control_key.eq_ignore_ascii_case("VehicleAim") {
        return fmt_one(b.native_actions.vehicle_aim);
    }
    if control_key.eq_ignore_ascii_case("CameraView") {
        return fmt_one(b.native_actions.camera_view);
    }
    if control_key.eq_ignore_ascii_case("LookBehind") {
        return fmt_one(b.native_actions.look_behind);
    }
    if control_key.eq_ignore_ascii_case("RadioNext") {
        return fmt_one(b.native_actions.radio_next);
    }
    if control_key.eq_ignore_ascii_case("RadioPrev") {
        return fmt_one(b.native_actions.radio_prev);
    }
    if control_key.eq_ignore_ascii_case("Holster") {
        return fmt_one(b.native_actions.holster);
    }
    if control_key.eq_ignore_ascii_case("PrevWeapon") {
        return fmt_one(b.native_actions.prev_weapon);
    }
    if control_key.eq_ignore_ascii_case("RightStickMouse") {
        return fmt_one(b.right_stick_mouse);
    }
    if let Some((_, bit)) = BUTTONS.iter().find(|(n, _)| n.eq_ignore_ascii_case(control_key)) {
        let vks: Vec<u8> = b.buttons.iter().filter(|&&(_, bt)| bt == *bit).map(|&(vk, _)| vk).collect();
        return fmt_list(&vks);
    }
    if let Some(idx) = AXES.iter().position(|n| n.eq_ignore_ascii_case(control_key)) {
        return fmt_list(&b.axes[idx]);
    }
    "(unknown)".to_owned()
}

fn save_binding(key: &str, aliases: &[&str], value: &str) -> Result<PathBuf, String> {
    save_edit(|text| {
        let auto = parse_bindings(text, true)?.auto_pad_layout;
        let edited = upsert_ini_key(text, key, aliases, value);
        // Legacy files infer the layout from the entire key map. Record the
        // current mode only if changing one key would flip that inference.
        if parse_bindings(&edited, true)?.auto_pad_layout != auto {
            return Ok(upsert_ini_key(&edited, "AutoPadLayout", &[], if auto { "1" } else { "0" }));
        }
        Ok(edited)
    })
}

pub(crate) fn set_binding(control_key: &str, vk: Option<u8>) -> Result<PathBuf, String> {
    if let Some(index) = hotkey_index(control_key) {
        let vk = vk.unwrap_or(DEFAULT_HOTKEYS[index]);
        if !overlay_hotkey_allowed(vk) {
            return Err("Choose F1–F3, F9, F10 or F12 for this shortcut.".to_owned());
        }
        let other = overlay_hotkeys()[1 - index];
        return save_edit(|text| {
            if other == vk {
                return Err("Settings and the stats overlay need different keys.".to_owned());
            }
            Ok(upsert_ini_key(text, control_key, &[], &vk_name(vk)))
        });
    }
    let aliases = CONTROLS
        .iter()
        .find(|m| m.key.eq_ignore_ascii_case(control_key))
        .map_or(&[][..], |m| m.aliases);
    let val = vk.map_or_else(|| "none".to_owned(), vk_name);
    save_binding(control_key, aliases, &val)
}

/// Puts one control back to its default keys, which may be several.
pub(crate) fn reset_binding(meta: &ControlMeta) -> Result<PathBuf, String> {
    save_binding(meta.key, meta.aliases, meta.default_text)
}

fn local_default_bindings(path: &Path) -> String {
    std::fs::read_to_string(path.with_file_name("bindings-legacy-default.ini")).ok()
        .filter(|text| parse(text).is_ok_and(|bindings| bindings.enabled))
        .unwrap_or_else(|| DEFAULT_BINDINGS_INI.to_owned())
}

pub(crate) fn reset_defaults() -> Result<PathBuf, String> {
    let live = store().ok_or("bindings.ini not active")?;
    let defaults = local_default_bindings(&live.path);
    save_edit(|text| {
        // LARP_PROMPTS only covers the saved icon style for this run.
        if PromptMode::from_env().is_some() {
            let saved = parse_bindings(text, true)?.prompts;
            return Ok(upsert_ini_key(&defaults, "Prompts", &[], saved.as_str()));
        }
        Ok(defaults)
    })
}

/// The cursor is hidden: mouse and keyboard on, F10 closed, not unlocked via F6,
/// and the cursor held at the window's centre for the look.
pub(crate) fn hides_cursor() -> bool {
    enabled()
        && !MENU_OPEN.load(Relaxed)
        && !USER_UNLOCKED.load(Relaxed)
        && (crate::mouselook::captured() || mouse().centered)
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum TriggerMode {
    #[default]
    Off,
    // Workouts use immediate clicks but still allow explicit light holds and trim.
    Digital,
    Scripted,
    // RightStickMouse already routes vehicle controls as on foot. Keep the
    // actual seat here so changing seats starts a fresh pair of holds.
    Manual(Seat),
}

impl TriggerMode {
    fn select(available: bool, seat: Seat, context: TriggerContext, manual: bool) -> Self {
        if !available {
            Self::Off
        } else if seat == Seat::None && context == TriggerContext::Drill {
            Self::Scripted
        } else if seat == Seat::None && context == TriggerContext::Digital {
            Self::Digital
        } else if manual {
            Self::Manual(seat)
        } else {
            Self::Off
        }
    }

    fn paired(self) -> bool {
        matches!(self, Self::Digital | Self::Scripted)
    }

    /// None releases this side. Some(0) holds its exact pressure.
    fn trim(self, b: &Bindings, held: impl Fn(u8) -> bool) -> [Option<i8>; 2] {
        let ctrl_shortcut = held(0x11)
            && !(matches!(b.right_stick_mouse, 0x11 | 0xA2 | 0xA3) && held(b.right_stick_mouse));
        if self == Self::Off || ctrl_shortcut || held(0x09) || held(0x0D) {
            return [None; 2];
        }
        let down = |vk| vk != 0 && held(vk);
        [0, 1].map(|i| {
            down(b.light_triggers[i]).then(|| {
                let [lower, higher] = b.trigger_trim[i];
                i8::from(down(higher)) - i8::from(down(lower))
            })
        })
    }
}

/// Keep both ramps and momentary pressures with the mouse so losing focus
/// or closing capture discards them along with mouse movement.
#[derive(Default)]
struct AnalogTriggers {
    mode: TriggerMode,
    level: [f32; 2],
    pressure: [Option<f32>; 2],
    last: Option<Instant>,
    held_over: [bool; 2],
}

impl AnalogTriggers {
    fn step(&mut self, now: Instant, mode: TriggerMode, held: [bool; 2], trim: [Option<i8>; 2]) {
        if self.mode != mode {
            self.mode = mode;
            self.pressure = [None; 2];
            self.level = [0.0; 2];
            self.last = None;
        }
        if !mode.paired() {
            // A trigger still down when the minigame finishes must be released
            // before it can become a full digital press in the world.
            for (over, down) in self.held_over.iter_mut().zip(held) {
                *over &= down;
            }
            if mode == TriggerMode::Off {
                return;
            }
        } else {
            self.held_over = held;
        }
        let dt = self.last.replace(now).map_or(0.0, |t| now.duration_since(t).as_secs_f32().min(0.1));
        for i in 0..2 {
            // As in larpcity/larp #1579, a complete sweep takes 800 ms.
            // Always start at half, even if a trim key is already down.
            self.pressure[i] = trim[i].map(|dir| match self.pressure[i] {
                None => 0.5,
                Some(p) => (p + f32::from(dir) * dt / 0.8).clamp(0.0, 1.0),
            });
            if self.pressure[i].is_some() {
                // Never build up a hidden mouse squeeze behind a hold.
                self.level[i] = 0.0;
            } else if mode == TriggerMode::Scripted {
                let rate = if held[i] { 0.8 } else { -0.6 };
                self.level[i] = (self.level[i] + rate * dt).clamp(0.0, 1.0);
            }
        }
    }

    fn finish(&self, mut pad: PadState, retain_taps: bool) -> Sample {
        for (i, trigger) in [&mut pad.left_trigger, &mut pad.right_trigger].into_iter().enumerate() {
            if self.mode == TriggerMode::Scripted {
                *trigger = self.pressure[i].unwrap_or(self.level[i]);
            } else if let Some(p) = self.pressure[i] {
                // Digital clicks take priority over explicit light holds.
                *trigger = trigger.max(p);
            }
        }
        // Digital retention promotes any trigger above half to a full press.
        Sample { pad, retain_taps: retain_taps && self.mode == TriggerMode::Off, ..Default::default() }
    }
}

// Defer a rescan as a whole if it would move a continuous press. Mixing
// individual old and new routes can collide and has no unique prompt inverse.
#[derive(Default)]
struct HeldLayout {
    seat: Option<Seat>,
    layout: PadLayout,
    down: [u64; 4],
}

impl HeldLayout {
    fn select(
        &mut self, b: &Bindings, seat: Seat, next: PadLayout, keys: &[KeyState], held: impl Fn(u8) -> bool,
    ) -> PadLayout {
        let mut down = [0u64; 4];
        let index = |vk: u8| (usize::from(vk / 64), 1u64 << (vk % 64));
        for vk in keys.iter().map(|key| key.virtual_key)
            .chain([1, 2, 4, 5, 6, WHEEL_UP, WHEEL_DOWN].into_iter().filter(|&vk| held(vk)))
        {
            let (word, bit) = index(vk);
            down[word] |= bit;
        }
        let previous = std::mem::replace(&mut self.down, down);
        let same_seat = self.seat.replace(seat) == Some(seat);
        if same_seat && self.layout != next {
            let continuous = |vk| key_sides(vk).into_iter().any(|side| {
                let (word, bit) = index(side);
                previous[word] & down[word] & bit != 0
            });
            let moved = |source| self.layout.source(source) != next.source(source);
            let axis = |i: usize, source| moved(source) && b.axes[i].iter().copied().any(continuous);
            let button = b.buttons.iter().any(|&(vk, bit)| {
                (seat == Seat::None || matches!(bit, Y | RIGHT_SHOULDER)) && continuous(vk)
                    && PAD_SOURCES.iter().position(|&mask| mask == bit).is_some_and(|i| moved(i as u8))
            });
            let other = if seat == Seat::None {
                axis(0, 9) || axis(1, 12) || (moved(6) && b.sprint.iter().copied().any(continuous))
            } else {
                axis(4, 9) || axis(5, 12) || axis(0, 9)
                    || (moved(10) && continuous(b.horn))
                    || (seat == Seat::Driver && moved(6) && continuous(b.handbrake))
                    || b.axes[1].iter().any(|&vk| continuous(vk) && moved(if is_mouse_button(vk) { 11 } else { 12 }))
            };
            if button || other {
                return self.layout;
            }
        }
        self.layout = next;
        next
    }
}

/// Attack and release for keyboard gas, scoped to one seat and trigger destination.
#[derive(Default)]
struct GasRamp {
    route: Option<(Seat, u8)>,
    level: f32,
    last: Option<Instant>,
}

impl GasRamp {
    fn reset(&mut self) {
        *self = Self::default();
    }

    fn select(&mut self, seat: Seat, destination: u8, enabled: bool) {
        let route = (enabled && matches!(destination, 9 | 12)).then_some((seat, destination));
        if self.route != route {
            self.reset();
            self.route = route;
        }
    }

    /// The trigger to send for a keyboard gas `target` (0 or 1). With `rise_ms == 0` the target
    /// passes through unchanged, as before.
    fn step(&mut self, now: Instant, target: f32, rise_ms: u16, fall_ms: u16) -> f32 {
        if rise_ms == 0 {
            self.reset();
            return target;
        }
        let dt = self.last.replace(now).map_or(0.0, |t| now.saturating_duration_since(t).as_secs_f32().min(0.1));
        let target = target.clamp(0.0, 1.0);
        if target > self.level {
            self.level = (self.level + dt * 1000.0 / f32::from(rise_ms)).min(target);
        } else if fall_ms == 0 {
            self.level = target;
        } else {
            self.level = (self.level - dt * 1000.0 / f32::from(fall_ms)).max(target);
        }
        self.level
    }
}

/// Seats whose keyboard W/S are gas and brake. Aircraft keep W/S as throttle.
fn is_driving_seat(seat: Seat) -> bool {
    matches!(seat, Seat::Driver | Seat::BoatDriver)
}

/// Whether the pad layout routes driving controls this frame. The gas ramp follows this, so it
/// never touches aircraft, passengers, cinematic cameras, the radial wheel or quick navigation.
fn routes_driving(seat: Seat, in_world: bool, radial_wheel: bool, quick_nav: bool, any_cinematic: bool) -> bool {
    in_world && is_driving_seat(seat) && !radial_wheel && !quick_nav && !any_cinematic
}

#[derive(Default)]
struct Mouse {
    window: usize,
    routing: HeldLayout,
    triggers: AnalogTriggers,
    gas: GasRamp,
    velocity: [f32; 2],
    stick: [f32; 2],
    /// Positional 360-degree virtual stick for Weapon Wheel (`Tab`), `Alt`
    /// (`RightStickMouse`), and locked-camera minigames (hotwiring/lockpicking):
    /// stays rock-steady at its exact angle when the mouse stops moving.
    pos_stick: [f32; 2],
    /// 0 = inactive, 1 = radial wheel, 2 = Alt right-stick, 3 = locked-camera minigame.
    pos_mode: u8,
    dialogue: DialogueInput,
    last_dialogue_focus: Option<Instant>,
    last: Option<Instant>,
    last_motion: Option<Instant>,
    centered: bool,
}

static UI_SPACE_CONSUMED: AtomicBool = AtomicBool::new(false);

static DIALOGUE_FOCUS: AtomicBool = AtomicBool::new(false);
/// Omega: whether Focus is toggled on (`FocusMode = toggle`).
static FOCUS_LATCH: AtomicBool = AtomicBool::new(false);
/// Omega: whether a Focus key was down at the last poll.
static FOCUS_DOWN: AtomicBool = AtomicBool::new(false);

/// Omega: `FocusMode = toggle` (default) makes the Focus keys (Caps Lock) a
/// switch. `OMEGA_FOCUS_TOGGLE=0` holds as before, whatever the file says.
fn focus_toggle_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !std::env::var("OMEGA_FOCUS_TOGGLE").is_ok_and(|v| v.trim() == "0"))
}

// A driver needs a fresh LS+RS edge for each activation. Leaving the
// clicks latched also masks independent horn and look-behind presses.
fn driver_focus_press(seat: Seat) -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    matches!(seat, Seat::Driver | Seat::BoatDriver)
        && *ON.get_or_init(|| !std::env::var("OMEGA_DRIVER_FOCUS_PRESS").is_ok_and(|v| v.trim() == "0"))
}

/// One poll of the Focus switch: a fresh press while `active` (in the world,
/// no menu) flips it and returns the new state; out of the world it lets go.
fn step_focus_latch(focus_down: bool, active: bool) -> Option<bool> {
    let was_down = FOCUS_DOWN.swap(focus_down, Relaxed);
    if !active {
        FOCUS_LATCH.store(false, Relaxed);
        None
    } else if focus_down && !was_down {
        Some(!FOCUS_LATCH.fetch_xor(true, Relaxed))
    } else {
        None
    }
}

/// The window lost the focus (alt-tab, a click elsewhere): Focus lets go,
/// and a Focus key still down when it comes back is not a new press. Only a
/// real press of the key in the window switches Focus.
fn blur_focus_latch() {
    FOCUS_LATCH.store(false, Relaxed);
    FOCUS_DOWN.store(true, Relaxed);
}

pub(crate) fn focus_toggle() -> bool {
    load_bindings().is_some_and(|b| b.focus_toggle)
}

pub(crate) fn set_focus_toggle(on: bool) -> Result<PathBuf, String> {
    mutate_key("FocusMode", &[], if on { "toggle" } else { "hold" })
}

static DIALOGUE_PROMPTS_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Whether the contextual dialogue keys should receive input.
pub(crate) fn dialogue_focused() -> bool {
    DIALOGUE_FOCUS.load(Relaxed)
}

/// Keep the dialogue glyphs through the title's fade after focus release.
pub fn dialogue_prompts_active() -> bool {
    DIALOGUE_PROMPTS_ACTIVE.load(Relaxed)
}

#[derive(Default)]
struct DialogueInput {
    r_pressed: Option<Instant>,
    greet_until: Option<Instant>,
}

impl DialogueInput {
    fn buttons(&mut self, focused: bool, now: Instant, held: impl Fn(u8) -> bool) -> u32 {
        const PET_HOLD: Duration = Duration::from_millis(350);
        const GREET_PULSE: Duration = Duration::from_millis(80);
        if !focused {
            *self = Self::default();
            return 0;
        }

        let mut buttons = 0;
        if held(b'R') {
            let pressed = *self.r_pressed.get_or_insert(now);
            self.greet_until = None;
            if now.duration_since(pressed) >= PET_HOLD {
                buttons |= Y;
            }
        } else {
            if let Some(pressed) = self.r_pressed.take()
                && now.duration_since(pressed) < PET_HOLD {
                self.greet_until = Some(now + GREET_PULSE);
            }
            if self.greet_until.is_some_and(|until| now < until) {
                buttons |= A;
            }
        }
        if held(b'F') { buttons |= X; }
        if held(b'E') { buttons |= B; }
        // Omega: Y has its own key, so its prompt does not share R with A (holding R still pets).
        if held(b'X') { buttons |= Y; }
        buttons
    }
}

fn mouse() -> MutexGuard<'static, Mouse> {
    static STATE: OnceLock<Mutex<Mouse>> = OnceLock::new();
    STATE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// The cursor's displacement from the client area's centre, and the cursor
/// put back there; `None` without the focus, or with the cursor outside
/// the client area before the look has it.
fn recenter(hwnd: HWND, centered: bool) -> Option<[i32; 2]> {
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut cursor = POINT { x: 0, y: 0 };
    // SAFETY: plain Win32 queries on a window of this process.
    unsafe {
        if wm::GetClientRect(hwnd, &mut rect) == 0 || rect.right <= 0 || rect.bottom <= 0 {
            return None;
        }
        let mut top_left = POINT { x: 0, y: 0 };
        let mut bottom_right = POINT { x: rect.right, y: rect.bottom };
        if windows_sys::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut top_left) == 0
            || windows_sys::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut bottom_right) == 0
            || wm::GetCursorPos(&mut cursor) == 0
            || wm::GetForegroundWindow() != hwnd
        {
            return None;
        }
        // Not pulled from the title bar or outside before the look has it.
        if !centered
            && (cursor.x < top_left.x || cursor.x >= bottom_right.x || cursor.y < top_left.y || cursor.y >= bottom_right.y)
        {
            return None;
        }
        let center = POINT {
            x: top_left.x + (bottom_right.x - top_left.x) / 2,
            y: top_left.y + (bottom_right.y - top_left.y) / 2,
        };
        let delta = [cursor.x - center.x, cursor.y - center.y];
        if menu_open() {
            return None;
        }
        if delta != [0, 0] && wm::SetCursorPos(center.x, center.y) == 0 {
            return None;
        }
        Some(delta)
    }
}

impl Mouse {
    fn sync_window(&mut self, window: usize, buttons: &MouseButtons, taps: &mut Taps) {
        // Focus can leave and return to the same HWND between polls. Reset
        // both analog state and unread presses before sampling any new clicks.
        if buttons.focus_lost.swap(false, Acquire) || self.window != window {
            *self = Self { window, ..Default::default() };
            taps.reset();
        }
    }

    fn finish_sample(&self, pad: PadState, retain_taps: bool) -> Sample {
        let mut sample = self.triggers.finish(pad, retain_taps);
        if self.gas.level > 0.0 {
            sample.gas_trigger = self.gas.route.map(|(_, destination)| destination);
        }
        sample
    }

    fn update_look(&mut self, delta: [i32; 2], now: Instant, elapsed: Duration, sensitivity: f32) {
        if delta != [0, 0] {
            self.last_motion = Some(now);
            crate::vehicle::note_mouse_motion();
        }
        if self.last_motion.is_none_or(|t| now.duration_since(t) >= Duration::from_millis(40)) {
            self.velocity = [0.0; 2];
            self.stick = [0.0; 2];
            return;
        }
        let seconds = elapsed.as_secs_f32().max(0.001);
        let weight = 1.0 - (-seconds / 0.020).exp();
        // Velocity filtered before it is limited: clamping bursts first
        // loses motion at low frame rates.
        for (v, d) in self.velocity.iter_mut().zip([delta[0] as f32, -(delta[1] as f32)]) {
            let target = d * sensitivity * 0.008 / seconds;
            *v += weight * (target - *v);
        }
        let length = self.velocity[0].hypot(self.velocity[1]);
        if length <= 0.001 {
            self.stick = [0.0; 2];
        } else {
            // Small movements past the controller's dead zone, direction kept.
            let gain = (0.24 + 0.76 * length.min(1.0)) / length;
            self.stick = self.velocity.map(|v| v * gain);
        }
    }

    /// Positional 360-degree virtual thumbstick: integrates mouse counts inside the
    /// unit circle and holds exact angle & deflection steady when the mouse stops.
    fn update_positional_stick(&mut self, delta: [i32; 2], sensitivity: f32) {
        let scale = sensitivity * 0.06;
        let mut x = self.pos_stick[0] + (delta[0] as f32) * scale;
        let mut y = self.pos_stick[1] - (delta[1] as f32) * scale;
        let r = x.hypot(y);
        if r > 1.0 {
            x /= r;
            y /= r;
        }
        self.pos_stick = [x, y];
        self.stick = [x, y];
    }
}

fn normalize_unit_circle(x: f32, y: f32) -> (f32, f32) {
    let len = x.hypot(y);
    if len > 1.0 { (x / len, y / len) } else { (x, y) }
}

const LT: u32 = 1 << 14;
const RT: u32 = 1 << 15;

// Source order in the title's 0x3000..0x300f controller inputs.
const PAD_SOURCES: [u32; 16] = [
    UP, RIGHT, DOWN, LEFT, Y, B, A, X, LEFT_SHOULDER, LT, LEFT_STICK,
    RIGHT_SHOULDER, RT, RIGHT_STICK, VIEW, MENU,
];

#[derive(Clone, Copy, Default)]
struct GameplayControls {
    fixed_wing: bool,
    layout: PadLayout,
    shoulder_bound: bool,
    blocked_triggers: [bool; 2],
    sprint_tap_release: bool,
    /// Console sprint is at its jog step: the stick is scaled.
    console_jog: bool,
    /// Photo mode: menu keys, with C its Reset camera (left stick click) alone.
    photo: bool,
    aircraft_native_yaw: bool,
}

// Read from the original mask, so swaps and cycles cannot cascade.
fn route_bits(layout: PadLayout, pressed: u32) -> u32 {
    if pressed == 0 || layout == PadLayout::default() {
        return pressed;
    }
    let mut routed = 0;
    for (source, bit) in PAD_SOURCES.into_iter().enumerate() {
        if pressed & bit != 0 {
            routed |= PAD_SOURCES[usize::from(layout.source(source as u8))];
        }
    }
    routed
}

impl GameplayControls {
    fn route(self, buttons: u32, left_trigger: f32, right_trigger: f32) -> (u32, f32, f32) {
        let pressed = buttons
            | if left_trigger > 0.0 { LT } else { 0 }
            | if right_trigger > 0.0 { RT } else { 0 };
        let routed = route_bits(self.layout, pressed);
        (
            routed & !(LT | RT),
            f32::from(u8::from(routed & LT != 0)),
            f32::from(u8::from(routed & RT != 0)),
        )
    }
}

/// Evaluates the virtual gamepad state for the current seat, UI mode, and held keys.
#[allow(clippy::too_many_arguments)]
fn interaction_focus(b: &Bindings, seat: Seat, held: impl Fn(u8) -> bool) -> bool {
    if seat == Seat::None {
        b.axes[0].iter().copied().any(held)
    } else if matches!(seat, Seat::Driver | Seat::BoatDriver | Seat::Passenger) {
        b.buttons.iter().any(|&(vk, bit)| bit == UP && held(vk))
    } else {
        false
    }
}

/// Omega: Ctrl crouches but C is the LS key: the Ctrl keys of the `LS` line
/// (or an explicit `Crouch` line) only crouch, so LS prompts show C.
/// `OMEGA_CROUCH_KEY=0` keeps Ctrl a plain LS key.
fn crouch_key_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !std::env::var("OMEGA_CROUCH_KEY").is_ok_and(|v| v.trim() == "0"))
}

/// Omega: the 15 December defaults put Shift on LS, which crouches in this title, while
/// Shift also sprints through A. A file that still has the sprint key on the LS line
/// loses it there (LS falls back to C, taken off B). `OMEGA_SPRINT_LS_MIGRATE=0` keeps it.
/// Omega: sprint is the left stick click and never the pad's A (jump in the Default 1/3
/// layout), so the Tap A and Hold A modes (and the older LS ones) are Console now, whatever
/// an old file says. `OMEGA_SPRINT_A_MODES=1` keeps them. Not applied to unit-test parsing,
/// which exercises the old modes directly.
fn force_console_sprint(b: &mut Bindings) {
    if std::env::var("OMEGA_SPRINT_A_MODES").is_ok_and(|v| v.trim() == "1") {
        return;
    }
    if matches!(b.sprint_mode, SprintMode::TapA | SprintMode::HoldA | SprintMode::Click | SprintMode::HoldLs) {
        b.sprint_mode = SprintMode::Console;
    }
}

fn migrate_sprint_on_ls(b: &mut Bindings) {
    if std::env::var("OMEGA_SPRINT_LS_MIGRATE").is_ok_and(|v| v.trim() == "0")
        || matches!(b.sprint_mode, SprintMode::Click | SprintMode::HoldLs)
    {
        return;
    }
    let sprint_key = |vk: u8| b.sprint.iter().any(|&s| s != 0 && key_sides(s).iter().any(|side| key_sides(vk).contains(side)));
    let shared: Vec<u8> = b.buttons.iter()
        .filter(|&&(vk, bit)| bit == LEFT_STICK && vk != 0 && sprint_key(vk)).map(|&(vk, _)| vk).collect();
    if shared.is_empty() {
        return;
    }
    b.buttons.retain(|&(vk, bit)| !(bit == LEFT_STICK && shared.contains(&vk)));
    if !b.buttons.iter().any(|&(_, bit)| bit == LEFT_STICK) {
        b.buttons.push((b'C', LEFT_STICK));
    }
}

fn split_crouch_keys(b: &mut Bindings, explicit: Option<Vec<u8>>, enabled: bool) {
    if !enabled {
        if let Some(keys) = explicit {
            b.buttons.extend(keys.into_iter().map(|k| (k, LEFT_STICK)));
        }
        return;
    }
    let ls: Vec<u8> = b.buttons.iter().filter(|&&(_, bit)| bit == LEFT_STICK).map(|&(vk, _)| vk).collect();
    let take: Vec<u8> = match explicit {
        Some(keys) => keys,
        None => ls.iter().copied().filter(|&vk| matches!(vk, 0x11 | 0xA2 | 0xA3)).collect(),
    };
    // LS must keep a key of its own (the layout needs one); else leave it whole.
    if take.is_empty() || ls.iter().all(|vk| take.contains(vk)) {
        if !take.is_empty() && ls.is_empty() {
            b.crouch = take;
        }
        return;
    }
    b.buttons.retain(|&(vk, bit)| !(bit == LEFT_STICK && take.contains(&vk)));
    b.crouch = take;
}

/// Omega: A's keys (Enter, never a sprint key) are held: on foot they press
/// the pad's A actions (`native_actions::SLOT_MELEE_A`). A Down key held for
/// camera views wins.
pub(crate) fn block_keys_held(held: impl Fn(u8) -> bool) -> bool {
    if kbm::active().is_some() {
        return NATIVE_SENDS.load(Relaxed) & kbm::SEND_BLOCK != 0;
    }
    let Some(b) = load_bindings() else { return false; };
    !b.buttons.iter().any(|&(vk, bit)| bit == DOWN && held(vk))
        && b.block.iter().copied().filter(|&vk| vk != 0).any(&held)
}

pub(crate) fn melee_a_keys_held(held: impl Fn(u8) -> bool) -> bool {
    if kbm::active().is_some() {
        return NATIVE_SENDS.load(Relaxed) & kbm::SEND_CONFIRM != 0;
    }
    let Some(b) = load_bindings() else { return false; };
    melee_a_keys_held_with(&b, held)
}

/// Omega: Shift is sprint and nothing else (the owner's rule): the pad's A
/// actions on foot (block, counter, A prompts) take the keys of the `A` line
/// (Enter), never a sprint key, even one the `A` line also names.
fn melee_a_keys_held_with(b: &Bindings, held: impl Fn(u8) -> bool) -> bool {
    let sprint_key = |vk: u8| b.sprint.iter().any(|&s| s != 0 && key_sides(s).iter().any(|side| key_sides(vk).contains(side)));
    !b.buttons.iter().any(|&(vk, bit)| bit == DOWN && held(vk))
        && b.buttons.iter().any(|&(vk, bit)| bit == A && vk != 0 && !sprint_key(vk) && held(vk))
}

pub(crate) fn native_foot_input(held: impl Fn(u8) -> bool) -> (bool, bool, bool) {
    if kbm::active().is_some() {
        let send = NATIVE_SENDS.load(Relaxed);
        return (send & kbm::SEND_JUMP != 0, send & kbm::SEND_SPRINT != 0, send & kbm::SEND_CROUCH != 0);
    }
    let Some(b) = load_bindings() else { return (false, false, false); };
    if b.buttons.iter().any(|&(vk, bit)| bit == DOWN && held(vk)) {
        return (false, false, false);
    }
    let crouch = b.buttons.iter().any(|&(vk, bit)| bit == LEFT_STICK && held(vk))
        || b.crouch.iter().copied().any(&held);
    if interaction_focus(&b, Seat::None, &held) {
        return (false, false, crouch);
    }
    let moving = b.axes[2..6].iter().flatten().copied().any(&held);
    let sprint = moving && match b.sprint_mode {
        SprintMode::HoldA => b.sprint.iter().copied().any(&held),
        SprintMode::Console => console_level() == ConsoleLevel::Sprint,
        _ => false,
    };
    let jump = b.buttons.iter().any(|&(vk, bit)| {
        bit == X && held(vk) && !(vk == 0x20 && UI_SPACE_CONSUMED.load(Relaxed))
    });
    (jump, sprint, crouch)
}

#[cfg(test)]
fn eval_pad(
    b: &Bindings,
    held: impl Fn(u8) -> bool,
    keys: &[KeyState],
    seat: Seat,
    cinematic: bool,
    radial_wheel: bool,
    ui: UiMode,
    ui_pad: PadState,
    sprint_buttons: u32,
    mouse_stick: [f32; 2],
    gameplay_controls: GameplayControls,
) -> PadState {
    eval_pad_with(
        b, held, keys, seat, cinematic, radial_wheel, ui, ui_pad, sprint_buttons, mouse_stick, gameplay_controls, false,
        &mut GasRamp::default(), Instant::now(),
    )
}

/// The native jump or crouch slot is bound (tests can say so).
fn native_bound(bound: fn() -> bool) -> bool {
    #[cfg(test)]
    if TEST_NATIVE_BOUND.with(std::cell::Cell::get) {
        return true;
    }
    bound()
}

#[cfg(test)]
thread_local! {
    static TEST_NATIVE_BOUND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static TEST_MENU_ACCEPT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The game's menu accept is live (the phone), or a test says so.
fn menu_accept_live() -> bool {
    #[cfg(test)]
    if TEST_MENU_ACCEPT.with(std::cell::Cell::get) {
        return true;
    }
    crate::native_actions::game_menu_accept_active()
}

fn eval_pad_with(
    b: &Bindings,
    held: impl Fn(u8) -> bool,
    keys: &[KeyState],
    seat: Seat,
    cinematic: bool,
    radial_wheel: bool,
    ui: UiMode,
    ui_pad: PadState,
    sprint_buttons: u32,
    mouse_stick: [f32; 2],
    gameplay_controls: GameplayControls,
    pad_fallback: bool,
    ramp: &mut GasRamp,
    now: Instant,
) -> PadState {
    let in_world = ui == UiMode::None;
    // Omega: in the weapon and item wheels Space and X are X, Enter and a click A.
    let wheel_keys = radial_wheel && in_world && wheel_keys_enabled();
    // Flight axes and gear remain available during Quick Navigation. Only
    // yaw and the Space override yield to the overlay.
    let flying = in_world && seat.is_aircraft();
    let fixed_wing = flying && gameplay_controls.fixed_wing;
    let regular_flight = b.flight_for(seat, true);
    let focused = in_world && !radial_wheel && interaction_focus(b, seat, &held);
    // The phone shares the game's menu actions, even when the world UI mode stays active.
    let menu_accept = in_world && menu_accept_live();
    let menu_blocks_foot = menu_accept && menu_accept_gates_foot_keys();
    // Holding D-Pad Down opens the title's Quick Navigation / Camera overlay
    // (`CINEMATIC [Esc]`, `MARKERS [Tab][Q]`, `CAMERA 1/2/3 [Space]`); yield
    // Space handbrake and aircraft yaw/shoot overrides so overlay buttons work
    // natively in cars and aircraft while keeping W/S/A/D driving intact.
    let show_hud = in_world && !radial_wheel && b.show_hud != 0 && held(b.show_hud);
    let quick_nav_held = show_hud || in_world
        && b.buttons
            .iter()
            .any(|&(vk, bit)| {
                if bit != DOWN || (fixed_wing && plane_reserved(vk)) {
                    return false;
                }
                let vk = if flying { regular_flight.remaining(vk) } else { vk };
                vk != 0 && held(vk)
            });
    let flight = b.flight_for(seat, radial_wheel || quick_nav_held);
    let other_held = |vk| {
        if fixed_wing && plane_reserved(vk) {
            return false;
        }
        let key = if flying { flight.remaining(vk) } else { vk };
        key != 0 && held(key)
    };
    let quick_nav_camera = quick_nav_held && !radial_wheel && quick_nav_camera_enabled(b);
    let native_jump = in_world && seat == Seat::None && !focused && !radial_wheel
        && !quick_nav_held && !menu_blocks_foot && !pad_fallback
        && b.native_actions.enabled && native_bound(crate::native_actions::jump_bound);
    let native_crouch = in_world && seat == Seat::None && !radial_wheel && !quick_nav_held && !pad_fallback
        && b.native_actions.enabled && native_bound(crate::native_actions::crouch_bound);
    // Omega: keys routed to the game's layout on foot (Default 1/3). Each line's keys
    // then press their button in full, as the pad does: Space presses the jump button
    // (jump, block, the A prompts) and C the crouch button (crouch, the B prompts), on
    // top of the native jump and crouch. Natively alone, the button's other actions
    // had no key, though their prompts showed Space or C.
    let foot_routed = in_world && seat == Seat::None && !radial_wheel && !quick_nav_held
        && gameplay_controls.layout != PadLayout::default();
    // A key on both the B line and the LS line (C) is the LS line's alone there: the
    // B line goes to the melee button in that layout, and the LS line already presses B.
    let ls_key = |vk: u8| b.buttons.iter().any(|&(k, bit)| bit == LEFT_STICK && k == vk);
    // Omega: on the pause map the left stick click is Recenter and its prompt shows C, so C
    // presses it alone there, not also B (which leaves the map); Backspace and R still do.
    let map = ui == UiMode::Map || gameplay_controls.photo;
    let driving = in_world && matches!(seat, Seat::Driver | Seat::BoatDriver);
    // The wheel shows literal button caps. Give it Space, Shift and Ctrl
    // while keeping steering, throttle and brake available.
    let driving_buttons = driving && !radial_wheel;
    let driving_shortcuts = routes_driving(seat, in_world, radial_wheel, quick_nav_held, cinematic);
    ramp.select(seat, gameplay_controls.layout.source(12), driving_shortcuts && b.vehicle.gas_rise_ms != 0);
    // Keep Horn active in scripted / cinematic vehicle cameras so mission
    // prompts (e.g., honking to signal a passenger) remain reachable while
    // Ctrl stays reserved for leaning. Still yield to radial wheel and Quick Nav.
    let horn_active = driving_buttons && !quick_nav_held && b.horn != 0;
    let handbrake_active = driving_shortcuts && seat == Seat::Driver && !menu_blocks_foot && b.handbrake != 0;
    let piloting = flying && !quick_nav_held && !menu_blocks_foot;
    let [yaw_left_vk, yaw_right_vk] = if piloting { flight.yaw } else { [0; 2] };
    let shoot_fallback_vk = if piloting {
        if flight.fire != 0 { flight.fire } else { flight.fire_fallback }
    } else {
        0
    };
    // While aiming on foot with `NativeActions = 1`, suppress the `SwitchShoulder` key
    // (default `X`) from pressing Xbox pad buttons (e.g. `X = Space, X`) so it only fires
    // native `INPUT_SWITCH_SHOULDER` without jumping/rolling/reloading.
    let aiming_on_foot = in_world
        && seat == Seat::None
        && !radial_wheel
        && !quick_nav_held
        && b.axes[0].iter().copied().any(&held);
    let suppress_shoulder_vk = if aiming_on_foot
        && b.native_actions.enabled
        && gameplay_controls.shoulder_bound
    {
        b.native_actions.switch_shoulder
    } else {
        0
    };

    // A direct binding on the auto-sprint key would fill every gap between
    // taps (#874). Keep independent A keys, including the other modifier side.
    let button_held = |vk, bit| {
        if bit == A && gameplay_controls.sprint_tap_release {
            return key_sides(vk).into_iter().any(|side| {
                held(side) && !b.sprint.iter().any(|&key| key_sides(key).contains(&side))
            });
        }
        other_held(vk)
    };
    let mut buttons = b
        .buttons
        .iter()
        .filter(|&&(vk, bit)| {
            !(radial_wheel && ((vk == 0x20 && !wheel_keys) || bit == RIGHT_SHOULDER || (vk == b'R' && bit == B)))
                // Omega: on foot Enter stays the title's own confirm; seated it is a literal A.
                && !(bit == A && ((in_world && seat == Seat::None && !focused && !radial_wheel && !pad_fallback && vk == 0x0d)
                || ((!in_world || focused) && matches!(vk, 0x10 | 0xa0 | 0xa1))))
                && !(menu_accept && !pad_fallback && bit == A && vk == 0x0d)
                && !(native_jump && bit == X && !foot_routed)
                && !(native_crouch && bit == LEFT_STICK && !foot_routed)
                && !(foot_routed && bit == B && (ls_key(vk) || vk == 0x08))
                && !(quick_nav_camera && bit == B && vk == b'R')
                && !(map && bit == B && ls_key(vk))
                && !(driving_buttons && lean_key(vk))
                && !(horn_active && vk == b.horn)
                // Omega: the horn has its own key; a key shared with another line (C is also B) does not honk it.
                && !(horn_active && bit == LEFT_STICK && b.buttons.iter().any(|&(k, other)| k == vk && other != LEFT_STICK))
                && !(handbrake_active && vk == b.handbrake)
                && !(yaw_left_vk != 0 && vk == yaw_left_vk)
                && !(yaw_right_vk != 0 && vk == yaw_right_vk)
                && !(shoot_fallback_vk != 0 && vk == shoot_fallback_vk)
                && !(piloting && flight.fire != 0 && bit == RIGHT_SHOULDER)
                && !(suppress_shoulder_vk != 0 && vk == suppress_shoulder_vk)
                && button_held(vk, bit)
        })
        .fold(0, |v, &(_, bit)| v | bit);
    if show_hud {
        buttons |= DOWN;
    }
    if quick_nav_camera && other_held(b'R') {
        buttons |= X;
    }
    if radial_wheel && held(b'R') {
        buttons |= RIGHT_SHOULDER;
    }
    if radial_wheel && !menu_accept
        && (held(0x0d) || (!wheel_keys && held(0x20)) || (wheel_keys && held(0x01)))
    {
        // The Items wheel applies the selection with A while its opener is held.
        buttons |= A;
    }
    // Omega: the X key presses the wheel's X (use the item, e.g. Zombix heals).
    if wheel_keys && held(b'X') {
        buttons |= X;
    }

    // Only purpose-specific vehicle actions follow the active layout. An
    // additional manual LS (e.g. nitro on Num2) remains a literal pad click.
    let mut vehicle_actions = 0;
    let driving_key = |vk| (horn_active && vk == b.horn) || (handbrake_active && vk == b.handbrake);
    if horn_active && held(b.horn) {
        vehicle_actions |= LEFT_STICK;
    }
    if driving && !quick_nav_held && drive_x_enabled() && held(b'X')
        && !b.buttons.iter().any(|&(vk, _)| vk == b'X')
    {
        buttons |= X;
    }
    if handbrake_active && held(b.handbrake) {
        vehicle_actions |= A;
    }
    if piloting && !gameplay_controls.aircraft_native_yaw {
        for (vk, button) in flight.yaw.into_iter().zip([X, B]) {
            if vk != 0 && held(vk) {
                buttons |= button;
            }
        }
    }
    if shoot_fallback_vk != 0 && other_held(shoot_fallback_vk) {
        buttons |= RIGHT_SHOULDER;
    }
    let axis_any = |vks: &[u8], skip_vk: &[u8]| -> f32 {
        u8::from(vks.iter().copied().any(|vk| !skip_vk.contains(&vk) && other_held(vk))) as f32
    };
    let yaw_skip = [yaw_left_vk, yaw_right_vk];
    let trigger = |i: usize| {
        if gameplay_controls.blocked_triggers[i] {
            0.0
        } else {
            axis_any(&b.axes[i], if piloting { &yaw_skip } else { &[] })
        }
    };
    let lt_base = trigger(0);
    let rt_base = trigger(1);
    let axis = |vks: &[u8]| f32::from(u8::from(vks.iter().copied().any(&held)));
    let roll_override = flying && !flight.roll[0].is_empty();
    let move_left = if roll_override { axis(&flight.roll[0]) } else { axis_any(&b.axes[2], &[]) };
    let move_right = if roll_override { axis(&flight.roll[1]) } else { axis_any(&b.axes[3], &[]) };
    let move_down = axis(&b.axes[4]);
    let move_up = axis(&b.axes[5]);
    let look_left = axis_any(&b.axes[6], &[]);
    let look_right = axis_any(&b.axes[7], &[]);
    let look_down = axis_any(&b.axes[8], &[]);
    let look_up = axis_any(&b.axes[9], &[]);

    // A synthesized A sprint follows the active layout. The optional L3 modes
    // explicitly request a controller stick click and are kept as configured.
    let mut left_trigger = lt_base;
    let mut right_trigger = rt_base;
    if in_world && seat == Seat::None && !radial_wheel && !quick_nav_held {
        (buttons, left_trigger, right_trigger) =
            gameplay_controls.route(buttons | (sprint_buttons & A), lt_base, rt_base);
        // Omega: Backspace stays the pad's B (Back on the phone) where the B line goes
        // to the melee button; C presses B through the LS line there too.
        if foot_routed && b.buttons.iter().any(|&(vk, bit)| bit == B && vk == 0x08) && other_held(0x08) {
            buttons |= B;
        }
        buttons |= sprint_buttons & !A;
    } else {
        buttons |= sprint_buttons;
    }
    let mut left_y = move_up - move_down;

    if flying {
        if fixed_wing {
            right_trigger = right_trigger.max(f32::from(u8::from(held(0x10))));
            left_trigger = left_trigger.max(f32::from(u8::from(held(0x11))));
            // The general movement and trigger bindings must not reuse these four keys.
            left_y = f32::from(u8::from(held(b'W'))) - f32::from(u8::from(held(b'S')));
        } else if flight.throttle() {
            // Omega: Shift and Ctrl are the throttle (right and left trigger); W and S pitch
            // through the left stick (move_up, move_down), A and D roll, Q and E are the rudder.
            right_trigger = right_trigger.max(axis(&flight.pitch[0]));
            left_trigger = left_trigger.max(axis(&flight.pitch[1]));
        } else if !flight.pitch[0].is_empty() {
            right_trigger = right_trigger.max(move_up);
            left_trigger = left_trigger.max(move_down);
            left_y = axis(&flight.pitch[0]) - axis(&flight.pitch[1]);
        }
        if flight.gear != 0 && held(flight.gear) {
            buttons |= LEFT_STICK;
        }
    }

    if driving {
        // W / S are gas / brake, Shift / Ctrl lean (left stick Y).
        // VehicleAim is handled separately from the brake. Cinematic cameras
        // keep the original triggers for the speed prompts.
        if cinematic {
            if vehicle_actions != 0 {
                let (mapped, _, _) = gameplay_controls.route(vehicle_actions, 0.0, 0.0);
                buttons |= mapped;
            }
            left_trigger = left_trigger.max(move_down);
            right_trigger = right_trigger.max(move_up);
        } else {
            let aim = b.native_actions.vehicle_aim;
            let vehicle_held = |vk| !driving_key(vk) && held(vk);
            let brake = b.axes[0].iter().copied().any(|vk| {
                !is_mouse_button(vk) && !(b.native_actions.enabled && vk == aim) && vehicle_held(vk)
            });
            let gas = b.axes[1].iter().copied().any(|vk| !is_mouse_button(vk) && vehicle_held(vk));
            let firing = b.axes[1].iter().copied().any(|vk| is_mouse_button(vk) && vehicle_held(vk));
            if !radial_wheel && firing {
                vehicle_actions |= RIGHT_SHOULDER;
            }
            // Keep explicit pad keys in other contexts (radial / quick nav).
            if driving_shortcuts {
                vehicle_actions |= buttons & (Y | RIGHT_SHOULDER);
                buttons &= !(Y | RIGHT_SHOULDER);
            }
            // Split keyboard gas before routing collapses inputs into a digital mask.
            // Mouse fire, other actions sharing a trigger and literal UI input stay independent.
            let mut digital = f32::from(u8::from(gas)).max(move_up);
            let mut pressure = 0.0;
            if ramp.route.is_some() {
                let mouse = |vk| is_mouse_button(vk) || matches!(vk, WHEEL_UP | WHEEL_DOWN);
                let mouse_gas = b.axes[5].iter().copied().any(|vk| mouse(vk) && held(vk))
                    || b.axes[1].iter().copied().any(|vk| matches!(vk, WHEEL_UP | WHEEL_DOWN) && vehicle_held(vk));
                // A simultaneous mouse press must not interrupt a held keyboard ramp.
                let keyboard = if mouse_gas {
                    b.axes[5].iter().copied().any(|vk| !mouse(vk) && held(vk))
                        || b.axes[1].iter().copied().any(|vk| !mouse(vk) && vehicle_held(vk))
                } else {
                    digital > 0.0
                };
                pressure = ramp.step(
                    now, f32::from(u8::from(keyboard)), b.vehicle.gas_rise_ms, b.vehicle.gas_fall_ms,
                );
                digital = f32::from(u8::from(mouse_gas));
            }
            let (mapped, mut lt, mut rt) = gameplay_controls.route(
                vehicle_actions,
                f32::from(u8::from(brake)).max(move_down),
                digital,
            );
            match ramp.route {
                Some((_, 9)) => lt = lt.max(pressure),
                Some((_, 12)) => rt = rt.max(pressure),
                _ => {}
            }
            buttons |= mapped;
            left_trigger = lt;
            right_trigger = rt;
        }
        // A side-specific horn or handbrake consumes just that side. A
        // generic Shift/Ctrl binding consumes both physical keys.
        let lean_held = |generic, left, right| {
            driving_buttons && !driving_key(generic)
                && [left, right].into_iter().any(|vk| !driving_key(vk) && key_held(keys, vk))
        };
        let lean_fwd = u8::from(lean_held(0x10, 0xA0, 0xA1)) as f32;
        let lean_back = u8::from(lean_held(0x11, 0xA2, 0xA3)) as f32;
        let lean = lean_fwd - lean_back;
        // In Cinematic / scripted vehicle cameras, let W/S also drive left_y when
        // Shift/Ctrl are not held so scripted vehicle minigames keep W/S on Left Stick.
        left_y = if cinematic && lean == 0.0 {
            move_up - move_down
        } else {
            lean
        };
    }

    // UI input and explicit physical chords bypass gameplay remapping.
    buttons |= ui_pad.buttons;
    left_trigger = left_trigger.max(ui_pad.left_trigger);
    right_trigger = right_trigger.max(ui_pad.right_trigger);
    if in_world && seat == Seat::None && !native_crouch && !radial_wheel
        && b.crouch.iter().copied().any(&other_held)
    {
        buttons |= LEFT_STICK;
    }
    // Held, or toggled on by an earlier press (`FocusMode = toggle`).
    let focus_on = b.focus.iter().copied().any(other_held)
        || (!driver_focus_press(seat) && b.focus_toggle && focus_toggle_enabled() && FOCUS_LATCH.load(Relaxed));
    if in_world && focus_on {
        buttons |= LEFT_STICK | RIGHT_STICK;
    }
    // Omega: on the pause map the Focus key (Caps Lock) is the right stick click, 2D view.
    if map && b.focus.iter().copied().any(&other_held) {
        buttons |= RIGHT_STICK;
    }
    // The wheel uses the trigger actions to cycle variants. Keep these
    // keyboard shortcuts scoped to the wheel so WASD still moves the player.
    if radial_wheel {
        // A and D switch wheel categories. While driving, the throttle and
        // brake stay held through the wheel.
        let (lt, rt) = if driving { (left_trigger, right_trigger) } else { (0.0, 0.0) };
        left_trigger = lt.max(move_left).max(ui_pad.left_trigger);
        right_trigger = rt.max(move_right).max(ui_pad.right_trigger);
    }
    let (left_x, left_y) = normalize_unit_circle(
        if radial_wheel { 0.0 } else { move_right - move_left }, left_y);
    let jog = if gameplay_controls.console_jog && in_world && seat == Seat::None && !radial_wheel { jog_scale() } else { 1.0 };
    let (left_x, left_y) = (left_x * jog, left_y * jog);
    let (look_x, look_y) = normalize_unit_circle(look_right - look_left, look_up - look_down);
    PadState {
        buttons,
        left_trigger,
        right_trigger,
        left_x,
        left_y,
        // Keyboard look keys override the mouse while held; normalized to unit circle.
        right_x: if look_x != 0.0 || look_y != 0.0 { look_x } else { mouse_stick[0] },
        right_y: if look_x != 0.0 || look_y != 0.0 { look_y } else { mouse_stick[1] },
    }
}

fn positional_mode(wheel: bool, manual: bool, locked: bool, radio: bool) -> u8 {
    if wheel && !radio {
        1
    } else if manual {
        2
    } else if locked && !radio {
        3
    } else {
        0
    }
}

// R is B in the shipped layout. Quick Navigation uses X to cycle cameras.
// Respect custom bindings that gave R a different job.
fn dedicated_plane_controls() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| !std::env::var("OMEGA_PLANE_THROTTLE_ONLY").is_ok_and(|v| v.trim() == "0"))
}

fn plane_reserved(vk: u8) -> bool {
    matches!(vk, b'W' | b'S' | 0x10 | 0x11 | 0xa0..=0xa3)
}

fn quick_nav_camera_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("OMEGA_QUICK_NAV_CAMERA").is_ok_and(|v| v.trim() == "0"))
}

fn quick_nav_camera_enabled(b: &Bindings) -> bool {
    quick_nav_camera_on()
        && b.buttons.iter().any(|&(vk, bit)| vk == b'R' && bit == B)
        && !b.buttons.iter().any(|&(vk, bit)| vk == b'R' && bit != B)
}

fn manual_stick_held(b: &Bindings, unlocked: bool, held: impl Fn(u8) -> bool) -> bool {
    !unlocked && b.right_stick_mouse != 0 && held(b.right_stick_mouse) && !held(0x0D) && !held(0x09)
}

// A scripted right stick can take over the camera while a driver is
// still operating a vehicle. Keep the explicit left-stick lean keys in
// that context without changing WASD, the triggers, or the right stick.
fn scripted_vehicle_lean(
    seat: Seat,
    context: StickContext,
    keyboard_driving: bool,
    world_input: bool,
    held: impl Fn(u8) -> bool,
) -> Option<f32> {
    if !world_input || !keyboard_driving || seat != Seat::Driver || context != StickContext::Minigame {
        return None;
    }
    match (held(0x10), held(0x11)) {
        (false, false) => None,
        (forward, back) => Some(f32::from(u8::from(forward)) - f32::from(u8::from(back))),
    }
}

fn control_seat(actual: Seat, keyboard_driving: bool, force_foot: bool, context: StickContext) -> Seat {
    if keyboard_driving && !force_foot && context != StickContext::Minigame {
        actual
    } else {
        Seat::None
    }
}

/// The native mode's router and what it sends the title's own actions.
fn native_router() -> MutexGuard<'static, kbm::Router> {
    static ROUTER: OnceLock<Mutex<kbm::Router>> = OnceLock::new();
    ROUTER.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

static NATIVE_SENDS: AtomicU8 = AtomicU8::new(0);

/// The native mode's prompt keys, sent once per context or binding change.
fn follow_native_keys(profile: &kbm::Profile, ctx: kbm::Ctx) {
    static SEEN: AtomicU64 = AtomicU64::new(0);
    let now = (kbm::REVISION.load(Acquire) << 8) | (ctx as u64 + 1);
    if SEEN.swap(now, Relaxed) == now {
        return;
    }
    larp_game::prompts::use_live_keys(&larp_game::prompts::LiveKeys {
        bound: kbm::prompt_keys(profile, ctx),
        driving: kbm::prompt_keys(profile, kbm::Ctx::Drive),
        routes: native_route_keys(),
    });
}

fn native_route_keys() -> [Option<u8>; larp_game::prompts::ROUTE_SLOTS] {
    kbm::CAP_KEYS.map(|vk| Some(vk).filter(|&vk| larp_game::prompts::key_has_label(vk)))
}

/// Each button's cap names the key that presses it in this context. The caps
/// are drawn once, so without this a button whose key differs between
/// contexts fell back to the controller picture.
fn native_caps(profile: &kbm::Profile, ctx: kbm::Ctx, layout: PadLayout) -> larp_game::prompts::RouteCaps {
    let mut caps = larp_game::prompts::RouteCaps::default();
    let mut taken = 0u16;
    // A button this context does not use still names its on-foot or menu key.
    let keys = [ctx, kbm::Ctx::Foot, kbm::Ctx::Menu].into_iter().flat_map(|c| kbm::cap_keys(profile, c));
    for (bit, routed, vk) in keys {
        let Some(mut source) = PAD_SOURCES.iter().position(|&b| b == bit) else { continue };
        if routed {
            source = usize::from(layout.source(source as u8));
        }
        if taken & (1 << source) != 0 {
            continue;
        }
        // A key without a cap (the wheel) leaves the button to a later one.
        if let Some(slot) = kbm::CAP_KEYS.iter().position(|&k| k == vk) {
            taken |= 1 << source;
            caps = caps.with(source as u8, slot);
        }
    }
    caps
}

/// The keys a mode switch or a rebind changes, for the title's own thread.
pub(crate) fn native_context_key() -> u8 {
    kbm::active().and_then(|p| kbm::find("foot.context").map(|i| native_pick(p.keys[i]))).unwrap_or(b'X')
}

/// The secondary key while it is down, else the primary.
fn native_pick([a, b]: [u8; 2]) -> u8 {
    if b != 0 && (is_mouse_button(b) && os_button_down(b) || !is_mouse_button(b) && key_down_now(b)) { b } else { a }
}

fn key_down_now(vk: u8) -> bool {
    // SAFETY: plain Win32 query.
    (unsafe { GetAsyncKeyState(i32::from(vk)) }) < 0
}

/// Native mode: the title's own actions take the keys the editor shows.
fn native_own_keys(profile: &kbm::Profile, mut cfg: NativeActionSettings) -> NativeActionSettings {
    use kbm::Native as N;
    let ctx = kbm::context();
    let own = |wanted: N| {
        kbm::ACTIONS.iter().enumerate()
            .find(|(_, a)| a.out == kbm::Out::Own(wanted) && a.ctx & (1 << ctx as u8) != 0)
            .map_or(0, |(i, _)| native_pick(profile.keys[i]))
    };
    cfg.aircraft_bumper_yaw = false;
    cfg.reserve_wheel_up = false;
    cfg.reserve_wheel_down = false;
    cfg.headlights = own(N::Headlights);
    cfg.quick_throw = own(N::Detonate);
    cfg.switch_shoulder = own(N::Shoulder);
    cfg.dive = own(N::Dive);
    cfg.vehicle_aim = own(N::VehicleAim);
    cfg.camera_view = own(N::Camera);
    cfg.look_behind = own(N::LookBehind);
    cfg.radio_next = own(N::RadioNext);
    cfg.radio_prev = own(N::RadioPrev);
    cfg.holster = own(N::Holster);
    cfg.prev_weapon = own(N::PrevWeapon);
    let yaw = |id| kbm::find(id).filter(|_| matches!(ctx, kbm::Ctx::Plane | kbm::Ctx::Heli))
        .map_or(0, |i| native_pick(profile.keys[i]));
    cfg.aircraft_yaw_left = yaw("air.yaw_left");
    cfg.aircraft_yaw_right = yaw("air.yaw_right");
    cfg
}

#[derive(Default)]
pub(super) struct Sample {
    pub pad: PadState,
    pub retain_taps: bool,
    pub(super) gas_trigger: Option<u8>,
}

impl Sample {
    pub(super) fn merge(self, physical: PadState, taps: &mut Taps, now: u64) -> PadState {
        let typed = taps.poll(self.pad, self.retain_taps, now);
        let mut merged = super::with_keys(physical, &typed);
        // Only ramped gas shares pressure with the controller. Scripted and
        // manual light holds still need their exact keyboard pressure.
        match self.gas_trigger {
            Some(9) => merged.left_trigger = merged.left_trigger.max(physical.left_trigger),
            Some(12) => merged.right_trigger = merged.right_trigger.max(physical.right_trigger),
            _ => {}
        }
        merged
    }
}

/// The pad mouse and keyboard make now, `keys` the keyboard's held keys as
/// the poll has them; `None` while off.
pub(super) fn sample(keys: &[KeyState], taps: &mut Taps) -> Option<Sample> {
    super::meritline::poll();
    let b = load_bindings()?;
    let b = b.as_ref();
    let mut m = mouse();
    // SAFETY: plain Win32 queries.
    let hwnd = unsafe { wm::GetForegroundWindow() };
    let mut pid = 0;
    unsafe { wm::GetWindowThreadProcessId(hwnd, &mut pid) };
    if MENU_OPEN.load(Relaxed) || hwnd.is_null() || pid != std::process::id() {
        crate::mouselook::set_captured(hwnd, false);
        crate::mouselook::set_right_stick_override(false);
        crate::mouselook::set_stick_routed(false);
        if m.window != 0 {
            super::menumouse::cancel();
        }
        *m = Mouse::default();
        clear_wheel_inputs();
        UI_SPACE_CONSUMED.store(false, Relaxed);
        DIALOGUE_FOCUS.store(false, Relaxed);
        DIALOGUE_PROMPTS_ACTIVE.store(false, Relaxed);
        blur_focus_latch();
        forget_buttons();
        native_router().release();
        NATIVE_SENDS.store(0, Relaxed);
        return Some(Sample { pad: PadState::default(), retain_taps: false, ..Default::default() });
    }
    m.sync_window(hwnd as usize, &LATCHED, taps);
    // The mouse buttons held now, a bit per virtual key, as the window's
    // messages name them (logical): see `logical_buttons`.
    let held_buttons = held_buttons();
    // On the title's menus and map the mouse is theirs (`menumouse`): its
    // buttons and wheel are not the bindings'. Back in the world, a button
    // still held from a menu's click does nothing until let go.
    let ui = crate::mouselook::ui_mode();
    let was_ui = UI_WAS_ON.swap(ui != UiMode::None, Relaxed);
    if ui != UiMode::None && !was_ui {
        forget_buttons();
        clear_wheel_inputs();
    } else if ui == UiMode::None && was_ui {
        SWALLOWED.store(held_buttons, Relaxed);
        forget_buttons();
    }
    // A button pressed while the title is held for its pipelines does
    // nothing until let go, so one held as the hold ends presses nothing.
    if larp_gpu::pipeline::holding_input() {
        SWALLOWED.fetch_or(held_buttons, Relaxed);
        forget_buttons();
    }
    // A focus click let go where the window missed its button-up.
    FOCUS_CLICK.fetch_and(held_buttons, Relaxed);
    SWALLOWED.fetch_and(held_buttons, Relaxed);
    let swallowed = ignored_buttons() & held_buttons;
    let mouse_buttons = LATCHED.poll_pad(held_buttons, super::now());
    let ui_pad = super::menumouse::pad(ui, held_buttons);
    let now = Instant::now();
    static START: OnceLock<Instant> = OnceLock::new();
    let ms = now.duration_since(*START.get_or_init(|| now)).as_millis() as u64;
    let wheel_key = wheel().poll(ms);
    let held = |vk: u8| match vk {
        _ if ui != UiMode::None && (is_mouse_button(vk) || vk == WHEEL_UP || vk == WHEEL_DOWN) => false,
        WHEEL_UP | WHEEL_DOWN => wheel_key == Some(vk),
        _ if is_mouse_button(vk) => swallowed & (1 << vk) == 0 && mouse_buttons & (1 << vk) != 0,
        _ => key_held(keys, vk),
    };

    // Hold `RightStickMouse` (default Alt) under `NativeAim = 1` to temporarily
    // pause 1:1 camera look and steer the 360-degree Right Stick with the mouse
    // (carjacking, lockpicking, fishing; ignores Alt+Enter / Alt+Tab).
    let unlocked = USER_UNLOCKED.load(Relaxed);
    let rs_mouse_held = ui == UiMode::None && manual_stick_held(b, unlocked, held);

    // The title's look takes the mouse 1:1 in the world; on its menus (or when
    // unlocked with F6) the cursor is free. On the weapon wheel (`Tab`), while
    // holding `RightStickMouse` (`Alt`), or during a locked-camera minigame
    // (hotwiring / lockpicking / fishing), the mouse drives a positional 360°
    // virtual right stick that holds its exact angle steady when you stop moving.
    let in_world = ui == UiMode::None && crate::mouselook::menu_or_paused().is_none();
    let native_eligible = crate::mouselook::installed() && in_world && !unlocked;
    // Omega: photo mode's camera turns with the right stick: the mouse is captured and
    // drives it (relative), as the fallback look does in the world.
    let photo = ui == UiMode::None && !in_world && crate::mouselook::photo_mode();
    let photo_look = photo && crate::mouselook::installed() && !unlocked;
    crate::mouselook::set_captured(hwnd, native_eligible || photo_look);
    let radial_wheel = crate::mouselook::radial_wheel_active();
    let rs_mouse = native_eligible && rs_mouse_held;
    crate::mouselook::set_right_stick_override(rs_mouse);
    let true_cinematic = crate::vehicle::is_true_cinematic_camera_active();
    let (actual_seat, model_type) = if in_world { crate::vehicle::seat_and_model() } else { (Seat::None, None) };
    let context = crate::native_actions::right_stick_context(|| actual_seat);
    let aiming = b.axes[0].iter().copied().any(&held);
    let camera_locked = in_world && !unlocked && !radial_wheel
        && (context == StickContext::Minigame
            || (actual_seat == Seat::None && !aiming && !true_cinematic
                && (context == StickContext::Inferred
                    || (context == StickContext::Idle && native_eligible
                        && crate::mouselook::camera_locked_for_minigame()))));
    let pos_mode = positional_mode(
        radial_wheel && (native_eligible || (!crate::mouselook::installed() && !unlocked && ui == UiMode::None)),
        rs_mouse || (!crate::mouselook::installed() && !unlocked && rs_mouse_held),
        camera_locked,
        context == StickContext::Radio,
    );
    let positional_stick = pos_mode != 0;
    // A different camera (for example a first-person mod) may not pull
    // the native look block. Send relative right-stick motion until it does.
    let fallback_look = photo_look || native_eligible && !positional_stick && !true_cinematic
        && context == StickContext::Idle && crate::mouselook::camera_locked_for_minigame();
    crate::mouselook::set_stick_routed(photo_look || native_eligible && (positional_stick || fallback_look));
    let native = native_eligible && !positional_stick && !fallback_look;
    let elapsed = m.last.map_or(Duration::from_millis(8), |last| now.duration_since(last));
    if native {
        m.velocity = [0.0; 2];
        m.stick = [0.0; 2];
        m.pos_stick = [0.0; 2];
        m.pos_mode = 0;
        m.centered = false;
        m.last = Some(now);
    } else if positional_stick {
        if m.pos_mode != pos_mode {
            m.pos_stick = [0.0; 2];
            m.stick = [0.0; 2];
            m.pos_mode = pos_mode;
            if crate::mouselook::installed() {
                let _ = crate::mouselook::take_stick_delta();
            }
        }
        let delta = if crate::mouselook::installed() {
            crate::mouselook::take_stick_delta()
        } else if elapsed >= Duration::from_millis(8) {
            let displacement = recenter(hwnd, m.centered);
            let d = if m.centered { displacement.unwrap_or_default() } else { [0, 0] };
            m.centered = displacement.is_some();
            m.last = Some(now);
            d
        } else {
            [0, 0]
        };
        m.update_positional_stick(delta, b.sensitivity);
    } else if fallback_look {
        m.pos_stick = [0.0; 2];
        m.pos_mode = 0;
        let mut delta = crate::mouselook::take_stick_delta();
        if b.aim.invert_y { delta[1] = delta[1].saturating_neg(); }
        m.update_look(delta, now, elapsed, b.sensitivity);
        m.last = Some(now);
    } else if unlocked || (crate::mouselook::installed() && !crate::mouselook::captured()) {
        // A menu or F6 unlock: the cursor is the title's and the player's, not the look's.
        *m = Mouse {
            window: hwnd as usize,
            routing: std::mem::take(&mut m.routing),
            gas: std::mem::take(&mut m.gas),
            dialogue: std::mem::take(&mut m.dialogue),
            last_dialogue_focus: m.last_dialogue_focus,
            ..Default::default()
        };
    } else if elapsed >= Duration::from_millis(8) {
        m.pos_stick = [0.0; 2];
        m.pos_mode = 0;
        let displacement = recenter(hwnd, m.centered);
        let delta = if m.centered { displacement.unwrap_or_default() } else { [0, 0] };
        m.centered = displacement.is_some();
        m.update_look(delta, now, elapsed, b.sensitivity);
        m.last = Some(now);
    }

    // A stalled camera or an unknown stick mapping cannot establish that
    // driving ended. Only a known minigame or an explicit override takes WASD.
    let any_cinematic = crate::vehicle::is_cinematic_camera_active();
    let minigame_override = rs_mouse_held || context == StickContext::Minigame;
    let seat = control_seat(
        actual_seat, crate::vehicle::keyboard_driving(), force_on_foot_mode() || rs_mouse_held, context,
    );
    let driving = is_driving_seat(seat);
    let cinematic = driving && any_cinematic;
    let pad_fallback = camera_locked && minigame_pad_fallback_enabled();
    if PAD_FALLBACK.swap(pad_fallback, Relaxed) != pad_fallback {
        tracing::info!(pad_fallback, ?context, "mouse and keyboard: minigame pad fallback changed");
    }
    let menu_accept = menu_accept_live();
    let menu_blocks_foot = menu_accept && menu_accept_gates_foot_keys();
    if let Some(profile) = kbm::active() {
        use kbm::Ctx;
        let ctx = match ui {
            UiMode::Menu => Ctx::Menu,
            UiMode::Map => Ctx::Map,
            _ if photo => Ctx::Photo,
            _ if !in_world => Ctx::Menu,
            _ if radial_wheel && context == StickContext::Radio => Ctx::Radio,
            _ if radial_wheel => Ctx::Wheel,
            _ if menu_blocks_foot => Ctx::Phone,
            _ if context == StickContext::Minigame => Ctx::Activity,
            _ => match seat {
                Seat::Driver => Ctx::Drive,
                Seat::BoatDriver => Ctx::Boat,
                Seat::Passenger => Ctx::Passenger,
                Seat::AircraftPilot if model_type == Some(crate::vehicle::VEH_TYPE_PLANE) => Ctx::Plane,
                Seat::AircraftPilot | Seat::DronePilot => Ctx::Heli,
                Seat::None => {
                    let aim = kbm::find("foot.aim").is_some_and(|i| profile.keys[i].iter().any(|&vk| vk != 0 && held(vk)));
                    if aim && !crate::native_actions::reload_active() { Ctx::Talk } else { Ctx::Foot }
                }
            },
        };
        kbm::note_context(ctx);
        let layout_seat = match ctx {
            Ctx::Foot | Ctx::Talk => Some(Seat::None),
            Ctx::Drive | Ctx::Boat => Some(seat),
            _ => None,
        };
        let layout = layout_seat.filter(|_| b.auto_pad_layout)
            .map_or_else(PadLayout::default, crate::native_actions::pad_layout);
        let frame = native_router().resolve(&profile, ctx, &held);
        let env = kbm::Env {
            routed: layout != PadLayout::default(),
            jump_bound: b.native_actions.enabled && crate::native_actions::jump_bound(),
            sprint_bound: b.native_actions.enabled && crate::native_actions::sprint_bound(),
            crouch_bound: b.native_actions.enabled && crate::native_actions::crouch_bound(),
            context_x: crate::native_actions::context_x_active(),
            choke: ctx == Ctx::Foot && choke_f_enabled() && choke_grab_held(),
            native_yaw: b.native_actions.enabled && crate::native_actions::aircraft_yaw_bound(),
        };
        let mut base = ui_pad;
        if ctx == Ctx::Radio {
            base.left_y = 0.0;
        }
        let mouse_stick = if ui == UiMode::None { m.stick } else { [0.0; 2] };
        let (pad, send) = kbm::compose(&frame, ctx, env, |bits| route_bits(layout, bits), mouse_stick, base);
        NATIVE_SENDS.store(send, Relaxed);
        DIALOGUE_FOCUS.store(false, Relaxed);
        DIALOGUE_PROMPTS_ACTIVE.store(ctx == Ctx::Talk, Relaxed);
        UI_SPACE_CONSUMED.store(false, Relaxed);
        set_console_level(ConsoleLevel::Off);
        match ctx {
            Ctx::Foot | Ctx::Talk => foot_caps(layout).show(),
            Ctx::Drive | Ctx::Boat => driving_caps(b, seat, layout).show(),
            _ => larp_game::prompts::KeyCapLayout::default().show(),
        }
        larp_game::prompts::show_seated_stick(matches!(ctx, Ctx::Drive | Ctx::Boat | Ctx::Heli));
        native_caps(&profile, ctx, layout).show();
        // Camera prompts name each stick click on its own line, which the pair
        // guess took for Focus and left one of them blank.
        larp_game::prompts::allow_focus_pair(false);
        follow_native_keys(&profile, ctx);
        return Some(Sample { pad, retain_taps: false, ..Default::default() });
    }
    let console_ok = seat == Seat::None && ui == UiMode::None && !radial_wheel && !pad_fallback
        && !menu_blocks_foot && !interaction_focus(b, seat, &held);
    if b.sprint_mode == SprintMode::Console {
        console_update(b, &held, console_ok, now);
    } else {
        set_console_level(ConsoleLevel::Off);
    }
    let native_sprint = seat == Seat::None
        && (b.sprint_mode == SprintMode::HoldA
            || (b.sprint_mode == SprintMode::Console && console_level() == ConsoleLevel::Sprint))
        && !pad_fallback
        && b.native_actions.enabled && crate::native_actions::sprint_bound();
    let sprint_allowed = ui == UiMode::None && !driving && !seat.is_aircraft()
        && !radial_wheel && !native_sprint && !menu_blocks_foot && !interaction_focus(b, seat, &held);
    let (sprint_buttons, sprint_tap_release) = lock_sprint().sample(b, held, sprint_allowed, now);

    let quick_nav_camera_bound = quick_nav_camera_enabled(b);
    let show_hud = quick_nav_camera_on() && b.show_hud != 0 && held(b.show_hud);
    let quick_nav = in_world && !radial_wheel && (show_hud || b.buttons.iter().any(|&(vk, bit)| {
        let key = if seat.is_aircraft() { b.flight_for(seat, true).remaining(vk) } else { vk };
        bit == DOWN && key != 0 && held(key)
    }));
    let quick_nav_camera = quick_nav && quick_nav_camera_bound;
    let gameplay = in_world && !radial_wheel && !quick_nav
        && (actual_seat == Seat::None || rs_mouse_held) && crate::vehicle::in_world();
    let foot_gameplay = gameplay && actual_seat == Seat::None;
    let triggers = if foot_gameplay { crate::native_actions::trigger_context() } else { TriggerContext::Idle };
    let mode = TriggerMode::select(
        gameplay && !unlocked && context != StickContext::Radio && !larp_gpu::pipeline::holding_input(),
        actual_seat,
        triggers,
        rs_mouse_held,
    );
    m.triggers.step(now, mode, [aiming, b.axes[1].iter().copied().any(&held)], mode.trim(b, held));
    // Both workouts and drills expect literal LT/RT even on a remapped layout.
    let on_foot = foot_gameplay && !any_cinematic && !minigame_override && !mode.paired();
    let fixed_wing = seat == Seat::AircraftPilot && model_type == Some(crate::vehicle::VEH_TYPE_PLANE)
        && dedicated_plane_controls();
    let mut gameplay_controls = GameplayControls { photo, fixed_wing, ..Default::default() };
    gameplay_controls.aircraft_native_yaw = b.native_actions.enabled
        && seat == Seat::AircraftPilot && crate::native_actions::aircraft_yaw_bound();
    // Menus, quick navigation, F5 and physical pads retain their own icons.
    let route_driving = routes_driving(seat, in_world, radial_wheel, quick_nav, any_cinematic);
    let selected = if (on_foot && b.auto_pad_layout) || route_driving {
        let detected = crate::native_actions::pad_layout(seat);
        let next = if on_foot { on_foot_layout(b, detected) } else { detected };
        m.routing.select(b, seat, next, keys, held)
    } else {
        m.routing = HeldLayout::default();
        PadLayout::default()
    };
    let caps = if on_foot {
        gameplay_controls.layout = selected;
        gameplay_controls.shoulder_bound = crate::native_actions::shoulder_bound();
        gameplay_controls.sprint_tap_release = sprint_tap_release && !unlocked && !positional_stick;
        gameplay_controls.console_jog = b.sprint_mode == SprintMode::Console && console_level() == ConsoleLevel::Jog;
        foot_caps(selected)
    } else if route_driving {
        gameplay_controls.layout = selected;
        driving_caps(b, seat, gameplay_controls.layout)
    } else if in_world && seat.is_aircraft() && !quick_nav && !radial_wheel {
        b.flight_for(seat, false).caps
    } else {
        larp_game::prompts::KeyCapLayout::default()
    };
    caps.show();
    // Omega: seated and not in a cinematic camera, Shift and Ctrl are the stick's up and down
    // (W and S are the pedals): in cars, bikes, boats and work vehicles (a bulldozer's arm),
    // and flying when the pitch keys are Shift and Ctrl (the default).
    let flight_pitch_lean = in_world && seat.is_aircraft() && !quick_nav && !radial_wheel
        && !fixed_wing && !b.flight.throttle() && b.flight.pitch[0].first() == Some(&0x10)
        && b.flight.pitch[1].first() == Some(&0x11);
    larp_game::prompts::show_seated_stick((route_driving && !cinematic) || flight_pitch_lean);
    if gameplay && !mode.paired() {
        gameplay_controls.blocked_triggers = m.triggers.held_over;
    }
    let dialogue_context = !unlocked && ui == UiMode::None && !radial_wheel && !quick_nav_camera
        && seat == Seat::None && actual_seat == Seat::None;
    // Omega: aiming a gun is not talking to someone. With reload live, R
    // reloads, F and E keep their own jobs.
    let gun_aim = aim_r_reload_enabled() && crate::native_actions::reload_active();
    let dialogue = dialogue_context && !gun_aim && interaction_focus(b, seat, held);
    DIALOGUE_FOCUS.store(dialogue, Relaxed);
    if !dialogue_context {
        m.last_dialogue_focus = None;
    } else if dialogue {
        m.last_dialogue_focus = Some(now);
    }
    DIALOGUE_PROMPTS_ACTIVE.store(
        m.last_dialogue_focus.is_some_and(|seen| now.duration_since(seen) < Duration::from_millis(300)),
        Relaxed,
    );
    let dialogue_buttons = m.dialogue.buttons(dialogue, now, held);
    let context_x = !dialogue && !unlocked && ui == UiMode::None && !radial_wheel && !quick_nav
        && actual_seat == Seat::None && crate::native_actions::context_x_active();

    let equipment_wheel = radial_wheel && context != StickContext::Radio;
    // Omega: left click held unarmed on foot (the grab): F presses the jump button, the
    // choke, instead of Y. Without the grab F stays Y (pick up, car in/out).
    let choke = !dialogue && !unlocked && ui == UiMode::None && !radial_wheel && !quick_nav
        && actual_seat == Seat::None && choke_f_enabled() && choke_grab_held();
    if omega_prompt_routes() {
        follow_live_keys(b);
        route_caps(RouteState {
            equipment_wheel: in_world && equipment_wheel,
            wheel_keys: wheel_keys_enabled(),
            dialogue: DIALOGUE_PROMPTS_ACTIVE.load(Relaxed),
            on_foot: on_foot && selected == PadLayout::default(),
            routed_foot: on_foot && selected != PadLayout::default(),
            layout: if on_foot { selected } else { PadLayout::default() },
            sprint_key: b.sprint.iter().any(|&vk| vk != 0 && larp_game::prompts::key_has_label(vk)),
            menu_accept,
            sprint_on_a: !b.sprint.is_empty() && matches!(b.sprint_mode, SprintMode::TapA | SprintMode::HoldA),
            context_x: crate::native_actions::context_x_offered(),
            choke: choke && on_foot,
            back_menu: back_menu_caps(ui != UiMode::None || photo, menu_accept, on_foot && selected != PadLayout::default()),
            drive_x: route_driving && drive_x_enabled() && !b.buttons.iter().any(|&(vk, _)| vk == b'X'),
            map: ui == UiMode::Map,
            flying_throttle: in_world && seat.is_aircraft() && !quick_nav && !radial_wheel
                && (fixed_wing || b.flight.throttle()),
            quick_nav_camera,
            flying_gear: in_world && seat == Seat::AircraftPilot && ui == UiMode::None && !photo
                && !quick_nav && !radial_wheel && b.flight.gear != 0,
        })
        .show();
        // The stick-click pair (Focus) is a world prompt. On the map the two clicks are
        // separate prompts (Recenter, 2D view) shown together, not a pair.
        larp_game::prompts::allow_focus_pair(ui == UiMode::None && !photo);
    }
    let space = held(0x20);
    let space_used_by_ui = equipment_wheel || menu_blocks_foot;
    let space_consumed = space && (space_used_by_ui || UI_SPACE_CONSUMED.load(Relaxed));
    UI_SPACE_CONSUMED.store(space_consumed, Relaxed);
    // Omega: each press of a Focus key turns focus on or off ([`FOCUS_LATCH`]);
    // a pause or menu lets it go.
    let focus_down = b.focus.iter().copied().any(&held);
    if let Some(on) = step_focus_latch(focus_down, ui == UiMode::None && in_world && !driver_focus_press(seat))
        && b.focus_toggle && focus_toggle_enabled()
    {
        tracing::debug!(on, "mouse and keyboard: focus toggled");
    }

    let walk_held = b.walk != 0 && held(b.walk);
    let mut pad = eval_pad_with(
        b,
        |vk| held(vk) && !(vk == 0x20 && space_consumed && !space_used_by_ui)
            && !(context_x && vk == b'X')
            && !(choke && vk == b'F')
            && !(dialogue && matches!(vk, b'R' | b'F' | b'E' | b'X')),
        keys,
        seat,
        cinematic,
        equipment_wheel,
        if photo { UiMode::Menu } else { ui },
        ui_pad,
        sprint_buttons,
        m.stick,
        gameplay_controls,
        pad_fallback,
        &mut m.gas,
        now,
    );
    walk_stick(&mut pad, b, foot_gameplay, context, rs_mouse_held, walk_held);
    static KEEP_LEAN: OnceLock<bool> = OnceLock::new();
    if *KEEP_LEAN.get_or_init(|| !std::env::var("OMEGA_SCRIPTED_VEHICLE_LEAN").is_ok_and(|v| v.trim() == "0"))
        && let Some(lean) = scripted_vehicle_lean(
            actual_seat,
            context,
            crate::vehicle::keyboard_driving(),
            in_world && !photo && !radial_wheel && !menu_accept && !force_on_foot_mode(),
            |vk| held(vk) && ![b.horn, b.handbrake].contains(&vk),
        )
    {
        (pad.left_x, pad.left_y) = normalize_unit_circle(pad.left_x, lean);
    }
    pad.buttons |= dialogue_buttons;
    if choke && held(b'F') {
        pad.buttons |= choke_buttons(gameplay_controls.layout);
    }
    if radial_wheel && context == StickContext::Radio && radio_scroll_triggers() {
        if radio_wheel_rows() {
            // Omega: up and down move through the radio's rows (Vehicle, Radio, On Demand)
            // on the right stick's up and down: the mouse wheel and W and S. A and D keep
            // the stations on the triggers.
            let up = held(WHEEL_UP) || b.axes[5].iter().copied().any(&held);
            let down = held(WHEEL_DOWN) || b.axes[4].iter().copied().any(&held);
            pad.right_y = radio_row_stick(up, down);
            pad.left_y = 0.0;
        } else {
            if held(WHEEL_UP) {
                pad.left_trigger = 1.0;
            }
            if held(WHEEL_DOWN) {
                pad.right_trigger = 1.0;
            }
        }
    }
    Some(m.finish_sample(pad, on_foot && !unlocked))
}


/// Send mapped world input through the legacy pad bindings once. Native UI
/// keeps the title keyboard for text entry and menu hotkeys.
pub(super) fn filter_gameplay_keys(keys: &mut Vec<KeyState>) {
    if crate::mouselook::ui_mode() != UiMode::None {
        return;
    }
    drop_first_person_key(keys, !six_m_shortcuts() && first_person_f5_kept() && crate::firstperson::available());
    if let Some(profile) = kbm::active() {
        let bound = profile.bound_vks();
        keys.retain(|key| !bound.iter().any(|&vk| key_held(std::slice::from_ref(key), vk)));
    } else if let Some(b) = load_bindings() {
        filter_bound_keys(keys, &b);
        if dialogue_focused() {
            keys.retain(|key| !matches!(key.virtual_key, b'R' | b'F' | b'E' | b'X'));
        }
    }
}

/// F5 is Omega's first-person key; the title's keyboard does not see it.
fn drop_first_person_key(keys: &mut Vec<KeyState>, drop: bool) {
    if drop {
        keys.retain(|key| key.virtual_key != 0x74);
    }
}

fn filter_bound_keys(keys: &mut Vec<KeyState>, b: &Bindings) {
    keys.retain(|key| {
        let held = |vk| key_held(std::slice::from_ref(key), vk);
        !((b.show_hud != 0 && held(b.show_hud))
            || b.buttons.iter().any(|&(vk, _)| held(vk))
            || b.axes.iter().flatten().chain(&b.sprint).chain(&b.focus).copied().any(held)
            || (matches!(crate::vehicle::seat(), Seat::Driver | Seat::BoatDriver)
                && b.horn != 0 && held(b.horn)))
    });
}

/// Slow walk: while `Walk` is held in on-foot gameplay, push the left stick
/// only part way (`WalkScale`). Vehicles, aircraft, menus, minigames, the
/// radio and the mouse right-stick hold keep the full stick.
fn walk_stick(
    pad: &mut PadState, b: &Bindings, foot_gameplay: bool, context: StickContext, rs_mouse_held: bool,
    walk_held: bool,
) {
    if walk_held
        && foot_gameplay
        && !rs_mouse_held
        && !matches!(context, StickContext::Minigame | StickContext::Radio)
    {
        pad.left_x *= b.walk_scale;
        pad.left_y *= b.walk_scale;
    }
}

/// Shows the system arrow over the client area.
fn show_arrow() {
    // SAFETY: on the window's thread, using the shared system arrow.
    unsafe { wm::SetCursor(wm::LoadCursorW(std::ptr::null_mut(), wm::IDC_ARROW)) };
}

/// The poll reports Shift, Ctrl and Alt by side only (`0xA0`..=`0xA5`).
/// Each generic modifier (`0x10`..=`0x12`) matches either physical key.
fn key_sides(vk: u8) -> [u8; 2] {
    match vk {
        0x10 => [0xA0, 0xA1],
        0x11 => [0xA2, 0xA3],
        0x12 => [0xA4, 0xA5],
        _ => [vk, vk],
    }
}

fn key_held(keys: &[KeyState], vk: u8) -> bool {
    let sides = key_sides(vk);
    keys.iter().any(|k| k.virtual_key == vk || sides.contains(&k.virtual_key))
}

/// A sprint click starts this long after the player starts moving (the
/// stick already pushed when the game sees it in), and holds this long.
const SPRINT_DELAY: Duration = Duration::from_millis(60);
const SPRINT_CLICK: Duration = Duration::from_millis(120);
/// `tap`: A pressed this long, then let go this long, over and over.
const SPRINT_TAP_ON: Duration = Duration::from_millis(70);
const SPRINT_TAP_OFF: Duration = Duration::from_millis(90);

/// How the optional dedicated `Sprint` key behaves while moving (`SprintMode` in bindings.ini).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SprintMode {
    /// A tapped over and over while moving (GTA Standard layout full sprint).
    #[default]
    TapA,
    /// A held while moving (GTA Standard layout jog / Hold-to-Sprint).
    HoldA,
    /// Left stick clicked once as the player starts moving (Standard FPS preset; crouches on default layout).
    Click,
    /// Left stick held in while moving (Standard FPS preset).
    HoldLs,
    /// Omega, console style: the sprint key once jogs (lighter stick), twice sprints (the title's sprint),
    /// a third press stops; moving on keeps the step until the player stands still.
    Console,
}

impl SprintMode {
    /// What F1 offers. The older values still parse (and keep working in an old file) but are not offered.
    pub(crate) const ALL: [Self; 1] = [Self::Console];

    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Click => "click",
            Self::HoldLs => "hold",
            Self::TapA => "tap",
            Self::HoldA => "holda",
            Self::Console => "console",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        Some(match s.trim().to_ascii_lowercase().as_str() {
            "click" => Self::Click,
            "hold" | "holdls" => Self::HoldLs,
            "tap" | "tapa" => Self::TapA,
            "holda" => Self::HoldA,
            "console" => Self::Console,
            _ => return None,
        })
    }
}

/// Sprint as the pad does it, while the player moves with a sprint key held
/// (never standing still, where the stick's click is another action).
#[derive(Default)]
struct Sprint {
    /// Since when sprint has been wanted.
    since: Option<Instant>,
}

impl Sprint {
    /// A zero mask can mean either no sprint or the release between two taps.
    fn sample(&mut self, b: &Bindings, held: impl Fn(u8) -> bool, enabled: bool, now: Instant) -> (u32, bool) {
        let moving = b.axes[2..6].iter().any(|vks| vks.iter().copied().any(&held));
        let (wanted, mode) = if b.sprint_mode == SprintMode::Console {
            match console_level() {
                // Jog is a lighter stick ([`jog_scale`]); sprint is the title's own sprint
                // (native), or the left stick click when that is not bound.
                ConsoleLevel::Sprint => (enabled && moving, SprintMode::Console),
                _ => (false, SprintMode::Console),
            }
        } else {
            (enabled && b.sprint.iter().copied().any(&held) && moving, b.sprint_mode)
        };
        let buttons = self.step(wanted, now, mode);
        (buttons, wanted && mode == SprintMode::TapA && buttons == 0)
    }

    /// The pad buttons sprint presses now.
    fn step(&mut self, wanted: bool, now: Instant, mode: SprintMode) -> u32 {
        if !wanted {
            self.since = None;
            return 0;
        }
        let since = *self.since.get_or_insert(now);
        let t = now.duration_since(since);
        match mode {
            SprintMode::Click => {
                if t >= SPRINT_DELAY && t < SPRINT_DELAY + SPRINT_CLICK {
                    LEFT_STICK
                } else {
                    0
                }
            }
            SprintMode::HoldLs => LEFT_STICK,
            SprintMode::HoldA => A,
            SprintMode::Console => LEFT_STICK,
            SprintMode::TapA => {
                let period = (SPRINT_TAP_ON + SPRINT_TAP_OFF).as_micros();
                if t.as_micros() % period < SPRINT_TAP_ON.as_micros() { A } else { 0 }
            }
        }
    }
}

/// Omega: where console-style sprint is now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ConsoleLevel {
    #[default]
    Off,
    /// A lighter run: the stick scaled down ([`jog_scale`]).
    Jog,
    /// Sprint: the title's own sprint (the left stick click on the pad).
    Sprint,
}

static CONSOLE_LEVEL: AtomicU8 = AtomicU8::new(0);
/// Movement may lapse this long (a direction change) before the step is lost.
const CONSOLE_MOVE_GRACE: Duration = Duration::from_millis(250);

fn console_level() -> ConsoleLevel {
    match CONSOLE_LEVEL.load(Relaxed) { 1 => ConsoleLevel::Jog, 2 => ConsoleLevel::Sprint, _ => ConsoleLevel::Off }
}

/// Stick deflection of the jog step. `OMEGA_JOG_STICK` (0.2 to 0.95) changes it.
fn jog_scale() -> f32 {
    static SCALE: OnceLock<f32> = OnceLock::new();
    *SCALE.get_or_init(|| {
        std::env::var("OMEGA_JOG_STICK").ok().and_then(|v| v.trim().parse::<f32>().ok())
            .map_or(0.6, |v| v.clamp(0.2, 0.95))
    })
}

fn set_console_level(level: ConsoleLevel) {
    CONSOLE_LEVEL.store(level as u8, Relaxed);
}

/// The press count behind [`ConsoleLevel`]: each new press of the sprint key while moving
/// goes Off -> Jog -> Sprint -> Off. Standing still for a moment, or a menu, a vehicle
/// or a wheel, starts over.
#[derive(Default)]
struct ConsoleSprint {
    level: ConsoleLevel,
    key_was_down: bool,
    last_moving: Option<Instant>,
    /// The key went down while standing still: counts as a press once moving starts.
    pending: bool,
    held_since: Option<Instant>,
    held_promoted: bool,
}

/// Holding the key this long after the press goes on from jog to sprint.
const CONSOLE_HOLD_SPRINT: Duration = Duration::from_millis(350);

impl ConsoleSprint {
    fn step(&mut self, key: bool, moving: bool, ok: bool, now: Instant) -> ConsoleLevel {
        let edge = key && !self.key_was_down;
        self.key_was_down = key;
        if edge {
            self.held_since = Some(now);
            self.held_promoted = false;
            self.pending = !moving;
        } else if !key {
            self.held_since = None;
            self.pending = false;
        }
        if moving {
            self.last_moving = Some(now);
        }
        let lapsed = self.last_moving.map_or(true, |t| now.duration_since(t) > CONSOLE_MOVE_GRACE);
        if !ok || lapsed {
            self.level = ConsoleLevel::Off;
        } else if moving && (edge || self.pending) {
            // A key held down before moving counts as one press when moving starts.
            self.pending = false;
            self.level = match self.level {
                ConsoleLevel::Off => ConsoleLevel::Jog,
                ConsoleLevel::Jog => ConsoleLevel::Sprint,
                ConsoleLevel::Sprint => ConsoleLevel::Off,
            };
        } else if moving && key && !self.held_promoted && self.level == ConsoleLevel::Jog
            && self.held_since.is_some_and(|t| now.duration_since(t) >= CONSOLE_HOLD_SPRINT)
        {
            // Keeping it held while jogging goes on to sprint.
            self.held_promoted = true;
            self.level = ConsoleLevel::Sprint;
        }
        self.level
    }
}

fn console_update(b: &Bindings, held: &impl Fn(u8) -> bool, ok: bool, now: Instant) {
    static STATE: OnceLock<Mutex<ConsoleSprint>> = OnceLock::new();
    let key = b.sprint.iter().copied().any(held);
    let moving = b.axes[2..6].iter().any(|vks| vks.iter().copied().any(held));
    let mut state = STATE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    let before = state.level;
    let level = state.step(key, moving, ok, now);
    if level != before {
        tracing::info!(?level, "mouse and keyboard: console sprint step");
    }
    set_console_level(level);
}

fn lock_sprint() -> MutexGuard<'static, Sprint> {
    static SPRINT: OnceLock<Mutex<Sprint>> = OnceLock::new();
    SPRINT.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// The mouse was the menus' at the last poll.
static UI_WAS_ON: AtomicBool = AtomicBool::new(false);
/// Mouse buttons held since a menu let the mouse go: ignored until let go.
static SWALLOWED: AtomicU32 = AtomicU32::new(0);
/// Mask the activating button before focus changes. The poll thread can
/// see it via GetAsyncKeyState before the window receives its button-down.
static ACTIVATING: AtomicU32 = AtomicU32::new(0);
/// The buttons whose press brought the window to the front, a bit per
/// virtual key: ignored until their button-up message.
static FOCUS_CLICK: AtomicU32 = AtomicU32::new(0);

/// The mouse buttons the bindings ignore now, a bit per virtual key.
fn ignored_buttons() -> u32 {
    SWALLOWED.load(Relaxed) | ACTIVATING.load(Acquire) | FOCUS_CLICK.load(Relaxed)
}

/// Whether this message belongs to a click that only brought the window to
/// the front: neither the title's menus (where a click is A) nor the
/// bindings see it, so tabbing back in with the mouse presses nothing. The
/// window still gets the message. Only a click in the client area counts
/// (`WM_MOUSEACTIVATE`'s hit test): one on the frame of a framed window
/// goes to the frame, and the next click inside is a click.
fn focus_click(message: u32, wparam: usize, lparam: isize) -> bool {
    match message {
        wm::WM_MOUSEACTIVATE => {
            let down = ((lparam >> 16) & 0xffff) as u32;
            let mask = if (lparam & 0xffff) as u32 != wm::HTCLIENT {
                0
            } else if down == wm::WM_XBUTTONDOWN {
                // Only the subsequent button message tells us which X button.
                (1 << 5) | (1 << 6)
            } else if let Some((vk, true)) = button_message(down, 0) {
                1 << vk
            } else {
                0
            };
            ACTIVATING.store(mask, Release);
            false
        }
        wm::WM_KILLFOCUS => {
            ACTIVATING.store(0, Relaxed);
            FOCUS_CLICK.store(0, Relaxed);
            false
        }
        _ => match button_message(message, wparam) {
            Some((vk, true)) => {
                let activating = ACTIVATING.load(Relaxed) & (1 << vk) != 0;
                if activating {
                    FOCUS_CLICK.fetch_or(1 << vk, Relaxed);
                }
                ACTIVATING.store(0, Release);
                activating
            }
            Some((vk, false)) => {
                ACTIVATING.fetch_and(!(1 << vk), Relaxed);
                FOCUS_CLICK.fetch_and(!(1 << vk), Relaxed) & (1 << vk) != 0
            }
            _ => false,
        },
    }
}

static PAD_CURSOR_HIDDEN: AtomicBool = AtomicBool::new(false);

fn pad_cursor_hidden(was_hidden: bool, pad: bool, keyboard: bool, free: bool) -> bool {
    !free && !keyboard && (pad || was_hidden)
}

/// Refresh a stationary cursor on its owning window thread when the device changes.
pub(super) fn update_pad_cursor(pad: bool, keyboard: bool) {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    if !*ENABLED.get_or_init(|| std::env::var("LARP_HIDE_PAD_CURSOR").is_ok_and(|s| flag(&s) == Some(true))) {
        return;
    }
    // A held stick must not take the pointer back immediately after mouse movement.
    static PAD_HELD: AtomicBool = AtomicBool::new(false);
    let pressed = !PAD_HELD.swap(pad, Relaxed) && pad;
    let was = PAD_CURSOR_HIDDEN.load(Relaxed);
    let hide = pad_cursor_hidden(was, pressed, keyboard, user_unlocked());
    if hide == was {
        return;
    }
    PAD_CURSOR_HIDDEN.store(hide, Relaxed);
    refresh_cursor();
}

pub(super) fn refresh_cursor() {
    // SAFETY: only post a cursor refresh to our own foreground client area.
    unsafe {
        let hwnd = wm::GetForegroundWindow();
        let mut pid = 0;
        wm::GetWindowThreadProcessId(hwnd, &mut pid);
        let mut point = POINT::default();
        let mut rect = RECT::default();
        if pid != std::process::id()
            || wm::GetCursorPos(&mut point) == 0
            || wm::WindowFromPoint(point) != hwnd
            || windows_sys::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut point) == 0
            || wm::GetClientRect(hwnd, &mut rect) == 0
            || point.x < 0
            || point.y < 0
            || point.x >= rect.right
            || point.y >= rect.bottom
        {
            PAD_CURSOR_HIDDEN.store(false, Relaxed);
            return;
        }
        if wm::PostMessageW(hwnd, wm::WM_SETCURSOR, hwnd as usize, wm::HTCLIENT as isize) == 0 {
            PAD_CURSOR_HIDDEN.store(false, Relaxed);
        }
    }
}

fn client_pointer(hwnd: HWND, mut point: POINT, from_screen: bool) -> Option<(f32, f32)> {
    let mut rect = RECT::default();
    // SAFETY: the window is from the foreground query or its own window procedure.
    unsafe {
        if hwnd.is_null() || wm::GetClientRect(hwnd, &mut rect) == 0 || rect.right <= 0 || rect.bottom <= 0 {
            return None;
        }
        if from_screen && windows_sys::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut point) == 0 {
            return None;
        }
    }
    Some((point.x as f32 / rect.right as f32, point.y as f32 / rect.bottom as f32))
}

pub(crate) fn release_for_overlay_pointer() {
    // SAFETY: release only this runner's capture and refresh its client cursor.
    unsafe {
        let hwnd = wm::GetForegroundWindow();
        crate::mouselook::set_captured(hwnd, false);
        if !hwnd.is_null() {
            let mut pid = 0;
            wm::GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == std::process::id() {
                wm::PostMessageW(hwnd, wm::WM_SETCURSOR, hwnd as usize, wm::HTCLIENT as isize);
            }
        }
    }
}

pub(crate) fn overlay_pointer_anchor() -> Option<(f32, f32, bool)> {
    let mut point = POINT::default();
    let mut pid = 0;
    // SAFETY: only query the foreground window and global button state.
    unsafe {
        let hwnd = wm::GetForegroundWindow();
        wm::GetWindowThreadProcessId(hwnd, &mut pid);
        if pid != std::process::id() || wm::GetCursorPos(&mut point) == 0 {
            return None;
        }
        let (x, y) = client_pointer(hwnd, point, true)?;
        Some((x, y, GetAsyncKeyState(1) < 0))
    }
}

/// Windows can deliver button messages to a title or mod-owned subclass.
/// The input poll observes the same edges while F1 is open and deduplicates them.
pub(crate) fn poll_overlay_pointer() {
    if REBIND_CAPTURING.load(Acquire) { return; }
    use larp_gpu::overlay::omega_menu;
    if let Some((x, y, down)) = overlay_pointer_anchor() {
        omega_menu::pointer(x, y, Some(down));
    } else {
        omega_menu::cancel_pointer();
    }
}

/// The windows' message handler (`larp_gpu::on_window_input`): mouse
/// buttons and the wheel noted, the buttons forgotten with the focus, and
/// the cursor hidden over the client area while the look holds it. Every
/// message but a hidden cursor's goes on to the window as before.
pub(crate) fn window_message(hwnd: *mut std::ffi::c_void, message: u32, wparam: usize, lparam: isize) -> Option<isize> {
    if matches!(message, wm::WM_KILLFOCUS | wm::WM_CANCELMODE) {
        REBIND_MOUSE_VK.store(0, Relaxed);
    }
    if message == wm::WM_KILLFOCUS {
        PAD_CURSOR_HIDDEN.store(false, Relaxed);
        super::menumouse::cancel();
        LATCHED.lose_focus();
        crate::mouselook::clear_motion();
        clear_wheel_inputs();
    }
    // Our panels take the click that brings the window to the front too.
    let focusing = focus_click(message, wparam, lparam);
    // Only a new down message after listening starts can supply a binding.
    if REBIND_CAPTURING.load(Acquire) && rebind_button(message, wparam, &SWALLOWED, &REBIND_MOUSE_VK) {
        return Some(isize::from(matches!(message, wm::WM_XBUTTONDOWN | wm::WM_XBUTTONDBLCLK)));
    }
    if message == wm::WM_SETCURSOR && PAD_CURSOR_HIDDEN.load(Relaxed) {
        // Mouse-generated WM_SETCURSOR has a mouse message in the high word.
        if lparam == wm::HTCLIENT as isize
            && !menu_open()
            && !user_unlocked()
            // SAFETY: plain Win32 query on the window thread.
            && unsafe { wm::GetForegroundWindow() } == hwnd
        {
            // SAFETY: on the window thread, only over our client area.
            unsafe { wm::SetCursor(std::ptr::null_mut()) };
            return Some(1);
        }
        PAD_CURSOR_HIDDEN.store(false, Relaxed);
    }
    if larp_gpu::overlay::omega_menu::interactive() && !REBIND_CAPTURING.load(Acquire) {
        use larp_gpu::overlay::omega_menu;
        match message {
            wm::WM_KILLFOCUS => omega_menu::cancel_pointer(),
            // Alt and F10 would open the window's menu, which stops the game
            // while it is up. Alt+Enter, Alt+Tab and Alt+F4 go on as usual.
            wm::WM_SYSKEYDOWN | wm::WM_SYSKEYUP if super::is_alt(wparam as u8) || wparam == 0x79 => return Some(0),
            wm::WM_SYSCOMMAND if wparam & 0xfff0 == wm::SC_KEYMENU as usize => return Some(0),
            wm::WM_MENUCHAR => return Some((wm::MNC_CLOSE as isize) << 16),
            wm::WM_SETCURSOR if (lparam & 0xFFFF) as u32 == wm::HTCLIENT => {
                // SAFETY: show the system arrow on the window's owning thread.
                unsafe { wm::SetCursor(wm::LoadCursorW(std::ptr::null_mut(), wm::IDC_ARROW)) };
                return Some(1);
            }
            wm::WM_MOUSEWHEEL => {
                omega_menu::scroll(i32::from((wparam >> 16) as i16));
                return Some(0);
            }
            wm::WM_LBUTTONDOWN | wm::WM_LBUTTONUP => {
                let point = POINT { x: lparam as i16 as i32, y: (lparam >> 16) as i16 as i32 };
                if let Some((x, y)) = client_pointer(hwnd, point, false) {
                    omega_menu::pointer(x, y, Some(message == wm::WM_LBUTTONDOWN));
                }
                return Some(0);
            }
            wm::WM_MOUSEMOVE => {
                let point = POINT { x: lparam as i16 as i32, y: (lparam >> 16) as i16 as i32 };
                if let Some((x, y)) = client_pointer(hwnd, point, false) {
                    omega_menu::pointer(x, y, None);
                }
                // SAFETY: the cursor belongs to this window's message queue.
                unsafe { wm::SetCursor(wm::LoadCursorW(std::ptr::null_mut(), wm::IDC_ARROW)) };
                return Some(0);
            }
            wm::WM_RBUTTONDOWN | wm::WM_RBUTTONUP | wm::WM_MBUTTONDOWN | wm::WM_MBUTTONUP
                | wm::WM_XBUTTONDOWN | wm::WM_XBUTTONUP => return Some(0),
            _ => {}
        }
    }
    if larp_gpu::overlay::start::showing() {
        use larp_gpu::overlay::start;
        if message == wm::WM_KILLFOCUS {
            start::cancel_pointer();
        }
        if matches!(message, wm::WM_MOUSEMOVE | wm::WM_LBUTTONDOWN | wm::WM_LBUTTONUP) {
            let mut rect = RECT::default();
            // SAFETY: the window procedure supplies this live client window.
            if unsafe { wm::GetClientRect(hwnd, &mut rect) } != 0 && rect.right > 0 && rect.bottom > 0 {
                let x = lparam as i16 as f32 / rect.right as f32;
                let y = (lparam >> 16) as i16 as f32 / rect.bottom as f32;
                let button = (message != wm::WM_MOUSEMOVE).then_some(message == wm::WM_LBUTTONDOWN);
                if start::pointer(x, y, button) {
                    return Some(0);
                }
            }
        }
    }
    if focusing {
        return menu_open().then_some(0);
    }
    if let Some((vk, false)) = button_message(message, wparam)
        && SWALLOWED.fetch_and(!(1 << vk), Relaxed) & (1 << vk) != 0
    {
        return Some(isize::from(vk >= 5));
    }
    if !enabled() {
        return None;
    }
    crate::mouselook::window_message(hwnd, message, lparam);
    if !MENU_OPEN.load(Relaxed)
        && matches!(
            message,
            wm::WM_LBUTTONDOWN
                | wm::WM_RBUTTONDOWN
                | wm::WM_MBUTTONDOWN
                | wm::WM_XBUTTONDOWN
                | wm::WM_MOUSEWHEEL
        )
    {
        super::note_input(super::LastInput::KeyboardMouse);
    }
    // The title's menus and map: the cursor shows and is theirs.
    let ui = crate::mouselook::ui_mode();
    if ui != UiMode::None {
        match message {
            wm::WM_SETCURSOR if (lparam & 0xFFFF) as u32 == wm::HTCLIENT => {
                show_arrow();
                return Some(1);
            }
            _ => {
                super::menumouse::window_message(ui, hwnd, message, wparam, lparam);
            }
        }
        return None;
    }
    match message {
        wm::WM_KEYDOWN | wm::WM_SYSKEYDOWN => {
            let is_repeat = (lparam & (1 << 30)) != 0;
            if !is_repeat && !MENU_OPEN.load(Relaxed) && !super::is_perf_key(wparam as u8) {
                // SAFETY: query modifiers without stealing the mod's function keys.
                let mod_chord = unsafe { GetAsyncKeyState(0x11) < 0 && GetAsyncKeyState(0x12) < 0 };
                let six_m = six_m_shortcuts();
                match wparam {
                    0x76 /* VK_F7 */ if six_m && mod_chord && crate::firstperson::available()
                        && crate::mouselook::playtime_in_world() && crate::mouselook::ui_mode() == UiMode::None =>
                    {
                        crate::firstperson::set(!crate::firstperson::on());
                    }
                    0x74 /* VK_F5 */ if !six_m && mod_chord => {
                        let next = !FORCE_ON_FOOT_MODE.fetch_xor(true, std::sync::atomic::Ordering::SeqCst);
                        tracing::info!(active = next, "mouse and keyboard: force on-foot mode toggled (Ctrl+Alt+F5)");
                    }
                    0x74 /* VK_F5 */
                        if !six_m && crate::firstperson::available() && crate::mouselook::playtime_in_world()
                            && crate::mouselook::ui_mode() == UiMode::None =>
                    {
                        crate::firstperson::set(!crate::firstperson::on());
                    }
                    0x75 /* VK_F6 */ if !six_m && mod_chord => {
                        let unlocked = !USER_UNLOCKED.fetch_xor(true, std::sync::atomic::Ordering::SeqCst);
                        if unlocked {
                            crate::mouselook::set_captured(hwnd, false);
                            // Show the arrow immediately without waiting for the next WM_SETCURSOR.
                            show_arrow();
                        }
                        tracing::info!(unlocked, "mouse and keyboard: cursor lock toggled (Ctrl+Alt+F6)");
                    }
                    0x77 /* VK_F8 */ if (mod_chord || cfg!(test)) && crate::vehicle::auto_center_hook_active() => {
                        match edit_vehicle_auto_center(AutoCenterMode::cycled) {
                            Ok(_) => tracing::info!(
                                mode = vehicle_auto_center_mode().as_str(),
                                "vehicle controls: camera auto-center cycled (F8)"
                            ),
                            Err(error) => tracing::warn!(
                                %error,
                                "mouse and keyboard: could not save VehicleAutoCenter"
                            ),
                        }
                    }
                    0xDB | 0xDD if crate::mouselook::captured() => {
                        let factor = if wparam == 0xDB { 1.0 / 1.15 } else { 1.15 };
                        match step_aim_sensitivity(factor) {
                            Ok(_) => tracing::info!(aim_sensitivity = aim_sensitivity(), "mouse and keyboard: AimSensitivity adjusted"),
                            Err(error) => tracing::warn!(%error, "mouse and keyboard: could not save AimSensitivity"),
                        }
                    }
                    _ => {}
                }
            }
        }
        wm::WM_MOUSEWHEEL if !larp_gpu::pipeline::holding_input() => {
            wheel_scroll(hwnd, i32::from((wparam >> 16) as u16 as i16));
        }
        wm::WM_SETCURSOR if (lparam & 0xFFFF) as u32 == wm::HTCLIENT && hides_cursor() => {
            // SAFETY: a plain Win32 call on the window's thread.
            unsafe { wm::SetCursor(std::ptr::null_mut()) };
            return Some(1);
        }
        _ => {
            note_button(message, wparam);
        }
    }
    None
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    // Single-poll fixtures have no prior throttle state.
    #[allow(clippy::too_many_arguments)]
    fn eval_pad(
        b: &Bindings,
        held: impl Fn(u8) -> bool,
        keys: &[KeyState],
        seat: Seat,
        cinematic: bool,
        radial_wheel: bool,
        ui: UiMode,
        ui_pad: PadState,
        sprint_buttons: u32,
        mouse_stick: [f32; 2],
        gameplay_controls: GameplayControls,
    ) -> PadState {
        eval_pad_at(
            b, held, keys, seat, cinematic, radial_wheel, ui, ui_pad, sprint_buttons, mouse_stick,
            gameplay_controls, &mut GasRamp::default(), Instant::now(),
        )
    }

    // GetAsyncKeyState is physical, window messages are logical: with the
    // buttons swapped, only the Mouse1/Mouse2 bits trade places.
    #[test]
    fn swapped_buttons_trade_only_mouse1_and_mouse2() {
        assert_eq!(logical_buttons(1 << 1, true), 1 << 2);
        assert_eq!(logical_buttons(1 << 2, true), 1 << 1);
        assert_eq!(logical_buttons((1 << 1) | (1 << 2), true), (1 << 1) | (1 << 2));
        assert_eq!(logical_buttons((1 << 1) | (1 << 4) | (1 << 5) | (1 << 6), true), (1 << 2) | (1 << 4) | (1 << 5) | (1 << 6));
        assert_eq!(logical_buttons(0, true), 0);
        for mask in 0..128 {
            let swapped = logical_buttons(mask, true);
            assert_eq!(swapped & !0b110, mask & !0b110);
            assert_eq!(swapped & 2, (mask & 4) >> 1);
            assert_eq!(swapped & 4, (mask & 2) << 1);
            assert_eq!(logical_buttons(mask, false), mask);
            assert_eq!(logical_buttons(logical_buttons(mask, true), true), mask);
        }
    }

    #[test]
    fn logical_holds_survive_polling_until_the_physical_release() {
        for swapped in [false, true] {
            for vk in [1, 2, 4, 5, 6] {
                let buttons = MouseButtons::default();
                buttons.note(vk, true, 0);
                let physical = if swapped && vk <= 2 { 3 - vk } else { vk };
                let held = logical_buttons(1 << physical, swapped);
                assert_eq!(buttons.poll_pad(held, TAP_KEEP_US + 1), 1 << vk);
                assert_eq!(buttons.poll_pad(held, TAP_KEEP_US + 2), 1 << vk);
                assert_eq!(buttons.poll_pad(0, TAP_KEEP_US + 3), 0);
            }
        }
    }

    /// Every key `poll` starts pressing, in order, over a monotonic clock.
    fn presses(w: &mut Wheel) -> Vec<u8> {
        let mut keys = Vec::new();
        let mut held = None;
        for ms in (0..1000).step_by(10) {
            let next = w.poll(ms);
            if let Some(key) = next.filter(|&key| held != Some(key)) {
                keys.push(key);
            }
            held = next;
        }
        keys
    }

    #[test]
    fn reversing_drops_queued_presses_from_the_previous_direction() {
        let mut w = Wheel::default();
        w.scroll(3 * WHEEL_DELTA);
        w.scroll(-WHEEL_DELTA);
        let keys = presses(&mut w);
        assert_eq!(keys, [WHEEL_DOWN]);

        let mut w = Wheel::default();
        w.scroll(WHEEL_DELTA);
        w.scroll(WHEEL_DELTA);
        assert_eq!(presses(&mut w), [WHEEL_UP, WHEEL_UP]);
    }

    #[test]
    fn hex_key_code_takes_digits_only() {
        assert_eq!(key("0x41"), Some(0x41));
        assert_eq!(key(" 0XfE "), Some(0xFE));
        // `from_str_radix` accepts a leading sign: `0x+41` must not be key A.
        assert_eq!(key("0x+41"), None);
        assert_eq!(key("0x+1"), None);
        assert_eq!(key("0x"), None);
        assert!(parse_bindings("Handbrake = 0x+20\n", false).is_err());
    }

    #[test]
    fn old_single_key_lists_keep_the_rest_of_the_map_active() {
        let file = "Headlights = H, J\nHandbrake = Space, Tab\nA = Enter, Shift\nMoveUp = W\nFocus = Z, X";
        for live in [false, true] {
            let b = parse_bindings(file, live).unwrap();
            assert_eq!(b.native_actions.headlights, b'H');
            assert_eq!(b.handbrake, 0x20);
            assert_eq!(b.focus, [b'Z', b'X']);
            assert_eq!(b.buttons.len(), 2);
            assert_eq!(b.axes[5], [b'W']);
            assert!(parse_bindings("Headlights = H, ", live).is_err());
            assert!(parse_bindings("Headlights = H, invalid", live).is_err());
        }
        assert_eq!(parse("Handbrake = none").unwrap().handbrake, 0);
    }

    #[test]
    fn settings_only_recovers_at_startup_but_never_replaces_a_live_map() {
        for file in ["", "# comment", "OtherMod = 1", "\u{feff}NativeAim = 0"] {
            let b = parse(file).unwrap();
            assert_eq!(b.axes[5], [b'W']);
            assert!(b.buttons.iter().any(|&(k, _)| k == 13));
            assert!(parse_bindings(file, true).is_err());
        }
        assert!(!parse("NativeAim = 0").unwrap().aim.native);
        assert!(!parse("Enabled = 0").unwrap().enabled);
        for file in ["A = none", "Focus = off", "Headlights = H"] {
            assert!(parse(file).unwrap().buttons.is_empty());
        }
    }

    #[test]
    fn an_unreadable_line_does_not_turn_input_off_at_startup() {
        let file = "\u{feff}NativeAim = 0\nMoveUp = I, F13 # forward\nA = F13\nB = C\nSensitivity = fast, 2\nnoise\n";
        assert!(parse(file).is_err());
        let b = parse_at_startup(file).unwrap();
        assert!(b.enabled && !b.aim.native);
        assert_eq!(b.axes[5], [b'I']);
        assert_eq!(b.buttons, [(b'C', B)]);
        assert_eq!(b.sensitivity, 0.045);
        // A live edit still keeps the previous map.
        assert!(parse_bindings(file, true).is_err());

        // Nothing usable left: the default keys, as for a file without actions.
        assert_eq!(parse_at_startup("A = F13").unwrap().axes[5], [b'W']);
        // Never turn input on against a file that says, or may say, off.
        assert!(!parse_at_startup("A = F13\nEnabled = 0").unwrap().enabled);
        assert!(parse_at_startup("Enabled = nope").is_err());
        // A readable file is read as before.
        assert!(parse_at_startup(DEFAULT_BINDINGS_INI).unwrap().same_keys(&parse(DEFAULT_BINDINGS_INI).unwrap()));
    }

    #[test]
    fn auto_pad_layout_is_a_live_setting_not_an_action_binding() {
        assert!(parse(DEFAULT_BINDINGS_INI).unwrap().auto_pad_layout, "the keymap follows the game's layout (Default 1/3 or Classic 2/3)");
        assert!(parse(UPSTREAM_BINDINGS_INI).unwrap().auto_pad_layout);
        let b = parse("auto_pad_layout = off").unwrap();
        assert!(!b.auto_pad_layout);
        assert_eq!(b.axes[5], [b'W']);
        assert!(parse_bindings("AutoPadLayout = 0", true).is_err());
        assert!(parse_bindings("A = Space\nAutoPadLayout = maybe", true).is_err());
        let text = "A = Space\nAutoPadLayout = 0\nAUTO_PAD_LAYOUT = Yes # restore";
        assert!(parse_bindings(text, true).unwrap().auto_pad_layout);
    }

    #[test]
    fn legacy_auto_layout_compares_keys_after_backfill_and_respects_explicit_choices() {
        let legacy = UPSTREAM_BINDINGS_INI.lines()
            .filter(|line| !["AutoPadLayout", "Horn", "AircraftPitch", "AircraftGear"]
                .iter().any(|name| line.starts_with(name)))
            .collect::<Vec<_>>().join("\n");
        let stock = legacy.replace("Shift, Enter", "0x10, Return").replace("Ctrl", "Control")
            .replace("MoveUp = W", "MoveUp = 0x57").replace("0.135", "0.2");
        assert!(parse(&stock).unwrap().auto_pad_layout);
        let dormant = parse(&format!("{stock}\nAircraftRollLeft = N\nAircraftRollRight = U\nAircraftFire = O")).unwrap();
        assert!(dormant.auto_pad_layout);
        assert_eq!(dormant.horn, b'N');
        assert_eq!(dormant.light_triggers, [b'U', b'O']);
        assert!(!parse(&format!("{stock}\nAutoPadLayout = 0")).unwrap().auto_pad_layout);
        for custom in [
            legacy.replace("B = R, Backspace", "B = C, Backspace"),
            legacy.replace("LS = Ctrl", "LS = none"),
            legacy.replace("MoveUp = W", "MoveUp = Z"),
            legacy.replace("SwitchShoulder = X", "SwitchShoulder = Z"),
            "A = Space\nB = Ctrl\nLS = Shift\nX = R".to_owned(),
        ] {
            assert!(!parse(&custom).unwrap().auto_pad_layout, "{custom}");
            assert!(!parse(&format!("{custom}\nAutoPadLayout = 0")).unwrap().auto_pad_layout);
            assert!(parse(&format!("{custom}\nauto_pad_layout = 1")).unwrap().auto_pad_layout);
        }
    }

    #[test]
    fn only_stable_valid_external_edits_can_replace_bindings() {
        let mut watch = BindingWatch::default();
        let original = "MoveUp = W\n";
        let edited = "MoveUp = Z\n";
        assert_eq!(watch.observe(1, Some(original.into())), None);
        assert_eq!(watch.observe(1, Some(edited.into())), None);
        assert_eq!(watch.observe(1, None), None);
        assert_eq!(watch.observe(1, Some(edited.into())), None);
        assert_eq!(watch.observe(1, Some(edited.into())), Some(edited));
        assert_eq!(watch.observe(1, Some(edited.into())), None);
        assert_eq!(watch.observe(2, Some(edited.into())), None);
        assert_eq!(watch.observe(2, Some(edited.into())), Some(edited));
        for invalid in ["", "# saving", "Unknown = X", "MoveUp = bogus", "AimSensitivity = NaN", "Enabled = 0"] {
            assert!(parse_bindings(invalid, true).is_err(), "{invalid}");
        }
        let recovered = parse_bindings("Unknown = X\nMoveUp = Z\nAimSensitivity = 0.0012\n", true).unwrap();
        assert_eq!(recovered.axes[5], vec![b'Z']);
        assert_eq!(recovered.aim.sensitivity, Some(0.0012));
    }

    #[test]
    fn startup_keeps_existing_fallback_bindings() {
        const CHILD: &str = "VODKA_TEST_FALLBACK_BINDINGS";
        if let Some(base) = std::env::var_os(CHILD) {
            let base = PathBuf::from(base);
            assert_eq!(base.parent(), Some(std::env::temp_dir().as_path()));
            let path = base.join("larp").join("bindings.ini");
            assert_eq!(bindings_path(), Some(path));
            assert_eq!(format_binding("MoveUp"), "Z");
            assert_eq!(load_bindings().unwrap().axes[5], vec![b'Z']);
            return;
        }

        let root = std::env::temp_dir().join(format!("vodka-fallback-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let fallback = root.join("larp").join("bindings.ini");
        std::fs::create_dir(root.join("larp")).unwrap();
        let original = "# custom profile\r\nMoveUp = Z\r\n";
        std::fs::write(&fallback, original).unwrap();
        // A regular file in place of the parent makes the override unwritable.
        std::fs::write(root.join("blocked"), "").unwrap();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "modules::gameinput::mnk::tests::startup_keeps_existing_fallback_bindings",
            ])
            .env(CHILD, &root)
            .env("LARP_MNK", "1")
            .env(
                "LARP_MNK_BINDINGS",
                root.join("blocked").join("bindings.ini"),
            )
            .env("LARP_DATA_DIR", &root)
            .output()
            .unwrap();
        let saved = std::fs::read_to_string(&fallback).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        assert!(saved == original, "startup replaced the fallback profile");
        let output = String::from_utf8_lossy(&child.stdout);
        assert!(
            child.status.success() && output.contains("1 passed"),
            "{output}"
        );
    }

    // Run in a child so the process-wide store and watcher use a private file.
    #[test]
    fn watch_external_saves() {
        if std::env::var_os("VODKA_TEST_BINDINGS_CHILD").is_none() {
            let path = std::env::temp_dir().join(format!("vodka-bindings-{}.ini", std::process::id()));
            // Older versions turned keyboard and mouse off over the second line.
            save_atomic(&path, "MoveUp = W\nA = F13\n").unwrap();
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "modules::gameinput::mnk::tests::watch_external_saves"])
                .env("VODKA_TEST_BINDINGS_CHILD", &path)
                .env("LARP_MNK", "1")
                .env("LARP_MNK_BINDINGS", &path)
                .status()
                .unwrap();
            std::fs::remove_file(path).unwrap();
            assert!(status.success());
            return;
        }
        let path = PathBuf::from(std::env::var_os("VODKA_TEST_BINDINGS_CHILD").unwrap());
        assert_eq!(path, PathBuf::from(std::env::var_os("LARP_MNK_BINDINGS").unwrap()));
        assert_eq!(path.parent(), Some(std::env::temp_dir().as_path()));
        let forward = || load_bindings().unwrap().axes[5].clone();
        assert_eq!(forward(), vec![b'W']);
        std::fs::write(&path, "MoveUp = bogus\n").unwrap();
        std::thread::sleep(Duration::from_millis(800));
        assert_eq!(forward(), vec![b'W']);
        let initial = crate::mouselook::sensitivity();
        assert!(set_aim_sensitivity(0.0014).is_err());
        assert_eq!(crate::mouselook::sensitivity(), initial);
        save_atomic(&path, "MoveUp = Z\nAimSensitivity = 0.0012\nAutoPadLayout = 0\n").unwrap();
        let start = Instant::now();
        while forward() != vec![b'Z'] {
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(aim_sensitivity(), 0.0012);
        assert_eq!(crate::mouselook::sensitivity(), 0.0012);
        // A live F10 rebind must preserve the layout choice on disk and in the poll cache.
        assert!(!auto_pad_layout_enabled());
        set_binding("A", Some(0x20)).unwrap();
        assert!(!auto_pad_layout_enabled());
        assert!(std::fs::read_to_string(&path).unwrap().contains("AutoPadLayout = 0"));
        // Merge the latest external edit and collapse aliases into a single assignment.
        save_atomic(&path, "MoveUp = S\nauto_pad_layout = 0\nAutoPadLayout = off\n").unwrap();
        set_auto_pad_layout(true).unwrap();
        assert!(auto_pad_layout_enabled());
        assert_eq!(forward(), vec![b'S']);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "MoveUp = S\nAutoPadLayout = 1\n");
        set_auto_pad_layout(false).unwrap();
        assert!(!auto_pad_layout_enabled());

        // An external writer can replace or create the file after F10 reads it.
        let external = "MoveUp = Z\nAimSensitivity = 0.0012\n";
        for missing in [false, true] {
            if missing {
                std::fs::remove_file(&path).unwrap();
            }
            let result = save_edit(|text| {
                std::fs::write(&path, external).unwrap();
                Ok(upsert_ini_key(text, "MoveUp", &[], "T"))
            });
            assert_eq!(std::fs::read_to_string(&path).unwrap(), external);
            assert!(result.is_err());
            assert_ne!(forward(), vec![b'T']);
        }
        // Retrying against the latest file keeps the new key.
        set_aim_sensitivity(0.0016).unwrap();
        assert_eq!(forward(), vec![b'Z']);
        assert_eq!(format_binding("MoveUp"), "Z");
        assert_eq!(aim_sensitivity(), 0.0016);

        std::fs::write(&path, "MoveUp = S\n").unwrap();
        set_aim_sensitivity(0.0014).unwrap();
        assert_eq!(forward(), vec![b'S']);
        assert!(!auto_pad_layout_enabled(), "legacy custom keys stay literal after a sensitivity edit");
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("MoveUp = S"));
        assert!(!saved.contains("AutoPadLayout"));
        // Block the atomic save and check that neither the live hook nor the
        // thread-local cache sees the failed edit.
        let blocker = block_binding_save(&path);
        assert!(set_auto_pad_layout(true).is_err());
        assert!(!auto_pad_layout_enabled());
        let result = set_aim_sensitivity(0.002);
        let step = step_aim_sensitivity(1.15);
        drop(blocker);
        assert!(result.is_err());
        assert!(step.is_err());
        assert_eq!(aim_sensitivity(), 0.0014);
        assert_eq!(crate::mouselook::sensitivity(), 0.0014);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), saved);

        check_legacy_rebind(&path);
    }

    fn check_legacy_rebind(path: &Path) {
        // A single F10 edit must not change how a legacy file routes unrelated keys.
        let legacy = UPSTREAM_BINDINGS_INI.replace("AutoPadLayout = 1\n", "");
        let horn = CONTROLS.iter().find(|m| m.key == "Horn").unwrap();
        save_atomic(path, &legacy).unwrap();
        set_binding(horn.key, Some(b'M')).unwrap();
        let b = load_bindings().unwrap();
        assert_eq!(b.horn, b'M');
        let standard = PadLayout::with_routes(&[(6, 10), (10, 5), (7, 6), (5, 7)]);
        let layout = on_foot_layout(&b, standard);
        let press = |vk| {
            let keys = [ks(vk)];
            eval_pad(
                &b, |vk| key_held(&keys, vk), &keys, Seat::None, false, false,
                UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls { layout, ..Default::default() },
            ).buttons
        };
        assert_eq!(press(0xa0), LEFT_STICK); // Shift still sprints.
        assert_eq!(press(0x20), A); // Space still jumps.
        assert_eq!(foot_caps(layout).foot_label(10), Some(6));
        assert_eq!(foot_caps(layout).foot_label(6), Some(7));
        assert!(parse(&std::fs::read_to_string(path).unwrap()).unwrap().auto_pad_layout);

        // Resetting the last custom key must not turn automatic routing back on.
        save_atomic(path, &legacy.replace("Horn = N", "Horn = M")).unwrap();
        reset_binding(horn).unwrap();
        assert_eq!(load_bindings().unwrap().horn, b'N');
        assert!(!auto_pad_layout_enabled());
        assert!(!parse(&std::fs::read_to_string(path).unwrap()).unwrap().auto_pad_layout);

        // A custom map stays custom. Leave an absent setting absent and an
        // explicit alias intact, even when it overrides the inferred mode.
        for (setting, auto) in [("", false), ("auto_pad_layout = 1\r\n", true)] {
            save_atomic(path, &format!("{setting}MoveUp = W\r\n")).unwrap();
            set_binding("MoveUp", Some(b'Z')).unwrap();
            assert_eq!(auto_pad_layout_enabled(), auto);
            assert_eq!(std::fs::read_to_string(path).unwrap(), format!("{setting}MoveUp = Z\r\n"));
        }

        // Replacing a malformed assignment must not hide an incomplete external edit.
        let invalid = "MoveUp = bogus\n";
        save_atomic(path, invalid).unwrap();
        assert!(set_binding("MoveUp", Some(b'W')).is_err());
        assert_eq!(std::fs::read_to_string(path).unwrap(), invalid);
        assert_eq!(load_bindings().unwrap().axes[5], [b'Z']);
    }

    fn ks(vk: u8) -> KeyState {
        KeyState { virtual_key: vk, ..Default::default() }
    }

    #[test]
    fn bracket_steps_round_trip_at_low_sensitivity() {
        with_hotkey_bindings(|ini| {
            let check = |expected: f32| {
                assert_eq!(aim_sensitivity(), expected);
                assert_eq!(crate::mouselook::sensitivity(), expected);
                let text = std::fs::read_to_string(&ini).unwrap();
                assert_eq!(parse(&text).unwrap().aim.sensitivity, Some(expected));
                assert!(text.contains("MoveUp = S"));
                assert_eq!(load_bindings().unwrap().axes[5], [b'S']);
            };
            set_aim_sensitivity(0.0014).unwrap();
            // The editor saved a new value and a binding before the watcher ran.
            save_atomic(&ini, "MoveUp = S\nMouseSensitivity = 0.0001\n").unwrap();
            assert_eq!(aim_sensitivity(), 0.0014);
            let mut expected = 0.0001f32;
            for factor in [1.15, 1.0 / 1.15] {
                expected *= factor;
                assert_eq!(step_aim_sensitivity(factor).unwrap(), ini);
                check(expected);
            }
            for (limit, factor) in [(0.00005, 1.0 / 1.15), (0.05, 1.15)] {
                set_aim_sensitivity(limit).unwrap();
                step_aim_sensitivity(factor).unwrap();
                check(limit);
            }

            // An editor removed the setting before the watcher ran. Use the
            // same default as the live reload, not the previous camera value.
            save_atomic(&ini, "MoveUp = S\n").unwrap();
            step_aim_sensitivity(1.15).unwrap();
            check(DEFAULT_AIM_SENSITIVITY * 1.15);

            // An incomplete save must not be repaired by replacing the bad key.
            set_aim_sensitivity(0.0014).unwrap();
            let revision = CONFIG_REV.load(Acquire);
            for invalid in ["MoveUp = Z\nAimSensitivity = NaN\n", "AimSensitivity = 0.002\n"] {
                save_atomic(&ini, invalid).unwrap();
                assert!(step_aim_sensitivity(1.15).is_err());
                assert_eq!(std::fs::read_to_string(&ini).unwrap(), invalid);
                assert_eq!(CONFIG_REV.load(Acquire), revision);
                assert_eq!(aim_sensitivity(), 0.0014);
                assert_eq!(crate::mouselook::sensitivity(), 0.0014);
            }
        });
    }

    // The live store and camera settings are process-wide.
    pub(crate) fn with_hotkey_bindings(check: impl FnOnce(PathBuf)) {
        if let Some(dir) = std::env::var_os(HOTKEY_TEST_CHILD) {
            let dir = PathBuf::from(dir);
            assert_eq!(dir.parent(), Some(std::env::temp_dir().as_path()));
            let ini = dir.join("bindings.ini");
            assert_eq!(
                std::env::var_os("LARP_MNK_BINDINGS").as_deref(),
                Some(ini.as_os_str())
            );
            assert_eq!(bindings_path().as_ref(), Some(&ini));
            check(ini);
            return;
        }

        let current = std::thread::current();
        let test = current.name().unwrap();
        let name = test.rsplit("::").next().unwrap();
        let dir = std::env::temp_dir().join(format!("vodka-hotkeys-{}-{name}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test, "--nocapture"])
            .env("LARP_MNK", "1")
            .env("LARP_MNK_BINDINGS", dir.join("bindings.ini"))
            .env("LARP_DATA_DIR", &dir)
            .env(HOTKEY_TEST_CHILD, &dir)
            .output()
            .unwrap();
        std::fs::remove_file(dir.join("bindings.ini")).unwrap();
        std::fs::remove_dir(dir).unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed;"),
            "{stdout}{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn dialogue_r_tap_greets_and_hold_pets_without_also_greeting() {
        let now = Instant::now();
        let mut input = DialogueInput::default();
        assert_eq!(input.buttons(true, now, |vk| vk == b'R'), 0);
        assert_eq!(input.buttons(true, now + Duration::from_millis(50), |_| false), A);
        let later = now + Duration::from_secs(1);
        assert_eq!(input.buttons(true, later, |vk| vk == b'R'), 0);
        assert_eq!(input.buttons(true, later + Duration::from_millis(400), |vk| vk == b'R'), Y);
        assert_eq!(input.buttons(true, later + Duration::from_millis(450), |_| false), 0);
        assert_eq!(input.buttons(true, later, |vk| vk == b'F'), X);
        assert_eq!(input.buttons(true, later, |vk| vk == b'E'), B);
        assert_eq!(input.buttons(true, later, |vk| vk == b'X'), Y, "Y has its own key in dialogue");
        assert_eq!(input.buttons(false, later, |vk| vk == b'F'), 0);
    }

    #[test]
    fn wheel_confirmation_keeps_held_tab_and_sends_a_for_enter_and_click() {
        let bindings = parse(DEFAULT_BINDINGS_INI).unwrap();
        let wheel = |keys: &[u8]| {
            eval_pad(&bindings, |vk| keys.contains(&vk), &[], Seat::None, false, true,
                UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default()).buttons
        };
        for confirm in [0x0d, 0x01] {
            assert_eq!(wheel(&[0x09, confirm]), LEFT_SHOULDER | A);
            assert_eq!(wheel(&[confirm]), A, "a physical controller can also hold the wheel open");
        }
        // Space and X use the selected item (the pad's X), never confirm.
        for item in [0x20, b'X'] {
            assert_eq!(wheel(&[0x09, item]), LEFT_SHOULDER | X);
        }
        assert_eq!(wheel(&[0x09]), LEFT_SHOULDER);
        assert_eq!(wheel(&[]), 0);
    }

    #[test]
    fn wheel_and_dialogue_follow_the_active_context() {
        let b = parse(DEFAULT_BINDINGS_INI).unwrap();
        let pad = |seat, wheel, keys: &[u8]| eval_pad(&b, |vk| keys.contains(&vk), &[],
            seat, false, wheel, UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default());
        assert_eq!(pad(Seat::None, true, &[b'A']).left_trigger, 1.0);
        assert_eq!(pad(Seat::None, true, &[b'D']).right_trigger, 1.0);
        assert_eq!(pad(Seat::None, true, &[b'R']).buttons, RIGHT_SHOULDER);
        assert_eq!(pad(Seat::None, true, &[b'Q']).buttons, 0);
        assert_ne!(pad(Seat::None, true, &[13]).buttons & A, 0);
        assert_eq!(pad(Seat::None, true, &[1]).right_trigger, 0.0);
        assert_eq!(pad(Seat::None, true, &[2]).left_trigger, 0.0);
        assert_eq!(pad(Seat::None, false, &[1]).right_trigger, 1.0);
        assert_eq!(pad(Seat::None, false, &[13]).buttons & A, 0);
        assert_ne!(pad(Seat::None, false, &[2, 13]).buttons & A, 0);
        assert_ne!(pad(Seat::None, false, &[2, 32]).buttons & X, 0);
        assert_ne!(pad(Seat::None, false, &[2, b'R']).buttons & B, 0);
        assert_ne!(pad(Seat::Driver, false, &[38, b'Q']).buttons & RIGHT_SHOULDER, 0);
    }

    #[test]
    fn console_sprint_goes_jog_then_sprint_then_off_and_resets_standing() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut c = ConsoleSprint::default();
        assert_eq!(c.step(false, true, true, at(0)), ConsoleLevel::Off);
        assert_eq!(c.step(true, true, true, at(10)), ConsoleLevel::Jog);
        // Holding the key is one press.
        assert_eq!(c.step(true, true, true, at(50)), ConsoleLevel::Jog);
        assert_eq!(c.step(false, true, true, at(100)), ConsoleLevel::Jog);
        assert_eq!(c.step(true, true, true, at(150)), ConsoleLevel::Sprint);
        assert_eq!(c.step(false, true, true, at(200)), ConsoleLevel::Sprint);
        // A short stop (turning) keeps it; standing still loses it.
        assert_eq!(c.step(false, false, true, at(300)), ConsoleLevel::Sprint);
        assert_eq!(c.step(false, false, true, at(600)), ConsoleLevel::Off);
        // A press while standing counts for nothing.
        assert_eq!(c.step(true, false, true, at(700)), ConsoleLevel::Off);
        assert_eq!(c.step(false, true, true, at(710)), ConsoleLevel::Off);
        assert_eq!(c.step(true, true, true, at(800)), ConsoleLevel::Jog);
        assert_eq!(c.step(true, true, false, at(810)), ConsoleLevel::Off);
    }

    #[test]
    fn holding_sprint_counts_as_a_press_and_a_long_hold_goes_on_to_sprint() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut c = ConsoleSprint::default();
        // Key held first, then walking: that is one press (jog).
        assert_eq!(c.step(true, false, true, at(0)), ConsoleLevel::Off);
        assert_eq!(c.step(true, true, true, at(100)), ConsoleLevel::Jog);
        assert_eq!(c.step(true, true, true, at(200)), ConsoleLevel::Jog);
        // Still held: on to sprint, once.
        assert_eq!(c.step(true, true, true, at(500)), ConsoleLevel::Sprint);
        assert_eq!(c.step(true, true, true, at(900)), ConsoleLevel::Sprint);
        assert_eq!(c.step(false, true, true, at(950)), ConsoleLevel::Sprint);
    }

    #[test]
    fn migrates_shift_off_ls_when_it_is_also_the_sprint_key() {
        let b = parse("MoveUp = W\nB = R, Backspace, C\nLS = Shift\nSprint = Shift\nSprintMode = holda\n").unwrap();
        let ls: Vec<u8> = b.buttons.iter().filter(|&&(_, bit)| bit == LEFT_STICK).map(|&(vk, _)| vk).collect();
        assert_eq!(ls, vec![b'C']);
        assert!(b.buttons.iter().any(|&(vk, bit)| vk == b'C' && bit == B), "C stays on B too");
        let own = parse("MoveUp = W\nLS = Shift\nSprint = Shift\nSprintMode = hold\n").unwrap();
        assert!(own.buttons.iter().any(|&(vk, bit)| bit == LEFT_STICK && vk == 0x10));
    }

    #[test]
    fn console_jog_scales_the_stick_and_sprint_falls_back_to_ls() {
        let b = parse(DEFAULT_BINDINGS_INI).unwrap();
        let keys = [ks(b'W'), ks(0xA0)];
        let pad = |console_jog| eval_pad(
            &b, |vk| key_held(&keys, vk), &keys, Seat::None, false, false, UiMode::None,
            PadState::default(), 0, [0.0; 2], GameplayControls { console_jog, ..Default::default() },
        );
        assert_eq!(pad(false).left_y, 1.0);
        assert_eq!(pad(true).left_y, jog_scale());
        let mut sprint = Sprint::default();
        let now = Instant::now();
        set_console_level(ConsoleLevel::Sprint);
        let (buttons, _) = sprint.sample(&b, |vk| key_held(&keys, vk), true, now);
        set_console_level(ConsoleLevel::Off);
        assert_eq!(buttons, LEFT_STICK, "no native sprint: the left stick click");
        let (jog_buttons, _) = Sprint::default().sample(&b, |vk| key_held(&keys, vk), true, now);
        assert_eq!(jog_buttons, 0, "no sprint without a step");
    }

    /// NitricAcidDev, 16 December, again: Shift is the sprint (left stick click) and must never press
    /// A or X (jump), in any sprint mode, in any layout.
    #[test]
    fn shift_never_presses_a_or_jump_in_any_mode_or_layout() {
        let keys = [ks(b'W'), ks(0xA0)];
        for mode in ["tap", "holda", "click", "hold", "console"] {
            let text = format!(
                "MoveUp = W\nA = Enter\nX = Space\nB = R, Backspace\nLS = Shift\nSprint = Shift\nSprintMode = {mode}\nAutoPadLayout = 1\n"
            );
            let mut b = parse(&text).unwrap();
            force_console_sprint(&mut b);
            assert_eq!(b.sprint_mode, SprintMode::Console, "{mode}");
            assert!(!b.buttons.iter().any(|&(vk, bit)| vk == 0x10 && bit != LEFT_STICK));
            for layout in [PadLayout::default(), PadLayout::with_routes(&[(6, 10), (10, 5), (5, 7), (7, 6)])] {
                for level in [ConsoleLevel::Off, ConsoleLevel::Jog, ConsoleLevel::Sprint] {
                    set_console_level(level);
                    let held = |vk| key_held(&keys, vk);
                    let (sprint_buttons, _) = Sprint::default().sample(&b, held, true, Instant::now());
                    let pad = eval_pad(
                        &b, held, &keys, Seat::None, false, false, UiMode::None, PadState::default(),
                        sprint_buttons, [0.0; 2],
                        GameplayControls { layout, console_jog: level == ConsoleLevel::Jog, ..Default::default() },
                    );
                    assert_eq!(pad.buttons & (A | X), 0, "{mode} {level:?}");
                    assert_eq!(sprint_buttons & (A | X), 0, "{mode} {level:?}");
                }
            }
        }
        set_console_level(ConsoleLevel::Off);
    }

    #[test]
    fn back_shows_backspace_only_in_menus() {
        let b = parse(DEFAULT_BINDINGS_INI).unwrap();
        assert_eq!(route_keys_of(&b)[ROUTE_BACK], Some(0x08));
        let none = larp_game::prompts::RouteCaps::default();
        assert_eq!(route_caps(RouteState { back_menu: true, ..Default::default() }), none.with(SOURCE_B, ROUTE_BACK));
        assert_eq!(route_caps(RouteState { on_foot: true, ..Default::default() }), none);
    }

    /// The controls NitricAcidDev decided on 15 December. If this fails, someone changed the shipped
    /// keymap: change docs/default-controls.md, the launcher (Backend.F1.cs, catalog.js) and
    /// this test together, and only on his say-so.
    #[test]
    fn leaving_and_coming_back_to_the_window_never_switches_focus() {
        FOCUS_LATCH.store(false, Relaxed);
        FOCUS_DOWN.store(false, Relaxed);
        assert_eq!(step_focus_latch(true, true), Some(true), "Caps Lock turns it on");
        assert_eq!(step_focus_latch(false, true), None);
        blur_focus_latch();
        assert!(!FOCUS_LATCH.load(Relaxed), "alt-tab lets it go");
        for _ in 0..3 {
            assert_eq!(step_focus_latch(false, true), None, "coming back presses nothing");
        }
        assert!(!FOCUS_LATCH.load(Relaxed));
        blur_focus_latch();
        assert_eq!(step_focus_latch(true, true), None, "a key held while away is not a press");
        assert_eq!(step_focus_latch(false, true), None);
        assert_eq!(step_focus_latch(true, true), Some(true), "a real press still works");
        FOCUS_LATCH.store(false, Relaxed);
        FOCUS_DOWN.store(false, Relaxed);
    }

    #[test]
    fn driving_caps_lock_clicks_both_sticks_on_each_press_while_steering() {
        let b = parse(DEFAULT_BINDINGS_INI).unwrap();
        let pair = LEFT_STICK | RIGHT_STICK;
        for seat in [Seat::Driver, Seat::BoatDriver] {
            let sample = |down: bool| {
                let mut keys = vec![ks(b'W'), ks(b'A')];
                if down {
                    keys.push(ks(0x14));
                }
                eval_pad(&b, |vk| key_held(&keys, vk), &keys, seat, false, false, UiMode::None,
                    PadState::default(), 0, [0.0; 2], GameplayControls::default())
            };
            let normal = sample(false);
            for down in [true, false, true, false] {
                let pad = sample(down);
                assert_eq!(pad.buttons & pair, if down { pair } else { 0 });
                assert_eq!(pad.buttons & !pair, normal.buttons & !pair);
                assert_eq!((pad.left_x, pad.right_trigger), (normal.left_x, normal.right_trigger));
            }
        }
    }

    #[test]
    fn land_driver_keeps_held_lean_during_scripted_right_stick_input() {
        use StickContext::{Idle, Minigame};
        for context in [Idle, Minigame, Idle, Minigame] {
            let routed = scripted_vehicle_lean(Seat::Driver, context, true, true, |vk| vk == 0x10);
            assert_eq!(routed, (context == Minigame).then_some(1.0));
        }
        assert_eq!(scripted_vehicle_lean(Seat::Driver, Minigame, true, true, |vk| vk == 0x11), Some(-1.0));
        assert_eq!(scripted_vehicle_lean(Seat::None, Minigame, true, true, |_| true), None);
        assert_eq!(scripted_vehicle_lean(Seat::Driver, Minigame, true, false, |_| true), None);
        assert_eq!(scripted_vehicle_lean(Seat::Driver, Minigame, true, true, |_| false), None);
    }

    #[test]
    fn shipped_default_controls_are_the_15_december_map() {
        let b = parse(DEFAULT_BINDINGS_INI).unwrap();
        let keys = |bit: u32| -> Vec<u8> { b.buttons.iter().filter(|&&(_, x)| x == bit).map(|&(vk, _)| vk).collect() };
        assert!(b.auto_pad_layout, "keys follow the game's button layout");
        assert_eq!(b.sprint, vec![0x10], "Shift is the sprint key");
        assert_eq!(b.sprint_mode, SprintMode::Console);
        assert!(!keys(LEFT_STICK).iter().any(|vk| matches!(vk, 0x10 | 0xA0 | 0xA1)), "Shift never crouches");
        assert_eq!(keys(LEFT_STICK), vec![b'C'], "C is the LS key");
        assert_eq!(b.crouch, vec![0x11], "Ctrl is crouch only");
        assert_eq!(keys(A), vec![0x0d], "Enter confirms");
        assert_eq!(keys(X), vec![0x20], "Space is X");
        assert_eq!(keys(B), vec![b'R', 0x08, b'C'], "R, Backspace and C are B");
        assert_eq!(b.block, vec![b'E'], "E blocks");
        assert_eq!(b.focus, vec![0x14], "Caps Lock focuses");
        assert_eq!(keys(RIGHT_STICK), vec![0x04], "Mouse3 is RS");
        assert!(keys(RIGHT).contains(&b'T'), "T is also D-pad right");
        assert_eq!(b.hotkeys[0], 0x70, "F1 opens settings");
    }

    #[test]
    fn legacy_sprint_and_jump_are_routed_once() {
        let b = parse(DEFAULT_BINDINGS_INI).unwrap();
        for (vk, button) in [(b'C', LEFT_STICK), (0x20, X)] {
            let mut keys = vec![ks(vk), ks(b'Z')];
            let pad = eval_pad(&b, |vk| key_held(&keys, vk), &keys, Seat::None, false,
                false, UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default());
            assert_eq!(pad.buttons & button, button, "{vk}");
            if vk == 0x20 {
                assert_eq!(pad.buttons, button);
            }
            filter_bound_keys(&mut keys, &b);
            assert_eq!(keys.len(), 1);
            assert_eq!(keys[0].virtual_key, b'Z');
        }
    }

    #[test]
    fn settings_and_stats_shortcuts_read_from_bindings() {
        let b = parse("SettingsMenu = F2\nStatsOverlay = F7\n").unwrap();
        assert_eq!(b.hotkeys, [0x71, 0x76]);
        assert!(parse("SettingsMenu = Space\n").is_err());
    }

    #[test]
    fn migrates_only_the_stock_layout_to_classic() {
        let old = "X=Space,X\nRB=Q,Mouse5\nRS=C, Mouse3\nDpadRight=E, Right\nLookUp=I\nLookDown=K\nLookLeft=J\nLookRight=L\nY=G\n";
        let classic = migrate_stock_bindings(old).expect("old stock mappings should migrate");
        assert!(classic.contains("X = Space\n"));
        assert!(classic.contains("LookUp = I\n"));
        assert!(classic.contains("Y=G\n"));
        assert!(migrate_stock_bindings(&classic).is_none());
        assert!(migrate_stock_bindings(&old.replace("LookUp=I", "LookUp=H")).is_none());
    }

    fn stock_bindings() -> Bindings {
        parse(
            "NativeAim = 1\n\
             MoveUp = W\nMoveDown = S\nMoveLeft = A\nMoveRight = D\n\
             Sprint = none\nSprintMode = tap\n\
             RT = Mouse1\nLT = Mouse2\n\
             A = Shift, Enter\nB = R, Backspace\nX = Space, X\nY = F\n\
             LB = Tab\nRB = Q\nLS = Ctrl\nRS = C, Mouse3\n\
             DpadDown = Down\nDpadRight = E, Right\n\
             Focus = CapsLock, Mouse4\n",
        )
        .expect("stock bindings parse")
    }

    #[test]
    fn backslash_reveals_the_game_hud_only_in_the_world() {
        let bindings = parse("DpadDown = Down\n").unwrap();
        let buttons = |bindings: &Bindings, vk, ui, radial_wheel| {
            eval_pad(
                bindings, |key| key == vk, &[], Seat::None, false, radial_wheel, ui,
                PadState::default(), 0, [0.0; 2], GameplayControls::default(),
            ).buttons
        };
        assert_eq!(key("\\"), Some(0xDC));
        assert_eq!(buttons(&bindings, 0xDC, UiMode::None, false), DOWN);
        assert_eq!(buttons(&bindings, 0x28, UiMode::None, false), DOWN);
        assert_eq!(buttons(&bindings, 0xDC, UiMode::None, true), 0);
        assert_eq!(buttons(&bindings, 0xDC, UiMode::Menu, false), 0);
        let rebound = parse("ShowHud = H\n").unwrap();
        assert_eq!(buttons(&rebound, b'H', UiMode::None, false), DOWN);
        assert_eq!(buttons(&rebound, 0xDC, UiMode::None, false), 0);
        let disabled = parse("ShowHud = none\n").unwrap();
        assert_eq!(buttons(&disabled, 0xDC, UiMode::None, false), 0);
    }

    #[test]
    fn quick_nav_camera_prompt_and_input_agree_for_both_hud_keys() {
        let b = parse(DEFAULT_BINDINGS_INI).unwrap();
        let buttons = |b: &Bindings, seat, keys: &[u8]| {
            eval_pad(
                b, |key| keys.contains(&key), &[], seat, false, false, UiMode::None,
                PadState::default(), 0, [0.0; 2], GameplayControls::default(),
            ).buttons
        };
        for seat in [Seat::None, Seat::Driver, Seat::AircraftPilot] {
            for hud in [0xdc, 0x28] {
                assert_eq!(buttons(&b, seat, &[hud, b'R']), DOWN | X);
                assert_eq!(buttons(&b, seat, &[hud, 0x20]), DOWN | X);
                assert_eq!(buttons(&b, seat, &[hud, 0x08]), DOWN | B);
            }
            assert_eq!(buttons(&b, seat, &[b'R']), B);
        }
        let custom = parse("B = R, Backspace\nY = R").unwrap();
        assert_eq!(buttons(&custom, Seat::None, &[0xdc, b'R']), DOWN | B | Y);
        let caps = route_caps(RouteState { quick_nav_camera: true, ..Default::default() });
        assert_eq!(caps.slot(SOURCE_X), Some(ROUTE_R));
        assert_eq!(caps.slot(SOURCE_B), Some(ROUTE_BACK));
    }

    #[test]
    fn radio_skips_automatic_stick_routes_but_keeps_manual_control() {
        for wheel in [false, true] {
            assert_eq!(positional_mode(wheel, false, true, true), 0);
            assert_eq!(positional_mode(wheel, true, false, true), 2);
        }
        assert_eq!(positional_mode(true, false, false, false), 1);
        assert_eq!(positional_mode(false, false, true, false), 3);
    }

    #[test]
    fn scripted_triggers_ramp_independently_and_limit_hitches() {
        let mut analog = AnalogTriggers::default();
        let at = Instant::now();
        let mut step = |ms, held| {
            analog.step(at + Duration::from_millis(ms), TriggerMode::Scripted, held, [None; 2]);
            analog.level
        };
        assert_eq!(step(0, [true, true]), [0.0; 2]);
        let [lt, rt] = step(100, [true, true]);
        assert!((lt - 0.08).abs() < 1e-6 && lt == rt);
        let [lt, rt] = step(1100, [true, false]);
        assert!((lt - 0.16).abs() < 1e-6 && (rt - 0.02).abs() < 1e-6);
        for n in 12..25 {
            step(n * 100, [true, false]);
        }
        assert_eq!(step(2500, [true, false]), [1.0, 0.0]);
    }

    fn trigger_sample(
        mouse: &mut Mouse,
        b: &Bindings,
        now: Instant,
        scripted: bool,
        vks: &[u8],
    ) -> [f32; 2] {
        let pad = pressure_sample(mouse, b, now, Seat::None, scripted, true, vks).pad;
        [pad.left_trigger, pad.right_trigger]
    }

    fn pressure_sample(
        mouse: &mut Mouse,
        b: &Bindings,
        now: Instant,
        actual_seat: Seat,
        paired: bool,
        available: bool,
        vks: &[u8],
    ) -> Sample {
        let context = if paired { TriggerContext::Drill } else { TriggerContext::Idle };
        sample_triggers(mouse, b, now, actual_seat, context, available, vks)
    }

    fn sample_triggers(
        mouse: &mut Mouse,
        b: &Bindings,
        now: Instant,
        actual_seat: Seat,
        context: TriggerContext,
        available: bool,
        vks: &[u8],
    ) -> Sample {
        let keys: Vec<_> = vks.iter().copied().map(ks).collect();
        let held = |vk| key_held(&keys, vk);
        let manual = manual_stick_held(b, false, held);
        let seat = control_seat(actual_seat, true, manual, StickContext::Idle);
        let mode = TriggerMode::select(available, actual_seat, context, manual);
        let down = [0, 1].map(|i| b.axes[i].iter().copied().any(&held));
        mouse.triggers.step(now, mode, down, mode.trim(b, held));
        let mut controls = GameplayControls::default();
        if !mode.paired() {
            controls.blocked_triggers = mouse.triggers.held_over;
        }
        let pad = eval_pad(
            b, held, &keys, seat, false, false, UiMode::None, PadState::default(), 0, [0.0; 2], controls,
        );
        // Exercise the final retention guard even if the caller would enable it.
        mouse.triggers.finish(pad, true)
    }

    #[test]
    fn workout_clicks_press_and_release_independently_without_a_ramp_or_retained_taps() {
        let b = parse(DEFAULT_BINDINGS_INI).unwrap();
        let mut mouse = Mouse::default();
        let at = Instant::now();
        let mut press = |ms, keys: &[u8]| {
            let sample = sample_triggers(
                &mut mouse, &b, at + Duration::from_millis(ms), Seat::None, TriggerContext::Digital, true, keys,
            );
            assert!(!sample.retain_taps);
            [sample.pad.left_trigger, sample.pad.right_trigger]
        };
        assert_eq!(press(0, &[1]), [0.0, 1.0]);
        assert_eq!(press(1, &[1, 2]), [1.0; 2]);
        assert_eq!(press(2, &[2]), [1.0, 0.0]);
        assert_eq!(press(3, &[1]), [0.0, 1.0]);
        assert_eq!(press(4, &[]), [0.0; 2]);
        assert_eq!(press(5, b"UO"), [0.5; 2]);
        assert_eq!(press(105, &[b'U', b'O', b'8', 1]), [0.625, 1.0]);
        assert_eq!(press(106, &[]), [0.0; 2]);
        assert_eq!(press(107, &[1]), [0.0, 1.0]);
        // Carrying a held mouse button out of a workout must not fire in the world.
        let mut world = |ms, keys: &[u8]| {
            trigger_sample(&mut mouse, &b, at + Duration::from_millis(ms), false, keys)
        };
        assert_eq!(world(108, &[1, 2]), [1.0, 0.0]);
        assert_eq!(world(109, &[]), [0.0; 2]);
        assert_eq!(world(110, &[1]), [0.0, 1.0]);
    }

    #[test]
    fn workout_pressure_resets_on_focus_loss_and_yields_to_vehicle_controls() {
        let b = stock_bindings();
        let mut mouse = Mouse::default();
        let mut taps = Taps::default();
        let buttons = MouseButtons::default();
        let at = Instant::now();
        let mut press = |ms, seat, keys: &[u8]| {
            mouse.sync_window(1, &buttons, &mut taps);
            let sample = sample_triggers(
                &mut mouse, &b, at + Duration::from_millis(ms), seat, TriggerContext::Digital, true, keys,
            );
            [sample.pad.left_trigger, sample.pad.right_trigger]
        };
        assert_eq!(press(0, Seat::None, b"UO"), [0.5; 2]);
        assert_eq!(press(100, Seat::None, b"UO89"), [0.625, 0.375]);
        buttons.lose_focus();
        assert_eq!(press(101, Seat::None, b"UO"), [0.5; 2]);
        assert_eq!(press(201, Seat::None, b"UO89"), [0.625, 0.375]);
        assert_eq!(press(202, Seat::Driver, b"UOW"), [0.0, 1.0]);
        assert_eq!(press(203, Seat::None, b"UO"), [0.5; 2]);
    }

    #[test]
    fn light_triggers_hold_independently_and_never_charge_behind_the_keys() {
        let mut mouse = Mouse::default();
        let b = parse(DEFAULT_BINDINGS_INI).unwrap();
        let at = Instant::now();
        let mut press = |ms, vks: &[u8]| {
            trigger_sample(&mut mouse, &b, at + Duration::from_millis(ms), true, vks)
        };
        assert_eq!(press(0, b"U"), [0.5, 0.0]);
        assert_eq!(press(8, b"UO"), [0.5; 2]);
        assert_eq!(press(60000, b"UO"), [0.5; 2]);
        assert_eq!(press(60008, b"O"), [0.0, 0.5]);
        assert_eq!(press(60016, &[]), [0.0; 2]);
        for n in 1..=20 {
            let [lt, rt] = press(60016 + n * 100, &[b'U', 2, 1]);
            assert_eq!(lt, 0.5);
            assert!((rt - (n as f32 * 0.08).min(1.0)).abs() < 1e-6);
        }
        assert_eq!(press(62116, &[1]), [0.0, 1.0]);
        assert_eq!(press(62216, b"O"), [0.0, 0.5]);
        assert_eq!(press(62316, &[]), [0.0; 2]);
    }

    #[test]
    fn trigger_trim_sustains_clamps_and_restarts_each_hold_at_half() {
        let mut mouse = Mouse::default();
        let b = parse(DEFAULT_BINDINGS_INI).unwrap();
        let at = Instant::now();
        let mut press = |ms, vks: &[u8]| {
            trigger_sample(&mut mouse, &b, at + Duration::from_millis(ms), true, vks)
        };
        assert_eq!(press(0, b"7890"), [0.0; 2]);
        assert_eq!(press(100, b"UO80"), [0.5; 2]);
        assert_eq!(press(200, b"UO89"), [0.625, 0.375]);
        assert_eq!(press(300, b"UO7890"), [0.625, 0.375]);
        assert_eq!(press(400, b"UO"), [0.625, 0.375]);
        assert_eq!(press(60000, b"UO89"), [0.75, 0.25]);
        assert_eq!(press(60100, b"O89"), [0.0, 0.125]);
        assert_eq!(press(60200, b"UO79"), [0.5, 0.0]);
        assert_eq!(press(60300, b"UO79"), [0.375, 0.0]);
        assert_eq!(press(60400, b"U70"), [0.25, 0.0]);
        assert_eq!(press(60500, b"UO70"), [0.125, 0.5]);
        for n in 1..=5 {
            assert_eq!(press(60500 + n * 100, b"UO70"), [0.0, (0.5 + n as f32 * 0.125).min(1.0)]);
        }
        assert_eq!(press(61100, b"UO"), [0.0, 1.0]);
        assert_eq!(press(61200, b"UO89"), [0.125, 0.875]);
        assert_eq!(press(61300, b"89"), [0.0; 2]);
    }

    #[test]
    fn manual_rpm_is_explicit_and_yields_to_clicks_after_driving() {
        let b = stock_bindings();
        for seat in [Seat::Driver, Seat::BoatDriver, Seat::AircraftPilot, Seat::Passenger] {
            let mut mouse = Mouse::default();
            let at = Instant::now();
            let mut press = |ms, vks: &[u8]| {
                // Even a stale pair signal must not automate a vehicle seat.
                let sample = pressure_sample(&mut mouse, &b, at + Duration::from_millis(ms), seat, true, true, vks);
                [sample.pad.left_trigger, sample.pad.right_trigger]
            };
            assert_eq!(press(0, b"UO80"), [0.0; 2]);
            if matches!(seat, Seat::Driver | Seat::BoatDriver) {
                assert_eq!(press(10, b"WUO"), [0.0, 1.0]);
                assert_eq!(press(20, b"SUO"), [1.0, 0.0]);
            }
            assert_eq!(press(100, &[0xA4, b'W', b'O']), [0.0, 0.5]);
            assert_eq!(press(200, &[0xA4, b'S', b'O', b'9']), [0.0, 0.375]);
            assert_eq!(press(300, &[0xA4, b'U', b'O', b'0']), [0.5, 0.5]);
            assert_eq!(press(400, &[0xA4, b'U', b'O', b'7', b'0']), [0.375, 0.625]);
            assert_eq!(press(500, &[0xA4, b'U', b'O', b'8', 1]), [0.5, 1.0]);
            assert_eq!(press(600, &[0xA4, b'U', b'O', 2]), [1.0, 0.625]);
            assert_eq!(press(700, b"UO"), [0.0; 2]);
            assert_eq!(press(800, &[0xA4, b'U']), [0.5, 0.0]);
        }
    }

    #[test]
    fn pressure_resets_between_routes_seats_and_blocked_contexts() {
        let b = stock_bindings();
        let mut mouse = Mouse::default();
        let at = Instant::now();
        let mut press = |ms, seat, paired, available| {
            let keys = &[0xA4, b'U', b'O', b'8', b'9'];
            let sample = pressure_sample(&mut mouse, &b, at + Duration::from_millis(ms), seat, paired, available, keys);
            [sample.pad.left_trigger, sample.pad.right_trigger]
        };
        assert_eq!(press(0, Seat::None, false, true), [0.5; 2]);
        assert_eq!(press(100, Seat::None, false, true), [0.625, 0.375]);
        assert_eq!(press(200, Seat::None, true, true), [0.5; 2]);
        assert_eq!(press(300, Seat::None, true, true), [0.625, 0.375]);
        assert_eq!(press(400, Seat::None, false, true), [0.5; 2]);
        assert_eq!(press(500, Seat::None, false, true), [0.625, 0.375]);
        assert_eq!(press(600, Seat::Driver, false, true), [0.5; 2]);
        assert_eq!(press(700, Seat::Driver, false, true), [0.625, 0.375]);
        assert_eq!(press(800, Seat::Passenger, false, true), [0.5; 2]);
        assert_eq!(press(900, Seat::Passenger, false, false), [0.0; 2]);
        assert_eq!(press(1000, Seat::None, true, false), [0.0; 2]);
        assert_eq!(press(1100, Seat::Passenger, false, true), [0.5; 2]);
    }

    #[test]
    fn adjusted_pressure_never_becomes_a_retained_digital_tap() {
        let b = stock_bindings();
        let at = Instant::now();
        for (seat, paired) in [(Seat::None, true), (Seat::None, false), (Seat::Driver, false)] {
            let mut mouse = Mouse::default();
            let mut taps = super::super::taps::Taps::default();
            let mut press = |ms, keys: &[u8]| {
                let s = pressure_sample(&mut mouse, &b, at + Duration::from_millis(ms), seat, paired, true, keys);
                let pad = taps.poll(s.pad, s.retain_taps, ms * 1000);
                [pad.left_trigger, pad.right_trigger]
            };
            assert_eq!(press(0, &[0xA4, b'U', b'O']), [0.5; 2]);
            assert_eq!(press(100, &[0xA4, b'U', b'O', b'8', b'0']), [0.625; 2]);
            assert_eq!(press(200, &[]), [0.0; 2]);
        }
    }

    #[test]
    fn light_triggers_leave_no_press_on_exit_or_focus_reset() {
        let mut mouse = Mouse::default();
        let b = stock_bindings();
        let at = Instant::now();
        assert_eq!(trigger_sample(&mut mouse, &b, at, true, &[b'U', b'O', 1]), [0.5; 2]);
        assert_eq!(trigger_sample(&mut mouse, &b, at, false, &[b'U', b'O', 1]), [0.0; 2]);
        assert_eq!(trigger_sample(&mut mouse, &b, at, false, b"UO"), [0.0; 2]);
        assert_eq!(trigger_sample(&mut mouse, &b, at, false, &[1]), [0.0, 1.0]);
        assert_eq!(trigger_sample(&mut mouse, &b, at, true, b"UO"), [0.5; 2]);
        // sample resets Mouse on focus loss, settings and window changes.
        mouse = Mouse::default();
        assert_eq!(trigger_sample(&mut mouse, &b, at, true, &[]), [0.0; 2]);
        assert_eq!(trigger_sample(&mut mouse, &b, at, false, &[2]), [1.0, 0.0]);
    }

    #[test]
    fn manual_light_triggers_require_the_stick_modifier_and_preserve_clicks() {
        let mut mouse = Mouse::default();
        let b = stock_bindings();
        let mut press = |vks: &[u8]| trigger_sample(&mut mouse, &b, Instant::now(), false, vks);
        assert_eq!(press(b"UO"), [0.0; 2]);
        assert_eq!(press(&[0xA4, b'U', b'O']), [0.5; 2]);
        assert_eq!(press(&[0xA5, b'O']), [0.0, 0.5]);
        assert_eq!(press(&[0xA4, b'U', 1]), [0.5, 1.0]);
        assert_eq!(press(&[0xA4, b'O', 1]), [0.0, 1.0]);
        assert_eq!(press(&[0xA4, 1, 2]), [1.0; 2]);
        assert_eq!(press(&[0xA4, 9, b'U']), [0.0; 2]);
        assert_eq!(press(&[0xA4, 13, b'O']), [0.0; 2]);
        assert_eq!(press(b"UO"), [0.0; 2]);
        let custom = parse("LT = Mouse2\nRT = Mouse1\nRightStickMouse = P").unwrap();
        assert_eq!(trigger_sample(&mut mouse, &custom, Instant::now(), false, b"PUO"), [0.5; 2]);
    }

    #[test]
    fn walk_key_and_scale_parse() {
        // Walk alone is not an action, so the default keys are still seeded.
        let b = parse("Walk = LAlt\nWalkScale = 0.5").unwrap();
        assert_eq!((b.walk, b.walk_scale), (0xA4, 0.5));
        assert_eq!(b.axes[5], [b'W']);
        let scale = |value: &str| parse(&format!("MoveUp = W\nWalkScale = {value}")).unwrap().walk_scale;
        assert_eq!(scale("40%"), 0.4);
        assert_eq!(scale("1.5"), 1.0);
        assert_eq!(scale("150%"), 1.0);
        assert_eq!(scale("0"), 0.1);
        assert_eq!(scale("-1"), 0.1);
        assert_eq!(scale("fast"), 0.3);
        assert_eq!(scale("NaN"), 0.3);
        assert_eq!(scale("inf%"), 0.3);
        assert_eq!(parse("MoveUp = W\nWalk = nonsense").unwrap().walk, 0);
        let stock = stock_bindings();
        assert_eq!((stock.walk, stock.walk_scale), (0, 0.3));
    }

    #[test]
    fn walk_hex_keys_preserve_live_layout_and_trigger_controls() {
        let legacy = UPSTREAM_BINDINGS_INI.replace("AutoPadLayout = 1\n", "");
        let load = |key: &str| parse_bindings(&format!("{legacy}\nWalk = {key}"), true).unwrap();
        let b = load("0xA4");
        assert!(b.auto_pad_layout);
        assert_eq!((b.walk, b.right_stick_mouse), (0xA4, 0xA5));
        let mut mouse = Mouse::default();
        let mut press = |keys: &[u8]| trigger_sample(&mut mouse, &b, Instant::now(), false, keys);
        assert_eq!(press(&[0xA4, b'O']), [0.0; 2]);
        assert_eq!(press(&[0xA5, b'O']), [0.0, 0.5]);

        let invalid = load("0x+A4");
        assert_eq!((invalid.walk, invalid.right_stick_mouse), (0, 0x12));
        assert_eq!(load("0x39").trigger_trim[1], [0, b'0']);
    }

    #[test]
    fn walk_takes_one_side_of_a_shared_stick_modifier() {
        // The stock RightStickMouse is the generic Alt.
        let pair = |file: &str| {
            let b = parse(file).unwrap();
            (b.walk, b.right_stick_mouse)
        };
        assert_eq!(pair("MoveUp = W\nWalk = LAlt"), (0xA4, 0xA5));
        assert_eq!(pair("MoveUp = W\nWalk = RAlt"), (0xA5, 0xA4));
        assert_eq!(pair("MoveUp = W\nWalk = LAlt\nRightStickMouse = RAlt"), (0xA4, 0xA5));
        assert_eq!(pair("MoveUp = W\nWalk = Alt"), (0, 0x12));
        assert_eq!(pair("MoveUp = W\nWalk = P\nRightStickMouse = P"), (0, b'P'));
        // The light triggers yield their keys to Walk.
        assert_eq!(parse("MoveUp = W\nRT = Mouse1\nWalk = O").unwrap().light_triggers[1], 0);
    }

    #[test]
    fn walk_scales_the_left_stick_only_in_plain_foot_gameplay() {
        let mut b = stock_bindings();
        b.walk = 0xA4;
        b.walk_scale = 0.5;
        let full = PadState { left_x: 0.6, left_y: 0.8, ..PadState::default() };
        let stick = |foot, context, rs_mouse, held| {
            let mut pad = full;
            walk_stick(&mut pad, &b, foot, context, rs_mouse, held);
            (pad.left_x, pad.left_y)
        };
        assert_eq!(stick(true, StickContext::Idle, false, true), (0.3, 0.4));
        assert_eq!(stick(true, StickContext::Inferred, false, true), (0.3, 0.4));
        assert_eq!(stick(true, StickContext::Idle, false, false), (0.6, 0.8));
        assert_eq!(stick(false, StickContext::Idle, false, true), (0.6, 0.8));
        assert_eq!(stick(true, StickContext::Minigame, false, true), (0.6, 0.8));
        assert_eq!(stick(true, StickContext::Radio, false, true), (0.6, 0.8));
        assert_eq!(stick(true, StickContext::Idle, true, true), (0.6, 0.8));
    }

    #[test]
    fn pressure_respects_generic_and_sided_ctrl_stick_modifiers() {
        for (binding, key) in [("Ctrl", 0xA2), ("Ctrl", 0xA3), ("LCtrl", 0xA2), ("RCtrl", 0xA3)] {
            let b = parse(&format!("LT = Mouse2\nRT = Mouse1\nRightStickMouse = {binding}")).unwrap();
            let mut mouse = Mouse::default();
            for seat in [Seat::None, Seat::Driver] {
                let mut press = |vk| {
                    pressure_sample(&mut mouse, &b, Instant::now(), seat, false, true, &[vk, b'O']).pad.right_trigger
                };
                assert_eq!(press(key), 0.5);
                if binding != "Ctrl" {
                    assert_eq!(press(key ^ 1), 0.0);
                }
            }
        }
    }

    #[test]
    fn shortcuts_block_pressure_without_changing_manual_stick_semantics() {
        let b = stock_bindings();
        let at = Instant::now();
        for paired in [false, true] {
            for shortcut in [0xA2, 0xA3, 0x09, 0x0D] {
                let mut mouse = Mouse::default();
                let mut press = |ms, vks: &[u8]| {
                    trigger_sample(&mut mouse, &b, at + Duration::from_millis(ms), paired, vks)
                };
                assert_eq!(press(0, &[0xA4, b'U', b'O']), [0.5; 2]);
                assert_eq!(press(100, &[0xA4, b'U', b'O', b'8', b'9']), [0.625, 0.375]);
                assert_eq!(press(200, &[0xA4, shortcut, b'U', b'O', b'8', b'9']), [0.0; 2]);
                assert_eq!(press(300, &[0xA4, b'U', b'O']), [0.5; 2]);
            }
        }
        let disabled = parse("LT = Mouse2\nRT = Mouse1\nRightStickMouse = none").unwrap();
        let mut mouse = Mouse::default();
        assert_eq!(trigger_sample(&mut mouse, &disabled, at, false, &[0xA4, b'U', b'O']), [0.0; 2]);
        assert_eq!(trigger_sample(&mut mouse, &disabled, at, true, b"UO"), [0.5; 2]);
    }

    #[test]
    fn trigger_trim_yields_per_direction_and_ignores_numpad_keys() {
        let b = parse("LT = Mouse2\nRT = Mouse1\nA = 7\nHorn = 0\nRightStickMouse = P").unwrap();
        let mut mouse = Mouse::default();
        let at = Instant::now();
        let mut press = |ms, vks: &[u8]| {
            pressure_sample(&mut mouse, &b, at + Duration::from_millis(ms), Seat::None, false, true, vks).pad
        };
        let _ = press(0, b"PUO");
        let p = press(100, b"PUO70");
        assert_eq!((p.left_trigger, p.right_trigger, p.buttons), (0.5, 0.5, A));
        let p = press(200, b"PUO89");
        assert_eq!((p.left_trigger, p.right_trigger), (0.625, 0.375));
        let p = press(300, &[b'P', b'U', b'O', 0x68, 0x69]);
        assert_eq!((p.left_trigger, p.right_trigger), (0.625, 0.375));

        let b = parse("LT = Mouse2\nRT = Mouse1\nMoveLeft = 8\nQuickThrow = 9\nFocus = 7\nAircraftGear = 0").unwrap();
        assert_eq!(b.trigger_trim, [[0; 2]; 2]);
        let b = parse("LT = none\nRT = Mouse1\nRightStickMouse = 9").unwrap();
        assert_eq!(b.trigger_trim, [[0, 0], [0, b'0']]);
        let b = parse("LT = Mouse2\nRT = none\nSprint = 8").unwrap();
        assert_eq!(b.trigger_trim, [[b'7', 0], [0, 0]]);
    }

    #[test]
    fn light_triggers_yield_to_bindings_and_disabled_axes_per_side() {
        for assignment in [
            "A = Enter, U", "LookLeft = U", "Sprint = U", "Focus = U", "Horn = U",
            "RightStickMouse = U", "AircraftPitchBack = U", "QuickThrow = U", "RT = U",
        ] {
            let b = parse(&format!("LT = Mouse2\nRT = Mouse1\n{assignment}")).unwrap();
            assert_eq!(b.light_triggers, [0, b'O'], "{assignment}");
        }
        let b = parse("LT = Mouse2\nRT = Mouse1\nX = O").unwrap();
        assert_eq!(b.light_triggers, [b'U', 0]);
        assert_eq!(parse("LT = none\nRT = Mouse1").unwrap().light_triggers, [0, b'O']);
        assert_eq!(parse("LT = Mouse2\nRT = none").unwrap().light_triggers, [b'U', 0]);
    }

    #[test]
    fn leaving_the_drill_suppresses_only_a_trigger_held_across_the_transition() {
        let mut analog = AnalogTriggers::default();
        let at = Instant::now();
        let b = stock_bindings();
        analog.step(at, TriggerMode::Scripted, [false, true], [None; 2]);
        let mut press = |held: [bool; 2]| {
            analog.step(at, TriggerMode::Off, held, [None; 2]);
            let foot = GameplayControls { blocked_triggers: analog.held_over, ..Default::default() };
            let pad = eval_pad(
                &b, |vk| (vk == 2 && held[0]) || (vk == 1 && held[1]), &[], Seat::None, false, false,
                UiMode::None, PadState::default(), 0, [0.0; 2], foot,
            );
            (pad.left_trigger, pad.right_trigger)
        };
        assert_eq!(press([true, true]), (1.0, 0.0));
        assert_eq!(press([false, false]), (0.0, 0.0));
        assert_eq!(press([false, true]), (0.0, 1.0));
    }

    #[test]
    fn mouse_press_between_polls_reaches_both_consumers_once() {
        let buttons = MouseButtons::default();
        buttons.note(2, true, 0);
        buttons.note(2, false, 1);
        for reader in [PAD_PRESS, AIM_PRESS] {
            assert_eq!(buttons.take(reader, 2), 1 << 2);
            assert_eq!(buttons.take(reader, 2), 0);
        }
        buttons.note(2, true, 0);
        for reader in [AIM_PRESS, PAD_PRESS, PAD_PRESS, AIM_PRESS] {
            assert_eq!(buttons.take(reader, 2), 1 << 2);
        }
        buttons.note(2, false, 1);
        assert_eq!(buttons.take(PAD_PRESS, 2), 0);
    }

    #[test]
    fn a_release_the_window_missed_does_not_hold_the_button() {
        let buttons = MouseButtons::default();
        let bindings = stock_bindings();
        let mut taps = super::super::taps::Taps::default();
        let mut triggers = |physical, now, real_lt| {
            let mask = buttons.poll_pad(physical, now);
            let pad = eval_pad(
                &bindings, |vk| is_mouse_button(vk) && mask & (1 << vk) != 0, &[], Seat::None, false, false,
                UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default(),
            );
            let host = PadState { left_trigger: real_lt, ..PadState::default() };
            let pad = super::super::with_keys(host, &taps.poll(pad, true, now));
            taps.read(pad);
            (pad.left_trigger, pad.right_trigger)
        };
        let (left, right) = (1 << 1, 1 << 2);
        buttons.note(2, true, 0);
        buttons.note(1, true, 0);
        assert_eq!(triggers(left | right, 1, 0.25), (1.0, 1.0));
        assert_eq!(buttons.take(AIM_PRESS, 1), left | right);

        // No WM_RBUTTONUP. LT follows the physical pad again while Mouse1 holds RT.
        assert_eq!(triggers(left, 2, 0.25), (0.25, 1.0));
        assert_eq!(buttons.take(AIM_PRESS, 2), left);
        assert_eq!(triggers(left, TAP_KEEP_US + 1, 0.0), (0.0, 1.0));
        assert_eq!(buttons.take(AIM_PRESS, TAP_KEEP_US + 1), left);
        assert_eq!(triggers(0, TAP_KEEP_US + 2, 0.0), (0.0, 0.0));
        assert_eq!(buttons.take(AIM_PRESS, TAP_KEEP_US + 2), 0);
    }

    #[test]
    fn refocus_between_polls_discards_unread_digital_lt_before_pad_merge() {
        use super::super::{
            GAMEPAD_KIND, Hub, PAD, S_OK, Value, current_reading, gamepad_state, host, reading_release, with_keys,
        };

        // Threadless hub. Poll the mapped mouse independently of the title's reads.
        let hub = Hub::new(Box::new(host::Host::default()));
        let buttons = MouseButtons::default();
        let mut mouse = Mouse::default();
        let b = stock_bindings();
        let at = Instant::now();
        let mut poll = |ms: u64, physical| {
            let now = ms * 1000;
            let mut state = hub.state();
            mouse.sync_window(1, &buttons, &mut state.taps);
            let mask = buttons.poll_pad(physical, now);
            let keys: &[u8] = if mask & (1 << 2) != 0 { &[2] } else { &[] };
            let time = at + Duration::from_millis(ms);
            let s = pressure_sample(&mut mouse, &b, time, Seat::None, false, true, keys);
            let typed = state.taps.poll(s.pad, s.retain_taps, now);
            let physical_pad = PadState { left_trigger: 0.25, ..PadState::default() };
            let merged = with_keys(physical_pad, &typed);
            state.update(&hub.devices, PAD, Some(Value::Pad(merged)), now, &mut Vec::new());
            merged.left_trigger
        };
        let read_lt = || {
            let mut out = std::ptr::null();
            assert_eq!(current_reading(&hub.object, GAMEPAD_KIND, &hub.devices[PAD], &mut out), S_OK);
            let mut pad = PadState::default();
            assert!(gamepad_state(out.cast(), &mut pad));
            reading_release(out.cast());
            pad.left_trigger
        };

        // Release outside the window and return to the same HWND before the next poll.
        buttons.note(2, true, 0);
        assert_eq!(poll(0, 1 << 2), 1.0); // Sampled, still unread by the title.
        buttons.lose_focus();
        poll(8, 0);
        assert_eq!(read_lt(), 0.25);

        // With uninterrupted focus the same unread click survives until one read.
        buttons.note(2, true, 16_000);
        poll(16, 1 << 2);
        buttons.note(2, false, 17_000);
        poll(24, 0);
        assert_eq!(read_lt(), 1.0);
        poll(32, 0);
        assert_eq!(read_lt(), 0.25);

        // A fresh click on return must be retained even on the reset poll.
        buttons.lose_focus();
        buttons.note(2, true, 34_000);
        buttons.note(2, false, 35_000);
        poll(40, 0);
        poll(48, 0);
        assert_eq!(read_lt(), 1.0);
        poll(56, 0);
        assert_eq!(read_lt(), 0.25);
    }

    #[test]
    fn refocus_between_polls_discards_scripted_pressure_before_pad_merge() {
        let buttons = MouseButtons::default();
        let mut mouse = Mouse::default();
        let mut taps = Taps::default();
        let b = stock_bindings();
        let at = Instant::now();
        let mut poll = |ms, physical| {
            mouse.sync_window(1, &buttons, &mut taps);
            let mask = buttons.poll_pad(physical, ms * 1000);
            let keys: &[u8] = if mask & (1 << 2) != 0 { &[2] } else { &[] };
            let now = at + Duration::from_millis(ms);
            let s = pressure_sample(&mut mouse, &b, now, Seat::None, true, true, keys);
            let host = PadState { left_trigger: 0.25, ..PadState::default() };
            super::super::with_keys(host, &s.pad).left_trigger
        };
        buttons.note(2, true, 0);
        for ms in (0..1300).step_by(100) {
            poll(ms, 1 << 2);
        }
        assert_eq!(poll(1300, 1 << 2), 1.0);
        // No background poll, no WM_RBUTTONUP, same foreground window.
        buttons.lose_focus();
        assert_eq!(poll(1308, 0), 0.25);
        assert_eq!(buttons.take(AIM_PRESS, 1_308_000), 0);
        buttons.note(2, true, 1_309_000);
        assert!((poll(1408, 1 << 2) - 0.08).abs() < 1e-6);
    }

    #[test]
    fn scripted_mouse_release_decays_and_hands_back_each_trigger() {
        use larp_core::pad::PadControl;
        for (lt, binding) in [(2, "Mouse2"), (5, "Mouse4")] {
            let b = parse(&format!(
                "NativeAim = 1\nNativeActions = 1\nKeyboardDriving = 1\nLT = {binding}\nRT = Mouse1"
            )).unwrap();
            assert!(bound_keys_of(&b).contains(&(PadControl::LeftTrigger, vec![lt])));
            for missed_up in [false, true] {
                let buttons = MouseButtons::default();
                let mut mouse = Mouse::default();
                let mut taps = super::super::taps::Taps::default();
                let at = Instant::now();
                let mut poll = |ms, physical, scripted| {
                    let mask = buttons.poll_pad(physical, ms * 1000);
                    let keys: Vec<_> = [lt, 1].into_iter()
                        .filter(|vk| mask & (1 << *vk) != 0)
                        .collect();
                    let now = at + Duration::from_millis(ms);
                    let s = pressure_sample(&mut mouse, &b, now, Seat::None, scripted, true, &keys);
                    let typed = taps.poll(s.pad, s.retain_taps, ms * 1000);
                    let host = PadState { left_trigger: 0.25, ..PadState::default() };
                    let pad = super::super::with_keys(host, &typed);
                    taps.read(pad);
                    (pad.left_trigger, pad.right_trigger)
                };
                let both = (1 << lt) | (1 << 1);
                buttons.note(lt, true, 0);
                buttons.note(1, true, 0);
                for ms in (0..1300).step_by(100) {
                    poll(ms, both, true);
                }
                assert_eq!(poll(1300, both, true), (1.0, 1.0));
                if !missed_up {
                    buttons.note(lt, false, 1_301_000);
                }
                let (left, right) = poll(1400, 1 << 1, true);
                assert!((left - 0.94).abs() < 1e-6);
                assert_eq!(right, 1.0);
                for ms in (1500..3000).step_by(100) {
                    poll(ms, 1 << 1, true);
                }
                assert_eq!(poll(3000, 1 << 1, true), (0.25, 1.0));
                // The drill ends while RT is held. Only a new press may fire.
                assert_eq!(poll(3008, 1 << 1, false), (0.25, 0.0));
                assert_eq!(poll(3016, 0, false), (0.25, 0.0));
                buttons.note(1, true, 3_017_000);
                assert_eq!(poll(3024, 1 << 1, false), (0.25, 1.0));
            }
        }
    }

    #[test]
    fn omega_prompt_routes_follow_the_keys_that_press_each_button() {
        use larp_game::prompts::RouteCaps;
        let none = RouteCaps::default();
        assert_eq!(route_caps(RouteState::default()), none);
        // On foot: Shift is sprint only, so A keeps its own key's cap.
        let foot = RouteState { on_foot: true, sprint_on_a: true, ..Default::default() };
        assert_eq!(route_caps(foot), none);
        assert_eq!(route_caps(RouteState { menu_accept: true, ..foot }), none);
        assert_eq!(route_caps(RouteState { context_x: true, ..foot }), none.with(SOURCE_X, ROUTE_X), "no grab: F stays interact");
        assert_eq!(route_caps(RouteState { context_x: true, choke: true, ..foot }), none.with(SOURCE_X, ROUTE_F).with(SOURCE_Y, ROUTE_BLANK), "grab held: F chokes");
        // Default 1/3: the left stick click (where the A line goes) shows the sprint key,
        // and while grabbing the jump button (A there) shows F.
        let one_three = PadLayout::with_routes(&[(6, 10), (10, 5), (5, 7), (7, 6)]);
        let routed = RouteState { routed_foot: true, layout: one_three, sprint_key: true, ..Default::default() };
        assert_eq!(route_caps(routed), none.with(10, ROUTE_SPRINT));
        assert_eq!(route_caps(RouteState { context_x: true, ..routed }), none.with(10, ROUTE_SPRINT), "R shows on the melee button");
        assert_eq!(route_caps(RouteState { choke: true, ..routed }), none.with(10, ROUTE_SPRINT).with(SOURCE_A, ROUTE_F).with(SOURCE_Y, ROUTE_BLANK));
        // A contextual X prompt off foot says nothing.
        assert_eq!(route_caps(RouteState { context_x: true, ..Default::default() }), none);
        // Focused on someone: R greets (A) and pets (Y), F is X, E is B.
        let dialogue = RouteState { dialogue: true, ..foot };
        assert_eq!(
            route_caps(dialogue),
            none.with(SOURCE_A, ROUTE_R).with(SOURCE_Y, ROUTE_X).with(SOURCE_X, ROUTE_F).with(SOURCE_B, ROUTE_E),
        );
        // The open wheel: A and D switch categories (LT/RT), R is RB.
        assert_eq!(
            route_caps(RouteState { equipment_wheel: true, ..dialogue }),
            none.with(SOURCE_LT, ROUTE_LEFT).with(SOURCE_RT, ROUTE_RIGHT).with(SOURCE_RB, ROUTE_R).with(SOURCE_B, ROUTE_BACK),
        );
        // With the wheel keys, its X prompt shows the X key.
        assert_eq!(
            route_caps(RouteState { equipment_wheel: true, wheel_keys: true, ..dialogue }),
            none.with(SOURCE_LT, ROUTE_LEFT).with(SOURCE_RT, ROUTE_RIGHT).with(SOURCE_RB, ROUTE_R).with(SOURCE_B, ROUTE_BACK)
                .with(SOURCE_X, ROUTE_X),
        );
        assert_eq!(route_caps(RouteState { drive_x: true, ..Default::default() }), none.with(SOURCE_X, ROUTE_X));

        let b = parse(
            "MoveUp = W\nMoveDown = S\nMoveLeft = A\nMoveRight = D\n\
             A = Enter\nB = R, Backspace\nX = Space\nY = F\nLS = Ctrl, C\n\
             Sprint = Shift\nSprintMode = holda\n",
        )
        .expect("Omega layout parses");
        let keys = route_keys_of(&b);
        assert_eq!(keys[ROUTE_SPRINT], Some(0x10));
        assert_eq!(keys[ROUTE_LEFT], Some(b'A'));
        assert_eq!(keys[ROUTE_RIGHT], Some(b'D'));
        assert_eq!(keys[ROUTE_X], Some(b'X'));
    }

    /// Omega: every on-foot prompt names a key that presses its button. For each pad
    /// button a prompt can show on foot, in Classic and Default 1/3, plain, with a
    /// contextual X action offered and while grabbing (left click held unarmed), take
    /// the key its cap shows (a route's key, else the line the layout sends there) and
    /// press it alone with the native jump and crouch bound, as in the game. The button
    /// must be pressed, unless the key reaches every action on it natively (listed).
    #[test]
    fn every_on_foot_prompt_names_a_key_that_presses_its_button() {
        let b = parse(DEFAULT_BINDINGS_INI).unwrap();
        let routes = route_keys_of(&b);
        let sprint = routes[ROUTE_SPRINT].expect("a sprint key");
        let one_three = PadLayout::with_routes(&[(6, 10), (10, 5), (5, 7), (7, 6)]);
        let name = |vk: u8| larp_game::prompts::key_has_label(vk).then(|| format!("{vk:#04x}"));
        TEST_NATIVE_BOUND.with(|n| n.set(true));
        // Y, B, A, X, LB, LS, RB, RS: the buttons with on-foot key caps.
        for source in [4u8, 5, 6, 7, 8, 10, 11, 13] {
            for layout in [PadLayout::default(), one_three] {
                let routed = layout != PadLayout::default();
                for (context_x, choke, menu_accept) in
                    [(false, false, false), (true, false, false), (false, true, false), (false, false, true)]
                {
                    let state = RouteState {
                        on_foot: !routed, routed_foot: routed, layout, sprint_key: true,
                        context_x, choke, menu_accept,
                        back_menu: back_menu_caps(false, menu_accept, routed),
                        ..Default::default()
                    };
                    let caps = route_caps(state);
                    let line = foot_caps(layout).foot_label(source).unwrap_or(source);
                    let key = match caps.slot(source) {
                        Some(slot) => routes[slot].expect("route key"),
                        None => b.buttons.iter()
                            .filter(|&&(vk, bit)| bit == PAD_SOURCES[usize::from(line)] && name(vk).is_some())
                            .map(|&(vk, _)| vk).next().expect("a key on the line"),
                    };
                    if key == larp_game::prompts::BLANK_KEY {
                        continue; // a blank cap names no key
                    }
                    let what = format!("source {source} routed {routed} context_x {context_x} choke {choke} accept {menu_accept} key {key:#04x}");
                    // Keys that reach the button's actions natively, not through the pad.
                    let native = key == sprint && caps.slot(source) == Some(ROUTE_SPRINT)
                        || !routed && source == SOURCE_A && key == 0x0d // pad A extras take Enter
                        || !routed && source == SOURCE_X && key == 0x20 // native jump; X shows when offered
                        || !routed && source == 10 && key == b'C' // native crouch
                        || key == b'X' && caps.slot(source) == Some(ROUTE_X); // contextual X slot
                    let keys = [ks(key)];
                    let f_choke = choke && key == b'F';
                    let mut pad = eval_pad(
                        &b, |vk| key_held(&keys, vk) && !(f_choke && vk == b'F'), &keys, Seat::None, false, false,
                        UiMode::None, PadState::default(), 0, [0.0; 2],
                        GameplayControls { layout, ..Default::default() },
                    );
                    if f_choke {
                        pad.buttons |= choke_buttons(layout);
                    }
                    assert!(native || pad.buttons & PAD_SOURCES[usize::from(source)] != 0, "{what}: pressed {:#x}", pad.buttons);
                }
            }
        }
        // Default 1/3 specifics: C crouches (B) and never punches (X); R punches; F is Y
        // without the grab and the jump button (A, the choke) with it; Space is A in full.
        let press = |vk: u8| {
            let keys = [ks(vk)];
            eval_pad(&b, |k| key_held(&keys, k), &keys, Seat::None, false, false, UiMode::None,
                PadState::default(), 0, [0.0; 2], GameplayControls { layout: one_three, ..Default::default() }).buttons
        };
        assert_eq!(press(b'C') & (B | X), B, "C is the crouch button only");
        assert_eq!(press(0x08) & (B | X), B, "Backspace is B (Back), not the melee button");
        // Aiming a throwable (accept context up): Plant (B) shows C, not Backspace.
        assert!(!back_menu_caps(false, true, true));
        assert!(back_menu_caps(true, false, true) && back_menu_caps(false, true, false));
        assert_eq!(press(b'R') & X, X, "R is the melee button");
        assert_eq!(press(b'F'), Y, "F picks up without the grab");
        assert_eq!(choke_buttons(one_three), A, "F with the grab is the jump button");
        assert_eq!(choke_buttons(PadLayout::default()), X, "Classic: X is the jump button");
        assert_eq!(press(0x20) & A, A, "Space presses the jump button, block and A prompts too");
        // In menus C stays a Back key (the B line, unrouted).
        let keys = [ks(b'C')];
        let menu = eval_pad(&b, |k| key_held(&keys, k), &keys, Seat::None, false, false, UiMode::Menu,
            PadState::default(), 0, [0.0; 2], GameplayControls { layout: one_three, ..Default::default() });
        assert_eq!(menu.buttons & B, B);
        TEST_NATIVE_BOUND.with(|n| n.set(false));
    }

    /// Omega: every pause-map prompt names a key that presses its button there: Select (A)
    /// Enter, Exit (B) Backspace, Add marker (X) Space, Y, LB/RB, Recenter (left stick click)
    /// C and 2D view (right stick click) Caps Lock. No prompt is left without a key cap, and
    /// a key never also presses another map button (C used to leave the map as B too).
    #[test]
    fn every_map_prompt_names_a_key_that_presses_its_button() {
        let b = parse(DEFAULT_BINDINGS_INI).unwrap();
        let routes = route_keys_of(&b);
        let name = |vk: u8| larp_game::prompts::key_has_label(vk);
        let caps = route_caps(RouteState { back_menu: back_menu_caps(true, false, false), map: true, ..Default::default() });
        // Y, B, A, X, LB, LS, RB, RS: the map's buttons.
        for source in [4u8, 5, 6, 7, 8, 10, 11, 13] {
            let key = match caps.slot(source) {
                Some(slot) => routes[slot].expect("route key"),
                None => b.buttons.iter()
                    .filter(|&&(vk, bit)| bit == PAD_SOURCES[usize::from(source)] && name(vk) && !is_mouse_button(vk))
                    .map(|&(vk, _)| vk).next()
                    .unwrap_or_else(|| panic!("source {source}: no keyboard key, its prompt shows no cap")),
            };
            assert!(name(key) && key != larp_game::prompts::BLANK_KEY, "source {source}: key {key:#04x} has a cap");
            let keys = [ks(key)];
            let pad = eval_pad(&b, |vk| key_held(&keys, vk), &keys, Seat::None, false, false, UiMode::Map,
                PadState::default(), 0, [0.0; 2], GameplayControls::default());
            let want = PAD_SOURCES[usize::from(source)];
            assert_eq!(pad.buttons & (A | B | X | Y | LEFT_STICK | RIGHT_STICK), want & (A | B | X | Y | LEFT_STICK | RIGHT_STICK),
                "source {source} key {key:#04x}: pressed {:#x}", pad.buttons);
            assert!(pad.buttons & want != 0, "source {source} key {key:#04x}");
        }
        assert_eq!(caps.slot(SOURCE_RS), Some(ROUTE_FOCUS), "2D view shows Caps Lock");
        assert_eq!(caps.slot(SOURCE_B), Some(ROUTE_BACK), "Exit shows Backspace");
        // Outside the map Caps Lock is Focus (both clicks) and C is still Back in menus.
        let press = |vk: u8, ui| {
            let keys = [ks(vk)];
            eval_pad(&b, |k| key_held(&keys, k), &keys, Seat::None, false, false, ui,
                PadState::default(), 0, [0.0; 2], GameplayControls::default()).buttons
        };
        assert_eq!(press(0x14, UiMode::Menu) & RIGHT_STICK, 0);
        assert_eq!(press(b'C', UiMode::Menu) & B, B);
    }

    /// Omega: every photo-mode prompt names a key that presses its button there (the mouse
    /// is captured, its buttons are the bindings'): Zoom (LT, RT) the mouse buttons, Hide UI
    /// (Y) F, Reset camera (left stick click) C, Restore default (X) Space, Save photo (A)
    /// Enter, Back (B) Backspace. C does not also press Back there.
    #[test]
    fn every_photo_mode_prompt_names_a_key_that_presses_its_button() {
        let b = parse(DEFAULT_BINDINGS_INI).unwrap();
        let routes = route_keys_of(&b);
        let caps = route_caps(RouteState { back_menu: back_menu_caps(true, false, false), ..Default::default() });
        let photo = GameplayControls { photo: true, ..Default::default() };
        let buttons = A | B | X | Y | LEFT_STICK | RIGHT_STICK;
        for source in [4u8, 5, 6, 7, 9, 10, 12] {
            let key = match caps.slot(source) {
                Some(slot) => routes[slot].expect("route key"),
                None => b.buttons.iter()
                    .filter(|&&(vk, bit)| bit == PAD_SOURCES[usize::from(source)] && larp_game::prompts::key_has_label(vk))
                    .map(|&(vk, _)| vk).next()
                    .or_else(|| match source { 9 => b.axes[0].first().copied(), 12 => b.axes[1].first().copied(), _ => None })
                    .unwrap_or_else(|| panic!("source {source}: no key")),
            };
            let keys = [ks(key)];
            let pad = eval_pad(&b, |vk| key_held(&keys, vk), &keys, Seat::None, false, false, UiMode::Menu,
                PadState::default(), 0, [0.0; 2], photo);
            let what = format!("source {source} key {key:#04x}: {pad:?}");
            match source {
                9 => assert!(pad.left_trigger > 0.0 && pad.buttons & buttons == 0, "{what}"),
                12 => assert!(pad.right_trigger > 0.0 && pad.buttons & buttons == 0, "{what}"),
                _ => assert_eq!(pad.buttons & buttons, PAD_SOURCES[usize::from(source)], "{what}"),
            }
        }
        // The captured mouse turns the camera through the right stick.
        let pad = eval_pad(&b, |_| false, &[], Seat::None, false, false, UiMode::Menu, PadState::default(), 0, [0.5, -0.25], photo);
        assert_eq!((pad.right_x, pad.right_y), (0.5, -0.25));
    }

    /// Omega: every driving prompt names a key that does its control. For each control
    /// the driving key caps name (`driving_keys_of`), its first key, pressed alone in a car
    /// and in a boat, moves that control (a bulldozer's arm and a bike's lean are the left
    /// stick's up and down: Shift and Ctrl, not W and S).
    #[test]
    fn every_driving_prompt_names_a_key_that_does_its_control() {
        use larp_core::pad::PadControl as C;
        let b = parse(DEFAULT_BINDINGS_INI).unwrap();
        // The poll reports Shift and Ctrl by side.
        let side = |vk: u8| match vk { 0x10 => 0xA0, 0x11 => 0xA2, 0x12 => 0xA4, other => other };
        for seat in [Seat::Driver, Seat::BoatDriver] {
            for (control, keys) in driving_keys_of(&b) {
                let Some(&key) = keys.iter().find(|&&vk| larp_game::prompts::key_has_label(vk)) else { continue };
                if seat == Seat::BoatDriver && control == C::A {
                    continue; // boats have no handbrake
                }
                let held = [ks(side(key))];
                let pad = eval_pad(&b, |vk| key_held(&held, vk), &held, seat, false, false, UiMode::None,
                    PadState::default(), 0, [0.0; 2], GameplayControls::default());
                let what = format!("{seat:?} {control:?} key {key:#04x}: {pad:?}");
                let done = match control {
                    C::LeftStickUp => pad.left_y > 0.0,
                    C::LeftStickDown => pad.left_y < 0.0,
                    C::LeftTrigger => pad.left_trigger > 0.0,
                    C::RightTrigger => pad.right_trigger > 0.0,
                    C::LeftStick => pad.buttons & LEFT_STICK != 0,
                    C::A => pad.buttons & A != 0,
                    C::X => pad.buttons & X != 0,
                    C::B => pad.buttons & B != 0,
                    C::RightShoulder => pad.buttons & RIGHT_SHOULDER != 0,
                    c if c == larp_game::prompts::LITERAL_A_SLOT => pad.buttons & A != 0,
                    other => panic!("no check for {other:?}"),
                };
                assert!(done, "{what}");
            }
        }
        let keys = driving_keys_of(&b);
        assert!(keys.contains(&(C::LeftStickUp, vec![0x10])) && keys.contains(&(C::LeftStickDown, vec![0x11])));
        // The crouch key (C, on the LS line) never honks: only the horn key does.
        for seat in [Seat::Driver, Seat::BoatDriver] {
            for (vk, honks) in [(b'C', false), (b'E', true)] {
                let held = [ks(vk)];
                let pad = eval_pad(&b, |k| key_held(&held, k), &held, seat, false, false, UiMode::None,
                    PadState::default(), 0, [0.0; 2], GameplayControls::default());
                assert_eq!(pad.buttons & LEFT_STICK != 0, honks, "{seat:?} key {vk:#04x}");
            }
        }
    }

    /// Omega: the weapon wheel, menus and phone, and a passenger seat: each button prompt's
    /// key presses that button there (the wheel's B shows Backspace, R is RB there).
    #[test]
    fn every_wheel_menu_and_passenger_prompt_names_a_key_that_presses_its_button() {
        let b = parse(DEFAULT_BINDINGS_INI).unwrap();
        let routes = route_keys_of(&b);
        let buttons = A | B | X | Y | LEFT_SHOULDER | RIGHT_SHOULDER;
        TEST_NATIVE_BOUND.with(|n| n.set(true));
        // (name, route state, seat, wheel open, ui)
        let contexts = [
            ("wheel", RouteState { equipment_wheel: true, wheel_keys: true, ..Default::default() }, Seat::None, true, UiMode::None),
            ("menu", RouteState { back_menu: back_menu_caps(true, false, false), ..Default::default() }, Seat::None, false, UiMode::Menu),
            ("phone", RouteState { back_menu: back_menu_caps(false, true, false), menu_accept: true, ..Default::default() }, Seat::None, false, UiMode::None),
            ("passenger", RouteState::default(), Seat::Passenger, false, UiMode::None),
        ];
        for (name, state, seat, wheel, ui) in contexts {
            let caps = route_caps(state);
            for source in [4u8, 5, 6, 7, 8, 11] {
                let key = match caps.slot(source) {
                    Some(slot) => routes[slot].expect("route key"),
                    None => b.buttons.iter()
                        .filter(|&&(vk, bit)| bit == PAD_SOURCES[usize::from(source)] && larp_game::prompts::key_has_label(vk) && !is_mouse_button(vk))
                        .map(|&(vk, _)| vk).next()
                        .unwrap_or_else(|| panic!("{name} source {source}: no key")),
                };
                let held = [ks(key)];
                let pad = eval_pad(&b, |vk| key_held(&held, vk), &held, seat, false, wheel, ui,
                    PadState::default(), 0, [0.0; 2], GameplayControls::default());
                let want = PAD_SOURCES[usize::from(source)];
                // A phone's Enter is the title's own accept (native), not the pad.
                let native = name == "phone" && (source == SOURCE_A || source == SOURCE_X); // menu accept gates the native jump there (not modelled)
                assert!(native || pad.buttons & want != 0, "{name} source {source} key {key:#04x}: pressed {:#x}", pad.buttons);
                assert!(native || pad.buttons & buttons & !want == 0, "{name} source {source} key {key:#04x} also pressed {:#x}", pad.buttons);
            }
        }
        TEST_NATIVE_BOUND.with(|n| n.set(false));
    }

    /// Omega: the game's menu accept stays live in ordinary play (`OMEGA_FOOT_KEYS_UNGATED`), so
    /// it must not change Focus: Caps Lock still presses both stick clicks, never the right alone.
    #[test]
    fn caps_lock_focus_clicks_both_sticks_while_menu_accept_is_live() {
        let b = parse(DEFAULT_BINDINGS_INI).unwrap();
        TEST_MENU_ACCEPT.with(|n| n.set(true));
        let held = [ks(0x14)];
        let pad = eval_pad(&b, |k| key_held(&held, k), &held, Seat::None, false, false, UiMode::None,
            PadState::default(), 0, [0.0; 2], GameplayControls::default());
        TEST_MENU_ACCEPT.with(|n| n.set(false));
        assert_eq!(pad.buttons & (LEFT_STICK | RIGHT_STICK), LEFT_STICK | RIGHT_STICK, "{:#x}", pad.buttons);
    }

    #[test]
    fn partner_menu_keeps_dpad_right_and_rb_independent_of_detonate() {
        let b = parse(DEFAULT_BINDINGS_INI).unwrap();
        let press = |keys: &[u8]| {
            let held: Vec<_> = keys.iter().copied().map(ks).collect();
            eval_pad(&b, |vk| key_held(&held, vk), &held, Seat::None, false, false, UiMode::None,
                PadState::default(), 0, [0.0; 2], GameplayControls::default()).buttons
        };
        assert_eq!(b.native_actions.quick_throw, b'G');
        assert_eq!(press(b"G"), 0);
        assert_eq!(press(&[0x27]), RIGHT);
        assert_eq!(press(b"T"), RIGHT);
        assert_eq!(press(&[0x27, b'Q']), RIGHT | RIGHT_SHOULDER);
        assert_eq!(press(&[0x27, b'Q', b'G']), RIGHT | RIGHT_SHOULDER);
        assert_eq!(route_caps(RouteState::default()).slot(1), None);
    }

    /// Omega: the radio wheel's rows follow up and down on the right stick.
    #[test]
    fn radio_rows_move_with_up_and_down() {
        assert_eq!(radio_row_stick(true, false), 1.0);
        assert_eq!(radio_row_stick(false, true), -1.0);
        assert_eq!(radio_row_stick(false, false), 0.0);
        assert_eq!(radio_row_stick(true, true), 0.0);
        assert!(radio_wheel_rows());
    }

    /// Omega: flying, each button prompt's key (the flight caps' inverse of the bindings'
    /// lines) presses that button, or its control natively (yaw, gear, pitch).
    #[test]
    fn every_aircraft_prompt_names_a_key_that_presses_its_button() {
        let b = parse(DEFAULT_BINDINGS_INI).unwrap();
        let caps = b.flight.caps;
        for source in [4u8, 5, 6, 7, 8, 10, 11] {
            let line = caps.foot_label(source).unwrap_or(source);
            let Some(key) = b.buttons.iter()
                .filter(|&&(vk, bit)| bit == PAD_SOURCES[usize::from(line)] && larp_game::prompts::key_has_label(vk) && !is_mouse_button(vk))
                .map(|&(vk, _)| vk).next() else { continue };
            let held = [ks(key)];
            let pad = eval_pad(&b, |vk| key_held(&held, vk), &held, Seat::AircraftPilot, false, false, UiMode::None,
                PadState::default(), 0, [0.0; 2], GameplayControls::default());
            // Keys the flight controls take (yaw, gear, pitch) press no button on purpose.
            let flight_key = b.flight.consumed.contains(&key) || b.flight.gear == key
                || [b.aircraft_yaw_left, b.aircraft_yaw_right].contains(&key);
            assert!(flight_key || pad.buttons & PAD_SOURCES[usize::from(source)] != 0,
                "source {source} shows key {key:#04x} (line {line}) but pressed {:#x}", pad.buttons);
        }
    }

    /// Omega: flying with the default keys, the throttle prompts (right and left trigger)
    /// show Shift and Ctrl, which press them; other pitch keys keep the old layout.
    #[test]
    fn aircraft_gear_glyph_follows_the_effective_binding_only_while_flying() {
        let defaults = parse("").unwrap();
        assert_eq!(route_keys_of(&defaults)[ROUTE_AIRCRAFT_GEAR], Some(b'G'));
        let custom = parse("AircraftGear = P").unwrap();
        assert_eq!(route_keys_of(&custom)[ROUTE_AIRCRAFT_GEAR], Some(b'P'));
        let flying = route_caps(RouteState { flying_gear: true, ..Default::default() });
        assert_eq!(flying.slot(SOURCE_LS), Some(ROUTE_AIRCRAFT_GEAR));
        assert_eq!(route_caps(RouteState::default()).slot(SOURCE_LS), None);
    }

    #[test]
    fn flying_throttle_prompts_show_shift_and_ctrl_and_custom_pitch_keys_keep_the_old_layout() {
        let b = parse(DEFAULT_BINDINGS_INI).unwrap();
        assert!(b.flight.throttle());
        let routes = route_keys_of(&b);
        assert_eq!((routes[ROUTE_THROTTLE_UP], routes[ROUTE_THROTTLE_DOWN]), (Some(0x10), Some(0x11)));
        let caps = route_caps(RouteState { flying_throttle: true, ..Default::default() });
        assert_eq!(caps.slot(SOURCE_RT), Some(ROUTE_THROTTLE_UP));
        assert_eq!(caps.slot(SOURCE_LT), Some(ROUTE_THROTTLE_DOWN));
        let fly = |b: &Bindings, vks: &[u8]| flight_pad(b, vks, Seat::AircraftPilot, UiMode::None);
        assert_eq!(fly(&b, &[0xA0]).right_trigger, 1.0, "the Shift on the RT prompt is the throttle");
        assert_eq!(fly(&b, &[0xA2]).left_trigger, 1.0, "the Ctrl on the LT prompt is the brake");
        let custom = parse("MoveUp = W\nMoveDown = S\nAircraftPitchForward = Num8\nAircraftPitchBack = Num2").unwrap();
        assert!(!custom.flight.throttle());
        assert_eq!(fly(&custom, b"W").right_trigger, 1.0, "custom pitch keys: W is still the throttle");
        assert_eq!(fly(&custom, &[0x68]).left_y, 1.0);
    }

    #[test]
    fn block_defaults_to_e_and_follows_its_line() {
        let b = parse("A = Enter\nSprint = Shift\n").expect("parses");
        assert_eq!(b.block, vec![b'E']);
        let custom = parse("A = Enter\nBlock = V, Mouse5\n").expect("parses");
        assert_eq!(custom.block, vec![b'V', 6]);
        let none = parse("A = Enter\nBlock = none\n").expect("parses");
        assert!(none.block.is_empty());
    }

    #[test]
    fn pad_a_actions_take_the_a_key_and_never_shift() {
        let text = "MoveUp = W\nMoveDown = S\nMoveLeft = A\nMoveRight = D\n\
                    A = Enter\nX = Space\nSprint = Shift\nSprintMode = holda\n";
        let b = parse(text).expect("parses");
        assert!(!melee_a_keys_held_with(&b, |vk| vk == 0x10), "Shift is sprint only");
        assert!(melee_a_keys_held_with(&b, |vk| vk == 0x0d), "Enter presses A actions");
        assert!(!melee_a_keys_held_with(&b, |_| false));
        let both = parse(&text.replace("A = Enter", "A = Shift, Enter")).expect("parses");
        assert!(!melee_a_keys_held_with(&both, |vk| vk == 0xa0), "a sprint key on the A line stays sprint");
    }

    /// Glyphs follow the bind in force: a rebind while playing changes the
    /// keys the prompts compare their drawn caps with.
    #[test]
    fn omega_live_keys_follow_a_rebind() {
        let text = "MoveUp = W\nMoveDown = S\nMoveLeft = A\nMoveRight = D\n\
                    A = Enter\nB = R, Backspace\nX = Space\nY = F\nLS = Ctrl, C\n\
                    Sprint = Shift\nSprintMode = holda\n";
        let before = live_keys_of(&parse(text).expect("parses"));
        assert_eq!(before, live_keys_of(&parse(text).expect("parses")));
        let after = live_keys_of(&parse(&text.replace("Sprint = Shift", "Sprint = Alt").replace("X = Space", "X = G")).expect("parses"));
        assert_eq!(after.routes[ROUTE_SPRINT], Some(0x12));
        let x = |k: &larp_game::prompts::LiveKeys| {
            k.bound.iter().find(|(c, _)| *c == larp_core::pad::PadControl::X).map(|(_, keys)| keys.clone())
        };
        assert_eq!(x(&before), Some(vec![b' ']));
        assert_eq!(x(&after), Some(vec![b'G']));
    }

    #[test]
    fn missed_mouse_up_keeps_only_unread_taps() {
        for aim_first in [false, true] {
            let buttons = MouseButtons::default();
            buttons.note(2, true, 0);
            if aim_first {
                assert_eq!(buttons.take(AIM_PRESS, 1), 1 << 2);
            }
            // Press inside and release outside the window between two pad polls.
            assert_eq!(buttons.poll_pad(0, 2), 1 << 2);
            assert_eq!(buttons.poll_pad(0, 3), 0);
            assert_eq!(buttons.take(AIM_PRESS, 3), if aim_first { 0 } else { 1 << 2 });
            assert_eq!(buttons.take(AIM_PRESS, 4), 0);
        }
        let buttons = MouseButtons::default();
        buttons.note(2, true, 0);
        assert_eq!(buttons.poll_pad(0, TAP_KEEP_US + 1), 0);
        assert_eq!(buttons.take(AIM_PRESS, TAP_KEEP_US + 1), 0);
        buttons.note(5, true, TAP_KEEP_US + 2);
        buttons.clear();
        assert_eq!(buttons.poll_pad(0, TAP_KEEP_US + 3), 0);
        assert_eq!(buttons.take(AIM_PRESS, TAP_KEEP_US + 3), 0);
    }

    #[test]
    fn stale_clicks_expire_individually_and_focus_loss_clears_both_readers() {
        let buttons = MouseButtons::default();
        buttons.note(1, true, 0);
        buttons.note(1, false, 1);
        buttons.note(2, true, 100);
        buttons.note(2, false, 101);
        buttons.note(5, true, 0);
        assert_eq!(buttons.take(PAD_PRESS, TAP_KEEP_US + 1), (1 << 2) | (1 << 5));
        assert_eq!(buttons.take(AIM_PRESS, TAP_KEEP_US + 101), 1 << 5);
        buttons.note(6, true, TAP_KEEP_US + 102);
        buttons.clear();
        for reader in [AIM_PRESS, PAD_PRESS] {
            assert_eq!(buttons.take(reader, TAP_KEEP_US + 103), 0);
        }
    }

    #[test]
    fn vehicle_controls_survive_camera_changes_and_resume_after_override() {
        let bindings = stock_bindings();
        for driver in [Seat::Driver, Seat::BoatDriver] {
            for (key, expected) in [(b'W', (0.0, 1.0)), (b'S', (1.0, 0.0))] {
                for context in [
                    StickContext::Idle,
                    StickContext::Inferred,
                    StickContext::Radio,
                    StickContext::Minigame,
                    StickContext::Idle,
                ] {
                    let seat = control_seat(driver, true, false, context);
                    let pad = eval_pad(
                        &bindings, |vk| vk == key, &[], seat, false, false,
                        UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default(),
                    );
                    let triggers = if context == StickContext::Minigame { (0.0, 0.0) } else { expected };
                    assert_eq!((pad.left_trigger, pad.right_trigger), triggers);
                }
            }
            assert_eq!(control_seat(driver, false, false, StickContext::Idle), Seat::None);
            assert_eq!(control_seat(driver, true, true, StickContext::Idle), Seat::None);
        }
    }

    #[test]
    fn sprint_prompt_prefers_the_key_that_confirms_in_menus() {
        let a_keys = |b: &Bindings| {
            bound_keys_of(b)
                .into_iter()
                .find(|(control, _)| *control == larp_core::pad::PadControl::A)
                .unwrap()
                .1
        };
        for (mode, fallback) in [("tap", true), ("holda", true), ("click", false), ("hold", false)] {
            let bindings = |a| {
                parse(&format!("MoveUp = W\nSprint = LShift\nSprintMode = {mode}\nA = {a}\n")).unwrap()
            };
            let b = bindings("Enter");
            let keys = a_keys(&b);
            assert_eq!(keys, if fallback { vec![13, 0xA0] } else { vec![13] });
            assert_eq!(a_keys(&bindings("none")), if fallback { vec![0xA0] } else { vec![] });
            assert_eq!(a_keys(&bindings("K, LShift, Enter")), vec![b'K', 0xA0, 13]);

            let menu = |pressed: &[KeyState]| {
                let held = |vk| key_held(pressed, vk);
                let (buttons, _) = Sprint::default().sample(&b, held, false, Instant::now());
                eval_pad(
                    &b, held, pressed, Seat::None, false, false, UiMode::Menu,
                    PadState::default(), buttons, [0.0; 2], GameplayControls::default(),
                ).buttons
            };
            assert_eq!(menu(&[ks(keys[0])]), A);
            assert_eq!(menu(&[]), 0);
            assert_eq!(menu(&[ks(b'W'), ks(0xA0)]), 0);
        }
    }

    #[test]
    fn sprint_taps_release_a_shared_key_before_layout_routing() {
        let b = parse("MoveUp = W\nSprint = Shift\nSprintMode = tap\nA = Shift, Enter\nX = Shift\n").unwrap();
        let mut sprint = Sprint::default();
        let start = Instant::now();
        let mut press = |ms, keys: &[KeyState], layout| {
            let held = |vk| key_held(keys, vk);
            let (buttons, sprint_tap_release) =
                sprint.sample(&b, held, true, start + Duration::from_millis(ms));
            eval_pad(
                &b, held, keys, Seat::None, false, false, UiMode::None, PadState::default(),
                buttons, [0.0; 2], GameplayControls { layout, sprint_tap_release, ..Default::default() },
            ).buttons
        };
        let stock = PadLayout::default();
        let alternate = PadLayout::with_routes(&[(6, 10)]);
        let moving = [ks(b'W'), ks(0xA0)];
        assert_eq!(press(0, &moving, stock), A | X);
        assert_eq!(press(70, &moving, stock), X);
        // Omega: on foot Enter is the title's confirm, not a pad A.
        assert_eq!(press(80, &[ks(b'W'), ks(0xA0), ks(13)], stock), X);
        assert_eq!(press(159, &moving, alternate), X);
        assert_eq!(press(160, &moving, alternate), LEFT_STICK | X);
        assert_eq!(press(230, &[ks(0xA0)], stock), A | X);
        assert_eq!(press(240, &moving, stock), A | X);
    }

    #[test]
    fn sprint_taps_respect_modifier_sides_and_independent_a_keys() {
        let start = Instant::now();
        let gap = |a: &str, sprint_key: &str, keys: &[KeyState]| {
            let b = parse(&format!("MoveUp = W\nSprint = {sprint_key}\nSprintMode = tap\nA = {a}\n")).unwrap();
            let held = |vk| key_held(keys, vk);
            let mut sprint = Sprint::default();
            sprint.sample(&b, held, true, start);
            let (buttons, sprint_tap_release) = sprint.sample(&b, held, true, start + SPRINT_TAP_ON);
            eval_pad(
                &b, held, keys, Seat::None, false, false, UiMode::None, PadState::default(),
                buttons, [0.0; 2], GameplayControls { sprint_tap_release, ..Default::default() },
            ).buttons
        };
        let left = [ks(b'W'), ks(0xA0)];
        assert_eq!(gap("Shift", "LShift", &left), 0);
        assert_eq!(gap("LShift", "Shift", &left), 0);
        assert_eq!(gap("Shift", "LShift", &[ks(b'W'), ks(0xA0), ks(0xA1)]), A);
        assert_eq!(gap("Shift, Enter", "none", &left), A);
        assert_eq!(gap("Shift, Enter", "K", &[ks(b'W'), ks(0xA0), ks(b'K')]), A);
    }

    #[test]
    fn sprint_only_releases_a_during_enabled_tap_intervals() {
        let start = Instant::now();
        let mut b = parse("MoveUp = W\nSprint = Shift\nA = Shift, Enter\n").unwrap();
        let keys = [ks(b'W'), ks(0xA0)];
        let held = |vk| key_held(&keys, vk);
        for (mode, expected) in [
            ("tap", (0, true)),
            ("holda", (A, false)),
            ("click", (LEFT_STICK, false)),
            ("hold", (LEFT_STICK, false)),
        ] {
            let mut sprint = Sprint::default();
            b.sprint_mode = SprintMode::parse(mode).unwrap();
            sprint.sample(&b, held, true, start);
            assert_eq!(sprint.sample(&b, held, true, start + SPRINT_TAP_ON), expected);
            assert_eq!(sprint.sample(&b, held, false, start + SPRINT_TAP_ON), (0, false));
        }
    }

    #[test]
    fn npc_dialogue_keys_press_exactly_the_displayed_button_across_layouts() {
        use larp_core::pad::PadControl as C;
        let standard = PadLayout::with_routes(&[(6, 10), (10, 5), (5, 7), (7, 6)]);
        let classic = PadLayout::default();
        let custom = PadLayout::with_routes(&[(6, 7), (7, 5), (5, 4), (4, 6)]);
        let rebound = parse("AutoPadLayout = 1\nA = H\nX = K\nB = Space\nY = J\nLS = Z").unwrap();
        for (name, b, detected, expected) in [
            ("Standard", parse(UPSTREAM_BINDINGS_INI).unwrap(), standard, [0x20, b'R', 0x11, b'F']),
            ("Classic", parse(UPSTREAM_BINDINGS_INI).unwrap(), classic, [0x10, 0x20, b'R', b'F']),
            ("Custom", rebound, custom, [b'J', b'H', b'K', 0x20]),
        ] {
            let layout = on_foot_layout(&b, detected);
            let caps = foot_caps(layout);
            let bound = bound_keys_of(&b);
            let displayed = [6, 7, 5, 4].map(|button| {
                let source = caps.foot_label(button).unwrap_or(button);
                let control = match source {
                    6 => C::A, 7 => C::X, 5 => C::B, 4 => C::Y, 10 => C::LeftStick,
                    _ => panic!("unexpected dialogue source {source}"),
                };
                bound.iter().find(|(c, _)| *c == control).unwrap().1[0]
            });
            assert_eq!(displayed, expected, "{name}");
            assert_eq!(displayed.iter().filter(|&&vk| vk == 0x20).count(), 1, "{name}");
            for (vk, button) in displayed.into_iter().zip([A, X, B, Y]) {
                let keys = [ks(key_sides(vk)[0])];
                let pad = eval_pad(
                    &b, |vk| key_held(&keys, vk), &keys, Seat::None, false, false, UiMode::None,
                    PadState::default(), 0, [0.0; 2], GameplayControls { layout, ..Default::default() },
                );
                assert_eq!(pad.buttons, button, "{name} key {vk}");
            }
        }
    }

    #[test]
    fn view_sends_the_literal_button_with_default_and_custom_bindings() {
        for (b, key) in [(parse(DEFAULT_BINDINGS_INI).unwrap(), b'M'), (parse(UPSTREAM_BINDINGS_INI).unwrap(), b'V'), (parse("View = M").unwrap(), b'M')] {
            let press = |vk| eval_pad(
                &b, |k| k == vk, &[ks(vk)], Seat::None, false, false, UiMode::None,
                PadState::default(), 0, [0.0; 2], GameplayControls::default(),
            ).buttons;
            assert_eq!(press(key), VIEW);
            if key != b'V' {
                assert_eq!(press(b'V'), 0);
            }
        }
    }

    #[test]
    fn custom_on_foot_buttons_and_labels_can_bypass_the_detected_layout() {
        let detected = PadLayout::with_routes(&[(6, 10), (10, 5), (5, 7), (7, 6)]);
        let keys = "LS = Shift\nA = Space, Enter\nB = Ctrl, Backspace\nX = R, X\n";
        for (setting, auto) in [("", false), ("AutoPadLayout = 1", true), ("AutoPadLayout = 0", false)] {
            let b = parse(&format!("{keys}{setting}")).unwrap();
            let layout = on_foot_layout(&b, detected);
            let caps = foot_caps(layout);
            let controls = GameplayControls { layout, ..Default::default() };
            let press = |vk, ui, radial| {
                let keys = [ks(vk)];
                eval_pad(
                    &b, |vk| key_held(&keys, vk), &keys, Seat::None, false, radial,
                    ui, PadState::default(), 0, [0.0; 2], controls,
                ).buttons
            };
            for (vk, literal, routed) in [
                (0x20, A, LEFT_STICK), (0xa0, LEFT_STICK, B), (0xa2, B, X), (b'R', X, A),
            ] {
                assert_eq!(press(vk, UiMode::None, false), if auto { routed } else { literal }, "{setting}");
                assert_eq!(press(vk, UiMode::Menu, false), literal);
                // Omega: R in an open wheel also presses RB (Next).
                let wheel = if vk == b'R' { literal | RIGHT_SHOULDER } else { literal };
                assert_eq!(press(vk, UiMode::None, true), wheel);
            }
            if auto {
                assert_eq!(caps.foot_label(10), Some(6));
                assert_eq!(caps.foot_label(6), Some(7));
            } else {
                assert_eq!(caps, larp_game::prompts::KeyCapLayout::default());
            }
        }
    }

    #[test]
    fn an_unbound_reload_key_cannot_steal_the_last_jump_button() {
        let b = parse("AutoPadLayout = 1\nA = Shift\nB = none\nX = Space\nLS = Ctrl").unwrap();
        let standard = PadLayout::with_routes(&[(6, 10), (10, 5), (7, 6), (5, 7)]);
        let layout = on_foot_layout(&b, standard);
        assert_eq!(layout, PadLayout::default());
        assert_eq!(foot_caps(layout), larp_game::prompts::KeyCapLayout::default());
        assert_eq!(route_bits(layout, X), X);
    }

    #[test]
    fn rescans_keep_held_keys_and_prompts_on_one_layout_until_release() {
        let b = parse(UPSTREAM_BINDINGS_INI).unwrap();
        let classic = PadLayout::default();
        let standard = PadLayout::with_routes(&[(6, 10), (10, 5), (7, 6), (5, 7)]);
        for (vk, from, to) in [(b'R', 5, 7), (0xa2, 10, 5), (0xa0, 6, 10), (0x20, 7, 6)] {
            let mut state = HeldLayout::default();
            let mut sample = |next, down: &[u8]| {
                let keys = down.iter().copied().map(ks).collect::<Vec<_>>();
                let held = |vk| key_held(&keys, vk);
                let layout = state.select(&b, Seat::None, on_foot_layout(&b, next), &keys, held);
                let caps = foot_caps(layout);
                let pad = eval_pad(
                    &b, held, &keys, Seat::None, false, false, UiMode::None, PadState::default(),
                    0, [0.0; 2], GameplayControls { layout, ..Default::default() },
                );
                (pad.buttons, caps.foot_label(to))
            };
            let routed = (PAD_SOURCES[usize::from(to)], Some(from));
            let literal = (PAD_SOURCES[usize::from(from)], None);
            assert_eq!(sample(standard, &[vk, b'W']), routed);
            for _ in 0..60 {
                assert_eq!(sample(classic, &[vk, b'W']), routed);
            }
            assert_eq!(sample(classic, b"W"), (0, None));
            assert_eq!(sample(classic, &[vk]), literal);
            assert_eq!(sample(standard, &[vk]), literal);
            assert_eq!(sample(standard, &[]), (0, Some(from)));
            assert_eq!(sample(standard, &[vk]), routed);
        }
    }

    #[test]
    fn rescans_distinguish_modifier_sides_sprint_gaps_and_vehicle_contexts() {
        let b = parse(&UPSTREAM_BINDINGS_INI.replace("Sprint = none", "Sprint = Z")).unwrap();
        let classic = PadLayout::default();
        let standard = PadLayout::with_routes(&[(6, 10), (10, 5), (7, 6), (5, 7)]);
        let mut state = HeldLayout::default();
        let mut select = |seat, layout, vks: &[u8]| {
            let keys = vks.iter().copied().map(ks).collect::<Vec<_>>();
            state.select(&b, seat, layout, &keys, |vk| key_held(&keys, vk))
        };
        assert_eq!(select(Seat::None, classic, &[0xa0]), classic);
        assert_eq!(select(Seat::None, standard, &[0xa1]), standard);
        assert_eq!(select(Seat::None, standard, b"WZ"), standard);
        assert_eq!(select(Seat::None, classic, b"WZ"), standard, "sprint between taps");
        assert_eq!(select(Seat::None, classic, b"W"), classic);
        let driving = PadLayout::with_routes(&[(6, 7)]);
        assert_eq!(select(Seat::None, standard, b" "), standard);
        assert_eq!(select(Seat::Driver, driving, b" "), driving);
        assert_eq!(select(Seat::Driver, classic, b" "), driving);
        assert_eq!(select(Seat::Driver, classic, b"W"), classic);
    }

    pub(crate) fn assert_foot_keys_and_caps(layout: PadLayout) {
        let b = stock_bindings();
        let controls = GameplayControls { layout, ..Default::default() };
        let caps = foot_caps(layout);
        for (vk, from) in [(0xa0, 6), (0x20, 7), (b'R', 5), (0xa2, 10)] {
            let keys = [ks(vk)];
            let pad = eval_pad(
                &b, |key| key_held(&keys, key), &keys, Seat::None, false, false,
                UiMode::None, PadState::default(), 0, [0.0; 2], controls,
            );
            let to = layout.source(from);
            assert_eq!(pad.buttons, PAD_SOURCES[usize::from(to)]);
            // Classic uses the original labels without an override.
            assert_eq!(caps.foot_label(to), (layout != PadLayout::default()).then_some(from));
        }
    }

    #[test]
    fn on_foot_keys_follow_the_active_pad_layout() {
        let b = stock_bindings();
        let alternate = GameplayControls {
            layout: PadLayout::with_routes(&[(6, 10), (5, 7), (7, 6), (10, 5), (9, 8)]),
            ..Default::default()
        };
        let press = |vk, gameplay_controls| {
            let keys = [ks(vk)];
            eval_pad(
                &b, |vk| key_held(&keys, vk), &keys, Seat::None, false, false,
                UiMode::None, PadState::default(), 0, [0.0; 2], gameplay_controls,
            )
        };
        assert_eq!(press(b'R', alternate).buttons, X);
        assert_eq!(press(0xa2, alternate).buttons, B);
        assert_eq!(press(0xa0, alternate).buttons, LEFT_STICK);
        assert_eq!(press(0x20, alternate).buttons, A);
        let aim = press(2, alternate);
        assert_eq!(aim.buttons, LEFT_SHOULDER);
        assert_eq!(aim.left_trigger, 0.0);
        assert_eq!(press(0x14, alternate).buttons, LEFT_STICK | RIGHT_STICK);

        let stock = GameplayControls::default();
        assert_eq!(press(b'R', stock).buttons, B);
        assert_eq!(press(0xa2, stock).buttons, LEFT_STICK);
        assert_eq!(press(2, stock).left_trigger, 1.0);
        assert_eq!(press(b'X', stock).buttons, X);
    }

    #[test]
    fn layout_routes_custom_actions_once_and_leaves_menu_and_quick_nav_literal() {
        let b = parse("A = K, Enter\nX = J\nLS = C\nB = L\nRT = Mouse1\nDpadDown = Down\n").unwrap();
        let controls = GameplayControls {
            layout: PadLayout::with_routes(&[(6, 10), (10, 5), (5, 7), (7, 6), (12, 11)]),
            ..Default::default()
        };
        let press = |keys: &[u8], ui, radial| {
            eval_pad(&b, |key| keys.contains(&key), &[], Seat::None, false, radial,
                ui, PadState::default(), 0, [0.0; 2], controls)
        };
        assert_eq!(press(&[b'K', b'C', 1], UiMode::None, false).buttons, LEFT_STICK | B | RIGHT_SHOULDER);
        assert_eq!(press(&[b'J', b'L'], UiMode::None, false).buttons, A | X);
        assert_eq!(press(&[b'J', 40], UiMode::None, false).buttons, DOWN | X);
        assert_eq!(press(&[13], UiMode::None, true).buttons, A);
        assert_eq!(press(&[13], UiMode::Menu, false).buttons, A);
        assert_eq!(press(&[b'K'], UiMode::None, false).buttons, LEFT_STICK);
        assert_eq!(press(&[], UiMode::None, false).buttons, 0);
        assert_eq!(press(&[b'K'], UiMode::None, false).buttons, LEFT_STICK);
    }

    #[test]
    fn keyboard_labels_and_input_agree_for_swapped_triggers_and_bumpers() {
        let layout = PadLayout::with_routes(&[(12, 11), (11, 12), (9, 8)]);
        let controls = GameplayControls { layout, ..Default::default() };
        let caps = larp_game::prompts::KeyCapLayout::foot(|source| layout.source(source));
        assert_eq!(controls.route(0, 0.0, 1.0), (RIGHT_SHOULDER, 0.0, 0.0));
        assert_eq!(caps.foot_label(11), Some(12));
        assert_eq!(controls.route(RIGHT_SHOULDER, 0.0, 0.0), (0, 0.0, 1.0));
        assert_eq!(caps.foot_label(12), Some(11));
        assert_eq!(controls.route(0, 1.0, 0.0), (LEFT_SHOULDER, 0.0, 0.0));
        assert_eq!(caps.foot_label(8), Some(9));
    }

    #[test]
    fn driving_actions_follow_the_layout_without_stealing_manual_stick_clicks() {
        let b = parse("Horn = H\nHandbrake = J\nLS = Num2\nMoveUp = W\nMoveDown = S\nRT = Mouse1\n").unwrap();
        let controls = GameplayControls {
            layout: PadLayout::with_routes(&[(10, 6), (6, 10), (12, 7), (11, 12)]),
            ..Default::default()
        };
        let caps = driving_caps(&b, Seat::Driver, controls.layout);
        assert_eq!(caps.driving_label(6), Some(10)); // A shows H (horn)
        assert_eq!(caps.driving_label(10), Some(6)); // L3 shows J (handbrake)
        assert_eq!(caps.driving_label(7), Some(12)); // X shows W (gas)
        assert_eq!(caps.driving_label(12), Some(11)); // RT shows Mouse1
        assert_eq!(caps.driving_label(11), None);
        let drive = |keys: &[u8]| {
            eval_pad(&b, |key| keys.contains(&key), &[], Seat::Driver, false, false,
                UiMode::None, PadState::default(), 0, [0.0; 2], controls)
        };
        assert_eq!(drive(&[b'H']).buttons, A);
        assert_eq!(drive(&[b'J']).buttons, LEFT_STICK);
        assert_eq!(drive(&[0x62]).buttons, LEFT_STICK);
        let pad = drive(&[b'W', 1]);
        assert_eq!((pad.buttons, pad.right_trigger), (X, 1.0));
        assert_eq!(drive(&[b'S']).left_trigger, 1.0);
    }

    #[test]
    fn driving_partner_prompts_send_distinct_dpad_right_chords() {
        use larp_core::pad::PadControl as C;
        let b = parse(UPSTREAM_BINDINGS_INI).unwrap();
        let normal = bound_keys_of(&b);
        let driving = driving_keys_of(&b);
        for (seat, a_key, x_key) in [(Seat::Driver, 0x20, b'X'), (Seat::Passenger, 0x10, 0x20)] {
            let caps = if seat == Seat::Driver {
                driving_caps(&b, seat, PadLayout::default())
            } else {
                larp_game::prompts::KeyCapLayout::default()
            };
            let prompt = |source, control| {
                let keys = if caps.driving_label(source) == Some(source) { &driving } else { &normal };
                keys.iter().find(|(c, _)| *c == control).unwrap().1[0]
            };
            let right = prompt(1, C::Right);
            assert_eq!(right, b'E');
            for (source, control, expected, button) in [
                (6, C::A, a_key, A), (7, C::X, x_key, X), (5, C::B, b'R', B),
            ] {
                let shown = prompt(source, control);
                assert_eq!(shown, expected, "{seat:?}");
                let keys = [ks(right), ks(key_sides(shown)[0])];
                let press = |keys: &[KeyState]| {
                    eval_pad(
                        &b, |vk| key_held(keys, vk), keys, seat, false, false,
                        UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default(),
                    ).buttons
                };
                assert_eq!(press(&keys), RIGHT | button, "{seat:?}");
                assert_eq!(press(&keys[..1]), RIGHT);
            }
        }
    }

    #[test]
    fn driving_radial_wheel_uses_literal_buttons_without_lean_or_fire() {
        use larp_core::pad::PadControl as C;
        let b = parse(UPSTREAM_BINDINGS_INI).unwrap();
        let normal = bound_keys_of(&b);
        let sample = |seat, wheel, ui, held: &[u8]| {
            let keys: Vec<_> = held.iter().copied().map(ks).collect();
            eval_pad(
                &b, |vk| key_held(&keys, vk), &keys, seat, false, wheel, ui,
                PadState::default(), 0, [0.0; 2], GameplayControls::default(),
            )
        };
        for seat in [Seat::Driver, Seat::BoatDriver] {
            for (control, button) in [(C::X, X), (C::B, B), (C::A, A), (C::LeftStick, LEFT_STICK)] {
                let shown = normal.iter().find(|(c, _)| *c == control).unwrap().1[0];
                let vk = key_sides(shown)[0];
                let wheel = sample(seat, true, UiMode::None, &[vk, b'W']);
                // Omega: in the Items wheel Space stays X (use the item) and R is RB (Next).
                let in_wheel = match vk { b'R' => RIGHT_SHOULDER, _ => button };
                assert_eq!((wheel.buttons, wheel.left_y, wheel.right_trigger), (in_wheel, 0.0, 1.0));
                // Omega: Shift never confirms in a menu.
                let in_menu = if lean_key(vk) && button == A { 0 } else { button };
                assert_eq!(sample(seat, false, UiMode::Menu, &[vk]).buttons, in_menu);
            }
            // Omega: a left click in the wheel confirms (A), never fires.
            let released = sample(seat, true, UiMode::None, &[b'N', 1]);
            assert_eq!((released.buttons, released.right_trigger), (A, 0.0));
            let driving = sample(seat, false, UiMode::None, &[b'N', 1, 0xA0, 0x20]);
            let space = if seat == Seat::Driver { A } else { X };
            assert_eq!(driving.buttons, LEFT_STICK | RIGHT_SHOULDER | space);
            assert_eq!(driving.left_y, 1.0);
        }
    }

    #[test]
    fn motorcycle_x_prompt_holds_through_throttle_and_releases_independently() {
        use larp_core::pad::PadControl as C;
        // Motorcycles use the land driver seat. The hold ring doesn't
        // change the button, and W must keep driving throughout the hold.
        for (text, expected) in [
            (UPSTREAM_BINDINGS_INI, b'X'),
            ("MoveUp = W\nHandbrake = J\nX = J, K", b'K'),
            ("MoveUp = W\nHandbrake = J\nHorn = Space\nX = Space, K", b'K'),
            ("MoveUp = W\nHandbrake = none\nX = LCtrl, Shift, WheelUp, P", b'P'),
        ] {
            let b = parse(text).unwrap();
            let caps = driving_caps(&b, Seat::Driver, PadLayout::default());
            assert_eq!(caps.driving_label(7), Some(7));
            let keys = driving_keys_of(&b);
            let shown = keys.iter().find(|(control, _)| *control == C::X).unwrap().1[0];
            assert_eq!(shown, expected);
            for held in [false, true, true, true, false] {
                let mut keys = vec![ks(b'W')];
                if held {
                    keys.push(ks(shown));
                }
                let pad = eval_pad(
                    &b, |vk| key_held(&keys, vk), &keys, Seat::Driver, false, false,
                    UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default(),
                );
                assert_eq!(pad.buttons, if held { X } else { 0 });
                assert_eq!((pad.right_trigger, pad.left_trigger, pad.left_y), (1.0, 0.0, 0.0));
            }
        }
    }

    #[test]
    fn motorcycle_space_tracks_the_riding_layout_and_force_on_foot_override() {
        let b = parse(DEFAULT_BINDINGS_INI).unwrap();
        let classic = PadLayout::default();
        let moved = PadLayout::with_routes(&[(6, 7)]);
        for (layout, force_foot, button) in [(classic, false, A), (moved, false, X), (classic, true, X)] {
            let seat = control_seat(Seat::Driver, true, force_foot, StickContext::Idle);
            let keys = [ks(b'W'), ks(0x20)];
            let pad = eval_pad(
                &b, |vk| key_held(&keys, vk), &keys, seat, false, false, UiMode::None,
                PadState::default(), 0, [0.0; 2], GameplayControls { layout, ..Default::default() },
            );
            assert_eq!(pad.buttons, button);
            if force_foot {
                assert_eq!((pad.right_trigger, pad.left_y), (0.0, 1.0));
            } else {
                assert_eq!(pad.right_trigger, 1.0);
                let caps = driving_caps(&b, seat, layout);
                assert_eq!(caps.driving_label(layout.source(6)), Some(6));
            }
        }
    }

    #[test]
    fn moving_the_handbrake_frees_a_for_its_literal_key() {
        use larp_core::pad::{PadControl as C, VK_RETURN};
        use larp_game::prompts::LITERAL_A_SLOT;
        let b = parse(UPSTREAM_BINDINGS_INI).unwrap();
        let layout = PadLayout::with_routes(&[(6, 7)]);
        let drive = |b: &Bindings, seat, ui, vk| {
            let keys = [ks(vk)];
            eval_pad(
                b, |key| key_held(&keys, key), &keys, seat, false, false, ui, PadState::default(),
                0, [0.0; 2], GameplayControls { layout, ..Default::default() },
            )
        };
        let keys = driving_keys_of(&b);
        assert!(keys.contains(&(C::A, vec![0x20])));
        assert!(keys.contains(&(LITERAL_A_SLOT, vec![VK_RETURN])));
        let caps = driving_caps(&b, Seat::Driver, layout);
        assert_eq!(caps.driving_label(7), Some(6));
        assert_eq!(caps.driving_label(6), Some(6));
        assert_eq!(caps, larp_game::prompts::KeyCapLayout::driving_with_literals(
            |from| Some(layout.source(from)), &[6],
        ));
        assert_eq!(drive(&b, Seat::Driver, UiMode::None, 0x20).buttons, X);
        assert_eq!(drive(&b, Seat::Driver, UiMode::None, VK_RETURN).buttons, A);
        let shift = drive(&b, Seat::Driver, UiMode::None, 0xA0);
        assert_eq!((shift.buttons, shift.left_y), (0, 1.0));

        let normal = bound_keys_of(&b);
        assert!(normal.contains(&(C::A, vec![0x10, VK_RETURN])));
        for (seat, ui) in [(Seat::Passenger, UiMode::None), (Seat::Driver, UiMode::Menu)] {
            // Omega: Shift never confirms in a menu.
            let shift = if ui == UiMode::Menu { 0 } else { A };
            assert_eq!(drive(&b, seat, ui, 0xA0).buttons, shift);
            assert_eq!(drive(&b, seat, ui, 0x20).buttons, X);
        }
        assert_eq!(driving_caps(&b, Seat::BoatDriver, layout).driving_label(6), Some(6));
        assert_eq!(drive(&b, Seat::BoatDriver, UiMode::None, 0x20).buttons, X);

        let b = parse("Handbrake = J\nHorn = H\nSprint = P\nA = Shift, J, H, Ctrl, WheelDown, K, L").unwrap();
        assert!(driving_keys_of(&b).contains(&(LITERAL_A_SLOT, vec![b'K', b'L'])));
        assert_eq!(driving_caps(&b, Seat::Driver, layout), caps);
        assert_eq!(drive(&b, Seat::Driver, UiMode::None, b'K').buttons, A);
        assert_eq!(drive(&b, Seat::Driver, UiMode::None, b'J').buttons, X);
        for action in [4, 10, 9, 11, 12] {
            let claimed = PadLayout::with_routes(&[(6, 7), (action, 6)]);
            assert_eq!(driving_caps(&b, Seat::Driver, claimed).driving_label(6), Some(action));
        }
        let ambiguous = PadLayout::with_routes(&[(6, 7), (10, 6), (12, 6)]);
        assert_eq!(driving_caps(&b, Seat::Driver, ambiguous).driving_label(6), None);
        for text in ["Handbrake = none\nA = Enter", "A = none", "A = Ctrl, Space, WheelUp"] {
            let b = parse(text).unwrap();
            assert_eq!(driving_caps(&b, Seat::Driver, layout).driving_label(6), None);
        }
    }

    #[test]
    fn literal_driving_prompts_skip_lean_and_horn_even_without_a_handbrake() {
        use larp_core::pad::{PadControl as C, VK_RETURN};
        for (seat, text) in [
            (Seat::BoatDriver, UPSTREAM_BINDINGS_INI),
            (Seat::Driver, "Handbrake = none\nA = Shift, Enter\nX = Space, X"),
        ] {
            let b = parse(text).unwrap();
            let caps = driving_caps(&b, seat, PadLayout::default());
            assert_eq!(caps.driving_label(6), Some(6));
            assert_eq!(caps.driving_label(7), None); // Space remains usable
            let keys = driving_keys_of(&b);
            let shown = keys.iter().find(|(c, _)| *c == larp_game::prompts::LITERAL_A_SLOT).unwrap().1[0];
            assert_eq!(shown, VK_RETURN);
            for (vk, buttons, lean) in [(0xA0, 0, 1.0), (shown, A, 0.0), (0x20, X, 0.0)] {
                let pad = flight_pad(&b, &[vk], seat, UiMode::None);
                assert_eq!((pad.buttons, pad.left_y), (buttons, lean));
            }
            assert_eq!(flight_pad(&b, &[], seat, UiMode::None), PadState::default());
        }
        let b = parse("Horn = H\nB = H, R\nX = Ctrl, K").unwrap();
        let keys = driving_keys_of(&b);
        assert!(keys.contains(&(C::B, vec![b'R'])));
        assert!(keys.contains(&(C::X, vec![b'K'])));
        for seat in [Seat::Driver, Seat::BoatDriver] {
            let caps = driving_caps(&b, seat, PadLayout::default());
            assert_eq!(caps.driving_label(5), Some(5));
            assert_eq!(caps.driving_label(7), Some(7));
            assert_eq!(flight_pad(&b, b"HRK", seat, UiMode::None).buttons, LEFT_STICK | B | X);
        }
    }

    #[test]
    fn land_handbrake_fallbacks_respect_custom_bindings_and_explicit_routes() {
        use larp_core::pad::PadControl as C;
        let b = parse("Handbrake = J\nHorn = H\nX = J, Shift, H, WheelUp, K, L\nB = J, R\n").unwrap();
        let keys = driving_keys_of(&b);
        assert!(keys.contains(&(C::X, vec![b'K', b'L'])));
        assert!(keys.contains(&(C::B, vec![b'R'])));
        let caps = driving_caps(&b, Seat::Driver, PadLayout::default());
        assert_eq!(caps.driving_label(7), Some(7));
        assert_eq!(caps.driving_label(5), Some(5));
        let boat = driving_caps(&b, Seat::BoatDriver, PadLayout::default());
        assert_eq!(boat.driving_label(7), None);
        assert_eq!(boat.driving_label(5), None);
        for action in [6, 10, 4, 11, 9, 12] {
            let layout = PadLayout::with_routes(&[(action, 7)]);
            assert_eq!(driving_caps(&b, Seat::Driver, layout).driving_label(7), Some(action));
        }
        for text in ["X = none", "X = Space", "X = Space, Ctrl, WheelUp"] {
            let b = parse(text).unwrap();
            assert!(driving_keys_of(&b).contains(&(C::X, Vec::new())));
        }
        for text in ["X = none", "X = Space, X\nHandbrake = none", "X = Space, X\nHandbrake = J"] {
            let b = parse(text).unwrap();
            assert_eq!(driving_caps(&b, Seat::Driver, PadLayout::default()).driving_label(7), None);
        }
    }

    #[test]
    fn driving_caps_are_sourced_from_the_players_bindings() {
        use larp_core::pad::PadControl as C;
        let b = parse("Horn = none\nLS = Ctrl, Num2\nHandbrake = Z\nMoveUp = I\nMoveDown = K\nRT = P, Mouse5\n").unwrap();
        let caps = driving_keys_of(&b);
        let keys = |control| caps.iter().find(|(c, _)| *c == control).unwrap().1.clone();
        assert_eq!(keys(C::LeftStick), [0x62]);
        assert_eq!(keys(C::A), [b'Z']);
        assert_eq!(keys(C::LeftTrigger), [b'K']);
        assert_eq!(keys(C::RightTrigger), [b'I']);
        assert_eq!(keys(C::RightShoulder), [6]);

        let bumper = |text| {
            let b = parse(text).unwrap();
            let pad = eval_pad(
                &b, |vk| vk == b'Q', &[], Seat::Driver, false, false,
                UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default(),
            );
            assert_eq!(pad.buttons, RIGHT_SHOULDER);
            driving_keys_of(&b).into_iter().find(|(c, _)| *c == C::RightShoulder).unwrap().1
        };
        assert_eq!(bumper("RT = P\nRB = Q\nMoveUp = W"), [b'Q']);
        assert_eq!(bumper("RT = Mouse5\nRB = Q, Mouse5, Ctrl"), [6, b'Q']);
    }

    #[test]
    fn boat_fire_can_use_the_land_handbrake_key_and_its_cap() {
        use larp_core::pad::PadControl as C;
        let b = parse("RT = P\nRB = Space\nHandbrake = Space\n").unwrap();
        let drive = |seat, layout| {
            let pad = eval_pad(
                &b, |vk| vk == 0x20, &[], seat, false, false,
                UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls { layout, ..Default::default() },
            );
            (pad.buttons, driving_caps(&b, seat, layout))
        };
        assert!(driving_keys_of(&b).contains(&(C::A, vec![0x20])));
        let (buttons, caps) = drive(Seat::Driver, PadLayout::default());
        assert_eq!(buttons, A);
        assert_eq!(caps.driving_label(6), Some(6));
        let (buttons, caps) = drive(Seat::BoatDriver, PadLayout::default());
        assert_eq!(buttons, RIGHT_SHOULDER);
        assert_eq!(caps.driving_label(11), Some(6));
        assert_eq!(caps.driving_label(6), None);
        let (buttons, caps) = drive(Seat::BoatDriver, PadLayout::with_routes(&[(11, 7)]));
        assert_eq!(buttons, X);
        assert_eq!(caps.driving_label(7), Some(6));
        assert_eq!(caps.driving_label(11), None);

        let b = parse("RT = Mouse1\nRB = Space\nHandbrake = Space\n").unwrap();
        let caps = driving_caps(&b, Seat::BoatDriver, PadLayout::default());
        assert_eq!(caps.driving_label(11), Some(11)); // mouse still takes priority
    }

    #[test]
    fn remapped_mouse_aim_and_fire_are_separate_from_vehicle_throttle() {
        let b = parse(
            "MoveUp = W\nMoveDown = S\nLT = Mouse4, K\nRT = Mouse5\nVehicleAim = Mouse4\n",
        ).expect("custom vehicle bindings parse");
        let drive = |held_keys: &[u8], seat| {
            eval_pad(
                &b, |vk| held_keys.contains(&vk), &[], seat, false, false,
                UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default(),
            )
        };
        for seat in [Seat::Driver, Seat::BoatDriver] {
            let aim = drive(&[5, b'W'], seat);
            assert_eq!((aim.buttons, aim.left_trigger, aim.right_trigger), (0, 0.0, 1.0));
            let fire = drive(&[6, b'S'], seat);
            assert_eq!((fire.buttons, fire.left_trigger, fire.right_trigger), (RIGHT_SHOULDER, 1.0, 0.0));
            assert_eq!(drive(&[1], seat).buttons, 0);
            assert_eq!(drive(&[b'K'], seat).left_trigger, 1.0);
        }
    }

    #[test]
    fn t_joins_dpad_right_unless_bound_elsewhere() {
        let right = |b: &Bindings| {
            let mut keys: Vec<u8> = b.buttons.iter().filter(|&&(_, bit)| bit == RIGHT).map(|&(vk, _)| vk).collect();
            keys.sort_unstable();
            keys.dedup();
            keys
        };
        let b = parse(DEFAULT_BINDINGS_INI).unwrap();
        assert_eq!(right(&b), vec![0x27, b'T']);
        assert!(b.buttons.iter().any(|&(vk, bit)| vk == 0x27 && bit == RIGHT));

        let taken = format!("{DEFAULT_BINDINGS_INI}\nDpadUp = Up, T\n");
        let b = parse(&taken).unwrap();
        assert_eq!(right(&b), vec![0x27]);
        assert!(!b.buttons.iter().any(|&(vk, bit)| vk == b'T' && bit == RIGHT));

        let own = format!("{DEFAULT_BINDINGS_INI}\nDpadRight = Right, T\n");
        assert_eq!(right(&parse(&own).unwrap()), vec![0x27, b'T']);

        let mut b = parse(DEFAULT_BINDINGS_INI).unwrap();
        b.buttons.retain(|&(vk, _)| vk != b'T');
        add_t_dpad_right(DEFAULT_BINDINGS_INI, &mut b, false);
        assert_eq!(right(&b), vec![0x27]);
    }

    #[test]
    fn parse_supports_extended_keys_and_vehicle_options() {
        let b = parse(
            "KeyboardDriving = 0\n\
             VehicleAutoCenter = off\n\
             Focus = CapsLock, Mouse4\n\
             Handbrake = none\n\
             AircraftYawLeft = Mouse4\n\
             AircraftYawRight = Mouse5\n\
             RightStickMouse = LAlt\n",
        )
        .expect("extended bindings parse");
        assert!(!b.vehicle.keyboard_driving);
        assert_eq!(b.vehicle.auto_center, AutoCenterMode::Off);
        assert_eq!(b.focus, vec![0x14, 5]);
        assert_eq!(b.handbrake, 0);
        assert_eq!(b.aircraft_yaw_left, 5);
        assert_eq!(b.aircraft_yaw_right, 6);
        assert_eq!(b.right_stick_mouse, 0xA4);
    }

    #[test]
    fn ctrl_on_the_ls_line_only_crouches_and_c_keeps_the_ls_cap() {
        let b = parse("LS = Ctrl, C\nSprint = Shift\n").unwrap();
        assert_eq!(b.crouch, vec![0x11]);
        assert!(b.buttons.iter().any(|&(vk, bit)| vk == b'C' && bit == LEFT_STICK));
        assert!(!b.buttons.iter().any(|&(vk, bit)| vk == 0x11 && bit == LEFT_STICK));
        let only_ctrl = parse("LS = Ctrl\n").unwrap();
        assert!(only_ctrl.crouch.is_empty(), "LS keeps its only key");
        let explicit = parse("LS = Ctrl, C\nCrouch = V\n").unwrap();
        assert_eq!(explicit.crouch, vec![b'V']);
        let mode = parse("FocusMode = hold\n").unwrap();
        assert!(!mode.focus_toggle);
    }

    #[test]
    fn crouch_fallback_accepts_generic_control_either_side_and_c() {
        let bindings = parse(DEFAULT_BINDINGS_INI).unwrap();
        for vk in [0x11, 0xA2, 0xA3, b'C'] {
            let keys = [ks(vk)];
            let pad = eval_pad(&bindings, |key| key_held(&keys, key), &keys, Seat::None,
                false, false, UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default());
            assert_eq!(pad.buttons & LEFT_STICK, LEFT_STICK);
        }
    }

    #[test]
    fn driving_separates_horn_and_lean_and_keeps_non_modifier_ls() {
        let press = |b: &Bindings, vk| {
            let keys = [ks(vk)];
            eval_pad(
                b, |key| key_held(&keys, key), &keys, Seat::Driver, false, false,
                UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default(),
            )
        };
        for ctrl in [0xA2, 0xA3] {
            let pad = press(&stock_bindings(), ctrl);
            assert_eq!(pad.buttons, 0);
            assert_eq!(pad.left_y, -1.0);
        }
        let custom = parse("LS = Shift\nA = Shift\n").unwrap();
        assert_eq!(press(&custom, 0xA0).buttons, 0);
        let stock = stock_bindings();
        let horn = press(&stock, b'N');
        assert_eq!(horn.buttons, LEFT_STICK);
        assert_eq!(horn.left_y, 0.0);
        assert_eq!(press(&parse("Horn = none").unwrap(), b'N').buttons, 0);
        assert_eq!(press(&parse("Horn = P").unwrap(), b'P').buttons, LEFT_STICK);
        let foot = |vk| {
            let keys = [ks(vk)];
            eval_pad(
                &stock, |key| key_held(&keys, key), &keys, Seat::None, false, false,
                UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default(),
            )
        };
        assert_eq!(foot(b'N').buttons, 0);
        assert_eq!(foot(0xA2).buttons, LEFT_STICK);
        assert_eq!(press(&custom, 0xA2).buttons, 0);
        for text in ["Y = N", "Y = 0x4E"] {
            let legacy = parse(text).unwrap();
            assert_eq!(legacy.horn, 0);
            assert_eq!(press(&legacy, b'N').buttons, Y);
        }
        assert_eq!(parse("MoveUp = N").unwrap().horn, 0);
        assert_eq!(parse("Headlights = N").unwrap().horn, 0);
        assert_eq!(parse("Y = N\nHorn = N").unwrap().horn, b'N');
        let sides = parse("Horn = LCtrl\nHandbrake = LShift").unwrap();
        for (vk, button, lean) in [(0xA2, LEFT_STICK, 0.0), (0xA3, 0, -1.0), (0xA0, A, 0.0), (0xA1, 0, 1.0)] {
            let pad = press(&sides, vk);
            assert_eq!((pad.buttons, pad.left_y), (button, lean));
        }
        let generic = parse("Horn = Ctrl\nHandbrake = Shift").unwrap();
        for vk in [0xA0, 0xA1, 0xA2, 0xA3] {
            assert_eq!(press(&generic, vk).left_y, 0.0);
        }
        let numpad = parse("LS = Num2\n").unwrap();
        assert_eq!(press(&numpad, 0x62).buttons, LEFT_STICK);
    }

    #[test]
    fn minigame_fallback_sends_enter_as_a_on_foot() {
        let b = parse("A = Enter\nX = Space\nLS = Ctrl, C\nSprint = Shift\nSprintMode = holda\n")
            .expect("Omega layout parses");
        let enter = [ks(0x0d)];
        let native = eval_pad_with(&b, |vk| key_held(&enter, vk), &enter, Seat::None, false, false,
            UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default(), false, &mut GasRamp::default(), Instant::now());
        assert_eq!(native.buttons & A, 0, "Enter stays native on foot");
        let fallback = eval_pad_with(&b, |vk| key_held(&enter, vk), &enter, Seat::None, false, false,
            UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default(), true, &mut GasRamp::default(), Instant::now());
        assert_eq!(fallback.buttons & A, A, "Enter presses A in a minigame");
        let space = [ks(0x20)];
        let fallback = eval_pad_with(&b, |vk| key_held(&space, vk), &space, Seat::None, false, false,
            UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default(), true, &mut GasRamp::default(), Instant::now());
        assert_eq!(fallback.buttons & X, X, "Space presses X in a minigame");
    }

    #[test]
    fn launcher_bindings_name_is_read_after_the_runners_own() {
        let os = |v: &str| Some(std::ffi::OsString::from(v));
        assert_eq!(bindings_env(None, os("C:/p/bindings.ini"), true), Some(PathBuf::from("C:/p/bindings.ini")));
        assert_eq!(bindings_env(os("C:/a.ini"), os("C:/b.ini"), true), Some(PathBuf::from("C:/a.ini")));
        assert_eq!(bindings_env(os(""), os("C:/b.ini"), true), Some(PathBuf::from("C:/b.ini")));
        assert_eq!(bindings_env(None, os("C:/b.ini"), false), None);
        assert_eq!(bindings_env(None, None, true), None);
    }

    #[test]
    fn first_person_key_stays_out_of_the_titles_keyboard() {
        let mut keys = vec![ks(0x74), ks(b'W'), ks(0x75)];
        drop_first_person_key(&mut keys, true);
        assert_eq!(keys.iter().map(|k| k.virtual_key).collect::<Vec<_>>(), [b'W', 0x75]);
        let mut keys = vec![ks(0x74)];
        drop_first_person_key(&mut keys, false);
        assert_eq!(keys.len(), 1, "OMEGA_FIRST_PERSON_KEEP_F5=0 passes F5 on");
    }

    #[test]
    fn omega_layout_driving_sends_x_for_x_and_a_for_space() {
        let b = parse(
            "MoveUp = W\nMoveDown = S\nMoveLeft = A\nMoveRight = D\n\
             A = Enter\nB = R, Backspace\nX = Space\nY = F\nLS = Ctrl, C\n\
             Sprint = Shift\nSprintMode = holda\n",
        )
        .expect("Omega layout parses");
        let x = [ks(b'X')];
        let pad = eval_pad(&b, |vk| key_held(&x, vk), &x, Seat::Driver, false, false,
            UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default());
        assert_eq!(pad.buttons, X, "X sends X while driving");
        let on_foot = eval_pad(&b, |vk| key_held(&x, vk), &x, Seat::None, false, false,
            UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default());
        assert_eq!(on_foot.buttons & X, 0, "X stays off the pad on foot");
        let space = [ks(0x20)];
        let pad = eval_pad(&b, |vk| key_held(&space, vk), &space, Seat::Driver, false, false,
            UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default());
        assert_eq!(pad.buttons, A, "Space sends the A handbrake while driving");
    }

    #[test]
    fn cinematic_horn_yields_to_navigation_wheels_and_passenger_bindings() {
        let press = |b: &Bindings, seat, cinematic, wheel, keys: &[KeyState]| {
            eval_pad(
                b, |vk| key_held(keys, vk), keys, seat, cinematic, wheel,
                UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default(),
            )
        };
        let stock = stock_bindings();
        let pad = press(&stock, Seat::Driver, true, false, &[ks(b'N'), ks(b'W'), ks(0xA2)]);
        assert_eq!(pad.buttons, LEFT_STICK);
        assert_eq!((pad.right_trigger, pad.left_y), (1.0, -1.0));

        let shared = parse("Horn = E\nDpadRight = E, Right\nDpadDown = Down\n").unwrap();
        let e = [ks(b'E')];
        for cinematic in [false, true] {
            assert_eq!(press(&shared, Seat::Driver, cinematic, false, &e).buttons, LEFT_STICK);
            assert_eq!(press(&shared, Seat::Driver, cinematic, true, &e).buttons, RIGHT);
            assert_eq!(press(&shared, Seat::Passenger, cinematic, false, &e).buttons, RIGHT);
            let nav = press(&shared, Seat::Driver, cinematic, false, &[ks(b'E'), ks(40)]);
            assert_eq!(nav.buttons, DOWN | RIGHT);
        }
    }

    #[test]
    fn driving_remaps_gas_brake_lean_handbrake_and_cinematic_auto_drive() {
        let b = stock_bindings();
        let keys = [ks(b'W'), ks(0xA0), ks(0x20)];
        let held = |vk: u8| key_held(&keys, vk);
        let pad = eval_pad(&b, held, &keys, Seat::Driver, false, false, UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default());
        assert_eq!(pad.right_trigger, 1.0);
        assert_eq!(pad.left_trigger, 0.0);
        assert_eq!(pad.left_y, 1.0);
        assert_eq!(pad.buttons, A, "Space sends A handbrake and suppresses X");

        // Driving with Shift alone (A = Shift, Enter) leans forward without pressing A handbrake.
        let lean_only = eval_pad(
            &b,
            |vk| key_held(&[ks(0xA0)], vk),
            &[ks(0xA0)],
            Seat::Driver,
            false,
            false,
            UiMode::None,
            PadState::default(),
            0,
            [0.0; 2],
            GameplayControls::default(),
        );
        assert_eq!(lean_only.left_y, 1.0);
        assert_eq!(lean_only.buttons, 0, "Shift leans while driving without triggering A handbrake");

        // Normal driving: LMB fires RB, RMB does not brake or press LB.
        let lmb = eval_pad(&b, |vk| vk == 1, &[], Seat::Driver, false, false, UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default());
        assert_eq!(lmb.buttons, RIGHT_SHOULDER);
        assert_eq!(lmb.right_trigger, 0.0);
        let rmb = eval_pad(&b, |vk| vk == 2, &[], Seat::Driver, false, false, UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default());
        assert_eq!(rmb.buttons, 0);
        assert_eq!(rmb.left_trigger, 0.0);

        // Radial wheel suppresses LMB -> RB; Omega: the click confirms (A) there.
        let wheel = eval_pad(&b, |vk| vk == 1, &[], Seat::Driver, false, true, UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default());
        assert_eq!(wheel.buttons, A);

        // Cinematic Camera: Space yields back to X (Auto Drive), LMB/RMB stay RT/LT.
        let cin = eval_pad(
            &b,
            |vk| vk == 0x20 || vk == 1 || vk == 2,
            &[ks(0x20)],
            Seat::Driver,
            true,
            false,
            UiMode::None,
            PadState::default(),
            0,
            [0.0; 2],
            GameplayControls::default(),
        );
        assert_eq!(cin.buttons, X);
        assert_eq!((cin.left_trigger, cin.right_trigger), (1.0, 1.0));

        // Hold D-Pad Down (Quick Nav / Camera overlay) in a car yields Space -> X
        // (`CAMERA 1 / 2 / 3 [Space]`) while keeping W accelerating.
        let qnav_keys = [ks(b'W'), ks(40), ks(0x20)];
        let qnav = eval_pad(
            &b,
            |vk| key_held(&qnav_keys, vk),
            &qnav_keys,
            Seat::Driver,
            false,
            false,
            UiMode::None,
            PadState::default(),
            0,
            [0.0; 2],
            GameplayControls::default(),
        );
        assert_eq!(qnav.right_trigger, 1.0);
        assert_eq!(qnav.buttons, DOWN | X, "Hold Down + Space sends X for CAMERA 1/2/3, not A handbrake");

        // Literal X key in a car always sends Xbox X without triggering Handbrake.
        let lit_x = eval_pad(
            &b,
            |vk| vk == b'X',
            &[ks(b'X')],
            Seat::Driver,
            false,
            false,
            UiMode::None,
            PadState::default(),
            0,
            [0.0; 2],
            GameplayControls::default(),
        );
        assert_eq!(lit_x.buttons, X);
    }

    #[test]
    fn a_rebind_click_stays_suppressed_when_f10_closes_before_release() {
        let swallowed = AtomicU32::new(0);
        let captured = AtomicU8::new(0);
        for (down, up, param, vk) in [
            (wm::WM_LBUTTONDOWN, wm::WM_LBUTTONUP, 0, 1),
            (wm::WM_RBUTTONDOWN, wm::WM_RBUTTONUP, 0, 2),
            (wm::WM_MBUTTONDOWN, wm::WM_MBUTTONUP, 0, 4),
            (wm::WM_XBUTTONDOWN, wm::WM_XBUTTONUP, 1 << 16, 5),
            (wm::WM_XBUTTONDOWN, wm::WM_XBUTTONUP, 2 << 16, 6),
        ] {
            assert!(rebind_button(down, param, &swallowed, &captured));
            assert_eq!(captured.swap(0, Acquire), vk);
            assert_eq!(swallowed.load(Relaxed), 1 << vk);
            for swapped in [false, true] {
                let physical = if swapped && vk <= 2 { 3 - vk } else { vk };
                let held = logical_buttons(1 << physical, swapped);
                swallowed.fetch_and(held, Relaxed);
                assert_eq!(held & !swallowed.load(Relaxed), 0);
            }
            // Up must reach normal release handling, not be re-captured.
            assert!(!rebind_button(up, param, &swallowed, &captured));
            assert_eq!(captured.load(Acquire), 0);
            swallowed.fetch_and(0, Relaxed);
        }
    }

    #[test]
    fn a_click_that_brings_the_window_to_the_front_presses_nothing() {
        // `WM_MOUSEACTIVATE`'s lParam: the hit test, then the mouse message.
        let activate = |hit: u32, mouse: u32| ((mouse as isize) << 16) | hit as isize;
        let client = activate(wm::HTCLIENT, wm::WM_LBUTTONDOWN);
        ACTIVATING.store(0, Relaxed);
        FOCUS_CLICK.store(0, Relaxed);
        // The activating click: its down and its up are not seen.
        assert!(!focus_click(wm::WM_MOUSEACTIVATE, 0, client));
        assert_ne!(ignored_buttons() & (1 << 1), 0);
        assert!(focus_click(wm::WM_LBUTTONDOWN, 0, 0));
        assert_eq!(FOCUS_CLICK.load(Relaxed), 1 << 1);
        for (physical, swapped) in [(1, false), (2, true)] {
            let held = logical_buttons(1 << physical, swapped);
            FOCUS_CLICK.fetch_and(held, Relaxed);
            assert_eq!(held & !ignored_buttons(), 0);
        }
        assert!(focus_click(wm::WM_LBUTTONUP, 0, 0));
        assert_eq!(FOCUS_CLICK.load(Relaxed), 0);
        // The next click, in the window already in front, is a click.
        assert!(!focus_click(wm::WM_LBUTTONDOWN, 0, 0));
        assert!(!focus_click(wm::WM_LBUTTONUP, 0, 0));
        // Mouse5 (XBUTTON2) activating, then the focus lost before its up:
        // nothing stays ignored, and no later click is taken for it.
        assert!(!focus_click(wm::WM_MOUSEACTIVATE, 0, activate(wm::HTCLIENT, wm::WM_XBUTTONDOWN)));
        assert!(focus_click(wm::WM_XBUTTONDOWN, 2 << 16, 0));
        assert_eq!(FOCUS_CLICK.load(Relaxed), 1 << 6);
        assert!(!focus_click(wm::WM_KILLFOCUS, 0, 0));
        assert_eq!(FOCUS_CLICK.load(Relaxed), 0);
        assert!(!focus_click(wm::WM_RBUTTONDOWN, 0, 0));
        // A focus lost between the activation and its click: no click is eaten.
        assert!(!focus_click(wm::WM_MOUSEACTIVATE, 0, client));
        assert!(!focus_click(wm::WM_KILLFOCUS, 0, 0));
        assert!(!focus_click(wm::WM_LBUTTONDOWN, 0, 0));
        assert!(!focus_click(wm::WM_LBUTTONUP, 0, 0));
        // A framed window activated from its title bar: that click is the
        // frame's (`WM_NCLBUTTONDOWN`), and the first click inside is a click.
        assert!(!focus_click(wm::WM_MOUSEACTIVATE, 0, activate(wm::HTCAPTION, wm::WM_NCLBUTTONDOWN)));
        assert!(!focus_click(wm::WM_NCLBUTTONDOWN, 0, 0));
        assert!(!focus_click(wm::WM_LBUTTONDOWN, 0, 0));
        assert!(!focus_click(wm::WM_LBUTTONUP, 0, 0));
        assert_eq!(FOCUS_CLICK.load(Relaxed), 0);
        // Activation with no client button down must not eat the next click.
        assert!(!focus_click(wm::WM_MOUSEACTIVATE, 0, activate(wm::HTCLIENT, wm::WM_MOUSEMOVE)));
        assert!(!focus_click(wm::WM_LBUTTONDOWN, 0, 0));
        // Native bindings ignore an activating button too.
        assert!(!focus_click(wm::WM_MOUSEACTIVATE, 0, activate(wm::HTCLIENT, wm::WM_RBUTTONDOWN)));
        assert!(focus_click(wm::WM_RBUTTONDOWN, 0, 0));
        assert_ne!(ignored_buttons() & (1 << 2), 0);
        assert!(focus_click(wm::WM_RBUTTONUP, 0, 0));
        assert_eq!(ignored_buttons() & (1 << 2), 0);
    }

    #[test]
    fn controller_cursor_yields_to_keyboard_menu_and_unlock() {
        assert!(pad_cursor_hidden(false, true, false, false));
        assert!(pad_cursor_hidden(true, false, false, false));
        assert!(!pad_cursor_hidden(true, false, true, false));
        assert!(!pad_cursor_hidden(true, true, false, true));
        assert!(!pad_cursor_hidden(false, false, false, false));
    }

    #[test]
    fn boat_driver_keeps_space_as_x_jump_with_ws_throttle() {
        let b = stock_bindings();
        let keys = [ks(b'W'), ks(0x20)];
        let held = |vk: u8| key_held(&keys, vk);
        let pad = eval_pad(&b, held, &keys, Seat::BoatDriver, false, false, UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default());
        assert_eq!(pad.right_trigger, 1.0);
        assert_eq!(pad.buttons, X, "Boats keep Space as X for boat-to-boat jump");
    }

    fn flight_pad(b: &Bindings, vks: &[u8], seat: Seat, ui: UiMode) -> PadState {
        let keys: Vec<_> = vks.iter().copied().map(ks).collect();
        eval_pad(
            b, |vk| key_held(&keys, vk), &keys, seat, false, false, ui, PadState::default(),
            0, [0.0; 2], GameplayControls::default(),
        )
    }

    #[test]
    fn fixed_wing_keeps_ws_pitch_even_with_custom_throttle_bindings() {
        let defaults = parse(DEFAULT_BINDINGS_INI).unwrap();
        let custom = parse("AircraftPitchForward = Num8, Num9\nAircraftPitchBack = Num2\nRT = W, Mouse1\nLT = S, Mouse2").unwrap();
        let fly = |b: &Bindings, vks: &[u8]| {
            let keys: Vec<_> = vks.iter().copied().map(ks).collect();
            eval_pad(
                b, |vk| key_held(&keys, vk), &keys, Seat::AircraftPilot, false, false,
                UiMode::None, PadState::default(), 0, [0.0; 2],
                GameplayControls { fixed_wing: true, ..Default::default() },
            )
        };
        let axes = |pad: PadState| (pad.right_trigger, pad.left_trigger, pad.left_y, pad.right_y);
        for b in [&defaults, &custom] {
            assert_eq!(axes(fly(b, b"W")), (0.0, 0.0, 1.0, 0.0));
            assert_eq!(axes(fly(b, b"S")), (0.0, 0.0, -1.0, 0.0));
            assert_eq!(axes(fly(b, &[0xa0])), (1.0, 0.0, 0.0, 0.0));
            assert_eq!(axes(fly(b, &[0xa2])), (0.0, 1.0, 0.0, 0.0));
            assert_eq!(axes(fly(b, &[0xa0, b'S'])), (1.0, 0.0, -1.0, 0.0));
            assert_eq!(axes(fly(b, &[0xa2, b'W'])), (0.0, 1.0, 1.0, 0.0));
        }
        assert_eq!(axes(fly(&defaults, b"I")), (0.0, 0.0, 0.0, 1.0));
        assert_eq!(axes(fly(&defaults, b"K")), (0.0, 0.0, 0.0, -1.0));
    }

    #[test]
    fn aircraft_defaults_and_old_files_separate_throttle_pitch_and_gear() {
        for b in [parse(UPSTREAM_BINDINGS_INI).unwrap(), stock_bindings()] {
            let fly = |vks| flight_pad(&b, vks, Seat::AircraftPilot, UiMode::None);
            // Omega: helicopter and plane: Shift and Ctrl throttle and brake, W and S pitch
            // (the left stick's up lowers the nose), A and D roll, Q and E the rudder (X and B).
            let climb = fly(&[b'S', 0xA0]);
            assert_eq!((climb.right_trigger, climb.left_y, climb.buttons), (1.0, -1.0, 0));
            let dive = fly(&[b'W', 0xA2]);
            assert_eq!((dive.left_trigger, dive.left_y, dive.buttons), (1.0, 1.0, 0));
            assert_eq!(fly(b"W").right_trigger, 0.0);
            assert_eq!(fly(b"S").left_trigger, 0.0);
            assert_eq!(fly(b"W").left_y, 1.0);
            assert_eq!(fly(&[b'Q']).buttons, X);
            assert_eq!(fly(&[b'E']).buttons, B);
            assert_eq!(fly(b"D").left_x, 1.0);
            assert_eq!(fly(&[1]).right_trigger, 1.0);
            assert_eq!(fly(&[2]).left_trigger, 1.0);
            assert_eq!(fly(b"G").buttons, LEFT_STICK);
            assert_eq!(fly(&[13]).buttons, A);
            let overlay = fly(&[40, b'W', 0xA0, b'G', b'Q', 0x20]);
            assert_eq!((overlay.right_trigger, overlay.left_y), (1.0, 1.0));
            assert_eq!(overlay.buttons, DOWN | LEFT_STICK | RIGHT_SHOULDER | X);
            let native = b.flight.native(b.native_actions);
            assert_eq!((native.quick_throw, native.dive), (0, 0));
            assert_eq!((b.native_actions.quick_throw, b.native_actions.dive), (b'G', 0x11));
        }
    }

    #[test]
    fn aircraft_bumper_yaw_is_off_unless_explicitly_enabled() {
        assert!(!parse(DEFAULT_BINDINGS_INI).unwrap().native_actions.aircraft_bumper_yaw);
        let old = parse("AircraftYawRight = D\n").unwrap();
        assert!(!old.native_actions.aircraft_bumper_yaw);
        let enabled = parse("AircraftBumperYaw = 1\nAircraftYawRight = D\n").unwrap();
        assert!(enabled.native_actions.aircraft_bumper_yaw);
        assert_eq!(enabled.aircraft_yaw_right, old.aircraft_yaw_right);
        assert!(parse("AircraftBumperYaw = invalid\n").is_err());
    }

    #[test]
    fn native_aircraft_yaw_does_not_emit_phone_cancel_buttons() {
        let b = classic_aircraft_bindings();
        let controls = GameplayControls { aircraft_native_yaw: true, ..Default::default() };
        let press = |vks: &[u8], controls| {
            let keys: Vec<_> = vks.iter().copied().map(ks).collect();
            eval_pad(&b, |vk| key_held(&keys, vk), &keys, Seat::AircraftPilot, false, false,
                UiMode::None, PadState::default(), 0, [0.0; 2], controls)
        };
        // Holding yaw across an incoming phone call must never synthesize B.
        assert_eq!(press(b"D", controls).buttons & B, 0);
        assert_eq!(press(b"A", controls).buttons & X, 0);
        assert_eq!(press(b"D", GameplayControls::default()).buttons, B, "unavailable native routes keep the pad fallback");
        // The explicit cancel key is still available to end a call deliberately.
        assert_eq!(press(&[b'D', 8], controls).buttons, B);
        let combined = press(&[b'D', b'W', 0x64, 0x20, b'G'], controls);
        assert_eq!(combined.buttons, RIGHT_SHOULDER | LEFT_STICK);
        assert_eq!((combined.right_trigger, combined.left_x), (1.0, -1.0));
    }

    #[test]
    fn native_aircraft_yaw_uses_ini_keys_only_in_pilot_context() {
        let b = classic_aircraft_bindings();
        let cfg = b.native_actions;
        let pilot = pilot_native_settings(&b, cfg, Seat::AircraftPilot, |_| false);
        assert_eq!((pilot.aircraft_yaw_left, pilot.aircraft_yaw_right), (b'A', b'D'));
        let rebound = parse("AircraftBumperYaw = 1\nAircraftYawLeft = Z\nAircraftYawRight = T\nDpadDown = Down\n").unwrap();
        let pilot = pilot_native_settings(&rebound, cfg, Seat::AircraftPilot, |_| false);
        assert_eq!((pilot.aircraft_yaw_left, pilot.aircraft_yaw_right), (b'Z', b'T'));
        let overlay = pilot_native_settings(&rebound, cfg, Seat::AircraftPilot, |vk| vk == 40);
        assert_eq!((overlay.aircraft_yaw_left, overlay.aircraft_yaw_right), (0, 0));
        for seat in [Seat::None, Seat::Driver, Seat::BoatDriver, Seat::Passenger] {
            assert_eq!(pilot_native_settings(&b, cfg, seat, |_| true), cfg);
        }
    }

    fn classic_aircraft_ini() -> String {
        let file = UPSTREAM_BINDINGS_INI
            .replace("AircraftYawLeft = Q", "AircraftYawLeft = A")
            .replace("AircraftYawRight = E", "AircraftYawRight = D")
            .replace("AircraftPitchForward = Shift", "AircraftPitchForward = Num8")
            .replace("AircraftPitchBack = Ctrl", "AircraftPitchBack = Num5");
        format!("{file}AircraftBumperYaw = 1\nAircraftRollLeft = Num4\nAircraftRollRight = Num6\nAircraftFire = Space\n")
    }

    fn classic_aircraft_bindings() -> Bindings {
        parse(&classic_aircraft_ini()).expect("classic aircraft bindings parse")
    }

    #[test]
    fn aircraft_legacy_bindings_and_unbinds_survive_without_bumper_yaw() {
        let pilot = Seat::AircraftPilot;
        let custom = parse("MoveUp = W\nAircraftYawLeft = Z\nAircraftYawRight = T\n\
            AircraftPitchDown = Num8\nAircraftPitchUp = Num2\nAircraftGear = P").unwrap();
        let fly = |keys| flight_pad(&custom, keys, pilot, UiMode::None);
        assert_eq!(fly(b"Z").buttons, X);
        assert_eq!(fly(b"T").buttons, B);
        assert_eq!(fly(b"P").buttons, LEFT_STICK);
        assert_eq!(fly(b"QEG").buttons, 0);
        assert_eq!(fly(&[0x68]).left_y, 1.0);
        assert_eq!(fly(&[0x62]).left_y, -1.0);
        assert_eq!(fly(b"W").right_trigger, 1.0);
        assert_eq!(custom.flight_for(Seat::DronePilot, false).yaw, *b"QE");

        let cleared = parse("MoveUp = W\nAircraftYawLeft = none\nAircraftYawRight = none\n\
            AircraftPitchForward = none\nAircraftPitchBack = none\nAircraftGear = none").unwrap();
        let fly = |keys| flight_pad(&cleared, keys, pilot, UiMode::None);
        assert_eq!(fly(b"QEG").buttons, 0);
        assert_eq!(fly(&[0xA0]).left_y, 0.0);
        assert_eq!(fly(&[0xA2]).left_y, 0.0);
        assert_eq!((fly(b"W").left_y, fly(b"W").right_trigger), (1.0, 0.0));
        assert_eq!(cleared.flight.yaw, [0, 0]);
    }

    #[test]
    fn aircraft_option_only_gates_roll_fire_and_tenkeyless() {
        let ini = classic_aircraft_ini().replace("AircraftGear = G", "AircraftGear = P");
        let off = parse_bindings(&ini.replace("AircraftBumperYaw = 1", "AircraftBumperYaw = 0")
            .replace("AircraftTenkeyless = 0", "AircraftTenkeyless = 1"), true).unwrap();
        let on = parse_bindings(&ini, true).unwrap();
        let legacy = parse(ini.split_once("AircraftBumperYaw").unwrap().0).unwrap();
        let pilot = Seat::AircraftPilot;
        assert_eq!(off.axes, on.axes);
        assert_eq!((off.aircraft_yaw_left, off.aircraft_yaw_right, off.aircraft_gear, off.aircraft_fire),
                   (b'A', b'D', b'P', 0x20));
        for keys in [b"AD".as_slice(), b"QE", b"WG", b"P", b"IJKL", &[0xA0], &[0xA2], &[0x64, 0x68], &[0x20]] {
            assert_eq!(flight_pad(&off, keys, pilot, UiMode::None), flight_pad(&legacy, keys, pilot, UiMode::None), "{keys:?}");
        }
        let enabled = flight_pad(&on, &[b'D', b'W', b'P', 0x64, 0x68], pilot, UiMode::None);
        assert_eq!(enabled.buttons, B | LEFT_STICK);
        assert_eq!(enabled.right_trigger, 1.0);
        assert!(enabled.left_x < 0.0 && enabled.left_y > 0.0);
        let native_yaw = |b: &Bindings| {
            let cfg = pilot_native_settings(b, b.native_actions, pilot, |_| false);
            [cfg.aircraft_yaw_left, cfg.aircraft_yaw_right]
        };
        assert_eq!(native_yaw(&off), *b"AD");
        assert!(off.tenkeyless_flight.is_none());
        assert_eq!(off.flight.fire, 0);
        assert!(off.flight.roll.iter().all(Vec::is_empty));
        assert_eq!(native_yaw(&on), *b"AD");
    }

    #[test]
    fn drone_race_keeps_stock_controls_with_both_aircraft_options_enabled() {
        let custom = parse(&classic_aircraft_ini().replace("AircraftTenkeyless = 0", "AircraftTenkeyless = 1")
            .replace("AircraftGear = G", "AircraftGear = P")).unwrap();
        let stock = parse(UPSTREAM_BINDINGS_INI).unwrap();
        let drone = Seat::DronePilot;
        for keys in [b"WD".as_slice(), b"SA", b"E", b"Q", b"I", b"J", b"G", b"P", &[0x20], &[0xA2], &[0xA0], &[0x64, 0x68], &[0x28, b'Q']] {
            assert_eq!(flight_pad(&custom, keys, drone, UiMode::None),
                flight_pad(&stock, keys, drone, UiMode::None), "{keys:?}");
        }
        // Omega: Shift is the throttle, W the pitch.
        let throttle_and_roll = flight_pad(&custom, &[0xA0, b'D'], drone, UiMode::None);
        assert_eq!((throttle_and_roll.right_trigger, throttle_and_roll.left_x), (1.0, 1.0));
        assert_eq!(custom.flight_for(drone, false).caps, stock.flight_for(drone, false).caps);
        let yaw = |seat| {
            let cfg = pilot_native_settings(&custom, custom.native_actions, seat, |_| false);
            [cfg.aircraft_yaw_left, cfg.aircraft_yaw_right]
        };
        assert_eq!(yaw(drone), *b"QE");
        assert_eq!(yaw(Seat::AircraftPilot), *b"AD");
        assert_eq!(flight_pad(&custom, b"J", Seat::AircraftPilot, UiMode::None).left_x, -1.0);
    }

    #[test]
    fn aircraft_tenkeyless_routes_look_keys_only_during_normal_piloting() {
        let ini = classic_aircraft_ini();
        let alternate = parse(&ini.replace("AircraftTenkeyless = 0", "AircraftTenkeyless = 1")).unwrap();
        let standard = parse(&ini).unwrap();
        let sample = |b, vks: &[u8], seat, wheel, ui| {
            eval_pad(
                b, |vk| vks.contains(&vk), &[], seat, false, wheel, ui,
                PadState::default(), 0, [0.25, -0.5], GameplayControls::default(),
            )
        };
        for (key, flight_x, flight_y, look_x, look_y) in [
            (b'I', 0.0, 1.0, 0.0, 1.0),
            (b'K', 0.0, -1.0, 0.0, -1.0),
            (b'J', -1.0, 0.0, -1.0, 0.0),
            (b'L', 1.0, 0.0, 1.0, 0.0),
        ] {
            let pilot = sample(&alternate, &[key], Seat::AircraftPilot, false, UiMode::None);
            assert_eq!((pilot.left_x, pilot.left_y, pilot.right_x, pilot.right_y), (flight_x, flight_y, 0.25, -0.5));
            for (bindings, seat, wheel, ui) in [
                (&standard, Seat::AircraftPilot, false, UiMode::None),
                (&alternate, Seat::Passenger, false, UiMode::None),
                (&alternate, Seat::Driver, false, UiMode::None),
                (&alternate, Seat::None, false, UiMode::None),
                (&alternate, Seat::AircraftPilot, true, UiMode::None),
                (&alternate, Seat::AircraftPilot, false, UiMode::Menu),
            ] {
                let pad = sample(bindings, &[key], seat, wheel, ui);
                assert_eq!((pad.left_x, pad.left_y, pad.right_x, pad.right_y), (0.0, 0.0, look_x, look_y));
            }
        }
        let pilot = |vks| sample(&alternate, vks, Seat::AircraftPilot, false, UiMode::None);
        let overlay = pilot(&[b'I', 0x28]); // Down opens Quick Navigation.
        assert_eq!((overlay.left_y, overlay.right_y), (0.0, 1.0));
        let combined = pilot(b"WI");
        assert_eq!((combined.left_y, combined.right_trigger), (1.0, 1.0));
        assert_eq!(pilot(b"A").buttons, X);
        assert_eq!(pilot(b"D").buttons, B);
        assert_eq!((pilot(b"").left_x, pilot(b"").left_y), (0.0, 0.0));
        assert_eq!(pilot(&[0x64]).left_x, 0.0);
        assert_eq!(sample(&standard, &[0x64], Seat::AircraftPilot, false, UiMode::None).left_x, -1.0);
    }

    #[test]
    fn aircraft_tenkeyless_reads_custom_look_keys_and_falls_back_on_conflicts() {
        let ini = classic_aircraft_ini().replace("AircraftTenkeyless = 0", "AircraftTenkeyless = 1");
        let custom = parse(&ini.replace("LookLeft = J", "LookLeft = P")).unwrap();
        assert_eq!(flight_pad(&custom, b"P", Seat::AircraftPilot, UiMode::None).left_x, -1.0);
        for (from, to) in [
            ("LookLeft = J", "LookLeft = I"),
            ("LookLeft = J", "LookLeft = A"),
            ("LookLeft = J", "LookLeft = none"),
            ("LookUp = I", "LookUp = Mouse1"),
        ] {
            let b = parse(&ini.replace(from, to)).unwrap();
            assert!(b.aircraft_tenkeyless && b.tenkeyless_flight.is_none(), "{to}");
            assert_eq!(flight_pad(&b, &[0x64], Seat::AircraftPilot, UiMode::None).left_x, -1.0);
        }
    }

    #[test]
    fn aircraft_yaw_respects_legacy_throttle_claims_with_or_without_roll() {
        for roll in ["", "AircraftRollLeft = Num4\nAircraftRollRight = Num6\n"] {
            let text = UPSTREAM_BINDINGS_INI.replace("AircraftYawRight = E", "AircraftYawRight = W");
            let bindings = parse(&format!("{text}AircraftBumperYaw = 1\n{roll}")).unwrap();
            let pad = flight_pad(&bindings, b"W", Seat::AircraftPilot, UiMode::None);
            // Omega: W pitches with the default Shift and Ctrl throttle.
            assert_eq!((pad.right_trigger, pad.left_y), (0.0, 1.0));
            assert_eq!(pad.buttons & B, 0);
            let native = pilot_native_settings(&bindings, bindings.native_actions, Seat::AircraftPilot, |_| false);
            assert_eq!([native.aircraft_yaw_left, native.aircraft_yaw_right], [b'Q', 0]);
        }
    }

    #[test]
    fn classic_aircraft_axes_fire_and_gear_are_independent() {
        let b = classic_aircraft_bindings();
        let fly = |vks| flight_pad(&b, vks, Seat::AircraftPilot, UiMode::None);
        let state = |p: PadState| (p.left_x, p.left_y, p.left_trigger, p.right_trigger, p.buttons);
        for (vks, expected) in [
            (&b"W"[..], (0.0, 0.0, 0.0, 1.0, 0)),
            (&b"S"[..], (0.0, 0.0, 1.0, 0.0, 0)),
            (&b"A"[..], (0.0, 0.0, 0.0, 0.0, X)),
            (&b"D"[..], (0.0, 0.0, 0.0, 0.0, B)),
            (&[0x64][..], (-1.0, 0.0, 0.0, 0.0, 0)),
            (&[0x66][..], (1.0, 0.0, 0.0, 0.0, 0)),
            (&[0x68][..], (0.0, 1.0, 0.0, 0.0, 0)),
            (&[0x65][..], (0.0, -1.0, 0.0, 0.0, 0)),
            (&[0x20][..], (0.0, 0.0, 0.0, 0.0, RIGHT_SHOULDER)),
            (&b"G"[..], (0.0, 0.0, 0.0, 0.0, LEFT_STICK)),
            (&b"Q"[..], (0.0, 0.0, 0.0, 0.0, 0)),
            (&[0x64, 0x66, 0x68, 0x65][..], (0.0, 0.0, 0.0, 0.0, 0)),
        ] {
            assert_eq!(state(fly(vks)), expected, "{vks:?}");
        }
        let combined = fly(&[b'W', b'A', 0x66, 0x68, 0x20]);
        assert!(combined.left_x > 0.7 && combined.left_y > 0.7);
        assert_eq!((combined.right_trigger, combined.buttons), (1.0, X | RIGHT_SHOULDER));
        assert_eq!(fly(&[]).buttons, 0);
    }

    #[test]
    fn classic_aircraft_preserves_foot_car_boat_passenger_and_menu_inputs() {
        let original = parse(UPSTREAM_BINDINGS_INI).unwrap();
        let changed = classic_aircraft_bindings();
        let state = |p: PadState| (p.left_x, p.left_y, p.right_x, p.right_y, p.left_trigger, p.right_trigger, p.buttons);
        let keys = [b'W', b'S', b'A', b'D', b'Q', b'E', b'F', b'G', 0x20, 0xA0, 0xA2, 1, 2, 0x64, 0x66, 0x68, 0x65];
        for seat in [Seat::None, Seat::Driver, Seat::BoatDriver, Seat::Passenger] {
            for &a in &keys {
                for &b in &keys {
                    for ui in [UiMode::None, UiMode::Menu] {
                        assert_eq!(state(flight_pad(&original, &[a, b], seat, ui)),
                            state(flight_pad(&changed, &[a, b], seat, ui)));
                    }
                }
            }
        }
        // A menu opened while still seated must use the ordinary menu keys.
        for &a in &keys {
            assert_eq!(state(flight_pad(&original, &[a], Seat::AircraftPilot, UiMode::Menu)),
                state(flight_pad(&changed, &[a], Seat::AircraftPilot, UiMode::Menu)));
        }
    }

    #[test]
    fn classic_aircraft_yields_fire_to_quick_navigation_and_manual_modes() {
        let b = classic_aircraft_bindings();
        let overlay = flight_pad(&b, &[40, 0x20, b'Q', b'A', b'W', 0x66], Seat::AircraftPilot, UiMode::None);
        assert_eq!((overlay.left_x, overlay.right_trigger), (1.0, 1.0));
        assert_eq!(overlay.buttons, DOWN | X | RIGHT_SHOULDER);
        for seat in [
            control_seat(Seat::AircraftPilot, false, false, StickContext::Idle),
            control_seat(Seat::AircraftPilot, true, true, StickContext::Idle),
            control_seat(Seat::AircraftPilot, true, false, StickContext::Minigame),
        ] {
            let pad = flight_pad(&b, &[b'A', 0x20, 0x66], seat, UiMode::None);
            assert_eq!((pad.left_x, pad.buttons), (-1.0, X));
        }
        // The engine's physical/controller UI input still passes through.
        let keys = [ks(0x20)];
        let ui_pad = PadState { buttons: Y, left_trigger: 0.4, right_trigger: 0.6, ..PadState::default() };
        let pad = eval_pad(&b, |vk| key_held(&keys, vk), &keys, Seat::AircraftPilot, false, false,
            UiMode::None, ui_pad, 0, [0.0; 2], GameplayControls::default());
        assert_eq!((pad.buttons, pad.left_trigger, pad.right_trigger), (Y | RIGHT_SHOULDER, 0.4, 0.6));
    }

    #[test]
    fn aircraft_roll_edit_preserves_legacy_pitch_and_rejects_conflicts() {
        let base = "AircraftBumperYaw = 1\nMoveUp = W\nMoveDown = S\nMoveLeft = A\nMoveRight = D\nX = Space\nY = F\n";
        for extra in [
            "AircraftRollLeft = Num4", // an incomplete pair must not steal A/D
            "AircraftRollLeft = A\nAircraftRollRight = D",
            "AircraftRollLeft = Num4\nAircraftRollRight = Num4",
            "AircraftRollLeft = F3\nAircraftRollRight = Num6",
            "AircraftRollLeft = F\nAircraftRollRight = Num6",
            "AircraftRollLeft = Num4\nAircraftRollRight = G",
            "AircraftRollLeft = Num4\nAircraftRollRight = Ctrl",
        ] {
            let b = parse(&format!("{base}{extra}")).unwrap();
            assert!(b.flight.roll[0].is_empty(), "{extra}");
            assert_eq!(flight_pad(&b, b"A", Seat::AircraftPilot, UiMode::None).left_x, -1.0);
            assert!(!b.flight.pitch[0].is_empty(), "a roll edit must not remove legacy pitch");
        }
        for key in ["F", "G", "W", "F10", "Num8"] {
            let b = parse(&format!("{base}AircraftPitchForward = Num8\nAircraftPitchBack = Num5\nAircraftFire = {key}" )).unwrap();
            assert_eq!(b.flight.fire, 0, "{key}");
        }
    }

    #[test]
    fn classic_aircraft_rebind_round_trip_preserves_other_preferences() {
        let file = UPSTREAM_BINDINGS_INI.replace("VehicleAutoCenter = auto", "VehicleAutoCenter = off");
        let mut file = upsert_ini_key(&file, "AircraftBumperYaw", &[], "1");
        for (key, value) in [
            ("AircraftYawLeft", "A"), ("AircraftYawRight", "D"),
            ("AircraftPitchForward", "Num8"), ("AircraftPitchBack", "Num5"),
            ("AircraftRollLeft", "Num4"), ("AircraftRollRight", "Num6"), ("AircraftFire", "Space"),
        ] {
            assert!(CONTROLS.iter().any(|meta| meta.key == key));
            file = upsert_ini_key(&file, key, &[], value);
        }
        assert!(file.contains("VehicleAutoCenter = off"));
        let b = parse_bindings(&file, true).unwrap();
        assert_eq!((b.flight.roll[0].as_slice(), b.flight.roll[1].as_slice()), (&[0x64][..], &[0x66][..]));
        assert_eq!(b.flight.fire, 0x20);
        assert_eq!(flight_pad(&b, b"A", Seat::AircraftPilot, UiMode::None).left_x, 0.0);
    }

    #[test]
    fn aircraft_follows_rebound_keys_and_only_consumes_active_sides() {
        let b = parse(
            "MoveUp = I, Z\nMoveDown = K\nLookUp = I\nLookDown = K\nA = Shift, Enter\nLS = Ctrl, Num5\n\
             AircraftPitchForward = LShift, Num8\nAircraftPitchBack = Num2\nLandingGear = P\nQuickThrow = P",
        ).unwrap();
        let fly = |vks| flight_pad(&b, vks, Seat::AircraftPilot, UiMode::None);
        let up = fly(&[b'I', 0x62]);
        assert_eq!((up.right_trigger, up.left_y, up.right_y), (1.0, -1.0, 0.0));
        let down = fly(&[b'K', 0x68]);
        assert_eq!((down.left_trigger, down.left_y, down.right_y), (1.0, 1.0, 0.0));
        assert_eq!(fly(b"Z").right_trigger, 1.0);
        assert_eq!(fly(b"W").right_trigger, 0.0);
        assert_eq!(fly(&[0xA0]).buttons, 0);
        assert_eq!(fly(&[0xA1]).buttons, A);
        assert_eq!(fly(&[0xA0, 0xA1]).buttons, A);
        assert_eq!(fly(&[0x65]).buttons, LEFT_STICK);
        assert_eq!(fly(b"P").buttons, LEFT_STICK);
        assert_eq!(fly(b"G").buttons, 0);
        assert_eq!(b.flight.native(b.native_actions).quick_throw, 0);
        let changed = parse("aircraft_gear = P\nMoveUp = Z\nQuickThrow = G").unwrap();
        assert_eq!(changed.flight.native(changed.native_actions).quick_throw, b'G');
        let unbound = parse("AircraftGear = none\nLS = Ctrl\nMoveUp = W").unwrap();
        assert_eq!(unbound.flight.gear, 0);
        assert_eq!(flight_pad(&unbound, &[0xA2], Seat::AircraftPilot, UiMode::None).buttons, LEFT_STICK);
    }

    #[test]
    fn aircraft_invalid_pitch_pairs_keep_stick_and_do_not_steal_keys() {
        for config in [
            "AircraftPitchForward = Num8",
            "AircraftPitchBack = none",
            "AircraftPitchForward = W\nAircraftPitchBack = S",
            "AircraftPitchForward = Q\nAircraftPitchBack = E",
            "AircraftPitchForward = I\nAircraftPitchBack = K",
            "AircraftPitchForward = Shift\nAircraftPitchBack = LShift",
            "AircraftPitchForward = Num8\nAircraftPitchBack = Num8",
            "AircraftPitchForward = Num8\nAircraftPitchBack = G",
            "AircraftPitchForward = Mouse1\nAircraftPitchBack = Mouse2",
            "Y = Shift", "Y = G\nLS = Ctrl",
        ] {
            let b = parse(&format!(
                "MoveUp = W\nMoveDown = S\nLookUp = I\nLookDown = K\nRT = Mouse1\nLT = Mouse2\n{config}"
            )).unwrap();
            let pad = flight_pad(&b, b"W", Seat::AircraftPilot, UiMode::None);
            assert_eq!((pad.right_trigger, pad.left_y), (0.0, 1.0), "{config}");
        }
        let b = parse("Y = G\nLS = Ctrl").unwrap();
        assert_eq!(flight_pad(&b, b"G", Seat::AircraftPilot, UiMode::None).buttons, Y);
        assert_eq!(flight_pad(&b, &[0xA2], Seat::AircraftPilot, UiMode::None).buttons, LEFT_STICK);
    }

    #[test]
    fn aircraft_first_live_edit_preserves_the_other_pitch_direction() {
        let aliased = "MoveUp = W\nAircraftPitchUp = none\n";
        let edited = upsert_ini_key(aliased, "AircraftPitchForward", &[], "Num8");
        assert!(!edited.contains("AircraftPitchBack"));
        assert!(parse(&edited).unwrap().flight.pitch[0].is_empty());
        let roll = upsert_ini_key(aliased, "AircraftRollLeft", &[], "Num4");
        assert!(!roll.contains("LookUp"));
        let legacy = "MoveUp = W\r\nMoveDown = S\r\n# AircraftPitchBack = P\r\nLandingGear = P\r\n";
        let edited = upsert_ini_key(legacy, "AircraftPitchForward", &[], "Num8");
        let parsed = parse_bindings(&edited, true).unwrap();
        assert_eq!(parsed.flight.pitch, [vec![0x68], vec![0x11]]);
        let cleared = upsert_ini_key(&edited, "AircraftPitchBack", &[], "none");
        let saved = upsert_ini_key(&cleared, "AircraftPitchForward", &[], "LShift");
        assert!(parse_bindings(&saved, true).unwrap().axes[11].is_empty());
        let gear = CONTROLS.iter().find(|m| m.key == "AircraftGear").unwrap();
        let saved = upsert_ini_key(&saved, gear.key, gear.aliases, "G");
        assert!(!saved.contains("LandingGear = P"));
        assert_eq!(parse_bindings(&saved, true).unwrap().flight.gear, b'G');
    }

    #[test]
    fn live_panel_key_releases_and_reclaims_aircraft_bindings() {
        if !super::super::isolated_hotkeys() { return }
        let path = std::env::var_os("LARP_MNK_BINDINGS").unwrap();
        let text = "MoveUp = W\nAircraftPitchForward = F3, F12\nAircraftPitchBack = Num2\n";
        std::fs::write(&path, text).unwrap();
        let forward = || load_bindings().unwrap().flight.pitch[0].clone();
        assert_eq!(forward(), [0x7b]);
        super::super::set_perf_key(0x7b);
        assert_eq!(forward(), [0x72]);
        super::super::set_perf_key(0);
        assert_eq!(forward(), [0x72, 0x7b]);
        assert_eq!(std::fs::read_to_string(path).unwrap(), text);
    }

    #[test]
    fn aircraft_requires_reachable_pitch_and_gear_keys() {
        for key in ["F5", "F6", "F7", "F8", "F3", "F10", "LBracket", "RBracket"] {
            for (fwd, back) in [(key, "Num2"), ("Num8", key)] {
                let b = parse(&format!(
                    "MoveUp = W\nAircraftPitchForward = {fwd}\nAircraftPitchBack = {back}",
                )).unwrap();
                let pad = flight_pad(&b, b"W", Seat::AircraftPilot, UiMode::None);
                assert_eq!((pad.right_trigger, pad.left_y), (0.0, 1.0), "{fwd}, {back}");
            }
            let b = parse(&format!("LS = Ctrl\nAircraftGear = {key}")).unwrap();
            assert_eq!(b.flight.gear, 0, "{key}");
            assert!(b.flight.pitch[0].is_empty(), "{key}");
        }
        let b = parse("AircraftPitchForward = F3, Num8\nAircraftPitchBack = Num2").unwrap();
        assert_eq!(b.flight.pitch, [vec![0x68], vec![0x62]]);
    }

    #[test]
    fn flight_reserves_only_assigned_wheel_directions() {
        for (key, up, down) in [("WheelUp", true, false), ("WheelDown", false, true)] {
            let b = parse(&format!("MoveUp = W\nAircraftGear = {key}")).unwrap();
            let cfg = b.flight.native(b.native_actions);
            assert!(cfg.wheel_weapon_switch);
            assert_eq!((cfg.reserve_wheel_up, cfg.reserve_wheel_down), (up, down));
            assert!(!b.native_actions.reserve_wheel_up && !b.native_actions.reserve_wheel_down);
        }
    }

    #[test]
    fn aircraft_overrides_are_pilot_only() {
        let b = stock_bindings();
        let pilot = Seat::AircraftPilot;
        for seat in [
            Seat::Passenger, Seat::None, control_seat(pilot, false, false, StickContext::Idle),
            control_seat(pilot, true, true, StickContext::Idle),
            control_seat(pilot, true, false, StickContext::Minigame),
        ] {
            let pad = flight_pad(&b, &[b'W', 0xA0, 0xA2, b'G'], seat, UiMode::None);
            assert_eq!((pad.right_trigger, pad.left_y, pad.buttons), (0.0, 1.0, A | LEFT_STICK));
        }
        let menu = flight_pad(&b, b"WG", pilot, UiMode::Menu);
        assert_eq!((menu.right_trigger, menu.left_y, menu.buttons), (0.0, 1.0, 0));
        for seat in [Seat::Driver, Seat::BoatDriver] {
            let car = flight_pad(&b, &[b'W', 0xA2, b'G'], seat, UiMode::None);
            assert_eq!((car.right_trigger, car.left_y, car.buttons), (1.0, -1.0, 0));
        }
    }

    #[test]
    fn pilot_yaw_and_fire_prompts_match_the_keys_during_throttle() {
        use larp_core::pad::PadControl as C;
        // Shift on the LS line takes the pitch keys away from flight, so fly with a plain LS.
        let b = parse(&DEFAULT_BINDINGS_INI.replace("LS = Shift", "LS = C")).unwrap();
        let normal = bound_keys_of(&b);
        let key = |control| normal.iter().find(|(c, _)| *c == control).unwrap().1[0];
        assert_eq!(b.flight.caps.foot_label(7), Some(11));
        assert_eq!(b.flight.caps.foot_label(11), Some(7));
        let (yaw, fire) = (key(C::RightShoulder), key(C::X));
        assert_eq!((yaw, fire), (b'Q', 0x20));
        let fly = |vks: &[u8]| flight_pad(&b, vks, Seat::AircraftPilot, UiMode::None);
        for (vk, button) in [(yaw, X), (fire, RIGHT_SHOULDER)] {
            for _ in 0..2 {
                let pad = fly(&[b'W', 0xA2, vk]);
                assert_eq!((pad.buttons, pad.left_y, pad.left_trigger), (button, 1.0, 1.0));
            }
            assert_eq!(fly(b"W").buttons, 0);
            assert_eq!(fly(&[]), PadState::default());
        }
        for text in ["X = J, Space\nRB = Q", "X = Space\nRB = P", "X = Space\nRB = Q\nY = Space"] {
            let custom = parse(text).unwrap();
            assert_eq!(custom.flight.caps, larp_game::prompts::KeyCapLayout::default());
        }
    }

    #[test]
    fn aircraft_pilot_maps_q_e_to_x_b_yaw_and_space_to_shoot_and_focus() {
        let b = stock_bindings();
        let q = eval_pad(&b, |vk| vk == b'Q', &[ks(b'Q')], Seat::AircraftPilot, false, false, UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default());
        assert_eq!(q.buttons, X);
        let e = eval_pad(&b, |vk| vk == b'E', &[ks(b'E')], Seat::AircraftPilot, false, false, UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default());
        assert_eq!(e.buttons, B);
        let right = eval_pad(&b, |vk| vk == 39, &[ks(39)], Seat::AircraftPilot, false, false, UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default());
        assert_eq!(right.buttons, RIGHT);
        let space = eval_pad(&b, |vk| vk == 0x20, &[ks(0x20)], Seat::AircraftPilot, false, false, UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default());
        assert_eq!(space.buttons, RIGHT_SHOULDER);
        let focus = eval_pad(&b, |vk| vk == 0x14, &[ks(0x14)], Seat::None, false, false, UiMode::None, PadState::default(), 0, [0.0; 2], GameplayControls::default());
        assert_eq!(focus.buttons, LEFT_STICK | RIGHT_STICK);

        // Hold D-Pad Down in aircraft yields Space -> X (CAMERA 1/2/3) and Q -> RB (MARKERS).
        let air_qnav = eval_pad(
            &b,
            |vk| vk == 40 || vk == 0x20 || vk == b'Q',
            &[ks(40), ks(0x20), ks(b'Q')],
            Seat::AircraftPilot,
            false,
            false,
            UiMode::None,
            PadState::default(),
            0,
            [0.0; 2],
            GameplayControls::default(),
        );
        assert_eq!(air_qnav.buttons, DOWN | X | RIGHT_SHOULDER);
    }

    #[test]
    fn controller_prompts_are_independent_of_keyboard_input() {
        for (style, expected) in [
            ("xbox", PromptMode::Xbox),
            ("playstation", PromptMode::PlayStation),
            ("auto", PromptMode::Auto),
            ("keys", PromptMode::Auto),
        ] {
            let b = parse(&format!("Enabled = 0\nPrompts = {style}")).unwrap();
            assert_eq!(controller_prompts(&b), expected);
            assert!(!b.enabled);
        }
    }

    #[test]
    fn launcher_key_labels_work_in_bindings_ini() {
        use larp_core::pad::PadControl;

        for (alias, canonical, vk) in [
            ("MB4", "Mouse4", 5),
            ("mb5", "Mouse5", 6),
            ("Bksp", "Backspace", 8),
        ] {
            let text = format!("B = R, {alias}\nHorn = {alias}\n");
            let b = parse_bindings(&text, true).unwrap();
            assert!(bound_keys_of(&b).contains(&(PadControl::B, vec![b'R', vk])));
            assert_eq!(flight_pad(&b, &[vk], Seat::None, UiMode::Menu).buttons, B);
            assert_eq!(b.horn, vk);
            assert_eq!(vk_name(vk), canonical);
        }
        assert!(parse("B = MB6").is_err());
    }

    #[test]
    fn vk_name_round_trips_and_default_bindings_and_upsert_work() {
        for vk in [1u8, 2, 4, 5, 6, 8, 9, 13, 16, 17, 18, 0x14, 27, 32, 37, 38, 39, 40, b'A', b'Z', b'0', b'9', 0x60, 0x69, 0x70, 0x7B, 0xA0, 0xA5, 0xDB, 0xDD] {
            let name = vk_name(vk);
            assert_eq!(key(&name), Some(vk), "round-trip failed for {vk:#x} ({name})");
        }
        let parsed = parse(DEFAULT_BINDINGS_INI).expect("DEFAULT_BINDINGS_INI must parse");
        assert!(parsed.vehicle.keyboard_driving);
        assert_eq!(parsed.vehicle.auto_center, AutoCenterMode::Auto);
        assert_eq!(parsed.sprint_mode, SprintMode::Console);
        assert_eq!(parsed.sprint, vec![0x10]);
        assert_eq!(parsed.focus, vec![0x14]);
        assert_eq!(parsed.aircraft_yaw_left, b'Q');
        assert_eq!(parsed.aircraft_yaw_right, b'E');

        let updated = upsert_ini_key("# keep comment\nYawLeft = Q\nInvertY = 0\n", "AircraftYawLeft", &["YawLeft"], "Z");
        assert!(updated.contains("# keep comment"));
        assert!(updated.contains("AircraftYawLeft = Z"));
        assert!(!updated.contains("YawLeft = Q"));
        let cleared = parse("X = none\nRT = unbound\n").expect("unbound buttons/axes parse");
        assert!(!cleared.buttons.iter().any(|&(_, bit)| bit == X));
        assert!(cleared.axes[1].is_empty());

        use larp_core::pad::PadControl as C;
        let bound = bound_keys_of(&parsed);
        let keys_of = |c: C| bound.iter().find(|(k, _)| *k == c).map(|(_, v)| v.clone()).unwrap_or_default();
        assert_eq!(keys_of(C::A), vec![13], "A prompts show Enter; console sprint is not an A key");
        assert_eq!(keys_of(C::X), vec![32]);
        assert_eq!(keys_of(C::Y), vec![b'F']);
        assert_eq!(keys_of(C::RightTrigger), vec![1]);
        assert_eq!(keys_of(C::LeftTrigger), vec![2]);
        assert_eq!(keys_of(C::LeftStickUp), vec![b'W']);
        assert_eq!(keys_of(C::Right), vec![39, b'T'], "T joins D-Pad Right after the arrow");
        assert!(keys_of(C::RightStickUp).is_empty());

        // Legacy v2026.12.05 bindings.ini (Enabled, MouseSensitivity, unknown keys, [section]) parses cleanly.
        let legacy = parse(
            "[Controls]\n\
             Enabled = on\n\
             MouseSensitivity = 0.0020\n\
             InvertY = off\n\
             VehicleAutoCenter = on\n\
             MenuMouse = on\n\
             Prompts = auto\n\
             UnknownLegacyKey = 123\n\
             A = Shift, Enter\n\
             LookUp = I\n",
        )
        .expect("legacy v2026.12.05 bindings.ini parses");
        assert!(legacy.enabled);
        assert_eq!(legacy.aim.sensitivity, Some(0.0020));
        assert_eq!(legacy.vehicle.auto_center, AutoCenterMode::On);
        assert_eq!(legacy.axes[9], vec![b'I']);

        let disabled = parse("Enabled = off\nA = Shift\n").expect("Enabled=off parses");
        assert!(!disabled.enabled);

        // Fallback path resolution checks package root, exe dir, and auto-create target.
        let tmp = std::env::temp_dir().join(format!("larp-mnk-resolve-{}", std::process::id()));
        let bin = tmp.join("bin");
        let lad = tmp.join("lad");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(tmp.join("options.ini"), "frame_rate = 60\n").unwrap();
        // No bindings.ini anywhere -> chooses package root beside options.ini to auto-create.
        assert_eq!(
            resolve_bindings_path(None, Some(&bin), Some(&lad)),
            (tmp.join("bindings.ini"), false)
        );
        // Dropping bindings.ini beside bin\larp.exe (old v2026.12.05 habit) is found automatically.
        std::fs::write(bin.join("bindings.ini"), "A = Shift\n").unwrap();
        assert_eq!(
            resolve_bindings_path(None, Some(&bin), Some(&lad)),
            (bin.join("bindings.ini"), true)
        );
        // Package root bindings.ini takes precedence over bin\bindings.ini.
        std::fs::write(tmp.join("bindings.ini"), "A = Shift\n").unwrap();
        assert_eq!(
            resolve_bindings_path(None, Some(&bin), Some(&lad)),
            (tmp.join("bindings.ini"), true)
        );
        // IJKL provides the minigame right-stick fallback in the default layout.
        assert_eq!(&parsed.axes[6..10], &[vec![b'J'], vec![b'L'], vec![b'K'], vec![b'I']]);

        // Positional 360-degree virtual stick holds exact angle steady when mouse stops,
        // clamps radially to the unit circle, and slides smoothly around the perimeter.
        let mut ms = Mouse::default();
        ms.update_positional_stick([200, 0], 0.135);
        assert!((ms.stick[0] - 1.0).abs() < 1e-5 && ms.stick[1].abs() < 1e-5);
        // Zero mouse movement must keep the exact held position (never snap back to 0).
        ms.update_positional_stick([0, 0], 0.135);
        assert!((ms.stick[0] - 1.0).abs() < 1e-5 && ms.stick[1].abs() < 1e-5);
        // Moving diagonally up-left pulls cleanly inside/along the unit circle.
        ms.update_positional_stick([-100, -100], 0.135);
        assert!(ms.stick[0].hypot(ms.stick[1]) <= 1.0 + 1e-5);
        assert!(ms.stick[1] > 0.0);

        // Diagonal WASD left stick normalizes cleanly to unit circle (radius 1.0, not sqrt(2)).
        let diag = eval_pad(
            &parsed,
            |vk| vk == b'W' || vk == b'D',
            &[ks(b'W'), ks(b'D')],
            Seat::None,
            false,
            false,
            UiMode::None,
            PadState::default(),
            0,
            [0.0; 2],
            GameplayControls::default(),
        );
        assert!((diag.left_x.hypot(diag.left_y) - 1.0).abs() < 1e-4);

        // Scripted/cinematic vehicle camera keeps W/S on left_y when Shift/Ctrl are not held.
        let cin_ws = eval_pad(
            &parsed,
            |vk| vk == b'W',
            &[ks(b'W')],
            Seat::Driver,
            true,
            false,
            UiMode::None,
            PadState::default(),
            0,
            [0.0; 2],
            GameplayControls::default(),
        );
        assert_eq!(cin_ws.right_trigger, 1.0);
        assert_eq!(cin_ws.left_y, 1.0);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn switch_shoulder_suppresses_x_only_while_aiming_on_foot_and_native_actions_parse() {
        let b = parse(&DEFAULT_BINDINGS_INI.replace("X = Space\n", "X = Space, X\n")).expect("bindings with Xbox X and native shoulder swap parse");
        assert!(b.native_actions.enabled);
        assert!(b.native_actions.wheel_weapon_switch);
        assert_eq!(b.native_actions.headlights, b'H');
        assert_eq!(b.native_actions.quick_throw, b'G');
        assert_eq!(b.native_actions.switch_shoulder, b'X');
        assert_eq!(b.native_actions.dive, 0x11);
        assert_eq!(b.native_actions.vehicle_aim, 2);

        // Patch 152: five more native keys, each free of every other binding and each switchable off.
        let n = b.native_actions;
        assert_eq!(
            (n.camera_view, n.look_behind, n.radio_next, n.radio_prev, n.holster, n.prev_weapon),
            (b'V', b'B', 0xBE, 0xBC, b'Z', 5)
        );
        for vk in [n.camera_view, n.look_behind, n.radio_next, n.radio_prev, n.holster, n.prev_weapon] {
            assert!(
                !b.buttons.iter().any(|&(k, _)| k == vk)
                    && !b.axes.iter().any(|axis| axis.contains(&vk))
                    && !b.sprint.contains(&vk)
                    && !b.focus.contains(&vk)
                    && ![b.horn, b.handbrake, b.aircraft_yaw_left, b.aircraft_yaw_right, b.aircraft_gear,
                        b.right_stick_mouse, n.headlights, n.quick_throw, n.switch_shoulder, n.dive, n.vehicle_aim]
                        .contains(&vk),
                "native key {vk:#x} clashes with another binding"
            );
        }
        let off = parse(&DEFAULT_BINDINGS_INI.replace("CameraView = V", "CameraView = none").replace("Holster = Z", "Holster = G")).unwrap();
        assert_eq!((off.native_actions.camera_view, off.native_actions.holster), (0, b'G'));

        // Aiming on foot (Mouse2 + X): X is suppressed from Xbox X so only native shoulder swap fires.
        let aim_x = eval_pad(
            &b,
            |vk| vk == 2 || vk == b'X',
            &[ks(b'X')],
            Seat::None,
            false,
            false,
            UiMode::None,
            PadState::default(),
            0,
            [0.0; 2],
            GameplayControls { shoulder_bound: true, ..Default::default() },
        );
        assert_eq!(aim_x.left_trigger, 1.0);
        assert_eq!(aim_x.buttons & X, 0, "X must not send Xbox X while aiming on foot");

        // Aiming on foot (Mouse2 + Space): Space still sends Xbox X (combat roll / jump).
        let aim_space = eval_pad(
            &b,
            |vk| vk == 2 || vk == 0x20,
            &[ks(0x20)],
            Seat::None,
            false,
            false,
            UiMode::None,
            PadState::default(),
            0,
            [0.0; 2],
            GameplayControls::default(),
        );
        assert_eq!(aim_space.buttons & X, X);

        // Walking without aiming (X alone): X still sends Xbox X normally.
        let walk_x = eval_pad(
            &b,
            |vk| vk == b'X',
            &[ks(b'X')],
            Seat::None,
            false,
            false,
            UiMode::None,
            PadState::default(),
            0,
            [0.0; 2],
            GameplayControls::default(),
        );
        assert_eq!(walk_x.buttons & X, X);

        // When NativeActions = 0, aiming + X keeps Xbox X untouched.
        let off = parse("NativeActions = 0\nWheelWeaponSwitch = 0\nLT = Mouse2\nX = Space, X\n")
            .expect("native actions off parses");
        assert!(!off.native_actions.enabled);
        assert!(!off.native_actions.wheel_weapon_switch);
        let off_aim_x = eval_pad(
            &off,
            |vk| vk == 2 || vk == b'X',
            &[ks(b'X')],
            Seat::None,
            false,
            false,
            UiMode::None,
            PadState::default(),
            0,
            [0.0; 2],
            GameplayControls::default(),
        );
        assert_eq!(off_aim_x.buttons & X, X);
    }

    #[test]
    fn a_late_poll_keeps_two_wheel_notches_apart() {
        let mut w = Wheel::default();
        w.scroll(2 * WHEEL_DELTA);
        assert_eq!(w.poll(0), Some(WHEEL_UP));
        // The poll thread stalls past both the press and its gap.
        let late = WHEEL_PULSE_MS + WHEEL_GAP_MS;
        assert_eq!(w.poll(late), None);
        assert_eq!(w.poll(late + 1), Some(WHEEL_UP));
        assert_eq!(w.poll(late + 1 + WHEEL_PULSE_MS), None);
    }

    #[test]
    fn a_repeated_late_poll_still_shows_release_before_the_next_notch() {
        let mut w = Wheel::default();
        w.scroll(2 * WHEEL_DELTA);
        assert_eq!(w.poll(0), Some(WHEEL_UP));
        let late = WHEEL_PULSE_MS + WHEEL_GAP_MS;
        // Two reads at the same late stamp both see the release.
        assert_eq!(w.poll(late), None);
        assert_eq!(w.poll(late), None);
        // One millisecond on, exactly one queued notch appears.
        assert_eq!(w.poll(late + 1), Some(WHEEL_UP));
        assert_eq!(w.poll(late + 1 + WHEEL_PULSE_MS), None);
        assert_eq!(w.poll(late + 1 + WHEEL_PULSE_MS + WHEEL_GAP_MS + 1), None);
    }

    #[test]
    fn gas_ramp_is_off_by_default_and_passes_the_key_through() {
        let b = parse("").expect("empty file parses");
        assert_eq!((b.vehicle.gas_rise_ms, b.vehicle.gas_fall_ms), (0, 250));
        let (mut ramp, start) = (GasRamp::default(), Instant::now());
        assert_eq!(ramp.step(start, 1.0, 0, 250), 1.0);
        assert_eq!(ramp.step(start + std::time::Duration::from_millis(16), 0.0, 0, 250), 0.0);
    }

    #[test]
    fn gas_ramp_settings_parse_and_reject_bad_values() {
        let b = parse("GasRiseMs = 700\nGasFallMs = 0\n").expect("ramp settings parse");
        assert_eq!((b.vehicle.gas_rise_ms, b.vehicle.gas_fall_ms), (700, 0));
        let alias = parse("gas_rise_ms = 400\ngas_fall_ms = 100\n").expect("snake_case aliases parse");
        assert_eq!((alias.vehicle.gas_rise_ms, alias.vehicle.gas_fall_ms), (400, 100));
        assert!(parse("GasRiseMs = fast\n").is_err());
        assert!(parse("GasRiseMs = -5\n").is_err());
        assert!(parse("GasFallMs = 5001\n").is_err());
    }

    #[test]
    fn gas_ramp_rises_over_the_configured_time_and_a_tap_stays_light() {
        use std::time::Duration;
        let (mut ramp, start) = (GasRamp::default(), Instant::now());
        let at = |ms| start + Duration::from_millis(ms);
        // 10 ms frames, key held: half throttle after half the 800 ms rise, full after all of it.
        let mut level = 0.0;
        for frame in 0..=40 {
            level = ramp.step(at(frame * 10), 1.0, 800, 250);
        }
        assert!((level - 0.5).abs() < 0.05, "half way: {level}");
        for frame in 41..=90 {
            level = ramp.step(at(frame * 10), 1.0, 800, 250);
        }
        assert_eq!(level, 1.0);

        // A 160 ms tap peaks well below full throttle, then falls back to zero.
        let mut tap = GasRamp::default();
        let mut peak = 0.0f32;
        for frame in 0..=16 {
            peak = peak.max(tap.step(at(frame * 10), 1.0, 800, 250));
        }
        assert!(peak > 0.1 && peak < 0.3, "light tap: {peak}");
        let mut released = peak;
        for frame in 17..=50 {
            released = tap.step(at(frame * 10), 0.0, 800, 250);
        }
        assert_eq!(released, 0.0);
    }

    #[test]
    fn gas_ramp_falls_at_once_when_fall_is_zero_and_limits_hitches() {
        use std::time::Duration;
        let (mut ramp, start) = (GasRamp::default(), Instant::now());
        ramp.step(start, 1.0, 500, 0);
        // A 2 s stall counts as one 100 ms frame, so it cannot jump to full gas.
        let level = ramp.step(start + Duration::from_secs(2), 1.0, 500, 0);
        assert!((level - 0.2).abs() < 0.01, "hitch limited: {level}");
        assert_eq!(ramp.step(start + Duration::from_millis(2010), 0.0, 500, 0), 0.0);
    }

    #[test]
    fn gas_ramp_routes_only_cars_and_boats_in_the_world() {
        let routed = |seat, in_world, wheel, nav, cinematic| routes_driving(seat, in_world, wheel, nav, cinematic);
        assert!(routed(Seat::Driver, true, false, false, false));
        assert!(routed(Seat::BoatDriver, true, false, false, false));
        for seat in [Seat::None, Seat::AircraftPilot, Seat::Passenger] {
            assert!(!routed(seat, true, false, false, false), "{seat:?}");
        }
        assert!(!routed(Seat::Driver, false, false, false, false), "not in the world");
        assert!(!routed(Seat::Driver, true, true, false, false), "radial wheel");
        assert!(!routed(Seat::Driver, true, false, true, false), "quick navigation");
        assert!(!routed(Seat::Driver, true, false, false, true), "cinematic camera");
    }

    #[test]
    fn remapped_mouse_fire_is_instant_even_when_keyboard_gas_is_ramped() {
        let b = parse("GasRiseMs = 700\nMoveUp = W\nMoveDown = S\nRT = Mouse1\n").unwrap();
        let mut ramp = GasRamp::default();
        let start = Instant::now();
        let mut drive = |ms, keys: &[u8], layout| {
            eval_pad_at(
                &b, |key| keys.contains(&key), &[], Seat::Driver, false, false, UiMode::None,
                PadState::default(), 0, [0.0; 2], GameplayControls { layout, ..Default::default() },
                &mut ramp, start + Duration::from_millis(ms),
            )
        };
        let digital = PadLayout::with_routes(&[(10, 6), (6, 10), (12, 7), (11, 12)]);
        let pad = drive(0, &[b'W', 1], digital);
        assert_eq!((pad.buttons, pad.right_trigger), (X, 1.0));
        assert_eq!(drive(10, b"W", digital).right_trigger, 0.0);
        assert_eq!(drive(20, &[1], digital).right_trigger, 1.0);
        assert_eq!(drive(30, &[], digital).right_trigger, 0.0);

        let swapped = PadLayout::with_routes(&[(12, 9), (9, 7), (11, 12)]);
        drive(40, b"W", swapped);
        let pad = drive(110, &[b'W', 1], swapped);
        assert!((pad.left_trigger - 0.1).abs() < 0.001);
        assert_eq!(pad.right_trigger, 1.0);
        assert_eq!(drive(120, b"W", swapped).right_trigger, 0.0);
        assert_eq!(drive(130, &[], PadLayout::default()).right_trigger, 0.0);
    }

    #[test]
    fn keyboard_gas_coasts_without_easing_brakes_ui_or_mouse_bindings() {
        let b = parse("GasRiseMs = 500\nMoveUp = W, Mouse4\nMoveDown = S\nRT = Mouse1, G\n").unwrap();
        let mut ramp = GasRamp::default();
        let start = Instant::now();
        let mut drive = |ms, keys: &[u8], ui_pad| {
            eval_pad_at(
                &b, |key| keys.contains(&key), &[], Seat::BoatDriver, false, false, UiMode::None,
                ui_pad, 0, [0.0; 2], GameplayControls::default(), &mut ramp, start + Duration::from_millis(ms),
            )
        };
        let idle = PadState::default();
        drive(0, b"W", idle);
        assert!((drive(100, b"W", idle).right_trigger - 0.2).abs() < 0.001);
        assert!((drive(200, b"G", idle).right_trigger - 0.4).abs() < 0.001);
        let coast = drive(250, b"S", idle);
        assert_eq!(coast.left_trigger, 1.0);
        assert!((coast.right_trigger - 0.2).abs() < 0.001);
        assert_eq!(drive(300, &[], PadState { right_trigger: 0.75, ..idle }).right_trigger, 0.75);
        assert_eq!(drive(310, &[5], idle).right_trigger, 1.0);
        assert_eq!(drive(320, &[], idle).right_trigger, 0.0);
        assert_eq!(drive(420, &[5, b'W'], idle).right_trigger, 1.0);
        assert!((drive(520, b"W", idle).right_trigger - 0.4).abs() < 0.001);
    }

    #[test]
    fn unlocked_cursor_polls_preserve_keyboard_gas_and_stronger_pad_pressure() {
        let mut b = stock_bindings();
        b.vehicle.gas_rise_ms = 500;
        let start = Instant::now();
        let buttons = MouseButtons::default();
        for (seat, layout, left) in [
            (Seat::Driver, PadLayout::default(), false),
            (Seat::BoatDriver, PadLayout::with_routes(&[(12, 9), (9, 12)]), true),
        ] {
            let mut mouse = Mouse::default();
            let mut taps = Taps::default();
            let mut poll = |ms, down, pressure| {
                let now = start + Duration::from_millis(ms);
                let hwnd = std::ptr::dangling_mut::<u8>() as HWND;
                mouse.sync_window(hwnd as usize, &buttons, &mut taps);
                let typed = eval_pad_at(
                    &b, |key| down && key == b'W', &[], seat, false, false, UiMode::None,
                    PadState::default(), 0, mouse.stick, GameplayControls { layout, ..Default::default() },
                    &mut mouse.gas, now,
                );
                let physical = PadState { left_trigger: pressure, right_trigger: pressure, ..Default::default() };
                let pad = mouse.finish_sample(typed, false).merge(physical, &mut taps, ms * 1000);
                if left { pad.left_trigger } else { pad.right_trigger }
            };
            assert_eq!(poll(0, true, 0.0), 0.0);
            assert!((poll(100, true, 0.0) - 0.2).abs() < 0.001);
            assert_eq!(poll(200, true, 1.0), 1.0);
            assert!((poll(300, true, 0.1) - 0.6).abs() < 0.001);
            assert_eq!(poll(350, false, 0.8), 0.8);
            assert!((poll(400, false, 0.0) - 0.2).abs() < 0.001);
            buttons.lose_focus();
            assert_eq!(poll(410, true, 0.0), 0.0);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn eval_pad_at(
        b: &Bindings, held: impl Fn(u8) -> bool, keys: &[KeyState], seat: Seat, cinematic: bool, wheel: bool,
        ui: UiMode, ui_pad: PadState, sprint: u32, stick: [f32; 2], controls: GameplayControls,
        ramp: &mut GasRamp, now: Instant,
    ) -> PadState {
        eval_pad_with(b, held, keys, seat, cinematic, wheel, ui, ui_pad, sprint, stick, controls, false, ramp, now)
    }

    #[test]
    fn trigger_merge_preserves_exact_pressure_outside_the_gas_route() {
        let mut mouse = Mouse::default();
        mouse.triggers.mode = TriggerMode::Scripted;
        mouse.triggers.level = [0.2, 0.3];
        let physical = PadState { left_trigger: 0.8, right_trigger: 0.9, ..Default::default() };
        let pad = mouse.finish_sample(PadState::default(), false).merge(physical, &mut Taps::default(), 0);
        assert_eq!((pad.left_trigger, pad.right_trigger), (0.2, 0.3));
    }

    #[test]
    fn gas_ramp_resets_on_focus_loss_and_route_changes() {
        let mut b = stock_bindings();
        b.vehicle.gas_rise_ms = 500;
        let buttons = MouseButtons::default();
        let mut mouse = Mouse::default();
        let mut taps = Taps::default();
        let start = Instant::now();
        let mut drive = |ms, seat, wheel| {
            mouse.sync_window(1, &buttons, &mut taps);
            eval_pad_at(
                &b, |key| key == b'W', &[], seat, false, wheel, UiMode::None, PadState::default(),
                0, [0.0; 2], GameplayControls::default(), &mut mouse.gas, start + Duration::from_millis(ms),
            ).right_trigger
        };
        assert_eq!(drive(0, Seat::Driver, false), 0.0);
        assert!(drive(100, Seat::Driver, false) > 0.0);
        buttons.lose_focus();
        assert_eq!(drive(110, Seat::Driver, false), 0.0);
        assert!(drive(210, Seat::Driver, false) > 0.0);
        assert_eq!(drive(220, Seat::BoatDriver, false), 0.0);
        assert!(drive(320, Seat::BoatDriver, false) > 0.0);
        assert_eq!(drive(330, Seat::BoatDriver, true), 1.0);
        assert_eq!(drive(340, Seat::BoatDriver, false), 0.0);
    }
}
