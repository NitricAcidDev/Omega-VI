//! The look Omega's in-game overlays share, as the stats card has it: the
//! colours, the rounded card with its thin outline, and the card the shader
//! progress and the advisor's banner are drawn on.
use larp_overlay::text::{Face, TextStyle, baseline, measure};
use larp_overlay::{Canvas, Point, Rect, Rgb, Size, Theme};

use super::start_font::ui_scale;
use super::{Band, Panel, Picture, Row, Tone, omega_hud};

/// The corner radius and the gap to the output's edge, in design units.
pub(super) const CORNER: f32 = 10.0;
pub(super) const INSET: f32 = 10.0;

/// A card, drawn: its picture, its inset from the output's edge, and how
/// many pixels each of its top rows leaves out at either side (the bottom
/// rows mirror them).
pub(super) struct Card {
    pub picture: Picture,
    pub inset: u32,
    pub round: Vec<u32>,
}

pub(super) fn theme() -> Theme {
    // The see-through draw treats this theme's background and card colour
    // as background (see `prepare_stats`).
    super::omega_theme::current()
}

/// Outlines the canvas with `corner` rounded edges and hands it over as a
/// card `inset` pixels from the output's edge.
pub(super) fn finish(mut c: Canvas, size: Size, scale: f32, corner: f32, inset: u32) -> Card {
    c.outline(Rect::new(0.0, 0.0, size.width, size.height), corner, 1.0, theme().line);
    rounded(c.finish(corner), scale, corner, inset)
}

/// A finished canvas's picture as a card.
pub(super) fn rounded(drawn: larp_overlay::Picture, scale: f32, corner: f32, inset: u32) -> Card {
    let rows = (corner * scale).ceil() as u32;
    let round = (0..rows.min(drawn.height / 2))
        .map(|y| {
            let row = &drawn.alpha[(y * drawn.width) as usize..][..drawn.width as usize];
            row.iter().take_while(|&&alpha| alpha < 128).count() as u32
        })
        .collect();
    Card { picture: Picture { width: drawn.width, height: drawn.height, pixels: drawn.pixels }, inset, round }
}

const PAD: f32 = 14.0;
/// Room for the mark left of the text.
const INDENT: f32 = 28.0;
const NARROWEST: f32 = 360.0;

const TITLE: TextStyle = TextStyle::new(Face::SemiBold, 13.5);
const BODY: TextStyle = TextStyle::new(Face::Regular, 12.5);
const COUNT: TextStyle = TextStyle::new(Face::Bold, 15.0);

/// The notices' tones: a row of its own colour is a warning.
fn colour(t: &Theme, tone: Tone) -> Rgb {
    match tone {
        Tone::Dim => t.muted,
        Tone::Later | Tone::Value | Tone::Choice | Tone::Fixed => t.warn,
        Tone::Now => t.ok,
        _ => t.fg,
    }
}

/// How many rows the headline takes: the first, and those wrapped from it,
/// which share its tone.
fn headline_rows(rows: &[Row]) -> usize {
    let tone = |row: &Row| (row.band == Band::Plain && row.spans.len() == 1).then(|| row.spans[0].tone);
    match rows.first().and_then(tone) {
        Some(first @ (Tone::Text | Tone::Later)) => rows.iter().take_while(|row| tone(row) == Some(first)).count(),
        _ => 1,
    }
}

/// The card for a notice's panel on a `width` x `height` output; `None` where
/// it would not be readable.
pub(super) fn notice(panel: &Panel, width: u32, height: u32) -> Option<Card> {
    let t = theme();
    let rows = &panel.rows;
    let headline = headline_rows(rows);
    let (mut wide, mut tall) = (NARROWEST, 2.0 * 11.0);
    for (i, row) in rows.iter().enumerate() {
        if let Band::Meter { .. } = row.band {
            tall += 14.0;
            continue;
        }
        let style = if i < headline { TITLE } else { BODY };
        let text = row.spans.first().map_or("", |span| span.text.as_str());
        let count = row.spans.get(1).map_or(0.0, |span| measure(&span.text, COUNT) + 24.0);
        wide = f32::max(wide, 2.0 * PAD + INDENT + measure(text, style) + count);
        tall += if i < headline { 19.0 } else { 17.0 };
    }
    let size = Size::new(wide, tall);
    let scale = (ui_scale(height) as f32 / 100.0)
        .min(width as f32 / (size.width + 2.0 * INSET))
        .min(height as f32 / (size.height + 2.0 * INSET));
    if scale < 0.5 {
        return None;
    }
    let mut c = Canvas::new(size, scale, t.bg);
    let mut y = 11.0;
    let left = PAD + INDENT;
    for (i, row) in rows.iter().enumerate() {
        if let Band::Meter { parts, .. } = &row.band {
            let bar = Rect::new(left, y + 5.0, wide - left - PAD, 5.0);
            c.surface(bar, 2.5, t.line);
            let share: f32 = parts.iter().map(|&(share, _)| f32::from(share) / f32::from(u16::MAX)).sum();
            let fill = bar.width * share.clamp(0.0, 1.0);
            if fill > 0.0 {
                c.surface(Rect::new(bar.x, bar.y, fill.max(5.0), bar.height), 2.5, t.accent);
            }
            y += 14.0;
            continue;
        }
        let (style, line) = if i < headline { (TITLE, 19.0) } else { (BODY, 17.0) };
        let middle = y + line / 2.0;
        if let Some(span) = row.spans.first() {
            let at = Point::new(left, baseline(middle, style));
            c.text(at, &span.text, style, colour(&t, span.tone));
        }
        if let Some(count) = row.spans.get(1) {
            let at = Point::new(wide - PAD - measure(&count.text, COUNT), baseline(middle, COUNT));
            c.text(at, &count.text, COUNT, t.ok);
        }
        y += line;
    }
    let px = |v: f32| (v * scale).round() as u32;
    let mut card = finish(c, size, scale, CORNER, px(INSET));
    omega_hud::mark(&mut card.picture, px(PAD - 2.0), px(10.0), px(21.0));
    Some(card)
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::Span;

    /// With `OMEGA_HUD_PREVIEW=<folder>` set, the card is also written there
    /// as a PPM picture.
    #[test]
    fn a_progress_card_fits_a_1080p_output() {
        let span = |text: &str, tone| Span { column: 0, text: text.into(), tone };
        let panel = Panel {
            columns: 48,
            rows: vec![
                Row {
                    band: Band::Plain,
                    spans: vec![span("Loading shaders from the cache", Tone::Text), span("2795 / 8718", Tone::Value)],
                },
                Row { band: Band::Meter { parts: vec![(21_000, [255, 77, 141])], mark: None, thick: 4 }, spans: Vec::new() },
                Row { band: Band::Plain, spans: vec![span("Compiling missing pipelines", Tone::Dim)] },
            ],
        };
        let card = notice(&panel, 1920, 1080).expect("fits");
        assert!(card.picture.width + 2 * card.inset <= 1920);
        assert!(card.round[0] > 0);
        assert!(notice(&panel, 120, 60).is_none());
        if let Some(folder) = std::env::var_os("OMEGA_HUD_PREVIEW") {
            let mut out = format!("P6 {} {} 255\n", card.picture.width, card.picture.height).into_bytes();
            out.extend(card.picture.pixels.iter().flatten());
            std::fs::write(std::path::Path::new(&folder).join("notice.ppm"), out).unwrap();
        }
    }
}
