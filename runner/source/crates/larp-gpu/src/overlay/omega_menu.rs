//! Darner's two-column settings layout, with the preview's live settings and help.
use super::start_font::{Canvas, Face, Rgb, border, theme, ui_scale};
use super::{Band, Panel, Picture, tone};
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

pub(super) fn draw(panel: &Panel, (width, height): (u32, u32)) -> Option<Picture> {
    const WIDTH: f32 = 1180.0;
    const HEIGHT: f32 = 700.0;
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
    let font = |size: f32, bold| Face::ui(px(size).max(8), bold);
    let mut canvas = Canvas::new(px(WIDTH), px(HEIGHT))?;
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
    let shade = |canvas: &mut Canvas, (l, t, r, b): (f32, f32, f32, f32), left, right| {
        canvas.shade((l * k, t * k, r * k, b * k), left, right, 1.0, 1.0);
    };
    let text = |c: &mut Canvas,
                (x, y): (f32, f32),
                room: f32,
                label: &str,
                face: Face,
                color: Rgb,
                right: bool| {
        let label = c.fitted(label, face, px(room) as i32);
        c.text_mid(px(x) as i32, px(y) as i32, label, face, color, right);
    };
    shade(
        &mut canvas,
        (0.0, 0.0, WIDTH, HEIGHT),
        theme::BG,
        (32, 24, 49),
    );
    canvas.stroke_border(border(ui_scale(height)), px(HEIGHT), theme::BORDER);
    canvas.top_gradient_bar(px(WIDTH), px(4.0).max(1), theme::PINK, theme::CYAN);
    text(
        &mut canvas,
        (36.0, 44.0),
        750.0,
        &heading.text,
        font(32.0, true),
        theme::TEXT,
        false,
    );
    text(
        &mut canvas,
        (1144.0, 44.0),
        280.0,
        "Esc closes",
        font(15.0, false),
        theme::MUTED,
        true,
    );
    let hover = hovered();
    let tabs = &title.spans[1..];
    let tab_width = (WIDTH - 140.0) / tabs.len().max(1) as f32;
    for (x, label, next) in [(30.0, "Q", false), (1120.0, "E", true)] {
        canvas.round_rect((x*k, 84.0*k, (x+30.0)*k, 106.0*k), 5.0*k, theme::LABEL, theme::LABEL, 1.0, None);
        text(&mut canvas, (x + 11.0, 95.0), 25.0, label, font(13.0, true), theme::BG, false);
        hit((x, 78.0, x + 30.0, 112.0), Hit::Page(next));
    }
    for (i, tab) in tabs.iter().enumerate() {
        let left = 70.0 + tab_width * i as f32;
        hit((left, 78.0, left + tab_width, 112.0), Hit::Tab(i));
        let active = tab.text.starts_with('[');
        let over = hover == Some(Hit::Tab(i));
        if active || over {
            canvas.round_rect(
                (
                    (left + 4.0) * k,
                    78.0 * k,
                    (left + tab_width - 4.0) * k,
                    112.0 * k,
                ),
                7.0 * k,
                if active { theme::PINK } else { (62, 43, 80) },
                if active { theme::CYAN } else { (37, 51, 73) },
                1.0,
                None,
            );
            if active && tab.tone == super::Tone::Heading {
                let border = (255, 255, 255);
                canvas.round_rect(((left + 4.0) * k, 78.0 * k,
                    (left + tab_width - 4.0) * k, 112.0 * k),
                    7.0 * k, border, border, 1.0, Some((1.7 * k).max(1.0)));
            }
        }
        let label = tab
            .text
            .trim()
            .trim_matches(['[', ']'])
            .to_ascii_uppercase();
        let face = font(15.0, true);
        let measured = canvas.text_width(&label, face).max(0) as f32 / k;
        text(
            &mut canvas,
            (left + (tab_width - measured) / 2.0, 95.0),
            tab_width - 8.0,
            &label,
            face,
            if active { theme::BG } else { theme::LABEL },
            false,
        );
    }
    shade(
        &mut canvas,
        (24.0, 124.0, 1156.0, 125.0),
        theme::PINK,
        theme::CYAN,
    );
    let mut selected = None;
    for (i, row) in panel.rows[3..list_end].iter().enumerate() {
        let top = 136.0 + 44.0 * i as f32;
        let mid = top + 22.0;
        let active = row.band == Band::Selected;
        let adjustable = row.spans.get(2).is_some_and(|kind| {
            kind.tone != super::Tone::Fixed && !matches!(kind.text.as_str(), "rebind" | "action" | "listening")
        });
        if !row.spans.is_empty() {
            hit((24.0, top, if adjustable { 700.0 } else { 760.0 }, top + 43.0), Hit::Row(i));
            if adjustable {
                hit((700.0, top, 730.0, top + 43.0), Hit::Choice(i, false));
                hit((730.0, top, 760.0, top + 43.0), Hit::Choice(i, true));
            }
        }
        if active {
            shade(
                &mut canvas,
                (24.0, top, 760.0, top + 43.0),
                (120, 53, 93),
                (27, 34, 57),
            );
            shade(
                &mut canvas,
                (24.0, top, 28.0, top + 43.0),
                theme::PINK,
                theme::PINK,
            );
            selected = row.spans.first();
        }
        if let Some(label) = row.spans.first() {
            text(
                &mut canvas,
                (40.0, mid),
                336.0,
                &label.text,
                font(19.0, active),
                theme::TEXT,
                false,
            );
        }
        if let Some(value) = row.spans.get(1) {
            text(
                &mut canvas,
                (687.0, mid),
                300.0,
                &value_label(&value.text),
                font(18.0, active),
                tone(value.tone).into(),
                true,
            );
            if adjustable {
                for (left, arrow, next) in [(700.0, "‹", false), (730.0, "›", true)] {
                    let hot = hover == Some(Hit::Choice(i, next));
                    let fill = if hot { (73, 63, 105) } else { (38, 33, 57) };
                    canvas.round_rect(((left + 2.0)*k, (top + 7.0)*k, (left + 28.0)*k, (top + 36.0)*k),
                        5.0*k, fill, fill, 1.0, None);
                    text(&mut canvas, (left + 10.0, mid), 18.0, arrow, font(20.0, true), theme::CYAN, false);
                }
            }
        }
        shade(
            &mut canvas,
            (24.0, top + 43.0, 760.0, top + 44.0),
            theme::BORDER,
            theme::BORDER,
        );
    }
    shade(
        &mut canvas,
        (767.0, 136.0, 768.0, 532.0),
        theme::BORDER,
        theme::BORDER,
    );
    if let Some(label) = selected {
        text(
            &mut canvas,
            (800.0, 155.0),
            344.0,
            &label.text,
            font(23.0, true),
            theme::TEXT,
            false,
        );
    }
    if selected.is_some() {
        shade(
            &mut canvas,
            (800.0, 176.0, 1144.0, 177.0),
            theme::PINK,
            theme::CYAN,
        );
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
        text(
            &mut canvas,
            (800.0, y),
            344.0,
            &span.text,
            font(16.0, false),
            tone(span.tone).into(),
            false,
        );
        y += 24.0;
    }
    shade(
        &mut canvas,
        (24.0, 652.0, 1156.0, 653.0),
        theme::BORDER,
        theme::BORDER,
    );
    let restart = std::env::var_os("OMEGA_PREVIEW_RESTART_REQUEST").is_some();
    for (left, right, title, action, ink) in [
        (32.0, 100.0, "Close", Hit::Close, theme::LABEL),
        (112.0, 290.0, "Save And Close Game", Hit::SaveAndClose, theme::PINK),
        (302.0, 482.0, "Save And Restart Now", Hit::Restart, theme::PINK),
        (494.0, 658.0, "Save For Next Start", Hit::Save, theme::CYAN),
    ] {
        if action == Hit::Restart && !restart { continue; }
        let hot = hover == Some(action);
        let outline = (!hot).then_some(k.max(1.0));
        canvas.round_rect((left*k, 549.0*k, right*k, 584.0*k), 17.0*k, ink, ink, 1.0, outline);
        let label = if hot { theme::BG } else { ink };
        text(&mut canvas, (left + 16.0, 567.0), right - left - 21.0, title, font(14.0, true), label, false);
        hit((left, 549.0, right, 584.0), action);
    }
    if let Some(hints) = panel.rows.last().and_then(|r| r.spans.first()) {
        text(&mut canvas, (36.0, 611.0), 1110.0, &hints.text, font(14.0, false), theme::MUTED, false);
    }
    if let Some(playtime) = panel
        .rows
        .get(footer + 1)
        .and_then(|r| r.spans.first())
        .filter(|span| span.text.starts_with("PLAY TIME"))
    {
        text(
            &mut canvas,
            (36.0, 675.0),
            650.0,
            &playtime.text,
            font(14.0, false),
            theme::AMBER,
            false,
        );
    }
    if let Ok(version) = std::env::var("OMEGA_RUNNER_VERSION") {
        text(
            &mut canvas,
            (1144.0, 675.0),
            430.0,
            &format!("Omega v{version}"),
            font(14.0, true),
            theme::MUTED,
            true,
        );
    }
    if ACTIVE.load(Ordering::Acquire) {
        POINTER.lock().unwrap_or_else(|e| e.into_inner()).bounds = bounds;
    }
    Some(Picture {
        width: px(WIDTH),
        height: px(HEIGHT),
        pixels: canvas
            .pixels()
            .chunks_exact(4)
            .map(|pixel| [pixel[2], pixel[1], pixel[0]])
            .collect(),
    })
}
