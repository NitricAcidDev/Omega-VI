//! Omega (runner-231): a `DefineShape3` read back into what it paints, for drawing a movie's
//! pictures outside the title (the start menu's buttons are the title's own prompts).
//!
//! Each fill and line style becomes a [`Layer`]: its paint and its edges, curves cut into short
//! lines. A fill's edges are every edge with the style on either side (an edge with it on both
//! sides twice), so filling them even-odd fills the style's areas. Layers come in the order a
//! movie draws them: each group of styles' fills, then its lines. Bitmap fills are not read.

/// What a layer is painted with.
#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    Solid([u8; 4]),
    /// A gradient: a point `(x, y)` of the shape, in twips, is `(g[0] x + g[1] y + g[2],
    /// g[3] x + g[4] y + g[5])` in the gradient's square (-16384 to 16384 each way), where a
    /// linear one runs left to right and a radial one out from the middle. Its stops are
    /// ratios (0 to 255) and colours.
    Gradient { radial: bool, to_gradient: [f64; 6], stops: Vec<(u8, [u8; 4])> },
    /// A bitmap fill: not drawn.
    Unread,
}

/// One fill or line style of a shape and its edges, in twips.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub paint: Paint,
    /// A line's width in twips; `None` for a fill.
    pub stroke: Option<f64>,
    pub segments: Vec<[[f64; 2]; 2]>,
}

/// Straight pieces a curve is cut into.
const CURVE_PIECES: u32 = 10;

struct Reader<'a> {
    bytes: &'a [u8],
    bit: usize,
}

impl Reader<'_> {
    fn bits(&mut self, count: u32) -> Option<u32> {
        let mut value = 0u32;
        for _ in 0..count {
            let byte = *self.bytes.get(self.bit / 8)?;
            value = (value << 1) | u32::from((byte >> (7 - self.bit % 8)) & 1);
            self.bit += 1;
        }
        Some(value)
    }

    fn signed(&mut self, count: u32) -> Option<i32> {
        let value = self.bits(count)?;
        if count == 0 {
            return Some(0);
        }
        let unused = 32 - count;
        Some((value << unused).cast_signed() >> unused)
    }

    /// A 16.16 fixed-point field of `count` bits.
    fn fixed(&mut self, count: u32) -> Option<f64> {
        Some(f64::from(self.signed(count)?) / 65536.0)
    }

    fn align(&mut self) {
        self.bit = self.bit.div_ceil(8) * 8;
    }

    fn byte(&mut self) -> Option<u8> {
        self.align();
        let byte = *self.bytes.get(self.bit / 8)?;
        self.bit += 8;
        Some(byte)
    }

    fn u16(&mut self) -> Option<u16> {
        Some(u16::from(self.byte()?) | (u16::from(self.byte()?) << 8))
    }

    fn rgba(&mut self) -> Option<[u8; 4]> {
        Some([self.byte()?, self.byte()?, self.byte()?, self.byte()?])
    }

    /// A count of styles: a byte, or `0xFF` and a `u16`.
    fn count(&mut self) -> Option<usize> {
        Some(match self.byte()? {
            0xFF => usize::from(self.u16()?),
            short => usize::from(short),
        })
    }

    /// A matrix, as `[scale x, rotate-skew 0, rotate-skew 1, scale y, x, y]`: a point `(x, y)`
    /// goes to `(sx x + r1 y + tx, r0 x + sy y + ty)`.
    fn matrix(&mut self) -> Option<[f64; 6]> {
        self.align();
        let (mut sx, mut sy, mut r0, mut r1) = (1.0, 1.0, 0.0, 0.0);
        if self.bits(1)? == 1 {
            let n = self.bits(5)?;
            sx = self.fixed(n)?;
            sy = self.fixed(n)?;
        }
        if self.bits(1)? == 1 {
            let n = self.bits(5)?;
            r0 = self.fixed(n)?;
            r1 = self.fixed(n)?;
        }
        let n = self.bits(5)?;
        let tx = f64::from(self.signed(n)?);
        let ty = f64::from(self.signed(n)?);
        self.align();
        Some([sx, r0, r1, sy, tx, ty])
    }

    fn fill(&mut self) -> Option<Paint> {
        Some(match self.byte()? {
            0x00 => Paint::Solid(self.rgba()?),
            kind @ (0x10 | 0x12 | 0x13) => {
                let [sx, r0, r1, sy, tx, ty] = self.matrix()?;
                let count = self.byte()? & 0x0F;
                let stops = (0..count).map(|_| Some((self.byte()?, self.rgba()?))).collect::<Option<Vec<_>>>()?;
                if kind == 0x13 {
                    self.u16()?;
                }
                let det = sx * sy - r1 * r0;
                if det.abs() < 1e-12 {
                    return Some(Paint::Unread);
                }
                let to_gradient = [sy / det, -r1 / det, (r1 * ty - sy * tx) / det, -r0 / det, sx / det, (r0 * tx - sx * ty) / det];
                Paint::Gradient { radial: kind != 0x10, to_gradient, stops }
            }
            0x40..=0x43 => {
                self.u16()?;
                self.matrix()?;
                Paint::Unread
            }
            _ => return None,
        })
    }

    /// The fill and line styles of a group: their paints, and the lines' widths.
    fn styles(&mut self) -> Option<(Vec<Paint>, Vec<(f64, Paint)>)> {
        let fills = (0..self.count()?).map(|_| self.fill()).collect::<Option<Vec<_>>>()?;
        let lines = (0..self.count()?)
            .map(|_| Some((f64::from(self.u16()?), Paint::Solid(self.rgba()?))))
            .collect::<Option<Vec<_>>>()?;
        Some((fills, lines))
    }
}

/// A group of styles and the edges drawn with each.
struct Group {
    fills: Vec<Layer>,
    lines: Vec<Layer>,
}

impl Group {
    fn new((fills, lines): (Vec<Paint>, Vec<(f64, Paint)>)) -> Self {
        Self {
            fills: fills.into_iter().map(|paint| Layer { paint, stroke: None, segments: Vec::new() }).collect(),
            lines: lines.into_iter().map(|(width, paint)| Layer { paint, stroke: Some(width.max(20.0)), segments: Vec::new() }).collect(),
        }
    }

    fn add(&mut self, styles: [u32; 3], segment: [[f64; 2]; 2]) {
        for fill in [styles[0], styles[1]] {
            if let Some(layer) = usize::try_from(fill).ok().and_then(|f| f.checked_sub(1)).and_then(|f| self.fills.get_mut(f)) {
                layer.segments.push(segment);
            }
        }
        if let Some(layer) = usize::try_from(styles[2]).ok().and_then(|l| l.checked_sub(1)).and_then(|l| self.lines.get_mut(l)) {
            layer.segments.push(segment);
        }
    }
}

/// What the `DefineShape3` body after its id paints. `None` when its fields cannot be read.
pub(super) fn read(bytes: &[u8]) -> Option<Vec<Layer>> {
    let mut r = Reader { bytes, bit: 0 };
    // The bounds: a 5-bit width, then four fields.
    let width = r.bits(5)?;
    r.bits(width * 4)?;
    let mut group = Group::new(r.styles()?);
    let mut done = Vec::new();
    r.align();
    let mut fill_bits = r.bits(4)?;
    let mut line_bits = r.bits(4)?;
    let (mut at, mut styles) = ([0.0f64; 2], [0u32; 3]);
    loop {
        if r.bits(1)? == 0 {
            let flags = r.bits(5)?;
            if flags == 0 {
                break;
            }
            if flags & 0b00001 != 0 {
                let n = r.bits(5)?;
                at = [f64::from(r.signed(n)?), f64::from(r.signed(n)?)];
            }
            if flags & 0b00010 != 0 {
                styles[0] = r.bits(fill_bits)?;
            }
            if flags & 0b00100 != 0 {
                styles[1] = r.bits(fill_bits)?;
            }
            if flags & 0b01000 != 0 {
                styles[2] = r.bits(line_bits)?;
            }
            if flags & 0b10000 != 0 {
                let next = Group::new(r.styles()?);
                done.push(std::mem::replace(&mut group, next));
                r.align();
                fill_bits = r.bits(4)?;
                line_bits = r.bits(4)?;
                styles = [0; 3];
            }
            continue;
        }
        let straight = r.bits(1)? == 1;
        let n = r.bits(4)? + 2;
        if straight {
            let (dx, dy) = if r.bits(1)? == 1 {
                (r.signed(n)?, r.signed(n)?)
            } else if r.bits(1)? == 1 {
                (0, r.signed(n)?)
            } else {
                (r.signed(n)?, 0)
            };
            let to = [at[0] + f64::from(dx), at[1] + f64::from(dy)];
            group.add(styles, [at, to]);
            at = to;
        } else {
            let (cx, cy, ax, ay) = (r.signed(n)?, r.signed(n)?, r.signed(n)?, r.signed(n)?);
            let control = [at[0] + f64::from(cx), at[1] + f64::from(cy)];
            let to = [control[0] + f64::from(ax), control[1] + f64::from(ay)];
            let mut from = at;
            for piece in 1..=CURVE_PIECES {
                let t = f64::from(piece) / f64::from(CURVE_PIECES);
                let u = 1.0 - t;
                let point = [
                    u * u * at[0] + 2.0 * u * t * control[0] + t * t * to[0],
                    u * u * at[1] + 2.0 * u * t * control[1] + t * t * to[1],
                ];
                group.add(styles, [from, point]);
                from = point;
            }
            at = to;
        }
    }
    done.push(group);
    let mut layers = Vec::new();
    for group in done {
        layers.extend(group.fills.into_iter().filter(|layer| !layer.segments.is_empty()));
        layers.extend(group.lines.into_iter().filter(|layer| !layer.segments.is_empty()));
    }
    Some(layers)
}
