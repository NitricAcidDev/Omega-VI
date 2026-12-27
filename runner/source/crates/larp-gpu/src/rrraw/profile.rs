//! Optional raw reflection profiler (`OMEGA_RAW_PROFILE=1`). Every
//! [`EVERY`] frames the card counts the samples of the layer's pass by brightness, before the pass
//! limits them, and one line per layer in the play log tells how many are above 48
//! ([`super::layers::BRIGHTEST`], where upstream drops them), where on the screen they are, and how many are black already as
//! the title hands them on. For opaque reflections, also distinguish bright, isolated
//! samples on smooth materials before weighting. No colours or guides are changed.
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use crate::host::HostList;

use super::energy::{ComputePass, OutputState, ReadView, WordBuffers, WordReadback, cached_pass, groups};
use super::layers::{BRIGHTEST, Layer};

/// Frames between two looks at one layer.
const EVERY: u32 = 120;
const WORDS: usize = 24;
const ROOT: &str = "RootConstants(num32BitConstants=2, b0), DescriptorTable(SRV(t0, numDescriptors=2), UAV(u0, numDescriptors=1))";
/// Upper ends of the brightness classes; the last class has none.
const CLASSES: [f32; 8] = [1.0, 4.0, 16.0, BRIGHTEST, 128.0, 512.0, 2048.0, 8192.0];

static PASS: OnceLock<Result<ComputePass, &'static str>> = OnceLock::new();
static FRAMES: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
static PENDING: Mutex<Vec<(Sample, [u32; 2], WordReadback)>> = Mutex::new(Vec::new());

#[derive(Clone, Copy)]
enum Sample {
    Layer(Layer),
    Opaque(u64),
}

fn requested(value: Option<&str>) -> bool {
    matches!(value.map(str::trim), Some("1" | "on" | "true" | "yes"))
}

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| requested(std::env::var("OMEGA_RAW_PROFILE").ok().as_deref()))
}

fn helpers() -> &'static str {
    static TEXT: OnceLock<String> = OnceLock::new();
    TEXT.get_or_init(|| {
        let ends = CLASSES.map(|end| format!("{end:?}")).join(", ");
        format!("static const float ends[{}] = {{ {ends} }};\n", CLASSES.len())
    })
}

fn pass() -> Result<&'static ComputePass, &'static str> {
    cached_pass(&PASS, ROOT, helpers(), SOURCE)
}

pub(super) fn prepare() -> Result<(), &'static str> {
    if on() {
        pass()?;
        opaque_pass()?;
    }
    Ok(())
}

/// Counts what the layer's pass is about to read, on the frames whose turn it is. Its inputs must
/// be compute-readable. A refusal is told once and leaves the layer alone.
pub(super) fn look(list: &HostList, layer: Layer, reads: [ReadView<'_>; 2], extent: [u32; 2]) {
    if !on() || !FRAMES[layer as usize].fetch_add(1, Relaxed).is_multiple_of(EVERY) {
        return;
    }
    let counted = pass().and_then(|pass| {
        let buffers = WordBuffers::new(pass.device(), [WORDS as u32, 1])?;
        pass.plan(reads, [buffers.view()], extent, groups(extent, 8), OutputState::Uav)?.record(list);
        Ok(buffers.finish(list, 0))
    });
    save(Sample::Layer(layer), extent, counted);
}

const OPAQUE_ROOT: &str = "RootConstants(num32BitConstants=3, b0), DescriptorTable(SRV(t0, numDescriptors=3), UAV(u0, numDescriptors=1))";

fn opaque_pass() -> Result<&'static ComputePass, &'static str> {
    static OPAQUE: OnceLock<Result<ComputePass, &'static str>> = OnceLock::new();
    cached_pass(&OPAQUE, OPAQUE_ROOT, "", OPAQUE_SOURCE)
}

pub(super) fn look_opaque(
    list: &HostList,
    reads: [ReadView<'_>; 3],
    extent: [u32; 2],
    half_rays: bool,
    serial: u64,
) {
    if !on() || !FRAMES[2].fetch_add(1, Relaxed).is_multiple_of(EVERY) {
        return;
    }
    let counted = opaque_pass().and_then(|pass| {
        let buffers = WordBuffers::new(pass.device(), [WORDS as u32, 1])?;
        let words = [extent[0], extent[1], u32::from(half_rays)];
        pass.plan(reads, [buffers.view()], words, groups(extent, 8), OutputState::Uav)?.record(list);
        Ok(buffers.finish(list, serial))
    });
    save(Sample::Opaque(serial), extent, counted);
}

fn save(sample: Sample, extent: [u32; 2], counted: Result<WordReadback, &'static str>) {
    match counted {
        Ok(readback) => PENDING.lock().unwrap_or_else(|e| e.into_inner()).push((sample, extent, readback)),
        Err(why) => {
            static TOLD: std::sync::Once = std::sync::Once::new();
            TOLD.call_once(|| tracing::warn!("raw reflections profiler: not counted: {why}"));
        }
    }
}

/// Tells what the card has counted by now.
pub(super) fn report() {
    if !on() {
        return;
    }
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).retain(|(sample, extent, readback)| match readback.poll_raw() {
        Ok(Some(words)) => {
            let report = match *sample {
                Sample::Layer(layer) => line(layer, *extent, &words),
                Sample::Opaque(serial) => opaque_line(serial, *extent, &words),
            };
            if let Some(line) = report {
                tracing::info!("{line}");
            }
            false
        }
        Ok(None) => true,
        Err(_) => false,
    });
}

fn opaque_line(serial: u64, [width, height]: [u32; 2], words: &[u32]) -> Option<String> {
    let &[smooth, bright, isolated, bad, peak, right, bottom, left, top, ..] = words else { return None };
    if smooth == 0 {
        return None;
    }
    let place = if isolated == 0 {
        "none".to_owned()
    } else {
        format!("x {}..{right} y {}..{bottom} of {width}x{height}", width.saturating_sub(left), height.saturating_sub(top))
    };
    Some(format!(
        "raw reflections profiler: layer=Opaque serial={serial} smooth={smooth} above_48={bright} \
         isolated={isolated} at=[{place}] nonfinite={bad} peak={}", f32::from_bits(peak)
    ))
}

// Only classify the inputs to the opaque pass, never attribute them to a
// particular object. A point light can also produce an isolated highlight.
const OPAQUE_SOURCE: &str = r#"
cbuffer Set : register(b0) { uint2 extent; uint half_rays; };
Texture2D<float4> samples : register(t0);
Texture2D<uint> rays : register(t1);
Texture2D<float4> material : register(t2);
RWBuffer<uint> found : register(u0);
groupshared uint smooth_count;
groupshared uint peak_bits;

bool traced(uint2 p) {
    uint word = rays[half_rays ? (p >> 1) : p];
    return word != 0xffffffffu && (word & 0x20000000u) == 0u;
}

void classify(uint2 p) {
    if (any(p >= extent) || !traced(p)) return;
    float rough = material[p].a;
    if (!(rough >= 0.0 && rough <= 0.35)) return;
    InterlockedAdd(smooth_count, 1u);
    float3 c = samples[p].rgb;
    if (!all(isfinite(c))) {
        InterlockedAdd(found[3], 1u);
        return;
    }
    float peak = max(c.r, max(c.g, c.b));
    InterlockedMax(peak_bits, asuint(max(peak, 0.0)));
    if (peak < 48.0) return;
    InterlockedAdd(found[1], 1u);
    uint comparable = 0u;
    for (int y = -1; y <= 1; ++y) {
        for (int x = -1; x <= 1; ++x) {
            int2 q = int2(p) + int2(x, y);
            if ((x == 0 && y == 0) || any(q < 0) || any(q >= int2(extent))) continue;
            if (!traced(q)) continue;
            float r = material[q].a;
            if (!(r >= 0.0 && r <= 0.35 && abs(r - rough) <= 0.1)) continue;
            float3 next = samples[q].rgb;
            if (!all(isfinite(next))) continue;
            if (max(next.r, max(next.g, next.b)) >= peak / 8.0) return;
            ++comparable;
        }
    }
    if (comparable < 4u) return;
    InterlockedAdd(found[2], 1u);
    InterlockedMax(found[5], p.x + 1u);
    InterlockedMax(found[6], p.y + 1u);
    InterlockedMax(found[7], extent.x - p.x);
    InterlockedMax(found[8], extent.y - p.y);
}

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex) {
    RAW_GATE
    if (lane == 0u) {
        smooth_count = 0u;
        peak_bits = 0u;
    }
    GroupMemoryBarrierWithGroupSync();
    classify(id.xy);
    GroupMemoryBarrierWithGroupSync();
    if (lane == 0u) {
        InterlockedAdd(found[0], smooth_count);
        InterlockedMax(found[4], peak_bits);
    }
}
"#;

/// One line of the log; none where the layer had no pixel (or its dispatch nothing to do).
fn line(layer: Layer, [width, height]: [u32; 2], words: &[u32]) -> Option<String> {
    let &[all, filled, bad, infinite, black, ref rest @ ..] = words else { return None };
    let (classes, rest) = rest.split_at_checked(CLASSES.len() + 1)?;
    let &[peak, right, bottom, left, top, ..] = rest else { return None };
    if all == 0 {
        return None;
    }
    let share = |n: u32| format!("{:.2}%", f64::from(n) * 100.0 / f64::from(all));
    let over: u32 = classes[4..].iter().sum::<u32>() + infinite;
    let place = if over == 0 {
        "none".to_owned()
    } else {
        format!("x {}..{} y {}..{} of {width}x{height}", width.saturating_sub(left), right, height.saturating_sub(top), bottom)
    };
    let classes = classes.iter().enumerate().map(|(i, n)| match CLASSES.get(i) {
        Some(end) => format!("<{end}:{n}"),
        None => format!("above:{n}"),
    }).collect::<Vec<_>>().join(" ");
    Some(format!(
        "raw reflections profiler: layer={layer:?} pixels={all} above_48={over} ({}) at=[{place}] peak={} \
         black={black} ({}) not_a_number={bad} infinite={infinite} filled={filled} brightness=[{classes}]",
        share(over), f32::from_bits(peak), share(black),
    ))
}

const SOURCE: &str = r#"
cbuffer Set : register(b0) { uint2 extent; };
Texture2D<float4> samples : register(t0);
Texture2D<uint> owners : register(t1);
RWBuffer<uint> found : register(u0);

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    RAW_GATE
    if (any(id.xy >= extent)) return;
    uint word = owners[id.xy];
    if (word == 0xffffffffu) return;
    InterlockedAdd(found[0], 1u);
    if ((word & (1u << 29u)) != 0u) InterlockedAdd(found[1], 1u);

    float3 color = samples[id.xy].rgb;
    if (!all(color > -65000.0)) {
        InterlockedAdd(found[2], 1u);
        return;
    }
    float peak = max(color.r, max(color.g, color.b));
    bool endless = !(peak < 65504.0);
    if (endless) {
        InterlockedAdd(found[3], 1u);
    } else {
        if (peak <= 0.0) InterlockedAdd(found[4], 1u);
        uint at = 0u;
        while (at < 8u && peak >= ends[at]) at++;
        InterlockedAdd(found[5u + at], 1u);
        InterlockedMax(found[14], asuint(max(peak, 0.0)));
    }
    if (endless || peak >= ends[3]) {
        InterlockedMax(found[15], id.x + 1u);
        InterlockedMax(found[16], id.y + 1u);
        InterlockedMax(found[17], extent.x - id.x);
        InterlockedMax(found[18], extent.y - id.y);
    }
}
"#;

#[cfg(test)]
mod tests {
    use super::super::energy::tests::{Fixture, READ, bytes_u32};
    use super::*;
    use windows::Win32::Graphics::Dxgi::Common::*;

    #[test]
    fn rrraw_profile_is_opt_in() {
        for value in [None, Some("0"), Some("off"), Some(""), Some("unknown")] {
            assert!(!requested(value));
        }
        for value in ["1", " on ", "true", "yes"] {
            assert!(requested(Some(value)));
        }
    }

    #[test]
    fn rrraw_profile_distinguishes_isolated_smooth_rays_from_streaks_and_missing_hits() {
        let size = [10, 4];
        let mut f = Fixture::new();
        let pass = f.pass(OPAQUE_ROOT, "", OPAQUE_SOURCE);
        let mut colors = [1.0f32; 40];
        colors[0] = 1024.0; // rough
        colors[8] = 2048.0; // no trace
        colors[12] = 128.0; // isolated
        colors[15] = 64.0;
        colors[16] = 64.0;
        colors[28] = 4096.0; // filled
        colors[30] = f32::INFINITY;
        let rgba = DXGI_FORMAT_R32G32B32A32_FLOAT;
        let samples = f.texture(
            size, rgba, 16, &bytes_u32(colors.into_iter().flat_map(|c| [c.to_bits(), 0, 0, 0])), READ, false,
        );
        let mut roughness = [0.1f32; 40];
        roughness[0] = 0.8;
        let material = f.texture(
            size, rgba, 16, &bytes_u32(roughness.into_iter().flat_map(|r| [0, 0, 0, r.to_bits()])), READ, false,
        );
        let mut rays = [0x80000000; 10];
        rays[4] = u32::MAX;
        rays[9] = 0xa0000000;
        let owners = f.texture([5, 2], DXGI_FORMAT_R32_UINT, 4, &bytes_u32(rays), READ, false);
        let buffers = WordBuffers::new(pass.device(), [WORDS as u32, 1]).unwrap();
        f.dispatch(
            &pass,
            &[
                ReadView::texture(&samples, rgba),
                ReadView::texture(&owners, DXGI_FORMAT_R32_UINT),
                ReadView::texture(&material, rgba),
            ],
            &[buffers.view()], &[10, 4, 1], groups(size, 8), OutputState::Uav,
        );
        let words = buffers.read_after(&f);
        assert_eq!(words[..4], [31, 3, 1, 1]);
        assert_eq!(f32::from_bits(words[4]), 128.0);
        let line = opaque_line(77, size, &words).unwrap();
        assert!(line.contains("layer=Opaque serial=77 smooth=31 above_48=3 isolated=1 at=[x 2..3 y 1..2 of 10x4]"), "{line}");
        assert_eq!(opaque_line(77, size, &[0; WORDS]), None);
    }

    #[test]
    fn rrraw_profile_counts_bright_black_and_broken_samples_and_where() {
        let size = [8, 1];
        let mut f = Fixture::new();
        let pass = f.pass(ROOT, helpers(), SOURCE);
        let colors = [0.0, 0.5, 47.0, 48.0, 1000.0, f32::INFINITY, f32::NAN, 9999.0];
        let samples = f.texture(
            size, DXGI_FORMAT_R32G32B32A32_FLOAT, 16,
            &bytes_u32(colors.iter().flat_map(|c| [c.to_bits(), 0, 0, 0])), READ, false,
        );
        let mut words = [0x80000000; 8];
        words[2] = 0xa0000000;
        words[7] = u32::MAX;
        let owners = f.texture(size, DXGI_FORMAT_R32_UINT, 4, &bytes_u32(words), READ, false);
        let buffers = WordBuffers::new(pass.device(), [WORDS as u32, 1]).unwrap();
        f.dispatch(
            &pass,
            &[
                ReadView::texture(&samples, DXGI_FORMAT_R32G32B32A32_FLOAT),
                ReadView::texture(&owners, DXGI_FORMAT_R32_UINT),
            ],
            &[buffers.view()], &size, [1, 1], OutputState::Uav,
        );
        let words = buffers.read_after(&f);
        assert_eq!(words[..5], [7, 1, 1, 1, 1]);
        assert_eq!(words[5..14], [2, 0, 0, 1, 1, 0, 1, 0, 0]);
        assert_eq!(f32::from_bits(words[14]), 1000.0);
        let line = line(Layer::Water, size, &words).unwrap();
        for part in ["layer=Water", "pixels=7", "above_48=3 (42.86%)", "at=[x 3..6 y 0..1 of 8x1]", "peak=1000", "black=1 (14.29%)"] {
            assert!(line.contains(part), "{part}: {line}");
        }
        assert_eq!(super::line(Layer::Water, size, &[0; WORDS]), None);
    }
}
