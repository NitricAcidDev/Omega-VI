//! F1's editor for the native keyboard and mouse mode: context tabs, the
//! action list with two keys each, and a clickable keyboard and mouse. It
//! draws the model the input side gives it and reports clicks as [`Click`]s.

use std::sync::Mutex;

use larp_overlay::text::{Face, TextStyle, baseline, fit, measure};
use larp_overlay::{Canvas, Point, Rect, Rgb, Size};

use super::omega_card::{Card, finish, theme};
use super::omega_menu::{Hit, hovered, publish};

/// The title span that asks for this card.
pub const TITLE: &str = "Omega Keys";
/// Action rows shown at once.
pub const VISIBLE: usize = 13;
const WHEEL_UP: u8 = 0x0E;
const WHEEL_DOWN: u8 = 0x0F;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Tab(u8),
    /// A shown row's key slot.
    Slot(u8, u8),
    /// A shown row's reset.
    Reset(u8),
    ResetTab,
    Key(u8),
    Mode,
    Test,
    Search,
    Close,
}

#[derive(Clone, Default)]
pub struct Line {
    pub label: String,
    pub keys: [String; 2],
    pub conflict: [bool; 2],
    pub changed: bool,
}

/// A key's state in the tab shown, by virtual key.
#[derive(Clone, Copy, Default)]
pub struct Mark {
    pub vk: u8,
    pub bound: bool,
    pub conflict: bool,
    pub down: bool,
}

#[derive(Clone, Default)]
pub struct Model {
    pub tabs: Vec<String>,
    pub tab: usize,
    pub native: bool,
    pub lines: Vec<Line>,
    pub total: usize,
    pub top: usize,
    pub selected: (usize, usize),
    pub capturing: bool,
    pub testing: bool,
    pub searching: bool,
    pub search: String,
    pub pinned: u8,
    pub marks: Vec<Mark>,
    /// What each bound key does in this tab, for hovering.
    pub actions: Vec<(u8, String)>,
    pub note: String,
    pub tested: Vec<String>,
}

static MODEL: Mutex<Option<Model>> = Mutex::new(None);

pub fn set(model: Option<Model>) {
    *MODEL.lock().unwrap_or_else(|e| e.into_inner()) = model;
}

/// The keyboard: a row of `(virtual key, label, width in units)`; key 0 is a gap.
type Row = &'static [(u8, &'static str, f32)];
const KEYBOARD: [Row; 6] = [
    &[(0x1B, "Esc", 1.0), (0, "", 0.5), (0x70, "F1", 1.0), (0x71, "F2", 1.0), (0x72, "F3", 1.0), (0x73, "F4", 1.0),
      (0, "", 0.25), (0x74, "F5", 1.0), (0x75, "F6", 1.0), (0x76, "F7", 1.0), (0x77, "F8", 1.0), (0, "", 0.25),
      (0x78, "F9", 1.0), (0x79, "F10", 1.0), (0x7A, "F11", 1.0), (0x7B, "F12", 1.0)],
    &[(0xC0, "`", 1.0), (b'1', "1", 1.0), (b'2', "2", 1.0), (b'3', "3", 1.0), (b'4', "4", 1.0), (b'5', "5", 1.0),
      (b'6', "6", 1.0), (b'7', "7", 1.0), (b'8', "8", 1.0), (b'9', "9", 1.0), (b'0', "0", 1.0), (0xBD, "-", 1.0),
      (0xBB, "=", 1.0), (0x08, "Back", 2.0), (0, "", 0.25), (0x2D, "Ins", 1.0), (0x24, "Home", 1.0), (0x21, "PgUp", 1.0)],
    &[(0x09, "Tab", 1.5), (b'Q', "Q", 1.0), (b'W', "W", 1.0), (b'E', "E", 1.0), (b'R', "R", 1.0), (b'T', "T", 1.0),
      (b'Y', "Y", 1.0), (b'U', "U", 1.0), (b'I', "I", 1.0), (b'O', "O", 1.0), (b'P', "P", 1.0), (0xDB, "[", 1.0),
      (0xDD, "]", 1.0), (0xDC, "\\", 1.5), (0, "", 0.25), (0x2E, "Del", 1.0), (0x23, "End", 1.0), (0x22, "PgDn", 1.0)],
    &[(0x14, "Caps", 1.75), (b'A', "A", 1.0), (b'S', "S", 1.0), (b'D', "D", 1.0), (b'F', "F", 1.0), (b'G', "G", 1.0),
      (b'H', "H", 1.0), (b'J', "J", 1.0), (b'K', "K", 1.0), (b'L', "L", 1.0), (0xBA, ";", 1.0), (0xDE, "'", 1.0),
      (0x0D, "Enter", 2.25)],
    &[(0x10, "Shift", 2.25), (b'Z', "Z", 1.0), (b'X', "X", 1.0), (b'C', "C", 1.0), (b'V', "V", 1.0), (b'B', "B", 1.0),
      (b'N', "N", 1.0), (b'M', "M", 1.0), (0xBC, ",", 1.0), (0xBE, ".", 1.0), (0xBF, "/", 1.0), (0x10, "Shift", 2.75),
      (0, "", 1.25), (0x26, "Up", 1.0)],
    &[(0x11, "Ctrl", 1.5), (0, "", 1.25), (0x12, "Alt", 1.25), (0x20, "Space", 6.25), (0x12, "Alt", 1.25),
      (0, "", 2.25), (0x11, "Ctrl", 1.5), (0x25, "Left", 1.0), (0x28, "Down", 1.0), (0x27, "Right", 1.0)],
];
/// The mouse: `(virtual key, label, x, y, width, height)` in units.
const MOUSE: [(u8, &str, f32, f32, f32, f32); 7] = [
    (1, "Mouse1", 0.0, 0.0, 1.7, 2.2),
    (WHEEL_UP, "Wheel up", 1.8, 0.0, 1.9, 0.7),
    (4, "Mouse3", 1.8, 0.75, 1.9, 0.7),
    (WHEEL_DOWN, "Wheel dn", 1.8, 1.5, 1.9, 0.7),
    (2, "Mouse2", 3.8, 0.0, 1.7, 2.2),
    (6, "Mouse5", 0.0, 2.4, 1.7, 0.9),
    (5, "Mouse4", 0.0, 3.4, 1.7, 0.9),
];

const WIDTH: f32 = 1180.0;
const HEIGHT: f32 = 800.0;

pub(super) fn draw((width, height): (u32, u32)) -> Option<Card> {
    let model = MODEL.lock().unwrap_or_else(|e| e.into_inner()).clone()?;
    let k = (height as f32 / 1080.0)
        .min(width as f32 * 0.96 / WIDTH)
        .min(height as f32 * 0.94 / HEIGHT);
    let px = |v: f32| (v * k).round() as u32;
    let t = theme();
    let size = Size::new(WIDTH, HEIGHT);
    let mut c = Canvas::new(size, k, t.bg);
    let (ox, oy) = ((width - px(WIDTH)) / 2, (height - px(HEIGHT)) / 2);
    let mut bounds = Vec::new();
    let mut hit = |area: Rect, click: Click| {
        bounds.push((
            [
                (ox + px(area.x)) as f32 / width as f32,
                (oy + px(area.y)) as f32 / height as f32,
                (ox + px(area.right())) as f32 / width as f32,
                (oy + px(area.bottom())) as f32 / height as f32,
            ],
            Hit::Keys(click),
        ));
    };
    let hover = match hovered() {
        Some(Hit::Keys(click)) => Some(click),
        _ => None,
    };
    let regular = |size| TextStyle::new(Face::Regular, size);
    let strong = |size| TextStyle::new(Face::SemiBold, size);
    let write = |c: &mut Canvas, x: f32, y: f32, room: f32, label: &str, style: TextStyle, colour: Rgb| {
        let label = fit(label, style, room.max(0.0));
        c.text(Point::new(x, baseline(y, style)), &label, style, colour);
        measure(&label, style)
    };
    let button = |c: &mut Canvas, area: Rect, label: &str, style: TextStyle, fill: Rgb, ink: Rgb, edge: Rgb| {
        c.rounded(area, 7.0, fill);
        c.outline(area, 7.0, 1.0, edge);
        let label = fit(label, style, area.width - 6.0);
        let x = area.x + (area.width - measure(&label, style)) / 2.0;
        c.text(Point::new(x, baseline(area.y + area.height / 2.0, style)), &label, style, ink);
    };

    // The title, the mode switch and the way out.
    write(&mut c, 24.0, 30.0, 420.0, "Keyboard and mouse: native (preview)", TextStyle::new(Face::Heading, 20.0), t.fg);
    let mode = Rect::new(760.0, 15.0, 260.0, 30.0);
    let label = if model.native { "Native mode: on" } else { "Native mode: off (Classic)" };
    let fill = if model.native { t.accent } else { t.panel };
    button(&mut c, mode, label, strong(13.0), fill, if model.native { t.on_accent } else { t.fg }, t.line_strong);
    hit(mode, Click::Mode);
    let close = Rect::new(1032.0, 15.0, 124.0, 30.0);
    button(&mut c, close, "Back (Esc)", strong(13.0), t.panel, t.fg, t.line_strong);
    hit(close, Click::Close);

    // Context tabs, search and test.
    let mut x = 24.0;
    for (i, name) in model.tabs.iter().enumerate() {
        let area = Rect::new(x, 58.0, measure(name, strong(13.0)) + 26.0, 30.0);
        let on = i == model.tab;
        let fill = if on { t.accent } else if hover == Some(Click::Tab(i as u8)) { t.hover } else { t.surface };
        button(&mut c, area, name, strong(13.0), fill, if on { t.on_accent } else { t.muted }, t.line);
        hit(area, Click::Tab(i as u8));
        x = area.right() + 6.0;
    }
    let search = Rect::new(24.0, 98.0, 360.0, 30.0);
    let text = if model.searching || !model.search.is_empty() {
        format!("Search: {}{}", model.search, if model.searching { "_" } else { "" })
    } else {
        "Search actions".to_owned()
    };
    button(&mut c, search, &text, regular(13.0), t.surface, t.fg, if model.searching { t.warn } else { t.line_strong });
    hit(search, Click::Search);
    let test = Rect::new(394.0, 98.0, 170.0, 30.0);
    let label = if model.testing { "Stop test (Esc)" } else { "Test inputs" };
    button(&mut c, test, label, strong(13.0), if model.testing { t.warn } else { t.panel },
        if model.testing { t.bg } else { t.fg }, t.line_strong);
    hit(test, Click::Test);
    let reset = Rect::new(986.0, 98.0, 170.0, 30.0);
    button(&mut c, reset, "Reset this tab", strong(13.0), t.panel, t.fg, t.line_strong);
    hit(reset, Click::ResetTab);
    let shown = format!("{}-{} of {}", (model.top + 1).min(model.total), model.top + model.lines.len(), model.total);
    write(&mut c, 580.0, 113.0, 200.0, &shown, regular(12.0), t.muted);

    // The list.
    for (i, line) in model.lines.iter().take(VISIBLE).enumerate() {
        let top = 138.0 + 26.0 * i as f32;
        let mid = top + 12.0;
        let selected = model.selected.0 == i;
        c.rounded(Rect::new(24.0, top, WIDTH - 48.0, 24.0), 6.0, if selected { t.hover } else { t.surface });
        write(&mut c, 36.0, mid, 470.0, &line.label, strong(13.0), if line.changed { t.accent } else { t.fg });
        for slot in 0..2 {
            let area = Rect::new(520.0 + 220.0 * slot as f32, top + 1.0, 210.0, 22.0);
            let chosen = selected && model.selected.1 == slot;
            let edge = if chosen && model.capturing {
                t.warn
            } else if chosen {
                t.accent
            } else {
                t.line_strong
            };
            let label = if chosen && model.capturing { "Press a key or button" } else { line.keys[slot].as_str() };
            let ink = if line.conflict[slot] { t.warn } else { t.fg };
            button(&mut c, area, label, strong(12.0), t.bg, ink, edge);
            hit(area, Click::Slot(i as u8, slot as u8));
        }
        let area = Rect::new(970.0, top + 1.0, 80.0, 22.0);
        if line.changed {
            button(&mut c, area, "Reset", regular(12.0), t.panel, t.fg, t.line);
            hit(area, Click::Reset(i as u8));
        }
        if line.conflict[0] || line.conflict[1] {
            write(&mut c, 1062.0, mid, 90.0, "conflict", strong(11.0), t.warn);
        }
    }

    // The keyboard and mouse. Accent: bound here; amber: a conflict; white: held.
    let unit = 38.0;
    let key = |c: &mut Canvas, area: Rect, vk: u8, label: &str, style: TextStyle| {
        let mark = model.marks.iter().copied().find(|m| m.vk == vk).unwrap_or_default();
        let fill = if mark.down {
            t.fg
        } else if mark.conflict {
            t.warn
        } else if mark.bound {
            t.accent
        } else {
            t.surface
        };
        let ink = if mark.down || mark.conflict { t.bg } else if mark.bound { t.on_accent } else { t.muted };
        let edge = if model.pinned == vk || hover == Some(Click::Key(vk)) { t.fg } else { t.line_strong };
        button(c, area, label, style, fill, ink, edge);
    };
    let base = 138.0 + 26.0 * VISIBLE as f32 + 14.0;
    for (n, row) in KEYBOARD.iter().enumerate() {
        let mut x = 24.0;
        for &(vk, label, wide) in *row {
            if vk != 0 {
                let area = Rect::new(x, base + n as f32 * 32.0, wide * unit - 3.0, 29.0);
                key(&mut c, area, vk, label, strong(11.0));
                hit(area, Click::Key(vk));
            }
            x += wide * unit;
        }
    }
    for &(vk, label, mx, my, w, h) in &MOUSE {
        let area = Rect::new(940.0 + mx * unit, base + my * 36.0, w * unit - 3.0, h * 36.0 - 3.0);
        key(&mut c, area, vk, label, strong(11.0));
        hit(area, Click::Key(vk));
    }

    // Below: what the hovered key does, the test view, or the note.
    let foot = base + 6.0 * 32.0 + 8.0;
    let lines: Vec<String> = if model.testing {
        if model.tested.is_empty() {
            vec!["Test view: press keys and buttons. Nothing reaches the game.".to_owned()]
        } else {
            model.tested.clone()
        }
    } else if let Some(Click::Key(vk)) = hover {
        let used: Vec<&str> = model.actions.iter().filter(|(k, _)| *k == vk).map(|(_, a)| a.as_str()).collect();
        vec![if used.is_empty() { "Not used in this tab.".to_owned() } else { used.join(",  ") }]
    } else {
        vec![model.note.clone()]
    };
    for (i, line) in lines.iter().take(3).enumerate() {
        write(&mut c, 24.0, foot + 10.0 + 17.0 * i as f32, WIDTH - 48.0, line, regular(13.0), t.fg);
    }
    write(&mut c, 24.0, HEIGHT - 14.0, WIDTH - 48.0,
        "Up/Down select   Left/Right slot   Enter rebind   Delete clear   Q/E tabs   Esc back",
        regular(12.0), t.muted);
    publish(bounds);
    Some(finish(c, size, k, 14.0, 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With `OMEGA_HUD_PREVIEW=<folder>` set, the editor is written there as a PPM picture.
    #[test]
    fn the_editor_draws_within_a_1080p_output() {
        set(Some(Model {
            tabs: ["On foot", "Driving", "Aircraft", "Phone"].map(str::to_owned).to_vec(),
            native: true,
            lines: (0..VISIBLE)
                .map(|i| Line { label: format!("Action {i}"), keys: ["Space".into(), "none".into()], conflict: [i == 2, false], changed: i == 2 })
                .collect(),
            total: 30,
            marks: vec![Mark { vk: b'W', bound: true, ..Mark::default() }, Mark { vk: 1, bound: true, ..Mark::default() }],
            note: "A note.".into(),
            ..Model::default()
        }));
        let card = draw((1920, 1080)).expect("a card");
        assert!(card.picture.width <= 1920 && card.picture.height <= 1080);
        if let Some(folder) = std::env::var_os("OMEGA_HUD_PREVIEW") {
            let mut out = format!("P6 {} {} 255\n", card.picture.width, card.picture.height).into_bytes();
            out.extend(card.picture.pixels.iter().flatten());
            std::fs::write(std::path::Path::new(&folder).join("keys.ppm"), out).unwrap();
        }
        set(None);
    }
}
