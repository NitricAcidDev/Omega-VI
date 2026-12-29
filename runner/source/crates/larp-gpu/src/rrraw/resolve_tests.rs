//! Synthetic water on the card: moving waves below small bright lamps, with a random ray a pixel as
//! the title sends them, resolved by the layer pass (own rays only) and by the one with neighbours.
use super::*;
use crate::rrraw::energy::tests::{Fixture, READ, bytes_u16, bytes_u32, packed};
use windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_STATE_UNORDERED_ACCESS as UAV;
use windows::Win32::Graphics::Direct3D12::*;

/// Pixels a radian, as 1280x720 has them at a usual angle of view.
const FOCAL: f32 = 770.0;
const NEAR: f32 = 0.1;
const HEIGHT: f32 = 30.0;
const SKY: f32 = 0.02;

struct Random(u64);

impl Random {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Two numbers of a normal distribution.
    fn pair(&mut self) -> [f32; 2] {
        let radius = (-2.0 * self.next().max(1e-7).ln()).sqrt();
        let (sin, cos) = (self.next() * std::f32::consts::TAU).sin_cos();
        [radius * cos, radius * sin]
    }
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let length = dot(v, v).sqrt();
    v.map(|x| x / length)
}

/// A view `pitch` radians below the horizon, z up in the world.
fn view(size: [u32; 2], pitch: f32) -> Camera {
    let (sin, cos) = pitch.sin_cos();
    let view_to_world = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, sin, cos, 0.0],
        [0.0, -cos, sin, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    Camera {
        // A turn: its transpose turns back.
        world_to_view: std::array::from_fn(|r| std::array::from_fn(|c| view_to_world[c][r])),
        view_to_world,
        position: [0.0; 3],
        projection: [
            [2.0 * FOCAL / size[0] as f32, 0.0, 0.0, 0.0],
            [0.0, 2.0 * FOCAL / size[1] as f32, 0.0, 0.0],
            [0.0, 0.0, 0.0, -1.0],
            [0.0, 0.0, NEAR, 0.0],
        ],
        jitter: [0.0; 2],
    }
}

fn ray(camera: &Camera, size: [u32; 2], p: [usize; 2]) -> [f32; 3] {
    let x = ((p[0] as f32 + 0.5) / size[0] as f32 * 2.0 - 1.0) / camera.projection[0][0];
    let y = (1.0 - (p[1] as f32 + 0.5) / size[1] as f32 * 2.0) / camera.projection[1][1];
    let [right, up, back, _] = camera.view_to_world;
    unit(std::array::from_fn(|i| x * right[i] + y * up[i] - back[i]))
}

fn half(x: f32) -> u16 {
    let bits = x.abs().to_bits();
    let sign = if x < 0.0 { 0x8000 } else { 0 };
    if bits < 0x3880_0000 { sign } else { sign | ((bits - 0x3800_0000) >> 13).min(0x7bff) as u16 }
}

/// What a pixel of water is told as.
#[derive(Clone, Copy)]
struct Pixel {
    slope: [f32; 2],
    roughness: f32,
    color: [f32; 3],
    hit: f32,
    depth: f32,
}

impl Pixel {
    fn texel(self) -> [u8; 4] {
        let n = [self.slope[0], self.slope[1], 1.0];
        let whole = n.iter().map(|x| x.abs()).sum::<f32>();
        let code = [0, 1].map(|i| ((n[i] / whole + 1.0) * 2047.5).round() as u32);
        let word = code[0] | (code[1] << 12);
        [word as u8, (word >> 8) as u8, (word >> 16) as u8, (self.roughness * 63.0).round() as u8]
    }

    /// The roughness the title's six bits leave, and half the square root of the spread of slopes.
    fn alpha(self) -> f32 {
        ((self.roughness * 63.0).round() / 63.0).powi(2)
    }
}

/// Resolves a picture with the pixels' own rays and with their neighbours'.
fn resolved(size: [u32; 2], camera: &Camera, pixels: &[Pixel]) -> [Vec<[f32; 3]>; 2] {
    let mut f = Fixture::new();
    let own = f.pass(layers::ROOT, PACKING, layers::SOURCE);
    let wide = f.pass(ROOT, helpers(), SOURCE);
    let texels = |of: &dyn Fn(&Pixel) -> Vec<u8>| pixels.iter().flat_map(of).collect::<Vec<u8>>();
    let samples = texels(&|p| bytes_u32([p.color[0], p.color[1], p.color[2], 1.0].map(f32::to_bits)));
    let samples = f.texture(size, DXGI_FORMAT_R32G32B32A32_FLOAT, 16, &samples, READ, false);
    let owners = f.texture(size, DXGI_FORMAT_R32_UINT, 4, &bytes_u32(vec![0x8000_0000; pixels.len()]), READ, false);
    let surface = f.texture(size, DXGI_FORMAT_R8G8B8A8_UNORM, 4, &texels(&|p| p.texel().to_vec()), READ, false);
    let depth = f.texture(size, DXGI_FORMAT_R32_FLOAT, 4, &texels(&|p| bytes_u32([p.depth.to_bits()])), READ, false);
    let hit = f.texture(size, DXGI_FORMAT_R16G16_FLOAT, 4, &texels(&|p| bytes_u16([half(p.hit), 0])), READ, false);
    let inputs = || layers::Inputs {
        samples: &samples, sample_format: DXGI_FORMAT_R32G32B32A32_FLOAT, sample_srv: None, owners: &owners, owner_srv: None,
    };
    let targets: [[ID3D12Resource; 2]; 2] = std::array::from_fn(|_| std::array::from_fn(|_| {
        f.texture(size, DXGI_FORMAT_R32_UINT, 4, &bytes_u32(vec![0xdead_beef; pixels.len()]), UAV, true)
    }));
    let (reads, writes, words) =
        layers::bindings(layers::Layer::Water, inputs(), targets[0].each_ref().map(packed), size, 0x444, 1.0).unwrap();
    f.dispatch(&own, &reads, &writes, &words, groups(size, 8), OutputState::Uav);
    let water = Water { surface: &surface, depth: &depth, hit: &hit, bias: Bias::Cpu(0.0) };
    let (reads, writes, words) =
        bindings(inputs(), water, targets[1].each_ref().map(packed), size, 0x444, 1.0, camera).unwrap();
    f.dispatch(&wide, &reads, &writes, &words, groups(size, 8), OutputState::Uav);
    let read = targets.each_ref().map(|pair| pair.each_ref().map(|target| f.read(target, 4, UAV)));
    f.run();
    read.map(|[first, second]| {
        let first = first.u32_words();
        assert_eq!(first, second.u32_words(), "both outputs are the same");
        first.into_iter().map(|word| {
            let scale = 2f32.powi((word >> 27) as i32 - 24);
            [0, 9, 18].map(|shift| ((word >> shift) & 511) as f32 * scale)
        }).collect()
    })
}

/// Waves from swell to ripple: direction, length in metres, slope. What is shorter than two pixels
/// goes to the spread, as the title has it in the moments of its textures.
const WAVES: [([f32; 2], f32, f32); 6] = [
    ([0.3, 0.95], 37.0, 0.05), ([-0.6, 0.8], 13.0, 0.06), ([0.9, 0.44], 5.1, 0.06),
    ([0.1, -0.99], 2.3, 0.07), ([0.75, -0.66], 0.9, 0.07), ([-0.95, 0.3], 0.31, 0.08),
];

fn water(at: [f32; 2], footprint: f32, time: f32) -> ([f32; 2], f32) {
    let (mut slope, mut spread) = ([0.0; 2], 0.0);
    for (way, length, steep) in WAVES {
        let keep = (1.0 - footprint / (0.5 * length)).clamp(0.0, 1.0);
        let turns = std::f32::consts::TAU / length;
        let phase = turns * (way[0] * at[0] + way[1] * at[1]) - (9.81 * turns).sqrt() * time;
        for axis in 0..2 {
            slope[axis] += keep * steep * way[axis] * phase.cos();
        }
        spread += (1.0 - keep * keep) * steep * steep * 0.5;
    }
    (slope, (0.75 * (2.0 * spread).sqrt()).sqrt().min(1.0))
}

const LAMPS: [([f32; 2], [f32; 3]); 5] = [
    ([-0.085, 0.012], [300.0, 220.0, 90.0]), ([-0.04, 0.02], [120.0, 20.0, 10.0]), ([0.0, 0.008], [400.0, 380.0, 330.0]),
    ([0.045, 0.03], [30.0, 160.0, 60.0]), ([0.09, 0.015], [250.0, 90.0, 20.0]),
];
/// Half the width of a lamp, a little over a pixel.
const LAMP: f32 = 0.0018;

fn light(way: [f32; 3]) -> ([f32; 3], f32) {
    let (side, up) = (way[0].atan2(way[1]), way[2].asin());
    for ([at_side, at_up], color) in LAMPS {
        if (side - at_side).abs() < LAMP && (up - at_up).abs() < LAMP {
            return (color, 900.0);
        }
    }
    ([SKY; 3], -1.0)
}

fn frame(size: [u32; 2], camera: &Camera, time: f32, random: &mut Random) -> Vec<Pixel> {
    let forward = camera.view_to_world[2].map(|x| -x);
    (0..(size[0] * size[1]) as usize).map(|i| {
        let way = ray(camera, size, [i % size[0] as usize, i / size[0] as usize]);
        let far = HEIGHT / -way[2];
        let (slope, roughness) = water([way[0] * far, way[1] * far], far / FOCAL / -way[2], time);
        let mut pixel = Pixel {
            slope, roughness, color: [0.0; 3], hit: 0.0,
            depth: NEAR / (far * dot(way, [forward[0], forward[1], forward[2]])),
        };
        // One ray by the roughness, as the title's prepass picks it.
        let shake = random.pair().map(|x| x * pixel.alpha() / std::f32::consts::SQRT_2);
        let n = unit([slope[0] + shake[0], slope[1] + shake[1], 1.0]);
        let turn = 2.0 * dot(way, n);
        let back = std::array::from_fn(|axis| way[axis] - turn * n[axis]);
        (pixel.color, pixel.hit) = light(unit(back));
        pixel
    }).collect()
}

fn mean(values: impl Iterator<Item = f32>) -> f32 {
    let (sum, n) = values.fold((0.0f64, 0u32), |(sum, n), x| (sum + f64::from(x), n + 1));
    (sum / f64::from(n)) as f32
}

/// Of a pixel's brightness over the frames.
fn flicker(frames: &[Vec<[f32; 3]>]) -> f32 {
    let n = frames.len() as f32;
    mean((0..frames[0].len()).map(|i| {
        let values = frames.iter().map(|frame| frame[i][1]);
        let middle = values.clone().sum::<f32>() / n;
        values.map(|x| (x - middle).powi(2)).sum::<f32>() / n
    }))
}

#[test]
fn rrraw_far_water_flickers_far_less_under_small_lamps_and_keeps_its_light() {
    let size = [208, 176];
    // From just below the horizon down to fourteen degrees.
    let camera = view(size, 0.13);
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    let [mut own, mut wide] = [Vec::new(), Vec::new()];
    for time in 0..10 {
        let pixels = frame(size, &camera, time as f32 / 30.0, &mut random);
        let [a, b] = resolved(size, &camera, &pixels);
        own.push(a);
        wide.push(b);
    }
    let light = |frames: &[Vec<[f32; 3]>]| [0, 1, 2].map(|c| mean(frames.iter().flatten().map(|texel| texel[c])));
    let (before, after) = (light(&own), light(&wide));
    let lit = |frames: &[Vec<[f32; 3]>]| mean(frames.iter().flatten().map(|texel| f32::from(u8::from(texel[1] > 2.0 * SKY))));
    println!("light own {before:?} neighbours {after:?}");
    println!("flicker own {} neighbours {}", flicker(&own), flicker(&wide));
    println!("pixels lit own {} neighbours {}", lit(&own), lit(&wide));
    for channel in 0..3 {
        let ratio = after[channel] / before[channel];
        assert!((0.93..1.07).contains(&ratio), "channel {channel} has {ratio} of its light");
    }
    assert!(flicker(&wide) < flicker(&own) / 4.0);
    assert!(lit(&wide) > 3.0 * lit(&own));
}

/// Of a surface that fills the picture, by its roughness and what its rays met.
fn pattern(size: [u32; 2], roughness: f32, hit: f32, slope: impl Fn(usize, usize) -> [f32; 2]) -> Vec<Pixel> {
    (0..(size[0] * size[1]) as usize).map(|i| {
        let (x, y) = (i % size[0] as usize, i / size[0] as usize);
        let noise = ((x * 7 + y * 13) % 17) as f32 / 17.0;
        Pixel { slope: slope(x, y), roughness, color: [noise, 1.0 - noise, 0.5], hit, depth: NEAR / 40.0 }
    }).collect()
}

#[test]
fn rrraw_calm_water_and_reflections_at_the_waterline_keep_their_own_rays() {
    let size = [40, 40];
    let camera = view(size, 0.3);
    for (what, roughness, hit) in [("calm", 1.0 / 63.0, -1.0), ("calm", 2.0 / 63.0, 500.0), ("at a hull", 16.0 / 63.0, 0.05)] {
        let [own, wide] = resolved(size, &camera, &pattern(size, roughness, hit, |_, _| [0.0; 2]));
        assert!(own == wide, "{what} roughness {roughness}");
    }
    // The same rays to the sky on water as rough are taken together.
    let [own, wide] = resolved(size, &camera, &pattern(size, 16.0 / 63.0, -1.0, |_, _| [0.0; 2]));
    assert!(own != wide);
}

#[test]
fn rrraw_waves_that_lean_apart_do_not_share_rays() {
    let size = [32, 32];
    let camera = view(size, 0.3);
    // Two faces of a wave, side by side in rows, each with a colour of its own.
    let mut pixels = pattern(size, 14.0 / 63.0, -1.0, |_, y| [0.0, if y % 8 < 4 { 0.3 } else { -0.3 }]);
    for (i, pixel) in pixels.iter_mut().enumerate() {
        pixel.color = if i / 32 % 8 < 4 { [1.0, 0.25, 0.0] } else { [0.0, 0.25, 1.0] };
    }
    let [own, wide] = resolved(size, &camera, &pixels);
    assert!(own == wide);
}

#[test]
fn rrraw_the_water_resolve_leaves_what_is_no_water_alone_and_takes_nothing_from_it() {
    let size = [24, 24];
    let camera = view(size, 0.3);
    let mut pixels = pattern(size, 20.0 / 63.0, -1.0, |_, _| [0.0; 2]);
    // A boat across the middle: it has no surface of water, and light no water may take.
    for (i, pixel) in pixels.iter_mut().enumerate() {
        pixel.color = [1.0; 3];
        if (10..14).contains(&(i / 24)) {
            pixel.color = [900.0; 3];
            pixel.roughness = 0.0;
        }
    }
    let [own, wide] = resolved(size, &camera, &pixels);
    assert!(own == wide);
}

/// The time of both passes over a picture of 1280x720, all of it rough water: the most it can take.
#[test]
#[ignore = "a measurement"]
fn rrraw_time_of_the_water_resolve() {
    let size = [1280, 720];
    let camera = view(size, 0.5);
    let pixels = pattern(size, 20.0 / 63.0, -1.0, |x, y| [0.01 * (x % 5) as f32, 0.01 * (y % 7) as f32]);
    for (name, roughness) in [("rough", 20.0 / 63.0), ("calm", 1.0 / 63.0)] {
        let pixels: Vec<Pixel> = pixels.iter().map(|p| Pixel { roughness, ..*p }).collect();
        let mut f = Fixture::new();
        let passes = [f.pass(layers::ROOT, PACKING, layers::SOURCE), f.pass(ROOT, helpers(), SOURCE)];
        let texels = |of: &dyn Fn(&Pixel) -> Vec<u8>| pixels.iter().flat_map(of).collect::<Vec<u8>>();
        let samples = texels(&|p| bytes_u32([p.color[0], p.color[1], p.color[2], 1.0].map(f32::to_bits)));
        let samples = f.texture(size, DXGI_FORMAT_R32G32B32A32_FLOAT, 16, &samples, READ, false);
        let owners = f.texture(size, DXGI_FORMAT_R32_UINT, 4, &bytes_u32(vec![0x8000_0000; pixels.len()]), READ, false);
        let surface = f.texture(size, DXGI_FORMAT_R8G8B8A8_UNORM, 4, &texels(&|p| p.texel().to_vec()), READ, false);
        let depth = f.texture(size, DXGI_FORMAT_R32_FLOAT, 4, &texels(&|p| bytes_u32([p.depth.to_bits()])), READ, false);
        let hit = f.texture(size, DXGI_FORMAT_R16G16_FLOAT, 4, &texels(&|p| bytes_u16([half(p.hit), 0])), READ, false);
        let targets: [ID3D12Resource; 2] = std::array::from_fn(|_| {
            f.texture(size, DXGI_FORMAT_R32_UINT, 4, &bytes_u32(vec![0; pixels.len()]), UAV, true)
        });
        let inputs = || layers::Inputs {
            samples: &samples, sample_format: DXGI_FORMAT_R32G32B32A32_FLOAT, sample_srv: None, owners: &owners, owner_srv: None,
        };
        let water = Water { surface: &surface, depth: &depth, hit: &hit, bias: Bias::Cpu(0.0) };
        let mut heap: Option<ID3D12QueryHeap> = None;
        let desc = D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 4, NodeMask: 0 };
        unsafe { f.device.CreateQueryHeap(&desc, &mut heap).unwrap() };
        let heap = heap.unwrap();
        const TIMES: usize = 60;
        for (i, pass) in passes.iter().enumerate() {
            unsafe { f.list.EndQuery(&heap, D3D12_QUERY_TYPE_TIMESTAMP, i as u32 * 2) };
            for _ in 0..TIMES {
                let targets = targets.each_ref().map(packed);
                if i == 0 {
                    let (reads, writes, words) =
                        layers::bindings(layers::Layer::Water, inputs(), targets, size, 0x444, 1.0).unwrap();
                    f.dispatch(pass, &reads, &writes, &words, groups(size, 8), OutputState::Uav);
                } else {
                    let (reads, writes, words) = bindings(inputs(), water, targets, size, 0x444, 1.0, &camera).unwrap();
                    f.dispatch(pass, &reads, &writes, &words, groups(size, 8), OutputState::Uav);
                }
            }
            unsafe { f.list.EndQuery(&heap, D3D12_QUERY_TYPE_TIMESTAMP, i as u32 * 2 + 1) };
        }
        let back = f.readback_buffer(32);
        unsafe { f.list.ResolveQueryData(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 0, 4, &back, 0) };
        f.run();
        let ticks = unsafe {
            let mut ptr = std::ptr::null_mut();
            back.Map(0, None, Some(&mut ptr)).unwrap();
            let ticks = ptr.cast::<[u64; 4]>().read();
            back.Unmap(0, None);
            ticks
        };
        let rate = f.ticks_a_second() as f64 / 1000.0;
        let ms = |from: usize| (ticks[from + 1] - ticks[from]) as f64 / rate / TIMES as f64;
        println!("{name} water 1280x720: own rays {:.4} ms, neighbours {:.4} ms", ms(0), ms(2));
    }
}
