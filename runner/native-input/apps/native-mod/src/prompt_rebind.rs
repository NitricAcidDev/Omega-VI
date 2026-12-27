//! Prompts of actions rebound by name (`INPUT_DIVE = none, Ctrl`): they show
//! the action's own key.
//!
//! The title keeps actions in its prompts, not buttons. To draw one it walks
//! the sources of the action's first mapping (`0x1b4e4a0`, build 1.0.2.1) and
//! gets an icon for each pad source; keys have none. So an action moved off
//! its button still shows the button's icon, which the key caps draw as the
//! button's key. After that walk, for a mapping native input gave an action's
//! own key, the icon is swapped for one whose cap shows that key (every key
//! has an icon added to the movie, `larp_game::prompts::icon_for_key`). Other actions of the same button keep theirs.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex, PoisonError};

/// The walk of a mapping's sources: `rcx` = source set `{cap, count, ptr}` of
/// 12-byte entries, `rdx` = icon list, `r8b` = flag; returns the list's count.
const WALK: usize = 0x01b4_e4a0;
/// `push r15; push r14; push r13`.
const WALK_ENTRY: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55];
/// The icon list: up to 6 `i32` icon numbers, their count at `+0x18`.
const LIST_ROOM: i32 = 6;
const LIST_COUNT: usize = 0x18;
const MOST_ENTRIES: usize = 32;
/// The most source sets remembered; the game makes new ones as contexts load.
const MOST_SETS: usize = 4096;

type Walk = unsafe extern "win64" fn(usize, usize, usize) -> usize;
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);

/// A rebound action's mapping.
#[derive(Clone)]
struct Rebound {
    /// The source its own keys are fed as.
    own: u32,
    /// The action's name hash.
    hash: u32,
    action: String,
    /// The controller button whose line's keys work the action, when the game's preset put it on another
    /// ([`crate::presets`]); 0: none.
    button: u32,
}

/// By the address of the mapping's source set.
static SETS: LazyLock<Mutex<HashMap<u64, Rebound>>> = LazyLock::new(Mutex::default);

/// Native input gave the mapping whose source set is at `set` the keys of the
/// action `hash`, fed as source `own`.
pub fn note(set: u64, own: u32, hash: u32, action: &str) {
    note_button(set, own, hash, action, 0);
}

/// [`note`], for an action the game's preset moved off `button`, whose line's keys it takes, fed as source `own`.
pub fn note_button(set: u64, own: u32, hash: u32, action: &str, button: u32) {
    let mut sets = SETS.lock().unwrap_or_else(PoisonError::into_inner);
    if sets.len() >= MOST_SETS {
        sets.clear();
    }
    sets.insert(
        set,
        Rebound {
            own,
            hash,
            action: action.to_owned(),
            button,
        },
    );
}

/// The actions on in the prying minigame at the story's start (live, 2026-12-17): a set
/// of plain minigame actions (`INPUT_MINIGAME_MOVE_LR` / `_UD`, `_ROTATE_LEFT_STICK_X` / `_Y` among them), none of
/// them a gym's. Its "PULL" needs
/// both triggers held, so its line keeps both pictures, unlike the gym's ([`gym_prompt`]).
pub const PRYING: [u32; 10] = [
    0xb671_62ed, 0x5909_b64b, 0x1788_c283, 0x226e_b1ef, 0x597c_337f, 0x5b52_aeaf, 0xa590_4329, 0xb291_5fe0, 0xf431_d57a, 0xf978_1997,
];

/// The source sets of [`PRYING`]'s right trigger, as the last mapping scan saw them.
static PRYING_SETS: LazyLock<Mutex<HashSet<u64>>> = LazyLock::new(Mutex::default);

pub fn note_prying(sets: HashSet<u64>) {
    *PRYING_SETS.lock().unwrap_or_else(PoisonError::into_inner) = sets;
}

/// Whether the source set at `set` is the prying minigame's.
fn prying(set: usize) -> bool {
    static SAID: std::sync::Once = std::sync::Once::new();
    let is = PRYING_SETS.lock().unwrap_or_else(PoisonError::into_inner).contains(&(set as u64));
    if is {
        SAID.call_once(|| tracing::info!("native input: pull prompt shows both buttons"));
    }
    is
}

/// The key the action's prompts show now, if its own.
fn own_key(rebound: &Rebound) -> Option<u8> {
    // Read before the bindings are: it reads them too.
    let driving = crate::native_input::driving_without_wheel();
    crate::native_live::read(|live| {
        if let Some(key) = crate::native_input::table_camera_key(live, rebound.hash) {
            return u8::try_from(key).ok();
        }
        if let Some(key) = crate::vehicle_menu::prompt_key(live, rebound.hash, driving) {
            return u8::try_from(key).ok();
        }
        // In a shop's mirror the right mouse zooms: back shows its button's key.
        if crate::native_input::is_menu_back(rebound.hash) && crate::native_input::shop_mirror() {
            return None;
        }
        // Moved by the preset, with no line of its own: its Default button's key.
        if rebound.button != 0 && !live.actions.contains_key(&rebound.hash) {
            return live.buttons.get(&rebound.button).and_then(|keys| keys.first()).and_then(|&k| u8::try_from(k).ok());
        }
        let action = live.actions.get(&rebound.hash)?;
        let key = *action.keys.first()?;
        shows_own_key(&rebound.action, action.blocked).then_some(key as u8)
    })
}

/// Whether the prompts of the action named `action` show its own key:
/// when its line took the button's keys away (`blocked`), and, for the
/// others, outside the menus, whose prompts keep the button's key.
fn shows_own_key(action: &str, blocked: bool) -> bool {
    blocked || !(action.starts_with("INPUT_FRONTEND_") || action.starts_with("INPUT_CURSOR_"))
}

/// Places the walk's detour. Before the title runs.
pub fn install(base: usize) {
    let sticks: Pair = pair;
    let one_picture: Together = together;
    // SAFETY: as below, with `together`; its fifth instruction is the stack's, with no relative operand.
    if let Err(e) = unsafe { larp_loader::detour(base + TOGETHER, &TOGETHER_ENTRY, &[], one_picture as usize, &TOGETHER_ORIGINAL) } {
        tracing::warn!(error = %e, "native input: the scope zoom's prompt keeps the arrows");
    }
    // SAFETY: as below, with `pair`.
    if let Err(e) = unsafe { larp_loader::detour(base + PAIR, &PAIR_ENTRY, &[], sticks as usize, &PAIR_ORIGINAL) } {
        tracing::warn!(error = %e, "native input: prompts of whole sticks stay blank");
    }
    let hook: Walk = walk;
    // SAFETY: this build (native input checks its hash), no title thread runs
    // yet, three whole pushes, and `walk` has the function's signature.
    match unsafe { larp_loader::detour(base + WALK, &WALK_ENTRY, &[], hook as usize, &ORIGINAL) } {
        Ok(()) => tracing::info!("native input: prompts of rebound actions show their own key"),
        Err(e) => {
            tracing::warn!(error = %e, "native input: prompts of rebound actions keep the button's key")
        }
    }
}

/// The one picture of two actions' sources (each action's first and second): a whole stick for its two axes.
/// It knows only the pad's own stick sources, so the line of two stick actions and meditation's marks were blank.
const PAIR: usize = 0x022d_70d0;
/// `push rsi; push rdi; push rbx; sub rsp, 20h`.
const PAIR_ENTRY: [u8; 7] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20];
type Pair = unsafe extern "win64" fn(u32, u32, u32, u32) -> i32;
static PAIR_ORIGINAL: AtomicUsize = AtomicUsize::new(0);

unsafe extern "win64" fn pair(first: u32, first_second: u32, other: u32, other_second: u32) -> i32 {
    // SAFETY: the detour stored the original before it could be reached.
    let original: Pair = unsafe { std::mem::transmute(PAIR_ORIGINAL.load(Ordering::Acquire)) };
    let pad = crate::native_input::pictured_stick;
    if crate::native_input::dial_axis(first).is_some() && crate::native_input::dial_axis(other).is_some() {
        // SAFETY: as below, the left stick's own two sources.
        return unsafe { original(0x3010, first_second, 0x3011, other_second) };
    }
    // SAFETY: four numbers, as the title passes.
    unsafe { original(pad(first), first_second, pad(other), other_second) }
}

/// The one picture of a line's two or four actions, -1 for none: then the title walks each action ([`WALK`]).
/// `rcx` = the actions' mappings, `{cap, count, ptr}` of 16-byte references (the mapping at `+8`).
const TOGETHER: usize = 0x022d_9b00;
/// `push r14; push rsi; push rdi; push rbx; sub rsp, 78h`.
const TOGETHER_ENTRY: [u8; 9] = [0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x78];
type Together = unsafe extern "win64" fn(usize) -> i32;
static TOGETHER_ORIGINAL: AtomicUsize = AtomicUsize::new(0);

/// Scope and binocular zoom's two actions are on the D-pad's up and down, which make one picture of both arrows; their
/// keys are their own, so each is drawn by itself, by [`walk`].
unsafe extern "win64" fn together(mappings: usize) -> i32 {
    static SAID: std::sync::Once = std::sync::Once::new();
    // SAFETY: the title's own argument.
    let sets = unsafe { mapping_sets(mappings) };
    if larp_game::prompts::hook::showing_key_caps() && sets.len() == 2 && sets.into_iter().all(zooms_on_its_own_key) {
        SAID.call_once(|| tracing::info!("native input: the scope zoom's prompt shows its own two keys"));
        return -1;
    }
    // SAFETY: the detour stored the original before it could be reached; the title's own argument.
    unsafe {
        let original: Together = std::mem::transmute(TOGETHER_ORIGINAL.load(Ordering::Acquire));
        original(mappings)
    }
}

/// The source sets of the mappings in the title's list at `list` ([`TOGETHER`]); 0 for one that is gone.
///
/// # Safety
/// `list` is such a list.
unsafe fn mapping_sets(list: usize) -> Vec<usize> {
    // SAFETY: by contract; the title reads the same fields.
    unsafe {
        let count = ((list + 4) as *const u32).read_unaligned() as usize;
        let references = ((list + 8) as *const usize).read_unaligned();
        if count > 4 || references == 0 {
            return Vec::new();
        }
        (0..count)
            .map(|n| ((references + n * 16 + 8) as *const usize).read_unaligned())
            .map(|mapping| if mapping == 0 { 0 } else { ((mapping + 0x10) as *const usize).read_unaligned() })
            .collect()
    }
}

/// Whether the source set at `set` is a scope zoom action's, on a key with a picture.
fn zooms_on_its_own_key(set: usize) -> bool {
    let rebound = SETS.lock().unwrap_or_else(PoisonError::into_inner).get(&(set as u64)).cloned();
    set != 0
        && rebound
            .filter(|r| crate::native_input::blocks_scope_zoom_pad_keys(r.hash) && holds(set, r.own))
            .and_then(|r| own_key(&r))
            .is_some_and(|key| larp_game::prompts::icon_for_key(key).is_some())
}

unsafe extern "win64" fn walk(sources: usize, list: usize, flag: usize) -> usize {
    // SAFETY: the title's icon list, whose count the original reads the same way.
    let before = unsafe { ((list + LIST_COUNT) as *const i32).read() };
    // SAFETY: the title's own arguments.
    let result = unsafe { walk_icons(sources, list, flag) };
    // SAFETY: as above; 6 numbers precede the count.
    let (icons, after) = unsafe { (&*(list as *const [i32; LIST_ROOM as usize]), ((list + LIST_COUNT) as *const i32).read()) };
    note_drawn(sources as u64, added(icons, before, after).unwrap_or_default());
    result
}

/// The action of each source set that is on now ([`note_actions`]).
static ACTIONS: LazyLock<Mutex<HashMap<u64, u32>>> = LazyLock::new(Mutex::default);

/// The input pass found these source sets, each with its action's name hash.
pub fn note_actions(sets: HashMap<u64, u32>) {
    *ACTIONS.lock().unwrap_or_else(PoisonError::into_inner) = sets;
}

/// Logs each action's prompt once per picture: two prompts on one key can only be told apart by their actions.
fn note_drawn(set: u64, icons: &[i32]) {
    static SEEN: LazyLock<Mutex<HashSet<(u32, Vec<i32>)>>> = LazyLock::new(Mutex::default);
    let Some(action) = ACTIONS.lock().unwrap_or_else(PoisonError::into_inner).get(&set).copied() else { return };
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    if seen.len() < 1024 && seen.insert((action, icons.to_vec())) {
        let shown: Vec<_> = icons.iter().map(|&i| parts(i)).collect();
        tracing::info!(action = %format_args!("{action:#010x}"), ?shown, "prompts: drawn (the button's icon, the action's own key)");
    }
}

/// [`walk`] without the note.
///
/// # Safety
/// The title's own arguments of its walk.
unsafe fn walk_icons(sources: usize, list: usize, flag: usize) -> usize {
    // SAFETY: the detour stored the original before it could be reached.
    let original: Walk = unsafe { std::mem::transmute(ORIGINAL.load(Ordering::Acquire)) };
    // SAFETY: the title's icon list, which the original reads the same way.
    let count = || unsafe { ((list + LIST_COUNT) as *const i32).read() };
    let before = count();
    // SAFETY: the title's own arguments.
    let result = unsafe { original(sources, list, flag) };
    let rebound = SETS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&(sources as u64))
        .cloned();
    // SAFETY: the list the original has just filled; 6 numbers precede the count.
    let icons = unsafe { &mut *(list as *mut [i32; LIST_ROOM as usize]) };
    let after = count();
    let caps = larp_game::prompts::hook::showing_key_caps();
    // A turned left stick: once for its two axes, the whole stick's picture (in key caps, the hook shows it as the
    // mouse while the mouse turns it).
    if (0..LIST_ROOM).contains(&after) && turns(sources) {
        let icon = 17;
        if icons[..after as usize].contains(&icon) {
            return result;
        }
        icons[after as usize] = icon;
        // SAFETY: as above.
        unsafe { ((list + LIST_COUNT) as *mut i32).write(after + 1) };
        return (after + 1) as usize;
    }
    // Pool's stick actions (placing the ball, pulling the cue back): a picture of the keys.
    if caps && let Some(icon) = pool_stick_icon(sources) && (0..LIST_ROOM).contains(&after) && !added(icons, before, after).is_some_and(|a| a.contains(&icon)) {
        icons[after as usize] = icon;
        // SAFETY: as above.
        unsafe { ((list + LIST_COUNT) as *mut i32).write(after + 1) };
        return (after + 1) as usize;
    }
    // Nothing was drawn and the set is an axis with keys of its own (an excavator's arm): both keys, side by side.
    if after == before && (0..LIST_ROOM).contains(&after)
        && let Some(keys) = set_sources(sources).into_iter().find_map(crate::native_input::axis_prompt_keys)
    {
        let caps = keys.iter().filter_map(|&(way, vk)| paired(Some(way), u8::try_from(vk).ok()?, caps));
        let count = push_new(icons, after, caps);
        // SAFETY: as above.
        unsafe { ((list + LIST_COUNT) as *mut i32).write(count) };
        return count as usize;
    }
    // Nothing was drawn and the set is the left stick, whose place our movement keys have: the stick's own picture, which
    // is the movement keys' caps with the keyboard.
    if after == before && (0..LIST_ROOM).contains(&after)
        && let Some(icon) = set_sources(sources).into_iter().find_map(crate::native_input::movement_icon)
    {
        let shown = icons[..after as usize].iter().any(|i| [17, 20, 58, icon].contains(i));
        let count = push_new(icons, after, (!shown).then_some(icon).into_iter());
        // SAFETY: as above.
        unsafe { ((list + LIST_COUNT) as *mut i32).write(count) };
        return count as usize;
    }
    // Nothing was drawn: a scroll by the wheel gets the wheel, or the right stick with a controller.
    if after == before && (0..LIST_ROOM).contains(&after) {
        let sources = set_sources(sources);
        let icon = sources
            .iter()
            .find_map(|&s| crate::native_input::wheel_prompt_cap(s))
            .and_then(|cap| paired(Some(RIGHT_STICK_ICON), cap, caps));
        note_blank(&sources, icon);
        if let Some(icon) = icon {
            if !icons[..after as usize].contains(&icon) {
                icons[after as usize] = icon;
                // SAFETY: as above.
                unsafe { ((list + LIST_COUNT) as *mut i32).write(after + 1) };
                return (after + 1) as usize;
            }
            return result;
        }
    }
    // The address may since hold another set.
    let own = rebound
        .filter(|r| holds(sources, r.own))
        .and_then(|r| own_key(&r))
        .or_else(|| crate::native_input::camera_menu_key().filter(|_| holds(sources, crate::native_live::MENU_SOURCE)));
    let Some(key) = own else {
        moved_buttons(icons, before, after, caps);
        if larp_hle::native::game_menu() && larp_hle::mouselook::menu_or_paused() != Some("shop_menu") {
            zoom_prompt(icons, after, caps);
            return result;
        }
        if caps {
            // The gym's set: its line shows LT's and RT's caps for one thing (LIFT / LOWER, either): the right mouse is the
            // set, the left one does nothing. The line is drawn when the equipment opens, before the set's actions are seen on.
            if holds(sources, 0x300c) && !crate::native_input::script_menu() && !prying(sources) {
                // SAFETY: as above.
                return gym_prompt(icons, before, after, unsafe { &mut *((list + LIST_COUNT) as *mut i32) }, second_trigger()).unwrap_or(result);
            }
        }
        return result;
    };
    // The button the title drew. The grab is a controller's RT, whose place in the set our stand-in has.
    let grab = after == before && crate::native_input::shielded_set(sources as u64);
    let drawn = added(icons, before, after).unwrap_or_default();
    // With a controller a line of several buttons stays as the title drew it.
    if !caps && drawn.len() > 1 {
        return result;
    }
    let button = if grab { Some(RT_ICON) } else { drawn.first().copied() };
    let icon = paired(button, key, caps).or_else(|| (grab && !caps).then_some(RT_ICON));
    let Some(icon) = icon else {
        return result;
    };
    match swap(icons, before, after, icon, caps) {
        Some(new_count) => {
            // SAFETY: as above.
            unsafe { ((list + LIST_COUNT) as *mut i32).write(new_count) };
            new_count as usize
        }
        // The grab: its trigger's place in the set went to our stand-in, which the title has no picture for, so there
        // was nothing to swap and the prompt was blank.
        None if (0..LIST_ROOM).contains(&after) && !set_sources(sources).into_iter().any(is_pad) => {
            let count = push_new(icons, after, std::iter::once(icon));
            // SAFETY: as above.
            unsafe { ((list + LIST_COUNT) as *mut i32).write(count) };
            count as usize
        }
        None => result,
    }
}

/// The icon for the controller's button of icon `button` whose action is on `key`: both, the one shown following the
/// device in use, else the key's own while the key caps show (`caps`).
fn paired(button: Option<i32>, key: u8, caps: bool) -> Option<i32> {
    let pair = button.and_then(|b| u32::try_from(b).ok()).and_then(|b| larp_game::prompts::icon_for_pair(b, key));
    let icon = pair.or_else(|| larp_game::prompts::icon_for_key(key).filter(|_| caps && larp_game::prompts::hook::key_cap_movie()))?;
    i32::try_from(icon).ok()
}

/// The button's icon and the key that `icon` shows.
fn parts(icon: i32) -> (Option<i32>, Option<u8>) {
    let (button, key) = u32::try_from(icon).map_or((None, None), larp_game::prompts::icon_parts);
    (button.and_then(|b| i32::try_from(b).ok()), key)
}

/// Whether `icon` is that of `button`, or of the mouse button `mouse` alone.
fn trigger(icon: i32, button: i32, mouse: u8) -> bool {
    match parts(icon) {
        (Some(shown), _) => shown == button,
        (None, key) => key == Some(mouse),
    }
}

/// The icons [`paired`] can need besides each button with each key of the bindings.
pub fn more_pairs() -> Vec<(u32, u8)> {
    use larp_game::prompts::{MOUSE_CAP, MOUSE_UP_DOWN_CAP, WHEEL_CAP};
    let stick = [WHEEL_CAP, MOUSE_CAP].map(|cap| (RIGHT_STICK_ICON as u32, cap));
    let wheel = [LT_ICON, RT_ICON].into_iter().flat_map(|t| [0x0a, 0x0b].map(|key| (t as u32, key)));
    let axes = crate::native_input::axis_pairs();
    stick.into_iter().chain(wheel).chain(axes).chain([(RT_ICON as u32, MOUSE_UP_DOWN_CAP)]).collect()
}

/// Whether `source` is one of the controller's, which the title has pictures for. A set with one that drew nothing had
/// it drawn already.
fn is_pad(source: u32) -> bool {
    source >> 12 == 3
}

/// Adds each of `new` the list does not show yet, while it has room, and returns the new count.
fn push_new(icons: &mut [i32], count: i32, new: impl Iterator<Item = i32>) -> i32 {
    let Ok(mut at) = usize::try_from(count) else { return count };
    for icon in new {
        if at < icons.len() && !icons[..at].contains(&icon) {
            icons[at] = icon;
            at += 1;
        }
    }
    at as i32
}

/// Logs, once for the same sources, a prompt the title drew nothing for and the icon it got instead.
fn note_blank(sources: &[u32], icon: Option<i32>) {
    static SEEN: LazyLock<Mutex<HashSet<(Vec<u32>, Option<i32>)>>> = LazyLock::new(Mutex::default);
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    if seen.len() < 256 && seen.insert((sources.to_vec(), icon)) {
        tracing::info!(sources = %format_args!("{sources:#x?}").to_string().replace(char::is_whitespace, ""), ?icon, "prompts: the title has no picture");
    }
}

/// Whether the set at `set` holds an axis of a minigame's turned stick, which the title has no picture for.
fn turns(set: usize) -> bool {
    set_sources(set).into_iter().any(|s| crate::native_input::dial_axis(s).is_some())
}

/// The picture for a set that holds one of pool's stick axes ([`crate::native_input::pool_prompt_icon`]).
fn pool_stick_icon(set: usize) -> Option<i32> {
    set_sources(set).into_iter().find_map(crate::native_input::pool_prompt_icon)
}

/// The first and second sources of the set at `set`.
fn set_sources(set: usize) -> Vec<u32> {
    // SAFETY: the set the title's walk has just read (as in [`holds`]).
    unsafe {
        let count = ((set + 4) as *const u32).read_unaligned() as usize;
        let entries = ((set + 8) as *const usize).read_unaligned();
        if count > MOST_ENTRIES || entries == 0 {
            return Vec::new();
        }
        (0..count).flat_map(|n| [(entries + n * 12) as *const u32, (entries + n * 12 + 4) as *const u32]).map(|at| at.read_unaligned()).collect()
    }
}

/// A line of both triggers in a pause menu is the zoom (the map's, photo mode's): the wheel's two keys.
fn zoom_prompt(icons: &mut [i32], after: i32, caps: bool) {
    let key = |vk: u32| u8::try_from(vk).ok();
    let photo = |n: usize| crate::native_live::read(|live| live.photo[n].first().copied());
    let (mut closer, mut further) = (Some(0x0a), Some(0x0b));
    if !larp_hle::mouselook::map_active() {
        (closer, further) = (photo(0), photo(1));
    }
    let (Some(closer), Some(further)) = (closer.and_then(key), further.and_then(key)) else { return };
    both_triggers(icons, after, [closer, further], |button, key| paired(Some(button), key, caps));
}

/// Both triggers' pictures among the first `count` (a button's own, or its mouse button's) become those of `keys`, in
/// their order in the line: `icon` gives one for a trigger's icon and a key.
fn both_triggers(icons: &mut [i32], count: i32, keys: [u8; 2], icon: impl Fn(i32, u8) -> Option<i32>) {
    let Some(shown) = usize::try_from(count).ok().and_then(|n| icons.get_mut(..n)) else { return };
    let at = |button: i32, mouse: u8| shown.iter().position(|&i| trigger(i, button, mouse)).map(|at| (at, button));
    if let (Some(left), Some(right)) = (at(LT_ICON, 0x02), at(RT_ICON, 0x01)) {
        let (first, second) = (left.min(right), left.max(right));
        if let (Some(one), Some(other)) = (icon(first.1, keys[0]), icon(second.1, keys[1])) {
            shown[first.0] = one;
            shown[second.0] = other;
        }
    }
}

/// The title's pictures of the controller's triggers, and of its right stick up and down.
const LT_ICON: i32 = 35;
const RT_ICON: i32 = 37;
const RIGHT_STICK_ICON: i32 = 27;

/// What RT's cap is where the right mouse holds both triggers and the title draws LT's picture on its own.
#[derive(Clone, Copy, PartialEq)]
enum Second {
    /// No such game is up: as it is.
    Own,
    /// Meditation: the right mouse is all of it.
    Nothing,
    /// A gym set, or a scene that works as one: this icon, moving the mouse up and down, which is what works the weight.
    Icon(i32),
}

fn second_trigger() -> Second {
    if crate::native_input::meditation_active() {
        return Second::Nothing;
    }
    if !crate::native_input::gym_active() {
        return Second::Own;
    }
    paired(Some(RT_ICON), larp_game::prompts::MOUSE_UP_DOWN_CAP, true).map_or(Second::Own, Second::Icon)
}

/// A gym set's trigger prompt: the right mouse (LT's key, the set) once; the attack icon (RT, the left mouse) is dropped,
/// or `second` where LT's is not in this list. "Hold LT RT to pull the mattress" is two lists: with LT's cap in both
/// it said the right mouse twice.
fn gym_prompt(icons: &mut [i32], before: i32, after: i32, count: &mut i32, second: Second) -> Option<usize> {
    let (from, to) = (usize::try_from(before).ok()?, usize::try_from(after).ok()?);
    // Drawn already in this list (a line of two actions, LT's first): RT's cap is dropped.
    let is_left = |&i: &i32| parts(i).0 == Some(LT_ICON);
    let shown = icons.get(..from)?.iter().any(is_left);
    let added = icons.get_mut(from..to)?;
    let at = added.iter().position(|&i| trigger(i, RT_ICON, 0x01))?;
    if shown || added.iter().any(is_left) || second == Second::Nothing {
        added.copy_within(at + 1.., at);
        *count = after - 1;
        return usize::try_from(after - 1).ok();
    }
    if let Second::Icon(icon) = second {
        added[at] = icon;
    }
    None
}

/// A button rebound since the start: its picture shows the old key, so the
/// icons just added are swapped for the new key's.
fn moved_buttons(icons: &mut [i32], before: i32, after: i32, caps: bool) {
    let (Ok(from), Ok(to)) = (usize::try_from(before), usize::try_from(after)) else {
        return;
    };
    let Some(added) = icons.get_mut(from..to) else {
        return;
    };
    let keys = crate::native_input::camera_menu_tab_keys().unwrap_or_else(|| {
        crate::native_input::PROMPT_KEYS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    });
    for icon in added {
        if let Some(now) = u32::try_from(*icon)
            .ok()
            .and_then(|n| larp_game::prompts::moved_icon(n, &keys))
            .and_then(|now| paired(Some(*icon), larp_game::prompts::icon_parts(now).1?, caps))
        {
            *icon = now;
        }
    }
}

/// Whether the source set at `set` has `source` as a first or second source.
fn holds(set: usize, source: u32) -> bool {
    // SAFETY: the set the title's walk has just read.
    unsafe {
        let count = ((set + 4) as *const u32).read_unaligned() as usize;
        let entries = ((set + 8) as *const usize).read_unaligned();
        count <= MOST_ENTRIES
            && entries != 0
            && (0..count).any(|n| {
                let at = (entries + n * 12) as *const u32;
                at.read_unaligned() == source || at.add(1).read_unaligned() == source
            })
    }
}

/// The icons a walk added, when the counts are ones the list can hold.
fn added(icons: &[i32], before: i32, after: i32) -> Option<&[i32]> {
    icons.get(usize::try_from(before).ok()?..usize::try_from(after).ok()?)
}

/// Makes what a walk added the one `icon`, once in a line of several actions on one key, and returns the new count;
/// `None` when it added nothing.
fn swap(icons: &mut [i32], before: i32, after: i32, icon: i32, caps: bool) -> Option<i32> {
    if added(icons, before, after)?.is_empty() {
        return None;
    }
    let at = usize::try_from(before).ok()?;
    let same_key = |&shown: &i32| caps && parts(shown).1.is_some_and(|key| parts(icon).1 == Some(key));
    if icons[..at].contains(&icon) || icons[..at].iter().any(same_key) {
        return Some(before);
    }
    *icons.get_mut(at)? = icon;
    Some(before + 1)
}

#[cfg(test)]
mod tests {
    use super::{Second, both_triggers, gym_prompt, holds, is_pad, push_new, shows_own_key, swap};

    #[test]
    fn the_sets_of_a_lines_mappings_are_read_from_its_list() {
        let (mut first, mut second) = ([0usize; 3], [0usize; 3]);
        (first[2], second[2]) = (0x1000, 0x2000);
        let references = [1, first.as_ptr() as usize, 1, second.as_ptr() as usize, 0, 0];
        let list = |count: usize| [count << 32 | 8, references.as_ptr() as usize];
        // SAFETY: lists of that shape, alive here.
        unsafe {
            assert_eq!(super::mapping_sets(list(2).as_ptr() as usize), [0x1000, 0x2000]);
            assert_eq!(super::mapping_sets(list(3).as_ptr() as usize), [0x1000, 0x2000, 0]);
            assert!(super::mapping_sets(list(9).as_ptr() as usize).is_empty());
        }
    }

    #[test]
    fn both_triggers_on_one_line_are_the_wheel_and_one_alone_stays() {
        let mut icons = [35, 37, 0, 0, 0, 0];
        both_triggers(&mut icons, 2, [90, 91], |_, key| Some(key.into()));
        assert_eq!(&icons[..2], &[90, 91]);
        let mut icons = [30, 35, 0, 0, 0, 0];
        both_triggers(&mut icons, 2, [90, 91], |_, key| Some(key.into()));
        assert_eq!(&icons[..2], &[30, 35]);
    }

    #[test]
    fn only_the_controllers_sources_have_a_picture_of_their_own() {
        assert!([0x300c, 0x300d, 0x3010, 0x3011].into_iter().all(is_pad));
        assert!([0x1000, 0x1020, 0x1060, 0x2005, 0xffff_ffff, 0].into_iter().all(|s| !is_pad(s)));
        // Two of the grab's actions on one line show its key once.
        let mut icons = [0; 6];
        let count = push_new(&mut icons, 0, std::iter::once(84));
        assert_eq!(push_new(&mut icons, count, std::iter::once(84)), 1);
    }

    #[test]
    fn the_right_mouse_is_not_shown_twice_for_both_triggers() {
        // Two lists, as in "Hold LT RT to pull the mattress": RT's is moving the mouse.
        let (mut icons, mut count) = ([37, 0, 0, 0, 0, 0], 1);
        assert_eq!(gym_prompt(&mut icons, 0, 1, &mut count, Second::Icon(314)), None);
        assert_eq!((icons[0], count), (314, 1));
        // Meditation has only the hold.
        let (mut icons, mut count) = ([37, 0, 0, 0, 0, 0], 1);
        assert_eq!(gym_prompt(&mut icons, 0, 1, &mut count, Second::Nothing), Some(0));
        assert_eq!(count, 0);
        // One list: LT's alone.
        let (mut icons, mut count) = ([35, 37, 0, 0, 0, 0], 2);
        assert_eq!(gym_prompt(&mut icons, 1, 2, &mut count, Second::Icon(314)), Some(1));
        assert_eq!((icons[0], count), (35, 1));
        // Elsewhere both stay.
        let (mut icons, mut count) = ([37, 0, 0, 0, 0, 0], 1);
        assert_eq!(gym_prompt(&mut icons, 0, 1, &mut count, Second::Own), None);
        assert_eq!((icons[0], count), (37, 1));
        // Two actions of one line on one key.
        let mut icons = [84, 30, 0, 0, 0, 0];
        assert_eq!(swap(&mut icons, 1, 2, 84, true), Some(1));
    }

    #[test]
    fn an_axis_shows_both_its_keys_once_each() {
        let mut icons = [0; 6];
        assert_eq!(push_new(&mut icons, 0, [40, 41].into_iter()), 2);
        assert_eq!(&icons[..2], &[40, 41]);
        assert_eq!(push_new(&mut icons, 2, [41, 42].into_iter()), 3);
        assert_eq!(push_new(&mut icons, 6, [43].into_iter()), 6);
    }

    #[test]
    fn menu_prompts_keep_the_buttons_key_unless_it_was_taken_away() {
        assert!(shows_own_key("INPUT_DIVE", false));
        assert!(shows_own_key("INPUT_DIVE", true));
        // "INPUT_FRONTEND_ACCEPT = Mouse1, Enter": the button's keys stay, so its cap does.
        assert!(!shows_own_key("INPUT_FRONTEND_ACCEPT", false));
        assert!(!shows_own_key("INPUT_CURSOR_CANCEL", false));
        // "INPUT_FRONTEND_LB = none, Q": the tab key is the action's own.
        assert!(shows_own_key("INPUT_FRONTEND_LB", true));
    }

    #[test]
    fn only_what_the_walk_added_becomes_the_keys_icon() {
        let mut icons = [30, 36, 37, 0, 0, 0];
        assert_eq!(swap(&mut icons, 1, 3, 31, true), Some(2));
        assert_eq!(&icons[..2], &[30, 31]);
    }

    #[test]
    fn a_walk_that_added_nothing_or_overran_is_left_alone() {
        let mut icons = [36, 0, 0, 0, 0, 0];
        assert_eq!(swap(&mut icons, 1, 1, 31, true), None);
        assert_eq!(swap(&mut icons, 0, 7, 31, true), None);
        assert_eq!(swap(&mut icons, -1, 1, 31, true), None);
        assert_eq!(icons, [36, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn a_set_is_known_by_the_source_it_holds() {
        let entries: [u32; 6] = [0x300b, 0xf000, 0, 0x3006, 0x2200, 0];
        let set: [usize; 2] = [2 << 32 | 2, entries.as_ptr() as usize];
        let at = set.as_ptr() as usize;
        assert!(holds(at, 0x300b));
        assert!(holds(at, 0x2200));
        assert!(!holds(at, 0x1020));
    }
}
