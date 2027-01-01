//! Water's reflections for raw mode, evened out as the title's own filter does it.
//!
//! The title traces one ray a pixel of water, in a random direction within the spread its roughness
//! stands for. A lamp of a pixel or two is then met by a few rays, others in every frame. Its filter
//! (`CS_TemporalResolveWater`) makes up for that: the brighter a ray, the less it counts, and half of
//! what is shown is the frame before, taken from where the mirrored thing was then and held to what
//! is around the pixel now. Raw mode cuts the title's past, which solid surfaces are better without,
//! and showed the one ray at its full light: every lamp in the water flashed.
//!
//! This is that filter with a past of its own, for water alone. It runs behind the title's program and
//! reads what that one has bound.
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use crate::host::HostList;

use super::distance::depth_view;
use super::energy::{
    ComputePass, Constants, OutputState, PACKING, PackedTarget, Prepared, ReadView, WordReadback, WriteView,
    cached_pass, check_extent, check_texture, groups, title_view, validate_slice,
};
use super::{hit, layers};

/// `OMEGA_WATER_CALM=0`: every pixel of water shows its own ray and nothing else.
pub(super) fn on() -> bool {
    static ON: crate::playtest::Trial = crate::playtest::Trial::by_hand("water_calm", "OMEGA_WATER_CALM", true);
    ON.on()
}

/// How much of what is shown is the frame before, and how many deviations it may be off what is
/// around the pixel: the title's own numbers.
pub(super) const BEFORE: f32 = 0.5;
pub(super) const SPREAD: f32 = 1.0;
/// How far around the pixel it looks for that, in pixels.
const AROUND: u32 = 1;
pub(super) const AS_TITLE: How = How { before: BEFORE, spread: SPREAD, around: AROUND, ripples: false };
const STEADY: How = How { before: 0.8, spread: SPREAD, around: 3, ripples: false };
const RIPPLES: How = How { ripples: true, ..STEADY };

/// How water is evened out: the part of the frame before, the deviations it may be off, and how far
/// around the pixel (at most [`FARTHEST`]) those are taken.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct How {
    pub before: f32,
    pub spread: f32,
    pub around: u32,
    /// Hold only the lamps steadier.
    pub ripples: bool,
}

/// What the pass has of the pixels around its group.
const FARTHEST: u32 = 3;

/// `OMEGA_WATER_STEADY=0`: water is evened out with the title's own numbers.
/// `OMEGA_WATER_RIPPLES=1`: keep more ripple detail away from lamps.
///
/// Those hold the frame before to the nine rays around the pixel. A small lamp is met by one ray in
/// dozens, so most frames none of the nine met it and what was known of it is thrown away: its
/// mirror image falls apart into spots that are others in every frame. The title spreads what is
/// left over its neighbours behind this, which raw mode leaves out. Looking three pixels around finds
/// the lamp in most frames, and more of the frame before then holds it still.
pub(super) fn how() -> How {
    static STEADIER: crate::playtest::Trial =
        crate::playtest::Trial::by_hand("water_steady", "OMEGA_WATER_STEADY", true);
    static KEEP_RIPPLES: crate::playtest::Trial =
        crate::playtest::Trial::by_hand("water_ripples", "OMEGA_WATER_RIPPLES", false);
    match (STEADIER.on(), KEEP_RIPPLES.on()) {
        (false, _) => AS_TITLE,
        (true, false) => STEADY,
        (true, true) => RIPPLES,
    }
}

/// Where the title's program reads how far a depth is and the way through a place in the picture,
/// and how much of that buffer.
pub(super) const EYE_AT: [usize; 11] = [8, 12, 16, 20, 24, 28, 32, 36, 40, 44, 48];
pub(super) const EYE_BYTES: usize = 52;
/// As much for the way back to the picture before: across, up and ahead, each a sum of a place's
/// three parts and one more.
pub(super) const BACK_AT: [usize; 12] = [
    0x1a0, 0x1b0, 0x1c0, 0x1d0, 0x1a4, 0x1b4, 0x1c4, 0x1d4, 0x1ac, 0x1bc, 0x1cc, 0x1dc,
];
pub(super) const BACK_BYTES: usize = 0x1e0;

/// Presents without water after which what is kept is of another time.
const FORGET: u64 = 3;

pub(super) fn expired(present: u64, last: u64) -> bool {
    present < last || present.saturating_sub(last) > FORGET
}
/// Frames of water between two looks at what became of it: the squares of 8 by 8 pixels with water,
/// and those of them that had a frame before.
const EVERY: u64 = 600;
const TALLY: u32 = 2;
const LIGHT: DXGI_FORMAT = DXGI_FORMAT_R16G16B16A16_FLOAT;
/// How the kept pictures rest: as any queue may read them.
const REST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;

static DONE: AtomicU64 = AtomicU64::new(0);
static LEFT: AtomicU64 = AtomicU64::new(0);

/// Notes whether a frame's water was evened out, or shows its single rays because of `why`.
pub(super) fn note(shown: Result<(), &'static str>) {
    match shown {
        Ok(()) => _ = DONE.fetch_add(1, Relaxed),
        Err(why) => {
            let n = LEFT.fetch_add(1, Relaxed) + 1;
            if n <= 4 || n.is_power_of_two() {
                tracing::info!("raw reflections: water keeps single rays n={n} why=\"{why}\"");
            }
        }
    }
}

/// Frames of water that were evened out, and that were not.
pub(super) fn counts() -> [u64; 2] {
    [DONE.load(Relaxed), LEFT.load(Relaxed)]
}

/// What the title's program has bound, all of it readable.
pub(super) struct Inputs<'a> {
    pub layer: layers::Inputs<'a>,
    /// How far each ray went, below zero to the sky.
    pub hit: &'a ID3D12Resource,
    pub depth: &'a ID3D12Resource,
    pub exposure: &'a ID3D12Resource,
    pub exposure_srv: Option<D3D12_SHADER_RESOURCE_VIEW_DESC>,
    /// What light is multiplied with on the way in and on the way out.
    pub scales: Constants<'a, [f32; 2]>,
    /// The words at [`EYE_AT`] and at [`BACK_AT`].
    pub eye: Constants<'a, [f32; 11]>,
    pub back: Constants<'a, [f32; 12]>,
}

/// The light of the water of a frame, for the next, at one size of the picture.
pub(super) struct Kept {
    lights: [ID3D12Resource; 2],
    tally: ID3D12Resource,
    readback: ID3D12Resource,
    turn: AtomicU32,
    /// The present its last frame came before.
    last: AtomicU64,
}

impl Kept {
    pub(super) fn new(device: &ID3D12Device, extent: [u32; 2]) -> Result<Self, &'static str> {
        check_extent(extent)?;
        Ok(Self {
            lights: [picture(device, extent, LIGHT, REST)?, picture(device, extent, LIGHT, REST)?],
            tally: hit::make_buffer(device, u64::from(TALLY) * 4, D3D12_HEAP_TYPE_DEFAULT,
                D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)?,
            readback: hit::make_buffer(device, u64::from(TALLY) * 4, D3D12_HEAP_TYPE_READBACK,
                D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST)?,
            turn: AtomicU32::new(0),
            last: AtomicU64::new(0),
        })
    }
}

/// A picture of ours that passes write and read, resting in the state `rest`.
pub(super) fn picture(
    device: &ID3D12Device, size: [u32; 2], format: DXGI_FORMAT, rest: D3D12_RESOURCE_STATES,
) -> Result<ID3D12Resource, &'static str> {
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(size[0]),
        Height: size[1],
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    };
    let mut resource: Option<ID3D12Resource> = None;
    // SAFETY: a plain texture of a format every card can write.
    unsafe { device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, rest, None, &mut resource) }
        .map_err(|_| "a picture of the reflections' light could not be made")?;
    let resource = resource.ok_or("a picture of the reflections' light was not made")?;
    crate::hostmem::committed(crate::hostmem::Pool::RayReconstruction, &heap, &resource);
    Ok(resource)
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
    let host = crate::host::host().ok_or("no host device for the water's light")?;
    let made = super::made_once("the water's light", extent, LIGHT, || Kept::new(&host.device, extent).map(Arc::new))?;
    *kept = Some((extent, made.clone()));
    Ok(made)
}

const READS: usize = 9;
const WRITES: usize = 4;
const WORDS: usize = 36;

/// What the pass reads and writes, and is told.
pub(super) struct Step<'a> {
    pub reads: [ReadView<'a>; READS],
    pub writes: [WriteView<'a>; WRITES],
    pub words: [u32; WORDS],
    /// The picture written for the next frame, of those kept.
    pub next: &'a ID3D12Resource,
}

/// The water of the frame before `present`; the targets and limits are those of [`layers::plan`].
#[allow(clippy::too_many_arguments)]
pub(super) fn step<'a>(
    kept: &'a Kept,
    present: u64,
    inputs: Inputs<'a>,
    targets: [PackedTarget<'a>; 2],
    extent: [u32; 2],
    keep_mask: u16,
    tint: f32,
    how: How,
) -> Result<Step<'a>, &'static str> {
    let ([samples, owners], [first, second], layer) =
        layers::bindings(layers::Layer::Water, inputs.layer, targets, extent, keep_mask, tint)?;
    check_texture(inputs.hit, extent, DXGI_FORMAT_R16G16_FLOAT)?;
    let depth = depth_view(inputs.depth, extent)?;
    let exposure = title_view(inputs.exposure, [1, 1], inputs.exposure_srv)?;
    let mut words = [0; WORDS];
    words[..5].copy_from_slice(&layer);
    let (scales, eye, back) = (
        told(inputs.scales, 8, 0, &mut words, |i| 8 + i)?,
        // Two for the depth, then three rows of three.
        told(inputs.eye, EYE_BYTES, 1, &mut words, |i| if i < 2 { 10 + i } else { 12 + (i - 2) / 3 * 4 + (i - 2) % 3 })?,
        told(inputs.back, BACK_BYTES, 2, &mut words, |i| 24 + i)?,
    );
    // Only from here on is it this frame's turn.
    let gone = expired(present, kept.last.swap(present, Relaxed));
    let turn = kept.turn.fetch_add(1, Relaxed);
    let [next, last] = [turn & 1, turn & 1 ^ 1].map(|which| &kept.lights[which as usize]);
    words[5] = if gone { 0.0 } else { how.before }.to_bits();
    words[6] = how.spread.to_bits();
    // Behind the first row of the eye, which has three numbers.
    words[15] = how.around.clamp(1, FARTHEST) | (u32::from(how.ripples) << 8);
    Ok(Step {
        reads: [
            samples, owners, ReadView::texture(inputs.hit, DXGI_FORMAT_R16G16_FLOAT), depth, exposure, scales, eye, back,
            ReadView::texture(last, LIGHT),
        ],
        writes: [first, second, WriteView::texture(next, extent, LIGHT)?, WriteView::buffer(&kept.tally, 0, TALLY)],
        words,
        next,
    })
}

/// Has numbers in the words the pass is told, or where the card has them: bit `bit` of the eighth word.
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
            words[7] |= 1 << bit;
            Ok(ReadView::Raw(Some(slice)))
        }
    }
}

/// The pass of a frame, ready to be recorded.
pub(super) struct Planned<'a> {
    pass: Prepared<'a, READS, WRITES, WORDS>,
    next: &'a ID3D12Resource,
    kept: &'a Kept,
}

pub(super) fn plan<'a>(kept: &'a Kept, step: Step<'a>, extent: [u32; 2]) -> Result<Planned<'a>, &'static str> {
    let Step { reads, writes, words, next } = step;
    Ok(Planned { pass: pass()?.plan(reads, writes, words, groups(extent, 8), OutputState::Uav)?, next, kept })
}

/// The kept picture from being read to being written, or back.
pub(super) fn turned(next: &ID3D12Resource, write: bool) -> D3D12_RESOURCE_BARRIER {
    let written = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
    let (from, to) = if write { (REST, written) } else { (written, REST) };
    crate::host::transition(next, from, to)
}

impl Planned<'_> {
    pub(super) fn record(self, list: &HostList) {
        list.mark_work();
        // SAFETY: an open list, and a texture of ours that the pass keeps for it.
        unsafe { list.list.ResourceBarrier(&[turned(self.next, true)]) };
        self.pass.record(list);
        // SAFETY: as above.
        unsafe { list.list.ResourceBarrier(&[turned(self.next, false)]) };
        self.kept.tell(list);
    }
}

impl Kept {
    /// Has the card tell what became of the water, now and then.
    fn tell(&self, list: &HostList) {
        if !DONE.load(Relaxed).is_multiple_of(EVERY) {
            return;
        }
        let mut told = TOLD.lock().unwrap_or_else(|e| e.into_inner());
        if told.is_none() {
            *told = Some(WordReadback::copy(list, &self.tally, &self.readback, TALLY));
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
    if let Some(&[squares, followed]) = words.as_deref() {
        let percent = f64::from(followed) / f64::from(squares.max(1)) * 100.0;
        tracing::info!("raw reflections: water evened out so far squares={squares} with_a_frame_before_percent={percent:.0}");
    }
}

pub(super) fn root() -> String {
    format!("RootConstants(num32BitConstants={WORDS}, b0), DescriptorTable(SRV(t0, numDescriptors={READS}), UAV(u0, numDescriptors={WRITES}))")
}

fn pass() -> Result<&'static ComputePass, &'static str> {
    static ROOT: OnceLock<String> = OnceLock::new();
    static PASS: OnceLock<Result<ComputePass, &'static str>> = OnceLock::new();
    cached_pass(&PASS, ROOT.get_or_init(root), PACKING, SOURCE)
}

pub(super) fn prepare() -> Result<(), &'static str> {
    // (It can be turned on while the game runs.)
    on();
    how();
    pass().map(|_| ())
}

// Shared by water and opaque reflections. Coordinates are relative to this eye.
macro_rules! reprojection {
    () => { r#"
bool previous_pixel(int2 p, float away, float3 eye[3], float4 back[3], float surface_part,
                    out float2 to, out float projected_depth) {
    // The nearest thing the rays of four pixels met. A mirrored thing moves as if it stood as far
    // behind the water as its ray went.
    float met = 0.0;
    if (surface_part < 1.0) {
        met = 10000.0;
        [unroll]
        for (uint i = 0u; i < 4u; ++i) {
            int2 q = min(p + int2(i & 1u, i >> 1u), int2(extent) - 1);
            float far = owners[q] != 0xffffffffu ? hit_in[q].x : 0.0;
            if (far >= 0.0) met = min(met, far);
        }
    }
    float2 at = (float2(p) + 0.5) / float2(extent) * float2(2.0, -2.0) + float2(-1.0, 1.0);
    float3 way = float3(dot(eye[0], float3(at, 1.0)), dot(eye[1], float3(at, 1.0)), dot(eye[2], float3(at, 1.0)));
    float4 surface = float4(way * away, 1.0);
    projected_depth = dot(back[2], surface);
    float4 place = float4(way * (away + met), 1.0);
    float3 then = float3(dot(back[0], place), dot(back[1], place), dot(back[2], place));
    to = 0.0;
    if (!(then.z > 0.0) || !all(isfinite(then))) return false;
    float2 ndc = then.xy / then.z;
    if (surface_part > 0.0 && surface_part < 1.0) {
        if (!(projected_depth > 0.0)) return false;
        ndc = lerp(ndc, float2(dot(back[0], surface), dot(back[1], surface)) / projected_depth, surface_part);
    }
    if (!all(abs(ndc) < 1.0)) return false;

    to = (ndc * float2(0.5, -0.5) + 0.5) * float2(extent) - 0.5;
    return true;
}
"# };
}
pub(super) use reprojection;

pub(super) const SOURCE: &str = concat!(
    r#"
cbuffer Set : register(b0) {
    uint2 extent;
    uint count;
    uint flags;
    float brightest_allowed;
    float before_part;  // 0: there is no frame before
    float spread;
    uint on_card;       // 1: the scales, 2: the eye, 4: the way back are in their buffers, not here
    float2 told_scales;
    float2 told_depth;
    float3 told_eye_x;
    uint around;        // how far around a pixel, 1 to 3. Bit 8 keeps the ripples.
    float4 told_eye_y, told_eye_z;
    float4 told_back_x, told_back_y, told_back_w;
};
Texture2D<float4> samples : register(t0);
Texture2D<uint> owners : register(t1);
Texture2D<float2> hit_in : register(t2);
Texture2D<float> depth_in : register(t3);
Texture2D<float4> exposure : register(t4);
ByteAddressBuffer scales_in : register(t5);
ByteAddressBuffer eye_in : register(t6);
ByteAddressBuffer back_in : register(t7);
Texture2D<float4> last : register(t8);
RWTexture2D<uint> lit : register(u0);
RWTexture2D<uint> second_lit : register(u1);
RWTexture2D<float4> next : register(u2);
RWBuffer<uint> tally : register(u3);
"#,
    layers::own_ray!(),
    reprojection!(),
    r#"
// The group's pixels and three more on every side: their light by how much it counts, and whether
// there is any.
groupshared float4 rays[196];
groupshared uint water_here;
groupshared uint followed_here;

static const float3 LUMA = float3(0.2126, 0.7152, 0.0722);

float3 weighed(float3 light, float tone) {
    return light / (1.0 + tone * dot(light, LUMA));
}

float3 whole(float3 light, float tone) {
    return light / max(1.0 - tone * dot(light, LUMA), 1e-3);
}

// What the water showed a frame ago of the thing that is mirrored at `p`.
float4 before(int2 p, float tone) {
    float depth = depth_in[p];
    if (!(before_part > 0.0) || !(depth > 0.0)) return 0.0;
    float2 deep = (on_card & 2u) != 0u ? asfloat(eye_in.Load2(8)) : told_depth;
    float3 eye[3] = { told_eye_x, told_eye_y.xyz, told_eye_z.xyz };
    if ((on_card & 2u) != 0u) {
        eye[0] = asfloat(eye_in.Load3(16));
        eye[1] = asfloat(eye_in.Load3(28));
        eye[2] = asfloat(eye_in.Load3(40));
    }
    float4 back[3] = { told_back_x, told_back_y, told_back_w };
    if ((on_card & 4u) != 0u) {
        float4 of[4] = {
            asfloat(back_in.Load4(0x1a0)), asfloat(back_in.Load4(0x1b0)), asfloat(back_in.Load4(0x1c0)), asfloat(back_in.Load4(0x1d0))
        };
        back[0] = float4(of[0].x, of[1].x, of[2].x, of[3].x);
        back[1] = float4(of[0].y, of[1].y, of[2].y, of[3].y);
        back[2] = float4(of[0].w, of[1].w, of[2].w, of[3].w);
    }

    float2 to;
    float projected_depth;
    if (!previous_pixel(p, deep.x / (1.0 + deep.y - depth), eye, back, 0.0, to, projected_depth)) return 0.0;
    float2 part = to - floor(to);
    float4 sum = 0.0;
    [unroll]
    for (uint j = 0u; j < 4u; ++j) {
        int2 o = int2(j & 1u, j >> 1u);
        int2 q = int2(floor(to)) + o;
        if (any(q < 0) || any(q >= int2(extent))) continue;
        float4 was = last[q];
        float share = (o.x != 0 ? part.x : 1.0 - part.x) * (o.y != 0 ? part.y : 1.0 - part.y) * was.a;
        sum += float4(weighed(was.rgb, tone), 1.0) * share;
    }
    return sum.a > 0.0 ? float4(sum.rgb / sum.a, sum.a) : 0.0;
}

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 gid : SV_GroupID, uint3 at : SV_GroupThreadID, uint3 id : SV_DispatchThreadID) {
    RAW_GATE
    uint flat = at.y * 8u + at.x;
    float2 scales = (on_card & 1u) != 0u ? asfloat(scales_in.Load2(0)) : told_scales;
    if (!all(isfinite(scales)) || !all(scales > 0.0)) scales = 1.0;
    float tone = 0.05 * exposure[uint2(0, 0)].r;
    if (!isfinite(tone) || !(tone > 0.0)) tone = 0.0;
    if (flat == 0u) {
        water_here = 0u;
        followed_here = 0u;
    }
    [unroll]
    for (uint cell = 0u; cell < 4u; ++cell) {
        uint n = flat + cell * 64u;
        if (n >= 196u) continue;
        float3 color;
        bool has = own_ray(int2(gid.xy * 8u) - 3 + int2(n % 14u, n / 14u), color);
        rays[n] = has ? float4(weighed(max(color, 0.0) * scales.x, tone), 1.0) : 0.0;
    }
    GroupMemoryBarrierWithGroupSync();

    int2 p = int2(id.xy);
    uint middle = at.y * 14u + at.x + 45u;
    float3 mine = rays[middle].rgb;
    if (rays[middle].a != 0.0) {
        float3 sum = mine;
        float3 squares = mine * mine;
        float3 light = mine;
        float2 of = 1.0;
        float3 near_sum = sum;
        float3 near_squares = squares;
        float near_of = of.x;
        float peak = dot(mine, LUMA);
        bool ripples = (around & 256u) != 0u;
        int far = clamp(int(around & 255u), 1, 3);
        [loop]
        for (int y = -far; y <= far; ++y) {
            [loop]
            for (int x = -far; x <= far; ++x) {
                float4 ray = rays[int(middle) + y * 14 + x];
                if ((x == 0 && y == 0) || ray.a == 0.0) continue;
                sum += ray.rgb;
                squares += ray.rgb * ray.rgb;
                peak = max(peak, dot(ray.rgb, LUMA));
                bool nearby = max(abs(x), abs(y)) <= 1;
                if (nearby) {
                    near_sum += ray.rgb;
                    near_squares += ray.rgb * ray.rgb;
                    near_of += 1.0;
                }
                float share = nearby ? 0.01 / (1.0 + 10.0 * float(x * x + y * y)) : 0.0;
                light += ray.rgb * share;
                of += float2(1.0, share);
            }
        }
        float3 mean = sum / of.x;
        float3 off = sqrt(abs(squares / of.x - mean * mean)) * spread;
        light /= of.y;
        float4 was = before(p, tone);
        if (was.a > 0.0) {
            // A lamp seen a frame ago still counts when no ray met it this time.
            peak = max(peak, dot(was.rgb, LUMA));
            float lamp = ripples ? smoothstep(4.0, 10.0, peak / max(dot(mean, LUMA), 1e-5)) : 1.0;
            float part = before_part;
            // Keep the wide filter exact when the ripples are off.
            if (lamp < 1.0) {
                float3 near_mean = near_sum / near_of;
                float3 near_off = sqrt(abs(near_squares / near_of - near_mean * near_mean)) * spread;
                mean = lerp(near_mean, mean, lamp);
                off = lerp(near_off, off, lamp);
                part = lerp(min(before_part, 0.5), before_part, lamp);
            }
            light = lerp(mine, clamp(was.rgb, mean - off, mean + off), part);
        }
        light = min(whole(light, tone), 65000.0);
        next[p] = float4(light, 1.0);
        show(id.xy, light * scales.y);
        InterlockedAdd(water_here, 1u);
        if (was.a > 0.0) InterlockedAdd(followed_here, 1u);
    } else if (all(id.xy < extent)) {
        next[p] = 0.0;
    }
    GroupMemoryBarrierWithGroupSync();
    if (flat == 0u && water_here != 0u) {
        InterlockedAdd(tally[0], 1u);
        if (followed_here * 2u >= water_here) InterlockedAdd(tally[1], 1u);
    }
}
"#
);

#[cfg(test)]
#[path = "calm_tests.rs"]
mod tests;
