//! The settings menu over the game: toggled with F1, driven by a pad's
//! d-pad or left stick, A and B and the shoulders, or by the keyboard's
//! arrows, Enter, Escape, Tab and the page keys (`crate::modules::gameinput`
//! gives the buttons held at each of its polls). The menu takes the input
//! while open and through release of the closing press. Other held inputs
//! can delay handoff only briefly. Drawn by `larp_gpu::overlay`.

mod fov;
mod kbm;
mod launcher_rows;

use std::time::{Duration, Instant};

use larp_game::settings::{Page, Target, When};
use larp_gpu::overlay::{self, Band, Panel, Row, Span, Tone};
use larp_gpu::playtest::Switch;

use crate::modules::gameinput::mnk;
use crate::vehicle::AutoCenterMode;

use super::{Pick, QUEUED, State, file, save_choice, state};

/// The menu's actions, as bits of what is held.
pub const UP: u32 = 1;
pub const DOWN: u32 = 2;
pub const LEFT: u32 = 4;
pub const RIGHT: u32 = 8;
pub const CONFIRM: u32 = 0x10;
pub const BACK: u32 = 0x20;
pub const PREV_PAGE: u32 = 0x40;
pub const NEXT_PAGE: u32 = 0x80;
pub const TOGGLE: u32 = 0x100;
/// F7 switches the `first_person` option even when the menu is closed.
pub const FIRST_PERSON: u32 = 0x200;
/// Keep each host slot and the selected HID input distinct from Escape
/// until we compute navigation edges. Only the closing sources get a hold.
pub(crate) const PAD_BACK: u32 = 0x400;
pub(crate) const BACK_PADS: usize = 5;
pub(crate) const SCRIPT_BACK: u32 = PAD_BACK << BACK_PADS;
/// Omega: Tab moves focus to the page tabs (bit above the back sources).
pub const TAB_FOCUS: u32 = 0x1_0000;
const BACK_SOURCES: u32 = BACK | SCRIPT_BACK | (((1 << BACK_PADS) - 1) * PAD_BACK);

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct BackPads {
    pub held: u32,
    pub ids: [u64; BACK_PADS],
}

const DIRECTIONS: u32 = UP | DOWN | LEFT | RIGHT;
/// A direction held repeats after this, then this often.
const REPEAT_AFTER: Duration = Duration::from_millis(350);
const REPEAT_EVERY: Duration = Duration::from_millis(90);
/// Bound the wait for neutral input after closing (#1078, @oVolkra's #1118).
const SWALLOW_MAX: Duration = Duration::from_millis(250);

const COLUMNS: u16 = 76;
/// Options shown at once; the list scrolls past them.
const VISIBLE: usize = 9;
const LABEL_AT: u16 = 2;
const VALUE_AT: u16 = 34;
const WHEN_AT: u16 = 60;
/// Rows of the selected option's description.
const ABOUT_ROWS: usize = 5;
/// Rows of when its change takes effect.
const EFFECT_ROWS: usize = 4;

/// The launcher's settings pages, under its names and in its order.
const TABS: [&str; 15] = [
    "Picture", "Neural Rendering", "Screen effects", "Lighting", "Reflections", "Frame generation", "Game quality",
    "Game", "Controls", "Display and info", "Stats panel", "Memory", "Runner and launch", "Advanced", "DualSense",
];
const CONTROLS_PAGE: usize = 8;
/// The controller's options and what each of its buttons presses.
const DUALSENSE_PAGE: usize = 14;
const PAGE_COUNT: usize = TABS.len();
const ADVANCED_PAGE: usize = 13;
/// The pages as the menu shows them: as they are numbered.
pub(super) const PAGE_ORDER: [usize; PAGE_COUNT] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14];

fn next_page(page: usize, forward: bool) -> usize {
    let at = PAGE_ORDER.iter().position(|&p| p == page).unwrap_or(0);
    PAGE_ORDER[(at + if forward { 1 } else { PAGE_COUNT - 1 }) % PAGE_COUNT]
}

/// A row's description, past the grid's edge: only Omega's menu draws it.
fn help(text: &str) -> Span {
    span(COLUMNS, text, Tone::Dim)
}

/// The page a setting is on: the launcher's (`PREVIEW_SECTIONS` in its app.js).
pub(super) fn option_page(setting: &larp_game::settings::Setting) -> usize {
    match setting.key {
        key if key.starts_with("neural_rendering") => 1,
        "depth_of_field" | "vignette" | "aim_vignette" | "dark_edges" | "heat_haze" | "motion_blur"
        | "motion_blur_limit" | "motion_blur_scale" | "color_filter" => 2,
        "gamma" | "lighting_quality" | "directional_shadow_quality" | "local_shadow_quality"
        | "volumetrics_quality" | "volumetrics_lighting_quality" | "water_lighting_quality" | "bvh_quality"
        | "global_illumination_quality" | "rt_directional_shadows" => 3,
        "reflection_quality" | "mirror_quality" | "ssro_sample_count" | "water_reflection_res_x"
        | "water_reflection_res_y" | "water_reflection_ssr" | "full_reflections" | "raw_reflections" => 4,
        "frame_generation" | "frame_generator" | "frame_warp" | "frame_warp_reach" | "reflex" => 5,
        "draw_scale" | "crowd_density" | "traffic_density" | "taa" | "scaling_mode" => 6,
        "first_person" | "first_person_fov" | "rain_fix" => 7,
        "left_stick_sensitivity" | "left_stick_curve" | "right_stick_sensitivity" | "right_stick_curve" => CONTROLS_PAGE,
        key if key.starts_with("controller_gyro") => CONTROLS_PAGE,
        "display_mode" | "hdr" | "vsync" | "discord_presence" | "sync_interval" | "frame_pacing"
        | "hdr_peak_brightness" | "hdr_black_level" | "hdr_brightness" | "hdr_paper_white" => 9,
        "stats_transparency" | "stats_in_bar" | "perf_alerts" | "panel_scale" | "panel_key" => 10,
        "manual_mip_bias" => 0,
        _ if setting.page == Page::Controller => DUALSENSE_PAGE,
        _ if setting.page == Page::Untested => 6,
        _ => 0,
    }
}

const AIM_SENS_STEPS: &[f32] = &[
    0.0004, 0.0006, 0.0008, 0.0010, 0.0012, 0.0015, 0.0018, 0.0022, 0.0026, 0.0030, 0.0040, 0.0050,
    0.0060,
];

const STICK_SENS_STEPS: &[f32] = &[0.045, 0.075, 0.100, 0.135, 0.175, 0.220, 0.280, 0.350];

#[derive(Clone, Copy, Debug)]
enum ControlRow {
    AimSensitivity,
    StickSensitivity,
    InvertY,
    SprintMode,
    FocusMode,
    KeyboardDriving,
    VehicleAutoCenter,
    NativeActions,
    WheelWeaponSwitch,
    AutoPadLayout,
    PromptStyle,
    MenuMouse,
    /// One of `launcher_rows::ROWS`.
    Launcher(usize),
    /// A gyro aiming option, by its key in [`GYRO_KEYS`].
    Gyro(usize),
    /// Classic (bindings.ini) or the native preview.
    NativeMode,
    NativeEditor,
    Bind(usize),
    ResetDefaults,
}

/// The gyro aiming options, on the Controls page beside the DualSense rows.
const GYRO_KEYS: [&str; 7] = [
    "controller_gyro_aiming", "controller_gyro_sensitivity", "controller_gyro_vertical",
    "controller_gyro_axis", "controller_gyro_invert", "controller_gyro_pause", "controller_gyro_steady",
];

fn gyro_setting(i: usize) -> &'static larp_game::settings::Setting {
    larp_game::settings::SETTINGS
        .iter()
        .find(|s| s.key == GYRO_KEYS[i])
        .expect("a gyro option has its setting")
}

/// The chosen choice of gyro option `i`; `None` leaves the default.
fn gyro_chosen(i: usize) -> Option<usize> {
    let def = gyro_setting(i);
    let Target::Controller(option) = def.target else { return None };
    let value = crate::modules::gameinput::options::chosen(option)?;
    def.choices.iter().position(|c| (c.value - f64::from(value)).abs() < 1e-4)
}

fn gyro_rows() -> impl Iterator<Item = ControlRow> {
    (0..GYRO_KEYS.len()).map(ControlRow::Gyro)
}

fn control_rows() -> Vec<ControlRow> {
    // With the native keys running, the classic keys are off and their rows do nothing.
    if crate::mod_input::loaded() && !mnk::enabled() {
        return std::iter::once(ControlRow::PromptStyle)
            .chain(launcher_rows::on(CONTROLS_PAGE).map(ControlRow::Launcher))
            .chain(gyro_rows())
            .collect();
    }
    let mut rows = vec![
        ControlRow::Bind(0),
        ControlRow::Bind(1),
        ControlRow::NativeMode,
        ControlRow::NativeEditor,
        ControlRow::AimSensitivity,
        ControlRow::StickSensitivity,
        ControlRow::InvertY,
        ControlRow::SprintMode,
        ControlRow::FocusMode,
        ControlRow::KeyboardDriving,
        ControlRow::VehicleAutoCenter,
        ControlRow::NativeActions,
        ControlRow::WheelWeaponSwitch,
        ControlRow::AutoPadLayout,
        ControlRow::PromptStyle,
        ControlRow::MenuMouse,
    ];
    rows.extend(launcher_rows::on(CONTROLS_PAGE).map(ControlRow::Launcher));
    rows.extend(gyro_rows());
    for i in 2..mnk::CONTROLS.len() {
        rows.push(ControlRow::Bind(i));
    }
    rows.push(ControlRow::ResetDefaults);
    rows
}

fn nearest_idx(steps: &[f32], cur: f32) -> usize {
    steps
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (*a - cur).abs().total_cmp(&(*b - cur).abs()))
        .map_or(0, |(i, _)| i)
}

#[derive(Debug)]
struct Rebind {
    control_idx: usize,
    /// Wait for the Enter/A press that started rebinding to be released first.
    wait_release: bool,
    /// A key already down when capture starts is not the player's next press.
    ignored: Vec<u8>,
}

impl Rebind {
    fn next_key(&mut self, raw_vks: &[u8]) -> Option<u8> {
        self.ignored.retain(|key| raw_vks.contains(key));
        let mut fresh = raw_vks.iter().copied().filter(|vk| *vk != 0 && !self.ignored.contains(vk));
        fresh.clone().find(|&vk| !matches!(vk, 0x10..=0x12 | 0xA0..=0xA5)).or_else(|| fresh.next())
    }
}

struct CloseHold {
    /// Only closing buttons held continuously since close can outlast the deadline.
    sources: u32,
    deadline: Instant,
}

#[derive(Default)]
pub(super) struct Menu {
    open: bool,
    page: usize,
    tabs_focused: bool,
    /// Per page: the option the cursor is on and the first one shown.
    cursor: [usize; PAGE_COUNT],
    top: [usize; PAGE_COUNT],
    /// While a value is being chosen: its index in the option's picks
    /// (0 the default on settings pages).
    edit: Option<usize>,
    /// Present only while the FOV row is visible in the Picture panel.
    slider: Option<fov::Slider>,
    /// While listening for a key or Mouse1..Mouse5 click to rebind.
    rebind: Option<Rebind>,
    /// The native keys editor, when it is up.
    editor: Option<kbm::Editor>,
    /// What was held at the last poll.
    held: u32,
    back_ids: [u64; BACK_PADS],
    /// The direction repeating and when it repeats next.
    repeat: Option<(u32, Instant)>,
    swallow: Option<CloseHold>,
    /// A line for the next panel (status / feedback note).
    note: Option<String>,
    /// Whether a PlayStation controller is connected (the DualSense tab).
    playstation: bool,
}

/// All launcher choices except the private INI options. A number past the
/// options is one of `launcher_rows::ROWS`.
fn on_page(s: &State, page: usize) -> Vec<usize> {
    (0..s.opts.len())
        .filter(|&i| option_page(s.opts[i].def) == page && !s.opts[i].def.ini_only() && s.opts[i].def.key != "desired_fps")
        .chain(launcher_rows::on(page).map(|i| s.opts.len() + i))
        .chain((0..live_switches(page).len()).map(|i| s.opts.len() + launcher_rows::ROWS.len() + i))
        .collect()
}

/// The switches that can be set while the game runs (`crate::live`), on the Advanced page after the
/// launcher's rows.
fn live_switches(page: usize) -> Vec<Switch> {
    if page == ADVANCED_PAGE && crate::live::enabled() { larp_gpu::playtest::switches() } else { Vec::new() }
}

fn switch_text(switch: &Switch) -> &'static str {
    match (switch.held, switch.rest) {
        (Some(true), _) => "on",
        (Some(false), _) => "off",
        (None, true) => "default (on)",
        (None, false) => "default (off)",
    }
}

fn switch_about(switch: &Switch) -> String {
    format!("Test switch, for comparing with and without. Changes at once and lasts until the game closes ({}).", switch.variable)
}

/// How a value of so many choices is drawn: "on" as a switch only where "off" is all there is besides.
fn value_tone(choices: usize) -> Tone {
    if choices > 2 { Tone::Choice } else { Tone::Value }
}

/// Default, off, on, and round again.
fn next_side(held: Option<bool>, forward: bool) -> Option<bool> {
    match (held, forward) {
        (None, true) | (Some(true), false) => Some(false),
        (Some(false), true) | (None, false) => Some(true),
        (Some(true), true) | (Some(false), false) => None,
    }
}

fn index(pick: Pick) -> usize {
    pick.map_or(0, |i| i + 1)
}

fn pick(index: usize) -> Pick {
    index.checked_sub(1)
}

/// Hide Native when the active profile, output or backend cannot use it.
fn hidden(def: &larp_game::settings::Setting, index: usize) -> bool {
    matches!(def.target, Target::UpscalerScale)
        && pick(index).is_some_and(|i| def.choices[i].value == 1.0)
        && !larp_gpu::dlss::native_available()
}

/// The next choice from `from` by `step` (1 or `n - 1`) of `n`, past those
/// the menu leaves out.
/// The value cell of `opt`. Upscaler mode's native choice is named for the
/// card: DLAA is NVIDIA's, and only with DLSS. The file keeps `native`.
fn shown(opts: &[super::Opt], opt: &super::Opt) -> String {
    let value = |o: &super::Opt| o.menu_env().map(|e| e.1).or_else(|| o.wanted.map(|i| o.def.choices[i].value));
    if opt.def.target == Target::UpscalerScale && value(opt) == Some(1.0) {
        let upscaler = opts.iter().find(|o| o.def.target == Target::Upscaler);
        let dlss = upscaler.is_none_or(|o| value(o).is_none_or(|v| v == 1.0));
        return native_label(larp_gpu::host_on_nvidia() && dlss).to_owned();
    }
    opt.menu_env().map_or_else(|| opt.text(opt.wanted), |(text, _)| text.clone())
}

fn native_label(dlaa: bool) -> &'static str {
    if dlaa { "Native (DLAA)" } else { "Native" }
}

/// An on/off setting as a switch: whether it is on, the file's value or what
/// stands in for it, and the choice that turns it over. None for other settings,
/// and while the title's own value is not known.
fn switch(opt: &super::Opt) -> Option<(bool, usize)> {
    let choices = opt.def.choices;
    let find = |text| choices.iter().position(|c| c.text == text);
    let (off, on) = (find("off")?, find("on")?);
    if choices.len() != 2 {
        return None;
    }
    let text = opt.text(opt.wanted);
    let shown = text.split_once('(').map_or(text.as_str(), |(_, inside)| inside.trim_end_matches(')'));
    match shown {
        "on" => Some((true, off)),
        "off" => Some((false, on)),
        _ => None,
    }
}

fn step_choice(def: &larp_game::settings::Setting, from: usize, step: usize, n: usize) -> usize {
    let mut at = from;
    for _ in 0..n {
        at = (at + step) % n;
        if !hidden(def, at) {
            break;
        }
    }
    at
}

/// Whether the menu is on screen. A poll can still be taken just after it
/// closes; this is false by then.
pub(crate) fn is_open() -> bool {
    state().as_ref().is_some_and(|s| s.menu.open)
}

/// The menu's share of a poll of the input (without raw keyboard keys).
pub fn input(held: u32, anything: bool) -> bool {
    input_with_keys(held, anything, &[])
}

/// The menu's share of a poll of the input: `held` actions, `anything` pressed,
/// and `raw_vks` (currently held keyboard virtual keys for live key rebinding).
/// Returns true if the title is to get no input from this poll.
pub fn input_with_keys(held: u32, anything: bool, raw_vks: &[u8]) -> bool {
    input_with_pad_ids(held, anything, raw_vks, [0; BACK_PADS]).0
}

/// Return full capture and the individual closing presses still hidden
/// from gameplay together, using the same poll and connection identities.
pub(crate) fn input_with_pad_ids(held: u32, anything: bool, raw_vks: &[u8], ids: [u64; BACK_PADS]) -> (bool, u32) {
    let mut guard = state();
    let Some(s) = guard.as_mut() else {
        return (false, 0);
    };
    let taken = poll_with_pad_ids(s, held, anything, raw_vks, ids);
    (taken, s.menu.swallow.as_ref().map_or(0, |hold| hold.sources))
}

fn poll_with_pad_ids(s: &mut State, held: u32, anything: bool, raw_vks: &[u8], ids: [u64; BACK_PADS]) -> bool {
    // Retire a replaced connection permanently, even if it returns during grace.
    // Leave the navigation mask alone so uninterrupted B is still one Back edge.
    if let Some(hold) = &mut s.menu.swallow {
        for (slot, (&old, &new)) in s.menu.back_ids.iter().zip(&ids).enumerate() {
            if old != new {
                hold.sources &= !(PAD_BACK << slot);
            }
        }
    }
    s.menu.back_ids = ids;
    poll(s, held, anything, raw_vks)
}

/// The menu sound for newly `pressed` actions: move (1), select (2) or back (3).
fn cue(open: bool, pressed: u32) -> Option<u8> {
    if pressed & TOGGLE != 0 {
        Some(if open { 3 } else { 2 })
    } else if !open {
        None
    } else if pressed & BACK != 0 {
        Some(3)
    } else if pressed & CONFIRM != 0 {
        Some(2)
    } else {
        (pressed & (UP | DOWN | LEFT | RIGHT | PREV_PAGE | NEXT_PAGE) != 0).then_some(1)
    }
}

#[test]
fn menu_presses_have_sounds() {
    assert_eq!(cue(false, DOWN), None);
    assert_eq!(cue(false, TOGGLE), Some(2));
    assert_eq!(cue(true, TOGGLE), Some(3));
    assert_eq!(cue(true, DOWN), Some(1));
    assert_eq!(cue(true, CONFIRM), Some(2));
    assert_eq!(cue(true, BACK), Some(3));
}

fn poll(s: &mut State, held: u32, anything: bool, raw_vks: &[u8]) -> bool {
    // Switching between Escape and B without releasing both is still one
    // Back action, but a different button must not prolong the closing press.
    let escape_pressed = held & BACK != 0 && s.menu.held & BACK == 0;
    let mut pressed = held & !s.menu.held & !BACK_SOURCES;
    if held & BACK_SOURCES != 0 && s.menu.held & BACK_SOURCES == 0 {
        pressed |= BACK;
    }
    s.menu.held = held;
    if let Some(sound) = cue(s.menu.open, pressed) {
        crate::menu_sounds::request(sound);
    }

    // F10 is reserved even while waiting for Enter/A to go up or capturing
    // a new binding. Neither a stuck key nor a simultaneous click can trap it.
    if pressed & TOGGLE != 0 {
        if s.menu.open {
            close_with(s, TOGGLE);
        } else {
            s.menu.open = true;
            s.menu.tabs_focused = true;
            mnk::release_for_overlay_pointer();
            overlay::omega_menu::set_interactive(true, mnk::overlay_pointer_anchor());
            s.menu.swallow = None;
            let direction = pressed & DIRECTIONS;
            if direction != 0 { act_on(s, direction); }
            show(s);
        }
        return true;
    }

    if s.menu.open
        && let Some(mut editor) = s.menu.editor.take()
    {
        mnk::poll_overlay_pointer();
        let click = match overlay::omega_menu::take_click() {
            Some(overlay::omega_menu::Hit::Keys(click)) => Some(click),
            _ => None,
        };
        // Hover changes redraw with the rest of the poll.
        let _ = overlay::omega_menu::take_hover_changed();
        let wheel = overlay::omega_menu::take_scroll();
        if editor.poll(pressed, held, escape_pressed, raw_vks, click, wheel) {
            editor.show();
            s.menu.editor = Some(editor);
            show(s);
        } else {
            larp_gpu::overlay::kbm_editor::set(None);
            show(s);
        }
        return true;
    }

    // While listening for a rebind, capture the next keyboard key or Mouse1..Mouse5 click.
    if s.menu.open
        && let Some(rb) = &mut s.menu.rebind
    {
        // A fresh Escape cancels even on the exact poll that releases
        // Enter/A. Otherwise it becomes an ignored key and a later click
        // or keystroke can silently save a binding.
        if rb.wait_release && !escape_pressed {
            mnk::set_capturing_rebind(false);
            let _ = mnk::take_rebind_mouse_vk();
            if held & CONFIRM == 0 {
                rb.wait_release = false;
                rb.ignored.extend_from_slice(raw_vks);
                mnk::set_capturing_rebind(true);
            }
            return true;
        }
        let mouse = mnk::take_rebind_mouse_vk();
        let key_vk = if escape_pressed { Some(0x1b) } else { mouse.or_else(|| rb.next_key(raw_vks)) };
        if let Some(vk) = key_vk {
            mnk::set_capturing_rebind(false);
            let meta = mnk::CONTROLS[rb.control_idx];
            // The next poll uses rising edges against this poll's held mask.
            // The captured key cannot navigate or repeat until pressed again.
            s.menu.rebind = None;
            s.menu.repeat = None;
            if vk == 0x1B /* Esc */ {
                s.menu.note = Some("Rebind cancelled.".to_owned());
            } else if vk == 0x2E /* Delete */ {
                s.menu.note = Some(match mnk::set_binding(meta.key, None) {
                    Ok(path) => format!(
                        "Cleared {} (saved {}).",
                        meta.label,
                        path.file_name().and_then(|n| n.to_str()).unwrap_or("bindings.ini")
                    ),
                    Err(e) => format!("Cleared {}, could not save ({e}).", meta.label),
                });
            } else {
                let name = mnk::vk_name(vk);
                s.menu.note = Some(match mnk::set_binding(meta.key, Some(vk)) {
                    Ok(path) => format!(
                        "Bound {} -> {name} ({}).",
                        meta.label,
                        path.file_name().and_then(|n| n.to_str()).unwrap_or("bindings.ini")
                    ),
                    Err(e) => format!("Could not bind {} -> {name} ({e}).", meta.label),
                });
            }
            show(s);
        }
        return true;
    }

    if pressed & FIRST_PERSON != 0
        && let Some(o) = s.opts.iter().position(|o| o.def.target == Target::FirstPerson)
    {
        change(s, o, Some(usize::from(!crate::firstperson::on())));
        if s.menu.open {
            show(s);
        }
    }
    if !s.menu.open {
        if let Some(hold) = &mut s.menu.swallow {
            hold.sources &= held;
            if anything && Instant::now() < hold.deadline {
                return true;
            }
            // The grace period is bounded even if Escape, F10 or a single
            // pad's B never comes up. GameInput filters just those sources.
            if hold.sources == 0 {
                s.menu.swallow = None;
            }
        }
        return false;
    }
    mnk::poll_overlay_pointer();
    if let Some(hit) = overlay::omega_menu::take_click() {
        click(s, hit);
        if s.menu.open { show(s); }
        return true;
    }
    if overlay::omega_menu::take_hover_changed() && pressed == 0 {
        let hover = overlay::omega_menu::hovered();
        if let Some(overlay::omega_menu::Hit::Row(slot) | overlay::omega_menu::Hit::Choice(slot, _)) =
            hover
        {
            focus_row(s, slot);
        }
        show(s);
    }
    let wheel = overlay::omega_menu::take_scroll();
    if wheel != 0 {
        let page = s.menu.page;
        let count = if page == CONTROLS_PAGE { control_rows().len() } else { on_page(s, page).len() };
        let max_top = count.saturating_sub(VISIBLE);
        let top = &mut s.menu.top[page];
        let next_top = top.saturating_add_signed(-(wheel as isize) * 3).min(max_top);
        if max_top == 0 || next_top == *top {
            return true;
        }
        *top = next_top;
        s.menu.tabs_focused = false;
        s.menu.cursor[page] = s.menu.cursor[page].clamp(*top, (*top + VISIBLE - 1).min(count.saturating_sub(1)));
        show(s);
        return true;
    }
    let now = Instant::now();
    let mut act = pressed;
    match s.menu.repeat {
        _ if pressed & DIRECTIONS != 0 => {
            let d = pressed & DIRECTIONS;
            s.menu.repeat = Some((d & d.wrapping_neg(), now + REPEAT_AFTER));
        }
        Some((d, _)) if held & d == 0 => s.menu.repeat = None,
        Some((d, at)) if now >= at => {
            act |= d;
            s.menu.repeat = Some((d, now + REPEAT_EVERY));
        }
        _ => {}
    }
    if act != 0 {
        overlay::omega_menu::clear_hover();
        act_on(s, act);
        if s.menu.open {
            show(s);
        }
    } else if fov::mouse(s) {
        show(s);
    }
    true
}

fn click(s: &mut State, hit: overlay::omega_menu::Hit) {
    use overlay::omega_menu::Hit;
    match hit {
        Hit::Close | Hit::Save => close(s),
        Hit::Theme(index) => {
            overlay::omega_menu::pick_theme(index);
        }
        Hit::SaveAndClose => {
            close(s);
            overlay::close_start_window();
        }
        Hit::Restart => {
            let Some(path) = std::env::var_os("OMEGA_PREVIEW_RESTART_REQUEST") else { return };
            if let Err(error) = std::fs::write(path, "restart\n") {
                s.menu.note = Some(format!("Could not request a restart: {error}"));
                return;
            }
            close(s);
            overlay::close_start_window();
        }
        Hit::Page(next) => {
            s.menu.tabs_focused = true;
            s.menu.page = next_page(s.menu.page, next);
        }
        Hit::Tab(page) if page < PAGE_COUNT => {
            s.menu.tabs_focused = true;
            s.menu.page = page;
        }
        Hit::Choice(slot, next) if focus_row(s, slot) => {
            act_on(s, if next { RIGHT } else { LEFT });
        }
        Hit::Row(slot) if focus_row(s, slot) => {
            let action = s.menu.page == CONTROLS_PAGE
                && control_rows().get(s.menu.cursor[CONTROLS_PAGE])
                    .is_some_and(|&row| control_choice_count(row) == 0);
            act_on(s, if action { CONFIRM } else { RIGHT });
        }
        _ => {}
    }
}

fn focus_row(s: &mut State, slot: usize) -> bool {
    let page = s.menu.page;
    let at = s.menu.top[page] + slot;
    let count = if page == CONTROLS_PAGE { control_rows().len() } else { on_page(s, page).len() };
    if at >= count {
        return false;
    }
    if s.menu.tabs_focused || s.menu.cursor[page] != at {
        s.menu.note = None;
        s.menu.tabs_focused = false;
        s.menu.cursor[page] = at;
    }
    true
}

fn close(s: &mut State) {
    close_with(s, BACK_SOURCES);
}

fn close_with(s: &mut State, sources: u32) {
    overlay::omega_menu::set_interactive(false, None);
    fov::cancel(s);
    s.menu.slider = None;
    mnk::set_capturing_rebind(false);
    s.menu.editor = None;
    larp_gpu::overlay::kbm_editor::set(None);
    s.menu.open = false;
    s.menu.tabs_focused = false;
    s.menu.edit = None;
    s.menu.rebind = None;
    s.menu.repeat = None;
    s.menu.note = None;
    s.menu.swallow = Some(CloseHold {
        sources: s.menu.held & sources,
        deadline: Instant::now() + SWALLOW_MAX,
    });
    overlay::hide();
}

fn control_choice_count(row: ControlRow) -> usize {
    match row {
        ControlRow::AimSensitivity => AIM_SENS_STEPS.len(),
        ControlRow::StickSensitivity => STICK_SENS_STEPS.len(),
        ControlRow::InvertY
        | ControlRow::KeyboardDriving
        | ControlRow::NativeActions
        | ControlRow::AutoPadLayout
        | ControlRow::MenuMouse
        | ControlRow::FocusMode
        | ControlRow::NativeMode
        | ControlRow::WheelWeaponSwitch => 2,
        ControlRow::Launcher(i) => launcher_rows::ROWS[i].choices.len(),
        ControlRow::Gyro(i) => gyro_setting(i).choices.len(),
        ControlRow::SprintMode => mnk::SprintMode::ALL.len(),
        ControlRow::VehicleAutoCenter => 3,
        ControlRow::PromptStyle => mnk::PromptMode::ALL.len(),
        ControlRow::Bind(_) | ControlRow::ResetDefaults | ControlRow::NativeEditor => 0,
    }
}

fn control_current_idx(row: ControlRow) -> usize {
    match row {
        ControlRow::AimSensitivity => nearest_idx(AIM_SENS_STEPS, mnk::aim_sensitivity()),
        ControlRow::StickSensitivity => nearest_idx(STICK_SENS_STEPS, mnk::stick_sensitivity()),
        ControlRow::InvertY => usize::from(mnk::invert_y()),
        ControlRow::FocusMode => usize::from(mnk::focus_toggle()),
        ControlRow::NativeMode => usize::from(mnk::kbm::profile().native),
        ControlRow::SprintMode => mnk::SprintMode::ALL
            .iter()
            .position(|&m| m == mnk::sprint_mode())
            .unwrap_or(0),
        ControlRow::KeyboardDriving => usize::from(mnk::keyboard_driving_setting()),
        ControlRow::VehicleAutoCenter => match mnk::vehicle_auto_center_mode() {
            AutoCenterMode::Off => 0,
            AutoCenterMode::Auto => 1,
            AutoCenterMode::On => 2,
        },
        ControlRow::NativeActions => usize::from(mnk::native_actions_enabled()),
        ControlRow::WheelWeaponSwitch => usize::from(mnk::wheel_weapon_switch_enabled()),
        ControlRow::AutoPadLayout => usize::from(mnk::auto_pad_layout_enabled()),
        ControlRow::PromptStyle => mnk::PromptMode::ALL
            .iter()
            .position(|&m| m == mnk::prompt_mode())
            .unwrap_or(0),
        ControlRow::MenuMouse => usize::from(mnk::menu_mouse_enabled()),
        ControlRow::Launcher(i) => launcher_rows::ROWS[i].current(),
        ControlRow::Gyro(i) => gyro_chosen(i).unwrap_or(0),
        ControlRow::Bind(_) | ControlRow::ResetDefaults | ControlRow::NativeEditor => 0,
    }
}

#[cfg_attr(not(test), allow(dead_code))]
fn control_choice_text(row: ControlRow, idx: usize) -> String {
    match row {
        ControlRow::AimSensitivity => {
            format!("{:.4}", AIM_SENS_STEPS[idx.min(AIM_SENS_STEPS.len() - 1)])
        }
        ControlRow::StickSensitivity => {
            format!("{:.3}", STICK_SENS_STEPS[idx.min(STICK_SENS_STEPS.len() - 1)])
        }
        ControlRow::InvertY
        | ControlRow::KeyboardDriving
        | ControlRow::NativeActions
        | ControlRow::AutoPadLayout
        | ControlRow::MenuMouse
        | ControlRow::WheelWeaponSwitch => {
            if idx != 0 { "on" } else { "off" }.to_owned()
        }
        ControlRow::SprintMode => mnk::SprintMode::ALL
            .get(idx)
            .copied()
            .unwrap_or_default()
            .as_str()
            .to_owned(),
        ControlRow::FocusMode => if idx != 0 { "toggle" } else { "hold" }.to_owned(),
        ControlRow::NativeMode => if idx != 0 { "native (preview)" } else { "classic" }.to_owned(),
        ControlRow::VehicleAutoCenter => match idx {
            0 => "off",
            1 => "auto (1.5s)",
            _ => "on",
        }
        .to_owned(),
        ControlRow::PromptStyle => mnk::PromptMode::ALL
            .get(idx)
            .copied()
            .unwrap_or_default()
            .as_str()
            .to_owned(),
        ControlRow::Launcher(i) => launcher_rows::ROWS[i].choices[idx].1.to_owned(),
        ControlRow::Gyro(i) => gyro_setting(i).choices[idx].text.to_owned(),
        ControlRow::Bind(_) | ControlRow::ResetDefaults | ControlRow::NativeEditor => String::new(),
    }
}

fn apply_control_choice(s: &mut State, row: ControlRow, idx: usize) {
    let file_label = |p: &std::path::Path| {
        p.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("bindings.ini")
            .to_owned()
    };
    let res = match row {
        ControlRow::AimSensitivity => {
            let v = AIM_SENS_STEPS[idx.min(AIM_SENS_STEPS.len() - 1)];
            mnk::set_aim_sensitivity(v).map(|p| format!("AimSensitivity -> {v:.4} ({})", file_label(&p)))
        }
        ControlRow::StickSensitivity => {
            let v = STICK_SENS_STEPS[idx.min(STICK_SENS_STEPS.len() - 1)];
            mnk::set_stick_sensitivity(v).map(|p| format!("Sensitivity -> {v:.3} ({})", file_label(&p)))
        }
        ControlRow::InvertY => {
            let on = idx != 0;
            mnk::set_invert_y(on).map(|p| {
                format!("InvertY -> {} ({})", if on { "on" } else { "off" }, file_label(&p))
            })
        }
        ControlRow::SprintMode => {
            let mode = mnk::SprintMode::ALL.get(idx).copied().unwrap_or_default();
            mnk::set_sprint_mode(mode)
                .map(|p| format!("SprintMode -> {} ({})", mode.as_str(), file_label(&p)))
        }
        ControlRow::FocusMode => {
            let on = idx != 0;
            mnk::set_focus_toggle(on).map(|p| {
                format!("FocusMode -> {} ({})", if on { "toggle" } else { "hold" }, file_label(&p))
            })
        }
        ControlRow::NativeMode => {
            let on = idx != 0;
            s.menu.note = Some(mnk::kbm::set_mode(on).map_or_else(|e| e, |()| {
                if on { "Keyboard and mouse: native (preview)." } else { "Keyboard and mouse: classic." }.to_owned()
            }));
            return;
        }
        ControlRow::KeyboardDriving => {
            let on = idx != 0;
            mnk::set_keyboard_driving(on).map(|p| {
                format!("KeyboardDriving -> {} ({})", if on { "on" } else { "off" }, file_label(&p))
            })
        }
        ControlRow::VehicleAutoCenter => {
            let mode = match idx {
                0 => AutoCenterMode::Off,
                1 => AutoCenterMode::Auto,
                _ => AutoCenterMode::On,
            };
            mnk::set_vehicle_auto_center_mode(mode)
                .map(|p| format!("VehicleAutoCenter -> {} ({})", mode.as_str(), file_label(&p)))
        }
        ControlRow::NativeActions => {
            let on = idx != 0;
            mnk::set_native_actions_enabled(on).map(|p| {
                format!("NativeActions -> {} ({})", if on { "on" } else { "off" }, file_label(&p))
            })
        }
        ControlRow::WheelWeaponSwitch => {
            let on = idx != 0;
            mnk::set_wheel_weapon_switch_enabled(on).map(|p| {
                format!(
                    "WheelWeaponSwitch -> {} ({})",
                    if on { "on" } else { "off" },
                    file_label(&p)
                )
            })
        }
        ControlRow::AutoPadLayout => {
            let on = idx != 0;
            mnk::set_auto_pad_layout(on).map(|p| {
                format!("AutoPadLayout -> {} ({})", if on { "on" } else { "off" }, file_label(&p))
            })
        }
        ControlRow::PromptStyle => {
            let mode = mnk::PromptMode::ALL.get(idx).copied().unwrap_or_default();
            mnk::set_prompt_mode(mode).map(|p| {
                format!("Prompts -> {} (next start, {})", mode.as_str(), file_label(&p))
            })
        }
        ControlRow::MenuMouse => {
            let on = idx != 0;
            mnk::set_menu_mouse(on).map(|p| {
                format!("MenuMouse -> {} (next start, {})", if on { "on" } else { "off" }, file_label(&p))
            })
        }
        ControlRow::Bind(_)
        | ControlRow::Launcher(_)
        | ControlRow::Gyro(_)
        | ControlRow::ResetDefaults
        | ControlRow::NativeEditor => return,
    };
    s.menu.note = Some(match res {
        Ok(msg) => msg,
        Err(e) => format!("Could not save bindings.ini ({e})."),
    });
}

fn act_on_controls(s: &mut State, act: u32) {
    let list = control_rows();
    let at = s.menu.cursor[CONTROLS_PAGE].min(list.len().saturating_sub(1));
    let Some(&row) = list.get(at) else { return };
    s.menu.note = None;

    if act & UP != 0 {
        s.menu.cursor[CONTROLS_PAGE] = (at + list.len() - 1) % list.len();
    } else if act & DOWN != 0 {
        s.menu.cursor[CONTROLS_PAGE] = (at + 1) % list.len();
    } else if act & PREV_PAGE != 0 {
        s.menu.page = next_page(s.menu.page, false);
    } else if act & NEXT_PAGE != 0 {
        s.menu.page = next_page(s.menu.page, true);
    } else if act & (LEFT | RIGHT) != 0 {
        let count = control_choice_count(row);
        if let ControlRow::Launcher(i) = row {
            change_launcher(s, i, act & RIGHT != 0);
        } else if let ControlRow::Gyro(i) = row {
            if let Some(o) = s.opts.iter().position(|o| o.def.key == GYRO_KEYS[i]) {
                let def = s.opts[o].def;
                let count = def.choices.len() + 1;
                let step = if act & LEFT != 0 { count - 1 } else { 1 };
                let next = step_choice(def, index(s.opts[o].wanted), step, count);
                change(s, o, pick(next));
            }
        } else if count != 0 && mnk::enabled() {
            let step = if act & LEFT != 0 { count - 1 } else { 1 };
            let next = (control_current_idx(row) + step) % count;
            apply_control_choice(s, row, next);
        }
    } else if act & CONFIRM != 0 && control_choice_count(row) == 0 {
        if !mnk::enabled() {
            s.menu.note = Some("Mouse & Keyboard inactive (check Enabled=1 or bindings.ini syntax).".to_owned());
            return;
        }
        match row {
            ControlRow::Bind(i) => {
                s.menu.rebind = Some(Rebind { control_idx: i, wait_release: true, ignored: Vec::new() });
                return;
            }
            ControlRow::NativeEditor => {
                let mut editor = kbm::Editor::new();
                editor.show();
                s.menu.editor = Some(editor);
                return;
            }
            ControlRow::ResetDefaults => {
                s.menu.note = Some(match mnk::reset_defaults() {
                    Ok(p) => format!(
                        "Reset controls to defaults ({}).",
                        p.file_name().and_then(|n| n.to_str()).unwrap_or("bindings.ini")
                    ),
                    Err(e) => format!("Could not reset bindings.ini ({e})."),
                });
            }
            _ => {}
        }
    } else if act & BACK != 0 {
        close(s);
        return;
    }

    let page = s.menu.page;
    let at = s.menu.cursor[page];
    let top = &mut s.menu.top[page];
    if at < *top {
        *top = at;
    } else if at >= *top + VISIBLE {
        *top = at + 1 - VISIBLE;
    }
}

fn act_on(s: &mut State, act: u32) {
    if act & TAB_FOCUS != 0 && s.menu.rebind.is_none() {
        s.menu.tabs_focused = !s.menu.tabs_focused;
        s.menu.note = s.menu.tabs_focused.then(|| "Tabs selected. Left/Right switches tabs. Down or Tab returns to settings.".to_owned());
        return;
    }
    if s.menu.tabs_focused {
        if act & (LEFT | PREV_PAGE) != 0 {
            s.menu.page = next_page(s.menu.page, false);
        } else if act & (RIGHT | NEXT_PAGE) != 0 {
            s.menu.page = next_page(s.menu.page, true);
        } else if act & (DOWN | CONFIRM) != 0 {
            if act & DOWN != 0 {
                let page = s.menu.page;
                s.menu.cursor[page] = s.menu.top[page];
            }
            s.menu.tabs_focused = false;
            s.menu.note = None;
        } else if act & BACK != 0 {
            close(s);
        }
        return;
    }
    let page = s.menu.page;
    if act & UP != 0 && s.menu.cursor[page] == 0 {
        s.menu.tabs_focused = true;
        s.menu.note = None;
        return;
    }
    if page == CONTROLS_PAGE {
        act_on_controls(s, act);
        return;
    }
    let list = on_page(s, page);
    let at = s.menu.cursor[page].min(list.len().saturating_sub(1));
    let Some(&o) = list.get(at) else { return };
    s.menu.note = None;
    if o >= s.opts.len() {
        if act & UP != 0 {
            s.menu.cursor[page] = (at + list.len() - 1) % list.len();
        } else if act & DOWN != 0 {
            s.menu.cursor[page] = (at + 1) % list.len();
        } else if act & (PREV_PAGE | NEXT_PAGE) != 0 {
            s.menu.page = next_page(page, act & NEXT_PAGE != 0);
        } else if act & (LEFT | RIGHT) != 0 {
            let (i, forward) = (o - s.opts.len(), act & RIGHT != 0);
            if i < launcher_rows::ROWS.len() {
                change_launcher(s, i, forward);
            } else {
                let held = live_switches(page).get(i - launcher_rows::ROWS.len()).map(|w| (w.name, next_side(w.held, forward)));
                if let Some(Err(error)) = held.map(|(name, side)| crate::live::hold(name, side)) {
                    s.menu.note = Some(format!("Could not write live-switches.txt ({error})."));
                }
            }
        } else if act & BACK != 0 {
            close(s);
            return;
        }
        keep_in_view(s);
        return;
    }
    if let Some(e) = s.menu.edit {
        let def = s.opts[o].def;
        if def.target == Target::FirstPersonFov {
            fov::adjust(s, o, e, act);
            return;
        }
        let n = def.choices.len() + 1;
        if act & (UP | LEFT) != 0 {
            s.menu.edit = Some(step_choice(def, e, n - 1, n));
        } else if act & (DOWN | RIGHT) != 0 {
            s.menu.edit = Some(step_choice(def, e, 1, n));
        } else if act & CONFIRM != 0 {
            s.menu.edit = None;
            if !hidden(def, e) {
                change(s, o, pick(e));
            }
        } else if act & BACK != 0 {
            s.menu.edit = None;
        }
        return;
    }
    if act & UP != 0 {
        s.menu.cursor[page] = (at + list.len() - 1) % list.len();
    } else if act & DOWN != 0 {
        s.menu.cursor[page] = (at + 1) % list.len();
    } else if act & PREV_PAGE != 0 {
        s.menu.page = next_page(page, false);
    } else if act & NEXT_PAGE != 0 {
        s.menu.page = next_page(page, true);
    } else if act & (LEFT | RIGHT) != 0 {
        let opt = &s.opts[o];
        if opt.menu_env().is_some() {
        } else if let Some((_, over)) = switch(opt) {
            change(s, o, Some(over));
        } else {
            let count = opt.def.choices.len() + 1;
            let next = step_choice(opt.def, index(opt.wanted), if act & LEFT != 0 { count - 1 } else { 1 }, count);
            change(s, o, pick(next));
        }
    } else if act & CONFIRM != 0 && s.opts[o].def.target == Target::FirstPersonFov
        && s.opts[o].menu_env().is_none()
    {
        // The FOV row keeps its slider: Enter or A previews, then saves or cancels.
        s.menu.edit = Some(index(s.opts[o].wanted));
    } else if act & BACK != 0 {
        close(s);
        return;
    }
    keep_in_view(s);
}

/// Scrolls the page to its cursor.
fn keep_in_view(s: &mut State) {
    let page = s.menu.page;
    let at = s.menu.cursor[page];
    let top = &mut s.menu.top[page];
    if at < *top {
        *top = at;
    } else if at >= *top + VISIBLE {
        *top = at + 1 - VISIBLE;
    }
}

fn change_launcher(s: &mut State, i: usize, forward: bool) {
    let row = &launcher_rows::ROWS[i];
    s.menu.note = Some(match row.step(forward) {
        // The overlay's size also changes now, not only at the next start.
        Ok(()) if row.key == "OMEGA_FPS_LINE" => {
            use larp_gpu::overlay::perf::{self, Size};
            perf::set_size(match row.choices[row.current()].0 {
                "0" => Size::Off,
                "compact" => Size::Compact,
                _ => Size::Simple,
            });
            "Saved in the launcher's settings.".to_owned()
        }
        Ok(()) => {
            "Saved in the launcher's settings for the next start.".to_owned()
        }
        Err(error) => format!("Could not save the launcher's settings ({error})."),
    });
}

/// The stats key: off, compact, simple, full. The launcher gives the starting size
/// (`LARP_PERF_OVERLAY`); without it the size is kept in the settings file.
pub(crate) fn cycle_overlay() {
    use larp_gpu::overlay::perf::{self, Size};
    let mut guard = state();
    let next = Size::of(perf::size() as u32 + 1);
    perf::set_size(next);
    let Some(s) = guard.as_mut() else { return };
    if let Some(o) = s.opts.iter().position(|o| o.def.target == Target::PerfOverlay && o.env.is_none()) {
        // Off is the default, saved as no choice.
        change(s, o, (next != Size::Off).then_some(next as usize));
    }
}

/// The file's value of option `o` becomes `to`: written to the file at
/// once, and given to the title at once or at the next start.
fn change(s: &mut State, o: usize, to: Pick) {
    let opt = &mut s.opts[o];
    if opt.wanted == to {
        return;
    }
    if let Some(why) = opt.held() {
        s.menu.note = Some(why.to_owned());
        return;
    }
    if opt.def.at_launch() {
        let value = to.map_or("", |i| opt.def.choices[i].text);
        let output = s.path.with_file_name("output.txt");
        match super::save_file(&output, value) {
            Ok(()) => {
                opt.wanted = to;
                s.menu.note = Some("Resolution saved for next launch.".to_owned());
            }
            Err(error) => s.menu.note = Some(format!("Could not save resolution ({error}).")),
        }
        return;
    }
    let (was, def) = (opt.text(opt.wanted), opt.def);
    let text = to.map_or("default", |i| def.choices[i].text);
    if let Err(e) = save_choice(&s.path, &mut s.file, def, text) {
        // The FOV slider previews before confirmation. All other choices
        // remain unapplied until the save succeeds, so retry stays possible.
        if def.target == Target::FirstPersonFov {
            super::ours(def, opt.written());
        }
        s.menu.note = Some("Could not save settings.ini. Check file access and try again.".into());
        tracing::warn!(path = %s.path.display(), %e, "settings: menu choice not saved");
        return;
    }
    opt.wanted = to;
    if def.target == Target::RawReflections {
        super::note_raw(opt);
    }
    larp_gpu::settings_applied();
    let saved = format!("written to {}", s.path.display());
    let when = match opt.when(s.live) {
        w @ (When::Now | When::Reset) if !def.target.in_block() => {
            opt.running = to;
            super::ours(def, to.map(|i| def.choices[i].value));
            if def.target == Target::Upscaler && s.live && super::queue_taa_for_switch(&mut s.opts) {
                QUEUED.store(true, std::sync::atomic::Ordering::Release);
            }
            if w == When::Now { "at once, by the layer" } else { "at the title's frame reset, which the layer asks for" }
                .to_owned()
        }
        w @ (When::Now | When::Reset) => {
            opt.queued = Some(to);
            QUEUED.store(true, std::sync::atomic::Ordering::Release);
            if w == When::Now { "at once" } else { "at once, by the title's frame reset" }.to_owned()
        }
        When::Start(why) => format!("at the next start ({why})"),
    };
    println!(
        "settings       menu: {} {} -> {}, {when}; {saved}",
        def.key,
        was,
        s.opts[o].text(to)
    );
}

#[cfg(test)]
fn value_cell(value: &str) -> String {
    let room = usize::from(WHEN_AT - VALUE_AT - 1);
    if value.chars().count() <= room {
        return value.to_owned();
    }
    value.chars().take(room - 1).chain(['…']).collect()
}

fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().expect("one line at least");
        if !line.is_empty() && line.len() + 1 + word.len() > width {
            lines.push(word.to_owned());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    lines
}

fn span(column: u16, text: impl Into<String>, tone: Tone) -> Span {
    Span { column, text: text.into(), tone }
}

fn row(band: Band, spans: Vec<Span>) -> Row {
    Row { band, spans }
}

fn rule() -> Row {
    row(Band::Rule, Vec::new())
}

fn when_text(when: When) -> (&'static str, Tone) {
    match when {
        When::Now => ("now", Tone::Now),
        When::Reset => ("now, resets", Tone::Now),
        When::Start(_) => ("next start", Tone::Later),
    }
}

fn title_bar(page: usize, tabs_focused: bool) -> Row {
    let mut title = vec![span(1, "Omega Graphics", Tone::Heading)];
    let mut column = 0;
    for (i, name) in TABS.iter().enumerate() {
        let tone = if i != page { Tone::Dim }
            else if tabs_focused { Tone::Heading }
            else { Tone::Value };
        let text = if i == page {
            format!("[{name}]")
        } else {
            format!(" {name} ")
        };
        let width = text.len() as u16 + 1;
        title.push(span(column, text, tone));
        column += width;
    }
    row(Band::Title, title)
}

fn control_row_view(r: ControlRow) -> (&'static str, String, &'static str, &'static str) {
    match r {
        ControlRow::AimSensitivity => (
            "Aim sensitivity",
            format!("{:.4}", mnk::aim_sensitivity()),
            "now",
            "1:1 native mouse sensitivity (rad/count). Hotkeys: [ / ] adjust live.",
        ),
        ControlRow::StickSensitivity => (
            "Stick sensitivity",
            format!("{:.3}", mnk::stick_sensitivity()),
            "now",
            "Mouse-to-right-stick speed (used on weapon wheel and Alt RightStickMouse).",
        ),
        ControlRow::InvertY => (
            "Invert Y",
            if mnk::invert_y() { "on" } else { "off" }.to_owned(),
            "now",
            "Invert vertical 1:1 mouse aiming.",
        ),
        ControlRow::SprintMode => (
            "Sprint mode",
            mnk::sprint_mode().as_str().to_owned(),
            "now",
            "console: press Sprint (Shift) once to jog, twice to sprint, a third time to stop.",
        ),
        ControlRow::FocusMode => (
            "Focus key",
            if mnk::focus_toggle() { "toggle" } else { "hold" }.to_owned(),
            "now",
            "Toggle: each press of the Focus key (Caps Lock) turns focus on or off. Hold: focus while held.",
        ),
        ControlRow::KeyboardDriving => (
            "Keyboard driving",
            if mnk::keyboard_driving_setting() { "on" } else { "off" }.to_owned(),
            "now",
            "W/S gas/brake or throttle, Shift/Ctrl lean or pitch, Space handbrake/boat jump, Q/E yaw, G gear.",
        ),
        ControlRow::VehicleAutoCenter => (
            "Vehicle auto-center",
            match mnk::vehicle_auto_center_mode() {
                AutoCenterMode::Off => "off",
                AutoCenterMode::Auto => "auto (1.5s)",
                AutoCenterMode::On => "on",
            }
            .to_owned(),
            if crate::vehicle::auto_center_hook_active() { "now" } else { "next start" },
            "Vehicle follow camera: auto (1.5s mouse hold), off (never), or on (stock).",
        ),
        ControlRow::NativeActions => (
            "Native PC actions",
            if mnk::native_actions_enabled() { "on" } else { "off" }.to_owned(),
            "now",
            "Direct PC native controls: wheel weapon switch, H headlights, G quick-throw, X shoulder, Ctrl dive, RMB car aim.",
        ),
        ControlRow::WheelWeaponSwitch => (
            "Wheel weapon switch",
            if mnk::wheel_weapon_switch_enabled() { "on" } else { "off" }.to_owned(),
            "now",
            "Scroll wheel cycles weapons on foot and items inside Weapon Wheel (Map zoom and Menus unaffected).",
        ),
        ControlRow::AutoPadLayout => (
            "Automatic controller layout",
            if mnk::auto_pad_layout_enabled() { "on" } else { "off" }.to_owned(),
            "now",
            "Adapt on-foot keys to the controller layout. Turn off to send the buttons you mapped.",
        ),
        ControlRow::PromptStyle => (
            "Button prompts",
            mnk::prompt_mode().as_str().to_owned(),
            "next start",
            "On-screen icon style: auto (PC key caps with bindings.ini), keys, xbox, or playstation.",
        ),
        ControlRow::MenuMouse => (
            "Mouse in menus",
            if mnk::menu_mouse_enabled() { "on" } else { "off" }.to_owned(),
            "next start",
            "The mouse points and clicks in the game's own menus.",
        ),
        ControlRow::Launcher(i) => {
            let r = &launcher_rows::ROWS[i];
            (r.label, r.text().to_owned(), "next start", r.about)
        }
        ControlRow::Gyro(i) => {
            let def = gyro_setting(i);
            let unavailable = crate::modules::gameinput::gyro::unavailable();
            let value = match (unavailable, gyro_chosen(i)) {
                (Some(_), _) => "unavailable".to_owned(),
                (None, Some(at)) => def.choices[at].text.to_owned(),
                (None, None) => def.target.layer_default().unwrap_or("default").to_owned(),
            };
            (def.label, value, "now", unavailable.unwrap_or(def.about))
        }
        ControlRow::NativeMode => (
            "Keyboard and mouse mode",
            if mnk::kbm::profile().native { "native (preview)" } else { "classic" }.to_owned(),
            "now",
            "Classic uses bindings.ini. Native (preview) has its own actions and keys per situation, set in the editor below.",
        ),
        ControlRow::NativeEditor => (
            "Native keys editor",
            "Open".to_owned(),
            "action",
            "A keyboard and mouse picture, keys for each situation, search and an input test.",
        ),
        ControlRow::Bind(i) => {
            let m = mnk::CONTROLS[i];
            (m.label, mnk::format_binding(m.key), "rebind", m.about)
        }
        ControlRow::ResetDefaults => (
            "Reset controls to defaults",
            "Reset".to_owned(),
            "action",
            "Restore all default Mouse & Keyboard settings and bindings in bindings.ini.",
        ),
    }
}

fn show_controls(s: &State) {
    let list = control_rows();
    let at = s.menu.cursor[CONTROLS_PAGE].min(list.len().saturating_sub(1));
    let top = s.menu.top[CONTROLS_PAGE];
    let mut rows = Vec::new();
    rows.push(title_bar(CONTROLS_PAGE, s.menu.tabs_focused));
    rows.push(row(
        Band::Plain,
        vec![
            span(1, "Keyboard, mouse and Omega shortcuts", Tone::Dim),
            span(WHEN_AT + 6, format!("{}/{}", at + 1, list.len()), Tone::Dim),
        ],
    ));
    rows.push(rule());

    for slot in 0..VISIBLE {
        let Some(&item) = list.get(top + slot) else {
            rows.push(row(Band::Plain, Vec::new()));
            continue;
        };
        let selected = !s.menu.tabs_focused && top + slot == at;
        let (label, value, when, about) = control_row_view(item);
        let label_tone = if selected { Tone::Heading } else { Tone::Text };
        let when_tone = match when {
            "next start" => Tone::Later,
            "rebind" => Tone::Dim,
            _ => Tone::Now,
        };
        let mut spans = vec![span(LABEL_AT, label, label_tone)];
        if selected && s.menu.rebind.is_some() {
            spans.push(span(VALUE_AT, "[ Press key... ]", Tone::Later));
            spans.push(span(WHEN_AT, "listening", Tone::Later));
        } else {
            spans.push(span(VALUE_AT, value, value_tone(control_choice_count(item))));
            spans.push(span(WHEN_AT, when, when_tone));
        }
        spans.push(help(about));
        rows.push(row(if selected { Band::Selected } else { Band::Plain }, spans));
    }

    rows.push(rule());
    let item = if s.menu.tabs_focused { None } else { list.get(at).copied() };
    let about_text = item.map_or("", |item| control_row_view(item).3);
    let mut about = wrap(about_text, 35);
    about.resize(ABOUT_ROWS, String::new());
    for line in about.into_iter().take(ABOUT_ROWS) {
        rows.push(row(Band::Plain, vec![span(1, line, Tone::Text)]));
    }

    let effect_text = if s.menu.rebind.is_some() {
        "Press any keyboard key or Mouse1..Mouse5 to bind. Esc cancels; Delete clears.".to_owned()
    } else if let Some(ControlRow::Bind(i)) = item {
        format!("Default: {}. Applies immediately and saves to bindings.ini.", mnk::CONTROLS[i].default_text)
    } else if let Some(ControlRow::Launcher(_)) = item {
        "Saved in the launcher's settings. Applies at the next start.".to_owned()
    } else if let Some(ControlRow::Gyro(_)) = item {
        "Applies immediately and saves to settings.ini.".to_owned()
    } else if item.is_some() {
        "Applies immediately and saves to bindings.ini.".to_owned()
    } else {
        String::new()
    };
    let mut effect = wrap(&effect_text, 35);
    effect.resize(EFFECT_ROWS, String::new());
    for line in effect.into_iter().take(EFFECT_ROWS) {
        rows.push(row(
            Band::Plain,
            vec![span(1, line, if s.menu.rebind.is_some() { Tone::Later } else { Tone::Now })],
        ));
    }

    let status = s.menu.note.clone().unwrap_or_else(|| match mnk::bindings_path() {
        Some(p) => format!("File: {}", p.display()),
        None => "Inactive: Mouse & Keyboard disabled (LARP_MNK=0, Enabled=0, or invalid bindings.ini).".to_owned(),
    });
    let max_status = (COLUMNS - 2) as usize;
    let status = if status.chars().count() > max_status {
        let tail: String = status
            .chars()
            .rev()
            .take(max_status - 3)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        format!("...{tail}")
    } else {
        status
    };
    rows.push(row(Band::Plain, vec![span(1, status, Tone::Later)]));
    rows.push(rule());
    let hints = if s.menu.rebind.is_some() {
        "Press key or Mouse1-5   Esc cancel   Delete clear"
    } else if s.menu.tabs_focused {
        "Left/Right switch tabs   Down select settings   Esc close"
    } else {
        "Up/Down select   Left/Right change   A/Enter rebind or reset   Tab focus tabs"
    };
    rows.push(row(Band::Plain, vec![span(1, hints, Tone::Dim)]));
    overlay::show(Panel { columns: COLUMNS, rows });
}

/// The panel for the menu as it stands, shown from the next present.
fn show(s: &mut State) {
    if s.menu.editor.is_some() {
        let title = row(Band::Title, vec![span(1, larp_gpu::overlay::kbm_editor::TITLE, Tone::Heading)]);
        overlay::show(Panel { columns: COLUMNS, rows: vec![title] });
        return;
    }
    let page = s.menu.page;
    let mut previous = s.menu.slider.take();
    if page == CONTROLS_PAGE {
        show_controls(s);
        return;
    }
    let list = on_page(s, page);
    let at = s.menu.cursor[page].min(list.len().saturating_sub(1));
    let top = s.menu.top[page];
    let switches = live_switches(page);
    let mut rows = Vec::new();
    rows.push(title_bar(page, s.menu.tabs_focused));
    let about_page = TABS[page];
    rows.push(row(
        Band::Plain,
        vec![
            span(1, about_page, Tone::Dim),
            span(WHEN_AT + 6, format!("{}/{}", at + 1, list.len()), Tone::Dim),
        ],
    ));
    rows.push(rule());
    for slot in 0..VISIBLE {
        let Some(&o) = list.get(top + slot) else {
            rows.push(row(Band::Plain, Vec::new()));
            continue;
        };
        let selected = !s.menu.tabs_focused && top + slot == at;
        if let Some(i) = o.checked_sub(s.opts.len() + launcher_rows::ROWS.len()) {
            let Some(switch) = switches.get(i) else { continue };
            let (when, tone) = when_text(When::Now);
            rows.push(row(
                if selected { Band::Selected } else { Band::Plain },
                vec![
                    span(LABEL_AT, format!("Test: {}", switch.name), if selected { Tone::Heading } else { Tone::Text }),
                    span(VALUE_AT, switch_text(switch), value_tone(3)),
                    span(WHEN_AT, when, tone),
                    help(&switch_about(switch)),
                ],
            ));
            continue;
        }
        if o >= s.opts.len() {
            let item = &launcher_rows::ROWS[o - s.opts.len()];
            rows.push(row(
                if selected { Band::Selected } else { Band::Plain },
                vec![
                    span(LABEL_AT, item.label, if selected { Tone::Heading } else { Tone::Text }),
                    span(VALUE_AT, item.text(), value_tone(item.choices.len())),
                    span(WHEN_AT, "next start", Tone::Later),
                    help(item.about),
                ],
            ));
            continue;
        }
        let opt = &s.opts[o];
        if opt.def.target == Target::FirstPersonFov {
            let edit = s.menu.edit.filter(|_| selected);
            let mut slider = fov::row(opt, selected, edit);
            slider.spans.push(help(opt.def.about));
            rows.push(slider);
            if selected || s.menu.edit.is_none() {
                s.menu.slider = Some(previous.take().unwrap_or_else(|| fov::Slider::new(top + slot, o)));
            }
            continue;
        }
        let label_tone = if selected { Tone::Heading } else { Tone::Text };
        let mut spans = vec![span(LABEL_AT, opt.def.label, label_tone)];
        match opt.menu_env() {
            Some(_) => {
                spans.push(span(VALUE_AT, shown(&s.opts, opt), Tone::Fixed));
                spans.push(span(WHEN_AT, "environment", Tone::Fixed));
            }
            None => {
                let value = switch(opt).map_or_else(|| shown(&s.opts, opt), |(on, _)| if on { "on" } else { "off" }.to_owned());
                spans.push(span(VALUE_AT, value, value_tone(opt.def.choices.len())));
                let (w, t) = when_text(opt.when(s.live));
                spans.push(span(WHEN_AT, w, t));
            }
        }
        spans.push(help(opt.def.about));
        rows.push(row(
            if selected {
                Band::Selected
            } else {
                Band::Plain
            },
            spans,
        ));
    }
    rows.push(rule());
    let under = if s.menu.tabs_focused { None } else { list.get(at).copied() };
    let launcher = under.and_then(|o| o.checked_sub(s.opts.len())).and_then(|i| launcher_rows::ROWS.get(i));
    let tested = under.and_then(|o| o.checked_sub(s.opts.len() + launcher_rows::ROWS.len())).and_then(|i| switches.get(i));
    let tested_about = tested.map(switch_about);
    let selected = under.and_then(|o| s.opts.get(o));
    let mut about = selected.map(|o| o.def.about).or(launcher.map(|r| r.about)).or(tested_about.as_deref()).map_or_else(Vec::new, |a| wrap(a, 35));
    about.resize(ABOUT_ROWS, String::new());
    for line in about.into_iter().take(ABOUT_ROWS) {
        rows.push(row(Band::Plain, vec![span(1, line, Tone::Text)]));
    }
    let (effect, effect_tone, state_line) = match selected {
        Some(o) => match (o.menu_env(), o.def.env) {
            (Some((text, _)), Some(var)) => (
                format!("Fixed by {var}={text} in the environment; the file's value is not used."),
                Tone::Fixed,
                if o.def.target == Target::UpscalerScale {
                    super::ours_status(o.def)
                } else {
                    String::new()
                },
            ),
            _ => {
                let when = o.when(s.live);
                let tone = if matches!(when, When::Now | When::Reset) {
                    Tone::Now
                } else {
                    Tone::Later
                };
                // Also one that `crate::live` gave another value for this run.
                let running = if o.wanted != o.running && o.queued.is_none() {
                    format!("This run: {}.", o.text(o.running))
                } else {
                    super::ours_status(o.def)
                };
                (file::when(when), tone, running)
            }
        },
        None if tested.is_some() => ("Applies at once, for this run.".to_owned(), Tone::Now, String::new()),
        None if launcher.is_some() => ("Applies at the next start.".to_owned(), Tone::Later, String::new()),
        None => (String::new(), Tone::Dim, String::new()),
    };
    let mut effect = wrap(&effect, 35);
    effect.resize(EFFECT_ROWS, String::new());
    for line in effect.into_iter().take(EFFECT_ROWS) {
        rows.push(row(Band::Plain, vec![span(1, line, effect_tone)]));
    }
    let line = s.menu.note.clone().unwrap_or(state_line);
    rows.push(row(Band::Plain, vec![span(1, line, Tone::Later)]));
    if s.menu.note.is_none() && s.manager.is_none() && selected.is_some_and(|o| o.def.target.in_block()) {
        let last = rows.len() - 1;
        rows[last] = row(
            Band::Plain,
            vec![span(
                1,
                "No hooks for this build: the title's settings are not changed.",
                Tone::Fixed,
            )],
        );
    }
    rows.push(rule());
    if let Some(time) = crate::playtime::line() {
        rows.push(row(Band::Plain, vec![span(1, time, Tone::Dim)]));
    }
    let hints = if s.menu.edit.is_some() && selected.is_some_and(|o| o.def.target == Target::FirstPersonFov) {
        "Left/Right adjust   Down reset   A/Enter save   B/Esc cancel"
    } else if s.menu.edit.is_some() {
        "Left/Right choose   A/Enter set   B/Esc cancel"
    } else if s.menu.tabs_focused {
        "Left/Right switch tabs   Down select settings   Esc close"
    } else {
        "Up/Down select   Left/Right change   Tab focus tabs   Esc close"
    };
    rows.push(row(Band::Plain, vec![span(1, hints, Tone::Dim)]));
    overlay::show(Panel {
        columns: COLUMNS,
        rows,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open_menu() -> State {
        State {
            path: Default::default(),
            file: file::File::parse(""),
            opts: Vec::new(),
            menu: Menu { open: true, ..Menu::default() },
            manager: None,
            live: false,
            applied: None,
        }
    }

    #[test]
    fn automatic_pad_layout_is_one_switch_outside_the_action_list() {
        let rows = control_rows();
        assert_eq!(rows.iter().filter(|r| matches!(r, ControlRow::AutoPadLayout)).count(), 1);
        assert_eq!(control_choice_count(ControlRow::AutoPadLayout), 2);
        assert_eq!(control_choice_text(ControlRow::AutoPadLayout, 0), "off");
        assert_eq!(control_choice_text(ControlRow::AutoPadLayout, 1), "on");
        assert!(!mnk::CONTROLS.iter().any(|m| m.key == "AutoPadLayout"));
    }

    #[test]
    fn close_returns_gameplay_at_the_deadline_and_tracks_only_the_original_press() {
        for (action, keys) in [(TOGGLE, &[0x79][..]), (BACK, &[0x1b][..]), (PAD_BACK, &[][..])] {
            let mut s = open_menu();
            // Controls accepts Back without a settings file or picture rows.
            s.menu.page = CONTROLS_PAGE;
            assert!(poll(&mut s, action, true, keys));
            assert!(!s.menu.open);
            assert!(poll(&mut s, action, true, keys));
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            let mut moving = keys.to_vec();
            moving.push(b'W');
            assert!(!poll(&mut s, action | UP, true, &moving));
            assert_eq!(s.menu.swallow.as_ref().unwrap().sources, action);
            assert!(!poll(&mut s, UP, true, b"W"));
            assert!(s.menu.swallow.is_none());
            assert!(!poll(&mut s, 0, false, &[]));
            assert!(!poll(&mut s, BACK, true, &[0x1b]));
        }
    }

    #[test]
    fn closing_back_follows_only_continuous_visible_connections() {
        use crate::modules::gameinput::back_sample;
        let sample = |reports: &[(u64, bool)]| back_sample(true, Some((1, true)), true, reports);
        let hid = sample(&[(8, true)]);
        let replaced = sample(&[(7, true), (8, false)]);
        let disconnected = sample(&[(7, true)]);
        let overlap = back_sample(false, Some((1, true)), false, &[(8, true)]);
        let host = back_sample(false, Some((1, true)), false, &[]);
        let script = back_sample(false, None, true, &[]);
        let script_on_idle_pad = back_sample(false, Some((1, false)), true, &[]);
        assert_eq!(script_on_idle_pad.held, SCRIPT_BACK);
        let both = back_sample(false, Some((1, true)), true, &[]);
        assert_eq!(hid.held, PAD_BACK << 4);
        assert_eq!(sample(&[(7, false), (8, true)]).held, 0);
        assert_eq!(both.held, PAD_BACK | SCRIPT_BACK);
        assert_eq!(overlap.held, PAD_BACK | (PAD_BACK << 4));
        let read = |s: &mut State, b: BackPads| poll_with_pad_ids(s, b.held, b.held != 0, &[], b.ids);
        for (first, next, last, taken) in [
            (hid, hid, hid, true),
            (hid, replaced, replaced, false),
            (hid, replaced, hid, false),
            (hid, disconnected, disconnected, false),
            (overlap, host, host, true),
            (overlap, hid, hid, true),
            (host, both, script, false),
            (script, both, host, false),
            (script_on_idle_pad, both, host, false),
            (both, script, script, true),
            (host, host, back_sample(false, Some((2, true)), false, &[]), false),
            (both, hid, hid, false),
        ] {
            let mut s = open_menu();
            s.menu.page = CONTROLS_PAGE;
            assert!(read(&mut s, first));
            assert!(!s.menu.open);
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now() + Duration::from_secs(3600);
            assert!(read(&mut s, next));
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            assert!(!read(&mut s, last));
            assert_eq!(s.menu.swallow.is_some(), taken, "{first:?} -> {next:?} -> {last:?}");
        }
    }

    fn poll_back(s: &mut State, sources: u32) -> bool {
        let keys: &[u8] = if sources & BACK != 0 { &[0x1b] } else { &[] };
        poll(s, sources, sources != 0, keys)
    }

    #[test]
    fn back_handoff_without_a_neutral_poll_keeps_only_the_grace_period() {
        for (first, second) in [(BACK, PAD_BACK), (PAD_BACK, BACK), (PAD_BACK, PAD_BACK << 1)] {
            let mut s = open_menu();
            s.menu.page = CONTROLS_PAGE;
            assert!(poll_back(&mut s, first));
            assert!(!s.menu.open);
            assert!(poll_back(&mut s, second));
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            assert!(!poll_back(&mut s, second));
            assert!(s.menu.swallow.is_none());
        }
    }

    #[test]
    fn back_handoff_during_overlap_waits_only_for_continuous_closing_presses() {
        for (first, second) in [(BACK, PAD_BACK), (PAD_BACK, BACK), (PAD_BACK << 4, PAD_BACK << 1)] {
            let mut s = open_menu();
            s.menu.page = CONTROLS_PAGE;
            assert!(poll_back(&mut s, first));
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            assert!(!poll_back(&mut s, first | second));
            assert_eq!(s.menu.swallow.as_ref().unwrap().sources, first);
            assert!(!poll_back(&mut s, second));
            assert!(s.menu.swallow.is_none());

            // Both closed together. Once released, the first button cannot
            // take over again when the second is finally released.
            let mut s = open_menu();
            s.menu.page = CONTROLS_PAGE;
            assert!(poll_back(&mut s, first | second));
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            assert!(!poll_back(&mut s, second));
            assert!(!poll_back(&mut s, first | second));
            assert_eq!(s.menu.swallow.as_ref().unwrap().sources, second);
            assert!(!poll_back(&mut s, first));
            assert!(s.menu.swallow.is_none());
        }
    }

    #[test]
    fn back_handoff_does_not_turn_edit_cancel_into_a_second_navigation_press() {
        let mut s = open_menu();
        // Redraw an in-memory settings row without loading live bindings.
        s.opts = crate::settings::options(&s.path, &s.file);
        s.opts.retain(|o| o.def.key == "reflection_quality");
        s.menu.page = option_page(s.opts[0].def);
        // Omega opens the menu on its tabs. An edit happens in the list.
        s.menu.tabs_focused = false;
        s.menu.edit = Some(0);
        assert!(poll_back(&mut s, PAD_BACK));
        assert!(s.menu.open && s.menu.edit.is_none());
        let mut ids = [0; BACK_PADS];
        ids[0] = 7;
        assert!(poll_with_pad_ids(&mut s, PAD_BACK, true, &[], ids));
        assert!(s.menu.open);
        assert!(poll_back(&mut s, PAD_BACK | BACK));
        assert!(poll_back(&mut s, BACK));
        assert!(s.menu.open);
        assert!(poll_back(&mut s, 0));
        assert!(poll_back(&mut s, BACK));
        assert!(!s.menu.open);
    }

    #[test]
    fn a_neutral_poll_releases_immediately_but_drift_and_unrelated_holds_are_bounded() {
        let mut s = open_menu();
        assert!(poll(&mut s, TOGGLE, true, &[0x79]));
        assert!(!poll(&mut s, 0, false, &[]));
        assert!(!poll(&mut s, 0, true, b"W"));

        // A trigger or mild drift contributes only to "anything". Larger
        // left-stick drift also contributes a menu direction.
        for (held, keys) in [(0, &[][..]), (UP, &[][..]), (0, &b"W"[..]), (BACK, &[0x1b][..])] {
            let mut s = open_menu();
            assert!(poll(&mut s, TOGGLE | held, true, &[0x79]));
            assert!(poll(&mut s, held, true, keys));
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            assert!(!poll(&mut s, held, true, keys));
            assert!(s.menu.swallow.is_none());
            assert!(!poll(&mut s, held, true, keys));
        }
    }

    #[test]
    fn reopening_cancels_the_previous_hold_and_a_new_back_press_is_not_the_old_one() {
        let mut s = open_menu();
        assert!(poll(&mut s, TOGGLE, true, &[0x79]));
        assert!(poll(&mut s, 0, true, &[]));
        assert!(poll(&mut s, TOGGLE, true, &[0x79]));
        assert!(s.menu.open && s.menu.swallow.is_none());
        assert!(poll(&mut s, 0, false, &[]));
        s.menu.page = CONTROLS_PAGE;
        assert!(poll(&mut s, PAD_BACK, true, &[]));
        assert!(poll(&mut s, 0, true, &[]));
        s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
        assert!(!poll(&mut s, PAD_BACK, true, &[]));
    }

    #[test]
    fn escape_cancels_even_when_confirm_releases_in_the_same_poll() {
        for confirm in [0, CONFIRM] {
            let mut s = open_menu();
            s.menu.rebind = Some(Rebind { control_idx: 0, wait_release: true, ignored: Vec::new() });
            assert!(poll(&mut s, CONFIRM, true, &[0x0d]));
            assert!(poll(&mut s, confirm | BACK, true, &[0x1b]));
            assert!(s.menu.open && s.menu.rebind.is_none());
            assert_eq!(s.menu.note.as_deref(), Some("Rebind cancelled."));
            assert!(poll(&mut s, BACK, true, &[0x1b, b'K']));
            assert!(s.menu.open && s.menu.rebind.is_none());
        }
    }

    #[test]
    fn escape_beats_a_fresh_key_and_click_on_release_or_during_rebind() {
        use windows_sys::Win32::UI::WindowsAndMessaging::WM_LBUTTONDOWN;

        // The bindings store and mouse queue are process-wide. An empty file
        // loads built-in defaults. Block the atomic writer even on regression.
        const CHILD: &str = "LARP_TEST_REBIND_ESCAPE";
        let Some(root) = std::env::var_os(CHILD) else {
            let root = std::env::temp_dir().join(format!("larp-rebind-{}", std::process::id()));
            std::fs::create_dir(&root).unwrap();
            let path = root.join("bindings.ini");
            std::fs::File::create_new(&path).unwrap();
            let blocker = path.with_extension("ini.new");
            std::fs::create_dir(&blocker).unwrap();
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
                .env(CHILD, &root)
                .env("LARP_MNK", "1")
                .env("LARP_MNK_BINDINGS", &path)
                .env("LARP_DATA_DIR", &path)
                .output();
            std::fs::remove_dir(blocker).unwrap();
            std::fs::remove_file(path).unwrap();
            std::fs::remove_dir(root).unwrap();
            let output = output.unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                output.status.success() && stdout.contains("1 passed;"),
                "{stdout}{}",
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        };
        let root = std::path::PathBuf::from(root);
        let path = root.join("bindings.ini");
        assert_eq!(root.parent(), Some(std::env::temp_dir().as_path()));
        assert_eq!(std::env::var_os("LARP_MNK_BINDINGS").as_deref(), Some(path.as_os_str()));
        assert!(path.is_file() && path.with_extension("ini.new").is_dir());
        assert_eq!(mnk::bindings_path(), Some(path));

        for (capturing, click) in [(false, false), (true, false), (true, true)] {
            let mut s = open_menu();
            s.menu.page = CONTROLS_PAGE;
            s.menu.cursor[CONTROLS_PAGE] = control_rows()
                .iter()
                .position(|r| matches!(r, ControlRow::Bind(0)))
                .unwrap();
            assert!(poll(&mut s, CONFIRM, true, &[0x0d, b'W']));
            assert!(s.menu.rebind.as_ref().unwrap().wait_release);
            if capturing {
                assert!(poll(&mut s, 0, true, b"W"));
                assert!(!s.menu.rebind.as_ref().unwrap().wait_release);
            }
            if click {
                assert_eq!(mnk::window_message(std::ptr::null_mut(), WM_LBUTTONDOWN, 0, 0), Some(0));
            }
            // K precedes Escape so ordinary first-key selection would try to save.
            assert!(poll(&mut s, BACK, true, &[b'W', b'K', 0x1b]));
            assert!(s.menu.open && s.menu.rebind.is_none());
            // A save attempt, including a failed one, reports a different note.
            assert_eq!(s.menu.note.as_deref(), Some("Rebind cancelled."));
            assert_eq!(mnk::take_rebind_mouse_vk(), None);
            assert!(poll(&mut s, BACK, true, &[b'W', b'K', 0x1b]));
            assert!(s.menu.open);

            // Start another edit without releasing W or K. Neither key nor
            // the cancelled click may complete it, even after both keys lift.
            assert!(poll(&mut s, CONFIRM, true, &[0x0d, b'W', b'K']));
            assert!(poll(&mut s, 0, true, b"WK"));
            assert!(poll(&mut s, 0, true, b"WK"));
            assert!(poll(&mut s, 0, false, &[]));
            let rb = s.menu.rebind.as_mut().unwrap();
            assert!(!rb.wait_release);
            assert_eq!(rb.next_key(b"K"), Some(b'K'));
            assert!(poll(&mut s, BACK, true, &[0x1b]));
            assert_eq!(s.menu.note.as_deref(), Some("Rebind cancelled."));
        }
    }

    #[test]
    fn rebind_ignores_preexisting_keys_and_f10_can_always_close() {
        let mut s = open_menu();
        s.menu.rebind = Some(Rebind { control_idx: 0, wait_release: true, ignored: Vec::new() });
        assert!(poll(&mut s, CONFIRM, true, &[0x0d, b'W']));
        assert!(poll(&mut s, 0, true, b"W"));
        let rb = s.menu.rebind.as_mut().unwrap();
        assert!(!rb.wait_release);
        assert_eq!(rb.next_key(b"W"), None);
        assert_eq!(rb.next_key(&[b'W', 0x10, b'K']), Some(b'K'));
        assert_eq!(rb.next_key(&[]), None);
        assert_eq!(rb.next_key(b"W"), Some(b'W'));
        // Escape cancels the rebind. A held Escape must not close the menu too.
        assert!(poll(&mut s, BACK, true, &[0x1b]));
        assert!(s.menu.open && s.menu.rebind.is_none());
        assert!(poll(&mut s, BACK, true, &[0x1b]));
        assert!(s.menu.open);
        assert!(poll(&mut s, BACK | TOGGLE, true, &[0x1b, 0x79]));
        assert!(!s.menu.open);
        for wait_release in [false, true] {
            let mut s = open_menu();
            s.menu.rebind = Some(Rebind { control_idx: 0, wait_release, ignored: Vec::new() });
            assert!(poll(&mut s, CONFIRM | TOGGLE, true, &[0x0d, 0x79]));
            assert!(!s.menu.open && s.menu.rebind.is_none());
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            assert!(!poll(&mut s, TOGGLE, true, &[0x79]));
            assert_eq!(s.menu.swallow.as_ref().unwrap().sources, TOGGLE);
            assert!(!poll(&mut s, CONFIRM, true, &[0x0d]));
        }
    }

    #[test]
    fn reflection_quality_waits_for_restart_in_both_directions() {
        use crate::settings::{BLOCK_SIZE, applying, load};
        use std::sync::atomic::Ordering;

        // load and applying touch process-wide settings shared with other tests.
        const CHILD: &str = "LARP_TEST_REFLECTION_RESTART";
        if std::env::var_os(CHILD).is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
                .env(CHILD, "1")
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                output.status.success() && stdout.contains("1 passed;"),
                "{stdout}{}",
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        }

        let root = std::env::temp_dir().join(format!("larp-reflections-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("settings.ini");
        std::fs::write(&path, "[untested]\nreflection_quality = default\n").unwrap();
        let apply = |title: i32| {
            let mut block = [0u8; BLOCK_SIZE];
            block[0x4c4..0x4c8].copy_from_slice(&title.to_le_bytes());
            // SAFETY: this test owns a complete, writable settings block.
            unsafe { applying(block.as_mut_ptr()) };
            i32::from_le_bytes(block[0x4c4..0x4c8].try_into().unwrap())
        };
        load(path.clone());
        assert_eq!(apply(0), 0);
        for (actions, saved, title, current, next) in [
            (&[LEFT][..], "ultra", 0, 0, 3),
            (&[RIGHT, RIGHT][..], "low", 1, 3, 0),
            (&[LEFT][..], "default", 1, 0, 1),
        ] {
            {
                let mut guard = state();
                let s = guard.as_mut().unwrap();
                s.live = true;
                // Omega lists the untested options on their own page.
                let page = s.opts.iter()
                    .find(|o| o.def.key == "reflection_quality")
                    .map(|o| option_page(o.def))
                    .unwrap();
                s.menu.page = page;
                let rows = on_page(s, page);
                let row = rows.iter()
                    .position(|&i| s.opts[i].def.key == "reflection_quality")
                    .unwrap();
                s.menu.cursor[page] = row;
                act_on(s, CONFIRM);
                for &action in actions {
                    act_on(s, action);
                }
                act_on(s, CONFIRM);
                let opt = &s.opts[rows[row]];
                assert_eq!(when_text(opt.when(s.live)).0, "next start");
                assert_ne!(opt.wanted, opt.running);
                assert_eq!(opt.queued, None);
                assert!(!QUEUED.load(Ordering::Acquire));
            }
            assert_eq!(apply(title), current);
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                format!("[untested]\nreflection_quality = {saved}\n")
            );
            load(path.clone());
            assert_eq!(apply(1), next);
        }

        let mut guard = state();
        let s = guard.as_mut().unwrap();
        s.live = true;
        for (key, when) in [("mirror_quality", When::Reset), ("particle_quality", When::Now)] {
            let i = s.opts.iter().position(|o| o.def.key == key).unwrap();
            assert_eq!(s.opts[i].when(s.live), when);
            change(s, i, Some(1));
            assert_eq!(s.opts[i].queued, Some(Some(1)));
            assert!(QUEUED.swap(false, Ordering::AcqRel));
        }
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    #[test]
    fn omega_launcher_rows_change_from_their_page() {
        let path = std::env::temp_dir().join(format!("omega-prefs-menu-{}.txt", std::process::id()));
        launcher_rows::TEST_PATH.with(|p| *p.borrow_mut() = Some(path.clone()));
        let weather = launcher_rows::ROWS.iter().position(|r| r.key == "OMEGA_ENV_LARP_WEATHER_FIX").unwrap();
        let page = launcher_rows::ROWS[weather].page;
        let mut s = open_menu();
        s.menu.page = page;
        s.menu.cursor[page] = on_page(&s, page).iter().position(|&o| o == weather).unwrap();
        act_on(&mut s, RIGHT);
        show(&mut s);
        s.menu.page = CONTROLS_PAGE;
        show(&mut s);
        assert!(control_rows().iter().any(|r| matches!(r, ControlRow::Launcher(_))));
        assert!(std::fs::read_to_string(&path).unwrap().contains("DARNER_ENV_LARP_WEATHER_FIX=1"));
        launcher_rows::TEST_PATH.with(|p| *p.borrow_mut() = None);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn omega_an_on_off_setting_left_at_its_default_is_a_switch() {
        let def = larp_game::settings::SETTINGS.iter().find(|s| s.target == Target::RayReconstruction).unwrap();
        let text = |i: usize| def.choices[i].text;
        let mut opt = super::super::Opt { def, wanted: None, running: None, queued: None, title: Some(0.0), env: None };
        let (on, over) = switch(&opt).expect("a switch at its default");
        assert_eq!(text(over), if on { "off" } else { "on" });
        opt.wanted = Some(over);
        assert_eq!(switch(&opt).unwrap().0, !on);
    }

    #[test]
    fn omega_a_test_switch_goes_round_its_three_sides() {
        for forward in [true, false] {
            let mut held = None;
            let sides = [(); 3].map(|()| {
                held = next_side(held, forward);
                held
            });
            assert_eq!(sides, if forward { [Some(false), Some(true), None] } else { [Some(true), Some(false), None] });
        }
        assert_eq!(TABS[ADVANCED_PAGE], "Advanced");
        // "on" and "off" stay choices beside the default, and are not drawn as a switch.
        assert_eq!((value_tone(2), value_tone(3)), (Tone::Value, Tone::Choice));
    }

    #[test]
    fn omega_every_page_has_a_row() {
        for (page, name) in TABS.iter().enumerate().filter(|&(page, _)| page != CONTROLS_PAGE) {
            assert!(
                larp_game::settings::SETTINGS.iter().any(|s| option_page(s) == page && !s.ini_only() && s.key != "desired_fps")
                    || launcher_rows::ROWS.iter().any(|r| r.page == page),
                "{name} is empty"
            );
        }
    }

    #[test]
    fn neural_rendering_round_trips_launcher_and_f10_choices() {
        use crate::settings::options;
        use larp_gpu::dlss::nr;

        let mut s = open_menu();
        s.path = std::env::temp_dir().join(format!("larp-nr-menu-{}.ini", std::process::id()));
        let launcher = "[picture]\nneural_rendering = off\nneural_rendering_scale = 75%\n; keep\n";
        std::fs::write(&s.path, launcher).unwrap();
        s.file = file::File::parse(launcher);
        s.opts = options(&s.path, &s.file);
        let find = |target| s.opts.iter().position(|o| o.def.target == target).unwrap();
        let on = find(Target::NeuralRendering);
        let scale = find(Target::NeuralRenderingScale);
        for index in [on, scale] {
            let opt = &s.opts[index];
            assert!(on_page(&s, 1).contains(&index));
            assert!(wrap(opt.def.about, (COLUMNS - 2) as usize).len() <= ABOUT_ROWS);
            assert!(opt.def.label.chars().count() < usize::from(VALUE_AT - LABEL_AT));
            assert_eq!(opt.when(false), When::Now);
            crate::settings::ours(opt.def, opt.written());
        }
        assert!(!nr::asked());
        assert_eq!(nr::scale(), 0.75);
        change(&mut s, on, Some(1));
        change(&mut s, scale, Some(2));
        assert!(nr::asked());
        assert_eq!(nr::scale(), 0.5);
        assert!(nr::status().chars().count() <= usize::from(COLUMNS - 2));
        let saved = std::fs::read_to_string(&s.path).unwrap();
        assert!(saved.contains("; keep"));
        let reread = options(&s.path, &file::File::parse(&saved));
        assert_eq!(reread[on].written(), Some(1.0));
        assert_eq!(reread[scale].written(), Some(0.5));
        change(&mut s, on, None);
        change(&mut s, scale, None);
        assert!(!nr::asked());
        assert_eq!(nr::scale(), 1.0);
        std::fs::remove_file(s.path).unwrap();
    }

    #[test]
    fn resolution_changes_only_the_next_launch() {
        let dir = std::env::temp_dir().join(format!("omega-output-test-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let def = larp_game::settings::SETTINGS.iter().find(|s| s.key == "resolution").unwrap();
        let mut s = State {
            path: dir.join("settings.ini"),
            file: file::File::parse(""),
            opts: vec![super::super::Opt {
                def, wanted: Some(0), running: Some(0), queued: None, title: None,
                env: Some((def.choices[0].text.to_owned(), def.choices[0].value)),
            }],
            menu: Menu::default(), manager: None, live: true, applied: None,
        };
        let output = dir.join("output.txt");
        assert_eq!(on_page(&s, 0), vec![0]);
        assert!(s.opts[0].menu_env().is_none());
        change(&mut s, 0, Some(1));
        assert_eq!(std::fs::read_to_string(&output).unwrap(), def.choices[1].text);
        assert_eq!(s.opts[0].written(), Some(def.choices[0].value));
        change(&mut s, 0, None);
        assert_eq!(std::fs::read_to_string(&output).unwrap(), "");
        assert_eq!(s.opts[0].running, Some(0));
        assert!(!s.path.exists());
        std::fs::remove_file(output).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    /// The screen effects' help texts carry their warnings: each is shown whole in the
    /// panel's rows for it, and each label fits before the value's column.
    #[test]
    fn the_screen_effects_help_fits_the_panel() {
        for key in ["depth_of_field", "vignette", "aim_vignette", "dark_edges", "heat_haze"] {
            let def = larp_game::settings::SETTINGS.iter().find(|s| s.key == key).expect(key);
            let about = wrap(def.about, (COLUMNS - 2) as usize);
            assert!(about.len() <= ABOUT_ROWS, "{key}: {about:?}");
            assert!(def.about.starts_with("Experimental"), "{key}");
            assert!(def.label.chars().count() < usize::from(VALUE_AT - LABEL_AT), "{key}");
        }
    }
}
