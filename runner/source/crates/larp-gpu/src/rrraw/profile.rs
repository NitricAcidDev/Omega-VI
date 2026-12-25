//! Omega: a profiler for the reflections raw reflections put on water and glass. Every
//! [`EVERY`] frames the card counts the samples of the layer's pass by brightness, before the pass
//! limits them, and one line per layer in the play log tells how many are above 48
//! ([`super::layers::BRIGHTEST`], where upstream drops them), where on the screen they are, and how many are black already as
//! the title hands them on. It changes nothing of the picture. `OMEGA_RAW_PROFILE=0` leaves it out.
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
static FRAMES: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static PENDING: Mutex<Vec<(Layer, [u32; 2], WordReadback)>> = Mutex::new(Vec::new());

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("OMEGA_RAW_PROFILE").is_ok_and(|v| matches!(v.trim(), "0" | "off")))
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
    if on() { pass().map(|_| ()) } else { Ok(()) }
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
    match counted {
        Ok(readback) => PENDING.lock().unwrap_or_else(|e| e.into_inner()).push((layer, extent, readback)),
        Err(why) => {
            static TOLD: std::sync::Once = std::sync::Once::new();
            TOLD.call_once(|| tracing::warn!("raw reflections profiler: not counted: {why}"));
        }
    }
}

/// Tells what the card has counted by now.
pub(super) fn report() {
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).retain(|(layer, extent, readback)| match readback.poll_raw() {
        Ok(Some(words)) => {
            if let Some(line) = line(*layer, *extent, &words) {
                tracing::info!("{line}");
            }
            false
        }
        Ok(None) => true,
        Err(_) => false,
    });
}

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
