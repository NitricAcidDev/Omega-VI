//! Omega's skyline and tiles from the original start screen. Drawn only
//! when the view changes, then copied using the native runner's overlay.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::{Duration, Instant};

use super::Picture;
use super::start_art::{Image, rasterize};
use std::sync::{Arc, OnceLock};

type Prompts = fn(Device, bool) -> Option<Vec<larp_formats::gfx::Layer>>;
static PROMPTS: OnceLock<Prompts> = OnceLock::new();
type GlyphCache = Vec<(Device, bool, u32, Arc<Image>)>;
static GLYPHS: Mutex<GlyphCache> = Mutex::new(Vec::new());

pub fn native_prompts(get: Prompts) {
    let _ = PROMPTS.set(get);
}

fn native_button(device: Device, choose: bool, size: u32) -> Option<Arc<Image>> {
    let mut cache = GLYPHS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, _, _, picture)) = cache.iter().find(|(d, c, s, _)| (*d, *c, *s) == (device, choose, size)) {
        return Some(picture.clone());
    }
    let image = Arc::new(rasterize(&PROMPTS.get()?(device, choose)?, size)?);
    cache.retain(|(d, c, _, _)| (*d, *c) != (device, choose));
    cache.push((device, choose, size, image.clone()));
    Some(image)
}

pub(super) fn refresh_native_prompts(view: View) -> bool {
    // The title can load the icon movie after the first frame of the menu.
    static RETRY: Mutex<Option<Instant>> = Mutex::new(None);
    static READY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
    let bit = 1 << view.device as u8;
    if READY.load(Ordering::Relaxed) & bit != 0 { return false; }
    let mut retry = RETRY.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    if retry.is_some_and(|last| now.duration_since(last) < Duration::from_secs(1)) { return false; }
    *retry = Some(now);
    let ready = PROMPTS.get().is_some_and(|get| get(view.device, true).is_some() && get(view.device, false).is_some());
    if ready { READY.fetch_or(bit, Ordering::Relaxed); }
    ready
}
use super::start_font::{Canvas, Face, Rgb, mix, theme};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tile {
    // `Continue` is the big home tile, now SINGLE PLAYER: it keeps Continue's pictures and
    // opens the Single Player page with Story and Sandbox.
    Continue, GitHub, Fluxer, Multiplayer, RevivedMp, SixM, ViMp, KeroseneMp, Settings,
    Sandbox, CoOp, Back, LobbyCode, HostLobby, JoinLobby, Story, SoloSandbox,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Page { Home, Kerosene, Lobby, Single }

const KEROSENE_TILES: [Tile; 3] = [Tile::Sandbox, Tile::CoOp, Tile::Back];
const SINGLE_TILES: [Tile; 3] = [Tile::Story, Tile::SoloSandbox, Tile::Back];
const LOBBY_TILES: [Tile; 4] = [Tile::LobbyCode, Tile::HostLobby, Tile::JoinLobby, Tile::Back];
const CODE_LENGTH: usize = 6;
const LOBBY_CHARACTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

#[derive(Clone, Copy, PartialEq, Eq)]
struct LobbyCode {
    bytes: [u8; CODE_LENGTH],
    cursor: usize,
    sandbox: bool,
}

impl Default for LobbyCode {
    fn default() -> Self { Self { bytes: [b' '; CODE_LENGTH], cursor: 0, sandbox: false } }
}

impl LobbyCode {
    fn ready(self) -> bool { self.bytes.iter().all(u8::is_ascii_alphanumeric) }

    fn insert(&mut self, byte: u8) {
        if let Some(slot) = self.bytes.get_mut(self.cursor) {
            *slot = byte;
            self.cursor += 1;
        }
    }

    fn erase(&mut self) {
        if self.bytes.get(self.cursor).is_none_or(|&byte| byte == b' ') {
            self.cursor = self.cursor.saturating_sub(1);
        }
        self.bytes[self.cursor] = b' ';
    }

    fn cycle(&mut self, forward: bool) {
        self.cursor = self.cursor.min(CODE_LENGTH - 1);
        let next = LOBBY_CHARACTERS.iter().position(|&b| b == self.bytes[self.cursor])
            .map_or(0, |idx| (idx + if forward { 1 } else { LOBBY_CHARACTERS.len() - 1 }) % LOBBY_CHARACTERS.len());
        self.bytes[self.cursor] = LOBBY_CHARACTERS[next];
    }
}

fn clipboard_code() -> Option<[u8; CODE_LENGTH]> {
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    // CF_UNICODETEXT. Read only after an explicit paste in the lobby code field.
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 { return None; }
        let handle = GetClipboardData(13);
        let result = if handle.is_null() {
            None
        } else {
            let data = GlobalLock(handle).cast::<u16>();
            if data.is_null() {
                None
            } else {
                let units = std::slice::from_raw_parts(data, (GlobalSize(handle) / 2).min(64));
                let result = units.iter().position(|&unit| unit == 0)
                    .and_then(|end| String::from_utf16(&units[..end]).ok())
                    .and_then(|text| {
                        let code: [u8; CODE_LENGTH] = text.trim().as_bytes().try_into().ok()?;
                        code.iter().all(u8::is_ascii_alphanumeric).then(|| code.map(|b| b.to_ascii_uppercase()))
                    });
                GlobalUnlock(handle);
                result
            }
        };
        CloseClipboard();
        result
    }
}

#[derive(Clone, Copy)]
struct KeroseneModes {
    sandbox: bool,
    co_op: bool,
}

fn kerosene_modes() -> KeroseneModes {
    static MODES: OnceLock<KeroseneModes> = OnceLock::new();
    *MODES.get_or_init(|| KeroseneModes {
        sandbox: std::env::var_os("OMEGA_SANDBOX_AVAILABLE").is_some_and(|v| v == "1"),
        co_op: std::env::var_os("OMEGA_PREVIEW_KEROSENE_MP").is_some_and(|v| v == "1"),
    })
}

impl Tile {
    fn selectable(self) -> bool {
        match self {
            Tile::Multiplayer => false,
            Tile::RevivedMp => revived_mp() == Revived::Ready,
            Tile::SixM => six_m_tile() == Some("1"),
            Tile::Sandbox => kerosene_modes().sandbox,
            Tile::CoOp => kerosene_modes().co_op,
            Tile::SoloSandbox => single_mode() == Single::Sandbox || solo_sandbox_ready(),
            _ => true,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Revived { Ready, Off, Missing }

/// ReVIvedMP as the launcher reports it in `OMEGA_REVIVED_MP`: `1` installed and switched on,
/// `off` installed but switched off, anything else not installed. Choosing the tile when it is
/// ready closes the game and the launcher opens ReVIvedMP's Host or Join.
fn revived_mp() -> Revived {
    static STATE: OnceLock<Revived> = OnceLock::new();
    *STATE.get_or_init(|| match std::env::var("OMEGA_REVIVED_MP").as_deref() {
        Ok("1") => Revived::Ready,
        Ok("off") => Revived::Off,
        _ => Revived::Missing,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Single { Story, Sandbox }

/// The single-player mode this run plays, as the launcher reports it in `OMEGA_SINGLE_MODE`:
/// `sandbox` plays the Sandbox saves, anything else the story saves.
fn single_mode() -> Single {
    static MODE: OnceLock<Single> = OnceLock::new();
    *MODE.get_or_init(|| match std::env::var("OMEGA_SINGLE_MODE").as_deref() {
        Ok("sandbox") => Single::Sandbox,
        _ => Single::Story,
    })
}

/// The launcher found the Sandbox saves or the chapter one save that starts them
/// (`OMEGA_SOLO_SANDBOX=1`).
fn solo_sandbox_ready() -> bool {
    static READY: OnceLock<bool> = OnceLock::new();
    *READY.get_or_init(|| std::env::var_os("OMEGA_SOLO_SANDBOX").is_some_and(|v| v == "1"))
}

/// The Single Player tile for `mode`.
fn single_tile(mode: Single) -> Tile {
    match mode { Single::Story => Tile::Story, Single::Sandbox => Tile::SoloSandbox }
}

/// The home tiles' white marks (play, two people, wrench). `OMEGA_START_ICONS=0` draws the
/// earlier sun and skyline in their place.
fn start_icons() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("OMEGA_START_ICONS").is_none_or(|v| v != "0"))
}

fn six_m_tile() -> Option<&'static str> {
    static SIX_M: OnceLock<Option<String>> = OnceLock::new();
    SIX_M.get_or_init(|| std::env::var("OMEGA_SIX_M_TILE").ok()).as_deref()
}

fn tiles_for(vi: bool, kerosene: bool, six_m: bool) -> Vec<Tile> {
    // ReVIvedMP always has its tile (it says how to get it when it is not ready), so the
    // "no multiplayer mods" tile is gone.
    let mut tiles = vec![Tile::Continue, Tile::GitHub, Tile::Fluxer];
    if six_m { tiles.push(Tile::SixM); }
    if vi { tiles.push(Tile::ViMp); }
    if kerosene { tiles.push(Tile::KeroseneMp); }
    tiles.push(Tile::RevivedMp);
    tiles.push(Tile::Settings);
    tiles
}

fn tiles(page: Page) -> &'static [Tile] {
    match page {
        Page::Kerosene => return &KEROSENE_TILES,
        Page::Lobby => return &LOBBY_TILES,
        Page::Single => return &SINGLE_TILES,
        Page::Home => {}
    }
    static TILES: OnceLock<Vec<Tile>> = OnceLock::new();
    TILES.get_or_init(|| {
        let modes = kerosene_modes();
        tiles_for(
            std::env::var_os("OMEGA_PREVIEW_VI_MP").is_some_and(|v| v == "1" || v == "active"),
            modes.sandbox || modes.co_op,
            six_m_tile() == Some("1"),
        )
    })
}

#[test]
fn multiplayer_tiles_follow_installed_mods() {
    assert!(tiles_for(false, false, false)[3..] == [Tile::RevivedMp, Tile::Settings]);
    assert!(tiles_for(true, false, false)[3..] == [Tile::ViMp, Tile::RevivedMp, Tile::Settings]);
    assert!(tiles_for(false, true, false)[3..] == [Tile::KeroseneMp, Tile::RevivedMp, Tile::Settings]);
    assert!(tiles_for(true, true, false)[3..] == [Tile::ViMp, Tile::KeroseneMp, Tile::RevivedMp, Tile::Settings]);
    assert!(tiles_for(true, false, true)[3..] == [Tile::SixM, Tile::ViMp, Tile::RevivedMp, Tile::Settings]);
    assert!(tiles(Page::Kerosene) == [Tile::Sandbox, Tile::CoOp, Tile::Back]);
    assert!(tiles(Page::Lobby) == [Tile::LobbyCode, Tile::HostLobby, Tile::JoinLobby, Tile::Back]);
    assert!(tiles(Page::Single) == [Tile::Story, Tile::SoloSandbox, Tile::Back]);
    assert!(tiles_for(false, false, false)[0] == Tile::Continue);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Device { Keys, Xbox, PlayStation }

pub const UP: u8 = 1;
pub const DOWN: u8 = 2;
pub const LEFT: u8 = 4;
pub const RIGHT: u8 = 8;
pub const CHOOSE: u8 = 16;
pub const BACK: u8 = 32;
pub const TAB: u8 = 64;

pub enum Action { None, Settings, GitHub, Fluxer, ViMpBrowser, RevivedMp, SixM, SwitchSingle { sandbox: bool }, HostLobby { sandbox: bool }, JoinLobby { sandbox: bool, code: [u8; CODE_LENGTH] }, Quit }

struct Input {
    selected: usize,
    held: u8,
    quit_until: Option<Instant>,
    device: Device,
    kerosene_parent: Option<usize>,
    single_parent: Option<usize>,
    lobby: Option<LobbyCode>,
    lobby_keys: u64,
}

impl Input {
    fn page(&self) -> Page {
        if self.lobby.is_some() { Page::Lobby }
        else if self.kerosene_parent.is_some() { Page::Kerosene }
        else if self.single_parent.is_some() { Page::Single }
        else { Page::Home }
    }
}

static OPEN: AtomicBool = AtomicBool::new(false);
static INPUT: Mutex<Input> = Mutex::new(Input {
    selected: 0, held: 0, quit_until: None, device: Device::Keys, kerosene_parent: None,
    single_parent: None, lobby: None, lobby_keys: 0,
});

#[derive(Default)]
struct Pointer {
    tiles: Vec<Rect>,
    down: Option<usize>,
    hover: Option<usize>,
    click: Option<usize>,
}

impl Pointer {
    fn update(&mut self, x: f32, y: f32, button: Option<bool>) {
        let tile = self.tiles.iter().position(|&(l, t, r, b)| x >= l && x < r && y >= t && y < b);
        self.hover = tile;
        match button {
            Some(true) => self.down = tile,
            Some(false) if self.down.take() == tile => self.click = tile,
            _ => {}
        }
    }
}

// Window messages queue an action. Only the game's input poll executes it.
static POINTER: std::sync::LazyLock<Mutex<Pointer>> = std::sync::LazyLock::new(Default::default);
static SUSPENDED: AtomicBool = AtomicBool::new(false);

pub fn suspend_pointer(suspended: bool) {
    if SUSPENDED.swap(suspended, Ordering::Relaxed) != suspended {
        cancel_pointer();
    }
}

pub fn cancel_pointer() {
    let mut p = POINTER.lock().unwrap_or_else(|e| e.into_inner());
    p.down = None;
    p.click = None;
    p.hover = None;
}

pub fn pointer(x: f32, y: f32, button: Option<bool>) -> bool {
    if SUSPENDED.load(Ordering::Relaxed) {
        return false;
    }
    let mut p = POINTER.lock().unwrap_or_else(|e| e.into_inner());
    p.update(x, y, button);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sun_and_glow_leave_every_water_pixel_untouched() {
        let mut canvas = Canvas::new(64, 48).unwrap();
        let shore = 31;
        let water = shore as usize * 64 * 4;
        canvas.fill_rect(0, shore, 64, 48, (34, 25, 47));
        let before = canvas.pixels().to_vec();
        sun_disc(&mut canvas, 32.0, shore, 28.0, 0.1, false);
        sun_disc(&mut canvas, 32.0, shore, 18.0, 1.0, true);
        assert_ne!(canvas.pixels()[..water], before[..water]);
        assert_eq!(canvas.pixels()[water..], before[water..]);
    }

    #[test]
    fn continue_carousel_holds_crossfades_and_wraps() {
        let slide = |ms| Slide::at(Duration::from_millis(ms), 2);
        assert!(slide(0) == slide(5999));
        assert_eq!(slide(0).fade, 0);
        assert_eq!(slide(0).next, Some(1));
        assert_eq!(slide(6017).fade, 4);
        assert_eq!(slide(6500).fade, FADE_STEPS / 2);
        assert_eq!(slide(7000).index, 1);
        assert!(slide(14000) == slide(0));
        assert!(Slide::at(Duration::from_secs(7), 1) == Slide::default());
    }

    #[test]
    fn cover_interpolates_between_source_pixels() {
        let image = Photo { width: 2, height: 1, stride: 8, bytes: vec![0, 0, 0, 240, 120, 60, 0, 0] };
        let covered = image.cover((0.0, 0.0, 4.0, 2.0), 0..4, 0..2);
        assert_eq!(covered.pixel(0, 0), [0.0, 0.0, 0.0]);
        assert_eq!(covered.pixel(1, 1), [60.0, 30.0, 15.0]);
        assert_eq!(covered.pixel(2, 0), [180.0, 90.0, 45.0]);
        assert_eq!(covered.pixel(3, 1), [240.0, 120.0, 60.0]);
    }

    #[test]
    fn community_links_and_multiplayer_tiles_share_rows() {
        for kinds in [tiles_for(false, false, false), tiles_for(true, true, false)] {
            let layout = layout((1920, 1080), &kinds);
            assert_eq!(layout.tiles.len(), kinds.len());
            assert_eq!(layout.tiles[1].1, layout.tiles[2].1);
            assert!(layout.tiles[1].2 < layout.tiles[2].0);
            if kinds.contains(&Tile::KeroseneMp) {
                assert_eq!(layout.tiles[3].1, layout.tiles[4].1);
                assert!(layout.tiles[3].2 < layout.tiles[4].0);
            }
        }
    }

    #[test]
    fn home_tiles_never_overlap_with_optional_multiplayer_modes() {
        for mask in 0..8 {
            let kinds = tiles_for(mask & 1 != 0, mask & 2 != 0, mask & 4 != 0);
            let layout = layout((1920, 1080), &kinds);
            assert_eq!(layout.tiles.len(), kinds.len());
            assert!(kinds.contains(&Tile::RevivedMp));
            for (i, &(left, top, right, bottom)) in layout.tiles.iter().enumerate() {
                assert!(left < right && top < bottom && bottom <= 862.0 + f32::EPSILON * 1024.0);
                for &(l, t, r, b) in &layout.tiles[..i] {
                    assert!(right <= l || r <= left || bottom <= t || b <= top);
                }
            }
        }
    }

    #[test]
    fn pointer_requires_press_and_release_in_same_tile() {
        let mut p = Pointer { tiles: vec![(0.1, 0.2, 0.4, 0.6), (0.5, 0.2, 0.9, 0.6)], ..Default::default() };
        p.update(0.3, 0.4, Some(true));
        p.update(0.5, 0.4, Some(false));
        assert_eq!(p.click, None);
        p.update(0.4, 0.4, None);
        assert_eq!(p.hover, None);
        p.update(0.8, 0.4, Some(true));
        p.update(0.7, 0.4, Some(false));
        p.update(0.2, 0.3, None);
        assert_eq!(p.click, Some(1));
        assert_eq!(p.hover, Some(0));
    }
}

pub fn arm() {
    if std::env::var_os("OMEGA_START_MENU").is_none_or(|value| value != "0") {
        if std::env::var_os("OMEGA_KEROSENE_OPEN_LOBBY").is_some_and(|v| v == "1")
            && kerosene_modes().co_op
            && let Some(index) = tiles(Page::Home).iter().position(|tile| *tile == Tile::KeroseneMp) {
            let mut input = INPUT.lock().unwrap_or_else(|e| e.into_inner());
            input.selected = index;
            enter_kerosene(&mut input);
            enter_lobby(&mut input, false);
        }
        OPEN.store(true, Ordering::Release);
    }
}

pub fn showing() -> bool {
    OPEN.load(Ordering::Acquire)
}

fn enter_kerosene(input: &mut Input) {
    input.kerosene_parent = Some(input.selected);
    input.selected = KEROSENE_TILES.iter().position(|tile| tile.selectable()).unwrap_or(2);
    *POINTER.lock().unwrap_or_else(|e| e.into_inner()) = Pointer::default();
}

fn leave_kerosene(input: &mut Input) {
    if let Some(parent) = input.kerosene_parent.take() {
        input.selected = parent;
        *POINTER.lock().unwrap_or_else(|e| e.into_inner()) = Pointer::default();
    }
}

fn enter_single(input: &mut Input) {
    input.single_parent = Some(input.selected);
    // The mode this run plays is picked first, so Choose twice still continues the game.
    input.selected = SINGLE_TILES.iter().position(|&tile| tile == single_tile(single_mode())).unwrap_or(0);
    *POINTER.lock().unwrap_or_else(|e| e.into_inner()) = Pointer::default();
}

fn enter_lobby(input: &mut Input, sandbox: bool) {
    input.lobby = Some(LobbyCode { sandbox, ..LobbyCode::default() });
    input.lobby_keys = 0;
    input.selected = 0;
    *POINTER.lock().unwrap_or_else(|e| e.into_inner()) = Pointer::default();
}

fn back(input: &mut Input) {
    if let Some(lobby) = input.lobby.take() {
        let mode = if lobby.sandbox { Tile::Sandbox } else { Tile::CoOp };
        input.selected = KEROSENE_TILES.iter().position(|&tile| tile == mode).unwrap();
        *POINTER.lock().unwrap_or_else(|e| e.into_inner()) = Pointer::default();
    } else if let Some(parent) = input.single_parent.take() {
        input.selected = parent;
        *POINTER.lock().unwrap_or_else(|e| e.into_inner()) = Pointer::default();
    } else {
        leave_kerosene(input);
    }
}

fn lobby_keys(input: &mut Input, keys: &[u8]) {
    let Some(code) = input.lobby.as_mut() else { return; };
    let control = keys.iter().any(|&key| matches!(key, 0x11 | 0xA2 | 0xA3));
    let key_bit = |key: u8| match key {
        b'A'..=b'Z' if !control => Some(key - b'A'),
        b'0'..=b'9' if !control => Some(26 + key - b'0'),
        0x60..=0x69 if !control => Some(26 + key - 0x60),
        0x08 if !control => Some(36),
        0x2E if !control => Some(37),
        b'V' if control => Some(38),
        _ => None,
    };
    let now = keys.iter().filter_map(|&key| key_bit(key)).fold(0u64, |mask, bit| mask | (1 << bit));
    let fresh = now & !input.lobby_keys;
    input.lobby_keys = now;
    for key in keys.iter().copied() {
        let Some(bit) = key_bit(key) else { continue; };
        if fresh & (1 << bit) == 0 { continue; }
        match bit {
            0..=35 => code.insert(LOBBY_CHARACTERS[usize::from(bit)]),
            36 => code.erase(),
            37 => {
                if let Some(slot) = code.bytes.get_mut(code.cursor) { *slot = b' '; }
            }
            38 => {
                if let Some(paste) = clipboard_code() {
                    code.bytes = paste;
                    code.cursor = CODE_LENGTH;
                }
            }
            _ => unreachable!(),
        }
        input.selected = 0;
        input.device = Device::Keys;
    }
}

/// A sound the menu asks for. The number is the place of its name in `menu-sounds.txt`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Sound { Move = 1, Select, Back }

/// The sound waiting for [`take_sound`], or zero.
static SOUND: AtomicU8 = AtomicU8::new(0);

pub fn take_sound() -> Option<Sound> {
    match SOUND.swap(0, Ordering::Relaxed) {
        1 => Some(Sound::Move),
        2 => Some(Sound::Select),
        3 => Some(Sound::Back),
        _ => None,
    }
}

/// What a sound can follow: where the menu is and what it asks for.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Place {
    page: Page,
    selected: usize,
    lobby: Option<LobbyCode>,
    quit_until: Option<Instant>,
}

fn place() -> Place {
    let input = INPUT.lock().unwrap_or_else(|e| e.into_inner());
    Place { page: input.page(), selected: input.selected, lobby: input.lobby, quit_until: input.quit_until }
}

/// The sound for one input poll. `chose`: it asked for something outside the menu or closed
/// it. A deeper page sounds as a choice, the way home as going back.
fn cue(before: Place, after: Place, chose: bool) -> Option<Sound> {
    let home = |page| matches!(page, Page::Home);
    if chose {
        Some(Sound::Select)
    } else if before.page != after.page {
        let deeper = home(before.page) || matches!(after.page, Page::Lobby);
        Some(if deeper { Sound::Select } else { Sound::Back })
    } else if before.selected != after.selected || before.lobby != after.lobby {
        Some(Sound::Move)
    } else if after.quit_until.is_some() && before.quit_until != after.quit_until {
        Some(Sound::Back)
    } else {
        None
    }
}

#[test]
fn menu_sounds_follow_what_changed() {
    let at = |page, selected| Place { page, selected, lobby: None, quit_until: None };
    let home = at(Page::Home, 0);
    assert!(cue(home, home, false).is_none());
    assert!(cue(home, at(Page::Home, 1), false) == Some(Sound::Move));
    assert!(cue(home, at(Page::Single, 0), false) == Some(Sound::Select));
    assert!(cue(at(Page::Single, 0), home, false) == Some(Sound::Back));
    assert!(cue(at(Page::Kerosene, 0), at(Page::Lobby, 0), false) == Some(Sound::Select));
    assert!(cue(at(Page::Lobby, 0), at(Page::Kerosene, 0), false) == Some(Sound::Back));
    assert!(cue(home, home, true) == Some(Sound::Select));
    let quitting = Place { quit_until: Some(Instant::now()), ..home };
    assert!(cue(home, quitting, false) == Some(Sound::Back));
    assert!(cue(quitting, home, false).is_none());
}

pub fn input(held: u8, device: Device, keys: &[u8]) -> Action {
    let (before, was_open) = (place(), showing());
    let action = act(held, device, keys);
    let chose = !matches!(action, Action::None) || (was_open && !showing());
    if let Some(sound) = cue(before, place(), chose) {
        SOUND.store(sound as u8, Ordering::Relaxed);
    }
    action
}

fn act(held: u8, device: Device, keys: &[u8]) -> Action {
    let mut input = INPUT.lock().unwrap_or_else(|e| e.into_inner());
    if single_direct() && !super::super::pipeline::start_menu_held() {
        OPEN.store(false, Ordering::Release);
        super::release_start();
        return Action::None;
    }
    let page = input.page();
    let tiles = tiles(page);
    lobby_keys(&mut input, keys);
    let mut pressed = held & !input.held;
    input.held = held;
    let (click, hover) = {
        let mut p = POINTER.lock().unwrap_or_else(|e| e.into_inner());
        (p.click.take(), p.hover.take())
    };
    let mut device = device;
    if pressed == 0 && let Some(tile) = click.or(hover)
        && tiles.get(tile).is_some_and(|tile| tile.selectable()) {
        input.selected = tile;
        input.device = Device::Keys;
        if click.is_some() {
            pressed = CHOOSE;
            device = Device::Keys;
        }
    }
    if pressed == 0 {
        return Action::None;
    }
    input.device = device;
    let now = Instant::now();
    if pressed & BACK != 0 {
        if page != Page::Home {
            back(&mut input);
            return Action::None;
        }
        if input.quit_until.is_some_and(|until| until > now) {
            return Action::Quit;
        }
        input.quit_until = Some(now + Duration::from_secs(3));
        return Action::None;
    }
    input.quit_until = None;
    if pressed & CHOOSE != 0 {
        let tile = tiles[input.selected];
        let warming = super::super::pipeline::start_menu_held();
        // Story or Sandbox continue this run when it already plays that mode; that waits for
        // the shaders like Continue did. The other one restarts the game in its mode.
        let continues = matches!(tile, Tile::Story | Tile::SoloSandbox) && tile == single_tile(single_mode());
        if !tile.selectable() || (matches!(tile, Tile::HostLobby | Tile::JoinLobby) && warming) || (continues && warming)
            || (tile == Tile::JoinLobby && !input.lobby.is_some_and(LobbyCode::ready)) {
            return Action::None;
        }
        return match tile {
            Tile::Continue => {
                enter_single(&mut input);
                Action::None
            }
            Tile::Story | Tile::SoloSandbox if continues => {
                OPEN.store(false, Ordering::Release);
                super::release_start();
                Action::None
            }
            Tile::Story | Tile::SoloSandbox => Action::SwitchSingle { sandbox: tile == Tile::SoloSandbox },
            Tile::Settings => Action::Settings,
            Tile::GitHub => Action::GitHub,
            Tile::Multiplayer => Action::None,
            Tile::RevivedMp => Action::RevivedMp,
            Tile::SixM => Action::SixM,
            Tile::Fluxer => Action::Fluxer,
            Tile::ViMp => Action::ViMpBrowser,
            Tile::KeroseneMp => {
                enter_kerosene(&mut input);
                Action::None
            }
            Tile::CoOp | Tile::Sandbox => {
                enter_lobby(&mut input, tile == Tile::Sandbox);
                Action::None
            }
            Tile::HostLobby => Action::HostLobby { sandbox: input.lobby.unwrap().sandbox },
            Tile::JoinLobby => {
                let lobby = input.lobby.unwrap();
                Action::JoinLobby { sandbox: lobby.sandbox, code: lobby.bytes }
            }
            Tile::LobbyCode => {
                let code = input.lobby.as_mut().unwrap();
                if device != Device::Keys {
                    code.cursor = code.cursor.min(CODE_LENGTH - 1);
                    if code.bytes[code.cursor] == b' ' { code.cycle(true); }
                    if code.cursor < CODE_LENGTH - 1 { code.cursor += 1; }
                    else if code.ready() { input.selected = 2; }
                } else if click.is_none() && code.ready() && !warming {
                    return Action::JoinLobby { sandbox: code.sandbox, code: code.bytes };
                }
                Action::None
            }
            Tile::Back => {
                back(&mut input);
                Action::None
            }
        };
    }
    let previous = input.selected;
    if tiles[previous] == Tile::LobbyCode && pressed & (LEFT | RIGHT) != 0 {
        let code = input.lobby.as_mut().unwrap();
        let forward = pressed & RIGHT != 0;
        if device == Device::Keys {
            code.cursor = if forward { (code.cursor + 1).min(CODE_LENGTH) } else { code.cursor.saturating_sub(1) };
        } else {
            code.cycle(forward);
        }
    } else if page != Page::Home {
        let step = if pressed & (LEFT | UP) != 0 { tiles.len() - 1 } else { 1 };
        input.selected = (1..tiles.len()).map(|offset| (previous + step * offset) % tiles.len())
            .find(|&index| tiles[index].selectable()).unwrap_or(previous);
    } else if pressed & LEFT != 0 {
        input.selected = if input.selected > 0
            && paired(&tiles[input.selected - 1..=input.selected]) {
            input.selected - 1
        } else { 0 };
    } else if pressed & RIGHT != 0 {
        if input.selected == 0 { input.selected = 1; }
        else if tiles.get(input.selected..input.selected + 2).is_some_and(paired) {
            input.selected += 1;
        }
    } else if pressed & DOWN != 0 {
        input.selected = (1..tiles.len()).map(|n| (input.selected + n) % tiles.len()).find(|&i| tiles[i].selectable()).unwrap_or(input.selected);
    } else if pressed & UP != 0 {
        input.selected = (1..tiles.len()).map(|n| (input.selected + tiles.len() - n) % tiles.len()).find(|&i| tiles[i].selectable()).unwrap_or(input.selected);
    }
    Action::None
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct View {
    pub(super) selected: Option<usize>,
    pub(super) page: Page,
    lobby: Option<LobbyCode>,
    quit: bool,
    device: Device,
    warming: bool,
    slide: Slide,
}

pub(super) fn view() -> View {
    let input = INPUT.lock().unwrap_or_else(|e| e.into_inner());
    let page = input.page();
    let hover = POINTER.lock().unwrap_or_else(|e| e.into_inner()).hover
        .filter(|&index| tiles(page).get(index).is_some_and(|tile| tile.selectable()));
    View {
        selected: hover.or(Some(input.selected)),
        page,
        lobby: input.lobby,
        quit: input.quit_until.is_some_and(|until| until > Instant::now()),
        device: hover.map_or(input.device, |_| Device::Keys),
        warming: super::super::pipeline::start_menu_held(),
        slide: if page == Page::Home { artwork().as_ref().map_or(Slide::default(), Artwork::slide) } else { Slide::default() },
    }
}

static BACKGROUND: Mutex<Option<((u32, u32), Vec<u8>)>> = Mutex::new(None);

pub(super) fn release_background() {
    *BACKGROUND.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *artwork() = None;
}

impl View {
    pub(super) fn without_focus(mut self) -> Self {
        self.selected = None;
        self
    }

    pub(super) fn fade(self) -> f32 {
        f32::from(self.slide.fade) / f32::from(FADE_STEPS)
    }

    pub(super) fn without_fade(mut self) -> Self {
        self.slide.fade = 0;
        self
    }

    pub(super) fn next_slide(mut self) -> Option<Self> {
        self.slide.index = self.slide.next.take()?;
        self.slide.fade = 0;
        Some(self)
    }
}

pub(super) fn continue_bounds(size: (u32, u32)) -> (u32, u32, u32, u32) {
    let (left, top, right, bottom) = layout(size, tiles(Page::Home)).tiles[0];
    (left.ceil() as u32, top.ceil() as u32, right.floor() as u32, bottom.floor() as u32)
}

pub(super) struct FocusMask {
    pub at: (u32, u32),
    pub size: (u32, u32),
    pub coverage: Vec<u8>,
}

pub(super) fn focus_mask(size: (u32, u32), page: Page, index: usize) -> Option<FocusMask> {
    let layout = layout(size, tiles(page));
    let &(l, t, r, b) = layout.tiles.get(index)?;
    let margin = 5.0 * layout.k;
    let left = (l - margin).floor().max(0.0) as u32;
    let top = (t - margin).floor().max(0.0) as u32;
    let right = ((r + margin).ceil() as u32).min(size.0);
    let bottom = ((b + margin).ceil() as u32).min(size.1);
    if left >= right || top >= bottom { return None; }
    let radius = (19.0 * layout.k)
        .min((r - l) / 2.0 + margin).min((b - t) / 2.0 + margin);
    let cx = (l + r) * 0.5;
    let cy = (t + b) * 0.5;
    let hx = (r - l) * 0.5 + margin - radius;
    let hy = (b - t) * 0.5 + margin - radius;
    let thickness = (4.0 * layout.k).max(1.0);
    let mut coverage = Vec::with_capacity(((right - left) * (bottom - top)) as usize);
    for y in top..bottom {
        let dy = (y as f32 + 0.5 - cy).abs() - hy;
        for x in left..right {
            let dx = (x as f32 + 0.5 - cx).abs() - hx;
            let distance = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius;
            let opacity = (0.5 - distance).clamp(0.0, 1.0)
                * (0.5 + distance + thickness).clamp(0.0, 1.0);
            coverage.push((opacity * 255.0).round() as u8);
        }
    }
    Some(FocusMask { at: (left, top), size: (right - left, bottom - top), coverage })
}

#[test]
fn start_focus_mask_leaves_the_artwork_visible() {
    let mask = focus_mask((960, 540), Page::Home, 0).unwrap();
    let (width, height) = mask.size;
    assert_eq!(mask.coverage[((height / 2) * width + width / 2) as usize], 0);
    assert!(mask.coverage.contains(&255));
}

pub(super) fn paint(size: (u32, u32), shown: View) -> Option<Picture> {
    let tiles = tiles(shown.page);
    let layout = layout(size, tiles);
    let pixels = {
        let mut cached = BACKGROUND.lock().unwrap_or_else(|e| e.into_inner());
        if cached.as_ref().is_none_or(|(at, _)| *at != size) {
            *cached = Some((size, scene(&layout)?.pixels().to_vec()));
        }
        let (_, background) = cached.as_ref()?;
        let gate = shown.warming.then_some("Preparing shaders");
        let mut art = artwork();
        let art = art.get_or_insert_with(Artwork::load);
        render(background, &layout, tiles, shown, gate, art)?
    };
    let (w, h) = (size.0.max(1) as f32, size.1.max(1) as f32);
    let input = INPUT.lock().unwrap_or_else(|e| e.into_inner());
    if input.page() == shown.page {
        POINTER.lock().unwrap_or_else(|e| e.into_inner()).tiles = layout.tiles.iter()
            .map(|&(l, t, r, b)| (l / w, t / h, r / w, b / h)).collect();
    }
    Some(Picture {
        width: size.0,
        height: size.1,
        pixels: pixels.pixels().chunks_exact(4).map(|pixel| [pixel[2], pixel[1], pixel[0]]).collect(),
    })
}

/// A rectangle on the screen, in pixels: left, top, right, bottom.
type Rect = (f32, f32, f32, f32);

/// Where the parts lie on a screen of `size` with `count` tiles. Laid out on a 1920 x 1080
/// plan, scaled by the height, the plan's width kept within a 16:9 middle of a wider screen.
struct Layout {
    size: (u32, u32),
    tiles: Vec<Rect>,
    /// The logo's upper left corner.
    logo: (f32, f32),
    /// The row of the hints: its left, top, right, bottom.
    hints: Rect,
    /// Pixels per unit of the plan, up and down.
    k: f32,
}

impl Layout {
    /// A text of `base` pixels on the plan, in pixels here.
    fn px(&self, base: f32) -> u32 {
        (base * self.k).round().max(8.0) as u32
    }
}

fn paired(kinds: &[Tile]) -> bool {
    matches!(kinds, [Tile::GitHub, Tile::Fluxer] | [Tile::SixM, Tile::ViMp | Tile::KeroseneMp] | [Tile::ViMp, Tile::KeroseneMp])
}

fn layout((width, height): (u32, u32), kinds: &[Tile]) -> Layout {
    let k = height as f32 / 1080.0;
    let plan_w = (width as f32).min(height as f32 * 16.0 / 9.0);
    let ox = (width as f32 - plan_w) / 2.0;
    let x = |v: f32| ox + v * plan_w / 1920.0;
    let y = |v: f32| v * k;
    if kinds == LOBBY_TILES {
        return Layout {
            size: (width, height),
            tiles: vec![(x(615.0), y(410.0), x(1305.0), y(525.0)),
                (x(615.0), y(561.0), x(825.0), y(635.0)),
                (x(855.0), y(561.0), x(1065.0), y(635.0)),
                (x(1095.0), y(561.0), x(1305.0), y(635.0))],
            logo: (x(615.0), y(238.0)),
            hints: (x(120.0), y(930.0), x(1800.0), y(990.0)),
            k,
        };
    }
    if kinds == KEROSENE_TILES || kinds == SINGLE_TILES {
        return Layout {
            size: (width, height),
            tiles: vec![(x(320.0), y(328.0), x(948.0), y(688.0)),
                (x(972.0), y(328.0), x(1600.0), y(688.0)),
                (x(320.0), y(742.0), x(510.0), y(808.0))],
            logo: (x(320.0), y(122.0)),
            hints: (x(120.0), y(930.0), x(1800.0), y(990.0)),
            k,
        };
    }
    let (top, bottom) = (262.0, 862.0);
    let mut tiles = vec![(x(120.0), y(top), x(1040.0), y(bottom))];
    let mut remaining = &kinds[1..];
    let mut groups = Vec::new();
    while !remaining.is_empty() {
        let count = if remaining.get(..2).is_some_and(paired) { 2 } else { 1 };
        let (group, rest) = remaining.split_at(count);
        groups.push(group);
        remaining = rest;
    }

    let rows = groups.len();
    let gap = 20.0;
    let each = (bottom - top - gap * (rows - 1) as f32) / rows as f32;
    for (row, group) in groups.into_iter().enumerate() {
        let y0 = top + row as f32 * (each + gap);
        if group.len() == 2 {
            tiles.push((x(1080.0), y(y0), x(1430.0), y(y0 + each)));
            tiles.push((x(1450.0), y(y0), x(1800.0), y(y0 + each)));
        } else {
            tiles.push((x(1080.0), y(y0), x(1800.0), y(y0 + each)));
        }
    }
    Layout { size: (width, height), tiles, logo: (x(120.0), y(86.0)), hints: (x(120.0), y(930.0), x(1800.0), y(990.0)), k }
}

/// A tile's colours: across its background, and its sun.
fn colours(tile: Tile) -> (Rgb, Rgb, Rgb) {
    match tile {
        Tile::Continue => ((54, 20, 96), (150, 64, 222), (226, 190, 255)),
        Tile::GitHub => ((28, 30, 48), (74, 82, 118), (160, 170, 210)),
        Tile::Multiplayer | Tile::ViMp | Tile::KeroseneMp => ((104, 36, 16), (238, 124, 48), (255, 206, 150)),
        Tile::SixM => ((12, 48, 62), (30, 147, 173), (166, 249, 255)),
        Tile::RevivedMp => ((10, 62, 38), (40, 168, 88), (176, 255, 204)),
        Tile::Sandbox => ((62, 28, 35), (143, 70, 49), (255, 184, 119)),
        Tile::CoOp => ((48, 25, 75), (135, 67, 132), (255, 172, 222)),
        Tile::Story => ((54, 20, 96), (150, 64, 222), (226, 190, 255)),
        Tile::SoloSandbox => ((8, 52, 62), (24, 150, 160), (170, 248, 240)),
        Tile::Back | Tile::LobbyCode | Tile::HostLobby | Tile::JoinLobby => ((30, 24, 48), (44, 35, 65), theme::TEXT),
        Tile::Settings => ((14, 34, 86), (44, 116, 214), (170, 214, 255)),
        Tile::Fluxer => ((31, 24, 75), (84, 66, 169), (186, 168, 255)),
    }
}

/// A tile's name and the line under it.
fn words(tile: Tile, gate: Option<&str>) -> (String, String) {
    match tile {
        Tile::Continue => ("SINGLE PLAYER".to_owned(), gate.map_or_else(|| "Story and Sandbox".to_owned(), capitalised)),
        Tile::Story => ("STORY".to_owned(), single_line(Single::Story, "Your story saves", gate)),
        Tile::SoloSandbox => ("SANDBOX".to_owned(), if tile.selectable() {
            single_line(Single::Sandbox, "Chapter 1 Sandbox", gate)
        } else {
            "Needs the Building a Life save".to_owned()
        }),
        Tile::GitHub => ("GITHUB".to_owned(), "Code and updates".to_owned()),
        Tile::Multiplayer => ("MULTIPLAYER".to_owned(), "No multiplayer mods installed".to_owned()),
        Tile::RevivedMp => ("REVIVED".to_owned(), match revived_mp() {
            Revived::Ready => "Multiplayer: host or join",
            Revived::Off => "Switched off in the launcher's Mods",
            Revived::Missing => "Install it in the launcher's Mods",
        }.to_owned()),
        Tile::SixM => ("SIXM".to_owned(), match six_m_tile() {
            Some("1") => "Multiplayer and servers",
            Some("off") => "Switched off in Settings",
            _ => "Install it in the launcher's Mods",
        }.to_owned()),
        Tile::ViMp => ("VI-MP".to_owned(), "Multiplayer and servers".to_owned()),
        Tile::KeroseneMp => ("KEROSENE MP".to_owned(), "Sandbox MP and Co-op MP".to_owned()),
        Tile::Fluxer => ("FLUXER".to_owned(), "Community chat".to_owned()),
        Tile::Sandbox => ("Sandbox MP".to_owned(), mode_label(tile, "Host or join from the fixed checkpoint", "Checkpoint required", None)),
        Tile::CoOp => ("Co-op MP".to_owned(), mode_label(tile, "Host or join a story lobby", "Co-op unavailable", None)),
        Tile::Back => ("Back".to_owned(), String::new()),
        Tile::LobbyCode => ("Lobby code".to_owned(), String::new()),
        Tile::HostLobby => ("Host lobby".to_owned(), String::new()),
        Tile::JoinLobby => ("Join lobby".to_owned(), String::new()),
        Tile::Settings => ("SETTINGS".to_owned(), "Picture, controls and more".to_owned()),
    }
}

/// The line under Story or Sandbox: what it plays, or the shader progress on the mode this
/// run plays while it gets ready.
fn single_line(mode: Single, about: &str, gate: Option<&str>) -> String {
    match gate {
        Some(gate) if single_mode() == mode => capitalised(gate),
        _ => about.to_owned(),
    }
}

/// The launcher restarted the game in the mode picked on the Single Player page
/// (`OMEGA_SINGLE_DIRECT=1`): go straight into the game once it is ready, with no second pick.
fn single_direct() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("OMEGA_SINGLE_DIRECT").is_some_and(|v| v == "1"))
}

/// "GETTING THE GAME READY  45%" as "Getting the game ready  45%".
fn mode_label(tile: Tile, ready: &str, unavailable: &str, gate: Option<&str>) -> String {
    if !tile.selectable() { return unavailable.to_owned(); }
    gate.map_or_else(|| ready.to_owned(), capitalised)
}

fn capitalised(line: &str) -> String {
    let lower = line.to_lowercase();
    let mut c = lower.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// The next number of a small xorshift, for the scene's stars and blocks.
fn next(n: &mut u32) -> u32 {
    *n ^= *n << 13;
    *n ^= *n >> 17;
    *n ^= *n << 5;
    *n
}

/// A skyline of blocks along the bottom of `r`, in `colour` over what is there by `alpha`; the
/// same for the same `seed`. `lit`: some windows lit.
fn skyline(c: &mut Canvas, r: Rect, seed: u32, colour: Rgb, alpha: f32, lit: Option<Rgb>) {
    let (x0, _, x1, y1) = r;
    let (w, h) = (x1 - x0, r.3 - r.1);
    let mut x = x0;
    let mut n = seed.wrapping_mul(2_654_435_761).max(1);
    while x < x1 {
        next(&mut n);
        let bw = (w * (0.02 + (n % 7) as f32 * 0.006)).max(3.0);
        let bh = h * (0.15 + ((n >> 8) % 17) as f32 * 0.05);
        c.shade((x, y1 - bh, (x + bw).min(x1), y1), colour, colour, alpha, alpha);
        if let Some(light) = lit {
            let cell = (bw / 4.0).max(2.0);
            let mut wy = y1 - bh + cell;
            while wy < y1 - cell {
                let mut wx = x + cell * 0.6;
                while wx < x + bw - cell {
                    if next(&mut n).is_multiple_of(9) {
                        c.shade((wx, wy, wx + cell * 0.5, wy + cell * 0.6), light, light, 0.7, 0.7);
                    }
                    wx += cell;
                }
                wy += cell * 1.4;
            }
        }
        x += bw + w * 0.002;
    }
}

/// Paint a disc only on rows above the shoreline.
fn sun_disc(c: &mut Canvas, x: f32, shore: u32, radius: f32, alpha: f32, bands: bool) {
    for row in ((shore as f32 - radius).floor().max(0.0) as u32)..shore {
        let height = shore as f32 - (row as f32 + 0.5);
        let half = (radius * radius - height * height).max(0.0).sqrt();
        if half == 0.0 { continue; }
        let left = x - half;
        let right = x + half;
        let y = row as f32;
        let (warm, pink) = if bands {
            let depth = height / radius;
            let stripe = (depth * 11.0).fract();
            let strength = if depth < 0.58 && stripe < 0.30 * (1.0 - depth) { 0.48 } else { 0.0 };
            (mix((255, 214, 135), (226, 86, 110), strength),
             mix((255, 149, 141), (237, 81, 129), strength))
        } else {
            ((255, 120, 120), (255, 150, 110))
        };
        c.shade((left, y, right, y + 1.0), warm, pink, alpha, alpha);
    }
}

/// A palm with a curved trunk and feathered fronds, positioned on the shore.
fn palm(c: &mut Canvas, x: f32, shore: f32, height: f32, lean: f32) {
    let ink = (21, 10, 32);
    let trunk = |t: f32| (x + lean * t * t, shore - t * height);
    for step in 0..20 {
        let t = step as f32 / 20.0;
        line(c, trunk(t), trunk(t + 0.05), (height * (0.067 - 0.037 * t)).max(0.7), ink);
    }
    let crown = trunk(1.0);
    for (mut dx, up, arc) in [
        (-0.63, 0.09, 0.30), (-0.48, 0.29, 0.16), (-0.20, 0.47, 0.11),
        (0.17, 0.41, 0.20), (0.48, 0.25, 0.25), (0.68, 0.02, 0.33),
        (0.41, -0.18, 0.26), (-0.39, -0.16, 0.24),
    ] {
        dx *= lean.signum();
        let frond = |t: f32| (crown.0 + height * dx * t,
            crown.1 - height * (up * t + arc * 4.0 * t * (1.0 - t)));
        for step in 0..12 {
            let t = step as f32 / 12.0;
            let p = frond(t);
            line(c, p, frond(t + 1.0 / 12.0), (height * (0.023 - 0.017 * t)).max(0.55), ink);
            if step >= 2 {
                let tip = (p.0 + height * dx * 0.10, p.1 + height * 0.15 * (1.0 - t).sqrt());
                line(c, p, tip, (height * (0.016 - 0.011 * t)).max(0.5), ink);
            }
        }
    }
}

/// Broken highlights widen and disperse toward the foreground, leaving
/// the water's cool base visible between the reflection bands.
fn water_reflection(c: &mut Canvas, (w, h): (u32, u32), shore: u32, center: f32, radius: f32, scale: f32) {
    let height = h.saturating_sub(shore).max(1) as f32;
    let unit = |n: &mut u32| (next(n) & 1023) as f32 / 1023.0;
    let mut seed = 0x2545_F491;
    let mut y = shore as f32 + scale * 2.0;
    while y < h as f32 {
        let depth = (y - shore as f32) / height;
        let opacity = (1.0 - depth).powf(1.15);
        let band = radius * (0.25 + 0.46 * depth);
        let drift = (depth * 25.0).sin() * band * 0.14;
        let delta = (unit(&mut seed) - 0.5) * band * 0.75;
        let x = center + drift + delta;
        let half = band * (0.10 + 0.50 * unit(&mut seed));
        let thickness = scale * (0.65 + depth * 2.1);
        let shine = opacity * (0.22 + 0.33 * unit(&mut seed));
        let warm = (255, 193, 142);
        let pink = (242, 113, 159);
        c.shade((x - half, y, x, y + thickness), pink, warm, 0.0, shine);
        c.shade((x, y, x + half, y + thickness), warm, pink, shine, 0.0);
        for i in 0..5 {
            let x = w as f32 * (i as f32 + unit(&mut seed)) / 5.0;
            let length = scale * (18.0 + 100.0 * depth) * (0.3 + unit(&mut seed));
            let ripple = if i % 2 == 0 { (120, 94, 175) } else { (86, 126, 159) };
            c.shade((x, y, x + length, y + thickness * 0.65),
                ripple, ripple, 0.19 * opacity, 0.0);
        }
        y += (1.7 + 4.4 * depth) * scale.max(0.4);
    }
}

/// A dusk sky and waterfront, drawn once and cached behind the tiles.
fn scene(l: &Layout) -> Option<Canvas> {
    let (w, h) = l.size;
    let (wf, hf) = (w as f32, h as f32);
    let mut c = Canvas::new(w, h)?;
    let shore = (hf * 0.7).floor().max(1.0) as u32;
    let horizon = shore as f32;
    // The sky, a row at a time: night at the top, through violet and pink, to orange low down.
    let stops: [(f32, Rgb); 5] = [(0.0, (10, 6, 26)), (0.3, (38, 14, 66)), (0.55, (110, 30, 100)), (0.85, (236, 88, 110)), (1.0, (255, 160, 96))];
    for y in 0..h {
        let t = (y as f32 / horizon).min(1.0);
        let i = stops.iter().rposition(|&(at, _)| at <= t).unwrap_or(0).min(stops.len() - 2);
        let (a, ca) = stops[i];
        let (b, cb) = stops[i + 1];
        let colour = mix(ca, cb, ((t - a) / (b - a)).clamp(0.0, 1.0));
        let colour = if (y as f32) < horizon {
            colour
        } else {
            // The water: the sky's low colours, darker with the depth.
            let d = ((y as f32 - horizon) / (hf - horizon)).clamp(0.0, 1.0);
            mix((100, 41, 83), (12, 13, 33), d.powf(0.65))
        };
        c.fill_rect(0, y, w, y + 1, colour);
    }
    // Stars in the upper sky.
    let mut n = 0x9E37_79B9u32;
    for _ in 0..(w / 8) {
        let x = (next(&mut n) % w) as f32;
        let y = (next(&mut n) % (h * 2 / 5).max(1)) as f32;
        let r = l.k * (0.8 + (next(&mut n) % 10) as f32 * 0.12);
        let a = 0.25 + (next(&mut n) % 60) as f32 / 100.0;
        c.round_rect((x - r, y - r, x + r, y + r), r, (255, 240, 255), (255, 240, 255), a * (1.0 - y / (hf * 0.4)), None);
    }
    let (sun_x, radius) = (wf * 0.5, hf * 0.32);
    for i in (1..=6).rev() {
        sun_disc(&mut c, sun_x, shore, radius * (1.0 + 0.16 * i as f32), 0.04, false);
    }
    sun_disc(&mut c, sun_x, shore, radius, 1.0, true);
    skyline(&mut c, (0.0, horizon - hf * 0.18, wf, horizon), 3, (70, 22, 80), 0.75, None);
    skyline(&mut c, (0.0, horizon - hf * 0.13, wf, horizon), 11, (24, 8, 38), 0.95, Some((255, 200, 120)));
    water_reflection(&mut c, (w, h), shore, sun_x, radius, l.k);
    let ground = land(&mut c, wf, horizon, hf, l.k);
    palm(&mut c, wf * 0.025, ground, hf * 0.205, 39.0 * l.k);
    palm(&mut c, wf * 0.978, ground, hf * 0.25, -41.0 * l.k);
    palm(&mut c, wf * 0.996, ground, hf * 0.15, -21.0 * l.k);
    // Darker towards the edges, for the tiles to stand out.
    let steps = 24;
    for i in 0..steps {
        let t = i as f32 / steps as f32;
        let a = 0.55 * (1.0 - t).powi(2);
        let (ex, ey) = (wf * 0.18 * t, hf * 0.18 * t);
        let (sx1, sy1) = (wf * 0.18 / steps as f32, hf * 0.18 / steps as f32);
        c.shade((ex, 0.0, ex + sx1, hf), (0, 0, 0), (0, 0, 0), a, a);
        c.shade((wf - ex - sx1, 0.0, wf - ex, hf), (0, 0, 0), (0, 0, 0), a, a);
        c.shade((0.0, ey, wf, ey + sy1), (0, 0, 0), (0, 0, 0), a, a);
        c.shade((0.0, hf - ey - sy1, wf, hf - ey), (0, 0, 0), (0, 0, 0), a, a);
    }
    // The theme's bar along the very top.
    c.top_gradient_bar(w, (3.0 * l.k).max(2.0) as u32, theme::PINK, theme::CYAN);
    Some(c)
}

/// The ground the city stands on, so the buildings do not float on the water: a dark quay
/// along the horizon with a warm lit edge, a few harbour lamps and a pale line where it meets
/// the water. `OMEGA_START_GROUND=0` leaves it out. Where the palms stand.
fn land(c: &mut Canvas, wf: f32, horizon: f32, hf: f32, k: f32) -> f32 {
    if std::env::var_os("OMEGA_START_GROUND").is_some_and(|v| v == "0") { return horizon; }
    let depth = hf * 0.03;
    let (top, bottom) = (horizon - 1.0, horizon + depth);
    // The quay's face, a little lighter low down where the water lights it.
    let rows = (bottom - top).ceil().max(1.0) as u32;
    for row in 0..rows {
        let y = top + row as f32;
        let colour = mix((18, 7, 30), (40, 16, 52), row as f32 / rows as f32);
        c.shade((0.0, y, wf, (y + 1.0).min(bottom)), colour, colour, 1.0, 1.0);
    }
    // Its top edge in the sunset's light, strongest under the sun.
    let edge = (1.5 * k).max(1.0);
    let steps = 64;
    for i in 0..steps {
        let (x0, x1) = (wf * i as f32 / steps as f32, wf * (i + 1) as f32 / steps as f32);
        let from_sun = ((x0 + x1) / 2.0 / wf - 0.5).abs() * 2.0;
        let a = 0.85 - 0.55 * from_sun;
        c.shade((x0, top, x1, top + edge), (255, 150, 110), (255, 150, 110), a, a);
    }
    // Harbour lamps along the quay, the same every time.
    let mut n = 0x5EED_1A2Du32;
    let lamp = (1.6 * k).max(1.0);
    let mut x = wf * 0.04;
    while x < wf * 0.96 {
        let y = top + depth * 0.38;
        c.round_rect((x - lamp, y - lamp, x + lamp, y + lamp), lamp, (255, 200, 120), (255, 200, 120), 0.8, None);
        x += wf * (0.035 + (next(&mut n) % 5) as f32 * 0.01);
    }
    // Where it meets the water.
    c.shade((0.0, bottom - edge, wf, bottom), (150, 70, 120), (150, 70, 120), 0.45, 0.45);
    top + depth * 0.5
}

/// A button the hints show.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Button {
    Choose,
    Back,
}

/// A thick line from `a` to `b`, `width` across, in `colour`, as a row of discs.
fn line(c: &mut Canvas, a: (f32, f32), b: (f32, f32), width: f32, colour: Rgb) {
    let len = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
    let steps = (len / (width * 0.25)).ceil().max(1.0) as u32;
    let r = width / 2.0;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        c.round_rect((x - r, y - r, x + r, y + r), r, colour, colour, 1.0, None);
    }
}

/// Draws `button` as the game's prompts draw it on `device`, `size` high, its left edge at `x`
/// and its middle at `mid`. How wide it is.
fn glyph(c: &mut Canvas, device: Device, button: Button, x: f32, mid: f32, size: f32) -> f32 {
    let (y0, y1) = (mid - size / 2.0, mid + size / 2.0);
    match device {
        Device::Keys => {
            // As the game's key caps: a white cap, the key's name in black.
            let label = match button {
                Button::Choose => "Enter",
                Button::Back => "Esc",
            };
            let face = Face::ui((size * 0.5).round() as u32, true);
            let (tw, _) = c.text_size(label, face);
            let w = (tw as f32 + size * 0.7).max(size);
            c.round_rect((x, y0, x + w, y1), size * 0.2, (250, 250, 252), (232, 232, 238), 1.0, None);
            c.text_mid((x + (w - tw as f32) / 2.0) as i32, mid as i32, label, face, (10, 10, 12), false);
            w
        }
        Device::Xbox => {
            // As the game's pad prompts: a dark disc, the button's letter in its colour.
            let (letter, colour) = match button {
                Button::Choose => ("A", (110, 200, 70)),
                Button::Back => ("B", (238, 64, 64)),
            };
            c.round_rect((x, y0, x + size, y1), size / 2.0, (24, 24, 28), (24, 24, 28), 0.95, None);
            c.round_rect((x, y0, x + size, y1), size / 2.0, (200, 200, 210), (200, 200, 210), 0.6, Some(size * 0.05));
            let face = Face::ui((size * 0.6).round() as u32, true);
            let (lw, _) = c.text_size(letter, face);
            c.text_mid((x + (size - lw as f32) / 2.0) as i32, mid as i32, letter, face, colour, false);
            size
        }
        Device::PlayStation => {
            // As the game's PlayStation prompts: the disc, with a cross or a circle about two
            // thirds of it across.
            c.round_rect((x, y0, x + size, y1), size / 2.0, (24, 24, 28), (24, 24, 28), 0.95, None);
            c.round_rect((x, y0, x + size, y1), size / 2.0, (200, 200, 210), (200, 200, 210), 0.6, Some(size * 0.05));
            let (cx, stroke) = (x + size / 2.0, size * 0.11);
            match button {
                Button::Choose => {
                    let r = size * 0.63 / 2.0 * std::f32::consts::FRAC_1_SQRT_2;
                    let colour = (124, 178, 232);
                    line(c, (cx - r, mid - r), (cx + r, mid + r), stroke, colour);
                    line(c, (cx - r, mid + r), (cx + r, mid - r), stroke, colour);
                }
                Button::Back => {
                    let r = size * 0.715 / 2.0 - stroke / 2.0;
                    c.round_rect((cx - r - stroke / 2.0, mid - r - stroke / 2.0, cx + r + stroke / 2.0, mid + r + stroke / 2.0), r + stroke / 2.0, (232, 104, 112), (232, 104, 112), 1.0, Some(stroke));
                }
            }
            size
        }
    }
}

/// How high a button is drawn, as a share of the hints' row.
const BUTTON_IN_ROW: f32 = 0.78;

/// Paints the menu over `background` (the [`scene`]): `at` the tile picked, `quit` a second
/// back quits, `gate` the start gate's line, `device` whose buttons are drawn.
#[allow(clippy::too_many_arguments, reason = "the parts of one picture")]

// Link mark from primer/octicons (MIT, Copyright (c) 2026 GitHub Inc.).
fn github_mark(c: &mut Canvas, x: f32, y: f32, edge: u32) {
    const OUTLINE: &[[f64; 2]] = &[
[6.77, 11.33],
[6.02, 11.18],
[5.35, 10.92],
[4.75, 10.57],
[4.23, 10.13],
[3.82, 9.61],
[3.51, 9.02],
[3.32, 8.37],
[3.25, 7.67],
[3.30, 7.08],
[3.45, 6.50],
[3.68, 5.95],
[4.00, 5.48],
[3.93, 5.27],
[3.89, 5.01],
[3.87, 4.43],
[3.93, 3.86],
[3.98, 3.62],
[4.06, 3.42],
[4.56, 3.44],
[5.09, 3.57],
[5.60, 3.81],
[6.03, 4.13],
[6.96, 3.91],
[7.47, 3.86],
[8.02, 3.84],
[8.56, 3.86],
[9.07, 3.91],
[9.97, 4.11],
[10.39, 3.81],
[10.90, 3.57],
[11.43, 3.43],
[11.94, 3.42],
[12.01, 3.61],
[12.07, 3.85],
[12.12, 4.40],
[12.09, 4.98],
[12.05, 5.25],
[11.98, 5.47],
[12.31, 5.95],
[12.55, 6.49],
[12.70, 7.07],
[12.75, 7.67],
[12.68, 8.37],
[12.49, 9.01],
[12.18, 9.60],
[11.76, 10.11],
[11.25, 10.55],
[10.64, 10.90],
[9.96, 11.16],
[9.20, 11.31],
[9.57, 11.64],
[9.85, 12.10],
[10.03, 12.65],
[10.09, 13.27],
[10.09, 14.89],
[10.16, 15.20],
[10.35, 15.41],
[10.62, 15.50],
[10.95, 15.44],
[11.98, 14.95],
[12.93, 14.32],
[13.79, 13.54],
[14.54, 12.64],
[15.15, 11.63],
[15.61, 10.51],
[15.90, 9.31],
[16.00, 8.03],
[15.96, 7.21],
[15.84, 6.42],
[15.64, 5.65],
[15.37, 4.91],
[15.03, 4.21],
[14.63, 3.55],
[14.17, 2.93],
[13.65, 2.36],
[13.08, 1.84],
[12.46, 1.38],
[11.80, 0.97],
[11.10, 0.63],
[10.37, 0.36],
[9.60, 0.16],
[8.80, 0.04],
[7.98, 0.00],
[7.17, 0.04],
[6.37, 0.16],
[5.61, 0.36],
[4.87, 0.63],
[4.17, 0.97],
[3.51, 1.38],
[2.90, 1.84],
[2.33, 2.36],
[1.82, 2.93],
[1.36, 3.55],
[0.96, 4.21],
[0.63, 4.91],
[0.36, 5.65],
[0.16, 6.42],
[0.04, 7.21],
[0.00, 8.03],
[0.09, 9.26],
[0.37, 10.43],
[0.81, 11.54],
[1.41, 12.56],
[2.16, 13.48],
[3.05, 14.28],
[4.06, 14.94],
[5.17, 15.45],
[5.48, 15.49],
[5.74, 15.40],
[5.93, 15.19],
[6.00, 14.91],
[6.00, 13.66],
[5.64, 13.77],
[5.25, 13.81],
[4.88, 13.79],
[4.55, 13.71],
[3.99, 13.40],
[3.54, 12.90],
[3.17, 12.20],
[3.04, 11.92],
[2.88, 11.70],
[2.69, 11.56],
[2.45, 11.48],
[2.26, 11.42],
[2.20, 11.30],
[2.26, 11.17],
[2.40, 11.06],
[2.60, 10.99],
[2.83, 10.97],
[3.16, 11.02],
[3.47, 11.18],
[3.78, 11.45],
[4.08, 11.83],
[4.32, 12.12],
[4.56, 12.33],
[4.83, 12.45],
[5.11, 12.48],
[5.38, 12.46],
[5.62, 12.37],
[5.86, 12.21],
[6.11, 11.98],
[6.47, 11.62],
[6.77, 11.33],
[6.77, 11.33],
    ];
    let layer = larp_formats::gfx::Layer {
        paint: larp_formats::gfx::Paint::Solid([255, 255, 255, 255]),
        stroke: None,
        segments: OUTLINE.windows(2).map(|pair| [pair[0], pair[1]]).collect(),
    };
    if let Some(icon) = rasterize(&[layer], edge) {
        c.blend((x - icon.width as f32 / 2.0) as i32, (y - icon.height as f32 / 2.0) as i32, icon.width, &icon.bgra);
    }
}

struct Photo {
    width: usize,
    height: usize,
    stride: usize,
    bytes: Vec<u8>,
}

impl Photo {
    fn read(path: &std::path::Path) -> Option<Self> {
        let mut file = std::fs::File::open(path).ok()?;
        if file.metadata().ok()?.len() > 12 * 1024 * 1024 { return None; }
        use std::io::Read;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).ok()?;
        let dword = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        if bytes.len() < 54 || &bytes[..2] != b"BM" || dword(14) < 40
            || bytes[26..30] != [1, 0, 24, 0] || dword(30) != 0
        { return None; }
        let width = dword(18) as usize;
        let height = dword(22) as usize;
        if !(1..=2048).contains(&width) || !(1..=2048).contains(&height) { return None; }
        let stride = (width * 3 + 3) & !3;
        let offset = dword(10) as usize;
        let pixels = bytes.get(offset..offset.checked_add(stride * height)?)?.to_vec();
        Some(Self { width, height, stride, bytes: pixels })
    }
}

impl Photo {
    fn pixel(&self, x: usize, y: usize) -> &[u8] {
        let at = (self.height - 1 - y) * self.stride + x * 3;
        &self.bytes[at..at + 3]
    }

    fn cover(&self, (l, t, r, b): Rect, xs: std::ops::Range<usize>, ys: std::ops::Range<usize>) -> CoveredPhoto<'_> {
        let zoom = ((r - l) / self.width as f32).max((b - t) / self.height as f32);
        let sample = |output: usize, middle: f32, extent: usize| {
            let source = ((output as f32 + 0.5 - middle) / zoom + extent as f32 / 2.0 - 0.5)
                .clamp(0.0, (extent - 1) as f32);
            let lo = source.floor() as usize;
            (lo, (lo + 1).min(extent - 1), source - lo as f32)
        };
        CoveredPhoto {
            bytes: &self.bytes,
            columns: xs.map(|x| {
                let (a, b, weight) = sample(x, (l + r) / 2.0, self.width);
                (a * 3, b * 3, weight)
            }).collect(),
            rows: ys.map(|y| {
                let (a, b, weight) = sample(y, (t + b) / 2.0, self.height);
                ((self.height - 1 - a) * self.stride, (self.height - 1 - b) * self.stride, weight)
            }).collect(),
        }
    }
}

struct CoveredPhoto<'a> {
    bytes: &'a [u8],
    columns: Vec<(usize, usize, f32)>,
    rows: Vec<(usize, usize, f32)>,
}

impl CoveredPhoto<'_> {
    fn pixel(&self, x: usize, y: usize) -> [f32; 3] {
        let (left, right, horizontal) = self.columns[x];
        let (top, bottom, vertical) = self.rows[y];
        let interpolate = |a: f32, b: f32, weight: f32| a + (b - a) * weight;
        std::array::from_fn(|channel| {
            let sample = |offset| f32::from(self.bytes[offset + channel]);
            let a = interpolate(sample(top + left), sample(top + right), horizontal);
            let b = interpolate(sample(bottom + left), sample(bottom + right), horizontal);
            interpolate(a, b, vertical)
        })
    }
}

const SLIDE_HOLD_MS: u128 = 6000;
const FADE_MS: u128 = 1000;
const FADE_STEPS: u8 = 240;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Slide {
    index: usize,
    next: Option<usize>,
    fade: u8,
}

impl Slide {
    fn at(elapsed: Duration, count: usize) -> Self {
        if count < 2 { return Self::default(); }
        let slot = SLIDE_HOLD_MS + FADE_MS;
        let elapsed = elapsed.as_millis();
        let index = (elapsed / slot % count as u128) as usize;
        let faded = (elapsed % slot).saturating_sub(SLIDE_HOLD_MS);
        let fade = (faded * u128::from(FADE_STEPS) / FADE_MS) as u8;
        Self { index, next: Some((index + 1) % count), fade }
    }
}

struct Artwork {
    slides: Vec<Photo>,
    tiles: [Option<Photo>; 3],
    fluxer: Option<Photo>,
    kerosene_modes: [Option<Photo>; 2],
    since: Instant,
}

impl Artwork {
    fn load() -> Self {
        let root = std::env::var_os("OMEGA_MENU_ART_DIR").map(std::path::PathBuf::from);
        let read = |name: &str| root.as_ref().and_then(|root| Photo::read(&root.join(name)));
        let mut slides = (1..=9).filter_map(|n| read(&format!("continue-{n:02}.bmp"))).collect::<Vec<_>>();
        if slides.is_empty() {
            slides.extend(read("continue.bmp"));
        }
        Self {
            slides,
            tiles: ["vi-mp.bmp", "kerosene.bmp", "settings.bmp"].map(read),
            fluxer: read("fluxer.bmp"),
            kerosene_modes: ["sandbox.bmp", "co-op.bmp"].map(read),
            since: Instant::now(),
        }
    }

    fn slide(&self) -> Slide {
        Slide::at(self.since.elapsed(), self.slides.len())
    }

    fn photo(&self, tile: Tile, slide: Slide) -> Option<&Photo> {
        match tile {
            Tile::Continue => self.slides.get(slide.index),
            Tile::ViMp => self.tiles[0].as_ref(),
            Tile::KeroseneMp => self.tiles[1].as_ref(),
            Tile::Sandbox => self.kerosene_modes[0].as_ref(),
            Tile::CoOp => self.kerosene_modes[1].as_ref().or(self.tiles[1].as_ref()),
            Tile::Settings => self.tiles[2].as_ref(),
            _ => None,
        }
    }
}

fn artwork() -> std::sync::MutexGuard<'static, Option<Artwork>> {
    static ART: Mutex<Option<Artwork>> = Mutex::new(None);
    ART.lock().unwrap_or_else(|error| error.into_inner())
}

// Symbol from fluxerapp/fluxer, fluxer_static/marketing/branding/symbol-white.svg (AGPL-3.0).
const FLUXER_SYMBOL: &str = "M256 0C397.385 0 512 114.615 512 256C512 397.385 397.385 512 256 512C114.615 512 0 397.385 0 256C0 114.615 114.615 0 256 0ZM187.53 266.057C171.987 266.057 157.206 269.562 143.187 276.571C129.321 283.581 118.044 294.781 109.359 310.171C103.743 320.3 100.041 332.574 98.2529 346.993C96.5986 360.334 107.829 371.2 121.271 371.2C135.049 371.2 145.336 359.626 148.673 346.259C150.564 338.68 153.612 332.67 157.815 328.229C165.891 319.695 176.101 315.429 188.444 315.429C196.673 315.429 204.216 317.486 211.073 321.6C217.93 325.562 226.844 332.343 237.815 341.943C254.577 356.724 269.359 367.467 282.159 374.171C294.959 380.724 309.13 384 324.673 384C340.216 384 354.997 380.495 369.016 373.486C383.035 366.476 394.387 355.276 403.073 339.886C408.811 329.718 412.521 317.389 414.202 302.899C415.745 289.597 404.498 278.857 391.106 278.857C377.243 278.858 366.904 290.561 363.218 303.927C361.421 310.442 358.706 315.952 355.073 320.457C347.454 329.905 337.016 334.629 323.759 334.629C315.53 334.629 308.063 332.647 301.359 328.686C294.806 324.571 285.816 317.714 274.387 308.114C257.473 293.943 242.615 283.429 229.815 276.571C217.168 269.562 203.073 266.057 187.53 266.057ZM187.53 128C171.987 128 157.206 131.505 143.187 138.514C129.321 145.524 118.044 156.724 109.359 172.114C103.743 182.243 100.041 194.517 98.2529 208.935C96.5985 222.276 107.829 233.142 121.271 233.143C135.049 233.143 145.336 221.569 148.673 208.202C150.564 200.623 153.612 194.613 157.815 190.171C165.891 181.638 176.101 177.371 188.444 177.371C196.673 177.371 204.216 179.429 211.073 183.543C217.93 187.505 226.844 194.286 237.815 203.886C254.577 218.667 269.359 229.41 282.159 236.114C294.959 242.667 309.13 245.943 324.673 245.943C340.216 245.943 354.997 242.438 369.016 235.429C383.035 228.419 394.387 217.219 403.073 201.829C408.811 191.661 412.521 179.332 414.202 164.842C415.745 151.539 404.498 140.8 391.106 140.8C377.243 140.8 366.904 152.504 363.218 165.87C361.421 172.385 358.706 177.895 355.073 182.4C347.454 191.848 337.016 196.571 323.759 196.571C315.53 196.571 308.063 194.59 301.359 190.629C294.806 186.514 285.816 179.657 274.387 170.057C257.473 155.886 242.615 145.371 229.815 138.514C217.168 131.505 203.073 128 187.53 128Z";

/// The segments of an SVG path's absolute M, L, H, V, C and Z commands, curves as 12 lines.
fn svg_segments(path: &str) -> Vec<[[f64; 2]; 2]> {
    let mut tokens = Vec::new();
    let mut number = String::new();
    for ch in path.chars() {
        if ch.is_ascii_digit() || ch == '.' || (ch == '-' && number.is_empty()) {
            if ch == '.' && number.contains('.') { tokens.push(number.clone()); number.clear(); }
            number.push(ch);
            continue;
        }
        if !number.is_empty() { tokens.push(number.clone()); number.clear(); }
        if ch == '-' { number.push(ch); } else if ch.is_ascii_alphabetic() { tokens.push(ch.to_string()); }
    }
    if !number.is_empty() { tokens.push(number); }
    let mut out = Vec::new();
    let (mut at, mut start, mut command) = ([0.0f64; 2], [0.0f64; 2], 'M');
    let mut i = 0;
    let take = |i: &mut usize| { let v = tokens.get(*i).and_then(|t| t.parse::<f64>().ok()).unwrap_or(0.0); *i += 1; v };
    while i < tokens.len() {
        if let Some(letter) = tokens[i].chars().next().filter(char::is_ascii_alphabetic) {
            command = letter;
            i += 1;
            if command == 'Z' { out.push([at, start]); at = start; continue; }
        }
        match command {
            'M' => { at = [take(&mut i), take(&mut i)]; start = at; command = 'L'; }
            'L' => { let to = [take(&mut i), take(&mut i)]; out.push([at, to]); at = to; }
            'H' => { let to = [take(&mut i), at[1]]; out.push([at, to]); at = to; }
            'V' => { let to = [at[0], take(&mut i)]; out.push([at, to]); at = to; }
            'C' => {
                let (p1, p2, p3) = ([take(&mut i), take(&mut i)], [take(&mut i), take(&mut i)], [take(&mut i), take(&mut i)]);
                let mut last = at;
                for step in 1..=12 {
                    let t = f64::from(step) / 12.0;
                    let u = 1.0 - t;
                    let point = std::array::from_fn(|k| u * u * u * at[k] + 3.0 * u * u * t * p1[k] + 3.0 * u * t * t * p2[k] + t * t * t * p3[k]);
                    out.push([last, point]);
                    last = point;
                }
                at = p3;
            }
            _ => i += 1,
        }
    }
    out
}

/// A closed polygon's segments.
fn closed(points: &[[f64; 2]]) -> Vec<[[f64; 2]; 2]> {
    (0..points.len()).map(|i| [points[i], points[(i + 1) % points.len()]]).collect()
}

/// `count` points on a circle, or on its arc from `from` to `to` radians.
fn arc(centre: [f64; 2], radius: f64, from: f64, to: f64, count: usize) -> Vec<[f64; 2]> {
    (0..=count).map(|i| {
        let a = from + (to - from) * i as f64 / count as f64;
        [centre[0] + radius * a.cos(), centre[1] + radius * a.sin()]
    }).collect()
}

fn disc(centre: [f64; 2], radius: f64) -> Vec<[[f64; 2]; 2]> {
    let mut points = arc(centre, radius, 0.0, std::f64::consts::TAU, 96);
    points.pop();
    closed(&points)
}

/// A white disc with one person cut out of it (Single Player), on a 0 to 100 square: the
/// multiplayer tiles' figure, alone and larger.
fn person_shape() -> Vec<[[f64; 2]; 2]> {
    use std::f64::consts::PI;
    let mut segments = disc([50.0, 50.0], 50.0);
    segments.extend(disc([50.0, 33.0], 13.5));
    let mut body: Vec<[f64; 2]> = (0..=32).map(|i| {
        let a = PI + PI * f64::from(i) / 32.0;
        [50.0 + 21.0 * a.cos(), 76.0 + 26.0 * a.sin()]
    }).collect();
    body.push([71.0, 77.0]);
    body.push([29.0, 77.0]);
    segments.extend(closed(&body));
    segments
}

/// A white disc with an open book cut out of it (Story), on a 0 to 100 square: two pages
/// with curved tops, the spine left white between them.
fn book_shape() -> Vec<[[f64; 2]; 2]> {
    let mut segments = disc([50.0, 50.0], 50.0);
    for side in [-1.0f64, 1.0] {
        let inner = 50.0 + side * 2.5;
        let outer = 50.0 + side * 29.0;
        // The top edge rises from the spine and dips at the outside, like a page lying open.
        let mut page: Vec<[f64; 2]> = (0..=16).map(|i| {
            let t = f64::from(i) / 16.0;
            [inner + (outer - inner) * t, 34.0 - 6.0 * (t * std::f64::consts::PI).sin() + 3.0 * t]
        }).collect();
        page.push([outer, 70.0]);
        page.extend((0..=16).map(|i| {
            let t = 1.0 - f64::from(i) / 16.0;
            [inner + (outer - inner) * t, 70.0 - 4.0 * (t * std::f64::consts::PI).sin() + 3.0 * (1.0 - t)]
        }));
        segments.extend(closed(&page));
    }
    segments
}

/// A white disc with a cube cut out of it (Sandbox), on a 0 to 100 square: its three faces
/// as separate cut-outs, so the white between them draws the edges.
fn cube_shape() -> Vec<[[f64; 2]; 2]> {
    let mut segments = disc([50.0, 50.0], 50.0);
    let (cx, cy, r) = (50.0f64, 51.0f64, 27.0f64);
    let (dx, dy) = (r * 0.866, r * 0.5);
    let gap = 2.2;
    // Top face: a rhombus above the middle; left and right faces below it.
    segments.extend(closed(&[[cx, cy - r + gap], [cx + dx - gap, cy - dy], [cx, cy - gap], [cx - dx + gap, cy - dy]]));
    segments.extend(closed(&[[cx - dx + gap * 0.6, cy - dy + gap * 1.4], [cx - gap * 0.6, cy + gap * 0.7], [cx - gap * 0.6, cy + r - gap], [cx - dx + gap * 0.6, cy + dy - gap * 0.4]]));
    segments.extend(closed(&[[cx + dx - gap * 0.6, cy - dy + gap * 1.4], [cx + gap * 0.6, cy + gap * 0.7], [cx + gap * 0.6, cy + r - gap], [cx + dx - gap * 0.6, cy + dy - gap * 0.4]]));
    segments
}

/// A white disc with two people cut out of it, on a 0 to 100 square.
fn people_shape() -> Vec<[[f64; 2]; 2]> {
    use std::f64::consts::PI;
    let mut segments = disc([50.0, 50.0], 50.0);
    for x in [33.0, 67.0] {
        segments.extend(disc([x, 37.0], 10.5));
        // Shoulders: half an ellipse over a flat base.
        let mut body: Vec<[f64; 2]> = (0..=32).map(|i| {
            let a = PI + PI * f64::from(i) / 32.0;
            [x + 15.0 * a.cos(), 73.0 + 21.0 * a.sin()]
        }).collect();
        body.push([x + 15.0, 74.0]);
        body.push([x - 15.0, 74.0]);
        segments.extend(closed(&body));
    }
    segments
}

/// A white disc with a wrench cut out of it, on a 0 to 100 square.
fn wrench_shape() -> Vec<[[f64; 2]; 2]> {
    use std::f64::consts::PI;
    // Along x first: an open-ended head on the left, a handle with a round end on the right.
    let (head, half, slot) = (15.0f64, 6.5f64, 13.0);
    let edge = (half / head).asin();
    let mut outline = arc([22.0, 0.0], half, -PI / 2.0, PI / 2.0, 12);
    outline.extend(arc([-30.0, 0.0], head, edge, PI - edge, 24));
    outline.push([-30.0 - head + slot, half]);
    outline.push([-30.0 - head + slot, -half]);
    outline.extend(arc([-30.0, 0.0], head, PI + edge, 2.0 * PI - edge, 24));
    // Turned 45 degrees, head at the top right, and centred in the disc.
    let (cos, sin) = ((-PI / 4.0).cos(), (-PI / 4.0).sin());
    let turned: Vec<[f64; 2]> = outline.iter().map(|&[x, y]| {
        let (x, y) = ((x + 8.5) * 1.12, y * 1.12);
        [50.0 - (x * cos - y * sin), 50.0 - (x * sin + y * cos)]
    }).collect();
    let mut segments = disc([50.0, 50.0], 50.0);
    segments.extend(closed(&turned));
    segments
}

/// `segments` in white, `edge` pixels high, centred on `x`, `y`.
fn white_mark(c: &mut Canvas, segments: Vec<[[f64; 2]; 2]>, x: f32, y: f32, edge: u32) {
    let layer = larp_formats::gfx::Layer {
        paint: larp_formats::gfx::Paint::Solid([255, 255, 255, 255]),
        stroke: None,
        segments,
    };
    if let Some(icon) = rasterize(&[layer], edge.max(1)) {
        c.blend((x - icon.width as f32 / 2.0) as i32, (y - icon.height as f32 / 2.0) as i32, icon.width, &icon.bgra);
    }
}

fn fluxer_mark(c: &mut Canvas, logo: Option<&Photo>, x: f32, y: f32, edge: u32) {
    let Some(logo) = logo else {
        white_mark(c, svg_segments(FLUXER_SYMBOL), x, y, edge);
        return;
    };
    let edge = edge.max(1);
    let mut pixels = Vec::with_capacity(edge as usize * edge as usize * 4);
    for row in 0..edge as usize {
        for col in 0..edge as usize {
            let source = logo.pixel(col * logo.width / edge as usize, row * logo.height / edge as usize);
            let opacity = source.iter().copied().max().unwrap_or(0);
            pixels.extend([255, 255, 255, opacity]);
        }
    }
    let half = edge as f32 / 2.0;
    c.blend((x - half).round() as i32, (y - half).round() as i32, edge, &pixels);
}

fn photo(
    c: &mut Canvas, size: (u32, u32), area @ (l, t, r, b): Rect, radius: f32,
    tile: Tile, slide: Slide, art: &Artwork,
) -> bool {
    let Some(image) = art.photo(tile, slide) else { return false };
    let next = slide.next.filter(|_| tile == Tile::Continue && slide.fade > 0)
        .and_then(|index| art.slides.get(index));
    let fade = f32::from(slide.fade) / f32::from(FADE_STEPS);
    let radius = radius.min((r - l).min(b - t) / 2.0);
    let xs = (l.ceil() as usize)..(r.floor() as usize).min(size.0 as usize);
    let ys = (t.ceil() as usize)..(b.floor() as usize).min(size.1 as usize);
    let image = image.cover(area, xs.clone(), ys.clone());
    let next = next.map(|next| next.cover(area, xs.clone(), ys.clone()));
    let dst = c.pixels_mut();
    for (row, y) in ys.enumerate() {
        let fy = y as f32 + 0.5;
        let ink = 0.78 - 0.32 * ((fy - t) / (b - t));
        for (column, x) in xs.clone().enumerate() {
            let fx = x as f32 + 0.5;
            let edge_x = fx.clamp(l + radius, r - radius);
            let edge_y = fy.clamp(t + radius, b - radius);
            if (fx - edge_x).powi(2) + (fy - edge_y).powi(2) > radius * radius { continue; }
            let target = (y * size.0 as usize + x) * 4;
            let pixel = image.pixel(column, row);
            if let Some(next) = &next {
                let incoming = next.pixel(column, row);
                for channel in 0..3 {
                    dst[target + channel] =
                        ((pixel[channel] * (1.0 - fade) + incoming[channel] * fade) * ink) as u8;
                }
            } else {
                for channel in 0..3 {
                    dst[target + channel] = (pixel[channel] * ink) as u8;
                }
            }
        }
    }
    true
}

fn render(background: &[u8], l: &Layout, tiles: &[Tile], shown: View, gate: Option<&str>, art: &Artwork) -> Option<Canvas> {
    let View { selected: at, quit, device, slide, .. } = shown;
    let (w, h) = l.size;
    let mut c = Canvas::new(w, h)?;
    c.pixels_mut().copy_from_slice(background);
    let k = l.k;
    let shadow = (2.0 * k).max(1.0) as i32;

    // The logo: Omega's own picture (the launcher's and the window's), then OMEGA in white,
    // VI in pink, and "Welcome back" under them.
    if shown.page == Page::Lobby {
        let (x0, y0, _, _) = l.tiles[0];
        let (_, _, x1, y1) = l.tiles[3];
        c.round_rect((x0 - 45.0 * k, l.logo.1 - 38.0 * k, x1 + 45.0 * k, y1 + 94.0 * k),
            22.0 * k, theme::BG, (39, 25, 57), 0.98, None);
        c.text(x0 as i32, (y0 - 46.0 * k) as i32, "Lobby code", Face::ui(l.px(28.0), true), theme::TEXT, 0);
        let message = if shown.warming { "Preparing shaders" }
            else if device == Device::Keys { "Type or paste a six-character code to join." }
            else { "Use left or right to change a character, then press Choose." };
        c.text(x0 as i32, (y1 + 27.0 * k) as i32, message, Face::ui(l.px(22.0), false), theme::LABEL, 0);
    }
    let big = Face::ui(l.px(match shown.page { Page::Home => 104.0, Page::Kerosene | Page::Single => 80.0, Page::Lobby => 60.0 }), true);
    let heading = match shown.page { Page::Home => "OMEGA ", Page::Kerosene => "Kerosene MP", Page::Single => "Single Player", Page::Lobby if shown.lobby.is_some_and(|lobby| lobby.sandbox) => "Sandbox MP lobby", Page::Lobby => "Co-op MP lobby" };
    let (ow, oh) = c.text_size(heading, big);
    let (mut lx, ly) = (l.logo.0 as i32, l.logo.1 as i32);
    let logo = l.px(if shown.page == Page::Home { 170.0 } else { 126.0 }) as i32;
    let logo_top = ly + oh / 2 - logo / 2 + (12.0 * k) as i32;
    if shown.page != Page::Lobby && c.logo(lx - (10.0 * k) as i32, logo_top, logo) {
        lx += logo + (8.0 * k) as i32;
    }
    c.text(lx, ly, heading, big, theme::TEXT, shadow * 2);
    if shown.page == Page::Home {
        c.text(lx + ow, ly, "VI", big, theme::PINK, shadow * 2);
        let small = Face::ui(l.px(22.0), false);
        c.text(lx + (4.0 * k) as i32, ly + oh, "Welcome back", small, (236, 220, 240), shadow);
    }

    for (i, (&tile, &r)) in tiles.iter().zip(&l.tiles).enumerate() {
        let picked = Some(i) == at;
        let (left, right, sun) = colours(tile);
        let radius = 14.0 * k;
        let (x0, y0, x1, y1) = r;
        let (tw, th) = (x1 - x0, y1 - y0);
        if tile == Tile::Back || shown.page == Page::Lobby {
            c.round_rect(r, radius, left, right, 1.0, None);
            if tile == Tile::LobbyCode {
                let code = shown.lobby.unwrap_or_default();
                let face = Face::ui(l.px(38.0), true);
                let slot_w = (tw - 36.0 * k) / CODE_LENGTH as f32;
                for (index, byte) in code.bytes.into_iter().enumerate() {
                    let x = x0 + 18.0 * k + slot_w * index as f32;
                    let colour = if index == code.cursor.min(CODE_LENGTH - 1) { theme::CYAN } else { theme::BORDER };
                    c.round_rect((x + 8.0 * k, y1 - 18.0 * k, x + slot_w - 8.0 * k, y1 - 15.0 * k),
                        k, colour, colour, 1.0, None);
                    let word = char::from(byte).to_string();
                    let (width, _) = c.text_size(&word, face);
                    c.text_mid((x + (slot_w - width as f32) / 2.0) as i32, ((y0 + y1) * 0.5) as i32,
                        &word, face, theme::TEXT, false);
                }
            } else {
                let (label, _) = words(tile, gate);
                let colour = if (tile == Tile::JoinLobby && !shown.lobby.is_some_and(LobbyCode::ready))
                    || (matches!(tile, Tile::HostLobby | Tile::JoinLobby) && shown.warming) {
                    theme::MUTED
                } else { theme::TEXT };
                c.text_mid((x0 + 26.0 * k) as i32, ((y0 + y1) * 0.5) as i32, &label,
                    Face::ui(l.px(27.0), true), colour, false);
            }
            if picked {
                c.round_rect((x0 - 5.0 * k, y0 - 5.0 * k, x1 + 5.0 * k, y1 + 5.0 * k),
                    radius + 5.0 * k, theme::TEXT, theme::TEXT, 1.0, Some(4.0 * k));
            }
            continue;
        }
        // Its shadow on the scene.
        c.round_rect((x0 + 6.0 * k, y0 + 10.0 * k, x1 + 6.0 * k, y1 + 10.0 * k), radius, (0, 0, 0), (0, 0, 0), 0.45, None);
        // Its own small picture: a sky, a sun low over the water and a skyline.
        c.round_rect(r, radius, left, right, 1.0, None);
        let has_photo = photo(&mut c, l.size, r, radius, tile, slide, art);
        let d = th.min(tw) * if i == 0 { 0.62 } else { 0.7 };
        let (sx, sy) = (x0 + tw * if i == 0 { 0.62 } else { 0.78 }, y0 + th * 0.58);
        let mark = (d * 0.86).round() as u32;
        if tile == Tile::GitHub {
            github_mark(&mut c, sx, sy, mark);
        } else if tile == Tile::Fluxer {
            fluxer_mark(&mut c, art.fluxer.as_ref(), sx, sy, mark);
        } else if !has_photo && matches!(shown.page, Page::Home | Page::Single) && start_icons() {
            // Every home tile follows the GitHub tile: its colours and one white mark on the
            // right. Debug mode's local pictures replace the mark with the picture.
            let (mx, my, edge) = if tile == Tile::Continue || shown.page == Page::Single {
                (x0 + tw * 0.74, y0 + th * 0.40, (th.min(tw) * 0.36).round() as u32)
            } else { (sx, sy, mark) };
            let shape = match tile {
                Tile::Continue => Some(person_shape()),
                Tile::Story => Some(book_shape()),
                Tile::SoloSandbox => Some(cube_shape()),
                Tile::Settings => Some(wrench_shape()),
                Tile::Multiplayer | Tile::RevivedMp | Tile::SixM | Tile::ViMp | Tile::KeroseneMp => Some(people_shape()),
                _ => None,
            };
            if let Some(shape) = shape {
                white_mark(&mut c, shape, mx, my, edge);
            }
        } else if !has_photo {
            c.round_rect((sx - d / 2.0, sy - d / 2.0, sx + d / 2.0, sy + d / 2.0), d / 2.0, sun, sun, 0.55, None);
        for b in 0..4 {
            let by = sy + d * (0.05 + b as f32 * 0.1);
            c.shade((sx - d / 2.0, by, sx + d / 2.0, by + d * 0.03 * (b + 1) as f32), right, right, 0.85, 0.85);
        }
        skyline(&mut c, (x0 + 2.0, y0 + th * 0.45, x1 - 2.0, y0 + th * 0.86), i as u32 + 7, (24, 10, 40), 0.55, None);
        c.shade((x0 + radius * 0.3, y0 + th * 0.86, x1 - radius * 0.3, y1 - radius * 0.3), (20, 10, 40), (40, 20, 70), 0.6, 0.6);
        }
        // The words, at the bottom on the left.
        let (name, under) = words(tile, gate);
        let narrow = tw < 500.0 * k;
        let pad = if narrow { 20.0 } else { 30.0 } * k;
        let name_face = Face::ui(l.px(if tile == Tile::Continue { 88.0 } else if narrow { 35.0 } else { 46.0 }), true);
        let under_face = Face::ui(l.px(if narrow { 19.0 } else { 23.0 }), false);
        let (_, uh) = c.text_size(&under, under_face);
        let (_, nh) = c.text_size(&name, name_face);
        let under_room = if under.is_empty() { 0.0 } else { uh as f32 + 18.0 * k };
        let name_y = (y1 - pad - under_room - nh as f32).max(y0 + 20.0 * k);
        c.text((x0 + pad) as i32, name_y as i32, &name, name_face, theme::TEXT, shadow * 2);
        if !under.is_empty() {
            let room = (tw - 2.0 * pad) as i32;
            let under = c.fitted(&under, under_face, room - (20.0 * k) as i32).to_owned();
            let (uw, _) = c.text_size(&under, under_face);
            let py = y1 - pad - uh as f32 - 10.0 * k;
            c.round_rect((x0 + pad - 6.0 * k, py, x0 + pad + uw as f32 + 14.0 * k, y1 - pad + 3.0 * k), 5.0 * k, (14, 10, 24), (14, 10, 24), 0.7, None);
            c.text((x0 + pad + 4.0 * k) as i32, (py + 5.0 * k) as i32, &under, under_face, theme::TEXT, 0);
        }
        if picked {
            c.round_rect((x0 - 5.0 * k, y0 - 5.0 * k, x1 + 5.0 * k, y1 + 5.0 * k), radius + 5.0 * k, theme::TEXT, theme::TEXT, 1.0, Some(4.0 * k));
        }
    }

    // The hints, on the right of the bottom row: what choose and back do, with the buttons of
    // the device used last.
    let (hx0, hy0, hx1, hy1) = l.hints;
    let mid = (hy0 + hy1) / 2.0;
    let face = Face::ui(l.px(28.0), false);
    let size = (hy1 - hy0) * BUTTON_IN_ROW;
    let mut right = hx1;
    let quit_words = if shown.page != Page::Home { "Back" } else if quit { "Press again to quit" } else { "Quit" };
    for (label, button, colour) in [(quit_words, Button::Back, if quit { theme::CORAL } else { theme::TEXT }), ("Choose", Button::Choose, theme::TEXT)] {
        let (tw, _) = c.text_size(label, face);
        // The button's width first: the game's own picture's, or a drawn key cap as wide as
        // its name.
        let picture = native_button(device, button == Button::Choose, size.round() as u32);
        let gw = match (&picture, device) {
            (Some(picture), _) => picture.width as f32,
            (None, Device::Keys) => {
                let mut probe = Canvas::new(1, 1)?;
                let (kw, _) = probe.text_size(if button == Button::Choose { "Enter" } else { "Esc" }, Face::ui((size * 0.5).round() as u32, true));
                (kw as f32 + size * 0.7).max(size)
            }
            (None, _) => size,
        };
        let width = gw + 14.0 * k + tw as f32;
        let left = right - width;
        match picture {
            Some(picture) => c.blend(left.round() as i32, (mid - picture.height as f32 / 2.0).round() as i32, picture.width, &picture.bgra),
            None => _ = glyph(&mut c, device, button, left, mid, size),
        }
        c.text_mid((left + gw + 14.0 * k) as i32, mid as i32, label, face, colour, false);
        right = left - 44.0 * k;
    }
    // On the left of that row: how to pick, for the same device.
    let pick = match device {
        Device::Keys => "Arrow keys or the mouse to pick",
        Device::Xbox | Device::PlayStation => "D-pad or left stick to pick",
    };
    c.text_mid(hx0 as i32, mid as i32, pick, Face::ui(l.px(24.0), false), (220, 205, 232), false);
    Some(c)
}
