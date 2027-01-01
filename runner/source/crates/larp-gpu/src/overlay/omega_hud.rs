//! Omega's stats cards under Omega's own mark: the full one is
//! `larp_overlay`'s performance panel, the short and compact ones are made
//! here from the sampler's rows.
use larp_overlay::text::{Face, TextStyle, baseline, fit, measure};
use larp_overlay::{Canvas, PerfView, Point, Rect, Rgb, Size, Theme};

use super::start_font::ui_scale;
use super::omega_card::{CORNER, Card, INSET, finish, rounded, theme};
use super::{Band, Panel, Picture, Row};
#[cfg(test)]
use super::Tone;

/// The mark, 64 x 64 straight-alpha RGBA.
const LOGO: &[u8] = include_bytes!("omega_logo.rgba");
const LOGO_SIDE: usize = 64;

const PAD: f32 = 16.0;
const LINE: f32 = 17.0;
/// The short card's width.
const SHORT: f32 = 280.0;

const LABEL: TextStyle = TextStyle::new(Face::Regular, 12.5);
const VALUE: TextStyle = TextStyle::new(Face::SemiBold, 12.5);
const SMALL: TextStyle = TextStyle::new(Face::Regular, 11.0);

type Paint<'a> = Box<dyn Fn(&mut Canvas, f32) + 'a>;

struct Stack<'a> {
    height: f32,
    items: Vec<(f32, Paint<'a>)>,
}

impl<'a> Stack<'a> {
    fn push(&mut self, gap: f32, height: f32, paint: impl Fn(&mut Canvas, f32) + 'a) {
        self.items.push((self.height + gap, Box::new(paint)));
        self.height += gap + height;
    }
}

fn label_of(row: &Row) -> &str {
    row.spans.first().map_or("", |span| span.text.as_str())
}

fn left(c: &mut Canvas, x: f32, middle: f32, text: &str, style: TextStyle, colour: Rgb) -> f32 {
    x + c.text(Point::new(x, baseline(middle, style)), text, style, colour)
}

fn right(c: &mut Canvas, x: f32, middle: f32, text: &str, style: TextStyle, colour: Rgb) -> f32 {
    let start = x - measure(text, style);
    left(c, start, middle, text, style, colour);
    start
}

fn frame_graph<'a>(stack: &mut Stack<'a>, t: &'a Theme, row: &'a Row, now: &'a str) {
    let Band::History(bars) = &row.band else { return };
    const HIGH: f32 = 36.0;
    stack.push(9.0, 20.0 + HIGH, move |c, y| {
        c.fill(Rect::new(0.0, y, SHORT, 20.0 + HIGH), t.panel);
        left(c, PAD, y + 11.0, "Frame time", LABEL, t.muted);
        right(c, SHORT - PAD, y + 11.0, now, VALUE, t.fg);
        let plot = Rect::new(0.0, y + 20.0, SHORT, HIGH);
        // A byte is 0 to 100 ms.
        let frames: Vec<f32> = bars.iter().map(|&(v, _)| f32::from(v) * 100.0 / 255.0).collect();
        if frames.len() < 2 {
            return;
        }
        let mut sorted = frames.clone();
        sorted.sort_unstable_by(f32::total_cmp);
        let threshold = 30.0_f32.max(1.5 * sorted[sorted.len() / 2]);
        let count = frames.len().min(64);
        let samples: Vec<f32> = (0..count)
            .map(|i| {
                let bucket = &frames[i * frames.len() / count..(i + 1) * frames.len() / count];
                let max = bucket.iter().copied().fold(0.0, f32::max);
                if max > threshold { max } else { bucket.iter().sum::<f32>() / bucket.len() as f32 }
            })
            .collect();
        let top = (samples.iter().copied().fold(0.0, f32::max) * 1.1).clamp(46.0, 100.0);
        let at = |ms: f32| (plot.bottom() - ms / top * plot.height).clamp(plot.y, plot.bottom());
        let points: Vec<_> = samples
            .iter()
            .enumerate()
            .map(|(i, &ms)| Point::new(plot.x + 2.0 + i as f32 / (count - 1) as f32 * (plot.width - 4.0), at(ms)))
            .collect();
        c.clipped(plot, |c| {
            let mut fill = points.clone();
            fill.push(Point::new(plot.right() - 2.0, plot.bottom()));
            fill.push(Point::new(plot.x + 2.0, plot.bottom()));
            c.polygon(&fill, t.panel.mix(t.accent, 0.2));
            c.line(&points, 1.8, t.accent);
            for (i, &ms) in samples.iter().enumerate() {
                if ms > threshold {
                    let from = i.saturating_sub(1);
                    let to = (i + 2).min(count);
                    c.line(&points[from..to], 2.0, t.warn);
                }
            }
        });
    });
}

/// The short card's rows under the header, laid out top to bottom.
fn lay_out<'a>(panel: &'a Panel, t: &'a Theme) -> Stack<'a> {
    let mut stack = Stack { height: 40.0, items: Vec::new() };
    let rows = &panel.rows;
    let now = rows
        .iter()
        .find(|row| row.band == Band::Head)
        .and_then(|row| row.spans.last())
        .filter(|span| span.text.ends_with(" ms"))
        .map_or("", |span| span.text.as_str());
    let mut i = 0;
    while i < rows.len() {
        let row = &rows[i];
        i += 1;
        match &row.band {
            Band::Head => {
                stack.push(2.0, 46.0, move |c, y| {
                    let mut spans = row.spans.iter().filter(|span| !span.text.ends_with(" ms"));
                    let rate = spans.next().map_or("-", |span| span.text.as_str());
                    let rate = rate.split('.').next().unwrap_or(rate);
                    let shown = spans.find(|span| span.text.starts_with("FG "));
                    let big = TextStyle::new(Face::Heading, 50.0);
                    let x = left(c, PAD, y + 22.0, rate, big, t.fg) + 9.0;
                    left(c, x, y + 32.0, "FPS", TextStyle::new(Face::Bold, 17.0), t.muted);
                    if let Some(shown) = shown {
                        let number = TextStyle::new(Face::Bold, 20.0);
                        let text = &shown.text[3..];
                        let start = right(c, SHORT - PAD, y + 31.0, text, number, t.ok);
                        right(c, start - 5.0, y + 32.0, "with FG", LABEL, t.muted);
                    }
                });
            }
            Band::History(_) => frame_graph(&mut stack, t, row, now),
            // The build is in the header.
            Band::Plain if label_of(row) == "Build" => {}
            // Both sizes go on one line.
            Band::Plain if label_of(row) == "Scene" && rows.get(i).is_some_and(|row| label_of(row) == "Output") => {
                let output = &rows[i];
                i += 1;
                stack.push(8.0, LINE, move |c, y| {
                    let size = |row: &Row| row.spans.get(1).map_or_else(String::new, |span| span.text.replace('x', "×"));
                    let x = left(c, PAD, y + LINE / 2.0, &size(row).replace(" HDR", ""), VALUE, t.fg);
                    left(c, x, y + LINE / 2.0, &format!(" to {}", size(output)), LABEL, t.muted);
                });
            }
            Band::Plain if row.spans.len() == 2 => {
                stack.push(8.0, 34.0, move |c, y| {
                    left(c, PAD, y + 7.0, label_of(row), LABEL, t.muted);
                    let value = &row.spans[1].text;
                    let number = TextStyle::new(Face::Bold, 17.0);
                    // "<rate> fps <time> ms", or a time alone.
                    if let Some((rate, time)) = value.split_once("fps") {
                        let after = left(c, PAD, y + 25.0, rate.trim(), number, t.fg);
                        let time = fit(time.trim(), SMALL, SHORT - PAD - after - 4.0);
                        left(c, after + 4.0, y + 26.0, &time, SMALL, t.muted);
                    } else {
                        left(c, PAD, y + 25.0, value, number, t.fg);
                    }
                });
            }
            _ => {}
        }
    }
    stack
}

/// Lays the mark over `picture` in the `side` pixel square at (`x`, `y`),
/// each pixel the mean of the mark's pixels under it.
pub(super) fn mark(picture: &mut Picture, x: u32, y: u32, side: u32) {
    let (width, side) = (picture.width as usize, side as usize);
    for dy in 0..side {
        for dx in 0..side {
            let span = |d: usize| {
                let from = d * LOGO_SIDE / side;
                from..((d + 1) * LOGO_SIDE / side).max(from + 1)
            };
            let (mut sum, mut alpha, mut n) = ([0u32; 3], 0u32, 0u32);
            for sy in span(dy) {
                for sx in span(dx) {
                    let texel = &LOGO[(sy * LOGO_SIDE + sx) * 4..][..4];
                    let a = u32::from(texel[3]);
                    for (sum, &channel) in sum.iter_mut().zip(texel) {
                        *sum += u32::from(channel) * a;
                    }
                    alpha += a;
                    n += 1;
                }
            }
            if alpha == 0 {
                continue;
            }
            let cover = alpha / n;
            if let Some(pixel) = picture.pixels.get_mut((y as usize + dy) * width + x as usize + dx) {
                for (out, sum) in pixel.iter_mut().zip(sum) {
                    *out = ((sum / alpha * cover + u32::from(*out) * (255 - cover)) / 255) as u8;
                }
            }
        }
    }
}

/// The compact card: the headline alone.
pub(super) fn is_compact(panel: &Panel) -> bool {
    matches!(panel.rows.as_slice(), [row] if row.band == Band::Head)
}

/// How much of its background the compact card keeps over the picture.
pub(super) const COMPACT_SOLID: f32 = 0.35;

/// "34 FPS", and the rate with frame generation while it runs, in one line.
fn compact(panel: &Panel, width: u32, height: u32, minimum: f32) -> Option<Card> {
    const HIGH: f32 = 26.0;
    const EDGE: f32 = 8.0;
    let t = theme();
    let mut spans = panel.rows[0].spans.iter().filter(|span| !span.text.ends_with(" ms"));
    let rate = spans.next().map_or("-", |span| span.text.as_str());
    let rate = rate.split('.').next().unwrap_or(rate);
    let shown = spans.find_map(|span| span.text.strip_prefix("FG "));
    let number = TextStyle::new(Face::Bold, 17.0);
    let unit = TextStyle::new(Face::SemiBold, 11.0);
    // Room for two digits at least, so the card does not change width with each.
    let room = |text: &str| measure(text, number).max(measure("00", number));
    let mut wide = 2.0 * EDGE + room(rate) + 4.0 + measure("FPS", unit);
    if let Some(shown) = shown {
        wide += 9.0 + measure("FG", unit) + 4.0 + room(shown);
    }
    let size = Size::new(wide.ceil(), HIGH);
    let scale = fit_scale(size, width, height, minimum)?;
    let mut c = Canvas::new(size, scale, t.bg);
    let middle = HIGH / 2.0;
    let x = left(&mut c, EDGE, middle, rate, number, t.fg) + 4.0;
    let x = left(&mut c, x, middle + 1.0, "FPS", unit, t.fg);
    if let Some(shown) = shown {
        let x = left(&mut c, x + 9.0, middle + 1.0, "FG", unit, t.ok) + 4.0;
        left(&mut c, x, middle, shown, number, t.ok);
    }
    Some(finish(c, size, scale, 7.0, (INSET * scale).round() as u32))
}

/// The full card: `larp_overlay`'s panel in Omega's colours, under Omega's mark.
fn full(view: &PerfView, width: u32, height: u32, minimum: f32) -> Option<Card> {
    let size = view.size();
    let scale = fit_scale(size, width, height, minimum)?;
    let px = |v: f32| (v * scale).round() as u32;
    let mut card = rounded(view.draw(&theme(), scale), scale, CORNER, px(INSET));
    // Over the room the header leaves before the name.
    mark(&mut card.picture, px(PAD - 2.0), px(10.0), px(23.0));
    Some(card)
}

/// The card for `panel` on a `width` x `height` output; `None` where it would
/// not be readable.
pub(super) fn draw(panel: &Panel, width: u32, height: u32) -> Option<Card> {
    draw_at_least(panel, width, height, 0.5)
}

fn fit_scale(size: Size, width: u32, height: u32, minimum: f32) -> Option<f32> {
    let scale = (ui_scale(height) as f32 / 100.0)
        .min(width as f32 / (size.width + 2.0 * INSET))
        .min(height as f32 / (size.height + 2.0 * INSET));
    (scale >= minimum).then_some(scale)
}

pub(super) fn draw_at_least(panel: &Panel, width: u32, height: u32, minimum: f32) -> Option<Card> {
    if let [Row { band: Band::Card(view), .. }] = panel.rows.as_slice() {
        return full(view, width, height, minimum);
    }
    if is_compact(panel) {
        return compact(panel, width, height, minimum);
    }
    let t = theme();
    let stack = lay_out(panel, &t);
    let size = Size::new(SHORT, stack.height + 12.0);
    let scale = fit_scale(size, width, height, minimum)?;
    let mut c = Canvas::new(size, scale, t.bg);
    let build = panel
        .rows
        .iter()
        .find(|row| label_of(row) == "Build")
        .and_then(|row| row.spans.get(1))
        .map_or("", |span| span.text.trim_start_matches("Omega").trim());
    let brand = TextStyle::new(Face::Heading, 16.0);
    left(&mut c, PAD + 29.0, 23.0, "OMEGA", brand, t.fg);
    right(&mut c, SHORT - PAD, 23.0, build, LABEL, t.muted);
    for (y, paint) in &stack.items {
        paint(&mut c, *y);
    }
    let px = |v: f32| (v * scale).round() as u32;
    let mut card = finish(c, size, scale, CORNER, px(INSET));
    mark(&mut card.picture, px(PAD - 2.0), px(11.0), px(25.0));
    Some(card)
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::Span;
    use larp_overlay::perf::{Cpu, Full, Lows, Pipelines};
    use larp_overlay::{Limiter, Pool, Vram};

    fn span(text: &str, tone: Tone) -> Span {
        Span { column: 0, text: text.into(), tone }
    }

    fn row(label: &str, value: &str) -> Row {
        Row { band: Band::Plain, spans: vec![span(label, Tone::Dim), span(value, Tone::Value)] }
    }

    /// A panel like the sampler's. With `OMEGA_HUD_PREVIEW=<folder>` set, both
    /// cards are also written there as PPM pictures.
    #[test]
    fn the_compact_card_is_one_small_line() {
        let panel = Panel {
            columns: 30,
            rows: vec![Row { band: Band::Head, spans: vec![span("34.0", Tone::Heading), span("FG 139", Tone::Now), span("28.7 ms", Tone::Value)] }],
        };
        let card = draw(&panel, 1920, 1080).expect("fits");
        assert!(card.picture.width < 220 && card.picture.height < 50);
        assert!(super::super::side_bar::draw(&panel, (440, 1440)).is_some());
        assert!(super::super::side_bar::draw(&panel, (20, 1440)).is_none());
        preview(&card, "compact.ppm");
    }

    fn preview(card: &Card, name: &str) {
        if let Some(folder) = std::env::var_os("OMEGA_HUD_PREVIEW") {
            let mut out = format!("P6 {} {} 255\n", card.picture.width, card.picture.height).into_bytes();
            out.extend(card.picture.pixels.iter().flatten());
            std::fs::write(std::path::Path::new(&folder).join(name), out).unwrap();
        }
    }

    #[test]
    fn short_and_full_cards_fit_a_1080p_output() {
        let head = Row {
            band: Band::Head,
            spans: vec![span("60.0", Tone::Heading), span("FG 118", Tone::Now), span("16.7 ms", Tone::Value)],
        };
        let graph = Row {
            band: Band::History((0..240).map(|i| (if i % 71 == 30 { 84 } else { 42 + (i % 5) as u8 }, Tone::Value)).collect()),
            spans: vec![span("Frame time", Tone::Text)],
        };
        let short = Panel {
            columns: 30,
            rows: vec![head, graph, row("Scene", "1280x720"), row("Output", "1920x1080"), row("1% low", " 36 fps   27.8 ms"), row("Build", "Omega v431 (c75b785)")],
        };
        // The figures of the layout this card was asked to follow.
        let gb = |v: f64| (v * f64::from(1u32 << 30)) as u64;
        let view = PerfView {
            version: "Nightly v1090 (e1938d5)".into(),
            brand: Some("OMEGA"),
            fps: Some(60.0),
            frame_ms: Some(16.7),
            frames_ms: vec![16.7; 480],
            lows: Some(Lows { one_percent_ms: 26.3, tenth_percent_ms: 100.0, longest_ms: 310.7 }),
            limiter: Some(Limiter {
                headline: "Capped at 60 FPS".into(), figure: None,
                tip: Some("Raise the frame rate limit in Settings".into()), urgent: false,
            }),
            full: Some(Box::new(Full {
                gpu_percent: Some(13.0),
                copied_mb: Some(0.0),
                cpu: Some(Cpu { own: 53.0, pc: 83.0, busiest_thread: Some(56.0) }),
                ram: gb(9.1),
                ram_total: gb(32.0),
                vram: Some(Vram {
                    used: gb(3.5), target: Some(gb(14.1)), budget: gb(14.9),
                    pools: [("Streamed", 1.2), ("Geometry", 1.0), ("Other", 0.8), ("Textures", 0.4), ("Copies", 0.1)]
                        .map(|(name, v)| Pool { name: name.into(), bytes: gb(v) }).into(),
                }),
                shared: Some((gb(0.6), gb(14.7))),
                frame_warp: None,
                pipelines: Pipelines { ready: 11723, making: 0, queued: 0 },
            })),
            ..PerfView::default()
        };
        let full = Panel { columns: 30, rows: vec![Row { band: Band::Card(Box::new(view)), spans: Vec::new() }] };
        for (name, panel) in [("short.ppm", short), ("full.ppm", full)] {
            let card = draw(&panel, 1920, 1080).expect("fits");
            assert!(card.picture.height + 2 * card.inset <= 1080);
            assert!(card.round[0] > 0);
            assert!(draw(&panel, 120, 60).is_none());
            // 16:9 in 2560x1080 leaves 320 px per side. The usual 117%
            // card needs to shrink. A 200 px bar would make its text too small.
            assert!(super::super::side_bar::draw(&panel, (320, 1080)).is_some());
            assert!(super::super::side_bar::draw(&panel, (200, 1080)).is_none());
            preview(&card, name);
        }
    }
}
