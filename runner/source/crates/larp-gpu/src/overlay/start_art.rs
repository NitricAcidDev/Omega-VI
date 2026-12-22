//! Rasterize native prompt shapes only when the start screen changes.
use larp_formats::gfx::{Layer, Paint};
pub(super) struct Image { pub width: u32, pub height: u32, pub bgra: Vec<u8> }

fn bounds(layers: &[Layer]) -> Option<[f64; 4]> {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for layer in layers {
        let grow = layer.stroke.unwrap_or(0.0) / 2.0;
        for point in layer.segments.iter().flatten() {
            b = [b[0].min(point[0] - grow), b[1].min(point[1] - grow), b[2].max(point[0] + grow), b[3].max(point[1] + grow)];
        }
    }
    (b[2] > b[0] && b[3] > b[1]).then_some(b)
}

/// The colour of `paint` at `at` (twips), straight RGBA in 0 to 1.
fn paint_at(paint: &Paint, at: [f64; 2]) -> Option<[f32; 4]> {
    let unit = |c: [u8; 4]| c.map(|v| f32::from(v) / 255.0);
    match paint {
        Paint::Solid(c) => Some(unit(*c)),
        Paint::Gradient { radial, to_gradient: g, stops } => {
            let first = stops.first()?;
            let (gx, gy) = (g[0] * at[0] + g[1] * at[1] + g[2], g[3] * at[0] + g[4] * at[1] + g[5]);
            let t = if *radial { (gx * gx + gy * gy).sqrt() / 16384.0 } else { (gx + 16384.0) / 32768.0 };
            let ratio = (t.clamp(0.0, 1.0) * 255.0) as f32;
            let mut colour = unit(first.1);
            for pair in stops.windows(2) {
                let (a, b) = (f32::from(pair[0].0), f32::from(pair[1].0));
                if ratio >= a {
                    let s = if b > a { ((ratio - a) / (b - a)).clamp(0.0, 1.0) } else { 1.0 };
                    let (ca, cb) = (unit(pair[0].1), unit(pair[1].1));
                    colour = std::array::from_fn(|i| ca[i] + (cb[i] - ca[i]) * s);
                }
            }
            Some(colour)
        }
        Paint::Unread => None,
    }
}

/// Rows of a pixel a fill's coverage is sampled at.
const SUB_ROWS: usize = 5;

/// `layers` drawn `height` pixels high (their bounds, the width to match), straight-alpha
/// BGRA. Fills are even-odd over their edges, sampled on [`SUB_ROWS`] rows a pixel with exact
/// coverage along each; lines by their distance from each pixel.
pub(crate) fn rasterize(layers: &[Layer], height: u32) -> Option<Image> {
    let [left, top, right, bottom] = bounds(layers)?;
    let scale = f64::from(height.max(1)) / (bottom - top);
    let width = ((right - left) * scale).ceil().max(1.0) as u32;
    let (w, h) = (width as usize, height as usize);
    let mut out = vec![[0f32; 4]; w * h];
    let mut cover = vec![0f32; w + 2];
    let px = |p: [f64; 2]| [(p[0] - left) * scale, (p[1] - top) * scale];
    for layer in layers {
        let segments: Vec<[[f64; 2]; 2]> = layer.segments.iter().map(|s| [px(s[0]), px(s[1])]).collect();
        for y in 0..h {
            cover.iter_mut().for_each(|c| *c = 0.0);
            match layer.stroke {
                None => {
                    let mut xs = Vec::new();
                    for sub in 0..SUB_ROWS {
                        let sy = y as f64 + (sub as f64 + 0.5) / SUB_ROWS as f64;
                        xs.clear();
                        for [a, b] in &segments {
                            if (a[1] <= sy) != (b[1] <= sy) {
                                xs.push(a[0] + (sy - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
                            }
                        }
                        xs.sort_by(f64::total_cmp);
                        for span in xs.chunks_exact(2) {
                            let (x0, x1) = (span[0].clamp(0.0, w as f64), span[1].clamp(0.0, w as f64));
                            if x1 <= x0 {
                                continue;
                            }
                            let (i0, i1) = (x0.floor() as usize, x1.floor() as usize);
                            let weight = 1.0 / SUB_ROWS as f32;
                            if i0 == i1 {
                                cover[i0] += (x1 - x0) as f32 * weight;
                            } else {
                                cover[i0] += (i0 as f64 + 1.0 - x0) as f32 * weight;
                                for c in &mut cover[i0 + 1..i1] {
                                    *c += weight;
                                }
                                cover[i1] += (x1 - i1 as f64) as f32 * weight;
                            }
                        }
                    }
                }
                Some(stroke) => {
                    let half = stroke * scale / 2.0;
                    let cy = y as f64 + 0.5;
                    for (x, c) in cover.iter_mut().enumerate().take(w) {
                        let p = [x as f64 + 0.5, cy];
                        let nearest = segments.iter().map(|&[a, b]| distance(p, a, b)).fold(f64::MAX, f64::min);
                        *c = (half + 0.5 - nearest).clamp(0.0, 1.0) as f32;
                    }
                }
            }
            for x in 0..w {
                let c = cover[x].min(1.0);
                if c <= 0.0 {
                    continue;
                }
                let at = [left + (x as f64 + 0.5) / scale, top + (y as f64 + 0.5) / scale];
                let Some([r, g, b, a]) = paint_at(&layer.paint, at) else { continue };
                let a = a * c;
                let d = &mut out[y * w + x];
                // Premultiplied, source over.
                *d = [r * a + d[0] * (1.0 - a), g * a + d[1] * (1.0 - a), b * a + d[2] * (1.0 - a), a + d[3] * (1.0 - a)];
            }
        }
    }
    let mut bgra = Vec::with_capacity(w * h * 4);
    for [r, g, b, a] in out {
        let straight = |v: f32| if a > 0.0 { (v / a * 255.0).round().clamp(0.0, 255.0) as u8 } else { 0 };
        bgra.extend([straight(b), straight(g), straight(r), (a * 255.0).round().clamp(0.0, 255.0) as u8]);
    }
    Some(Image { width, height, bgra })
}

/// How far `p` is from the segment `a` to `b`.
fn distance(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = dx * dx + dy * dy;
    let t = if len > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len).clamp(0.0, 1.0) } else { 0.0 };
    ((p[0] - a[0] - t * dx).powi(2) + (p[1] - a[1] - t * dy).powi(2)).sqrt()
}
