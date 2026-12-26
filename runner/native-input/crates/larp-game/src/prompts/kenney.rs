//! The Kenney Input Prompts pictures (CC0, <https://kenney.nl/assets/input-prompts>) for the keys and the mouse,
//! cap included. Omega's change to the mod: the art files are the ones its runner draws without the mod.

use larp_formats::gfx::{Contour, Edge, Point};

/// A filled rectangle in a cell of 128: left, top, right, bottom.
type Run = (u8, u8, u8, u8);

/// What to press on a mouse's picture.
const RED: [u8; 4] = [231, 50, 70, 255];

include!("mouse_art.generated.rs");
include!("keyboard_art.generated.rs");

/// The white shape, the one over it and that one's colour for an icon's labels; `None`: a key has no picture.
/// Two keys in one icon stand side by side and four in two rows, each at half size.
pub(super) fn picture(keys: &[&str]) -> Option<([Vec<Contour>; 2], [u8; 4])> {
    let art = |keys: &[&str]| {
        let name = match keys {
            ["Wheel"] | ["Wh\u{2191}", "Wh\u{2193}"] | ["Wh\u{2193}", "Wh\u{2191}"] => "WheelVertical",
            ["Wh\u{2191}"] => "WheelUp",
            ["Wh\u{2193}"] => "WheelDown",
            ["M\u{2191}"] => "M-Up",
            ["M\u{2193}"] => "M-Down",
            ["M\u{2195}"] => "M-Vertical",
            ["M\u{2190}"] => "M-Left",
            ["M\u{2192}"] => "M-Right",
            [key] => key,
            _ => return None,
        };
        runs(name).or_else(|| keyboard_runs(name))
    };
    let mut shapes: [Vec<Contour>; 2] = Default::default();
    let mut red = false;
    let mut add = |(white, over): (&[Run], &[Run]), half: bool, left: u8, top: u8| {
        let place = |run: &Run| {
            if !half {
                return rect(&grown(run));
            }
            let &(l, t, r, b) = run;
            rect(&(left + l / 2, top + t / 2, left + r / 2, top + b / 2))
        };
        red |= !over.is_empty();
        shapes[0].extend(white.iter().map(place));
        shapes[1].extend(over.iter().map(place));
    };
    if let Some(one) = art(keys) {
        add(one, false, 0, 0);
    } else {
        let places: &[(u8, u8)] = match keys.len() {
            2 => &[(0, 32), (64, 32)],
            4 => &[(0, 0), (64, 0), (0, 64), (64, 64)],
            _ => return None,
        };
        for (key, &(left, top)) in keys.iter().zip(places) {
            add(art(&[*key])?, true, left, top);
        }
    }
    Some((shapes, if red { RED } else { super::BLACK }))
}

/// A lone picture is drawn a fifth larger than the pack's, to fill its cell as the title's round buttons do.
fn grown(&(left, top, right, bottom): &Run) -> Run {
    let out = |v: u8| ((u16::from(v) * 6).saturating_sub(64) / 5).min(128) as u8;
    (out(left), out(top), out(right), out(bottom))
}

fn rect(&(left, top, right, bottom): &Run) -> Contour {
    let at = |x, y| Point { x: i32::from(x) * super::CELL_TWIPS / 128, y: i32::from(y) * super::CELL_TWIPS / 128 };
    Contour {
        start: at(left, top),
        edges: [(right, top), (right, bottom), (left, bottom), (left, top)].map(|(x, y)| Edge::Line(at(x, y))).to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every label of a key, but the numpad's, which the pack does not draw.
    #[test]
    fn every_key_and_mouse_label_has_a_picture() {
        for key in 1..=0xFEu8 {
            let Some(label) = super::super::stock_label(key).or_else(|| super::super::native_label(key, true)) else { continue };
            assert_eq!(picture(&[label]).is_some(), !(0x60..=0x6F).contains(&key), "{key:#x} {label}");
        }
        for label in ["M\u{2191}", "M\u{2193}", "M\u{2190}", "M\u{2192}"] {
            assert!(picture(&[label]).is_some(), "{label}");
        }
    }

    #[test]
    fn a_picture_is_a_shape_of_the_movie() {
        for label in ["R", "Space", "LMB", "RMB", "Wheel", "Mouse"] {
            let ([white, over], colour) = picture(&[label]).unwrap();
            assert!(larp_formats::gfx::shape(1, super::super::WHITE, &white).is_some(), "{label}");
            assert!(larp_formats::gfx::shape(2, colour, &over).is_some(), "{label}");
        }
    }

    #[test]
    fn both_ways_of_the_wheel_are_one_picture() {
        assert_eq!(picture(&["Wh\u{2191}", "Wh\u{2193}"]), picture(&["Wheel"]));
        assert!(picture(&["LMB", "RMB"]).is_some());
        assert_eq!(picture(&["N1", "N2"]), None);
    }
}
