//! Omega: the runtime's notices and panel options on Omega's own panels. The
//! rest of the runtime speaks of a [`larp_overlay::Notice`] and of the panel's
//! corner, size and opacity; this turns them into rows of our grid.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use larp_overlay::Notice;

use super::{Band, Panel, Place, Row, SLOTS, Span, Tone, accent_rgb, put, take_away};

/// Nothing narrower than this many characters, nothing wider.
const COLUMNS: std::ops::RangeInclusive<usize> = 40..=76;

/// The runner's version, for the panels. Set once at start.
static VERSION: OnceLock<String> = OnceLock::new();

pub fn set_version(version: &str) {
    let _ = VERSION.set(version.to_owned());
}

pub fn version() -> &'static str {
    VERSION.get().map_or("", String::as_str)
}

fn visible(place: Place) -> bool {
    SLOTS[place as usize].shown.load(Ordering::Acquire)
}

/// Whether the settings menu shows.
pub(crate) fn menu_shown() -> bool {
    visible(Place::Middle)
}

/// Whether the progress of the pipelines shows.
pub(crate) fn top_shown() -> bool {
    visible(Place::Top)
}

/// The progress of the pipelines, in the middle of the top.
pub(crate) fn show_progress(notice: Notice) {
    put(Place::Top, panel(&notice));
}

/// The performance advisor's banner. The pipelines' progress goes first.
pub(crate) fn show_notice(notice: Notice) {
    put(Place::Alert, panel(&notice));
}

pub(crate) fn hide_alert() {
    take_away(Place::Alert);
}

fn text(text: impl Into<String>, tone: Tone) -> Row {
    Row { band: Band::Plain, spans: vec![Span { column: 0, text: text.into(), tone }] }
}

/// `line` in rows of at most `columns` characters, broken between words.
fn wrapped(line: &str, columns: usize, tone: Tone, rows: &mut Vec<Row>) {
    let mut now = String::new();
    for word in line.split_whitespace() {
        if !now.is_empty() && now.chars().count() + 1 + word.chars().count() > columns {
            rows.push(text(std::mem::take(&mut now), tone));
        }
        if !now.is_empty() {
            now.push(' ');
        }
        now.push_str(word);
    }
    if !now.is_empty() {
        rows.push(text(now, tone));
    }
}

fn panel(notice: &Notice) -> Panel {
    let wide = |lines: &[&str]| {
        lines.iter().map(|l| l.chars().count()).max().unwrap_or(0).clamp(*COLUMNS.start(), *COLUMNS.end())
    };
    let mut rows = Vec::new();
    let columns;
    match notice {
        Notice::Progress { headline, detail, done, warning } => {
            let count = done.map(|(made, of)| format!("{made} / {of}")).unwrap_or_default();
            let first = headline.chars().count() + 2 + count.chars().count();
            columns = wide(&[&" ".repeat(first), warning.as_deref().unwrap_or("")]);
            let mut spans = vec![Span { column: 0, text: headline.clone(), tone: Tone::Text }];
            if !count.is_empty() {
                let column = columns.saturating_sub(count.chars().count()) as u16;
                spans.push(Span { column, text: count, tone: Tone::Value });
            }
            rows.push(Row { band: Band::Plain, spans });
            if let Some((made, of)) = done {
                let full = u128::from(u16::MAX);
                let filled = if *of == 0 { full } else { u128::from(*made) * full / u128::from(*of) };
                let parts = vec![(filled.min(full) as u16, accent_rgb())];
                rows.push(Row { band: Band::Meter { parts, mark: None, thick: 4 }, spans: Vec::new() });
            }
            if let Some(detail) = detail {
                wrapped(detail, columns, Tone::Dim, &mut rows);
            }
            if let Some(warning) = warning {
                wrapped(warning, columns, Tone::Value, &mut rows);
            }
        }
        Notice::Warning { headline, detail, keys } => {
            columns = wide(&[headline, detail]);
            wrapped(headline, columns, Tone::Later, &mut rows);
            wrapped(detail, columns, Tone::Text, &mut rows);
            let keys: Vec<_> = keys.iter().map(|k| format!("{} {}", k.keys.join("+"), k.action)).collect();
            wrapped(&keys.join("  "), columns, Tone::Dim, &mut rows);
        }
        Notice::Limiter(limit) => {
            let mut line = limit.headline.clone();
            if let Some(figure) = &limit.figure {
                line = format!("{line} ({figure})");
            }
            let tip = limit.tip.as_deref().unwrap_or("");
            columns = wide(&[&line, tip]);
            wrapped(&line, columns, if limit.urgent { Tone::Later } else { Tone::Text }, &mut rows);
            wrapped(tip, columns, Tone::Dim, &mut rows);
        }
    }
    Panel { columns: columns as u16, rows }
}

/// Where the performance panel stands. Omega's own stays top left and has its
/// own scale and transparency; the choices are kept so the settings file and
/// the variables that name them stay valid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum PanelPosition {
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl PanelPosition {
    pub fn from_index(index: u32) -> Self {
        match index {
            1 => Self::TopRight,
            2 => Self::BottomLeft,
            3 => Self::BottomRight,
            _ => Self::TopLeft,
        }
    }
}

static POSITION: AtomicU32 = AtomicU32::new(0);
static MENU_PERCENT: AtomicU32 = AtomicU32::new(100);
static OPACITY: AtomicU32 = AtomicU32::new(80);

pub fn ask_panel_position(position: PanelPosition) {
    POSITION.store(position as u32, Ordering::Relaxed);
}

pub fn panel_position() -> PanelPosition {
    PanelPosition::from_index(POSITION.load(Ordering::Relaxed))
}

pub fn ask_menu_scale(percent: u32) {
    MENU_PERCENT.store(percent.clamp(75, 115), Ordering::Relaxed);
}

pub fn menu_scale() -> u32 {
    MENU_PERCENT.load(Ordering::Relaxed)
}

pub fn ask_overlay_opacity(percent: u32) {
    OPACITY.store(percent.clamp(40, 100), Ordering::Relaxed);
}

pub fn overlay_opacity() -> u32 {
    OPACITY.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fits(panel: &Panel) -> bool {
        panel.rows.iter().flat_map(|r| &r.spans).all(|s| {
            usize::from(s.column) + s.text.chars().count() <= usize::from(panel.columns)
        })
    }

    #[test]
    fn progress_keeps_its_count_bar_and_warning_inside_the_panel() {
        let made = panel(&Notice::Progress {
            headline: "Compiling pipelines".into(),
            detail: Some("The first start after an update takes longer. Later starts reuse this work.".into()),
            done: Some((5, 20)),
            warning: Some("Low on free RAM, 2 of 8 workers".into()),
        });
        assert!(fits(&made));
        assert_eq!(made.rows[0].spans[1].text, "5 / 20");
        let Band::Meter { parts, .. } = &made.rows[1].band else { panic!("no bar") };
        assert_eq!(parts[0].0, u16::MAX / 4);
        let last = made.rows.last().unwrap();
        assert_eq!(last.spans[0].text, "Low on free RAM, 2 of 8 workers");
    }

    #[test]
    fn a_batch_of_unknown_length_has_no_bar() {
        let made = panel(&Notice::Progress { headline: "Checking".into(), detail: None, done: None, warning: None });
        assert_eq!(made.rows.len(), 1);
        assert_eq!(made.rows[0].spans.len(), 1);
    }

    #[test]
    fn long_warnings_wrap_between_words() {
        let made = panel(&Notice::Warning {
            headline: "The card's memory is full".into(),
            detail: "Textures are coarser and frames longer until some is free. ".repeat(4),
            keys: vec![larp_overlay::KeyHint { keys: vec!["F11".into()], action: "Dismiss".into() }],
        });
        assert!(fits(&made));
        assert!(made.rows.len() > 4);
        assert_eq!(made.rows.last().unwrap().spans[0].text, "F11 Dismiss");
    }

    #[test]
    fn every_place_is_drawn() {
        assert_eq!(crate::overlay::PLACES.len(), SLOTS.len());
    }
}
