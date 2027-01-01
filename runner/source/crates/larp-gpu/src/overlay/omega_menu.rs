//! Darner's two-column settings layout, with the preview's live settings and help.
use super::omega_card::{Card, finish, theme};
use super::{Band, Panel, Tone, omega_hud, tone};
use larp_overlay::text::{Face, TextStyle, baseline, fit, measure, wrap};
use larp_overlay::{Canvas, Point, Rect, Rgb, Size};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Tab(usize), Page(bool), Row(usize), Choice(usize, bool),
    Close, SaveAndClose, Restart, Save,
    /// A theme swatch in the header.
    Theme(usize),
    /// The native keys editor's own targets.
    Keys(super::kbm_editor::Click),
}

/// The keys editor's targets, while the menu takes the pointer.
pub(super) fn publish(bounds: Vec<([f32; 4], Hit)>) {
    if ACTIVE.load(Ordering::Acquire) {
        POINTER.lock().unwrap_or_else(|e| e.into_inner()).bounds = bounds;
    }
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

/// The slider as last drawn, in fractions of the output, and its grid columns.
#[derive(Clone, Copy)]
struct Track {
    track: [f32; 4],
    reset: [f32; 4],
    start: u16,
    end: u16,
}

static TRACK: Mutex<Option<Track>> = Mutex::new(None);

impl Track {
    /// The pointer as the grid column the menu's slider reads.
    fn column(&self, [x, y]: [f32; 2], dragging: bool) -> Option<f32> {
        let inside = |[l, t, r, b]: [f32; 4]| x >= l && x < r && y >= t && y < b;
        if !dragging && inside(self.reset) {
            // The reset button stands three columns past the track's end.
            return Some(f32::from(self.end) + 4.0);
        }
        (dragging || inside(self.track)).then(|| {
            let along = (x - self.track[0]) / (self.track[2] - self.track[0]);
            f32::from(self.start) + along.clamp(0.0, 1.0) * f32::from(self.end - self.start)
        })
    }
}

/// `None` for a panel that is not this menu's; else the column, if on the slider.
pub(super) fn slider_column(panel: &Panel, cursor: [f32; 2], dragging: bool) -> Option<Option<f32>> {
    is_menu(panel).then(|| {
        let track = *TRACK.lock().unwrap_or_else(|e| e.into_inner());
        track.and_then(|track| track.column(cursor, dragging))
    })
}

fn is_menu(panel: &Panel) -> bool {
    panel.rows.first().is_some_and(|row| {
        row.band == Band::Title
            && row.spans.first().is_some_and(|span| span.text == "Omega Graphics" || span.text == super::kbm_editor::TITLE)
    })
}

static ACTIVE: AtomicBool = AtomicBool::new(false);
static POINTER: Mutex<Pointer> = Mutex::new(Pointer { bounds: Vec::new(), down: None, pressed: false, position: None, hover: None, hover_changed: false, scroll: 0, queued: None });

pub fn set_interactive(active: bool, anchor: Option<(f32, f32, bool)>) {
    let mut pointer = POINTER.lock().unwrap_or_else(|e| e.into_inner());
    if ACTIVE.swap(active, Ordering::AcqRel) != active {
        *pointer = Pointer::default();
        if active {
            super::omega_theme::reload();
        }
        if active && let Some((x, y, down)) = anchor {
            pointer.position = Some((x, y));
            pointer.pressed = down;
        }
    }
}

/// Picks the theme of a clicked header swatch.
pub fn pick_theme(index: usize) {
    super::omega_theme::pick(index);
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

/// Whether a value is drawn as a switch: on or off, and nothing else to choose.
fn is_switch(shown: &str, tone: Tone) -> bool {
    tone != Tone::Choice && (shown.eq_ignore_ascii_case("on") || shown.eq_ignore_ascii_case("off"))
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
    if let Some(times) = value.strip_suffix('x')
        && !times.is_empty()
        && times.bytes().all(|c| c.is_ascii_digit())
    {
        return format!("{times}×");
    }
    if value.contains('x') && value.split_once('x').is_some_and(|(a,b)|
        !a.is_empty() && !b.is_empty() && a.bytes().chain(b.bytes()).all(|c| c.is_ascii_digit())) {
        return value.replace('x', " × ");
    }
    result
}

/// The launcher's settings groups, over the menu's pages by index.
const GROUPS: [(&str, &[usize]); 5] = [
    ("Quality", &[0, 1, 2, 3, 4, 5, 6]), ("Game", &[7]), ("Controls & HUD", &[8, 9, 10]),
    ("System", &[11, 12]), ("Advanced", &[13]),
];
/// The most theme swatches the header has room for.
const SWATCHES: usize = 14;
/// Rows of the list, and of the panel before it.
const LIST_AT: usize = 3;
/// The description and effect rows after the list's rule.
const ABOUT_ROWS: usize = 5;
const EFFECT_ROWS: usize = 4;

/// The menu, laid out as the launcher's settings are: the groups, their pages,
/// and one list with each row's description under its name.
pub(super) fn draw(panel: &Panel, (width, height): (u32, u32)) -> Option<Card> {
    const WIDTH: f32 = 1180.0;
    const HEIGHT: f32 = 826.0;
    const CORNER: f32 = 14.0;
    const ROW: f32 = 56.0;
    const FIRST: f32 = 194.0;
    /// The top bar's height, where the groups' line runs, and where the bottom bar starts.
    const BAR: f32 = 62.0;
    const TABS_LINE: f32 = 104.0;
    const FOOT: f32 = 738.0;
    if !is_menu(panel) {
        return None;
    }
    if panel.rows.first()?.spans.first()?.text == super::kbm_editor::TITLE {
        return super::kbm_editor::draw((width, height));
    }
    let title = panel.rows.first()?;
    let list_end = LIST_AT
        + panel.rows.get(LIST_AT..)?.iter().position(|r| r.band == Band::Rule)?;
    let k = (height as f32 / 1080.0)
        .min(width as f32 * 0.96 / WIDTH)
        .min(height as f32 * 0.94 / HEIGHT);
    let px = |v: f32| (v * k).round() as u32;
    let t = theme();
    let size = Size::new(WIDTH, HEIGHT);
    let mut c = Canvas::new(size, k, t.bg);
    let (ox, oy) = ((width - px(WIDTH)) / 2, (height - px(HEIGHT)) / 2);
    let on_output = |[l, top, r, b]: [f32; 4]| {
        [
            (ox + px(l)) as f32 / width as f32,
            (oy + px(top)) as f32 / height as f32,
            (ox + px(r)) as f32 / width as f32,
            (oy + px(b)) as f32 / height as f32,
        ]
    };
    let mut bounds = Vec::new();
    let mut hit = |l: f32, top: f32, r: f32, b: f32, action: Hit| bounds.push((on_output([l, top, r, b]), action));
    let hover = hovered();

    let regular = |size| TextStyle::new(Face::Regular, size);
    let strong = |size| TextStyle::new(Face::SemiBold, size);
    let bold = |size| TextStyle::new(Face::Bold, size);
    // Text with its middle at `y`, cut to `room`, from `x` or ending there.
    let write = |c: &mut Canvas, x: f32, y: f32, room: f32, label: &str, style: TextStyle, colour: Rgb, right: bool| {
        let label = fit(label, style, room.max(0.0));
        let wide = measure(&label, style);
        c.text(Point::new(if right { x - wide } else { x }, baseline(y, style)), &label, style, colour);
        wide
    };
    let centred = |c: &mut Canvas, area: Rect, label: &str, style: TextStyle, colour: Rgb| {
        let label = fit(label, style, area.width - 8.0);
        let x = area.x + (area.width - measure(&label, style)) / 2.0;
        c.text(Point::new(x, baseline(area.y + area.height / 2.0, style)), &label, style, colour);
    };

    // The launcher's background: two soft lights, and a darker bar above and below.
    let (themes, chosen) = super::omega_theme::choices();
    if let Some(theme) = themes.get(chosen) {
        c.glow(Point::new(WIDTH - 140.0, BAR), 560.0, theme.glows[0], 0.55);
        c.glow(Point::new(120.0, FOOT), 520.0, theme.glows[1], 0.35);
    }
    let bar = t.bg.mix(Rgb([0; 3]), 0.25);
    c.fill(Rect::new(0.0, 0.0, WIDTH, BAR), bar);
    c.fill(Rect::new(0.0, BAR - 1.0, WIDTH, 1.0), t.line);
    c.fill(Rect::new(0.0, FOOT, WIDTH, HEIGHT - FOOT), bar);
    c.fill(Rect::new(0.0, FOOT, WIDTH, 1.0), t.line);

    // The top bar: the mark and name, the themes. Under it the groups as the
    // launcher's underlined tabs.
    let brand = TextStyle::new(Face::Heading, 22.0);
    let mut x = 66.0 + write(&mut c, 66.0, 31.0, 200.0, "Omega ", brand, t.fg, false);
    x += write(&mut c, x, 31.0, 80.0, "VI", brand, t.accent, false);
    let brand_end = x;

    let tabs = &title.spans[1..];
    let page = tabs.iter().position(|tab| tab.text.starts_with('[')).unwrap_or(0);
    let tabs_focused = tabs.get(page).is_some_and(|tab| tab.tone == Tone::Heading);
    let shown = GROUPS.iter().position(|(_, pages)| pages.contains(&page)).unwrap_or(0);
    c.fill(Rect::new(24.0, TABS_LINE, WIDTH - 48.0, 1.0), t.line);
    let mut x = 24.0;
    for (i, (name, pages)) in GROUPS.iter().enumerate() {
        let area = Rect::new(x, BAR + 6.0, measure(name, strong(14.5)) + 28.0, TABS_LINE - BAR - 6.0);
        let colour = if i == shown || hover == Some(Hit::Tab(pages[0])) { t.fg } else { t.muted };
        centred(&mut c, area, name, strong(14.5), colour);
        if i == shown {
            c.rounded(Rect::new(area.x + 4.0, TABS_LINE - 2.0, area.width - 8.0, 3.0), 1.5, t.accent);
        } else {
            hit(area.x, area.y, area.right(), area.bottom(), Hit::Tab(pages[0]));
        }
        x = area.right() + 6.0;
    }

    let closes = write(&mut c, WIDTH - 24.0, 31.0, 200.0, "Esc closes", regular(13.0), t.muted, true);
    // The launcher's own two-colour swatches.
    let shown_themes = themes.len().min(SWATCHES);
    let first = WIDTH - 24.0 - closes - 22.0 - 30.0 * shown_themes as f32;
    for (i, theme) in themes.iter().take(shown_themes).enumerate() {
        let centre = Point::new(first + 30.0 * i as f32 + 15.0, 31.0);
        if i == chosen {
            c.circle(centre, 13.5, t.fg);
            c.circle(centre, 11.5, bar);
        } else {
            c.circle(centre, 10.5, if hover == Some(Hit::Theme(i)) { t.fg } else { t.line_strong });
        }
        c.circle(centre, 9.5, theme.swatch[0]);
        // The lower right half, under a line from corner to corner.
        let half: Vec<Point> = (0..=16)
            .map(|step| {
                let angle = (-45.0 + 180.0 * step as f32 / 16.0).to_radians();
                Point::new(centre.x + 9.5 * angle.cos(), centre.y + 9.5 * angle.sin())
            })
            .collect();
        c.polygon(&half, theme.swatch[1]);
        hit(centre.x - 15.0, 16.0, centre.x + 15.0, 46.0, Hit::Theme(i));
    }
    // Only where the tabs leave room.
    let label = match hover {
        Some(Hit::Theme(i)) => themes.get(i).map_or("Theme", |theme| theme.name.as_str()),
        _ => "Theme",
    };
    write(&mut c, first - 10.0, 31.0, (first - 20.0 - brand_end).max(0.0), label, regular(13.0), t.muted, true);

    // The pages of the group shown, as the launcher's pills, between Q and E.
    let key = |c: &mut Canvas, x: f32, y: f32, label: &str| {
        let area = Rect::new(x, y, 26.0, 24.0);
        c.rounded(area, 6.0, t.surface);
        c.outline(area, 6.0, 1.0, t.line_strong);
        centred(c, area, label, bold(12.0), t.muted);
    };
    key(&mut c, 24.0, 118.0, "Q");
    hit(24.0, 118.0, 50.0, 142.0, Hit::Page(false));
    let mut x = 62.0;
    for &index in GROUPS[shown].1 {
        let Some(tab) = tabs.get(index) else { continue };
        let name = tab.text.trim().trim_matches(['[', ']']);
        let area = Rect::new(x, 114.0, measure(name, strong(13.0)) + 30.0, 32.0);
        let active = index == page;
        if active {
            c.rounded(area, 16.0, t.accent);
            if tabs_focused {
                c.outline(area, 16.0, 2.0, t.fg);
            }
        } else if hover == Some(Hit::Tab(index)) {
            c.rounded(area, 16.0, t.hover);
        }
        centred(&mut c, area, name, strong(13.0), if active { t.on_accent } else { t.muted });
        hit(area.x, area.y, area.right(), area.bottom(), Hit::Tab(index));
        x = area.right() + 6.0;
    }
    key(&mut c, x + 6.0, 118.0, "E");
    hit(x + 6.0, 118.0, x + 32.0, 142.0, Hit::Page(true));

    // The page's card, headed as the launcher's sections are.
    let card = Rect::new(24.0, 154.0, WIDTH - 48.0, FIRST - 154.0 + 9.0 * ROW + 6.0);
    c.rounded(card, 14.0, t.panel);
    c.outline(card, 14.0, 1.0, t.line);
    if let Some(head) = panel.rows.get(1) {
        if let Some(span) = head.spans.first() {
            write(&mut c, 44.0, 174.0, 700.0, &span.text, bold(16.0), t.fg, false);
        }
        if let Some(span) = head.spans.get(1) {
            write(&mut c, card.right() - 20.0, 174.0, 100.0, &span.text, regular(12.5), t.muted, true);
        }
    }
    let mut track = None;
    for (i, row) in panel.rows[LIST_AT..list_end].iter().enumerate().take(9) {
        let Some(label) = row.spans.first() else { continue };
        let top = FIRST + ROW * i as f32;
        let mid = top + ROW / 2.0;
        let slider = match row.band {
            Band::Slider { selected, start, end, mark } => Some((selected, start, end, mark)),
            _ => None,
        };
        let active = row.band == Band::Selected || slider.is_some_and(|s| s.0);
        let boxed = Rect::new(32.0, top + 2.0, card.width - 16.0, ROW - 4.0);
        c.rounded(boxed, 10.0, if active { t.hover } else { t.surface });
        c.outline(boxed, 10.0, 1.0, if active { t.accent } else { t.line });
        let help = row.spans.iter().skip(1).find(|span| span.column >= panel.columns);
        let lines = help.map_or_else(Vec::new, |span| wrap(&span.text, regular(11.5), 740.0, 2));
        let name_at = match lines.len() {
            0 => mid,
            1 => mid - 8.0,
            _ => mid - 14.0,
        };
        write(&mut c, 48.0, name_at, 560.0, &label.text, strong(14.5), t.fg, false);
        for (n, line) in lines.iter().enumerate() {
            write(&mut c, 48.0, name_at + 16.0 + 13.0 * n as f32, 740.0, line, regular(11.5), t.muted, false);
        }
        let value = row.spans.get(1);
        let kind = row.spans.get(2).filter(|span| span.column < panel.columns);
        let shown = value.map_or_else(String::new, |span| value_label(&span.text));
        let kind_text = kind.map_or("", |span| span.text.as_str());
        let top_control = mid - 15.0;
        if let Some((_, start, end, mark)) = slider {
            let bar = Rect::new(868.0, mid - 3.0, 120.0, 6.0);
            c.rounded(bar, 3.0, t.line);
            let filled = bar.width * f32::from(mark) / f32::from(u16::MAX);
            c.rounded(Rect::new(bar.x, bar.y, filled.max(6.0), bar.height), 3.0, t.accent);
            c.circle(Point::new(bar.x + filled, mid), 7.0, t.fg);
            let degrees = value.map_or("", |span| span.text.as_str());
            write(&mut c, 856.0, mid, 120.0, degrees, strong(13.0), t.fg, true);
            let reset = Rect::new(1054.0, top_control, 80.0, 30.0);
            c.rounded(reset, 10.0, t.hover);
            c.outline(reset, 10.0, 1.0, t.line);
            centred(&mut c, reset, "Reset", strong(12.5), t.fg);
            track = Some(Track {
                track: on_output([bar.x, mid - 14.0, bar.right(), mid + 14.0]),
                reset: on_output([reset.x, reset.y, reset.right(), reset.bottom()]),
                start,
                end,
            });
            hit(32.0, top, 720.0, top + ROW, Hit::Row(i));
            continue;
        }
        let fixed = kind.is_some_and(|span| span.tone == Tone::Fixed);
        let adjustable = !fixed && !matches!(kind_text, "" | "rebind" | "action" | "listening");
        let switch = adjustable && is_switch(&shown, value.map_or(Tone::Value, |span| span.tone));
        if kind_text == "next start" {
            let tag_end = if switch { 1076.0 } else { 858.0 };
            write(&mut c, tag_end, mid, 90.0, "next start", strong(11.0), t.warn, true);
        }
        if switch {
            let on = shown.eq_ignore_ascii_case("on");
            let area = Rect::new(1090.0, mid - 12.0, 44.0, 24.0);
            c.rounded(area, 12.0, if on { t.panel.mix(t.accent, 0.26) } else { t.bg });
            c.outline(area, 12.0, 1.0, if on { t.panel.mix(t.accent, 0.6) } else { t.line });
            let knob = if on { area.right() - 12.0 } else { area.x + 12.0 };
            c.circle(Point::new(knob, mid), 8.0, if on { t.accent } else { t.muted });
        } else if fixed {
            write(&mut c, 1134.0, mid - 8.0, 260.0, &shown, strong(13.5), t.warn, true);
            write(&mut c, 1134.0, mid + 9.0, 260.0, "set by the environment", regular(11.0), t.muted, true);
        } else if value.is_some() {
            let area = Rect::new(874.0, top_control, 260.0, 30.0);
            c.rounded(area, 8.0, t.bg);
            let edge = if kind_text == "listening" { t.warn } else { t.line };
            c.outline(area, 8.0, 1.0, edge);
            let inside = Rect::new(area.x + 30.0, area.y, area.width - 60.0, area.height);
            let colour = match kind_text {
                "listening" => t.warn,
                "action" => t.accent,
                _ => t.fg,
            };
            centred(&mut c, inside, &shown, strong(13.5), colour);
            if adjustable {
                for (left, next) in [(area.x + 2.0, false), (area.right() - 30.0, true)] {
                    if hover == Some(Hit::Choice(i, next)) {
                        c.rounded(Rect::new(left, area.y + 2.0, 28.0, 26.0), 6.0, t.line);
                    }
                    // A chevron pointing the way the choice moves.
                    let (back, tip) = if next { (left + 12.0, left + 17.0) } else { (left + 16.0, left + 11.0) };
                    let points = [Point::new(back, mid - 5.0), Point::new(tip, mid), Point::new(back, mid + 5.0)];
                    c.line(&points, 1.8, t.fg);
                    hit(left, top, left + 28.0, top + ROW, Hit::Choice(i, next));
                }
            }
        }
        // A switch or a button answers a click anywhere on its row.
        let end = if adjustable && !switch { 874.0 } else { 1148.0 };
        hit(32.0, top, end, top + ROW, Hit::Row(i));
    }
    *TRACK.lock().unwrap_or_else(|e| e.into_inner()) = track;

    // What a change does, then the buttons and the notes.
    let after_list = list_end + 1;
    let notes = (after_list + ABOUT_ROWS + EFFECT_ROWS).min(panel.rows.len());
    let footer = panel.rows[notes..]
        .iter()
        .position(|r| r.band == Band::Rule)
        .map_or(panel.rows.len(), |i| notes + i);
    let joined = |rows: &[super::Row]| {
        let spans: Vec<_> = rows.iter().flat_map(|row| &row.spans).filter(|s| !s.text.is_empty()).collect();
        let tone_of = spans.first().map_or(Tone::Dim, |span| span.tone);
        (spans.iter().map(|span| span.text.as_str()).collect::<Vec<_>>().join(" "), tone_of)
    };
    let ink = |tone_of: Tone| match tone_of {
        Tone::Heading | Tone::Text | Tone::Value | Tone::Choice => t.fg,
        Tone::Dim => t.muted,
        other => Rgb(tone(other)),
    };
    let effects = (after_list + ABOUT_ROWS).min(notes);
    let (effect, effect_tone) = joined(&panel.rows[effects..notes]);
    let (note, note_tone) = joined(&panel.rows[notes..footer]);
    let below = card.bottom() + 17.0;
    let wide = write(&mut c, 28.0, below, 640.0, &effect, regular(12.5), ink(effect_tone), false);
    write(&mut c, WIDTH - 28.0, below, WIDTH - 76.0 - wide, &note, regular(12.5), ink(note_tone), true);

    // The bottom bar, as the launcher's: notes on the left, buttons on the right
    // with leaving the game filled like its launch button.
    let restart = std::env::var_os("OMEGA_PREVIEW_RESTART_REQUEST").is_some();
    let mut x = WIDTH - 24.0;
    for (title, action) in [
        ("Save and close game", Hit::SaveAndClose),
        ("Save and restart now", Hit::Restart),
        ("Save for next start", Hit::Save),
        ("Close", Hit::Close),
    ] {
        if action == Hit::Restart && !restart {
            continue;
        }
        let wide = measure(title, strong(13.0)) + 34.0;
        let button = Rect::new(x - wide, FOOT + 13.0, wide, 36.0);
        let hot = hover == Some(action);
        let primary = action == Hit::SaveAndClose;
        let fill = match (primary, hot) {
            (true, false) => t.accent,
            (true, true) => t.accent.mix(t.fg, 0.35),
            (false, false) => t.surface,
            (false, true) => t.hover,
        };
        c.rounded(button, 10.0, fill);
        if !primary {
            c.outline(button, 10.0, 1.0, if hot { t.line_strong } else { t.line });
        }
        centred(&mut c, button, title, strong(13.0), if primary { t.on_accent } else { t.fg });
        hit(button.x, button.y, button.right(), button.bottom(), action);
        x = button.x - 10.0;
    }
    if let Some(playtime) = panel
        .rows
        .get(footer + 1)
        .and_then(|r| r.spans.first())
        .filter(|span| span.text.starts_with("PLAY TIME"))
    {
        write(&mut c, 28.0, FOOT + 31.0, (x - 40.0).max(0.0), &playtime.text, regular(12.5), t.muted, false);
    }
    if let Some(hints) = panel.rows.last().and_then(|r| r.spans.first()) {
        write(&mut c, 28.0, HEIGHT - 19.0, 880.0, &hints.text, regular(12.0), t.muted, false);
    }
    let version = super::perf::release_name().map(|release| format!("Omega v{release}"))
        .or_else(|| std::env::var("OMEGA_RUNNER_VERSION").ok().map(|build| format!("Omega Nightly v{build}")));
    if let Some(version) = version {
        write(&mut c, WIDTH - 24.0, HEIGHT - 19.0, 220.0, &version, strong(12.0), t.muted, true);
    }
    if ACTIVE.load(Ordering::Acquire) {
        POINTER.lock().unwrap_or_else(|e| e.into_inner()).bounds = bounds;
    }
    let mut drawn = finish(c, size, k, CORNER, 0);
    omega_hud::mark(&mut drawn.picture, px(22.0), px(13.0), px(36.0));
    Some(drawn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{Row, Span};

    /// With `OMEGA_HUD_PREVIEW=<folder>` set, the menu is also written there
    /// as a PPM picture.
    #[test]
    fn omega_only_a_value_of_two_sides_is_drawn_as_a_switch() {
        for text in ["on", "Off"] {
            assert!(is_switch(text, Tone::Value));
            assert!(!is_switch(text, Tone::Choice));
        }
        assert!(!is_switch("default (on)", Tone::Value));
    }

    #[test]
    fn the_menu_fits_a_1080p_output_and_answers_the_pointer() {
        let span = |column, text: &str, tone| Span { column, text: text.into(), tone };
        let row = |band, spans| Row { band, spans };
        let rule = || row(Band::Rule, Vec::new());
        let mut title = vec![span(1, "Omega Graphics", Tone::Heading)];
        for (i, name) in ["Picture", "Neural Rendering", "Screen effects", "Lighting", "Reflections", "Frame generation", "Game quality", "Game", "Controls", "Display and info", "Stats panel", "Memory", "Runner and launch", "Advanced"]
            .iter()
            .enumerate()
        {
            title.push(if i == 0 {
                span(0, "[Picture]", Tone::Value)
            } else {
                span(0, name, Tone::Dim)
            });
        }
        let option = |band, name: &str, value: &str, when: &str, help: &str| {
            row(
                band,
                vec![
                    span(2, name, Tone::Text),
                    span(34, value, Tone::Value),
                    span(60, when, Tone::Now),
                    span(76, help, Tone::Dim),
                ],
            )
        };
        let mut rows = vec![row(Band::Title, title), row(Band::Plain, vec![span(1, "Picture", Tone::Dim), span(66, "2/14", Tone::Dim)]), rule()];
        rows.push(option(Band::Plain, "Upscaler", "dlss", "now", "What rebuilds the picture at your screen's size."));
        rows.push(option(Band::Selected, "Upscaling mode", "quality", "now, resets", "How large the picture is drawn before it is upscaled. Quality is the sharpest of the modes; Performance is the fastest and softest, and suits a 4K screen better than a 1080p one."));
        rows.push(option(Band::Plain, "Ray Reconstruction", "off", "now", "Cleans up ray-traced reflections. Needs DLSS and an RTX card."));
        rows.push(option(Band::Plain, "Anisotropic filtering", "16x", "next start", "Keeps roads and walls sharp when seen at a slant."));
        rows.push(row(
            Band::Slider { selected: false, start: 34, end: 57, mark: 30_000 },
            vec![span(2, "First-person view", Tone::Text), span(21, "75 deg", Tone::Value), span(60, "[Reset]", Tone::Text), span(70, "now", Tone::Now), span(76, "Field of view on foot.", Tone::Dim)],
        ));
        for n in 0..4 {
            rows.push(option(Band::Plain, &format!("Setting {n}"), "on", "now", "A switch."));
        }
        rows.push(rule());
        rows.push(row(Band::Plain, vec![span(1, "How large the picture is drawn", Tone::Text)]));
        rows.extend((0..4).map(|_| row(Band::Plain, vec![span(1, "", Tone::Text)])));
        rows.push(row(Band::Plain, vec![span(1, "Takes effect at once.", Tone::Now)]));
        rows.extend((0..3).map(|_| row(Band::Plain, vec![span(1, "", Tone::Now)])));
        rows.push(row(Band::Plain, vec![span(1, "written to settings.ini", Tone::Later)]));
        rows.push(rule());
        rows.push(row(Band::Plain, vec![span(1, "PLAY TIME 12 h 40 min", Tone::Dim)]));
        rows.push(row(Band::Plain, vec![span(1, "Up/Down select   Left/Right change   Tab focus tabs   Esc close", Tone::Dim)]));
        let panel = Panel { columns: 76, rows };

        set_interactive(true, None);
        let card = draw(&panel, (1920, 1080)).expect("the menu");
        assert!(card.picture.width <= 1920 && card.picture.height <= 1080);
        let bounds = POINTER.lock().unwrap().bounds.clone();
        for action in [Hit::Row(0), Hit::Choice(0, true), Hit::Tab(6), Hit::Tab(8), Hit::Page(true), Hit::Close] {
            assert!(bounds.iter().any(|&(_, hit)| hit == action));
        }
        // The slider's track maps back to its grid columns.
        let track = TRACK.lock().unwrap().expect("a slider");
        let [l, t, r, b] = track.track;
        let at = |x| slider_column(&panel, [x, (t + b) / 2.0], false).unwrap().unwrap();
        assert_eq!(at(l), 34.0);
        assert!((at((l + r) / 2.0) - 45.5).abs() < 0.5);
        set_interactive(false, None);
        if let Some(folder) = std::env::var_os("OMEGA_HUD_PREVIEW") {
            let mut out = format!("P6 {} {} 255\n", card.picture.width, card.picture.height).into_bytes();
            out.extend(card.picture.pixels.iter().flatten());
            std::fs::write(std::path::Path::new(&folder).join("menu.ppm"), out).unwrap();
        }
    }
}
