//! Omega (runner-231): the start menu's buttons as the title's own prompts draw them
//! (NitricAcidDev, 10 December 2026: "make glyphs use the actual ones that the game uses"). A key is
//! the key caps' white cap and black label ([`super::key_caps`]); a pad button is the icon
//! movie's own picture of it, as the title shows it (Xbox) or as [`super::playstation`]
//! redraws it. What each paints comes back as [`gfx::Layer`]s in the icon's cell
//! ([`CELL_TWIPS`] square), for the runner's start menu to draw at any size.

use std::collections::HashMap;

use larp_core::pad::PadControl;
use larp_formats::gfx::{self, Contour, Edge, Movie, Point};

use super::font::Fonts;
use super::{BLACK, CELL_TWIPS, Style, WHITE, cap, label, mouse, read_icons};

/// Straight pieces a curve of a cap or a label is cut into.
const CURVE_PIECES: u32 = 8;

/// The side of the cell, in twips.
pub const CELL: f64 = CELL_TWIPS as f64;

/// The edges of `contours`, curves cut into short lines.
fn segments(contours: &[Contour]) -> Vec<[[f64; 2]; 2]> {
    let at = |p: Point| [f64::from(p.x), f64::from(p.y)];
    let mut out = Vec::new();
    for contour in contours {
        let mut from = at(contour.start);
        for edge in &contour.edges {
            match *edge {
                Edge::Line(to) => {
                    out.push([from, at(to)]);
                    from = at(to);
                }
                Edge::Curve { control, to } => {
                    let (c, t) = (at(control), at(to));
                    let start = from;
                    for piece in 1..=CURVE_PIECES {
                        let s = f64::from(piece) / f64::from(CURVE_PIECES);
                        let u = 1.0 - s;
                        let p = [
                            u * u * start[0] + 2.0 * u * s * c[0] + s * s * t[0],
                            u * u * start[1] + 2.0 * u * s * c[1] + s * s * t[1],
                        ];
                        out.push([from, p]);
                        from = p;
                    }
                }
            }
        }
    }
    out
}

/// A mouse glyph or key cap labelled `text` (the key caps' labels: `"\u{21B5}"` for Enter, `"Esc"`), as the
/// title's keyboard prompts draw it. `None` when the host's fonts lack a character of it.
#[must_use]
pub fn key_picture(text: &str) -> Option<Vec<gfx::Layer>> {
    let (white, foreground, color) = if let Some((white, red)) = mouse::picture(&[text]) {
        let color = if red.is_empty() { BLACK } else { mouse::HIGHLIGHT };
        (white, red, color)
    } else {
        let fonts = Fonts::open();
        let glyphs: HashMap<char, _> = text
            .chars()
            .map(|c| Some((c, fonts.glyph(c)?)))
            .collect::<Option<_>>()?;
        (vec![cap()], label(&[text], &glyphs)?, BLACK)
    };
    Some(vec![
        gfx::Layer { paint: gfx::Paint::Solid(WHITE), stroke: None, segments: segments(&white) },
        gfx::Layer { paint: gfx::Paint::Solid(color), stroke: None, segments: segments(&foreground) },
    ])
}

/// The icon of `control` in the icon movie `movie` (the title's own, as kept by the hook), as
/// the title shows it, or redrawn with PlayStation symbols. `None` when `movie` is not the
/// icon movie or the icon cannot be read.
#[must_use]
pub fn pad_picture(movie: &[u8], playstation: bool, control: PadControl) -> Option<Vec<gfx::Layer>> {
    let redrawn;
    let movie = if playstation {
        let fonts = Fonts::open();
        redrawn = Style::PlayStation.redraw(movie, &|c| fonts.glyph(c)).ok()?;
        redrawn.as_slice()
    } else {
        movie
    };
    let icons = read_icons(movie).ok()?;
    let number = super::ICONS.iter().find(|(_, controls)| *controls == [control])?.0;
    let (_, shapes) = icons.icons.iter().find(|(n, _)| *n == number)?;
    let movie: &Movie = &icons.movie;
    let mut layers = Vec::new();
    for &shape in shapes {
        layers.extend(movie.shape_art(shape)?);
    }
    (!layers.is_empty()).then_some(layers)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_keys_are_kenney_pictures_on_white_caps() {
        // Keys with Kenney art draw the picture: its white key body, and no red part.
        for text in ["\u{21B5}", "Esc"] {
            let layers = super::key_picture(text).expect("the Kenney key art has it");
            assert_eq!(layers.len(), 2);
            assert_eq!(layers[0].paint, super::gfx::Paint::Solid(super::WHITE));
            assert!(layers[0].segments.len() > 4, "{text}");
            assert_eq!(layers[1].paint, super::gfx::Paint::Solid(super::BLACK));
            assert!(layers[1].segments.is_empty(), "{text}");
        }
    }
}
