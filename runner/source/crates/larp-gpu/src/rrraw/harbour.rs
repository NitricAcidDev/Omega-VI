//! A harbour at night to look at: small lamps on a far shore, mirrored in moving waves. No game data.
//! The water is told as the title tells it: the slopes a pixel can still hold, the rest as roughness.
#![allow(dead_code)]

pub(super) type V3 = [f32; 3];

pub(super) struct Random(pub u64);
impl Random {
    pub(super) fn new(seed: u64) -> Self { Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1) }
    pub(super) fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
    pub(super) fn pair(&mut self) -> [f32; 2] {
        let radius = (-2.0 * self.next().max(1e-7).ln()).sqrt();
        let (sin, cos) = (self.next() * std::f32::consts::TAU).sin_cos();
        [radius * cos, radius * sin]
    }
}

pub(super) const WAVES: usize = 32;

#[derive(Clone)]
pub(super) struct Waves { kx: [f32; WAVES], ky: [f32; WAVES], sx: [f32; WAVES], sy: [f32; WAVES], turn: [f32; WAVES], start: [f32; WAVES] }

fn cosine(x: f32) -> f32 {
    // A few parts in a thousand, and no branch.
    let t = x * std::f32::consts::FRAC_1_PI * 0.5;
    let t = t - (t + 0.5).floor();
    let a = t.abs();
    let y = 0.25 - a;
    let y = y * std::f32::consts::TAU;
    let y2 = y * y;
    y * (1.0 - y2 * (1.0 / 6.0 - y2 * (1.0 / 120.0 - y2 * (1.0 / 5040.0))))
}

impl Waves {
    /// Lengths from `longest` to `shortest` metres, with `steep` as the root mean square of the slopes.
    pub(super) fn new(longest: f32, shortest: f32, steep: f32, seed: u64) -> Self {
        let mut r = Random::new(seed);
        let mut w = Self { kx: [0.0; WAVES], ky: [0.0; WAVES], sx: [0.0; WAVES], sy: [0.0; WAVES], turn: [0.0; WAVES], start: [0.0; WAVES] };
        for i in 0..WAVES {
            let length = longest * (shortest / longest).powf((i as f32 + r.next() * 0.8) / (WAVES as f32 - 0.2));
            let way = 0.9 + r.pair()[0] * 0.75;
            let k = std::f32::consts::TAU / length;
            let slope = steep * (2.0 / WAVES as f32).sqrt();
            (w.kx[i], w.ky[i]) = (k * way.cos(), k * way.sin());
            (w.sx[i], w.sy[i]) = (slope * way.cos(), slope * way.sin());
            w.turn[i] = (9.81 * k + 7.3e-5 * k * k * k).sqrt();
            w.start[i] = r.next() * std::f32::consts::TAU;
        }
        w
    }

    /// The slope at a place, every wave in full.
    #[inline]
    pub(super) fn slope(&self, at: [f32; 2], time: f32) -> [f32; 2] {
        let (mut x, mut y) = (0.0, 0.0);
        for i in 0..WAVES {
            let c = cosine(self.kx[i] * at[0] + self.ky[i] * at[1] - self.turn[i] * time + self.start[i]);
            x += self.sx[i] * c; y += self.sy[i] * c;
        }
        [x, y]
    }

    /// The mean slope over a footprint of the two steps, and the square of what is left out.
    pub(super) fn told(&self, at: [f32; 2], steps: [[f32; 2]; 2], time: f32) -> ([f32; 2], f32) {
        let (mut x, mut y, mut left) = (0.0, 0.0, 0.0);
        for i in 0..WAVES {
            let a = self.kx[i] * steps[0][0] + self.ky[i] * steps[0][1];
            let b = self.kx[i] * steps[1][0] + self.ky[i] * steps[1][1];
            let keep = (-0.5 * 0.16 * (a * a + b * b)).exp();
            let c = keep * cosine(self.kx[i] * at[0] + self.ky[i] * at[1] - self.turn[i] * time + self.start[i]);
            x += self.sx[i] * c; y += self.sy[i] * c;
            left += (1.0 - keep * keep) * 0.5 * (self.sx[i] * self.sx[i] + self.sy[i] * self.sy[i]);
        }
        ([x, y], left)
    }
}

pub(super) struct Lamp { pub x: [f32; 2], pub z: [f32; 2], pub color: V3 }

pub(super) struct Shore { lamps: Vec<Lamp>, bins: Vec<Vec<u16>> }

pub(super) const SHORE: f32 = 180.0;
const LEFT: f32 = -400.0;
const BINS: usize = 800;

impl Shore {
    pub(super) fn new(seed: u64) -> Self {
        let mut r = Random::new(seed);
        let mut lamps = Vec::new();
        let tints = [[1.0, 0.45, 0.12], [1.0, 0.9, 0.75], [0.5, 0.9, 1.0], [0.55, 0.25, 1.0], [0.2, 1.0, 0.35], [1.0, 0.25, 0.3]];
        // Street and boat lamps: two hands wide to a metre.
        for i in 0..260 {
            let x = LEFT + 800.0 * (i as f32 + r.next()) / 260.0;
            let z = 2.0 + 9.0 * r.next() * r.next() + if i % 7 == 0 { 14.0 * r.next() } else { 0.0 };
            let half = 0.12 + 0.35 * r.next() * r.next();
            let tint: V3 = tints[(r.next() * 6.0) as usize % 6];
            let bright = 25.0 + 90.0 * r.next();
            lamps.push(Lamp { x: [x - half, x + half], z: [z - half, z + half], color: tint.map(|c| c * bright) });
        }
        // Lit walls: large and dim.
        for i in 0..34 {
            let x = LEFT + 800.0 * (i as f32 + r.next()) / 34.0;
            let (wide, high) = (3.0 + 9.0 * r.next(), 4.0 + 22.0 * r.next());
            let tint: V3 = tints[(r.next() * 6.0) as usize % 6];
            let bright = 0.15 + 1.2 * r.next() * r.next();
            lamps.push(Lamp { x: [x - wide, x + wide], z: [3.0, 3.0 + high], color: tint.map(|c| c * bright) });
        }
        // The bright wheel: tall and wide enough to be seen as a column.
        lamps.push(Lamp { x: [-34.0, -22.0], z: [3.0, 40.0], color: [5.0, 5.6, 4.8] });
        let mut bins = vec![Vec::new(); BINS];
        for (n, lamp) in lamps.iter().enumerate() {
            let from = ((lamp.x[0] - LEFT).floor().max(0.0)) as usize;
            let to = ((lamp.x[1] - LEFT).floor().max(0.0)) as usize;
            for bin in bins.iter_mut().take((to + 1).min(BINS)).skip(from) { bin.push(n as u16); }
        }
        Self { lamps, bins }
    }

    /// What a ray from a place on the water meets, and how far away: below zero for the sky.
    #[inline]
    pub(super) fn seen(&self, at: [f32; 2], way: V3) -> (V3, f32) {
        let up = way[2].max(0.0);
        let sky = [0.0035 + 0.002 * up, 0.0045 + 0.002 * up, 0.008 + 0.004 * up];
        if way[1] <= 1e-3 { return (sky, -1.0); }
        let far = (SHORE - at[1]) / way[1];
        let (x, z) = (at[0] + way[0] * far, way[2] * far);
        if z < 0.0 { return ([0.001; 3], far * 0.5); }
        let bin = (x - LEFT).floor();
        if (0.0..BINS as f32).contains(&bin) {
            for &n in &self.bins[bin as usize] {
                let l = &self.lamps[n as usize];
                if x >= l.x[0] && x < l.x[1] && z >= l.z[0] && z < l.z[1] { return (l.color, far); }
            }
        }
        if z < 12.0 { return ([0.0012, 0.0014, 0.002], far); }
        (sky, -1.0)
    }
}

#[derive(Clone, Copy)]
pub(super) struct View { pub size: [usize; 2], pub focal: f32, pub place: V3, pub pitch: f32, pub yaw: f32, pub jitter: [f32; 2] }

impl View {
    /// Right, up and forward in the world: x along the shore, y out to it, z up.
    pub(super) fn axes(&self) -> [V3; 3] {
        let (sp, cp) = self.pitch.sin_cos();
        let (sy, cy) = self.yaw.sin_cos();
        [[cy, -sy, 0.0], [sy * sp, cy * sp, cp], [sy * cp, cy * cp, -sp]]
    }
    /// The way through a place in the picture, in pixels.
    pub(super) fn way(&self, axes: &[V3; 3], x: f32, y: f32) -> V3 {
        let a = (x - self.size[0] as f32 * 0.5) / self.focal;
        let b = (self.size[1] as f32 * 0.5 - y) / self.focal;
        unit(std::array::from_fn(|i| a * axes[0][i] + b * axes[1][i] + axes[2][i]))
    }
}

pub(super) fn dot(a: V3, b: V3) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
pub(super) fn unit(v: V3) -> V3 { let l = dot(v, v).sqrt(); v.map(|x| x / l) }

#[derive(Clone, Copy, Default)]
pub(super) struct Texel { pub water: bool, pub slope: [f32; 2], pub rough: f32, pub facet: [f32; 2], pub color: V3, pub hit: f32, pub depth: f32, pub fresnel: f32 }

pub(super) fn fresnel(cos: f32) -> f32 { 0.02 + 0.98 * (1.0 - cos.clamp(0.0, 1.0)).powi(5) }

/// One ray from the water at a slope: its light and its length.
#[inline]
pub(super) fn mirrored(shore: &Shore, way: V3, at: [f32; 2], slope: [f32; 2]) -> (V3, f32) {
    let n = unit([-slope[0], -slope[1], 1.0]);
    let turn = 2.0 * dot(way, n);
    let back: V3 = std::array::from_fn(|i| way[i] - turn * n[i]);
    shore.seen(at, back)
}

pub(super) struct World { pub waves: Waves, pub shore: Shore }

impl World {
    /// A pixel as the title has it: one random ray by the roughness.
    pub(super) fn texel(&self, view: &View, axes: &[V3; 3], x: usize, y: usize, time: f32, noise: f32, random: &mut Random) -> Texel {
        let place = [x as f32 + 0.5 + view.jitter[0], y as f32 + 0.5 + view.jitter[1]];
        let way = view.way(axes, place[0], place[1]);
        let shake = random.pair();
        if way[2] > -1e-3 { let (color, hit) = self.shore.seen([view.place[0], view.place[1]], way); return Texel { color, hit, ..Texel::default() }; }
        let far = view.place[2] / -way[2];
        let at = [view.place[0] + way[0] * far, view.place[1] + way[1] * far];
        if at[1] > SHORE - 0.5 { let (color, hit) = self.shore.seen([view.place[0], view.place[1]], [way[0], way[1], 0.001]); return Texel { color, hit, ..Texel::default() }; }
        let step = far / view.focal;
        let flat = unit([way[0], way[1], 0.0]);
        let steps = [[-flat[1] * step, flat[0] * step], [flat[0] * step / -way[2], flat[1] * step / -way[2]]];
        let (mut slope, left) = self.waves.told(at, steps, time);
        if noise > 0.0 {
            // The title mixes a random slope in where its textures are seen from far.
            let part = ((step / -way[2] / 0.03).max(1.0).log2() / 8.0).min(1.0) * noise * left.sqrt();
            let more = random.pair();
            slope = [slope[0] + more[0] * part, slope[1] + more[1] * part];
        }
        let rough = ((0.75 * (2.0 * left).sqrt()).sqrt().min(1.0) * 63.0).round() / 63.0;
        let alpha = (rough * rough).max(0.001);
        let spread = alpha * std::f32::consts::FRAC_1_SQRT_2;
        let facet = [slope[0] + shake[0] * spread, slope[1] + shake[1] * spread];
        let (color, hit) = mirrored(&self.shore, way, at, facet);
        let n = unit([-slope[0], -slope[1], 1.0]);
        Texel { water: true, slope, rough, facet, color, hit, depth: far * dot(way, axes[2]), fresnel: fresnel(-dot(way, n)) }
    }

    /// What a pixel of a picture `scale` times the size shows with `rays` rays through all of it.
    pub(super) fn truth(&self, view: &View, axes: &[V3; 3], x: usize, y: usize, scale: f32, rays: u32, time: f32, random: &mut Random) -> V3 {
        let mut sum = [0.0f32; 3];
        let side = (rays as f32).sqrt().round() as u32;
        for i in 0..side * side {
            let u = ((i % side) as f32 + random.next()) / side as f32;
            let v = ((i / side) as f32 + random.next()) / side as f32;
            let way = view.way(axes, (x as f32 + u) / scale, (y as f32 + v) / scale);
            let c = if way[2] > -1e-3 { self.shore.seen([view.place[0], view.place[1]], way).0 } else {
                let far = view.place[2] / -way[2];
                let at = [view.place[0] + way[0] * far, view.place[1] + way[1] * far];
                if at[1] > SHORE - 0.5 { self.shore.seen([view.place[0], view.place[1]], [way[0], way[1], 0.001]).0 } else {
                    let slope = self.waves.slope(at, time);
                    let n = unit([-slope[0], -slope[1], 1.0]);
                    mirrored(&self.shore, way, at, slope).0.map(|c| c * fresnel(-dot(way, n)))
                }
            };
            for k in 0..3 { sum[k] += c[k]; }
        }
        sum.map(|c| c / (side * side) as f32)
    }
}
