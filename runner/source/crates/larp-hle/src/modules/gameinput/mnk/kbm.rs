//! Native keyboard and mouse (preview): an optional second mode beside the
//! `bindings.ini` layout. One catalog of actions with stable ids is the only
//! source for dispatch, the saved file (`native-controls.ini`), the F1 editor
//! and the prompt keys. The mode is off until the player selects it;
//! `OMEGA_NATIVE_KBM=0` keeps it off whatever the file says.
//!
//! The router is pure: keys in, actions out, for one explicit context. A key
//! has one pad owner per context. A key still held when the context changes,
//! or when the window loses the focus, does nothing new until let go.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// What the player is doing, highest precedence first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Ctx {
    Menu,
    Map,
    Photo,
    Phone,
    Wheel,
    Radio,
    Activity,
    Talk,
    #[default]
    Foot,
    Drive,
    Boat,
    Passenger,
    Plane,
    Heli,
}

const fn bit(ctx: Ctx) -> u16 {
    1 << ctx as u8
}

const MENU: u16 = bit(Ctx::Menu);
const MAP: u16 = bit(Ctx::Map);
const PHOTO: u16 = bit(Ctx::Photo);
const UI: u16 = MENU | MAP | PHOTO;
const PHONE: u16 = bit(Ctx::Phone);
const WHEEL: u16 = bit(Ctx::Wheel);
const RADIO: u16 = bit(Ctx::Radio);
const GAME: u16 = bit(Ctx::Activity);
const TALK: u16 = bit(Ctx::Talk);
const FOOT: u16 = bit(Ctx::Foot);
const DRIVE: u16 = bit(Ctx::Drive);
const BOAT: u16 = bit(Ctx::Boat);
const PASSENGER: u16 = bit(Ctx::Passenger);
const PLANE: u16 = bit(Ctx::Plane);
const HELI: u16 = bit(Ctx::Heli);
const LAND: u16 = DRIVE | BOAT;
const SEATED: u16 = LAND | PASSENGER;
const AIR: u16 = PLANE | HELI;
const WALK: u16 = FOOT | TALK;

/// The editor's context tabs.
pub const TABS: [(&str, u16); 7] = [
    ("On foot", WALK),
    ("Driving", SEATED),
    ("Aircraft", AIR),
    ("Phone", PHONE),
    ("Wheel and radio", WHEEL | RADIO),
    ("Activities", GAME),
    ("Menus and map", UI),
];

/// Pad directions of the two sticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

/// The actions the title reads itself (`native_actions`), past the pad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Native {
    Headlights,
    Detonate,
    Shoulder,
    Dive,
    VehicleAim,
    Camera,
    LookBehind,
    RadioNext,
    RadioPrev,
    Holster,
    PrevWeapon,
}

/// What an action does. `Act` is a button named by the Classic layout and
/// moved to the game's current layout; `Pad` is that button as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    Act(u32),
    Pad(u32),
    Lt,
    Rt,
    Move(Dir),
    Look(Dir),
    Focus,
    Sprint,
    Jump,
    Crouch,
    Block,
    Confirm,
    /// The title's contextual X action, read natively.
    Context,
    Own(Native),
}

#[derive(Debug)]
pub struct Action {
    /// Stable: the saved file's key. Never reuse or rename one.
    pub id: &'static str,
    pub label: &'static str,
    pub ctx: u16,
    pub out: Out,
    pub keys: [u8; 2],
}

use super::{PadState, A, B, DOWN, LEFT, LEFT_SHOULDER, LEFT_STICK, MENU as PAD_MENU, RIGHT, RIGHT_SHOULDER, RIGHT_STICK, UP, VIEW, X, Y};

const SHIFT: u8 = 0x10;
const CTRL: u8 = 0x11;
const ENTER: u8 = 0x0D;
const BACKSPACE: u8 = 0x08;
const TAB: u8 = 0x09;
const CAPS: u8 = 0x14;
const ESC: u8 = 0x1B;
const SPACE: u8 = 0x20;
const AR_LEFT: u8 = 0x25;
const AR_UP: u8 = 0x26;
const AR_RIGHT: u8 = 0x27;
const AR_DOWN: u8 = 0x28;
const COMMA: u8 = 0xBC;
const PERIOD: u8 = 0xBE;
const BACKSLASH: u8 = 0xDC;
const M1: u8 = 1;
const M2: u8 = 2;
const M3: u8 = 4;
const M4: u8 = 5;

const fn act(id: &'static str, label: &'static str, ctx: u16, out: Out, a: u8, b: u8) -> Action {
    Action { id, label, ctx, out, keys: [a, b] }
}

/// The catalog. Order is priority when a saved file puts one key on two
/// actions of a context.
pub const ACTIONS: &[Action] = &[
    // Sticks.
    act("move.forward", "Move forward", WALK | PHONE | GAME, Out::Move(Dir::Up), b'W', 0),
    act("move.back", "Move back", WALK | PHONE | GAME, Out::Move(Dir::Down), b'S', 0),
    act("move.left", "Move left", WALK | PHONE | GAME, Out::Move(Dir::Left), b'A', 0),
    act("move.right", "Move right", WALK | PHONE | GAME, Out::Move(Dir::Right), b'D', 0),
    act("look.up", "Right stick up", WALK | SEATED | GAME, Out::Look(Dir::Up), b'I', 0),
    act("look.down", "Right stick down", WALK | SEATED | GAME, Out::Look(Dir::Down), b'K', 0),
    act("look.left", "Right stick left", WALK | SEATED | GAME, Out::Look(Dir::Left), b'J', 0),
    act("look.right", "Right stick right", WALK | SEATED | GAME, Out::Look(Dir::Right), b'L', 0),
    // On foot.
    act("foot.sprint", "Sprint", WALK, Out::Sprint, SHIFT, 0),
    act("foot.jump", "Jump", WALK, Out::Jump, SPACE, 0),
    act("foot.crouch", "Crouch", WALK, Out::Crouch, CTRL, b'C'),
    act("foot.confirm", "Confirm / accept prompt", FOOT, Out::Confirm, ENTER, 0),
    act("foot.enter", "Enter vehicle / interact", FOOT, Out::Act(Y), b'F', 0),
    act("foot.cover", "Take cover / gesture", WALK, Out::Act(RIGHT_SHOULDER), b'Q', 0),
    act("foot.reload", "Reload / melee", FOOT, Out::Act(B), b'R', 0),
    act("foot.block", "Block / counter", FOOT, Out::Block, b'E', 0),
    act("foot.context", "Contextual action", FOOT, Out::Context, b'X', 0),
    act("foot.aim", "Aim", WALK, Out::Lt, M2, 0),
    act("foot.fire", "Fire", WALK, Out::Rt, M1, 0),
    act("foot.stick_click", "Look behind / melee camera", WALK, Out::Pad(RIGHT_STICK), M3, 0),
    act("foot.left_click", "Left stick click (camera grid)", FOOT, Out::Pad(LEFT_STICK), b'H', 0),
    act("foot.shoulder", "Switch shoulder", FOOT, Out::Own(Native::Shoulder), b'X', 0),
    act("foot.dive", "Dive (swimming)", FOOT, Out::Own(Native::Dive), CTRL, 0),
    act("foot.holster", "Holster", FOOT, Out::Own(Native::Holster), b'Z', 0),
    act("foot.prev_weapon", "Previous weapon", FOOT, Out::Own(Native::PrevWeapon), M4, 0),
    act("foot.detonate", "Detonate", FOOT, Out::Own(Native::Detonate), b'G', 0),
    // Focused on a person.
    act("talk.greet", "Greet / pet", TALK, Out::Pad(A), b'R', 0),
    act("talk.antagonize", "Antagonize / scold", TALK, Out::Pad(X), b'F', 0),
    act("talk.rob", "Rob", TALK, Out::Pad(B), b'E', 0),
    act("talk.follow", "Fourth prompt", TALK, Out::Pad(Y), b'X', 0),
    // Seated, shared.
    act("vehicle.exit", "Exit vehicle", SEATED | AIR, Out::Act(Y), b'F', 0),
    act("vehicle.weapon", "Drive-by / shoulder button", PASSENGER | DRIVE | BOAT, Out::Act(RIGHT_SHOULDER), b'Q', M1),
    act("vehicle.x", "X button", DRIVE | PASSENGER, Out::Pad(X), b'X', 0),
    act("vehicle.throttle", "Accelerate", LAND, Out::Rt, b'W', 0),
    act("vehicle.brake", "Brake / reverse", LAND, Out::Lt, b'S', 0),
    act("vehicle.steer_left", "Steer left", SEATED, Out::Move(Dir::Left), b'A', 0),
    act("vehicle.steer_right", "Steer right", SEATED, Out::Move(Dir::Right), b'D', 0),
    act("vehicle.lean_forward", "Lean forward", DRIVE, Out::Move(Dir::Up), SHIFT, 0),
    act("vehicle.lean_back", "Lean back", DRIVE, Out::Move(Dir::Down), CTRL, 0),
    act("drive.handbrake", "Handbrake", DRIVE, Out::Pad(A), SPACE, 0),
    act("boat.jump", "Boat jump", BOAT, Out::Pad(X), SPACE, 0),
    act("drive.horn", "Horn", LAND, Out::Act(LEFT_STICK), b'E', 0),
    act("drive.headlights", "Headlights", DRIVE, Out::Own(Native::Headlights), b'H', 0),
    act("drive.aim", "Drive-by aim", SEATED, Out::Own(Native::VehicleAim), M2, 0),
    act("drive.look_behind", "Look behind", SEATED, Out::Own(Native::LookBehind), b'B', 0),
    act("drive.radio_next", "Next station", SEATED, Out::Own(Native::RadioNext), PERIOD, 0),
    act("drive.radio_prev", "Previous station", SEATED, Out::Own(Native::RadioPrev), COMMA, 0),
    // Aircraft.
    act("air.throttle_up", "Throttle up", AIR, Out::Rt, SHIFT, 0),
    act("air.throttle_down", "Throttle down", AIR, Out::Lt, CTRL, 0),
    act("air.pitch_down", "Pitch nose down", AIR, Out::Move(Dir::Up), b'W', 0),
    act("air.pitch_up", "Pitch nose up", AIR, Out::Move(Dir::Down), b'S', 0),
    act("air.roll_left", "Roll left", AIR, Out::Move(Dir::Left), b'A', 0),
    act("air.roll_right", "Roll right", AIR, Out::Move(Dir::Right), b'D', 0),
    act("air.yaw_left", "Yaw left", AIR, Out::Pad(X), b'Q', 0),
    act("air.yaw_right", "Yaw right", AIR, Out::Pad(B), b'E', 0),
    act("air.fire", "Fire", AIR, Out::Pad(RIGHT_SHOULDER), SPACE, M1),
    act("air.gear", "Landing gear", PLANE | HELI, Out::Pad(LEFT_STICK), b'G', 0),
    // Phone and in-world prompts that own the keys.
    act("phone.confirm", "Confirm", PHONE, Out::Pad(A), ENTER, M1),
    act("phone.back", "Back", PHONE, Out::Pad(B), BACKSPACE, 0),
    act("phone.action", "Action (menu stays open)", PHONE, Out::Pad(X), SPACE, 0),
    act("phone.alternate", "Alternate action", PHONE, Out::Pad(Y), b'F', 0),
    // Weapon wheel and radio.
    act("wheel.hold", "Weapon wheel (hold)", WALK | SEATED | WHEEL | RADIO, Out::Pad(LEFT_SHOULDER), TAB, 0),
    act("wheel.group", "Weapons / Items", WHEEL, Out::Pad(RIGHT_SHOULDER), b'R', 0),
    act("wheel.prev", "Previous variant", WHEEL, Out::Lt, b'A', 0),
    act("wheel.next", "Next variant", WHEEL, Out::Rt, b'D', 0),
    act("wheel.style_up", "Wear style up", WHEEL, Out::Pad(UP), b'W', 0),
    act("wheel.style_down", "Wear style down", WHEEL, Out::Pad(DOWN), b'S', 0),
    act("wheel.confirm", "Equip / confirm", WHEEL | RADIO, Out::Pad(A), ENTER, M1),
    act("wheel.use", "Use item", WHEEL | RADIO, Out::Pad(X), SPACE, b'X'),
    act("wheel.back", "Back", WHEEL | RADIO, Out::Pad(B), BACKSPACE, 0),
    act("radio.up", "Radio row up", RADIO, Out::Look(Dir::Up), b'W', super::WHEEL_UP),
    act("radio.down", "Radio row down", RADIO, Out::Look(Dir::Down), b'S', super::WHEEL_DOWN),
    act("radio.prev", "Station back", RADIO, Out::Lt, b'A', 0),
    act("radio.next", "Station forward", RADIO, Out::Rt, b'D', 0),
    // Minigames and activities: literal buttons.
    act("activity.confirm", "Confirm", GAME, Out::Pad(A), ENTER, b'E'),
    act("activity.action", "Action", GAME, Out::Pad(X), SPACE, 0),
    act("activity.back", "Back", GAME, Out::Pad(B), b'R', BACKSPACE),
    act("activity.alternate", "Alternate", GAME, Out::Pad(Y), b'F', 0),
    act("activity.left_trigger", "Left trigger", GAME, Out::Lt, M2, 0),
    act("activity.right_trigger", "Right trigger", GAME, Out::Rt, M1, 0),
    act("activity.stick_click", "Right stick click", GAME, Out::Pad(RIGHT_STICK), M3, 0),
    act("activity.shoulder_left", "Left shoulder", GAME, Out::Pad(LEFT_SHOULDER), b'Q', 0),
    act("activity.shoulder_right", "Right shoulder", GAME, Out::Pad(RIGHT_SHOULDER), TAB, 0),
    // Menus, map and photo mode.
    act("menu.up", "Up", UI, Out::Pad(UP), AR_UP, 0),
    act("menu.down", "Down", UI, Out::Pad(DOWN), AR_DOWN, 0),
    act("menu.left", "Left", UI, Out::Pad(LEFT), AR_LEFT, 0),
    act("menu.right", "Right", UI, Out::Pad(RIGHT), AR_RIGHT, 0),
    act("menu.stick_up", "Stick up", UI, Out::Move(Dir::Up), b'W', 0),
    act("menu.stick_down", "Stick down", UI, Out::Move(Dir::Down), b'S', 0),
    act("menu.stick_left", "Stick left", UI, Out::Move(Dir::Left), b'A', 0),
    act("menu.stick_right", "Stick right", UI, Out::Move(Dir::Right), b'D', 0),
    act("menu.accept", "Accept", UI, Out::Pad(A), ENTER, SPACE),
    act("menu.back", "Back", MENU | PHOTO, Out::Pad(B), BACKSPACE, b'R'),
    act("map.back", "Back", MAP, Out::Pad(B), BACKSPACE, b'R'),
    act("map.recenter", "Recenter", MAP, Out::Pad(LEFT_STICK), b'C', 0),
    act("map.view_2d", "2D view", MAP, Out::Pad(RIGHT_STICK), CAPS, 0),
    act("menu.x", "X option", UI, Out::Pad(X), b'X', 0),
    act("menu.y", "Y option", UI, Out::Pad(Y), b'F', 0),
    act("menu.tab_left", "Previous tab", UI, Out::Pad(LEFT_SHOULDER), b'Q', TAB),
    act("menu.tab_right", "Next tab", UI, Out::Pad(RIGHT_SHOULDER), b'E', 0),
    // Everywhere in the world.
    act("game.focus", "Focus (toggle)", WALK | SEATED | AIR, Out::Focus, CAPS, 0),
    act("game.pause", "Pause", WALK | SEATED | AIR | PHONE | WHEEL | GAME | UI, Out::Pad(PAD_MENU), ESC, 0),
    act("game.map", "Map", WALK | SEATED | AIR | PHONE | GAME | UI, Out::Pad(VIEW), b'M', 0),
    act("game.camera", "Camera view", WALK | SEATED | AIR, Out::Own(Native::Camera), b'V', 0),
    act("game.phone_up", "Phone / D-pad up", WALK | SEATED | AIR | PHONE, Out::Pad(UP), AR_UP, 0),
    act("game.dpad_down", "D-pad down / radar", WALK | SEATED | AIR | PHONE, Out::Pad(DOWN), AR_DOWN, BACKSLASH),
    act("game.dpad_left", "D-pad left", WALK | SEATED | AIR | PHONE, Out::Pad(LEFT), AR_LEFT, 0),
    act("game.dpad_right", "D-pad right", WALK | SEATED | AIR | PHONE, Out::Pad(RIGHT), AR_RIGHT, b'T'),
];

/// An action that may share its key with the context's pad action: the title
/// only reads it in a state of its own (swimming, aiming).
fn rides_along(a: &Action) -> bool {
    matches!(a.out, Out::Own(Native::Dive | Native::Shoulder))
}

/// The index of an id.
pub fn find(id: &str) -> Option<usize> {
    ACTIONS.iter().position(|a| a.id.eq_ignore_ascii_case(id))
}

/// The saved choices: a primary and a secondary key per action, and the mode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub native: bool,
    pub keys: Vec<[u8; 2]>,
}

impl Default for Profile {
    fn default() -> Self {
        Self { native: false, keys: ACTIONS.iter().map(|a| a.keys).collect() }
    }
}

impl Profile {
    /// Reads a file's text. Unknown ids and keys are kept out, the default stays.
    pub fn parse(text: &str) -> Self {
        let mut profile = Self::default();
        for line in text.trim_start_matches('\u{FEFF}').lines() {
            let line = line.split('#').next().unwrap_or("");
            let Some((name, value)) = line.split_once('=') else { continue };
            let (name, value) = (name.trim(), value.trim());
            if name.eq_ignore_ascii_case("Mode") {
                profile.native = value.eq_ignore_ascii_case("native");
                continue;
            }
            let Some(i) = find(name) else { continue };
            let mut keys = [0u8; 2];
            let mut bad = false;
            for (slot, part) in value.split(',').map(str::trim).take(2).enumerate() {
                match part {
                    "" | "none" => {}
                    part => match key_of(part) {
                        Some(vk) => keys[slot] = vk,
                        None => bad = true,
                    },
                }
            }
            if !bad {
                profile.keys[i] = keys;
            }
        }
        profile
    }

    /// The other action of `i`'s contexts that `vk` would also fire, if any.
    pub fn conflict(&self, i: usize, vk: u8) -> Option<usize> {
        if vk == 0 || rides_along(&ACTIONS[i]) {
            return None;
        }
        (0..ACTIONS.len()).find(|&j| {
            j != i && ACTIONS[j].ctx & ACTIONS[i].ctx != 0 && !rides_along(&ACTIONS[j]) && self.keys[j].contains(&vk)
        })
    }

    /// The actions of `ctx` that `vk` fires: its pad owner first, then riders.
    pub fn owners(&self, ctx: Ctx, vk: u8) -> impl Iterator<Item = usize> + '_ {
        let here = move |j: usize| ACTIONS[j].ctx & bit(ctx) != 0 && self.keys[j].contains(&vk);
        let pad = (0..ACTIONS.len()).find(|&j| here(j) && !rides_along(&ACTIONS[j]));
        pad.into_iter().chain((0..ACTIONS.len()).filter(move |&j| here(j) && rides_along(&ACTIONS[j])))
    }

    /// Every key the profile binds, once each.
    pub fn bound_vks(&self) -> Vec<u8> {
        let mut keys: Vec<u8> = self.keys.iter().flatten().copied().filter(|&vk| vk != 0).collect();
        keys.sort_unstable();
        keys.dedup();
        keys
    }
}

fn key_of(name: &str) -> Option<u8> {
    match name {
        "WheelUp" => Some(super::WHEEL_UP),
        "WheelDown" => Some(super::WHEEL_DOWN),
        name => super::key(name),
    }
}

pub fn key_name(vk: u8) -> String {
    match vk {
        0 => "none".to_owned(),
        super::WHEEL_UP => "WheelUp".to_owned(),
        super::WHEEL_DOWN => "WheelDown".to_owned(),
        vk => super::vk_name(vk),
    }
}

/// Turns held keys into actions. One per input path.
#[derive(Default)]
pub struct Router {
    ctx: Option<Ctx>,
    down: Vec<u8>,
    /// Keys that do nothing until let go.
    blocked: Vec<u8>,
    lost: bool,
    focus: bool,
    focus_down: bool,
}

/// One poll's result.
#[derive(Default, Debug)]
pub struct Frame {
    pub actions: Vec<usize>,
    pub focus: bool,
}

impl Router {
    /// The window lost the focus or our own menu took the keys: everything
    /// let go, and keys still down on return wait for a new press.
    pub fn release(&mut self) {
        self.down.clear();
        self.lost = true;
        self.focus = false;
    }

    pub fn resolve(&mut self, profile: &Profile, ctx: Ctx, held: impl Fn(u8) -> bool) -> Frame {
        let down: Vec<u8> = profile.bound_vks().into_iter().filter(|&vk| held(vk)).collect();
        if std::mem::take(&mut self.lost) {
            self.blocked = down.clone();
        } else if let Some(old) = self.ctx.filter(|&old| old != ctx) {
            for &vk in &self.down {
                // The same action on both sides carries over (walking while
                // a phone comes up); anything else waits for a new press.
                let job = |ctx| profile.owners(ctx, vk).next();
                if job(old) != job(ctx) {
                    self.blocked.push(vk);
                }
            }
        }
        self.ctx = Some(ctx);
        self.blocked.retain(|vk| down.contains(vk));
        let mut actions: Vec<usize> = Vec::new();
        for &vk in &down {
            if !self.blocked.contains(&vk) {
                for i in profile.owners(ctx, vk) {
                    if !actions.contains(&i) {
                        actions.push(i);
                    }
                }
            }
        }
        self.down = down;
        let focus_down = actions.iter().any(|&i| ACTIONS[i].out == Out::Focus);
        if focus_down && !self.focus_down {
            self.focus = !self.focus;
        }
        self.focus_down = focus_down;
        if matches!(ctx, Ctx::Menu | Ctx::Map | Ctx::Photo) {
            self.focus = false;
        }
        Frame { actions, focus: self.focus }
    }
}

/// What the pad composer needs to know about the title now.
#[derive(Clone, Copy, Default)]
pub struct Env {
    /// The game's layout differs from Classic, so line keys press in full.
    pub routed: bool,
    pub jump_bound: bool,
    pub sprint_bound: bool,
    pub crouch_bound: bool,
    pub context_x: bool,
    /// Left click held unarmed: the enter key chokes.
    pub choke: bool,
    pub native_yaw: bool,
}

/// What the title reads natively this poll.
pub const SEND_JUMP: u8 = 1;
pub const SEND_SPRINT: u8 = 2;
pub const SEND_CROUCH: u8 = 4;
pub const SEND_BLOCK: u8 = 8;
pub const SEND_CONFIRM: u8 = 16;

/// The pad and the native sends for a frame. `route` moves Classic buttons to
/// the game's layout; `mouse` is the mouse's right stick.
pub(super) fn compose(
    frame: &Frame, ctx: Ctx, env: Env, route: impl Fn(u32) -> u32, mouse: [f32; 2], mut pad: PadState,
) -> (PadState, u8) {
    let routes_triggers = matches!(ctx, Ctx::Foot | Ctx::Talk | Ctx::Drive | Ctx::Boat);
    let moving = frame.actions.iter().any(|&i| matches!(ACTIONS[i].out, Out::Move(_)));
    let (mut literal, mut act, mut send) = (0u32, 0u32, 0u8);
    let (mut lt, mut rt) = (false, false);
    let mut stick = [0.0f32; 2];
    let mut look: [Option<f32>; 2] = [None; 2];
    for &i in &frame.actions {
        match ACTIONS[i].out {
            Out::Act(b) if env.choke && ACTIONS[i].id == "foot.enter" && b == Y => act |= X,
            Out::Act(b) => act |= b,
            Out::Pad(b) => literal |= b,
            Out::Lt => lt = true,
            Out::Rt => rt = true,
            Out::Move(dir) => match dir {
                Dir::Up => stick[1] += 1.0,
                Dir::Down => stick[1] -= 1.0,
                Dir::Left => stick[0] -= 1.0,
                Dir::Right => stick[0] += 1.0,
            },
            Out::Look(dir) => {
                let (axis, value) = match dir {
                    Dir::Up => (1, 1.0),
                    Dir::Down => (1, -1.0),
                    Dir::Left => (0, -1.0),
                    Dir::Right => (0, 1.0),
                };
                look[axis] = Some(look[axis].unwrap_or(0.0) + value);
            }
            // One owner: natively when the title has the action, else the pad.
            Out::Sprint if moving => {
                if env.sprint_bound { send |= SEND_SPRINT } else { act |= A }
            }
            Out::Jump => {
                if env.jump_bound { send |= SEND_JUMP }
                if env.routed || !env.jump_bound { act |= X }
            }
            Out::Crouch => {
                if env.crouch_bound { send |= SEND_CROUCH }
                if env.routed || !env.crouch_bound { act |= LEFT_STICK }
            }
            // The native slots exist whenever jump's does.
            Out::Block => if env.jump_bound { send |= SEND_BLOCK } else { literal |= A },
            Out::Confirm => if env.jump_bound { send |= SEND_CONFIRM } else { literal |= A },
            Out::Context if !env.context_x => {}
            Out::Sprint | Out::Context | Out::Focus | Out::Own(_) => {}
        }
    }
    if env.native_yaw {
        for &i in &frame.actions {
            if ACTIONS[i].id.starts_with("air.yaw_") {
                if let Out::Pad(b) = ACTIONS[i].out {
                    literal &= !b;
                }
            }
        }
    }
    if routes_triggers {
        act |= if lt { super::LT } else { 0 } | if rt { super::RT } else { 0 };
    }
    let routed = route(act);
    pad.buttons |= literal | (routed & !(super::LT | super::RT));
    if frame.focus {
        pad.buttons |= LEFT_STICK | RIGHT_STICK;
    }
    let trigger = |on: bool| f32::from(u8::from(on));
    let (lt, rt) = if routes_triggers {
        (routed & super::LT != 0, routed & super::RT != 0)
    } else {
        (lt, rt)
    };
    pad.left_trigger = pad.left_trigger.max(trigger(lt));
    pad.right_trigger = pad.right_trigger.max(trigger(rt));
    if stick != [0.0; 2] {
        (pad.left_x, pad.left_y) = super::normalize_unit_circle(stick[0], stick[1]);
    }
    let right = [look[0].unwrap_or(mouse[0]), look[1].unwrap_or(mouse[1])];
    if right != [0.0; 2] {
        (pad.right_x, pad.right_y) = super::normalize_unit_circle(right[0], right[1]);
    }
    (pad, send)
}

// The live profile: its file beside the profile's bindings.ini.

static LIVE: Mutex<Option<Arc<Profile>>> = Mutex::new(None);
/// Bumped by every change, for the prompts.
pub static REVISION: AtomicU64 = AtomicU64::new(1);
/// The context of the last poll, for the hooks on the title's thread.
static CONTEXT: AtomicU8 = AtomicU8::new(Ctx::Foot as u8);
static STARTED_NATIVE: AtomicBool = AtomicBool::new(false);

pub fn note_context(ctx: Ctx) {
    CONTEXT.store(ctx as u8, Ordering::Release);
}

pub fn context() -> Ctx {
    const ALL: [Ctx; 14] = [
        Ctx::Menu, Ctx::Map, Ctx::Photo, Ctx::Phone, Ctx::Wheel, Ctx::Radio, Ctx::Activity,
        Ctx::Talk, Ctx::Foot, Ctx::Drive, Ctx::Boat, Ctx::Passenger, Ctx::Plane, Ctx::Heli,
    ];
    ALL[usize::from(CONTEXT.load(Ordering::Acquire)).min(ALL.len() - 1)]
}

fn path() -> Option<PathBuf> {
    super::bindings_path().map(|p| p.with_file_name("native-controls.ini"))
}

fn allowed() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("OMEGA_NATIVE_KBM").is_ok_and(|v| v.trim() == "0"))
}

/// The saved profile, read once; the editor's changes replace it.
pub fn profile() -> Arc<Profile> {
    let mut live = LIVE.lock().unwrap_or_else(|e| e.into_inner());
    live.get_or_insert_with(|| {
        let text = path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        let profile = Profile::parse(&text);
        STARTED_NATIVE.store(profile.native, Ordering::Release);
        if profile.native && allowed() {
            tracing::info!("mouse and keyboard: native mode (preview)");
        }
        Arc::new(profile)
    })
    .clone()
}

/// The profile when native mode is the one in use.
pub fn active() -> Option<Arc<Profile>> {
    if !allowed() || !super::enabled() {
        return None;
    }
    Some(profile()).filter(|p| p.native)
}

fn store(change: impl FnOnce(&mut Profile), lines: impl FnOnce(&Profile) -> Vec<(String, String)>) -> Result<(), String> {
    let path = path().ok_or("Keyboard and mouse controls are off.")?;
    let mut next = (*profile()).clone();
    change(&mut next);
    let previous = std::fs::read_to_string(&path).ok();
    let mut text = previous.clone().unwrap_or_else(|| {
        "# Native keyboard and mouse (preview). Set from F1; bindings.ini is not touched.\n".to_owned()
    });
    for (name, value) in lines(&next) {
        text = super::upsert_ini_key(&text, &name, &[], &value);
    }
    super::ensure_parent(&path)
        .and_then(|()| crate::settings::save_ini(&path, previous.as_deref(), &text))
        .map_err(|e| format!("Could not save native-controls.ini: {e}"))?;
    *LIVE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(next));
    REVISION.fetch_add(1, Ordering::Release);
    Ok(())
}

fn line(profile: &Profile, i: usize) -> (String, String) {
    let [a, b] = profile.keys[i];
    (ACTIONS[i].id.to_owned(), format!("{}, {}", key_name(a), key_name(b)))
}

pub fn set_mode(native: bool) -> Result<(), String> {
    store(|p| p.native = native, |_| {
        vec![("Mode".to_owned(), if native { "native" } else { "classic" }.to_owned())]
    })?;
    // Classic sends its prompt keys again when the bindings revision moves,
    // so the caps do not go on naming the other mode's keys.
    super::CONFIG_REV.fetch_add(1, std::sync::atomic::Ordering::Release);
    Ok(())
}

pub fn set_key(i: usize, slot: usize, vk: u8) -> Result<(), String> {
    store(|p| p.keys[i][slot.min(1)] = vk, |p| vec![line(p, i)])
}

/// Back to the shipped keys for the given actions.
pub fn reset(which: &[usize]) -> Result<(), String> {
    store(
        |p| which.iter().for_each(|&i| p.keys[i] = ACTIONS[i].keys),
        |p| which.iter().map(|&i| line(p, i)).collect(),
    )
}

/// The pad controls' keys in `ctx`, for the prompts: an `Act` button under
/// its Classic name (the key caps follow the game's layout themselves).
pub fn prompt_keys(profile: &Profile, ctx: Ctx) -> Vec<(larp_core::pad::PadControl, Vec<u8>)> {
    use larp_core::pad::PadControl as C;
    let keys = |wanted: &[Out]| {
        let mut out: Vec<u8> = Vec::new();
        for (i, a) in ACTIONS.iter().enumerate() {
            if a.ctx & bit(ctx) != 0 && wanted.contains(&a.out) {
                out.extend(profile.keys[i].iter().copied().filter(|&vk| vk != 0));
            }
        }
        // A key or a click before the wheel.
        out.sort_by_key(|&vk| matches!(vk, super::WHEEL_UP | super::WHEEL_DOWN));
        out
    };
    let button = |b: u32| keys(&[Out::Act(b), Out::Pad(b)]);
    let with = |mut base: Vec<u8>, extra: &[Out]| {
        base.extend(keys(extra));
        base
    };
    vec![
        (C::Menu, button(PAD_MENU)),
        (C::View, button(VIEW)),
        (C::A, with(button(A), &[Out::Confirm, Out::Sprint])),
        (C::B, with(button(B), &[Out::Crouch])),
        (C::X, with(button(X), &[Out::Jump])),
        (C::Y, button(Y)),
        (C::Up, button(UP)),
        (C::Down, button(DOWN)),
        (C::Left, button(LEFT)),
        (C::Right, button(RIGHT)),
        (C::LeftShoulder, button(LEFT_SHOULDER)),
        (C::RightShoulder, button(RIGHT_SHOULDER)),
        (C::LeftStick, button(LEFT_STICK)),
        (C::RightStick, button(RIGHT_STICK)),
        (C::LeftTrigger, keys(&[Out::Lt])),
        (C::RightTrigger, keys(&[Out::Rt])),
        (C::LeftStickLeft, keys(&[Out::Move(Dir::Left)])),
        (C::LeftStickRight, keys(&[Out::Move(Dir::Right)])),
        (C::LeftStickDown, keys(&[Out::Move(Dir::Down)])),
        (C::LeftStickUp, keys(&[Out::Move(Dir::Up)])),
    ]
}

/// What the on-screen prompts should name in `ctx`: each pad button or trigger
/// with the key that presses it there, first choice first. The flag says the
/// button is named by the Classic layout and moves with the game's layout.
pub fn cap_keys(profile: &Profile, ctx: Ctx) -> Vec<(u32, bool, u8)> {
    let rank = |out: Out| match out {
        Out::Pad(b) => Some((0, b, false)),
        Out::Act(b) => Some((1, b, true)),
        Out::Jump => Some((2, X, true)),
        Out::Confirm => Some((3, A, false)),
        Out::Sprint => Some((4, A, true)),
        Out::Context => Some((5, X, false)),
        Out::Crouch => Some((6, B, true)),
        Out::Lt => Some((7, super::LT, false)),
        Out::Rt => Some((8, super::RT, false)),
        _ => None,
    };
    let mut found: Vec<_> = ACTIONS
        .iter()
        .enumerate()
        .filter(|(i, a)| a.ctx & bit(ctx) != 0 && profile.keys[*i][0] != 0)
        .filter_map(|(i, a)| rank(a.out).map(|(order, b, routed)| (order, b, routed, profile.keys[i][0])))
        .collect();
    found.sort_by_key(|f| f.0);
    found.into_iter().map(|(_, b, routed, vk)| (b, routed, vk)).collect()
}

/// Every key a prompt cap is drawn for in native mode, so a prompt can name
/// whichever key is bound, also after a rebind.
pub const CAP_KEYS: [u8; larp_game::prompts::ROUTE_SLOTS] = [
    M1, M2, M3, M4, 6, SHIFT, CTRL, 0x12, SPACE, ENTER, BACKSPACE, TAB, CAPS, ESC,
    AR_LEFT, AR_UP, AR_RIGHT, AR_DOWN,
    b'A', b'B', b'C', b'D', b'E', b'F', b'G', b'H', b'I', b'J', b'K', b'L', b'M',
    b'N', b'O', b'P', b'Q', b'R', b'S', b'T', b'U', b'V', b'W', b'X', b'Y', b'Z',
    b'1', b'2', b'3', b'4',
];

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(ctx: Ctx, env: Env, keys: &[u8]) -> (PadState, u8) {
        let frame = Router::default().resolve(&Profile::default(), ctx, |vk| keys.contains(&vk));
        compose(&frame, ctx, env, |b| b, [0.0; 2], PadState::default())
    }

    #[test]
    fn each_press_has_one_owner_on_the_pad_or_natively() {
        let bound = Env { jump_bound: true, sprint_bound: true, crouch_bound: true, ..Env::default() };
        let (p, send) = pad(Ctx::Foot, bound, &[SPACE]);
        assert_eq!((p.buttons, send), (0, SEND_JUMP));
        let (p, send) = pad(Ctx::Foot, Env::default(), &[SPACE]);
        assert_eq!((p.buttons, send), (X, 0));
        // Sprint needs movement.
        assert_eq!(pad(Ctx::Foot, bound, &[SHIFT]).1, 0);
        assert_eq!(pad(Ctx::Foot, bound, &[SHIFT, b'W']).1, SEND_SPRINT);
        // Phone: Space acts without the back button.
        assert_eq!(pad(Ctx::Phone, bound, &[SPACE]).0.buttons, X);
        // Fixed wing: Shift and Ctrl are the throttle, W and S pitch.
        let (p, _) = pad(Ctx::Plane, bound, &[SHIFT, b'W']);
        assert_eq!((p.right_trigger, p.left_y, p.buttons), (1.0, 1.0, 0));
        // Land: W and S are the pedals and leave the stick alone.
        let (p, _) = pad(Ctx::Drive, bound, b"W");
        assert_eq!((p.right_trigger, p.left_y), (1.0, 0.0));
        assert_eq!(pad(Ctx::Drive, bound, &[CAPS]).0.buttons, LEFT_STICK | RIGHT_STICK);
        // The grab: F is the choke.
        let choke = Env { choke: true, ..bound };
        assert_eq!(pad(Ctx::Foot, choke, b"F").0.buttons, X);
        assert_eq!(pad(Ctx::Foot, bound, b"F").0.buttons, Y);
    }

    fn run(router: &mut Router, profile: &Profile, ctx: Ctx, keys: &[u8]) -> Vec<&'static str> {
        let frame = router.resolve(profile, ctx, |vk| keys.contains(&vk));
        let mut ids: Vec<_> = frame.actions.iter().map(|&i| ACTIONS[i].id).collect();
        ids.sort_unstable();
        ids
    }

    #[test]
    fn ids_are_unique_and_defaults_do_not_conflict() {
        let p = Profile::default();
        for (i, a) in ACTIONS.iter().enumerate() {
            assert_eq!(find(a.id), Some(i), "{}", a.id);
            assert!(TABS.iter().any(|&(_, mask)| mask & a.ctx != 0), "{}", a.id);
            for vk in p.keys[i] {
                assert_eq!(p.conflict(i, vk).map(|j| ACTIONS[j].id), None, "{} on {}", a.id, key_name(vk));
            }
        }
    }

    #[test]
    fn one_key_one_pad_action_per_context() {
        let p = Profile::default();
        let mut r = Router::default();
        assert_eq!(run(&mut r, &p, Ctx::Foot, b" "), ["foot.jump"]);
        r = Router::default();
        assert_eq!(run(&mut r, &p, Ctx::Drive, b" "), ["drive.handbrake"]);
        r = Router::default();
        assert_eq!(run(&mut r, &p, Ctx::Phone, b" "), ["phone.action"]);
        r = Router::default();
        assert_eq!(run(&mut r, &p, Ctx::Plane, b"G"), ["air.gear"]);
        r = Router::default();
        assert_eq!(run(&mut r, &p, Ctx::Foot, b"G"), ["foot.detonate"]);
        r = Router::default();
        assert_eq!(run(&mut r, &p, Ctx::Foot, &[CTRL]), ["foot.crouch", "foot.dive"]);
    }

    #[test]
    fn every_default_prompt_key_has_a_drawn_cap() {
        let p = Profile::default();
        for ctx in [Ctx::Menu, Ctx::Map, Ctx::Photo, Ctx::Phone, Ctx::Wheel, Ctx::Radio, Ctx::Activity,
            Ctx::Talk, Ctx::Foot, Ctx::Drive, Ctx::Boat, Ctx::Passenger, Ctx::Plane, Ctx::Heli] {
            for (_, _, vk) in cap_keys(&p, ctx) {
                assert!(CAP_KEYS.contains(&vk) || matches!(vk, super::super::WHEEL_UP | super::super::WHEEL_DOWN),
                    "{} in {ctx:?}", key_name(vk));
            }
        }
        // The camera's grid and selfie buttons each name a key of their own.
        let first = |b| cap_keys(&p, Ctx::Foot).into_iter().find(|c| c.0 == b).map(|c| c.2);
        assert_eq!((first(LEFT_STICK), first(RIGHT_STICK)), (Some(b'H'), Some(M3)));
    }

    #[test]
    fn prompt_caps_follow_the_context() {
        let p = Profile::default();
        let first = |ctx, b| cap_keys(&p, ctx).into_iter().find(|c| c.0 == b).map(|c| c.2);
        assert_eq!(first(Ctx::Activity, A), Some(ENTER));
        assert_eq!(first(Ctx::Activity, B), Some(b'R'));
        assert_eq!(first(Ctx::Phone, A), Some(ENTER));
        assert_eq!(first(Ctx::Phone, B), Some(BACKSPACE));
        assert_eq!(first(Ctx::Phone, X), Some(SPACE));
        assert_eq!(first(Ctx::Drive, A), Some(SPACE));
    }

    #[test]
    fn two_keys_of_one_action_press_it_once() {
        let p = Profile::default();
        let mut r = Router::default();
        for _ in 0..2 {
            assert_eq!(run(&mut r, &p, Ctx::Foot, &[CTRL, b'C']), ["foot.crouch", "foot.dive"]);
        }
    }

    #[test]
    fn a_held_key_waits_after_a_context_change_and_after_focus_loss() {
        let p = Profile::default();
        let mut r = Router::default();
        assert_eq!(run(&mut r, &p, Ctx::Foot, b"FW"), ["foot.enter", "move.forward"]);
        // Into the car with both held: neither exits nor throttles.
        assert_eq!(run(&mut r, &p, Ctx::Drive, b"FW"), Vec::<&str>::new());
        assert_eq!(run(&mut r, &p, Ctx::Drive, b"W"), Vec::<&str>::new());
        assert_eq!(run(&mut r, &p, Ctx::Drive, b""), Vec::<&str>::new());
        assert_eq!(run(&mut r, &p, Ctx::Drive, b"W"), ["vehicle.throttle"]);
        // The same action carries over.
        run(&mut r, &p, Ctx::Foot, b"");
        run(&mut r, &p, Ctx::Foot, b"W");
        assert_eq!(run(&mut r, &p, Ctx::Phone, b"W"), ["move.forward"]);
        r.release();
        assert_eq!(run(&mut r, &p, Ctx::Phone, b"W"), Vec::<&str>::new());
        run(&mut r, &p, Ctx::Phone, b"");
        assert_eq!(run(&mut r, &p, Ctx::Phone, b"W"), ["move.forward"]);
    }

    #[test]
    fn focus_toggles_once_per_press_also_driving_and_menus_drop_it() {
        let p = Profile::default();
        let mut r = Router::default();
        let mut step = |ctx, down: bool| r.resolve(&p, ctx, |vk| down && vk == CAPS).focus;
        assert!(step(Ctx::Drive, true));
        assert!(step(Ctx::Drive, true));
        assert!(step(Ctx::Drive, false));
        assert!(!step(Ctx::Drive, true));
        step(Ctx::Drive, false);
        assert!(step(Ctx::Foot, true));
        assert!(!step(Ctx::Menu, false));
    }

    #[test]
    fn the_wheel_and_radio_take_scroll_and_the_saved_file_round_trips() {
        let p = Profile::default();
        let mut r = Router::default();
        assert_eq!(run(&mut r, &p, Ctx::Radio, &[super::super::WHEEL_UP]), ["radio.up"]);
        r = Router::default();
        assert_eq!(run(&mut r, &p, Ctx::Radio, &[super::super::WHEEL_DOWN]), ["radio.down"]);

        let text = "Mode = native\nfoot.jump = Mouse4, none\nfoot.sprint = wrongkey\nnot.an.action = A\n";
        let saved = Profile::parse(text);
        assert!(saved.native);
        assert_eq!(saved.keys[find("foot.jump").unwrap()], [M4, 0]);
        assert_eq!(saved.keys[find("foot.sprint").unwrap()], [SHIFT, 0]);
        assert_eq!(saved.conflict(find("foot.jump").unwrap(), M4).map(|j| ACTIONS[j].id), Some("foot.prev_weapon"));
        assert!(!Profile::parse("").native);
        for i in 0..ACTIONS.len() {
            let (id, value) = line(&p, i);
            assert_eq!(Profile::parse(&format!("{id} = {value}")).keys[i], p.keys[i], "{id} = {value}");
        }
    }

    #[test]
    fn prompts_name_the_current_key() {
        let mut p = Profile::default();
        let find_keys = |p: &Profile, ctx, c| {
            prompt_keys(p, ctx).into_iter().find(|(k, _)| *k == c).map(|(_, v)| v).unwrap()
        };
        use larp_core::pad::PadControl as C;
        assert_eq!(find_keys(&p, Ctx::Foot, C::Y), [b'F']);
        p.keys[find("foot.enter").unwrap()] = [b'U', 0];
        assert_eq!(find_keys(&p, Ctx::Foot, C::Y), [b'U']);
        assert_eq!(find_keys(&p, Ctx::Drive, C::A), [SPACE]);
    }
}
