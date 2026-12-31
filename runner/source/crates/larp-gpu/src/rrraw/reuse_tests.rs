//! Rays lent between neighbours, over a made-up wall, on the card.
use super::super::hit::{Camera, View, boot_stamp, list2, mark_boot_on, present_on};
use super::*;
use crate::rrraw::energy::tests::{Fixture, READ, bytes_u16, bytes_u32, r11g11b10_power};

const FRAME: u64 = 7;
const AHEAD: f32 = 2.0;
/// A ray mirrored straight off the wall, which looks at the eye; and one that was not traced.
const STRAIGHT: u32 = 0x00ff_ffff;
const NO_RAY: u32 = u32::MAX;

fn scatter(i: usize) -> u32 {
    let mut x = i as u32 + 1;
    for by in [0x7feb_352du32, 0x846c_a68b] {
        x = (x ^ (x >> 16)).wrapping_mul(by);
    }
    x ^ (x >> 15)
}

/// A dim wall with lone bright rays.
fn dots(size: [u32; 2]) -> Vec<u32> {
    (0..(size[0] * size[1]) as usize).map(|i| r11g11b10_power(if scatter(i) % 100 < 6 { 5 } else { 0 })).collect()
}

struct Bench {
    f: Fixture,
    pass: ComputePass,
}

impl Bench {
    fn new() -> Self {
        let f = Fixture::new();
        let pass = f.pass(ROOT, "", SOURCE);
        Self { f, pass }
    }

    /// What the pass makes of the light `colors`; `stamped`: the frame the trace says it was.
    fn share(&mut self, size: [u32; 2], colors: &[u32], words: &[u32], rough: f32, stamped: u64, times: u32) -> Vec<u32> {
        let (f, n) = (&mut self.f, colors.len());
        let samples = f.texture(size, LIGHT, 4, &bytes_u32(colors.iter().copied()), READ, false);
        let words = f.texture(size, DXGI_FORMAT_R32_UINT, 4, &bytes_u32(words.iter().copied()), READ, false);
        // 2 away, with the likelihood of the middle of a lobe of roughness 0.3: 9.75.
        let distance = f.texture(size, DXGI_FORMAT_R16G16_FLOAT, 4, &bytes_u16((0..n).flat_map(|_| [0x4000, 0x48e0])), READ, false);
        let depth = f.texture(size, DXGI_FORMAT_R32_FLOAT, 4, &bytes_u32((0..n).map(|_| (0.1 / AHEAD).to_bits())), READ, false);
        let ground = bytes_u32((0..n).flat_map(|_| [1.0, 1.0, 1.0, rough].map(f32::to_bits)));
        let material = f.texture(size, DXGI_FORMAT_R32G32B32A32_FLOAT, 16, &ground, READ, false);
        let exposure = f.texture([1, 1], DXGI_FORMAT_R32_FLOAT, 4, &1.0f32.to_le_bytes(), READ, false);
        let identity: [[f32; 4]; 4] = std::array::from_fn(|r| std::array::from_fn(|c| f32::from(u8::from(r == c))));
        let camera = Camera::from_world(identity, identity).unwrap();
        let common = D3D12_RESOURCE_STATE_COMMON;
        let clock = hit::make_buffer(&f.device, 16, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_FLAG_NONE, common).unwrap();
        let trace = Trace { distance, words, stamp: boot_stamp(&f.device).unwrap(), clock };
        let native = list2(&f.list).unwrap();
        present_on(&native, &trace.clock, stamped);
        mark_boot_on(&native, &trace.stamp, &trace.clock, camera, View { frame: stamped, depth_serial: 1, render: size }, false);
        present_on(&native, &trace.clock, FRAME);
        let kept = Kept::new(&f.device, size).unwrap();
        for _ in 0..times {
            let inputs = Inputs {
                samples: &samples, trace: &trace, depth: &depth, material: &material, material_srv: None,
                exposure: &exposure, exposure_srv: None,
                scales: Constants::Cpu([1.0]), tone: Constants::Cpu([0.0]),
                // The depth is 0.1 over the way ahead; the way through a pixel is narrow.
                eye: Constants::Cpu([-0.1, -1.0, 0.2, 0.0, 0.0, 0.0, 0.2, 0.0, 0.0, 0.0, 1.0]),
            };
            let (reads, writes, words) = step(&kept, inputs, size).unwrap();
            f.dispatch(&self.pass, &reads, &writes, &words, groups(size, 8), OutputState::Read);
        }
        let read = f.read(&kept.light, 4, GUIDES_READ);
        f.run();
        read.u32_words()
    }
}

/// Green, which has six bits behind its exponent.
fn green(word: u32) -> f32 {
    let (exponent, rest) = ((word >> 17) & 31, (word >> 11) & 63);
    if exponent == 0 { rest as f32 / 64.0 * 2f32.powi(-14) } else { (1.0 + rest as f32 / 64.0) * 2f32.powi(exponent as i32 - 15) }
}

#[test]
fn rrraw_shared_rays_calm_a_rough_wall_and_keep_its_light() {
    let size = [96, 64];
    let colors = dots(size);
    let out = Bench::new().share(size, &colors, &vec![STRAIGHT; colors.len()], 0.3, FRAME, 1);
    let of = |words: &[u32]| {
        let light: Vec<f32> = words.iter().map(|&word| green(word)).collect();
        let mean = light.iter().sum::<f32>() / light.len() as f32;
        (mean, (light.iter().map(|l| (l - mean).powi(2)).sum::<f32>() / light.len() as f32).sqrt())
    };
    let ((mean, uneven), (shared_mean, shared_uneven)) = (of(&colors), of(&out));
    assert!((shared_mean / mean - 1.0).abs() < 0.1, "{mean} became {shared_mean}");
    assert!(shared_uneven < 0.6 * uneven, "{uneven} became {shared_uneven}");
}

#[test]
fn rrraw_a_mirror_an_old_trace_and_a_pixel_without_a_ray_keep_their_own_light() {
    let size = [32, 32];
    let colors = dots(size);
    let rays = vec![STRAIGHT; colors.len()];
    for (what, rays, rough, stamped) in [
        ("a mirror", &rays, 0.04, FRAME),
        ("the trace of the frame before", &rays, 0.3, FRAME - 1),
        ("no rays", &vec![NO_RAY; colors.len()], 0.3, FRAME),
    ] {
        let out = Bench::new().share(size, &colors, rays, rough, stamped, 1);
        assert_eq!(out, colors, "{what}");
    }
}

/// What the pass costs the card where every pixel is rough: `--ignored --nocapture`.
#[test]
#[ignore = "a timing, not a check"]
fn rrraw_time_of_shared_rays() {
    for size in [[1280, 720], [1920, 1080]] {
        let colors = dots(size);
        // The uploads and the wait are the same however often it runs: the difference is the pass's.
        let [once, often] = [1, 101].map(|times| {
            let mut b = Bench::new();
            let started = std::time::Instant::now();
            b.share(size, &colors, &vec![STRAIGHT; colors.len()], 0.3, FRAME, times);
            started.elapsed().as_secs_f64()
        });
        println!("{}x{}: {:.3} ms", size[0], size[1], (often - once) * 10.0);
    }
}
