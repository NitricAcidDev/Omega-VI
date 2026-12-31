//! The title's own sharing of reflection rays between neighbours, for raw mode.
//!
//! Each pixel traces one ray, in a random direction within the spread its roughness stands for. The
//! title then runs four steps: a filter that lends a pixel the rays of its neighbours
//! (`CS_SpatialFilter`), a history, a blur where that history is short, and on the smaller grid of a
//! console a way back to the full size. Raw mode leaves out all four. The last three soften or repeat
//! what Ray Reconstruction does; the first does not. It works out how much each neighbour's ray, by
//! the very place it met, belongs to this pixel's own mirror image. A mirror takes none, and a rough
//! floor several. So the picture keeps its shape and a pixel no longer hangs on a single ray.
//!
//! This is that filter with fewer rays and from nearer by, ahead of the pass that weighs the light
//! ([`super::energy`]), so that Ray Reconstruction still gets a picture of single pixels to clean. It
//! needs how far this frame's rays went. Where the card does not have that yet, by the stamp the
//! trace leaves, every pixel keeps its own ray.
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use crate::host::HostList;

use super::distance::depth_view;
use super::energy::{
    ComputePass, Constants, GUIDES_READ, OutputState, Prepared, ReadView, WordReadback, WriteView, cached_pass,
    check_extent, check_texture, groups, title_view, validate_slice,
};
use super::{calm, hit};

/// `OMEGA_RAW_GAME_FILTER=1`: a pixel also gets the light of its neighbours' rays, as in the title.
pub(super) fn on() -> bool {
    static ON: crate::playtest::Trial =
        crate::playtest::Trial::by_hand("raw_game_filter", "OMEGA_RAW_GAME_FILTER", false);
    ON.on()
}

const LIGHT: DXGI_FORMAT = DXGI_FORMAT_R11G11B10_FLOAT;
/// Frames between two looks at what became of it: whether the distances were this frame's, the
/// squares of 8 by 8 pixels, and those of them where neighbours lent something.
const EVERY: u64 = 600;
const TALLY: u32 = 3;

static DONE: AtomicU64 = AtomicU64::new(0);
static LEFT: AtomicU64 = AtomicU64::new(0);

/// Notes whether a frame's rays were shared, or each pixel keeps its own because of `why`.
pub(super) fn note(shown: Result<(), &'static str>) {
    match shown {
        Ok(()) => _ = DONE.fetch_add(1, Relaxed),
        Err(why) => {
            let n = LEFT.fetch_add(1, Relaxed) + 1;
            if n <= 4 || n.is_power_of_two() {
                tracing::info!("raw reflections: rays are not shared n={n} why=\"{why}\"");
            }
        }
    }
}

/// Frames whose rays were shared, and that asked for it in vain.
pub(super) fn counts() -> [u64; 2] {
    [DONE.load(Relaxed), LEFT.load(Relaxed)]
}

/// This frame's rays as the trace left them, by our copies.
#[derive(Clone)]
pub(super) struct Trace {
    pub distance: ID3D12Resource,
    pub words: ID3D12Resource,
    pub stamp: ID3D12Resource,
    pub clock: ID3D12Resource,
}

pub(super) struct Inputs<'a> {
    pub samples: &'a ID3D12Resource,
    pub trace: &'a Trace,
    pub depth: &'a ID3D12Resource,
    pub material: &'a ID3D12Resource,
    pub material_srv: Option<D3D12_SHADER_RESOURCE_VIEW_DESC>,
    pub exposure: &'a ID3D12Resource,
    pub exposure_srv: Option<D3D12_SHADER_RESOURCE_VIEW_DESC>,
    pub scales: Constants<'a, [f32; 1]>,
    /// How strongly bright rays count less: the word at 0x190 of the frame's constants.
    pub tone: Constants<'a, [f32; 1]>,
    /// The words at [`calm::EYE_AT`].
    pub eye: Constants<'a, [f32; 11]>,
}

/// The shared light at one size of the picture.
pub(super) struct Kept {
    pub light: ID3D12Resource,
    tally: ID3D12Resource,
    readback: ID3D12Resource,
    turn: AtomicU32,
}

impl Kept {
    pub(super) fn new(device: &ID3D12Device, extent: [u32; 2]) -> Result<Self, &'static str> {
        check_extent(extent)?;
        Ok(Self {
            light: calm::picture(device, extent, LIGHT, GUIDES_READ)?,
            tally: hit::make_buffer(device, u64::from(TALLY) * 4, D3D12_HEAP_TYPE_DEFAULT,
                D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)?,
            readback: hit::make_buffer(device, u64::from(TALLY) * 4, D3D12_HEAP_TYPE_READBACK,
                D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST)?,
            turn: AtomicU32::new(0),
        })
    }
}

static KEPT: Mutex<Option<([u32; 2], Arc<Kept>)>> = Mutex::new(None);
static TOLD: Mutex<Option<WordReadback>> = Mutex::new(None);

pub(super) fn clear() {
    KEPT.lock().unwrap_or_else(|e| e.into_inner()).take();
}

/// What is kept at this size. Lists under way hold on to that of another size.
pub(super) fn kept(extent: [u32; 2]) -> Result<Arc<Kept>, &'static str> {
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((size, kept)) = &*kept
        && *size == extent
    {
        return Ok(kept.clone());
    }
    let host = crate::host::host().ok_or("no host device for the shared rays")?;
    let made = super::made_once("the shared rays", extent, LIGHT, || Kept::new(&host.device, extent).map(Arc::new))?;
    *kept = Some((extent, made.clone()));
    Ok(made)
}

const READS: usize = 11;
const WRITES: usize = 2;
const WORDS: usize = 20;
const ROOT: &str = "RootConstants(num32BitConstants=20, b0), DescriptorTable(SRV(t0, numDescriptors=11), UAV(u0, numDescriptors=2))";

pub(super) type Step<'a> = ([ReadView<'a>; READS], [WriteView<'a>; WRITES], [u32; WORDS]);

pub(super) fn step<'a>(kept: &'a Kept, inputs: Inputs<'a>, extent: [u32; 2]) -> Result<Step<'a>, &'static str> {
    check_extent(extent)?;
    check_texture(inputs.samples, extent, LIGHT)?;
    // (Raw mode traces at the full size. On a smaller grid a ray belongs to several pixels.)
    check_texture(&inputs.trace.distance, extent, DXGI_FORMAT_R16G16_FLOAT)?;
    check_texture(&inputs.trace.words, extent, DXGI_FORMAT_R32_UINT)?;
    let depth = depth_view(inputs.depth, extent)?;
    let material = title_view(inputs.material, extent, inputs.material_srv)?;
    let exposure = title_view(inputs.exposure, [1, 1], inputs.exposure_srv)?;
    let mut words = [0; WORDS];
    words[..2].copy_from_slice(&extent);
    words[3] = kept.turn.fetch_add(1, Relaxed);
    let scales = told(inputs.scales, 4, 0, &mut words, |_| 4)?;
    let tone = told(inputs.tone, 0x194, 1, &mut words, |_| 5)?;
    // Two for the depth, then three rows of three.
    let eye = told(inputs.eye, calm::EYE_BYTES, 2, &mut words, |i| if i < 2 { 6 + i } else { 8 + (i - 2) / 3 * 4 + (i - 2) % 3 })?;
    Ok((
        [
            ReadView::texture(inputs.samples, LIGHT),
            ReadView::texture(&inputs.trace.words, DXGI_FORMAT_R32_UINT),
            ReadView::texture(&inputs.trace.distance, DXGI_FORMAT_R16G16_FLOAT),
            depth, material, exposure, scales, tone, eye,
            ReadView::Stamp(&inputs.trace.stamp), ReadView::Stamp(&inputs.trace.clock),
        ],
        [WriteView::texture(&kept.light, extent, LIGHT)?, WriteView::buffer(&kept.tally, 0, TALLY)],
        words,
    ))
}

/// Has numbers in the words the pass is told, or where the card has them: bit `bit` of the third word.
fn told<'a, const N: usize>(
    from: Constants<'a, [f32; N]>, bytes: usize, bit: u32, words: &mut [u32; WORDS], at: impl Fn(usize) -> usize,
) -> Result<ReadView<'a>, &'static str> {
    match from {
        Constants::Cpu(values) => {
            for (i, value) in values.into_iter().enumerate() {
                words[at(i)] = value.to_bits();
            }
            Ok(ReadView::Raw(None))
        }
        Constants::Gpu(slice) => {
            validate_slice(&slice, bytes as u32)?;
            words[2] |= 1 << bit;
            Ok(ReadView::Raw(Some(slice)))
        }
    }
}

/// The pass of a frame, ready to be recorded.
pub(super) struct Planned<'a> {
    pass: Prepared<'a, READS, WRITES, WORDS>,
    kept: &'a Kept,
}

pub(super) fn plan<'a>(kept: &'a Kept, inputs: Inputs<'a>, extent: [u32; 2]) -> Result<Planned<'a>, &'static str> {
    let (reads, writes, words) = step(kept, inputs, extent)?;
    Ok(Planned { pass: pass()?.plan(reads, writes, words, groups(extent, 8), OutputState::Read)?, kept })
}

impl Planned<'_> {
    pub(super) fn record(self, list: &HostList) {
        self.pass.record(list);
        if DONE.load(Relaxed).is_multiple_of(EVERY) {
            let mut told = TOLD.lock().unwrap_or_else(|e| e.into_inner());
            if told.is_none() {
                *told = Some(WordReadback::copy(list, &self.kept.tally, &self.kept.readback, TALLY));
            }
        }
    }
}

/// Writes what the card has told by now to the play log.
pub(super) fn report() {
    let mut told = TOLD.lock().unwrap_or_else(|e| e.into_inner());
    let words = match told.as_ref().map(WordReadback::poll_raw) {
        None | Some(Ok(None)) => return,
        Some(Ok(words)) => words,
        Some(Err(_)) => None,
    };
    *told = None;
    if let Some(&[frames, squares, lent]) = words.as_deref() {
        let percent = f64::from(lent) / f64::from(squares.max(1)) * 100.0;
        tracing::info!("raw reflections: rays shared so far frames={frames} of={} squares_helped_percent={percent:.0}", counts()[0]);
    }
}

fn pass() -> Result<&'static ComputePass, &'static str> {
    static PASS: OnceLock<Result<ComputePass, &'static str>> = OnceLock::new();
    cached_pass(&PASS, ROOT, "", SOURCE)
}

pub(super) fn prepare() -> Result<(), &'static str> {
    // (It can be turned on while the game runs.)
    on();
    pass().map(|_| ())
}

pub(super) const SOURCE: &str = r#"
cbuffer Set : register(b0) {
    uint2 extent;
    uint on_card;       // 1: the scale, 2: the tone, 4: the eye are in their buffers, not here
    uint turn;
    float told_scale;
    float told_tone;
    float2 told_depth;
    float3 told_eye_x;
    float pad0;
    float3 told_eye_y;
    float pad1;
    float3 told_eye_z;
    float pad2;
};
Texture2D<float4> samples : register(t0);
Texture2D<uint> words : register(t1);
Texture2D<float2> hit_in : register(t2);    // how far a ray went, below zero to the sky; how likely it was
Texture2D<float> depth_in : register(t3);
Texture2D<float4> material : register(t4);
Texture2D<float4> exposure : register(t5);
ByteAddressBuffer scales_in : register(t6);
ByteAddressBuffer frame_in : register(t7);
ByteAddressBuffer eye_in : register(t8);
ByteAddressBuffer stamp : register(t9);
ByteAddressBuffer clock : register(t10);
RWTexture2D<float3> shared_light : register(u0);
RWBuffer<uint> tally : register(u1);

groupshared uint lent_here;

static const float3 LUMA = float3(0.2125, 0.7154, 0.0721);
// Neighbours asked, and how far away they are at most, in pixels of a 720 line picture. The title
// asks up to 24; Ray Reconstruction wants light that differs from pixel to pixel.
static const uint ASKED = 8u;
static const float FARTHEST = 9.0;
// Below this a surface is a mirror: no neighbour's ray fits it.
static const float MIRROR = 0.05;

uint shuffle(uint x) {
    x ^= x >> 16;
    x *= 0x7feb352du;
    x ^= x >> 15;
    x *= 0x846ca68bu;
    x ^= x >> 16;
    return x;
}

float3 unfold(uint p) {
    float2 o = float2(p & 0xfffu, (p >> 12) & 0xfffu) * (2.0 / 4095.0) - 1.0;
    float z = 1.0 - abs(o.x) - abs(o.y);
    float t = saturate(-z);
    o.x += (o.x >= 0.0) ? -t : t;
    o.y += (o.y >= 0.0) ? -t : t;
    return normalize(float3(o.x, o.y, z));
}

bool has_ray(uint word) {
    return word != 0xffffffffu && (word & 0x20000000u) == 0u;
}

float3 light_of(int2 p) {
    float3 c = samples[p].rgb;
    return isfinite(dot(c, 1.0)) ? max(c, 0.0) : 0.0;
}

// How much of a facet the others around it hide, on a surface this rough (Smith, GGX).
float hidden(float cosine, float a2) {
    float c2 = cosine * cosine;
    return 0.5 * (sqrt(1.0 + a2 * (1.0 - c2) / c2) - 1.0);
}

static float2 deep;
static float3 eye[3];

// The way through the middle of a pixel, one step ahead.
float3 way(int2 p) {
    float3 at = float3((float2(p) + 0.5) / float2(extent) * float2(2.0, -2.0) + float2(-1.0, 1.0), 1.0);
    return float3(dot(eye[0], at), dot(eye[1], at), dot(eye[2], at));
}

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 at : SV_GroupThreadID, uint3 id : SV_DispatchThreadID) {
    RAW_GATE
    if (all(at.xy == 0u)) lent_here = 0u;
    GroupMemoryBarrierWithGroupSync();

    // The trace of this very frame ran ahead of this pass.
    uint now = clock.Load(0);
    bool fresh = stamp.Load(4) == 1u && stamp.Load(0) == now && stamp.Load(16) == now;
    int2 p = int2(id.xy);
    bool inside = all(id.xy < extent);
    float3 own = inside ? light_of(p) : 0.0;
    uint word = inside ? words[p] : 0xffffffffu;
    float4 ground = inside ? material[p] : 0.0;
    float depth = inside ? depth_in[p] : 0.0;
    float rough = ground.a;
    float scale = (on_card & 1u) != 0u ? asfloat(scales_in.Load(0)) : told_scale;
    float tone = (on_card & 2u) != 0u ? asfloat(frame_in.Load(0x190)) : told_tone;
    tone *= scale * exposure[uint2(0, 0)].r;
    if (!isfinite(tone) || !(tone > 0.0)) tone = 0.0;
    float3 result = own;

    [branch]
    if (fresh && has_ray(word) && depth > 0.0 && rough > MIRROR && rough <= 1.0) {
        deep = (on_card & 4u) != 0u ? asfloat(eye_in.Load2(8)) : told_depth;
        eye[0] = told_eye_x;
        eye[1] = told_eye_y;
        eye[2] = told_eye_z;
        if ((on_card & 4u) != 0u) {
            eye[0] = asfloat(eye_in.Load3(16));
            eye[1] = asfloat(eye_in.Load3(28));
            eye[2] = asfloat(eye_in.Load3(40));
        }
        uint3 b = uint3(saturate(ground.rgb) * 255.0 + 0.5);
        float3 n = unfold(b.r | (b.g << 8) | (b.b << 16));
        float away = deep.x / (1.0 + deep.y - depth);
        float3 along = way(p);
        float3 place = along * away;
        float3 v = -normalize(along);
        float nv = max(dot(n, v), 1e-4);
        float a = max(rough * rough, 1e-3);
        float a2 = a * a;
        float hidden_v = hidden(nv, a2);

        // What its own ray counts: the likelihood of the ray is in its light already.
        float3 h = unfold(word);
        float nl = max(dot(n, 2.0 * dot(v, h) * h - v), 1e-4);
        float sum_w = (1.0 + hidden_v) / (1.0 + hidden_v + hidden(nl, a2));
        float own_w = sum_w;
        float3 sum = own * (sum_w / (1.0 + tone * dot(own, LUMA)));

        // The places asked are others in every pixel and every frame.
        uint seed = shuffle(uint(p.x) * 1973u + uint(p.y) * 9277u + (turn & 1023u) * 26699u);
        float turned = float(seed & 0xffffu) * (6.2831853 / 65536.0);
        float shift = float(seed >> 16) / 65536.0;
        float reach = FARTHEST * float(extent.y) / 720.0 * saturate(rough * (1.0 / 0.3));
        [loop]
        for (uint i = 0u; i < ASKED; ++i) {
            float angle = turned + float(i) * 2.3999632;
            float2 off = reach * sqrt((float(i) + shift) / float(ASKED)) * float2(cos(angle), sin(angle));
            int2 o = int2(round(off));
            int2 q = p + o;
            if (all(o == 0) || any(q < 0) || any(q >= int2(extent))) continue;
            uint other = words[q];
            float other_depth = depth_in[q];
            if (!has_ray(other) || !(other_depth > 0.0)) continue;
            float2 ray = hit_in[q];
            if (!isfinite(ray.x) || !isfinite(ray.y) || !(ray.y > 0.0)) continue;

            // Where that ray met something, and how this pixel would mirror that place.
            float3 their_way = way(q);
            float3 their_place = their_way * (deep.x / (1.0 + deep.y - other_depth));
            float3 d = normalize(their_way);
            float3 m = unfold(other);
            float far = ray.x < 0.0 ? 10000.0 : min(ray.x, 10000.0);
            float3 met = their_place + (d - 2.0 * dot(d, m) * m) * far;
            float3 l = met - place;
            float ll = dot(l, l);
            if (!(ll > 1e-8)) continue;
            l *= rsqrt(ll);
            float cosine = dot(n, l);
            if (!(cosine > 1e-4)) continue;
            float nh = saturate(dot(n, normalize(l + v)));
            float spread = a / max(nh * nh * a2 + (1.0 - nh * nh), 1e-7);
            float facing = 0.5 / (cosine * sqrt(nv * nv * (1.0 - a2) + a2) + nv * sqrt(cosine * cosine * (1.0 - a2) + a2));
            float w = spread * spread * 0.31830989 * facing * cosine / ray.y;
            // Off this pixel's plane, by a hundredth of the way to it: half.
            float step_off = dot(their_place - place, n) / away * 100.0;
            w *= exp2(-step_off * step_off);
            if (!isfinite(w) || !(w > 0.0)) continue;
            // A ray that fits counts about one. An unlikely one must not take the pixel over, or a
            // lone bright ray would come back as a blot.
            w = min(w, 2.0);
            float3 light = light_of(q);
            sum += light * (w / (1.0 + tone * dot(light, LUMA)));
            sum_w += w;
        }
        // Mostly its own: nothing was lent, and it stays to the last bit.
        if (sum_w > own_w * 1.01) {
            float3 mean = sum / sum_w;
            result = min(mean / max(1.0 - tone * dot(mean, LUMA), 1e-3), 64000.0);
            InterlockedAdd(lent_here, 1u);
        }
    }
    if (inside) shared_light[p] = result;
    GroupMemoryBarrierWithGroupSync();
    if (all(at.xy == 0u)) {
        if (fresh && all(id.xy == 0u)) InterlockedAdd(tally[0], 1u);
        if (fresh) InterlockedAdd(tally[1], 1u);
        if (lent_here >= 16u) InterlockedAdd(tally[2], 1u);
    }
}
"#;

#[cfg(test)]
#[path = "reuse_tests.rs"]
mod tests;
