//! Omega: the keyboard and mouse as the title's pad in Grand Theft Auto V's PC layout, and mouse look.
//!
//! Copied by `scripts/Build-OmegaNvidia.ps1` into the NVIDIA runner as
//! `crates/victory-hle/src/modules/gameinput/omega_kbm.rs`.
//!
//! Adapted from mandy (Leonida, https://github.com/ProjectLeonida/mandy, GPL-3.0, as this project is):
//! `d3d12/crates/leonida-hle/src/modules/gameinput/kbm.rs` (the two tables and the hand-over between them) and
//! `MouseLook` / `LookTune` and the mouse capture in `d3d12/crates/leonida-hle/src/modules/gameinput.rs`. The
//! tables, the hand-over rule, the mouse look's numbers and the capture on a click are mandy's; the switches are
//! renamed to `VICTORY_OMEGA_*`, letters count by their place on the keyboard as the runner's own table does, and
//! the mouse look is off unless asked for.
//!
//! The title reads an Xbox pad only, and a pad button means different things on foot and in a vehicle: the right
//! trigger shoots on foot and accelerates in a car. So there are two tables, one on foot and one in a vehicle
//! (`SHARED` with `FOOT_ONLY` or with `VEHICLE_ONLY`), and which one counts follows what the player is in
//! ([`PlayerContext`], told by `apps/victory/src/omega_player_context.rs`, which reads the title's global of the
//! player's vehicle). While nobody tells, the on-foot table counts and Caps Lock switches to the driving one by
//! hand.
//!
//! The hand-over rule, when the table changes: a key whose pad input differs between the tables and that is down
//! at that moment gives nothing until it has been let go and pressed again, and no such key gives anything for a
//! short pause (`Config::settle`) after the change. So the left mouse button, held on foot to shoot, never becomes
//! the accelerator, and W, held to accelerate, never becomes a shot.
//!
//! Switches (read at start unless said otherwise):
//! - `VICTORY_OMEGA_KEYS=classic`: the runner's table of before (`FALLBACK_BUTTONS`), no mouse buttons.
//! - `VICTORY_OMEGA_KEYS_DRIVE=on|off|auto`: forces the driving table on or off (a test); `auto` by default.
//! - `VICTORY_OMEGA_KEYS_SETTLE_MS` (400; 0..3000): the pause after a change of table.
//! - `VICTORY_OMEGA_MOUSE_LOOK=1` (live): a click in the game window holds the mouse, and its motion turns the
//!   camera (the right stick). Esc, the F1 menu or another window in front gives it back.
//! - `VICTORY_OMEGA_MOUSE_SPEED` (1; 0.1..10), `VICTORY_OMEGA_MOUSE_INVERT_Y=1`, `VICTORY_OMEGA_MOUSE_DEADZONE`
//!   (0.24), `VICTORY_OMEGA_MOUSE_CURVE` (0.6): the mouse look's feel (live).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use super::{
    A, B, DOWN, KeyState, LEFT, LEFT_SHOULDER, LEFT_STICK, MENU, PadState, RIGHT, RIGHT_SHOULDER, RIGHT_STICK, UP,
    VIEW, X, Y,
};

/// The mouse buttons as the stand-in pad sees them: pseudo keys (virtual keys 1 and 2), put in the key list by the
/// host source while the title is focused, and taken out again before the keyboard device reports its keys.
pub(super) const VK_MOUSE_LEFT: u8 = 0x01;
pub(super) const VK_MOUSE_RIGHT: u8 = 0x02;

const VK_BACK: u8 = 0x08;
const VK_TAB: u8 = 0x09;
const VK_RETURN: u8 = 0x0D;
const VK_CAPITAL: u8 = 0x14;
const VK_ESCAPE: u8 = 0x1B;
const VK_SPACE: u8 = 0x20;
const VK_LEFT: u8 = 0x25;
const VK_UP: u8 = 0x26;
const VK_RIGHT: u8 = 0x27;
const VK_DOWN: u8 = 0x28;
const VK_NUMPAD4: u8 = 0x64;
const VK_NUMPAD5: u8 = 0x65;
const VK_NUMPAD6: u8 = 0x66;
const VK_NUMPAD8: u8 = 0x68;
const VK_LSHIFT: u8 = 0xA0;
const VK_LCONTROL: u8 = 0xA2;
const VK_LMENU: u8 = 0xA4;
const VK_RMENU: u8 = 0xA5;

/// The key that enters and leaves a vehicle (Y on the pad, in both tables).
const VK_ENTER_EXIT: u8 = b'F';
/// Keys that give nothing while an Alt key is down: with it they are shortcuts of Windows.
const WITH_ALT: [u8; 4] = [VK_TAB, VK_RETURN, VK_SPACE, VK_ESCAPE];

/// Where each letter is on the keyboard: scan code (set 1) and the letter a US layout prints there. A letter key
/// counts by its place, as the runner's own table does (`pad_key`): on AZERTY the key in W's place walks forward.
const LETTERS: [(u32, u8); 26] = [
    (0x10, b'Q'),
    (0x11, b'W'),
    (0x12, b'E'),
    (0x13, b'R'),
    (0x14, b'T'),
    (0x15, b'Y'),
    (0x16, b'U'),
    (0x17, b'I'),
    (0x18, b'O'),
    (0x19, b'P'),
    (0x1E, b'A'),
    (0x1F, b'S'),
    (0x20, b'D'),
    (0x21, b'F'),
    (0x22, b'G'),
    (0x23, b'H'),
    (0x24, b'J'),
    (0x25, b'K'),
    (0x26, b'L'),
    (0x2C, b'Z'),
    (0x2D, b'X'),
    (0x2E, b'C'),
    (0x2F, b'V'),
    (0x30, b'B'),
    (0x31, b'N'),
    (0x32, b'M'),
];

/// Which key of the tables `key` is: a letter by its place, anything else by its virtual key. A letter key in
/// none of the letters' places is none (0).
fn key_of(key: &KeyState) -> u8 {
    match LETTERS.iter().find(|(scan, _)| *scan == key.scan_code) {
        Some(&(_, letter)) => letter,
        None if key.virtual_key.is_ascii_uppercase() => 0,
        None => key.virtual_key,
    }
}

/// What the player is in, as far as the runtime can tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerContext {
    /// Nobody has told, or not for [`STALE`]: the on-foot table, and Caps Lock switches by hand.
    Unknown = 0,
    OnFoot = 1,
    InVehicle = 2,
}

/// A context that was not set again for this long is unknown: 500 ms, in the clock of [`super::now`].
const STALE: u64 = 500_000;
/// And the stand-in pad only lets go of a known context once it has seen it unknown for this long (100 ms).
const UNKNOWN_AFTER: u64 = 100_000;

/// The context and when it was set, in one word: no lock between the thread that sets it and the poll.
struct Shared(AtomicU64);

impl Shared {
    const fn new() -> Shared {
        Shared(AtomicU64::new(0))
    }

    fn set(&self, context: PlayerContext, now: u64) {
        self.0.store((now << 2) | context as u64, Ordering::Relaxed);
    }

    fn get(&self, now: u64) -> PlayerContext {
        let word = self.0.load(Ordering::Relaxed);
        if now.saturating_sub(word >> 2) > STALE {
            return PlayerContext::Unknown;
        }
        match word & 3 {
            1 => PlayerContext::OnFoot,
            2 => PlayerContext::InVehicle,
            _ => PlayerContext::Unknown,
        }
    }
}

static CONTEXT: Shared = Shared::new();
/// Whether the driving table is the one in use now.
static DRIVING: AtomicBool = AtomicBool::new(false);

/// Tells the stand-in pad what the player is in. It holds for half a second, so whoever knows says it again and
/// again; a context nobody renews becomes [`PlayerContext::Unknown`]. Lock-free; any thread.
pub fn set_player_context(context: PlayerContext) {
    CONTEXT.set(context, super::now());
}

/// Whether the keyboard and mouse are on the driving table now.
pub fn driving_controls() -> bool {
    DRIVING.load(Ordering::Relaxed)
}

/// Whether the stand-in pad follows the player's context at all: not with the classic table nor with a forced
/// one. Whoever would read the context need not when this is false.
pub fn player_context_wanted() -> bool {
    let config = Config::from_env();
    config.layout == Layout::GtaV && config.drive == Drive::Auto
}

/// Whether the mouse buttons are keys of the layout: of GTA V's, not of the classic one.
pub(super) fn mouse_buttons() -> bool {
    Config::from_env().layout == Layout::GtaV
}

/// What a key does to the pad.
#[derive(Clone, Copy, Debug, PartialEq)]
enum To {
    Button(u32),
    LeftTrigger,
    RightTrigger,
    /// A push of a stick: -1 or 1 (x right, y up).
    LeftX(f32),
    LeftY(f32),
    RightX(f32),
    RightY(f32),
}

type Bind = (u8, To);

/// The keys that mean the same in both tables (mandy's `SHARED`).
const SHARED: &[Bind] = &[
    // Move, steer.
    (b'A', To::LeftX(-1.0)),
    (b'D', To::LeftX(1.0)),
    // Jump and climb on foot, the handbrake in a vehicle.
    (VK_SPACE, To::Button(A)),
    // Enter a vehicle, leave it.
    (VK_ENTER_EXIT, To::Button(Y)),
    // Reload, melee.
    (b'R', To::Button(X)),
    // The weapon wheel: the title's loadout wheel (hold), holster (tap).
    (VK_TAB, To::Button(LEFT_SHOULDER)),
    // Look behind; zoom while aiming.
    (b'C', To::Button(RIGHT_STICK)),
    // Pause: Esc and P.
    (VK_ESCAPE, To::Button(MENU)),
    (b'P', To::Button(MENU)),
    // The map.
    (b'M', To::Button(VIEW)),
    // The phone (up) and its menus; down is the HUD and objective, left the radio menu, right the partner menu.
    (VK_UP, To::Button(UP)),
    (VK_DOWN, To::Button(DOWN)),
    (VK_LEFT, To::Button(LEFT)),
    (VK_RIGHT, To::Button(RIGHT)),
    // Phone and menus: accept, back.
    (VK_RETURN, To::Button(A)),
    (VK_BACK, To::Button(B)),
    // GTA V's radar zoom and info: the same d-pad press as on its pad.
    (b'Z', To::Button(DOWN)),
    // Kept from the layout before, where GTA V has nothing on them.
    (b'Y', To::Button(Y)),
    (b'I', To::RightY(1.0)),
    (b'K', To::RightY(-1.0)),
    (b'J', To::RightX(-1.0)),
    (b'L', To::RightX(1.0)),
    // (The mouse itself is the right stick: `MouseLook`.)
];

/// On foot.
const FOOT_ONLY: &[Bind] = &[
    (b'W', To::LeftY(1.0)),
    (b'S', To::LeftY(-1.0)),
    // Shoot, aim.
    (VK_MOUSE_LEFT, To::RightTrigger),
    (VK_MOUSE_RIGHT, To::LeftTrigger),
    // Sprint: the title runs on a click of the left stick.
    (VK_LSHIFT, To::Button(LEFT_STICK)),
    // GTA V's stealth: the title's crouch.
    (VK_LCONTROL, To::Button(B)),
    // Cover.
    (b'Q', To::Button(RIGHT_SHOULDER)),
    // GTA V's context action: the title interacts with Y.
    (b'E', To::Button(Y)),
];

/// In a vehicle.
const VEHICLE_ONLY: &[Bind] = &[
    // Accelerate; brake and reverse.
    (b'W', To::RightTrigger),
    (b'S', To::LeftTrigger),
    // Lean forward and back on a bike, the nose of an aircraft. Num 4 and 6 roll.
    (VK_LSHIFT, To::LeftY(1.0)),
    (VK_NUMPAD8, To::LeftY(1.0)),
    (VK_LCONTROL, To::LeftY(-1.0)),
    (VK_NUMPAD5, To::LeftY(-1.0)),
    (VK_NUMPAD4, To::LeftX(-1.0)),
    (VK_NUMPAD6, To::LeftX(1.0)),
    // The horn.
    (b'E', To::Button(LEFT_STICK)),
    // Shoot from the vehicle.
    (VK_MOUSE_LEFT, To::Button(RIGHT_SHOULDER)),
    // Duck; the headlights.
    (b'X', To::Button(B)),
    (b'H', To::Button(B)),
    // GTA V's radio wheel: the title's radio menu.
    (b'Q', To::Button(LEFT)),
];

fn table(driving: bool) -> impl Iterator<Item = &'static Bind> {
    SHARED.iter().chain(if driving { VEHICLE_ONLY } else { FOOT_ONLY })
}

fn outputs(driving: bool, key: u8) -> impl Iterator<Item = To> {
    table(driving).filter(move |(k, _)| *k == key).map(|(_, to)| *to)
}

/// Whether `key` is another pad input in a vehicle than on foot: the keys the hand-over rule is about.
fn changes(key: u8) -> bool {
    !outputs(false, key).eq(outputs(true, key))
}

/// The pad of a table, with the keys `on` says are down.
fn pad_of(driving: bool, on: impl Fn(u8) -> bool) -> PadState {
    let mut pad = PadState::default();
    for &(key, to) in table(driving) {
        if !on(key) {
            continue;
        }
        match to {
            To::Button(bit) => pad.buttons |= bit,
            To::LeftTrigger => pad.left_trigger = 1.0,
            To::RightTrigger => pad.right_trigger = 1.0,
            To::LeftX(push) => pad.left_x += push,
            To::LeftY(push) => pad.left_y += push,
            To::RightX(push) => pad.right_x += push,
            To::RightY(push) => pad.right_y += push,
        }
    }
    for axis in [&mut pad.left_x, &mut pad.left_y, &mut pad.right_x, &mut pad.right_y] {
        *axis = axis.clamp(-1.0, 1.0);
    }
    pad
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Layout {
    GtaV,
    Classic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Drive {
    Auto,
    On,
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Config {
    pub(super) layout: Layout,
    pub(super) drive: Drive,
    /// Microseconds after a change of table in which no key that changes with it counts.
    pub(super) settle: u64,
}

impl Default for Config {
    fn default() -> Config {
        Config { layout: Layout::GtaV, drive: Drive::Auto, settle: 400_000 }
    }
}

impl Config {
    /// The runner's table of before.
    pub(super) const CLASSIC: Config = Config { layout: Layout::Classic, drive: Drive::Auto, settle: 400_000 };

    fn parse(keys: Option<&str>, drive: Option<&str>, settle_ms: Option<&str>) -> Config {
        let default = Config::default();
        let word = |v: Option<&str>| v.map(|v| v.trim().to_ascii_lowercase());
        Config {
            layout: match word(keys).as_deref() {
                Some("classic") => Layout::Classic,
                _ => Layout::GtaV,
            },
            drive: match word(drive).as_deref() {
                Some("on" | "1") => Drive::On,
                Some("off" | "0") => Drive::Off,
                _ => Drive::Auto,
            },
            settle: settle_ms
                .and_then(|v| v.trim().parse::<u64>().ok())
                .map_or(default.settle, |ms| ms.min(3000) * 1000),
        }
    }

    pub(super) fn from_env() -> Config {
        static CONFIG: std::sync::LazyLock<Config> = std::sync::LazyLock::new(|| {
            let var = |name: &str| std::env::var(name).ok();
            Config::parse(
                var("VICTORY_OMEGA_KEYS").as_deref(),
                var("VICTORY_OMEGA_KEYS_DRIVE").as_deref(),
                var("VICTORY_OMEGA_KEYS_SETTLE_MS").as_deref(),
            )
        });
        *CONFIG
    }
}

/// A set of keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Keys([u64; 4]);

impl Keys {
    fn of(keys: &[KeyState]) -> Keys {
        let mut set = Keys::default();
        for key in keys.iter().map(key_of).filter(|&k| k != 0) {
            set.0[usize::from(key >> 6)] |= 1 << (key & 63);
        }
        set
    }

    fn has(&self, key: u8) -> bool {
        self.0[usize::from(key >> 6)] & (1 << (key & 63)) != 0
    }

    fn both(&self, other: &Keys) -> Keys {
        Keys(std::array::from_fn(|i| self.0[i] & other.0[i]))
    }

    fn either(&self, other: &Keys) -> Keys {
        Keys(std::array::from_fn(|i| self.0[i] | other.0[i]))
    }

    fn only(&self, keep: impl Fn(u8) -> bool) -> Keys {
        let mut set = Keys::default();
        for key in 0..=u8::MAX {
            if self.has(key) && keep(key) {
                set.0[usize::from(key >> 6)] |= 1 << (key & 63);
            }
        }
        set
    }
}

/// The stand-in pad's keyboard and mouse half: which table counts, and the hand-over between them.
#[derive(Debug)]
pub(super) struct Kbm {
    config: Config,
    driving: bool,
    /// Caps Lock's say while no context is measured.
    by_hand: bool,
    measured: PlayerContext,
    unknown_since: Option<u64>,
    down: Keys,
    /// Keys that were down when the table changed: nothing from them until they are let go.
    latched: Keys,
    settle_until: u64,
}

impl Kbm {
    pub(super) fn new(config: Config) -> Kbm {
        if config.layout == Layout::GtaV {
            tracing::info!("keyboard and mouse: GTA V's PC layout (VICTORY_OMEGA_KEYS=classic for the old one)");
        }
        Kbm {
            config,
            driving: false,
            by_hand: false,
            measured: PlayerContext::Unknown,
            unknown_since: None,
            down: Keys::default(),
            latched: Keys::default(),
            settle_until: 0,
        }
    }

    /// The pad the keys held make, at `now` (microseconds).
    pub(super) fn pad(&mut self, keys: &[KeyState], now: u64) -> PadState {
        let measured = CONTEXT.get(now);
        self.pad_in(keys, measured, now)
    }

    fn pad_in(&mut self, keys: &[KeyState], measured: PlayerContext, now: u64) -> PadState {
        if self.config.layout == Layout::Classic {
            return super::fallback(keys);
        }
        let (mut down, was) = (Keys::of(keys), self.down);
        if down.has(VK_LMENU) || down.has(VK_RMENU) {
            down = down.only(|key| !WITH_ALT.contains(&key));
        }
        let pressed = |key: u8| down.has(key) && !was.has(key);
        let (wanted, why) = match self.config.drive {
            Drive::On => (true, "VICTORY_OMEGA_KEYS_DRIVE=on"),
            Drive::Off => (false, "VICTORY_OMEGA_KEYS_DRIVE=off"),
            Drive::Auto => {
                let measured = self.settled(measured, now);
                if measured != self.measured {
                    self.measured = measured;
                    self.by_hand = false;
                }
                match self.measured {
                    PlayerContext::InVehicle => (true, "the player is in a vehicle"),
                    PlayerContext::OnFoot => (false, "the player is on foot"),
                    PlayerContext::Unknown if pressed(VK_CAPITAL) => {
                        self.by_hand = !self.by_hand;
                        (self.by_hand, "Caps Lock")
                    }
                    PlayerContext::Unknown if pressed(VK_ENTER_EXIT) && self.by_hand => {
                        self.by_hand = false;
                        (false, "F leaves the vehicle; Caps Lock is the driving keys")
                    }
                    PlayerContext::Unknown => (self.by_hand, "what the player is in is not known"),
                }
            }
        };
        if wanted != self.driving {
            self.driving = wanted;
            DRIVING.store(wanted, Ordering::Relaxed);
            self.latched = self.latched.either(&down.only(changes));
            self.settle_until = now + self.config.settle;
            tracing::info!("keyboard and mouse: {} controls ({why})", if wanted { "driving" } else { "on-foot" });
        }
        self.latched = self.latched.both(&down);
        self.down = down;
        let settling = now < self.settle_until;
        let latched = self.latched;
        pad_of(self.driving, |key| down.has(key) && !latched.has(key) && !(settling && changes(key)))
    }

    fn settled(&mut self, measured: PlayerContext, now: u64) -> PlayerContext {
        if measured != PlayerContext::Unknown || self.measured == PlayerContext::Unknown {
            self.unknown_since = None;
            return measured;
        }
        let since = *self.unknown_since.get_or_insert(now);
        if now.saturating_sub(since) < UNKNOWN_AFTER { self.measured } else { measured }
    }
}

/// Mouse look's feel: the speed over the last `tau` seconds, over `full_speed` pixels a second, is the push,
/// lifted past the title's dead zone and shaped by `curve` (mandy's numbers).
#[derive(Clone, Copy, Debug, PartialEq)]
struct LookTune {
    full_speed: f32,
    dead: f32,
    curve: f32,
    tau: f32,
    invert_y: bool,
}

impl LookTune {
    fn from_env() -> LookTune {
        let num = |name: &str, default: f32, lo: f32, hi: f32| {
            std::env::var(name).ok().and_then(|v| v.trim().parse::<f32>().ok()).map_or(default, |v| v.clamp(lo, hi))
        };
        LookTune {
            full_speed: 1600.0 / num("VICTORY_OMEGA_MOUSE_SPEED", 1.0, 0.1, 10.0),
            dead: num("VICTORY_OMEGA_MOUSE_DEADZONE", 0.24, 0.0, 0.9),
            curve: num("VICTORY_OMEGA_MOUSE_CURVE", 0.6, 0.2, 2.0),
            tau: 0.04,
            invert_y: std::env::var_os("VICTORY_OMEGA_MOUSE_INVERT_Y").is_some_and(|v| v == "1"),
        }
    }
}

/// The mouse's recent motion: the samples of the last `tau` seconds.
#[derive(Clone, Debug, Default)]
struct MouseLook {
    samples: VecDeque<(f32, i64, i64)>,
}

impl MouseLook {
    /// Takes the motion since the last sample, `dt` seconds ago, and gives the right stick (x right, y up).
    fn step(&mut self, dx: i64, dy: i64, dt: f32, tune: &LookTune) -> (f32, f32) {
        let dt = dt.clamp(0.001, 0.1);
        self.samples.push_back((dt, dx, dy));
        let mut span: f32 = self.samples.iter().map(|s| s.0).sum();
        while self.samples.len() > 1 && span - self.samples[0].0 >= tune.tau {
            span -= self.samples[0].0;
            self.samples.pop_front();
        }
        let (mx, my) = self.samples.iter().fold((0, 0), |(x, y), s| (x + s.1, y + s.2));
        let (vx, vy) = (mx as f32 / span, my as f32 / span);
        let sx = vx / tune.full_speed;
        let sy = if tune.invert_y { vy } else { -vy } / tune.full_speed;
        let push = sx.hypot(sy);
        if push < 0.004 {
            return (0.0, 0.0);
        }
        let out = tune.dead + (1.0 - tune.dead) * push.min(1.0).powf(tune.curve);
        (sx / push * out, sy / push * out)
    }
}

/// Whether mouse look is on (`VICTORY_OMEGA_MOUSE_LOOK=1`, the F1 menu's MOUSE LOOK), read at each poll.
pub(super) fn look_enabled() -> bool {
    std::env::var_os("VICTORY_OMEGA_MOUSE_LOOK").is_some_and(|v| v == "1")
}

/// The host's half of mouse look: takes the mouse on a click in the game window, gives it back on Esc, the F1
/// menu, focus loss or the switch turned off, and while it is held turns its motion (from the window's centre,
/// where the cursor is put back each sample) into the look stick. The windows hide the cursor meanwhile
/// (`omega_window::MOUSE_LOOK_HELD`).
#[cfg(windows)]
#[derive(Default)]
pub(super) struct Grab {
    captured: bool,
    /// The click that took the mouse is not the title's: the left button counts again once it is up.
    swallow_left: bool,
    left_was: bool,
    look: MouseLook,
    stick: (f32, f32),
    sampled: Option<std::time::Instant>,
}

#[cfg(windows)]
impl Grab {
    /// Once a poll: the motion since the last sample while the mouse is held.
    pub(super) fn poll(&mut self, menu_open: bool) -> Option<(i64, i64)> {
        let now = std::time::Instant::now();
        let dt = self.sampled.map_or(0.008, |at| (now - at).as_secs_f32());
        self.sampled = Some(now);
        let held = if look_enabled() { self.capture(menu_open) } else { None };
        if held.is_none() {
            self.release();
        }
        match held {
            Some((dx, dy)) => self.stick = self.look.step(dx, dy, dt, &LookTune::from_env()),
            None => {
                self.look = MouseLook::default();
                self.stick = (0.0, 0.0);
            }
        }
        held
    }

    /// The right stick mouse look gives now.
    pub(super) fn stick(&self) -> (f32, f32) {
        self.stick
    }

    /// Whether the mouse buttons reach the title now: always without mouse look, only while held with it.
    pub(super) fn buttons_count(&self) -> bool {
        !look_enabled() || self.captured
    }

    /// Whether the left button is the click that took the mouse (not the title's until it is let go).
    pub(super) fn swallowing_left(&self) -> bool {
        self.swallow_left
    }

    fn release(&mut self) {
        if self.captured {
            self.captured = false;
            victory_gpu::omega_window::MOUSE_LOOK_HELD.store(false, Ordering::Relaxed);
            // SAFETY: null frees the cursor.
            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::ClipCursor(std::ptr::null()) };
            tracing::info!("mouse look: the mouse is free");
        }
    }

    fn capture(&mut self, menu_open: bool) -> Option<(i64, i64)> {
        use windows_sys::Win32::Foundation::{POINT, RECT};
        use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
        use windows_sys::Win32::System::Threading::GetCurrentProcessId;
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            ClipCursor, GetClientRect, GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId, SetCursorPos,
        };
        const VK_LBUTTON: i32 = 0x01;
        // SAFETY: plain query.
        let down = |vk: i32| unsafe { GetAsyncKeyState(vk) } < 0;
        let left = down(VK_LBUTTON);
        let clicked = left && !self.left_was;
        self.left_was = left;
        if self.swallow_left && !left {
            self.swallow_left = false;
        }
        if menu_open {
            return None;
        }
        // The window in front, when it is one of ours (the title's or the runner's own).
        let mut process = 0;
        // SAFETY: plain queries; a null window gives process 0.
        let window = unsafe {
            let window = GetForegroundWindow();
            GetWindowThreadProcessId(window, &mut process);
            (process == GetCurrentProcessId() && !window.is_null()).then_some(window)
        }?;
        let mut rect = RECT::default();
        let mut origin = POINT::default();
        // SAFETY: outputs are local.
        let ok = unsafe { GetClientRect(window, &mut rect) != 0 && ClientToScreen(window, &mut origin) != 0 };
        if !ok || rect.right <= 0 || rect.bottom <= 0 {
            return None;
        }
        let client = RECT {
            left: origin.x,
            top: origin.y,
            right: origin.x + rect.right,
            bottom: origin.y + rect.bottom,
        };
        let mut point = POINT::default();
        // SAFETY: output is local.
        if unsafe { GetCursorPos(&mut point) } == 0 {
            return None;
        }
        let just_taken = !self.captured;
        if just_taken {
            let inside =
                (client.left..client.right).contains(&point.x) && (client.top..client.bottom).contains(&point.y);
            if !(clicked && inside) {
                return None;
            }
            self.captured = true;
            self.swallow_left = true;
            victory_gpu::omega_window::MOUSE_LOOK_HELD.store(true, Ordering::Relaxed);
            tracing::info!("mouse look: the window holds the mouse (Esc frees it)");
        } else if down(i32::from(VK_ESCAPE)) {
            return None;
        }
        let centre = ((client.left + client.right) / 2, (client.top + client.bottom) / 2);
        // The cursor is put at the centre after each sample, so its distance from there is the motion; the first
        // sample after the click starts from wherever the click was.
        let motion = if just_taken {
            (0, 0)
        } else {
            (i64::from(point.x - centre.0), i64::from(point.y - centre.1))
        };
        // SAFETY: a point and a rectangle on screen.
        unsafe {
            ClipCursor(&client);
            SetCursorPos(centre.0, centre.1);
        }
        Some(motion)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u64 = 1000;
    const FOOT: PlayerContext = PlayerContext::OnFoot;
    const CAR: PlayerContext = PlayerContext::InVehicle;
    const UNKNOWN: PlayerContext = PlayerContext::Unknown;

    /// A key as the host gives it: a letter with the scan code of its place on a US keyboard.
    fn key(vk: u8) -> KeyState {
        let scan_code = LETTERS.iter().find(|(_, letter)| *letter == vk).map_or(0, |&(scan, _)| scan);
        KeyState { scan_code, virtual_key: vk, ..Default::default() }
    }

    fn keys(held: &[u8]) -> Vec<KeyState> {
        held.iter().map(|&vk| key(vk)).collect()
    }

    fn foot(held: &[u8]) -> PadState {
        pad_of(false, |key| held.contains(&key))
    }

    fn car(held: &[u8]) -> PadState {
        pad_of(true, |key| held.contains(&key))
    }

    fn button(bit: u32) -> PadState {
        PadState { buttons: bit, ..Default::default() }
    }

    fn kbm() -> Kbm {
        Kbm::new(Config::default())
    }

    fn fires_or_drives(pad: &PadState) -> bool {
        pad.left_trigger != 0.0 || pad.right_trigger != 0.0 || pad.buttons & RIGHT_SHOULDER != 0
    }

    #[test]
    fn on_foot_is_gta_vs_layout() {
        assert_eq!(foot(b"W"), PadState { left_y: 1.0, ..Default::default() });
        assert_eq!(foot(b"S"), PadState { left_y: -1.0, ..Default::default() });
        assert_eq!(foot(b"A"), PadState { left_x: -1.0, ..Default::default() });
        assert_eq!(foot(b"D"), PadState { left_x: 1.0, ..Default::default() });
        assert_eq!(foot(b"WS"), PadState::default());
        assert_eq!(foot(&[VK_MOUSE_LEFT]), PadState { right_trigger: 1.0, ..Default::default() });
        assert_eq!(foot(&[VK_MOUSE_RIGHT]), PadState { left_trigger: 1.0, ..Default::default() });
        for (key, bit) in [
            (VK_SPACE, A),
            (VK_LSHIFT, LEFT_STICK),
            (VK_LCONTROL, B),
            (b'Q', RIGHT_SHOULDER),
            (b'R', X),
            (b'F', Y),
            (b'E', Y),
            (VK_TAB, LEFT_SHOULDER),
            (b'C', RIGHT_STICK),
            (b'M', VIEW),
            (VK_ESCAPE, MENU),
            (b'P', MENU),
            (VK_UP, UP),
            (VK_DOWN, DOWN),
            (VK_LEFT, LEFT),
            (VK_RIGHT, RIGHT),
            (VK_RETURN, A),
            (VK_BACK, B),
            (b'Z', DOWN),
            (b'Y', Y),
        ] {
            assert_eq!(foot(&[key]), button(bit), "key {key:#x}");
        }
        assert_eq!(foot(b"IL"), PadState { right_x: 1.0, right_y: 1.0, ..Default::default() });
        for key in *b"VGXHOTBN1234567890" {
            assert_eq!(foot(&[key]), PadState::default(), "key {}", key as char);
        }
        assert_eq!(foot(&[VK_CAPITAL, VK_NUMPAD8, VK_NUMPAD5, VK_LMENU, VK_RMENU]), PadState::default());
    }

    #[test]
    fn letters_count_by_their_place() {
        let mut k = kbm();
        // AZERTY: the key printed Z is in W's place, and walks forward; the key printed W (Z's place) is Z.
        let azerty_z = KeyState { scan_code: 0x11, virtual_key: b'Z', ..Default::default() };
        assert_eq!(k.pad(&[azerty_z], 0), PadState { left_y: 1.0, ..Default::default() });
        // A letter key outside the letters' places (AZERTY's M, where US has ';') is no key of the tables.
        let azerty_m = KeyState { scan_code: 0x27, virtual_key: b'M', ..Default::default() };
        assert_eq!(key_of(&azerty_m), 0);
        // Other keys by their virtual key.
        assert_eq!(key_of(&KeyState { scan_code: 0x39, virtual_key: VK_SPACE, ..Default::default() }), VK_SPACE);
    }

    #[test]
    fn alt_tab_presses_nothing() {
        let mut k = kbm();
        assert_eq!(k.pad_in(&keys(&[VK_LMENU]), FOOT, 0), PadState::default());
        for key in [VK_TAB, VK_RETURN, VK_SPACE, VK_ESCAPE] {
            assert_eq!(k.pad_in(&keys(&[VK_LMENU, key]), FOOT, 8 * MS), PadState::default(), "key {key:#x}");
            assert_eq!(k.pad_in(&keys(&[VK_RMENU, key]), FOOT, 16 * MS), PadState::default(), "key {key:#x}");
        }
        assert_eq!(k.pad_in(&keys(&[VK_LMENU, b'W']), FOOT, 24 * MS), PadState { left_y: 1.0, ..Default::default() });
        assert_eq!(k.pad_in(&keys(&[VK_TAB]), FOOT, 32 * MS), button(LEFT_SHOULDER));
    }

    #[test]
    fn in_a_vehicle_w_and_s_are_the_triggers_and_the_mouse_shoots() {
        assert_eq!(car(b"W"), PadState { right_trigger: 1.0, ..Default::default() });
        assert_eq!(car(b"S"), PadState { left_trigger: 1.0, ..Default::default() });
        assert_eq!(car(b"A"), PadState { left_x: -1.0, ..Default::default() });
        assert_eq!(car(&[VK_LSHIFT]), PadState { left_y: 1.0, ..Default::default() });
        assert_eq!(car(&[VK_LCONTROL]), PadState { left_y: -1.0, ..Default::default() });
        assert_eq!(car(&[VK_NUMPAD5, VK_NUMPAD6]), PadState { left_x: 1.0, left_y: -1.0, ..Default::default() });
        assert_eq!(car(&[VK_MOUSE_LEFT]), button(RIGHT_SHOULDER));
        assert_eq!(car(&[VK_MOUSE_RIGHT]), PadState::default());
        for (key, bit) in [(b'E', LEFT_STICK), (b'X', B), (b'H', B), (b'Q', LEFT), (b'F', Y), (VK_SPACE, A)] {
            assert_eq!(car(&[key]), button(bit), "key {key:#x}");
        }
    }

    #[test]
    fn the_mouse_never_drives_and_w_never_shoots() {
        for mouse in [VK_MOUSE_LEFT, VK_MOUSE_RIGHT] {
            assert!(outputs(true, mouse).all(|to| !matches!(to, To::LeftTrigger | To::RightTrigger)));
        }
        for key in *b"WASD" {
            assert!(outputs(false, key).all(|to| matches!(to, To::LeftX(_) | To::LeftY(_))), "{}", key as char);
            assert!(outputs(true, key).all(|to| to != To::Button(RIGHT_SHOULDER)), "{}", key as char);
        }
        for key in [b'W', b'S', VK_MOUSE_LEFT, VK_MOUSE_RIGHT, VK_LSHIFT, VK_LCONTROL, b'Q', b'E', b'X', b'H'] {
            assert!(changes(key), "key {key:#x}");
        }
        for key in [b'A', b'D', VK_SPACE, b'F', b'R', b'C', VK_TAB, VK_ESCAPE, VK_UP, b'M', b'V'] {
            assert!(!changes(key), "key {key:#x}");
        }
    }

    #[test]
    fn entering_a_vehicle_with_keys_held_neither_shoots_nor_accelerates() {
        let mut k = kbm();
        let held = keys(&[b'W', VK_MOUSE_LEFT, b'A']);
        let pad = k.pad_in(&held, FOOT, 0);
        assert_eq!(pad, PadState { left_x: -1.0, left_y: 1.0, right_trigger: 1.0, ..Default::default() });
        for ms in [8, 100, 399, 400, 1000, 60_000] {
            let pad = k.pad_in(&held, CAR, ms * MS);
            assert_eq!(pad, PadState { left_x: -1.0, ..Default::default() }, "{ms} ms");
        }
        k.pad_in(&keys(b"WA"), CAR, 60_008 * MS);
        let pad = k.pad_in(&held, CAR, 60_016 * MS);
        assert_eq!(pad, PadState { buttons: RIGHT_SHOULDER, left_x: -1.0, ..Default::default() });
        k.pad_in(&keys(&[]), CAR, 60_024 * MS);
        assert_eq!(k.pad_in(&keys(b"W"), CAR, 60_032 * MS), PadState { right_trigger: 1.0, ..Default::default() });
    }

    #[test]
    fn no_set_of_held_keys_fires_or_drives_across_a_change() {
        let changing = [b'W', b'S', VK_MOUSE_LEFT, VK_MOUSE_RIGHT, VK_LSHIFT, VK_LCONTROL, b'Q', b'E', b'X', b'H'];
        for (from, to) in [(FOOT, CAR), (CAR, FOOT), (UNKNOWN, CAR), (CAR, UNKNOWN)] {
            for mask in 0u32..1 << changing.len() {
                let held: Vec<u8> =
                    changing.iter().enumerate().filter(|(i, _)| mask & (1 << i) != 0).map(|(_, k)| *k).collect();
                let held = keys(&held);
                let mut k = kbm();
                k.pad_in(&keys(&[]), from, 0);
                k.pad_in(&held, from, 1000 * MS);
                for ms in [1008, 1100, 1399, 1400, 1500, 9000] {
                    let pad = k.pad_in(&held, to, ms * MS);
                    if to == UNKNOWN && ms < 1108 {
                        continue;
                    }
                    assert_eq!(pad, PadState::default(), "{from:?} to {to:?}, keys {mask:#b}, {ms} ms");
                    assert!(!fires_or_drives(&pad));
                }
            }
        }
    }

    #[test]
    fn caps_lock_switches_by_hand_while_the_context_is_unknown() {
        let mut k = kbm();
        assert_eq!(k.pad_in(&keys(b"W"), UNKNOWN, 0), PadState { left_y: 1.0, ..Default::default() });
        k.pad_in(&keys(&[]), UNKNOWN, 8 * MS);
        k.pad_in(&keys(&[VK_CAPITAL]), UNKNOWN, 16 * MS);
        assert!(k.driving);
        k.pad_in(&keys(&[]), UNKNOWN, 2008 * MS);
        assert_eq!(k.pad_in(&keys(b"W"), UNKNOWN, 2016 * MS), PadState { right_trigger: 1.0, ..Default::default() });
        // F leaves the vehicle: on foot again.
        k.pad_in(&keys(&[]), UNKNOWN, 3000 * MS);
        assert_eq!(k.pad_in(&keys(b"F"), UNKNOWN, 3008 * MS), button(Y));
        assert!(!k.driving);
        // A measured context wins, and Caps Lock is no switch then.
        k.pad_in(&keys(&[]), FOOT, 4000 * MS);
        k.pad_in(&keys(&[VK_CAPITAL]), FOOT, 4100 * MS);
        assert!(!k.driving);
    }

    #[test]
    fn a_context_nobody_renews_is_unknown() {
        let shared = Shared::new();
        assert_eq!(shared.get(0), UNKNOWN);
        shared.set(CAR, 1000 * MS);
        assert_eq!(shared.get(1500 * MS), CAR);
        assert_eq!(shared.get(1501 * MS), UNKNOWN);
        shared.set(FOOT, 1600 * MS);
        assert_eq!(shared.get(1700 * MS), FOOT);
    }

    #[test]
    fn the_switches_read() {
        assert_eq!(Config::parse(None, None, None), Config::default());
        assert_eq!(Config::parse(Some(" Classic "), None, None).layout, Layout::Classic);
        assert_eq!(Config::parse(Some("gta5"), None, None).layout, Layout::GtaV);
        assert_eq!(Config::parse(None, Some("on"), None).drive, Drive::On);
        assert_eq!(Config::parse(None, Some("OFF"), None).drive, Drive::Off);
        assert_eq!(Config::parse(None, None, Some("99999")).settle, 3000 * MS);
        assert_eq!(Config::parse(None, None, Some("soon")).settle, 400 * MS);
    }

    #[test]
    fn classic_is_the_table_of_before() {
        let mut k = Kbm::new(Config::CLASSIC);
        let held = keys(&[b'W', b'Z', VK_MOUSE_LEFT]);
        assert_eq!(k.pad_in(&held, CAR, 0), super::super::fallback(&held));
    }

    #[test]
    fn mouse_look_turns_speed_into_a_stick_past_the_dead_zone() {
        let tune = LookTune { full_speed: 1600.0, dead: 0.24, curve: 0.6, tau: 0.04, invert_y: false };
        let mut look = MouseLook::default();
        // Still: nothing.
        assert_eq!(look.step(0, 0, 0.008, &tune), (0.0, 0.0));
        // Right at 800 px/s: a push to the right past the dead zone, not a full one.
        let (x, y) = look.step(6, 0, 0.008, &tune);
        let (x, _) = (0..5).fold((x, y), |_, _| look.step(6, 0, 0.008, &tune));
        assert!(x > 0.24 && x < 1.0, "{x}");
        // Moving the mouse up looks up (y positive), and fast is a full push.
        let mut look = MouseLook::default();
        let (_, y) = (0..6).fold((0.0, 0.0), |_, _| look.step(0, -40, 0.008, &tune));
        assert!((y - 1.0).abs() < 1e-4, "{y}");
        // The stick lets go `tau` after the mouse stops.
        let (x, y) = (0..6).fold((1.0, 1.0), |_, _| look.step(0, 0, 0.008, &tune));
        assert_eq!((x, y), (0.0, 0.0));
        // Inverted y.
        let tune = LookTune { invert_y: true, ..tune };
        let mut look = MouseLook::default();
        let (_, y) = (0..6).fold((0.0, 0.0), |_, _| look.step(0, -40, 0.008, &tune));
        assert!(y < 0.0);
    }
}
