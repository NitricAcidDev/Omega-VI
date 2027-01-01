//! The side bars belong to the black backdrop HWND, outside the swap chain.
//! The stats worker makes a top-down DIB. Only the window thread paints it.
use std::sync::Arc;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, DIB_RGB_COLORS, EndPaint, InvalidateRect,
    PAINTSTRUCT, RectVisible, SetDIBitsToDevice,
};

use super::{Panel, corner_side, omega_hud, omega_theme, see_through};

pub(super) struct Bitmap {
    rect: RECT,
    pixels: Vec<u32>,
}

// Backdrop client coordinates. Centre horizontally even on a very wide bar,
// keeping the user's top/bottom choice. Check the actual rounded pixel size.
fn position((width, height): (u32, u32), w: u32, h: u32, inset: u32, bottom: bool) -> Option<RECT> {
    if w == 0 || h == 0 || w > width || h.checked_add(inset)? > height {
        return None;
    }
    let x = (width - w) / 2;
    let y = if bottom { height - h - inset } else { inset };
    Some(RECT {
        left: x as i32,
        top: y as i32,
        right: (x + w) as i32,
        bottom: (y + h) as i32,
    })
}

pub(super) fn draw(panel: &Panel, bar: (u32, u32)) -> Option<Bitmap> {
    // Keep the smallest 11 px labels at about 10 physical pixels or larger.
    let card = omega_hud::draw_at_least(panel, bar.0, bar.1, 0.9)?;
    let picture = card.picture;
    let rect = position(
        bar,
        picture.width,
        picture.height,
        card.inset,
        corner_side().1,
    )?;
    let limit = omega_hud::is_compact(panel).then_some(omega_hud::COMPACT_SOLID);
    let solid = see_through::opacity(limit).unwrap_or(1.0);
    let theme = omega_theme::current();
    let width = picture.width as usize;
    if picture.pixels.len() != width.checked_mul(picture.height as usize)? {
        return None;
    }
    let mut pixels = Vec::with_capacity(picture.pixels.len());
    for (y, row) in picture.pixels.chunks_exact(width).enumerate() {
        let edge = y.min(picture.height as usize - 1 - y);
        let cut = card.round.get(edge).copied().unwrap_or(0) as usize;
        for (x, &rgb) in row.iter().enumerate() {
            let [r, g, b] = if x < cut || x + cut >= width {
                [0; 3]
            } else if rgb == theme.bg.0 || rgb == theme.panel.0 {
                rgb.map(|c| (f32::from(c) * solid).round() as u8)
            } else {
                rgb
            };
            pixels.push(u32::from_le_bytes([b, g, r, 0]));
        }
    }
    Some(Bitmap { rect, pixels })
}

/// Invalidate only the card. The backdrop's black class brush erases a
/// moved or retired card. A routine refresh overwrites every pixel.
pub(super) fn invalidate(old: Option<&Bitmap>, new: Option<&Bitmap>) -> bool {
    let Some(hwnd) = crate::host::backdrop() else {
        return false;
    };
    // SAFETY: these rectangles are copied by Windows before returning.
    unsafe {
        if let Some(old) = old
            && new.is_none_or(|new| new.rect != old.rect)
        {
            let _ = InvalidateRect(Some(hwnd), Some(&old.rect), true);
        }
        new.is_none_or(|new| InvalidateRect(Some(hwnd), Some(&new.rect), false).as_bool())
    }
}

/// Take the snapshot after BeginPaint validates the region. A concurrent
/// hide then either clears this paint or invalidates the next one.
pub(super) fn paint(hwnd: HWND, current: impl FnOnce() -> Option<Arc<Bitmap>>) -> bool {
    let mut paint = PAINTSTRUCT::default();
    // SAFETY: paired on the owning thread. The DIB has w * h packed BGRX
    // pixels, kept alive until the synchronous copy returns.
    unsafe {
        let dc = BeginPaint(hwnd, &mut paint);
        let ok = !dc.is_invalid()
            && current().is_none_or(|bitmap| {
                let r = bitmap.rect;
                if !RectVisible(dc, &r).as_bool() {
                    return true;
                }
                let (w, h) = (r.right - r.left, r.bottom - r.top);
                let info = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: w,
                        biHeight: -h,
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                SetDIBitsToDevice(
                    dc,
                    r.left,
                    r.top,
                    w as u32,
                    h as u32,
                    0,
                    0,
                    0,
                    h as u32,
                    bitmap.pixels.as_ptr().cast(),
                    &info,
                    DIB_RGB_COLORS,
                ) > 0
            });
        let _ = EndPaint(hwnd, &paint);
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn left_bar_uses_screen_pixels_and_keeps_the_vertical_corner() {
        // 2560 x 1440 picture centred on a 3440 x 1440 desktop.
        let bar = ((3440 - 2560) / 2, 1440);
        assert_eq!(
            position(bar, 400, 600, 14, false),
            Some(RECT {
                left: 20,
                top: 14,
                right: 420,
                bottom: 614
            })
        );
        assert_eq!(
            position(bar, 399, 600, 14, true),
            Some(RECT {
                left: 20,
                top: 826,
                right: 419,
                bottom: 1426
            })
        );
        assert_eq!(
            position((1280, 1440), 440, 800, 16, false).unwrap().left,
            420
        );
    }

    #[test]
    fn rounded_card_must_stay_inside_the_bar() {
        assert!(position((320, 1080), 320, 1070, 10, true).is_some());
        assert!(position((319, 1080), 320, 300, 10, false).is_none());
        assert!(position((320, 1080), 300, 1071, 10, true).is_none());
        assert!(position((0, 1080), 300, 300, 10, false).is_none());
    }
}
