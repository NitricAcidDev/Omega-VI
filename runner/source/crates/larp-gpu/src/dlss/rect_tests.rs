//! What NGX does when the render rectangle changes under one feature, measured on the card.
//! `LARP_DLSS_PATH=<folder with nvngx_dlss.dll and nvngx_dlssd.dll> cargo test -p larp-gpu --lib
//! ngx_keeps_its_history -- --ignored --nocapture`, in a process of its own.

use std::sync::Mutex;
use std::sync::atomic::AtomicU64;
use std::time::Instant;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface;

use super::{
    Context, FFX_AUTO_EXPOSURE, FFX_DEPTH_INVERTED, FFX_HDR, Feature, FeatureRequest, Map, Ngx, Params, feature_request,
    halton, jitter_phase_count_with, lock, make_feature, succeeded,
};
use crate::console::Console;
use crate::host::{Host, transition};
use crate::hostmem::Pool;

const OUTPUT: [u32; 2] = [1920, 1080];

fn half(value: f32) -> u16 {
    let bits = value.max(0.0).to_bits();
    let exponent = (bits >> 23) as i32 - 127 + 15;
    if exponent <= 0 {
        0
    } else {
        ((exponent.min(30) as u32) << 10 | (bits >> 13) & 0x3FF) as u16
    }
}

fn single(bits: u16) -> f32 {
    let exponent = i32::from(bits >> 10 & 31);
    let mantissa = f32::from(bits & 0x3FF) / 1024.0;
    let value = if exponent == 0 { mantissa * 2f32.powi(-14) } else { (1.0 + mantissa) * 2f32.powi(exponent - 15) };
    if bits & 0x8000 != 0 { -value } else { value }
}

/// A picture with soft waves, hard edges and thin lines, by place in the frame (0 to 1).
fn scene(u: f32, v: f32) -> [f32; 3] {
    let wave = 0.4 + 0.25 * (u * 180.0).sin() * (v * 90.0).cos();
    let checker = if ((u * 31.0).floor() + (v * 17.0).floor()) as i64 % 2 == 0 { 0.15 } else { 0.0 };
    let line = if (u * 60.0 + v * 13.0).fract() < 0.05 { 0.8 } else { 0.0 };
    [wave + checker, 0.7 * wave + line, 0.4 + checker]
}

/// The noise of a traced picture: another at every pixel and frame, 1 on average.
fn noise(x: u32, y: u32, frame: u32) -> f32 {
    let mut h = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77) ^ frame.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    0.5 + (h & 0xFFFF) as f32 / 65535.0
}

struct Inputs {
    size: [u32; 2],
    color: ID3D12Resource,
    depth: ID3D12Resource,
    vectors: ID3D12Resource,
    guides: [ID3D12Resource; 3],
}

fn fill(host: &Host, texture: &ID3D12Resource, size: [u32; 2], bytes: usize, mut texel: impl FnMut(u32, u32, &mut [u8])) {
    let pitch = (size[0] as usize * bytes).next_multiple_of(256);
    let (buffer, data) = host.upload_buffer(Pool::Upload, (pitch * size[1] as usize) as u64).unwrap();
    // SAFETY: the mapped buffer holds every row.
    let all = unsafe { std::slice::from_raw_parts_mut(data, pitch * size[1] as usize) };
    for y in 0..size[1] {
        for x in 0..size[0] {
            let at = y as usize * pitch + x as usize * bytes;
            texel(x, y, &mut all[at..at + bytes]);
        }
    }
    let list = host.new_list().unwrap();
    // SAFETY: an open list; the resources live until it has run.
    unsafe {
        let desc = texture.GetDesc();
        let to = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::transmute_copy(texture),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
        };
        let from = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::transmute_copy(&buffer),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: 0,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                        Format: desc.Format,
                        Width: size[0],
                        Height: size[1],
                        Depth: 1,
                        RowPitch: pitch as u32,
                    },
                },
            },
        };
        let (read, copy) = (D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_COPY_DEST);
        list.list.ResourceBarrier(&[transition(texture, read, copy)]);
        list.list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
        list.list.ResourceBarrier(&[transition(texture, copy, read)]);
    }
    list.close();
    host.execute(&[&list]);
    list.release();
}

fn inputs(host: &Host, size: [u32; 2]) -> Inputs {
    let texture = |format| crate::rr::test_texture(&host.device, size, format).unwrap();
    let four = |v: [f32; 4]| v.map(half);
    let made = Inputs {
        size,
        color: texture(DXGI_FORMAT_R16G16B16A16_FLOAT),
        depth: texture(DXGI_FORMAT_R32_FLOAT),
        vectors: texture(DXGI_FORMAT_R16G16_FLOAT),
        guides: [(); 3].map(|()| texture(DXGI_FORMAT_R16G16B16A16_FLOAT)),
    };
    fill(host, &made.depth, size, 4, |_, _, to| to.copy_from_slice(&0.01f32.to_ne_bytes()));
    fill(host, &made.vectors, size, 4, |_, _, to| to.fill(0));
    for (guide, value) in made.guides.iter().zip([[0.5, 0.5, 0.5, 1.0], [0.04, 0.04, 0.04, 1.0], [0.0, 0.0, 1.0, 0.5]]) {
        let value = four(value);
        fill(host, guide, size, 8, |_, _, to| {
            for (to, v) in to.chunks_exact_mut(2).zip(value) {
                to.copy_from_slice(&v.to_ne_bytes());
            }
        });
    }
    made
}

/// Draws the scene of `frame` into the top left `rect` of the colour texture; the jitter used.
fn draw(host: &Host, inputs: &Inputs, rect: [u32; 2], frame: u32, noisy: bool, sign: f32) -> [f32; 2] {
    let phases = jitter_phase_count_with(rect[0], OUTPUT[0], true);
    let i = (frame as i32).rem_euclid(phases) + 1;
    let jitter = [halton(i, 2) - 0.5, halton(i, 3) - 0.5];
    fill(host, &inputs.color, inputs.size, 8, |x, y, to| {
        // Outside the rectangle, a colour that would show.
        let mut rgb = [6.0, 0.0, 6.0];
        if x < rect[0] && y < rect[1] {
            let u = (x as f32 + 0.5 + sign * jitter[0]) / rect[0] as f32;
            let v = (y as f32 + 0.5 + sign * jitter[1]) / rect[1] as f32;
            let n = if noisy { noise(x, y, frame) } else { 1.0 };
            rgb = scene(u, v).map(|c| c * n);
        }
        for (to, v) in to.chunks_exact_mut(2).zip([rgb[0], rgb[1], rgb[2], 1.0]) {
            to.copy_from_slice(&half(v).to_ne_bytes());
        }
    });
    jitter
}

struct Bench<'a> {
    host: &'a Host,
    ngx: &'a Ngx,
    out: ID3D12Resource,
    truth: Vec<[f32; 3]>,
}

impl Bench<'_> {
    fn feature(&self, request: FeatureRequest, most: [u32; 2]) -> (Feature, f64) {
        let ctx = Context {
            flags: FFX_HDR | FFX_DEPTH_INVERTED | FFX_AUTO_EXPOSURE,
            max_render: most,
            max_upscale: OUTPUT,
            feature: Mutex::default(),
            rr_feature: Mutex::default(),
            dispatches: AtomicU64::new(0),
            output: Default::default(),
            fsr: None,
            xess: None,
        };
        let list = self.host.new_list().unwrap();
        let started = Instant::now();
        let feature = {
            let _held = lock();
            make_feature(self.ngx, &ctx, list.list.as_raw(), request).expect("feature")
        };
        let took = started.elapsed().as_secs_f64() * 1e3;
        list.close();
        self.host.execute(&[&list]);
        list.release();
        (feature, took)
    }

    fn evaluate(&self, feature: &Feature, inputs: &Inputs, rect: [u32; 2], jitter: [f32; 2], reset: bool, times: u32) -> (u32, f64) {
        let list = self.host.new_list().unwrap();
        let map = Map { params: feature.params as *mut Params, layout: self.ngx.layout };
        let (read, write) = (D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
        // SAFETY: an open list and a live output.
        unsafe { list.list.ResourceBarrier(&[transition(&self.out, read, write)]) };
        let mut result = 0;
        {
            let _held = lock();
            for _ in 0..times {
                super::set_eval_common(
                    &map, inputs.color.as_raw(), self.out.as_raw(), inputs.depth.as_raw(), inputs.vectors.as_raw(), None,
                    jitter, [1.0; 2], rect, 25.0, 1.0, reset,
                );
                if feature.packed.is_some() {
                    map.set_resource(c"DLSS.Input.DiffuseAlbedo", inputs.guides[0].as_raw());
                    map.set_resource(c"DLSS.Input.SpecularAlbedo", inputs.guides[1].as_raw());
                    map.set_resource(c"GBuffer.Normals", inputs.guides[2].as_raw());
                    map.set_resource(c"GBuffer.SpecularMvec", inputs.vectors.as_raw());
                }
                // SAFETY: open list; feature, map and inputs live until it has run.
                result = unsafe {
                    (self.ngx.evaluate)(list.list.as_raw(), feature.handle as *const _, map.params, std::ptr::null())
                };
            }
        }
        // SAFETY: as above.
        unsafe { list.list.ResourceBarrier(&[transition(&self.out, write, read)]) };
        list.close();
        let started = Instant::now();
        self.host.execute(&[&list]);
        let took = started.elapsed().as_secs_f64() * 1e3 / f64::from(times);
        list.release();
        (result, took)
    }

    /// Mean square error of the output against the true picture, as a PSNR for a white of 1.
    fn quality(&self) -> f64 {
        let pitch = (OUTPUT[0] as usize * 8).next_multiple_of(256);
        let bytes = pitch * OUTPUT[1] as usize;
        let back = self.host.read_back_buffer(Pool::ReadBack, bytes as u64).unwrap();
        let list = self.host.new_list().unwrap();
        // SAFETY: an open list; both resources live until it has run, and the buffer holds the copy.
        let error = unsafe {
            let (read, copy) = (D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_COPY_SOURCE);
            let to = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&back),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                            Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
                            Width: OUTPUT[0],
                            Height: OUTPUT[1],
                            Depth: 1,
                            RowPitch: pitch as u32,
                        },
                    },
                },
            };
            let from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&self.out),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            list.list.ResourceBarrier(&[transition(&self.out, read, copy)]);
            list.list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
            list.list.ResourceBarrier(&[transition(&self.out, copy, read)]);
            list.close();
            self.host.execute(&[&list]);
            let mut data = std::ptr::null_mut();
            back.Map(0, None, Some(&mut data)).unwrap();
            let all = std::slice::from_raw_parts(data.cast::<u8>(), bytes);
            let mut sum = 0.0f64;
            for y in 0..OUTPUT[1] as usize {
                for x in 0..OUTPUT[0] as usize {
                    let texel = &all[y * pitch + x * 8..][..6];
                    let truth = self.truth[y * OUTPUT[0] as usize + x];
                    for (c, truth) in texel.chunks_exact(2).zip(truth) {
                        sum += f64::from(single(u16::from_ne_bytes([c[0], c[1]])) - truth).powi(2);
                    }
                }
            }
            back.Unmap(0, None);
            sum / (3.0 * f64::from(OUTPUT[0]) * f64::from(OUTPUT[1]))
        };
        list.release();
        -10.0 * error.max(1e-12).log10()
    }
}

/// What the runtime says of the sizes a mode takes.
fn told(ngx: &Ngx, callback: &std::ffi::CStr, quality: i32) -> Option<[u32; 6]> {
    let mut params = std::ptr::null_mut();
    // SAFETY: the export writes the map.
    if !succeeded(unsafe { (ngx.capability)(&mut params) }) || params.is_null() {
        return None;
    }
    let map = Map { params, layout: ngx.layout };
    let ptr = map.get(map.layout.get_pointer, callback).filter(|&p| p != 0);
    let sizes = ptr.and_then(|ptr| {
        // SAFETY: the SDK's type for this key.
        let query: unsafe extern "C" fn(*mut Params) -> u32 = unsafe { std::mem::transmute(ptr as usize) };
        map.set_u32(c"Width", OUTPUT[0]);
        map.set_u32(c"Height", OUTPUT[1]);
        map.set_i32(c"PerfQualityValue", quality);
        map.set_i32(c"RTXValue", 0);
        // SAFETY: a live map.
        succeeded(unsafe { query(params) }).then(|| {
            [
                c"OutWidth",
                c"OutHeight",
                c"DLSS.Get.Dynamic.Min.Render.Width",
                c"DLSS.Get.Dynamic.Min.Render.Height",
                c"DLSS.Get.Dynamic.Max.Render.Width",
                c"DLSS.Get.Dynamic.Max.Render.Height",
            ]
            .map(|key| map.get_u32(key).unwrap_or(0))
        })
    });
    // SAFETY: the map from above.
    unsafe { (ngx.destroy)(params) };
    sizes
}

#[test]
#[ignore = "requires NVIDIA RTX, NGX, SR and RR runtimes, run in a separate process"]
fn ngx_keeps_its_history_when_the_render_rectangle_changes() {
    let host = crate::host::host().expect("D3D12 device");
    eprintln!("{}", super::prepare().expect("NGX init"));
    let ngx = super::ngx().unwrap();
    assert!(ngx.rr_available);
    for (mode, quality) in [("quality", 2), ("balanced", 1), ("performance", 0), ("ultra performance", 3)] {
        eprintln!("{mode}: SR {:?}, RR {:?} (optimal, least, most)",
            told(ngx, c"DLSSOptimalSettingsCallback", quality), told(ngx, c"DLSSDOptimalSettingsCallback", quality));
    }
    let mut truth = Vec::with_capacity(1920 * 1080);
    for y in 0..OUTPUT[1] {
        for x in 0..OUTPUT[0] {
            let mut sum = [0.0f32; 3];
            for s in 0..16 {
                let u = (x as f32 + (s % 4) as f32 / 4.0 + 0.125) / OUTPUT[0] as f32;
                let v = (y as f32 + (s / 4) as f32 / 4.0 + 0.125) / OUTPUT[1] as f32;
                sum = std::array::from_fn(|i| sum[i] + scene(u, v)[i] / 16.0);
            }
            truth.push(sum);
        }
    }
    let bench = Bench {
        host,
        ngx,
        out: crate::rr::test_texture(&host.device, OUTPUT, DXGI_FORMAT_R16G16B16A16_FLOAT).unwrap(),
        truth,
    };
    let most = [1280, 720];
    let request = |render, rr| {
        let sr = feature_request(Console::SeriesX, None, render, OUTPUT, true).for_sr(ngx.preset, ngx.without_fp8);
        if rr { sr.for_rr(true) } else { sr }
    };
    let whole = inputs(host, most);
    // Which way the jitter goes.
    let mut sign = 1.0;
    let mut best = f64::MIN;
    for s in [1.0f32, -1.0] {
        let (feature, _) = bench.feature(request(most, false), most);
        for frame in 0..20 {
            let jitter = draw(host, &whole, most, frame, false, s);
            assert!(succeeded(bench.evaluate(&feature, &whole, most, jitter, frame == 0, 1).0));
        }
        let q = bench.quality();
        eprintln!("jitter {s:+}: {q:.2} dB");
        if q > best {
            (sign, best) = (s, q);
        }
    }
    let used = || crate::cardmem::fresh_figures().map_or(0, |f| f.used >> 20);
    for rr in [false, true] {
        let name = if rr { "RR" } else { "SR" };
        let before = used();
        let (feature, took) = bench.feature(request(most, rr), most);
        eprintln!("{name}: feature for {most:?} made in {took:.0} ms, {} MB, takes {:?}", used().saturating_sub(before), feature.sizes);
        let mut frame = 0;
        let settle = |feature: &Feature, frame: &mut u32, first: bool| {
            for n in 0..32 {
                let jitter = draw(host, &whole, most, *frame, true, sign);
                *frame += 1;
                assert!(succeeded(bench.evaluate(feature, &whole, most, jitter, first && n == 0, 1).0));
            }
            bench.quality()
        };
        eprintln!("{name}: settled at {most:?}: {:.2} dB", settle(&feature, &mut frame, true));
        for rect in [[1200, 672], [1120, 624], [960, 544], [640, 352]] {
            let own = inputs(host, rect);
            let runs: [(&str, &Inputs, bool, bool); 4] = [
                ("same feature, own textures", &own, false, false),
                ("same feature, part of the textures", &whole, false, false),
                ("same feature, reset", &own, true, false),
                ("new feature", &own, true, true),
            ];
            for (how, inputs, reset, anew) in runs {
                let start = settle(&feature, &mut frame, false);
                let made = anew.then(|| bench.feature(request(rect, rr), rect));
                let used = made.as_ref().map_or(&feature, |made| &made.0);
                let mut said = String::new();
                let mut result = 0;
                for n in 1..=16u32 {
                    let jitter = draw(host, inputs, rect, frame, true, sign);
                    frame += 1;
                    result = bench.evaluate(used, inputs, rect, jitter, reset && n == 1, 1).0;
                    if n.is_power_of_two() {
                        said += &format!(" {n}: {:.2}", bench.quality());
                    }
                }
                let ms = (0..3)
                    .map(|_| bench.evaluate(used, inputs, rect, [0.0; 2], false, 8).1)
                    .fold(f64::MAX, f64::min);
                eprintln!(
                    "{name} {rect:?} {how}: {result:#x}, before {start:.2} dB, after frames{said}; {ms:.2} ms each{}",
                    made.as_ref().map_or(String::new(), |made| format!(", made in {:.0} ms", made.1)),
                );
            }
        }
        let ms = (0..3)
            .map(|_| bench.evaluate(&feature, &whole, most, [0.0; 2], false, 8).1)
            .fold(f64::MAX, f64::min);
        eprintln!("{name} {most:?}: {ms:.2} ms each");
    }
}
