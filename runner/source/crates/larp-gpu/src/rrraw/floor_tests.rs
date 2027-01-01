//! One noisy reflection field, five independent RR histories. No game input.
use super::tests::{Fixture, READ, bytes_u16, bytes_u32, packed};
use super::*;
use crate::dlss::offline::{Frame, Offline};
use crate::primitive::half_to_f32;
use crate::rrraw::{
    glow,
    harbour::{Random, V3, View, dot, unit},
    hit::{self, Camera},
    reuse,
};
use windows::core::Interface;

const SIZE: [u32; 2] = [640, 360];
const OUT: [u32; 2] = [960, 540];
const W: usize = SIZE[0] as usize;
const H: usize = SIZE[1] as usize;
const WIDTH: usize = OUT[0] as usize;
const HEIGHT: usize = OUT[1] as usize;
const UAV: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
const NEAR: f32 = 0.1;
const ROUGH: [f32; 3] = [0.15, 0.3, 0.45];
const TONE: f32 = 0.01;
const FRAMES: usize = 40;
const LAST: usize = 6;

fn camera(view: &View) -> Camera {
    let [right, up, forward] = view.axes();
    let row = |v: V3| [v[0], v[1], v[2], 0.0];
    let view_to_world = [row(right), row(up), row(forward.map(|x| -x)), [0.0, 0.0, 0.0, 1.0]];
    let size = view.size.map(|n| n as f32);
    Camera {
        // A turn: its transpose turns back.
        world_to_view: std::array::from_fn(|r| std::array::from_fn(|c| view_to_world[c][r])),
        view_to_world,
        position: view.place,
        projection: [
            [2.0 * view.focal / size[0], 0.0, 0.0, 0.0],
            [0.0, 2.0 * view.focal / size[1], 0.0, 0.0],
            [0.0, 0.0, 0.0, -1.0],
            [0.0, 0.0, NEAR, 0.0],
        ],
        jitter: [2.0 * view.jitter[0] / size[0], -2.0 * view.jitter[1] / size[1]],
    }
}

fn across<T: Send>(count: usize, make: impl Fn(usize, &mut Random) -> T + Sync, seed: u64) -> Vec<T> {
    let (threads, make) = (8, &make);
    let part = count.div_ceil(threads);
    std::thread::scope(|scope| {
        let parts: Vec<_> = (0..threads)
            .map(|t| {
                scope.spawn(move || {
                    let mut random = Random::new(seed * 64 + t as u64 + 1);
                    (t * part..((t + 1) * part).min(count))
                        .map(|i| make(i, &mut random))
                        .collect::<Vec<T>>()
                })
            })
            .collect();
        parts.into_iter().flat_map(|part| part.join().unwrap()).collect()
    })
}

// Same projection as the harbour. Rotation about the eye gives the same lookup
// at the floor and anywhere farther along the sight line in the virtual image.
fn project(d: V3, [right, up, ahead]: &[V3; 3], focal: f32) -> [f32; 2] {
    let scale = focal / dot(d, *ahead);
    [320.0 + dot(d, *right) * scale, 180.0 - dot(d, *up) * scale]
}

#[derive(Clone, Copy)]
struct Lamp {
    x: f32,
    z: f32,
    radius: f32,
    extra: f32,
}

const ROOM: f32 = 0.0625;

fn lamps() -> [Lamp; 3] {
    // Disc diameters at the wall's nominal distance. Preserve each pane's
    // integrated radiance above the room, including the projected area in truth().
    [(-2.0, 4.6, 0.3f32), (0.0, 3.4, 0.6), (2.0, 2.2, 1.0)].map(|(x, z, degrees)| {
        let radius = 12.0 * (degrees.to_radians() * 0.5).tan();
        let extra = (8.0 - ROOM) * 0.72 * 1.24 / (std::f32::consts::PI * radius * radius);
        Lamp { x, z, radius, extra }
    })
}

#[derive(Clone, Copy)]
struct Scene {
    name: &'static str,
    rough: [f32; 3],
    lamps: Option<[Lamp; 3]>,
}

struct Floor {
    rough: f32,
    d: V3,
    x: f32,
    to_wall: f32,
    strip: usize,
    spec: f32,
    albedo: f32,
}

impl Floor {
    fn at(d: V3, reference: &[V3; 3], focal: f32, scene: Scene) -> Self {
        let far = -1.6 / d[2];
        // Paint the grid in the starting projection so joints stay on the floor during a turn.
        let [x, y] = project(d, reference, focal);
        let joint = x.rem_euclid(40.0) < 1.5 || y.rem_euclid(40.0) < 1.5;
        let spec = 0.04 + 0.96 * (1.0 + d[2]).powi(5);
        let strip = ((y / 120.0) as usize).min(2);
        Self {
            rough: scene.rough[strip],
            d,
            x: d[0] * far,
            to_wall: 12.0 - d[1] * far,
            strip,
            spec: if joint { spec * 0.25 } else { spec },
            albedo: if joint { 0.04 } else { 0.16 },
        }
    }

    fn shown(&self, light: f32) -> f32 {
        self.albedo * 0.025 + self.spec * light
    }

    // Two panes on the wall y = 12. Rays below the floor or away from
    // the wall see the dark room. Return incident light and distance.
    fn ray(&self, h: V3, lamps: Option<&[Lamp; 3]>) -> (f32, f32) {
        let k = -2.0 * dot(self.d, h);
        let y = self.d[1] + k * h[1];
        let z = self.d[2] + k * h[2];
        if y <= 0.0 || z <= 0.0 {
            return (0.0, -1.0);
        }
        let t = self.to_wall / y;
        let x = self.x + t * (self.d[0] + k * h[0]);
        if let Some(lamps) = lamps {
            let light = lamps
                .iter()
                .find(|lamp| (x - lamp.x).powi(2) + (t * z - lamp.z).powi(2) < lamp.radius.powi(2))
                .map_or(ROOM, |lamp| ROOM + lamp.extra);
            return (light, t.min(65504.0));
        }
        let window = (x + 2.0).abs() < 0.36 && (t * z - 4.6).abs() < 0.62
            || (x - 2.0).abs() < 0.36 && (t * z - 2.2).abs() < 0.62;
        (if window { 8.0 } else { 0.0625 }, t.min(65504.0))
    }
}

// GGX normal distribution, alpha = perceptual roughness squared.
fn facet(rough: f32, u: f32, v: f32) -> V3 {
    let slope = rough * rough * (u / (1.0 - u).max(f32::EPSILON)).sqrt();
    let (s, c) = (std::f32::consts::TAU * v).sin_cos();
    unit([slope * c, slope * s, 1.0])
}

fn oct(h: V3) -> u32 {
    let scale = 1.0 / (h[0].abs() + h[1].abs() + h[2]);
    let pack = |a: f32| ((a * scale + 1.0) * 2047.5).round() as u32;
    pack(h[0]) | (pack(h[1]) << 12)
}

struct Pixel {
    floor: Floor,
    word: u32,
    light: f32,
    hit: f32,
    pdf: f32,
    depth: f32,
    motion: [f32; 2],
}

fn trace(scene: Scene, now: &View, then: &View, reference: &[V3; 3], seed: u64) -> Vec<Pixel> {
    let (axes, past) = (now.axes(), then.axes());
    across(
        W * H,
        |i, rng| {
            let x = (i % W) as f32 + 0.5 + now.jitter[0];
            let y = (i / W) as f32 + 0.5 + now.jitter[1];
            let d = now.way(&axes, x, y);
            let floor = Floor::at(d, reference, now.focal, scene);
            let rough = floor.rough;
            let h = facet(rough, rng.next(), rng.next());
            let (light, hit) = floor.ray(h, scene.lamps.as_ref());
            let a2 = rough.powi(4);
            let density = a2 / (std::f32::consts::PI * (1.0 + h[2] * h[2] * (a2 - 1.0)).powi(2));
            let pdf = density * h[2] / (4.0 * dot(d, h).abs().max(1e-6));
            let [px, py] = project(d, &past, now.focal);
            let depth = NEAR * -d[2] / (1.6 * dot(d, axes[2]));
            Pixel {
                floor,
                word: oct(h),
                light,
                hit,
                pdf,
                depth,
                motion: [px - x, py - y],
            }
        },
        seed,
    )
}

fn half(x: f32) -> u16 {
    let bits = x.abs().to_bits();
    let sign = if x < 0.0 { 0x8000 } else { 0 };
    if bits < 0x3880_0000 {
        sign | (x.abs() * 16777216.0).round() as u16
    } else {
        sign | ((bits + 4096 - 0x3800_0000) >> 13).min(0x7bff) as u16
    }
}

fn halves<const N: usize>(values: impl Iterator<Item = [f32; N]>) -> Vec<u8> {
    bytes_u16(values.flatten().map(half))
}

fn grey(c: f32) -> [f32; 4] {
    [c, c, c, 1.0]
}

fn samples(f: &mut Fixture, values: &[f32]) -> ID3D12Resource {
    let data = bytes_u32(values.iter().map(|&v| {
        let h = u32::from(half(v));
        let rg = (h + 8) >> 4;
        rg | (rg << 11) | (((h + 16) >> 5) << 22)
    }));
    f.texture(SIZE, DXGI_FORMAT_R11G11B10_FLOAT, 4, &data, READ, false)
}

struct Surface {
    rays: ID3D12Resource,
    material: ID3D12Resource,
    exposure: ID3D12Resource,
    depth: ID3D12Resource,
}

impl Surface {
    fn new(f: &mut Fixture, pixels: &[Pixel]) -> Self {
        let normal = oct([0.0, 0.0, 1.0]);
        let [r, g, b, _] = normal.to_le_bytes().map(|x| f32::from(x) / 255.0);
        let ground = bytes_u32(pixels.iter().flat_map(|p| [r, g, b, p.floor.rough].map(f32::to_bits)));
        Self {
            rays: f.texture(
                SIZE,
                DXGI_FORMAT_R32_UINT,
                4,
                &bytes_u32(pixels.iter().map(|p| p.word)),
                READ,
                false,
            ),
            material: f.texture(SIZE, DXGI_FORMAT_R32G32B32A32_FLOAT, 16, &ground, READ, false),
            exposure: f.texture([1, 1], DXGI_FORMAT_R32_FLOAT, 4, &1.0f32.to_le_bytes(), READ, false),
            depth: f.texture(
                SIZE,
                DXGI_FORMAT_R32_FLOAT,
                4,
                &bytes_u32(pixels.iter().map(|p| p.depth.to_bits())),
                GUIDES_READ,
                false,
            ),
        }
    }

    fn share(
        &self,
        f: &mut Fixture,
        pass: &ComputePass,
        kept: &reuse::Kept,
        now: &View,
        pixels: &[Pixel],
        own: &[f32],
        frame: u64,
    ) -> Vec<f32> {
        let samples = samples(f, own);
        let distance = f.texture(
            SIZE,
            DXGI_FORMAT_R16G16_FLOAT,
            4,
            &halves(pixels.iter().map(|p| [p.hit, p.pdf])),
            READ,
            false,
        );
        let clock = hit::make_buffer(
            &f.device,
            16,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_FLAG_NONE,
            D3D12_RESOURCE_STATE_COMMON,
        )
        .unwrap();
        let trace = reuse::Trace {
            distance,
            words: self.rays.clone(),
            stamp: hit::boot_stamp(&f.device).unwrap(),
            clock,
        };
        let native = hit::list2(&f.list).unwrap();
        hit::present_on(&native, &trace.clock, frame);
        hit::mark_boot_on(
            &native,
            &trace.stamp,
            &trace.clock,
            camera(now),
            hit::View {
                frame,
                depth_serial: 1,
                render: SIZE,
            },
            false,
        );
        hit::present_on(&native, &trace.clock, frame);

        let [right, up, ahead] = now.axes();
        let mut eye = [-NEAR, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        for i in 0..3 {
            let center = ahead[i] + (right[i] * now.jitter[0] - up[i] * now.jitter[1]) / now.focal;
            eye[2 + 3 * i..5 + 3 * i].copy_from_slice(&[
                right[i] * 320.0 / now.focal,
                up[i] * 180.0 / now.focal,
                center,
            ]);
        }
        let inputs = reuse::Inputs {
            samples: &samples,
            trace: &trace,
            depth: &self.depth,
            material: &self.material,
            material_srv: None,
            exposure: &self.exposure,
            exposure_srv: None,
            scales: Constants::Cpu([1.0]),
            tone: Constants::Cpu([TONE]),
            eye: Constants::Cpu(eye),
        };
        let (reads, writes, words) = reuse::step(kept, inputs, SIZE).unwrap();
        f.dispatch(pass, &reads, &writes, &words, groups(SIZE, 8), OutputState::Read);
        let read = f.read(&kept.light, 4, GUIDES_READ);
        f.run();
        read.u32_words()
            .iter()
            .map(|&w| half_to_f32(((w & 2047) << 4) as u16))
            .collect()
    }

    fn energy(
        &self,
        device: &ID3D12Device,
        pass: &ComputePass,
        light: &[f32],
        shared: bool,
        glow: Option<(&ComputePass, &mut glow::Kept, &View, &[Pixel], u64)>,
    ) -> Vec<f32> {
        let mut f = Fixture::on_device(device.clone());
        let samples = samples(&mut f, light);
        let target = f.texture(SIZE, DXGI_FORMAT_R32_UINT, 4, &vec![0; W * H * 4], UAV, true);
        let inputs = Inputs {
            samples: &samples,
            shared,
            rays: &self.rays,
            ray_grid: SIZE,
            material: &self.material,
            material_srv: None,
            exposure: &self.exposure,
            exposure_srv: None,
        };
        let params = Params {
            scales: Constants::Cpu([1.0, 1.0]),
            frame: Constants::Cpu([TONE, TONE, 8.0]),
            keep_mask: 0x444,
            force_unit_factor: 0.0,
            tint: 1.0,
        };
        let (reads, writes, words) = bindings(inputs, [packed(&target); 2], SIZE, params).unwrap();
        if let Some((resolve, kept, now, pixels, frame)) = glow {
            let distance = f.texture(
                SIZE,
                DXGI_FORMAT_R16G16_FLOAT,
                4,
                &halves(pixels.iter().map(|p| [p.hit, p.pdf])),
                READ,
                false,
            );
            let inputs = glow::Inputs {
                camera: camera(now),
                depth: &self.depth,
                distance: &distance,
            };
            glow::dispatch(&mut f, [pass, resolve], kept, frame, 0, inputs, reads, writes, words);
        } else {
            f.dispatch(pass, &reads, &writes, &words, groups(SIZE, 16), OutputState::Uav);
        }
        let read = f.read(&target, 4, UAV);
        f.run();
        read.u32_words()
            .iter()
            .map(|&w| (w & 511) as f32 * 2f32.powi((w >> 27) as i32 - 24))
            .collect()
    }
}

fn clean(
    cleaner: &mut Offline,
    picture: &ID3D12Resource,
    surface: &Surface,
    now: &View,
    pixels: &[Pixel],
    light: &[f32],
    measure: bool,
) -> Option<Vec<f32>> {
    let mut f = Fixture::on_device(crate::host::host().unwrap().device.clone());
    let mut full = |data: Vec<u8>| f.texture(SIZE, DXGI_FORMAT_R16G16B16A16_FLOAT, 8, &data, GUIDES_READ, false);
    let color = full(halves(pixels.iter().zip(light).map(|(p, &c)| grey(p.floor.shown(c)))));
    let albedo = full(halves(pixels.iter().map(|p| grey(p.floor.albedo))));
    let specular = full(halves(pixels.iter().map(|p| grey(p.floor.spec))));
    let normals = full(halves(pixels.iter().map(|p| [0.0, 0.0, 1.0, p.floor.rough])));
    let hit = f.texture(
        SIZE,
        DXGI_FORMAT_R16_FLOAT,
        2,
        &halves(pixels.iter().map(|p| [if p.hit < 0.0 { 65504.0 } else { p.hit }])),
        GUIDES_READ,
        false,
    );
    let vectors = f.texture(
        SIZE,
        DXGI_FORMAT_R16G16_FLOAT,
        4,
        &halves(pixels.iter().map(|p| p.motion)),
        GUIDES_READ,
        false,
    );
    cleaner.clean(
        f.list.as_raw(),
        &Frame {
            color: &color,
            output: picture,
            depth: &surface.depth,
            vectors: &vectors,
            albedo: &albedo,
            specular: &specular,
            normals: &normals,
            hit: &hit,
            mirrored: Some(&vectors),
            camera: camera(now),
        },
    );
    let read = measure.then(|| f.read(picture, 8, UAV));
    f.run();
    read.map(|r| {
        r.u16_words()
            .chunks_exact(4)
            .map(|c| {
                let [r, g, b] = [c[0], c[1], c[2]].map(half_to_f32);
                0.2126 * r + 0.7152 * g + 0.0722 * b
            })
            .collect()
    })
}

// Integrate GGX half-vector density transformed to reflected directions,
// then to wall area (cosine / distance squared). Equal-area spiral disc samples.
fn lamp_truth(floor: &Floor, discs: &[[[f32; 2]; 64]; 3]) -> f32 {
    let a2 = floor.rough.powi(4);
    let mut sum = 0.0;
    for &[x, z] in discs.iter().flatten() {
        let to = [x - floor.x, floor.to_wall, z];
        let inv = 1.0 / dot(to, to).sqrt();
        let l = to.map(|x| x * inv);
        let h = unit(std::array::from_fn(|i| l[i] - floor.d[i]));
        let density = a2 / (std::f32::consts::PI * (1.0 + h[2] * h[2] * (a2 - 1.0)).powi(2));
        sum += density * h[2] * l[1] * inv * inv / (4.0 * dot(l, h).max(1e-6));
    }
    sum * ((8.0 - ROOM) * 0.72 * 1.24 / 64.0)
}

// Reuse stratified sets of directions to keep trigonometry out of the
// 512-ray inner loop. Each output pixel picks its set independently.
fn truth(scene: Scene, view: View, reference: &[V3; 3]) -> Vec<(usize, f32)> {
    let mut random = Random::new(90210);
    let discs = scene.lamps.map(|lamps| {
        lamps.map(|lamp| {
            std::array::from_fn(|i| {
                let r = lamp.radius * ((i as f32 + 0.5) / 64.0).sqrt();
                let (s, c) = (i as f32 * 2.3999631).sin_cos();
                [lamp.x + r * c, lamp.z + r * s]
            })
        })
    });
    // Deterministic quadrature for the dark wall, excluding all lamp light.
    let wall = scene
        .rough
        .map(|rough| std::array::from_fn::<_, 256, _>(|i| facet(rough, (i as f32 + 0.5) / 256.0, i as f32 * 0.618034)));
    let sets = scene.lamps.is_none().then(|| {
        scene.rough.map(|rough| {
            (0..128)
                .map(|_| {
                    (0..512)
                        .map(|j| {
                            facet(
                                rough,
                                ((j % 16) as f32 + random.next()) / 16.0,
                                ((j / 16) as f32 + random.next()) / 32.0,
                            )
                        })
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        })
    });
    let axes = view.axes();
    across(
        WIDTH * HEIGHT,
        |i, rng| {
            let x = (i % WIDTH) as f32 + 0.5;
            let y = (i / WIDTH) as f32 + 0.5;
            let floor = Floor::at(view.way(&axes, x / 1.5, y / 1.5), reference, view.focal, scene);
            if let Some(discs) = &discs {
                let visible = wall[floor.strip]
                    .iter()
                    .filter(|&&h| {
                        let k = -2.0 * dot(floor.d, h);
                        floor.d[1] + k * h[1] > 0.0 && floor.d[2] + k * h[2] > 0.0
                    })
                    .count();
                let light = ROOM * visible as f32 / 256.0 + lamp_truth(&floor, discs);
                return (floor.strip, floor.shown(light));
            }
            let rays = &sets.as_ref().unwrap()[floor.strip][(rng.next() * 128.0) as usize];
            let light = rays.iter().map(|&h| floor.ray(h, None).0).sum::<f32>() / 512.0;
            (floor.strip, floor.shown(light))
        },
        801,
    )
}

fn display(c: f32) -> f32 {
    let c = c.max(0.0) * 1.6;
    (c / (1.0 + c)).powf(1.0 / 2.2)
}

fn save(name: &str, image: &[f32]) {
    let Some(folder) = std::env::var_os("OMEGA_TEST_PICTURES") else {
        return;
    };
    let mut raw = Vec::new();
    for row in image.chunks_exact(WIDTH) {
        raw.push(0);
        raw.extend(row.iter().map(|&c| (display(c) * 255.0) as u8));
    }
    let mut buf = vec![0; zlib_rs::compress_bound(raw.len())];
    let (data, rc) = zlib_rs::compress_slice(&mut buf, &raw, zlib_rs::DeflateConfig::new(3));
    if rc != zlib_rs::ReturnCode::Ok {
        panic!("PNG compression failed: {rc:?}");
    }
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8; 4], bytes: &[u8]| {
        png.extend((bytes.len() as u32).to_be_bytes());
        let start = png.len();
        png.extend(kind);
        png.extend(bytes);
        let crc = zlib_rs::crc32::crc32(0, &png[start..]);
        png.extend(crc.to_be_bytes());
    };
    let mut header = [0; 13];
    header[..4].copy_from_slice(&OUT[0].to_be_bytes());
    header[4..8].copy_from_slice(&OUT[1].to_be_bytes());
    header[8] = 8; // grayscale
    chunk(b"IHDR", &header);
    chunk(b"IDAT", data);
    chunk(b"IEND", &[]);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(std::path::Path::new(&folder).join(format!("{name}.png")), png).unwrap();
}

#[derive(Default)]
struct Stats {
    error: f64,
    step: f64,
    boil: f64,
    light: f64,
    truth: f64,
    pixels: usize,
    pairs: usize,
    triples: usize,
    spikes: usize,
    boxes: usize,
}

impl Stats {
    // Linear luminance RMS. Compare the same screen pixels (including real
    // motion), and only whole 8x8 boxes within one strip in both frames.
    fn measure(frames: &[Vec<f32>], truth: &[Vec<(usize, f32)>]) -> [Self; 3] {
        let mut strips = [Self::default(), Self::default(), Self::default()];
        for (n, frame) in frames.iter().enumerate() {
            for (i, &c) in frame.iter().enumerate() {
                let (strip, target) = truth[n][i];
                let s = &mut strips[strip];
                s.error += f64::from(c - target).powi(2);
                s.light += f64::from(c);
                s.truth += f64::from(target);
                s.pixels += 1;
                if n > 0 && n + 1 < frames.len() {
                    s.triples += 1;
                    let beside = display(frames[n - 1][i].max(frames[n + 1][i]));
                    s.spikes += usize::from(display(c) > beside + 0.1);
                }
                if n > 0 && truth[n - 1][i].0 == strip {
                    s.step += f64::from(c - frames[n - 1][i]).powi(2);
                    s.pairs += 1;
                }
            }
            if n == 0 {
                continue;
            }
            for y in (0..=HEIGHT - 8).step_by(8) {
                'block: for x in (0..=WIDTH - 8).step_by(8) {
                    let strip = truth[n][y * WIDTH + x].0;
                    let mut delta = 0.0;
                    for yy in y..y + 8 {
                        for i in yy * WIDTH + x..yy * WIDTH + x + 8 {
                            if truth[n][i].0 != strip || truth[n - 1][i].0 != strip {
                                continue 'block;
                            }
                            delta += f64::from(frame[i] - frames[n - 1][i]);
                        }
                    }
                    strips[strip].boil += (delta / 64.0).powi(2);
                    strips[strip].boxes += 1;
                }
            }
        }
        strips
    }
}

#[test]
#[ignore = "needs LARP_DLSS_PATH; run in a process of its own"]
fn rrraw_the_floor_through_ray_reconstruction() {
    let device = &crate::host::host().unwrap().device;
    let fixture = Fixture::on_device(device.clone());
    let plain = fixture.pass(ROOT, PACKING, SOURCE);
    let dots = fixture.pass(ROOT, &format!("{DOTS}{PACKING}"), SOURCE);
    // reuse::ROOT is private to the pass.
    let share = fixture.pass("RootConstants(num32BitConstants=20, b0), DescriptorTable(SRV(t0, numDescriptors=11), UAV(u0, numDescriptors=2))",
        "", reuse::SOURCE);
    let mut random = Random::new(5);
    let shakes: Vec<_> = (0..32).map(|_| [random.next() - 0.5, random.next() - 0.5]).collect();
    let gather = fixture.pass(COUNTS_ROOT, glow::gather_helpers(), SOURCE);
    let resolve = fixture.pass(glow::ROOT, PACKING, glow::SOURCE);
    let names = ["own", "dots", "reuse", "reuse-dots", "glow"];
    let mut glow_ok = true;
    // No way carries all the light of a small lamp: Ray Reconstruction holds lone bright rays back.
    let mut own_light = std::collections::HashMap::new();
    for (scene, speed) in [
        Scene {
            name: "windows",
            rough: ROUGH,
            lamps: None,
        },
        Scene {
            name: "lamps",
            rough: [0.2, 0.35, 0.5],
            lamps: Some(lamps()),
        },
    ]
    .into_iter()
    .flat_map(|scene| [0.0f32, 2.0].map(|speed| (scene, speed)))
    {
        let eye = |n: usize| View {
            size: [W, H],
            focal: 772.0,
            place: [0.0, 0.0, 1.6],
            pitch: 0.40,
            yaw: speed.to_radians() * n as f32 / 36.0,
            jitter: shakes[n % 32],
        };
        let reference = eye(0).axes();
        let kept = reuse::Kept::new(device, SIZE).unwrap();
        let mut ways = names.map(|_| {
            let mut f = Fixture::on_device(device.clone());
            let picture = f.texture(
                OUT,
                DXGI_FORMAT_R16G16B16A16_FLOAT,
                8,
                &vec![0; WIDTH * HEIGHT * 8],
                UAV,
                true,
            );
            f.run();
            (Offline::new(SIZE, OUT), picture, Vec::new())
        });
        let mut history = glow::Kept::new(device, SIZE).unwrap();
        for n in 0..FRAMES {
            let (now, then) = (eye(n), eye(n.saturating_sub(1)));
            let pixels = trace(scene, &now, &then, &reference, n as u64 + 1);
            let own: Vec<_> = pixels.iter().map(|p| p.light).collect();
            let mut f = Fixture::on_device(device.clone());
            let surface = Surface::new(&mut f, &pixels);
            let reused = surface.share(&mut f, &share, &kept, &now, &pixels, &own, n as u64 + 10);
            let inputs = [
                (&own, &plain, false),
                (&own, &dots, false),
                (&reused, &plain, true),
                (&reused, &dots, true),
                (&own, &gather, false),
            ];
            for ((cleaner, picture, frames), (rays, pass, shared)) in ways.iter_mut().zip(inputs) {
                let glow =
                    std::ptr::eq(pass, &gather).then_some((&resolve, &mut history, &now, pixels.as_slice(), n as u64));
                let light = surface.energy(device, pass, rays, shared, glow);
                if let Some(image) = clean(cleaner, picture, &surface, &now, &pixels, &light, n + LAST >= FRAMES) {
                    frames.push(image);
                }
            }
        }
        let target: Vec<_> = (FRAMES - LAST..FRAMES)
            .map(|n| truth(scene, eye(n), &reference))
            .collect();
        for (name, (_, _, frames)) in names.into_iter().zip(ways) {
            save(&format!("floor-{}-{speed}-{name}", scene.name), frames.last().unwrap());
            for (rough, s) in scene.rough.into_iter().zip(Stats::measure(&frames, &target)) {
                let error = (s.error / s.pixels as f64).sqrt();
                let change = (s.step / s.pairs as f64).sqrt();
                let boil = (s.boil / s.boxes as f64).sqrt();
                let light = s.light / s.pixels as f64;
                let truth = s.truth / s.pixels as f64;
                let ratio = light / truth;
                let spikes = s.spikes as f64 / s.triples as f64;
                let scene = scene.name;
                println!(
                    "{scene} {speed} deg/s {name} rough {rough:.2} RMS error {error:.6} change {change:.6} boil {boil:.6} light {light:.6} truth {truth:.6} ratio {ratio:.4} spikes {spikes:.7}"
                );
                assert!(
                    [error, change, boil, light, truth, ratio, spikes]
                        .into_iter()
                        .all(f64::is_finite)
                );
                let strip = format!("{scene} {speed} {rough:.2}");
                if name == "own" {
                    own_light.insert(strip, ratio);
                } else if name == "glow" {
                    glow_ok &= ratio <= 1.12 && (ratio >= 0.88 || ratio >= own_light[&strip] * 0.95);
                }
            }
        }
    }
    assert!(glow_ok, "glow is darker than the own rays, or brighter than the truth");
}
