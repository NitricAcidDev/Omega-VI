//! Water's reflections for raw mode, each pixel with the rays of its neighbours.
//!
//! The title traces one ray a pixel of water, in a random direction within the spread its roughness
//! stands for: far water, whose waves are smaller than a pixel, is told as rough (`sqrt(0.75 *
//! sqrt(2 * variance))` of the slopes), and its spread is a hundred pixels high. A lamp of a pixel
//! or two is then met by a few rays, others in every frame. The title's own filters made up for that:
//! rays of neighbours, a spatial filter and a history. Raw reflections turn all of them off.
//!
//! Neighbours are near enough here to be the same rays: a pixel's step on a surface turns the
//! mirrored view by a pixel's step too. So a pixel takes those within a quarter of its own spread,
//! which widens the reflection by about a hundredth. Seen at a low angle the spread is high and narrow
//! (sideways the slopes turn the mirrored view by the sine of that angle only), and so is what is
//! taken. The spread is smaller where the thing reflected is near the water. Smooth water, whose
//! spread is a few pixels, keeps its own ray, as in [`super::layers`].
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;
use windows::Win32::Graphics::Dxgi::Common::*;

use super::distance::depth_view;
use super::energy::{
    BufferSlice, ComputePass, OutputState, PACKING, PackedTarget, Prepared, ReadView, WriteView, cached_pass, groups,
    validate_slice,
};
use super::guides::{self, water::BIAS_AT};
use super::hit::Camera;
use super::layers;

pub(super) const READS: usize = 6;
pub(super) const WORDS: usize = 17;
const ROOT: &str = "RootConstants(num32BitConstants=17, b0), DescriptorTable(SRV(t0, numDescriptors=6), UAV(u0, numDescriptors=2))";
static PASS: OnceLock<Result<ComputePass, &'static str>> = OnceLock::new();

/// How far a pixel takes rays from, of the half width of its spread.
const SHARE: f32 = 0.25;
/// Set in the flags where the roughness bias is read from the frame's constants on the card. The
/// others are of [`layers`].
const CARD_BIAS: u32 = 1 << 3;

/// The view of the last guides. The resolve comes ahead of this frame's, and of the camera only the
/// angle of the view and its height over the horizon matter.
static CAMERA: Mutex<Option<Camera>> = Mutex::new(None);

static DONE: AtomicU64 = AtomicU64::new(0);
static LEFT: AtomicU64 = AtomicU64::new(0);

/// `OMEGA_WATER_RESOLVE=0`: every pixel of water has its own ray only, as before.
pub(super) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("OMEGA_WATER_RESOLVE").is_ok_and(|v| v.trim() == "0"))
}

fn helpers() -> &'static str {
    static TEXT: OnceLock<String> = OnceLock::new();
    TEXT.get_or_init(|| format!("{PACKING}{}", guides::SURFACE))
}

fn pass() -> Result<&'static ComputePass, &'static str> {
    cached_pass(&PASS, ROOT, helpers(), SOURCE)
}

pub(super) fn prepare() -> Result<(), &'static str> {
    if on() { pass().map(|_| ()) } else { Ok(()) }
}

pub(super) fn seen_by(camera: &Camera) {
    *CAMERA.lock().unwrap_or_else(|e| e.into_inner()) = Some(*camera);
}

pub(super) fn camera() -> Option<Camera> {
    *CAMERA.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn clear() {
    CAMERA.lock().unwrap_or_else(|e| e.into_inner()).take();
}

/// Notes whether a frame's water was resolved so, or with the pixels' own rays because of `why`.
pub(super) fn note(resolved: Result<(), &'static str>) {
    match resolved {
        Ok(()) => _ = DONE.fetch_add(1, Relaxed),
        Err(why) => {
            let n = LEFT.fetch_add(1, Relaxed) + 1;
            if n <= 4 || n.is_power_of_two() {
                tracing::info!("raw reflections: water keeps single rays n={n} why=\"{why}\"");
            }
        }
    }
}

/// Frames of water with and without the neighbours' rays.
pub(super) fn counts() -> [u64; 2] {
    [DONE.load(Relaxed), LEFT.load(Relaxed)]
}

/// The water's surface and the distances of its rays, all of the picture's size and readable.
#[derive(Clone, Copy)]
pub(super) struct Water<'a> {
    pub surface: &'a ID3D12Resource,
    pub depth: &'a ID3D12Resource,
    pub hit: &'a ID3D12Resource,
    pub bias: Bias<'a>,
}

#[derive(Clone, Copy)]
pub(super) enum Bias<'a> {
    Cpu(f32),
    Card(BufferSlice<'a>),
}

/// The pass in place of the water one of [`layers`]: the same samples, owners, targets and limits.
pub(super) fn plan<'a>(
    inputs: layers::Inputs<'a>,
    water: Water<'a>,
    targets: [PackedTarget<'a>; 2],
    extent: [u32; 2],
    keep_mask: u16,
    tint: f32,
    camera: &Camera,
) -> Result<Prepared<'a, READS, 2, WORDS>, &'static str> {
    let (reads, writes, words) = bindings(inputs, water, targets, extent, keep_mask, tint, camera)?;
    pass()?.plan(reads, writes, words, groups(extent, 8), OutputState::Uav)
}

type Bindings<'a> = ([ReadView<'a>; READS], [WriteView<'a>; 2], [u32; WORDS]);

fn bindings<'a>(
    inputs: layers::Inputs<'a>,
    water: Water<'a>,
    targets: [PackedTarget<'a>; 2],
    extent: [u32; 2],
    keep_mask: u16,
    tint: f32,
    camera: &Camera,
) -> Result<Bindings<'a>, &'static str> {
    let ([samples, owners], writes, words) =
        layers::bindings(layers::Layer::Water, inputs, targets, extent, keep_mask, tint)?;
    let (frame, bias, card) = match water.bias {
        Bias::Cpu(value) => (ReadView::Raw(None), value.to_bits(), 0),
        Bias::Card(slice) => {
            validate_slice(&slice, BIAS_AT + 4)?;
            (ReadView::Raw(Some(slice)), BIAS_AT, CARD_BIAS)
        }
    };
    let reads = [
        samples,
        owners,
        ReadView::texture(water.surface, DXGI_FORMAT_R8G8B8A8_UNORM),
        depth_view(water.depth, extent)?,
        ReadView::texture(water.hit, DXGI_FORMAT_R16G16_FLOAT),
        frame,
    ];
    Ok((reads, writes, constants(words, bias, card, camera)?))
}

fn constants(layer: [u32; 5], bias: u32, card_bias: u32, camera: &Camera) -> Result<[u32; WORDS], &'static str> {
    let [right, up, back, _] = camera.view_to_world;
    let projection = &camera.projection;
    let scale = [projection[0][0], projection[1][1]];
    // Half the picture's height over the tangent of half the angle of view: pixels a radian.
    let focal = 0.5 * layer[1] as f32 * scale[1];
    let shape = [right[2], up[2], back[2], scale[0], scale[1], projection[2][2], projection[3][2], focal, SHARE];
    if !shape.iter().all(|x| x.is_finite()) || scale.iter().any(|&x| x <= 0.0) || projection[3][2] <= 0.0 {
        return Err("the camera of the water's rays is invalid");
    }
    let mut words = [0; WORDS];
    words[..5].copy_from_slice(&layer);
    words[3] |= card_bias;
    words[5] = bias;
    // (Two words up to the next register, and two in the one after.)
    words[8..17].copy_from_slice(&shape.map(f32::to_bits));
    Ok(words)
}

const SOURCE: &str = r#"
cbuffer Set : register(b0) {
    uint2 extent;
    uint count;
    uint flags;
    float brightest_allowed;
    uint rough_bias_bits;
    uint2 unused;
    // How far the view's right, up and back point up in the world.
    float3 rise;
    float scale_x;
    float scale_y;
    float depth_bias;
    float depth_scale;
    float focal;
    float share;
};
Texture2D<float4> samples : register(t0);
Texture2D<uint> owners : register(t1);
Texture2D<float4> water_in : register(t2);
Texture2D<float> depth_in : register(t3);
Texture2D<float2> hit_in : register(t4);
ByteAddressBuffer frame_in : register(t5);
RWTexture2D<uint> lit : register(u0);
RWTexture2D<uint> second_lit : register(u1);

#define SIDE 2
#define HIGH 8
#define ROW (8 + 2 * SIDE)
#define CELLS (ROW * (8 + 2 * HIGH))

// The colour of a cell's ray, and how far it may be taken: below zero for no ray at all.
groupshared float4 ray_of[CELLS];
// The slopes of its water, and the square of their spread.
groupshared float3 slope_of[CELLS];
groupshared uint tile_wide;

// As the layer pass has it (layers.rs): the pixel's own ray, limited and weighted.
bool own_ray(int2 p, out float3 color) {
    color = 0.0;
    if (any(p < 0) || any(p >= int2(extent))) return false;
    uint word = owners[p];
    bool filled = (word & (1u << 29u)) != 0u;
    if (word == 0xffffffffu || (filled && count == 0u)) return false;
    color = samples[p].rgb;
    if (!all(color > -65000.0)) color = 0.0;
    color = min(color, 65000.0);
    float brightest = max(color.r, max(color.g, color.b));
    if (brightest > brightest_allowed) color *= brightest_allowed / brightest;
    float scale = 1.0;
    if ((word & (1u << 31u)) != 0u) {
        uint tag = (word >> 24u) & 3u;
        if (filled && count != 0u && count != 4u) {
            scale = 0.0;
        } else if (count == 7u) {
            scale = 4.0 / float(tag + 1u);
        } else if (count >= 5u) {
            scale = exp2(float(4u - tag));
        } else if (count != 0u) {
            scale = 4.0 / float(count);
        }
    }
    color *= scale;
    float peak = max(color.r, max(color.g, color.b));
    if (scale > 1.0 && peak > 24.0) color *= 24.0 / peak;
    color.r = (flags & 2u) != 0u ? color.r * tint_scale(flags) : color.r;
    return true;
}

// The slopes of the water at a pixel, the square of their spread, and how far its ray may be taken.
float4 surface_at(int2 p) {
    float4 water = water_in[p];
    uint mask = uint(round(saturate(water.a) * 255.0)) & 63u;
    if (!any(water.rgb) || mask == 0u) return 0.0;
    uint3 b = uint3(round(saturate(water.rgb) * 255.0));
    float3 n = unpack_normal(b.x | (b.y << 8u) | (b.z << 16u), false);
    float bias = asfloat((flags & 8u) != 0u ? frame_in.Load(rough_bias_bits) : rough_bias_bits);
    float roughness = saturate(float(mask) / 63.0 + (isfinite(bias) ? bias : 0.0));
    float alpha = roughness * roughness;
    float reach = share * 2.0 * alpha * focal;
    float hit = hit_in[p].x;
    if (hit >= 0.0) {
        // What stands at the water is as sharp in it as the water's own distance makes it.
        float z = depth_scale / max(depth_in[p] + depth_bias, 1e-9);
        reach *= hit / max(hit + z, 1e-6);
    }
    reach = isfinite(reach) ? min(reach, float(HIGH + 1)) : 0.0;
    return float4(n.xy / max(n.z, 0.1), alpha * alpha, reach);
}

void put(uint2 p, float3 color) {
    uint packed = pack_title_rgb9e5(color);
    lit[p] = packed;
    if ((flags & 4u) != 0u) second_lit[p] = packed;
}

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 gid : SV_GroupID, uint3 at : SV_GroupThreadID, uint3 id : SV_DispatchThreadID) {
    RAW_GATE
    uint flat = at.y * 8u + at.x;
    if (flat == 0u) tile_wide = 0u;
    GroupMemoryBarrierWithGroupSync();
    float3 color;
    bool mine = own_ray(int2(id.xy), color);
    float4 surface = mine ? surface_at(int2(id.xy)) : 0.0;
    if (surface.w > 1.0) InterlockedOr(tile_wide, 1u);
    GroupMemoryBarrierWithGroupSync();
    if (tile_wide == 0u) {
        if (mine) put(id.xy, color);
        return;
    }

    int2 corner = int2(gid.xy) * 8 - int2(SIDE, HIGH);
    [loop]
    for (uint cell = flat; cell < CELLS; cell += 64u) {
        int2 p = corner + int2(cell % ROW, cell / ROW);
        float3 c;
        float4 s = 0.0;
        float reach = -1.0;
        if (own_ray(p, c)) {
            s = surface_at(p);
            reach = s.w;
        }
        ray_of[cell] = float4(c, reach);
        slope_of[cell] = s.xyz;
    }
    GroupMemoryBarrierWithGroupSync();

    if (!mine) return;
    if (surface.w > 1.0) {
        float2 ndc = (float2(id.xy) + 0.5) / float2(extent) * float2(2.0, -2.0) + float2(-1.0, 1.0);
        float3 ray = float3(ndc.x / scale_x, ndc.y / scale_y, -1.0);
        // The sine of the angle the water is seen at, and which way is up in the picture.
        float low = clamp(abs(dot(ray, rise)) * rsqrt(dot(ray, ray)), 0.02, 1.0);
        float2 up = float2(rise.x, -rise.y);
        up = dot(up, up) > 1e-4 ? normalize(up) : float2(0.0, 1.0);
        float across = 1.0 / (low * low);
        int2 far = int2(floor(surface.w * rsqrt(float2(
            up.x * up.x + up.y * up.y * across, up.y * up.y + up.x * up.x * across))));
        far = min(far, int2(SIDE, HIGH));
        float3 sum = 0.0;
        float whole = 0.0;
        [loop]
        for (int y = -far.y; y <= far.y; ++y) {
            [loop]
            for (int x = -far.x; x <= far.x; ++x) {
                uint tap = (at.y + HIGH + y) * ROW + (at.x + SIDE + x);
                float4 other = ray_of[tap];
                // The nearer of the two reaches: a pair takes each other's ray, or neither does, so
                // what one pixel gives up another has.
                float reach = min(other.w, surface.w);
                float along = x * up.x + y * up.y;
                float side = x * up.y - y * up.x;
                float weight = 1.0 - (along * along + side * side * across) / max(reach * reach, 1e-6);
                if (other.w < 0.0 || !(weight > 0.0)) {
                    if (x != 0 || y != 0) continue;
                    weight = 1.0;
                }
                // A neighbour whose water leans another way sent its ray elsewhere.
                float3 slope = slope_of[tap];
                float2 lean = slope.xy - surface.xy;
                weight *= saturate(1.0 - 0.25 * dot(lean, lean) / max(slope.z + surface.z, 1e-9));
                sum += other.rgb * weight;
                whole += weight;
            }
        }
        color = sum / max(whole, 1e-6);
    }
    put(id.xy, color);
}
"#;

#[cfg(test)]
#[path = "resolve_tests.rs"]
mod tests;
