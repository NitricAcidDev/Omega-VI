//! Omega's stats card: the rows the sampler makes, drawn with the in-game
//! overlays' canvas and faces, under Omega's own mark.
use larp_overlay::text::{Face, TextStyle, baseline, fit, measure};
use larp_overlay::{Canvas, Point, Rect, Rgb, Size, Theme};

use super::start_font::ui_scale;
use super::omega_card::{CORNER, Card, INSET, finish, theme};
use super::{Band, Panel, Picture, Row, Tone, tone};

/// The mark, 64 x 64 straight-alpha RGBA.
const LOGO: &[u8] = include_bytes!("omega_logo.rgba");
const LOGO_SIDE: usize = 64;

const PAD: f32 = 16.0;
const LINE: f32 = 17.0;
const GUTTER: f32 = 18.0;

const LABEL: TextStyle = TextStyle::new(Face::Regular, 12.5);
const VALUE: TextStyle = TextStyle::new(Face::SemiBold, 12.5);
const SMALL: TextStyle = TextStyle::new(Face::Regular, 11.0);
const SECTION: TextStyle = TextStyle::new(Face::Bold, 12.0);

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

fn is_low(row: &Row) -> bool {
    row.band == Band::Plain && row.spans.len() == 2 && matches!(label_of(row), "1% low" | "0.1% low" | "Longest")
}

fn is_legend(row: &Row) -> bool {
    row.band == Band::Plain && row.spans.len() == 2 && matches!(row.spans[0].tone, Tone::Rgb(_))
}

fn percent_of(row: &Row) -> Option<f32> {
    let value = row.spans.get(1)?.text.strip_suffix('%')?;
    value.trim().parse().ok()
}

/// A label and value that may share a line.
fn is_stat(row: &Row) -> bool {
    row.band == Band::Plain && row.spans.len() == 2 && !is_low(row) && !is_legend(row) && percent_of(row).is_none()
}

fn left(c: &mut Canvas, x: f32, middle: f32, text: &str, style: TextStyle, colour: Rgb) -> f32 {
    x + c.text(Point::new(x, baseline(middle, style)), text, style, colour)
}

fn right(c: &mut Canvas, x: f32, middle: f32, text: &str, style: TextStyle, colour: Rgb) -> f32 {
    let start = x - measure(text, style);
    left(c, start, middle, text, style, colour);
    start
}

/// A label at `x` and its value ending at `end`, the value cut to the room left.
#[allow(clippy::too_many_arguments)]
fn pair(c: &mut Canvas, t: &Theme, x: f32, end: f32, middle: f32, label: &str, value: &str, colour: Rgb) {
    let after = left(c, x, middle, &fit(label, LABEL, end - x), LABEL, t.muted);
    let value = fit(value, VALUE, (end - after - 6.0).max(0.0));
    right(c, end, middle, &value, VALUE, colour);
}

fn value_colour(t: &Theme, value: Tone) -> Rgb {
    match value {
        Tone::Value | Tone::Heading | Tone::Text => t.fg,
        Tone::Dim => t.muted,
        other => Rgb(tone(other)),
    }
}

fn frame_graph<'a>(stack: &mut Stack<'a>, t: &'a Theme, width: f32, row: &'a Row, now: &'a str, full: bool) {
    let Band::History(bars) = &row.band else { return };
    let plot_height = if full { 62.0 } else { 36.0 };
    stack.push(9.0, 20.0 + plot_height, move |c, y| {
        c.fill(Rect::new(0.0, y, width, 20.0 + plot_height), t.panel);
        left(c, PAD, y + 11.0, "Frame time", LABEL, t.muted);
        right(c, width - PAD, y + 11.0, now, VALUE, t.fg);
        let axis = if full { 36.0 } else { 0.0 };
        let plot = Rect::new(axis, y + 20.0, width - axis, plot_height);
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
        if full {
            for (ms, label) in [(16.7, "17"), (33.3, "33")] {
                c.fill(Rect::new(plot.x, at(ms) - 0.5, plot.width, 1.0), t.line);
                right(c, plot.x - 6.0, at(ms), label, SMALL, t.muted);
            }
        }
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

/// Small history graphs, two to a line.
fn histories<'a>(stack: &mut Stack<'a>, t: &'a Theme, width: f32, rows: &'a [Row]) {
    let column = (width - 2.0 * PAD - 8.0) / 2.0;
    for (line, two) in rows.chunks(2).enumerate() {
        stack.push(if line == 0 { 6.0 } else { 8.0 }, 44.0, move |c, y| {
            for (i, row) in two.iter().enumerate() {
                let Band::History(bars) = &row.band else { continue };
                let Some(&(_, colour)) = bars.last() else { continue };
                let colour = Rgb(tone(colour));
                let card = Rect::new(PAD + i as f32 * (column + 8.0), y, column, 44.0);
                c.surface(card, 5.0, t.panel);
                left(c, card.x + 7.0, y + 9.0, label_of(row), SMALL, t.muted);
                let plot = Rect::new(card.x + 4.0, y + 18.0, column - 8.0, 22.0);
                let step = plot.width / 119.0;
                let points: Vec<_> = bars
                    .iter()
                    .rev()
                    .take(120)
                    .enumerate()
                    .map(|(ago, &(v, _))| {
                        Point::new(plot.right() - ago as f32 * step, plot.bottom() - f32::from(v) / 255.0 * plot.height)
                    })
                    .collect();
                if points.len() > 1 {
                    c.line(&points, 1.5, colour);
                }
            }
        });
    }
}

/// The rows under the header, laid out top to bottom.
fn lay_out<'a>(panel: &'a Panel, t: &'a Theme, width: f32, full: bool) -> Stack<'a> {
    let mut stack = Stack { height: 40.0, items: Vec::new() };
    let rows = &panel.rows;
    let end = width - PAD;
    let now = rows
        .iter()
        .find(|row| row.band == Band::Head)
        .and_then(|row| row.spans.last())
        .filter(|span| span.text.ends_with(" ms"))
        .map_or("", |span| span.text.as_str());
    let mut i = 0;
    while i < rows.len() {
        let row = &rows[i];
        let run = |keep: &dyn Fn(&Row) -> bool| i + rows[i..].iter().take_while(|row| keep(row)).count();
        let mut next = i + 1;
        // The build is in the header.
        if label_of(row) == "Build" {
            i = next;
            continue;
        }
        // The short card puts both sizes on one line.
        if !full && label_of(row) == "Scene" && rows.get(i + 1).is_some_and(|row| label_of(row) == "Output") {
            let output = &rows[i + 1];
            stack.push(8.0, LINE, move |c, y| {
                let size = |row: &Row| row.spans.get(1).map_or_else(String::new, |span| span.text.replace('x', "×"));
                let x = left(c, PAD, y + LINE / 2.0, &size(row).replace(" HDR", ""), VALUE, t.fg);
                left(c, x, y + LINE / 2.0, &format!(" to {}", size(output)), LABEL, t.muted);
            });
            i += 2;
            continue;
        }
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
                        let start = right(c, width - PAD, y + 31.0, text, number, t.ok);
                        right(c, start - 5.0, y + 32.0, "with FG", LABEL, t.muted);
                    }
                });
            }
            Band::History(_) if label_of(row) == "Frame time" => {
                frame_graph(&mut stack, t, width, row, now, full);
            }
            Band::History(_) => {
                next = run(&|row| matches!(row.band, Band::History(_)) && label_of(row) != "Frame time");
                histories(&mut stack, t, width, &rows[i..next]);
            }
            Band::Rule => {
                stack.push(9.0, 18.0, move |c, y| {
                    let after = left(c, PAD, y + 10.0, &label_of(row).to_uppercase(), SECTION, t.accent);
                    c.fill(Rect::new(after + 8.0, y + 10.0, (end - after - 8.0).max(0.0), 1.0), t.line);
                });
            }
            Band::Meter { parts, mark, .. } => {
                stack.push(4.0, 9.0, move |c, y| {
                    let bar = Rect::new(PAD, y, width - 2.0 * PAD, 9.0);
                    c.surface(bar, 3.0, t.line);
                    let mut x = bar.x;
                    for &(share, colour) in parts {
                        let w = bar.width * f32::from(share) / f32::from(u16::MAX);
                        c.fill(Rect::new(x, bar.y, (w - 1.0).max(0.0), bar.height), Rgb(colour));
                        x += w;
                    }
                    if let Some(mark) = mark {
                        let at = bar.x + bar.width * f32::from(*mark) / f32::from(u16::MAX);
                        c.fill(Rect::new(at.min(bar.right() - 2.0), bar.y - 3.0, 2.0, bar.height + 6.0), t.accent);
                    }
                });
            }
            _ if is_low(row) => {
                next = run(&is_low);
                let lows = &rows[i..next];
                stack.push(8.0, 34.0, move |c, y| {
                    let column = (width - 2.0 * PAD) / 3.0;
                    for (n, row) in lows.iter().take(3).enumerate() {
                        let x = PAD + n as f32 * column;
                        left(c, x, y + 7.0, label_of(row), LABEL, t.muted);
                        let value = &row.spans[1].text;
                        let number = TextStyle::new(Face::Bold, 17.0);
                        // "<rate> fps <time> ms", or a time alone.
                        if let Some((rate, time)) = value.split_once("fps") {
                            let after = left(c, x, y + 25.0, rate.trim(), number, t.fg);
                            let time = fit(time.trim(), SMALL, (x + column - after - 5.0).max(0.0));
                            left(c, after + 4.0, y + 26.0, &time, SMALL, t.muted);
                        } else {
                            left(c, x, y + 25.0, value, number, t.fg);
                        }
                    }
                });
            }
            _ if is_legend(row) => {
                next = run(&is_legend);
                for (line, two) in rows[i..next].chunks(2).enumerate() {
                    stack.push(if line == 0 { 6.0 } else { 0.0 }, LINE, move |c, y| {
                        let column = (width - 2.0 * PAD - GUTTER) / 2.0;
                        for (n, row) in two.iter().enumerate() {
                            let x = PAD + n as f32 * (column + GUTTER);
                            let middle = y + LINE / 2.0;
                            c.rounded(Rect::new(x, middle - 4.0, 8.0, 8.0), 2.0, Rgb(tone(row.spans[0].tone)));
                            pair(c, t, x + 14.0, x + column, middle, &row.spans[0].text, &row.spans[1].text, t.fg);
                        }
                    });
                }
            }
            _ if percent_of(row).is_some() => {
                stack.push(1.0, LINE, move |c, y| {
                    let middle = y + LINE / 2.0;
                    let share = percent_of(row).unwrap_or(0.0) / 100.0;
                    let bar = Rect::new(PAD + 104.0, middle - 2.5, width - 2.0 * PAD - 104.0 - 48.0, 5.0);
                    c.surface(bar, 2.5, t.line);
                    let fill = bar.width * share.clamp(0.0, 1.0);
                    if fill > 0.0 {
                        c.surface(Rect::new(bar.x, bar.y, fill.max(5.0), bar.height), 2.5, t.accent);
                    }
                    left(c, PAD, middle, &row.spans[0].text, LABEL, t.muted);
                    let colour = value_colour(t, row.spans[1].tone);
                    right(c, end, middle, &row.spans[1].text, VALUE, colour);
                });
            }
            _ if row.spans.len() == 1 => {
                stack.push(0.0, 15.0, move |c, y| {
                    let text = fit(label_of(row), SMALL, width - 2.0 * PAD);
                    left(c, PAD, y + 7.5, &text, SMALL, t.muted);
                });
            }
            _ if row.spans.len() >= 2 => {
                let column = (width - 2.0 * PAD - GUTTER) / 2.0;
                let short = |row: &Row| {
                    is_stat(row) && measure(&row.spans[0].text, LABEL) + measure(&row.spans[1].text, VALUE) + 6.0 <= column
                };
                let second = rows.get(i + 1).filter(|second| short(row) && short(second));
                next = i + 1 + usize::from(second.is_some());
                stack.push(0.0, LINE, move |c, y| {
                    let middle = y + LINE / 2.0;
                    let first_end = if second.is_some() { PAD + column } else { end };
                    for (row, x, end) in std::iter::once((row, PAD, first_end))
                        .chain(second.map(|row| (row, PAD + column + GUTTER, end)))
                    {
                        let colour = value_colour(t, row.spans[1].tone);
                        pair(c, t, x, end, middle, &row.spans[0].text, &row.spans[1].text, colour);
                    }
                });
            }
            _ => {}
        }
        i = next;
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
fn compact(panel: &Panel, width: u32, height: u32) -> Option<Card> {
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
    let scale = (ui_scale(height) as f32 / 100.0)
        .min(width as f32 / (size.width + 2.0 * INSET))
        .min(height as f32 / (size.height + 2.0 * INSET));
    if scale < 0.5 {
        return None;
    }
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

/// The card for `panel` on a `width` x `height` output; `None` where it would
/// not be readable.
pub(super) fn draw(panel: &Panel, width: u32, height: u32) -> Option<Card> {
    if is_compact(panel) {
        return compact(panel, width, height);
    }
    let t = theme();
    // Only the short card has no section rules.
    let full = panel.rows.iter().any(|row| row.band == Band::Rule);
    let wide = if full { 316.0 } else { 280.0 };
    let stack = lay_out(panel, &t, wide, full);
    let size = Size::new(wide, stack.height + 12.0);
    let scale = (ui_scale(height) as f32 / 100.0)
        .min(width as f32 / (size.width + 2.0 * INSET))
        .min(height as f32 / (size.height + 2.0 * INSET));
    if scale < 0.5 {
        return None;
    }
    let mut c = Canvas::new(size, scale, t.bg);
    let build = panel
        .rows
        .iter()
        .find(|row| label_of(row) == "Build")
        .and_then(|row| row.spans.get(1))
        .map_or("", |span| span.text.trim_start_matches("Omega").trim());
    let brand = TextStyle::new(Face::Heading, 16.0);
    left(&mut c, PAD + 29.0, 23.0, "OMEGA", brand, t.fg);
    right(&mut c, wide - PAD, 23.0, build, LABEL, t.muted);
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
        if let Some(folder) = std::env::var_os("OMEGA_HUD_PREVIEW") {
            let mut out = format!("P6 {} {} 255\n", card.picture.width, card.picture.height).into_bytes();
            out.extend(card.picture.pixels.iter().flatten());
            std::fs::write(std::path::Path::new(&folder).join("compact.ppm"), out).unwrap();
        }
    }

    #[test]
    fn short_and_full_cards_fit_a_1080p_output() {
        let head = Row {
            band: Band::Head,
            spans: vec![span("60.0", Tone::Heading), span("FG 118", Tone::Now), span("16.7 ms", Tone::Value)],
        };
        let graph = |label: &str, base: u8, colour| Row {
            band: Band::History((0..240).map(|i| (if i % 71 == 30 { base.saturating_mul(2) } else { base + (i % 5) as u8 }, Tone::Rgb(colour))).collect()),
            spans: vec![span(label, Tone::Text)],
        };
        let rule = |title: &str| Row { band: Band::Rule, spans: vec![span(title, Tone::Dim)] };
        let bar = |shares: &[(u16, [u8; 3])], mark| Row {
            band: Band::Meter { parts: shares.to_vec(), mark: Some(mark), thick: 18 },
            spans: Vec::new(),
        };
        let legend = |name: &str, value: &str, colour| Row {
            band: Band::Plain,
            spans: vec![span(name, Tone::Rgb(colour)), span(value, Tone::Value)],
        };
        let text = |text: &str| Row { band: Band::Plain, spans: vec![span(text, Tone::Dim)] };
        let pink = [255, 79, 163];
        let cyan = [93, 235, 255];
        let mint = [90, 255, 186];
        let amber = [255, 184, 94];
        let short = Panel {
            columns: 30,
            rows: vec![head.clone(), graph("Frame time", 42, pink), row("Scene", "1280x720"), row("Output", "1920x1080"), row("1% low", " 36 fps   27.8 ms"), row("Build", "Omega v431 (c75b785)")],
        };
        let full = Panel {
            columns: 30,
            rows: vec![
                head, graph("Frame time", 42, pink),
                row("1% low", " 36 fps   27.8 ms"), row("0.1% low", "  9 fps    111 ms"), row("Longest", "340 ms"),
                rule("Game"), row("Console", "Series X"), row("Build", "Omega v431 (c75b785)"),
                rule("Picture"), row("Scene", "1280x720"), row("Output", "1920x1080"), row("DLSS", "Quality"), row("Frame gen", "2x  118.0 FPS"), row("Reflex", "On 21.4 ms"), row("Ray tracing", "Hardware (DXR)"),
                rule("GPU"), row("GPU busy", "14.2 ms"), row("Waits for GPU", "1.1 ms"), row("Draws", "6120"), row("Dropped/frame", "0"), row("Copy prep", "0.4 ms  12 MB"),
                bar(&[(21_000, cyan), (6_000, [255, 154, 94])], 65_000),
                legend("Prep", "10.7 ms", cyan), legend("GPU wait", "1.1 ms", [255, 154, 94]),
                rule("Memory"), row("Game RAM", "3.4 GB"), row("Shared", "0.6 GB"), row("VRAM", "used 5.3  target 13.0 GB"), row("DXGI budget", "14.9 GB"),
                bar(&[(10_000, cyan), (7_000, mint), (4_000, amber), (3_000, pink)], 58_000),
                legend("Streamed", "2.3 GB", cyan), legend("Ray tracing", "1.6 GB", mint), legend("Uploads", "0.9 GB", amber), legend("Driver", "0.7 GB", pink),
                row("Free RAM", "40.1/64 GB"), row("RAM + page file left", "51.0 GB"),
                rule("CPU"), row("CPU game", "24%"), row("CPU PC", "31%"), row("Busiest thread", "71%"), row("Shaders", "Ready"), row("Pipelines", "11720"),
                rule("Specs"), text("AMD Ryzen 9 9900X"), text("NVIDIA GeForce RTX 5080 16 GB"), text("Windows 11, driver 581.29"),
                rule("Graphs"), graph("FPS/60", 250, cyan), graph("CPU", 60, pink), graph("RAM/PC", 15, amber), graph("VRAM", 90, mint),
            ],
        };
        for (name, panel) in [("short", short), ("full", full)] {
            let card = draw(&panel, 1920, 1080).expect("fits");
            assert!(card.picture.height + 2 * card.inset <= 1080);
            assert!(card.round[0] > 0);
            assert!(draw(&panel, 120, 60).is_none());
            if let Some(folder) = std::env::var_os("OMEGA_HUD_PREVIEW") {
                let mut out = format!("P6 {} {} 255\n", card.picture.width, card.picture.height).into_bytes();
                out.extend(card.picture.pixels.iter().flatten());
                std::fs::write(std::path::Path::new(&folder).join(format!("{name}.ppm")), out).unwrap();
            }
        }
    }
}
