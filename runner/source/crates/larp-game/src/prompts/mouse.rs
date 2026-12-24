//! Mouse glyphs from the Kenney art bundled with thyaguster's icon pack.
use larp_formats::gfx::{Contour, Edge, Point};

use super::CELL_TWIPS;

type Run = (u8, u8, u8, u8);

include!("mouse_art.generated.rs");
include!("keyboard_art.generated.rs");

pub(super) const HIGHLIGHT: [u8; 4] = [231, 50, 70, 255];

pub(super) fn picture(keys: &[&str]) -> Option<(Vec<Contour>, Vec<Contour>)> {
    // Omega: the two wheel directions are one scroll prompt, drawn with the wheel art.
    let key = match keys {
        [key] => *key,
        ["WheelUp", "WheelDown"] | ["WheelDown", "WheelUp"] => "WheelVertical",
        _ => return None,
    };
    // Omega: a keyboard key's Kenney picture, after the mouse pictures.
    let (white, red) = runs(key).or_else(|| keyboard_runs(key))?;
    Some((
        white.iter().map(grown).map(|run| rect(&run)).collect(),
        red.iter().map(grown).map(|run| rect(&run)).collect(),
    ))
}

/// A lone picture is drawn a fifth larger than the pack's, to fill its cell as the title's round buttons do.
fn grown(&(left, top, right, bottom): &Run) -> Run {
    let out = |v: u8| ((u16::from(v) * 6).saturating_sub(64) / 5).min(128) as u8;
    (out(left), out(top), out(right), out(bottom))
}

fn rect(&(left, top, right, bottom): &Run) -> Contour {
    let point = |x, y| Point {
        x: i32::from(x) * CELL_TWIPS / 128,
        y: i32::from(y) * CELL_TWIPS / 128,
    };
    Contour {
        start: point(left, top),
        edges: vec![
            Edge::Line(point(right, top)),
            Edge::Line(point(right, bottom)),
            Edge::Line(point(left, bottom)),
            Edge::Line(point(left, top)),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imported_mouse_art_encodes_in_a_prompt_shape() {
        for key in [
            "LMB",
            "RMB",
            "MMB",
            "M4",
            "M5",
            "WheelUp",
            "WheelDown",
            "WheelVertical",
            "Mouse",
            "MouseSide",
            "MouseSmall",
            "M-Horizontal",
            "M-Vertical",
            "M-Left",
            "M-Right",
            "M-Up",
            "M-Down",
        ] {
            let (white, red) = picture(&[key]).unwrap();
            assert!(!white.is_empty(), "{key}");
            for (color, contours) in [([255; 4], white), (HIGHLIGHT, red)] {
                assert!(
                    contours.iter().flat_map(Contour::points).all(|p| {
                        (0..=CELL_TWIPS).contains(&p.x) && (0..=CELL_TWIPS).contains(&p.y)
                    }),
                    "{key}"
                );
                assert!(
                    larp_formats::gfx::shape(1, color, &contours).is_some(),
                    "{key}"
                );
            }
        }
        for key in ["LMB", "RMB", "MMB", "M4", "M5", "WheelUp", "WheelDown"] {
            assert!(!picture(&[key]).unwrap().1.is_empty(), "{key}");
        }
    }

    #[test]
    fn every_keyboard_label_the_prompts_use_has_a_kenney_picture() {
        for key in ["A", "Z", "0", "9", "F1", "F12", "Shift", "Ctrl", "Alt", "Tab", "Caps", "Esc", "Space",
            "\u{21B5}", "\u{232B}", "\u{2190}", "\u{2191}", "\u{2192}", "\u{2193}", "Home", "End", "PgUp", "PgDn", "Ins", "Del"]
        {
            assert!(picture(&[key]).is_some(), "{key}");
        }
    }

    #[test]
    fn the_two_wheel_directions_are_one_scroll_picture() {
        let (wheel, _) = picture(&["WheelVertical"]).unwrap();
        assert_eq!(picture(&["WheelUp", "WheelDown"]).unwrap().0, wheel);
        assert_eq!(picture(&["WheelDown", "WheelUp"]).unwrap().0, wheel);
        assert!(picture(&["WheelUp", "LMB"]).is_none());
    }

    #[test]
    fn individual_movement_glyphs_keep_only_the_requested_arrow() {
        let cases: [(&str, &str, fn(&Run) -> bool); 4] = [
            ("M-Left", "M-Horizontal", |run: &Run| run.0 < 94),
            ("M-Right", "M-Horizontal", |run: &Run| run.0 >= 42),
            ("M-Up", "M-Vertical", |run: &Run| run.1 < 92),
            ("M-Down", "M-Vertical", |run: &Run| run.1 >= 36),
        ];
        for (key, paired, keep) in cases {
            let (single, red) = runs(key).unwrap();
            let (both, _) = runs(paired).unwrap();
            let expected: Vec<_> = both.iter().copied().filter(keep).collect();
            assert_eq!(single, expected, "{key}");
            assert!(single.len() < both.len(), "{key}");
            assert!(red.is_empty(), "{key}");
        }
    }
}
