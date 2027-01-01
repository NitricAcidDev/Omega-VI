//! Accumulate the neighbourhood in scene light. Never clip the past to this frame's rays.
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, Once, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use super::{calm, distance, energy, hit::Camera};
use crate::host::HostList;
use energy::{ComputePass, OutputState, ReadView, WriteView, cached_pass, groups};

static ON: crate::playtest::Trial = crate::playtest::Trial::live("reflection_glow", "OMEGA_REFLECTION_GLOW", false);

pub(super) fn on() -> bool {
    ON.on() && energy::calms_dots()
}

static CUT: AtomicU64 = AtomicU64::new(0);

pub(crate) fn camera_cut() {
    CUT.fetch_add(1, Relaxed);
}

pub(super) fn fallback(why: &'static str) {
    static NOTE: Once = Once::new();
    NOTE.call_once(|| tracing::warn!("raw reflections: using reflection_dots without glow: {why}"));
    camera_cut();
}

const LIGHT: DXGI_FORMAT = DXGI_FORMAT_R16G16B16A16_FLOAT;
const GUIDE: DXGI_FORMAT = DXGI_FORMAT_R32G32_UINT;
const REST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;

struct History {
    mean: ID3D12Resource,
    guide: ID3D12Resource,
}

pub(super) struct Kept {
    extent: [u32; 2],
    current: ID3D12Resource,
    history: [History; 2],
    turn: usize,
    previous: Option<(u64, u64, Camera)>,
}

static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

pub(super) fn clear() {
    KEPT.lock().unwrap_or_else(|e| e.into_inner()).take();
}

#[derive(Clone, Copy)]
pub(super) struct Inputs<'a> {
    pub camera: Camera,
    pub depth: &'a ID3D12Resource,
    pub distance: &'a ID3D12Resource,
}

impl Kept {
    pub(super) fn new(device: &ID3D12Device, extent: [u32; 2]) -> Result<Self, &'static str> {
        energy::check_extent(extent)?;
        let picture = |format| calm::picture(device, extent, format, REST);
        let history = || {
            Ok::<_, &'static str>(History {
                mean: picture(LIGHT)?,
                guide: picture(GUIDE)?,
            })
        };
        Ok(Self {
            extent,
            current: picture(LIGHT)?,
            history: [history()?, history()?],
            turn: 0,
            previous: None,
        })
    }

    pub(super) fn advance(&mut self, present: u64, cut: u64, camera: Camera) {
        self.previous = Some((present, cut, camera));
        self.turn ^= 1;
    }

    pub(super) fn step<'a>(
        &'a self,
        present: u64,
        cut: u64,
        inputs: Inputs<'a>,
        reads: [ReadView<'a>; 6],
        writes: [WriteView<'a>; 2],
        energy: [u32; 12],
    ) -> Result<Step<'a>, &'static str> {
        let size = self.extent;
        energy::check_texture(inputs.distance, size, DXGI_FORMAT_R16G16_FLOAT)?;
        let depth = distance::depth_view(inputs.depth, size)?;
        let now = inputs.camera;
        let previous = self
            .previous
            .filter(|(last, epoch, then)| cut == *epoch && !calm::expired(present, *last) && continuous(now, *then));
        let mut words = [0; 36];
        words[..2].copy_from_slice(&size);
        words[2] = u32::from(previous.is_some());
        words[3..7].copy_from_slice(&[energy[0], energy[1], energy[2], energy[8]]);
        camera_words(&mut words, now, previous.map_or(now, |(_, _, then)| then));
        let last = &self.history[self.turn ^ 1];
        let next = &self.history[self.turn];
        let [first, second] = writes;
        Ok(Step {
            gather: [first, second, WriteView::texture(&self.current, size, LIGHT)?],
            reads: [
                ReadView::texture(&self.current, LIGHT),
                reads[1],
                reads[2],
                depth,
                ReadView::texture(inputs.distance, DXGI_FORMAT_R16G16_FLOAT),
                reads[4],
                ReadView::texture(&last.mean, LIGHT),
                ReadView::texture(&last.guide, GUIDE),
            ],
            writes: [
                first,
                second,
                WriteView::texture(&next.mean, size, LIGHT)?,
                WriteView::texture(&next.guide, size, GUIDE)?,
            ],
            words,
            current: &self.current,
            next,
        })
    }
}

// Catch a jump even if the upscale reset is recorded after the opaque resolve.
fn continuous(now: Camera, then: Camera) -> bool {
    (0..3)
        .map(|i| (now.position[i] - then.position[i]).powi(2))
        .sum::<f32>()
        < 4.0
        && (0..3).all(|r| {
            (0..3)
                .map(|i| now.view_to_world[r][i] * then.view_to_world[r][i])
                .sum::<f32>()
                > 0.9
        })
}

// The opaque resolve has no water back matrix. Build the same rows from trace cameras,
// subtracting world origins before projection. Project both ends of the reflected ray.
fn camera_words(words: &mut [u32; 36], now: Camera, then: Camera) {
    words[8] = (-now.projection[3][2]).to_bits();
    words[9] = (-1.0 - now.projection[2][2]).to_bits();
    for i in 0..3 {
        let x = now.view_to_world[0][i] / now.projection[0][0];
        let y = now.view_to_world[1][i] / now.projection[1][1];
        let z = -now.view_to_world[2][i] + x * now.jitter[0] + y * now.jitter[1];
        words[12 + i * 4..15 + i * 4].copy_from_slice(&[x, y, z].map(f32::to_bits));
    }
    let row = |r: usize, i: usize| {
        let axis = then.view_to_world[r];
        if i < 3 {
            axis[i]
        } else {
            (0..3).map(|j| axis[j] * (now.position[j] - then.position[j])).sum()
        }
    };
    for i in 0..4 {
        let w = -row(2, i);
        words[32 + i] = w.to_bits();
        for r in 0..2 {
            words[24 + r * 4 + i] = (row(r, i) * then.projection[r][r] - then.jitter[r] * w).to_bits();
        }
    }
}

pub(super) struct Step<'a> {
    pub gather: [WriteView<'a>; 3],
    pub reads: [ReadView<'a>; 8],
    pub writes: [WriteView<'a>; 4],
    pub words: [u32; 36],
    current: &'a ID3D12Resource,
    next: &'a History,
}

impl Step<'_> {
    pub(super) fn turn(&self, list: &ID3D12GraphicsCommandList, gather: bool, write: bool) {
        // SAFETY: only our own pictures transition. The title outputs stay UAV throughout.
        unsafe {
            if gather {
                list.ResourceBarrier(&[calm::turned(self.current, write)]);
            } else {
                list.ResourceBarrier(&[
                    calm::turned(&self.next.mean, write),
                    calm::turned(&self.next.guide, write),
                ]);
            }
        }
    }
}

pub(super) fn gather_helpers() -> &'static str {
    static HELPERS: OnceLock<String> = OnceLock::new();
    HELPERS.get_or_init(|| format!("{}#define RR_GLOW 1\n{}", energy::DOTS, energy::PACKING))
}

pub(super) const ROOT: &str =
    "RootConstants(num32BitConstants=36, b0), DescriptorTable(SRV(t0, numDescriptors=8), UAV(u0, numDescriptors=4))";

fn passes() -> Result<[&'static ComputePass; 2], &'static str> {
    static GATHER: OnceLock<Result<ComputePass, &'static str>> = OnceLock::new();
    static RESOLVE: OnceLock<Result<ComputePass, &'static str>> = OnceLock::new();
    Ok([
        cached_pass(&GATHER, energy::COUNTS_ROOT, gather_helpers(), energy::SOURCE)?,
        cached_pass(&RESOLVE, ROOT, energy::PACKING, SOURCE)?,
    ])
}

pub(super) fn prepare() -> Result<(), &'static str> {
    on();
    passes().map(|_| ())
}

pub(super) fn record(
    list: &HostList,
    inputs: Inputs<'_>,
    extent: [u32; 2],
    reads: [ReadView<'_>; 6],
    writes: [WriteView<'_>; 2],
    words: [u32; 12],
) -> Result<(), &'static str> {
    let [gather, resolve] = passes()?;
    let mut slot = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if slot.as_ref().is_none_or(|k| k.extent != extent) {
        *slot = Some(super::made_once("reflection glow", extent, LIGHT, || {
            Kept::new(gather.device(), extent)
        })?);
    }
    let kept = slot.as_mut().unwrap();
    let present = crate::queue::presented();
    let cut = CUT.load(Relaxed);
    let step = kept.step(present, cut, inputs, reads, writes, words)?;
    // Reserve both before touching either target, so any failure can still take the dots path.
    let first = gather.plan(reads, step.gather, words, groups(extent, 16), OutputState::Uav)?;
    let second = resolve.plan(step.reads, step.writes, step.words, groups(extent, 8), OutputState::Uav)?;
    list.mark_work();
    step.turn(&list.list, true, true);
    first.record(list);
    step.turn(&list.list, true, false);
    step.turn(&list.list, false, true);
    second.record(list);
    step.turn(&list.list, false, false);
    kept.advance(present, cut, inputs.camera);
    Ok(())
}

pub(super) const SOURCE: &str = concat!(
    r#"
cbuffer Set : register(b0) {
    uint2 extent;
    uint has_last;
    uint flags;
    float2 told_scales;
    float inv_rate;
    uint pad;
    float4 deep;
    float4 eye_x, eye_y, eye_z;
    float4 back_x, back_y, back_w;
};
Texture2D<float4> neighbourhood : register(t0);
Texture2D<uint> owners : register(t1);
Texture2D<float4> material : register(t2);
Texture2D<float> depth_in : register(t3);
Texture2D<float2> hit_in : register(t4);
ByteAddressBuffer scales_in : register(t5);
Texture2D<float4> last : register(t6);
Texture2D<uint2> guide : register(t7);
RWTexture2D<uint> lit : register(u0);
RWTexture2D<uint> second_lit : register(u1);
RWTexture2D<float4> next_mean : register(u2);
RWTexture2D<uint2> next_guide : register(u3);
"#,
    calm::reprojection!(),
    r#"

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    RAW_GATE
    int2 p = int2(id.xy);
    if (any(id.xy >= extent)) return;
    float4 m = neighbourhood[p];
    float4 ground = material[p];
    float rough = ground.a;
    float depth = depth_in[p];
    if (m.a < 0.0 || !(rough > 0.08) || !(depth > 0.0)) {
        next_mean[p] = 0.0;
        next_guide[p] = 0u;
        return;
    }
    uint4 b = uint4(saturate(ground) * 255.0 + 0.5);
    uint bits = b.x | (b.y << 8) | (b.z << 16) | (b.w << 24);
    float away = deep.x / (1.0 + deep.y - depth);
    float3 eye[3] = { eye_x.xyz, eye_y.xyz, eye_z.xyz };
    float4 back[3] = { back_x, back_y, back_w };
    float2 to;
    float expected;
    float count = 1.0;
    [branch]
    if (has_last != 0u && previous_pixel(p, away, eye, back, smoothstep(0.25, 0.4, rough), to, expected)) {
        float3 normal = decode_normal(bits);
        float4 sum = 0.0;
        float weight = 0.0;
        float age = 0.0;
        [unroll]
        for (uint i = 0; i < 4; ++i) {
            int2 o = int2(i & 1u, i >> 1u);
            int2 q = int2(floor(to)) + o;
            if (any(q < 0) || any(q >= int2(extent))) continue;
            uint2 was = guide[q];
            uint frames = was.x >> 16;
            if (frames == 0u || abs(f16tof32(was.x) - expected) > max(0.01, expected * 0.05)
                || abs(float(was.y >> 24) / 255.0 - rough) > 0.1
                || dot(decode_normal(was.y), normal) < 0.9) continue;
            float2 w = 1.0 - abs(frac(to) - float2(o));
            float share = w.x * w.y;
            sum += last[q] * share;
            weight += share;
            age += float(frames) * share;
        }
        if (weight > 0.0) {
            count = min(round(age / weight) + 1.0, 16.0);
            float4 history = sum / weight;
            m = history + (m - history) / count;
        }
    }
    next_mean[p] = m;
    next_guide[p] = uint2(f32tof16(min(away, 65504.0)) | (uint(count) << 16), bits);
    float part = m.a * smoothstep(0.08, 0.20, rough);
    if (!(part > 0.0)) return;

    uint word = lit[p];
    float3 own = float3(word & 511u, (word >> 9) & 511u, (word >> 18) & 511u) * exp2(float(word >> 27) - 24.0);
    float2 scales = (flags & 1u) != 0u ? asfloat(scales_in.Load2(0)) : told_scales;
    float3 mean = m.rgb * (scales.x * scales.y) * ray_rate(owners[p], flags, inv_rate);
    if ((flags & 16u) != 0u) mean.r *= tint_scale(flags);
    uint result = pack_title_rgb9e5(lerp(own, 0.85 * mean + 0.15 * min(own, 2.0 * mean), part));
    lit[p] = result;
    if ((flags & 32u) != 0u) second_lit[p] = result;
}
"#
);

#[cfg(test)]
pub(super) fn dispatch(
    f: &mut energy::tests::Fixture,
    passes: [&ComputePass; 2],
    kept: &mut Kept,
    frame: u64,
    cut: u64,
    inputs: Inputs<'_>,
    reads: [ReadView<'_>; 6],
    writes: [WriteView<'_>; 2],
    words: [u32; 12],
) {
    let step = kept.step(frame, cut, inputs, reads, writes, words).unwrap();
    step.turn(&f.list, true, true);
    f.dispatch(
        passes[0],
        &reads,
        &step.gather,
        &words,
        groups(kept.extent, 16),
        OutputState::Uav,
    );
    step.turn(&f.list, true, false);
    step.resolve(f, passes[1], kept.extent);
    kept.advance(frame, cut, inputs.camera);
}

#[cfg(test)]
impl Step<'_> {
    fn resolve(&self, f: &mut energy::tests::Fixture, pass: &ComputePass, size: [u32; 2]) {
        self.turn(&f.list, false, true);
        f.dispatch(
            pass,
            &self.reads,
            &self.writes,
            &self.words,
            groups(size, 8),
            OutputState::Uav,
        );
        self.turn(&f.list, false, false);
    }
}

#[cfg(test)]
#[path = "glow_tests.rs"]
mod tests;
