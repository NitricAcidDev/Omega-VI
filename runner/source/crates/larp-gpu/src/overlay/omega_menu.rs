//! Darner's two-column settings layout, with the preview's live settings and help.
use super::omega_card::{Card, finish, theme};
use super::{Band, Panel, Tone, omega_hud, tone};
use larp_overlay::text::{Face, TextStyle, baseline, fit, measure};
use larp_overlay::{Canvas, Point, Rect, Rgb, Size};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Tab(usize), Page(bool), Row(usize), Choice(usize, bool),
    Close, SaveAndClose, Restart, Save,
}

#[derive(Default)]
struct Pointer {
    bounds: Vec<([f32; 4], Hit)>,
    down: Option<Hit>,
    pressed: bool,
    position: Option<(f32, f32)>,
    hover: Option<Hit>,
    hover_changed: bool,
    scroll: i32,
    queued: Option<Hit>,
}

static ACTIVE: AtomicBool = AtomicBool::new(false);
static POINTER: Mutex<Pointer> = Mutex::new(Pointer { bounds: Vec::new(), down: None, pressed: false, position: None, hover: None, hover_changed: false, scroll: 0, queued: None });

pub fn set_interactive(active: bool, anchor: Option<(f32, f32, bool)>) {
    let mut pointer = POINTER.lock().unwrap_or_else(|e| e.into_inner());
    if ACTIVE.swap(active, Ordering::AcqRel) != active {
        *pointer = Pointer::default();
        if active && let Some((x, y, down)) = anchor {
            pointer.position = Some((x, y));
            pointer.pressed = down;
        }
    }
}

pub fn interactive() -> bool {
    ACTIVE.load(Ordering::Acquire)
}

impl Pointer {
    fn update(&mut self, (x, y): (f32, f32), button: Option<bool>) {
        let hit = self.bounds.iter().find(|([l, t, r, b], _)| {
            x >= *l && x < *r && y >= *t && y < *b
        }).map(|&(_, hit)| hit);
        if self.position != Some((x, y)) {
            let moved = self.position.replace((x, y)).is_some();
            if (moved || button == Some(true)) && self.hover != hit {
                self.hover = hit;
                self.hover_changed = true;
            }
        }
        if let Some(down) = button && self.pressed != down {
            self.pressed = down;
            if down {
                self.down = hit;
            } else if self.down.take() == hit {
                self.queued = hit;
            }
        }
    }
}

pub fn cancel_pointer() {
    let mut p = POINTER.lock().unwrap_or_else(|e| e.into_inner());
    p.down = None;
    p.pressed = false;
    p.position = None;
    p.hover_changed |= p.hover.take().is_some();
    p.queued = None;
    p.scroll = 0;
}

pub fn clear_hover() {
    let mut p = POINTER.lock().unwrap_or_else(|e| e.into_inner());
    p.hover = None;
    p.hover_changed = false;
    p.down = None;
}

pub fn hovered() -> Option<Hit> {
    POINTER.lock().unwrap_or_else(|e| e.into_inner()).hover
}

pub fn take_hover_changed() -> bool {
    std::mem::take(&mut POINTER.lock().unwrap_or_else(|e| e.into_inner()).hover_changed)
}

pub fn pointer(x: f32, y: f32, down: Option<bool>) -> bool {
    if !interactive() { return false }
    POINTER.lock().unwrap_or_else(|e| e.into_inner()).update((x, y), down);
    true
}

#[test]
fn moving_highlights_a_row_and_one_click_queues_one_change() {
    let mut p = Pointer {
        bounds: vec![([0.1, 0.1, 0.4, 0.2], Hit::Row(0)), ([0.4, 0.1, 0.5, 0.2], Hit::Choice(0, true))],
        ..Pointer::default()
    };
    // The first poll can land inside a row even though the pointer has not moved.
    p.update((0.2, 0.15), None);
    assert!(!p.hover_changed && p.hover.is_none());
    p.update((0.21, 0.15), None);
    assert!(p.hover_changed && p.hover == Some(Hit::Row(0)));
    assert!(p.queued.is_none());
    p.update((0.45, 0.15), Some(true));
    p.update((0.45, 0.15), Some(true));
    p.update((0.45, 0.15), Some(false));
    assert!(p.queued.take() == Some(Hit::Choice(0, true)));
    p.update((0.45, 0.15), Some(false));
    assert!(p.queued.is_none());
    p.update((0.45, 0.15), Some(true));
    p.update((0.2, 0.15), Some(false));
    assert!(p.queued.is_none());
}

pub fn scroll(delta: i32) {
    if !interactive() { return; }
    let mut p = POINTER.lock().unwrap_or_else(|e| e.into_inner());
    p.scroll = (p.scroll + delta).clamp(-1200, 1200);
}

pub fn take_scroll() -> i32 {
    let mut p = POINTER.lock().unwrap_or_else(|e| e.into_inner());
    let steps = p.scroll / 120;
    p.scroll %= 120;
    steps
}

pub fn take_click() -> Option<Hit> {
    POINTER.lock().unwrap_or_else(|e| e.into_inner()).queued.take()
}

fn value_label(value: &str) -> String {
    let mut word = String::new();
    let mut result = String::new();
    let append = |output: &mut String, word: &str| {
        if let Some((head, rest)) = word.split_at_checked(1) {
            if matches!(word, "dlss" | "dlaa" | "fsr" | "taa" | "rcas" | "cas") {
                output.push_str(&word.to_ascii_uppercase());
            } else if word == "xess" {
                output.push_str("XeSS");
            } else {
                output.push_str(&head.to_ascii_uppercase());
                output.push_str(rest);
            }
        }
    };
    for ch in value.chars() {
        if ch.is_ascii_alphabetic() { word.push(ch); continue; }
        append(&mut result, &word);
        word.clear();
        result.push(ch);
    }
    append(&mut result, &word);
    if value.contains('x') && value.split_once('x').is_some_and(|(a,b)|
        !a.is_empty() && !b.is_empty() && a.bytes().chain(b.bytes()).all(|c| c.is_ascii_digit())) {
        return value.replace('x', " × ");
    }
    result
}

pub(super) fn draw(panel: &Panel, (width, height): (u32, u32)) -> Option<Card> {
    const WIDTH: f32 = 1180.0;
    const HEIGHT: f32 = 700.0;
    const CORNER: f32 = 12.0;
    let title = panel.rows.first().filter(|r| r.band == Band::Title)?;
    let heading = title.spans.first()?;
    if heading.text != "Omega Graphics" {
        return None;
    }
    let list_end = 3 + panel
        .rows
        .get(3..)?
        .iter()
        .position(|r| r.band == Band::Rule)?;
    let k = (height as f32 / 1080.0)
        .min(width as f32 * 0.96 / WIDTH)
        .min(height as f32 * 0.94 / HEIGHT);
    let px = |v: f32| (v * k).round() as u32;
    let t = theme();
    let size = Size::new(WIDTH, HEIGHT);
    let mut canvas = Canvas::new(size, k, t.bg);
    let mut bounds = Vec::new();
    let ox = (width - px(WIDTH)) / 2;
    let oy = (height - px(HEIGHT)) / 2;
    let mut hit = |(l, t, r, b), action| {
        bounds.push(([
            (ox + px(l)) as f32 / width as f32,
            (oy + px(t)) as f32 / height as f32,
            (ox + px(r)) as f32 / width as f32,
            (oy + px(b)) as f32 / height as f32,
        ], action));
    };
    let ink = |tone_of: Tone| match tone_of {
        Tone::Heading | Tone::Text | Tone::Value => t.fg,
        Tone::Dim => t.muted,
        other => Rgb(tone(other)),
    };
    // `size` in design units, the text's middle at `y`, cut to `room`.
    let text = |c: &mut Canvas,
                (x, y): (f32, f32),
                room: f32,
                label: &str,
                style: TextStyle,
                colour: Rgb,
                right: bool| {
        let label = fit(label, style, room);
        let x = if right { x - measure(&label, style) } else { x };
        c.text(Point::new(x, baseline(y, style)), &label, style, colour);
    };
    let regular = |size: f32| TextStyle::new(Face::Regular, size);
    let strong = |size: f32| TextStyle::new(Face::SemiBold, size);
    let bold = |size: f32| TextStyle::new(Face::Bold, size);
    let font = |size: f32, heavy: bool| if heavy { strong(size) } else { regular(size) };
    let brand = TextStyle::new(Face::ItalicBlack, 30.0);
    text(&mut canvas, (82.0, 44.0), 300.0, "OMEGA", brand, t.fg, false);
    let after = 82.0 + measure("OMEGA", brand) + 14.0;
    let graphics = TextStyle::new(Face::ItalicBold, 21.0);
    text(&mut canvas, (after, 46.0), 300.0, "GRAPHICS", graphics, t.muted, false);
    text(&mut canvas, (1144.0, 44.0), 280.0, "Esc closes", regular(14.0), t.muted, true);
    let hover = hovered();
    let tabs = &title.spans[1..];
    let tab_width = (WIDTH - 140.0) / tabs.len().max(1) as f32;
    for (x, label, next) in [(30.0, "Q", false), (1120.0, "E", true)] {
        canvas.rounded(Rect::new(x, 84.0, 30.0, 22.0), 5.0, t.line);
        text(&mut canvas, (x + 10.0, 95.0), 25.0, label, bold(12.5), t.fg, false);
        hit((x, 78.0, x + 30.0, 112.0), Hit::Page(next));
    }
    for (i, tab) in tabs.iter().enumerate() {
        let left = 70.0 + tab_width * i as f32;
        hit((left, 78.0, left + tab_width, 112.0), Hit::Tab(i));
        let active = tab.text.starts_with('[');
        let over = hover == Some(Hit::Tab(i));
        if active || over {
            let card = Rect::new(left + 4.0, 78.0, tab_width - 8.0, 34.0);
            canvas.rounded(card, 7.0, if active { t.accent } else { t.hover });
            if active && tab.tone == Tone::Heading {
                canvas.outline(card, 7.0, 1.7, t.fg);
            }
        }
        let label = tab.text.trim().trim_matches(['[', ']']).to_ascii_uppercase();
        let face = bold(13.0);
        let measured = measure(&label, face);
        text(
            &mut canvas,
            (left + (tab_width - measured).max(8.0) / 2.0, 95.0),
            tab_width - 8.0,
            &label,
            face,
            if active { t.on_accent } else { t.muted },
            false,
        );
    }
    canvas.fill(Rect::new(24.0, 124.0, 1132.0, 1.0), t.line);
    let mut selected = None;
    for (i, row) in panel.rows[3..list_end].iter().enumerate() {
        let top = 136.0 + 44.0 * i as f32;
        let mid = top + 22.0;
        let active = row.band == Band::Selected;
        let adjustable = row.spans.get(2).is_some_and(|kind| {
            kind.tone != Tone::Fixed && !matches!(kind.text.as_str(), "rebind" | "action" | "listening")
        });
        if !row.spans.is_empty() {
            hit((24.0, top, if adjustable { 700.0 } else { 760.0 }, top + 43.0), Hit::Row(i));
            if adjustable {
                hit((700.0, top, 730.0, top + 43.0), Hit::Choice(i, false));
                hit((730.0, top, 760.0, top + 43.0), Hit::Choice(i, true));
            }
        }
        if active {
            canvas.rounded(Rect::new(24.0, top, 736.0, 43.0), 6.0, t.surface);
            canvas.rounded(Rect::new(24.0, top + 8.0, 3.0, 27.0), 1.5, t.accent);
            selected = row.spans.first();
        }
        if let Some(label) = row.spans.first() {
            let colour = if active { t.fg } else { t.muted };
            text(&mut canvas, (40.0, mid), 336.0, &label.text, font(16.0, active), colour, false);
        }
        if let Some(value) = row.spans.get(1) {
            let label = value_label(&value.text);
            text(&mut canvas, (687.0, mid), 300.0, &label, strong(15.5), ink(value.tone), true);
            if adjustable {
                for (left, next) in [(700.0, false), (730.0, true)] {
                    let fill = if hover == Some(Hit::Choice(i, next)) { t.line_strong } else { t.line };
                    canvas.rounded(Rect::new(left + 2.0, top + 7.0, 26.0, 29.0), 5.0, fill);
                    // A chevron pointing the way the choice moves.
                    let (back, tip) = if next { (left + 13.0, left + 18.0) } else { (left + 17.0, left + 12.0) };
                    let points = [Point::new(back, mid - 6.0), Point::new(tip, mid), Point::new(back, mid + 6.0)];
                    canvas.line(&points, 1.8, t.fg);
                }
            }
        }
        canvas.fill(Rect::new(24.0, top + 43.0, 736.0, 1.0), t.line);
    }
    canvas.fill(Rect::new(767.0, 136.0, 1.0, 396.0), t.line);
    if let Some(label) = selected {
        text(&mut canvas, (800.0, 155.0), 344.0, &label.text, bold(20.0), t.fg, false);
        canvas.fill(Rect::new(800.0, 176.0, 344.0, 1.0), t.accent);
    }
    let footer = panel.rows[list_end + 1..]
        .iter()
        .position(|r| r.band == Band::Rule)
        .map_or(panel.rows.len(), |i| list_end + 1 + i);
    let mut y = 201.0;
    for span in panel.rows[list_end + 1..footer]
        .iter()
        .flat_map(|row| &row.spans)
    {
        if span.text.is_empty() {
            continue;
        }
        text(&mut canvas, (800.0, y), 344.0, &span.text, regular(14.5), ink(span.tone), false);
        y += 24.0;
    }
    canvas.fill(Rect::new(24.0, 652.0, 1132.0, 1.0), t.line);
    let restart = std::env::var_os("OMEGA_PREVIEW_RESTART_REQUEST").is_some();
    for (left, right, title, action, colour) in [
        (32.0, 100.0, "Close", Hit::Close, t.fg),
        (112.0, 290.0, "Save And Close Game", Hit::SaveAndClose, t.accent),
        (302.0, 482.0, "Save And Restart Now", Hit::Restart, t.accent),
        (494.0, 658.0, "Save For Next Start", Hit::Save, t.ok),
    ] {
        if action == Hit::Restart && !restart { continue; }
        let hot = hover == Some(action);
        let button = Rect::new(left, 549.0, right - left, 35.0);
        canvas.rounded(button, 8.0, if hot { t.accent } else { t.panel });
        if !hot {
            canvas.outline(button, 8.0, 1.0, t.line_strong);
        }
        let label = if hot { t.on_accent } else { colour };
        text(&mut canvas, (left + 14.0, 567.0), right - left - 19.0, title, strong(13.0), label, false);
        hit((left, 549.0, right, 584.0), action);
    }
    if let Some(hints) = panel.rows.last().and_then(|r| r.spans.first()) {
        text(&mut canvas, (36.0, 611.0), 1110.0, &hints.text, regular(13.0), t.muted, false);
    }
    if let Some(playtime) = panel
        .rows
        .get(footer + 1)
        .and_then(|r| r.spans.first())
        .filter(|span| span.text.starts_with("PLAY TIME"))
    {
        text(&mut canvas, (36.0, 675.0), 650.0, &playtime.text, regular(13.0), t.warn, false);
    }
    if let Ok(version) = std::env::var("OMEGA_RUNNER_VERSION") {
        text(&mut canvas, (1144.0, 675.0), 430.0, &format!("Omega v{version}"), strong(13.0), t.muted, true);
    }
    if ACTIVE.load(Ordering::Acquire) {
        POINTER.lock().unwrap_or_else(|e| e.into_inner()).bounds = bounds;
    }
    let mut card = finish(canvas, size, k, CORNER, 0);
    omega_hud::mark(&mut card.picture, px(32.0), px(22.0), px(42.0));
    Some(card)
}
