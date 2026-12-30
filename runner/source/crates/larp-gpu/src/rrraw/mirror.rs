//! Water's reflections for raw mode, out of what the rays of all the water met over the last frames.
//!
//! The title traces one ray a pixel of water, in a random direction within the spread its roughness
//! stands for. A lamp of a pixel or two is then met by a few rays, others in every frame, and shows
//! as specks that flash up for a frame. The title's own filters made up for that, and raw
//! reflections turn all of them off.
//!
//! Water is flat but for its waves, so everything it reflects has one place in a mirror: the one
//! where still water would show it. What the rays met is kept there, a few frames of it, carried
//! along as the eye moves. A pixel then takes its own part of that picture: where its slope looks,
//! as widely as its roughness spreads the rays and as its slope changes towards the next pixels. The
//! waves keep their shape, a lamp is there in every frame, and one ray a pixel is enough. Where a
//! pixel sees a texel or less (still water, things standing at the waterline) it keeps its own ray.
//!
//! Five passes behind the title's water resolve: the view of the frame, the frame's rays added up at
//! their places, last frame's picture carried over with them, its smaller sizes, and the water.
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use crate::host::HostList;

use super::distance::depth_view;
use super::energy::{
    BufferSlice, ComputePass, GUIDES_READ, OutputState, PACKING, PackedTarget, Prepared, ReadView, WordReadback,
    WriteView, cached_pass, check_extent, groups, validate_slice,
};
use super::guides::{self, water::BIAS_AT};
use super::hit::{self, Camera};
use super::layers;

/// `OMEGA_WATER_MIRROR=1`. Without it every pixel of water has its own ray only: Ray Reconstruction
/// makes a sharper picture of those (`rrraw_the_harbour_through_ray_reconstruction`), hardly less steady.
pub(super) fn on() -> bool {
    static ON: crate::playtest::Trial = crate::playtest::Trial::by_hand("water_mirror", "OMEGA_WATER_MIRROR", false);
    ON.on()
}

/// Pixels to a texel of the mirror's picture, and how much more of the view it covers than the screen.
const COARSER: f32 = 5.0 / 3.0;
const WIDER: f32 = 1.25;
/// The smaller sizes of the picture, each half the one before.
const SMALLER: u32 = 6;
/// Words of a texel where the rays are added up: three of light, the rays, and the nearest.
const SUMS: u32 = 5;
const TALLY: u32 = 8;
const EYE_TEXELS: [u32; 2] = [8, 1];
/// Set in the layer's flags where the roughness bias is read from the frame's constants on the card.
/// The others are of [`layers`].
const CARD_BIAS: u32 = 1 << 3;
/// Where the title keeps how much it trims the spread of its rays (as `BIAS_AT`).
pub(super) const TRIM_AT: u32 = 0x1f0;
/// Presents without water after which what is kept is of another place, or of another time.
const FORGET: u64 = 30;
/// Frames of water between two looks at what the mirror did.
const EVERY: u64 = 600;

static DONE: AtomicU64 = AtomicU64::new(0);
static LEFT: AtomicU64 = AtomicU64::new(0);

/// Notes whether a frame's water came out of the mirror, or of the pixels' own rays because of `why`.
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

/// Frames of water with and without the mirror.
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
    /// The bias of the roughness, and how much of the rays' spread is trimmed.
    Cpu([f32; 2]),
    Card(BufferSlice<'a>),
}

/// The view the water was drawn with: as the frame's trace left it on the card, or as told.
#[derive(Clone, Default)]
pub(super) struct Seen {
    /// The stamp of the trace, and the card's own count of frames it has to agree with.
    pub stamp: Option<[ID3D12Resource; 2]>,
    pub told: Option<Camera>,
}

/// What is kept from frame to frame, for one size of the picture.
pub(super) struct Kept {
    map: [u32; 2],
    zoom: [f32; 2],
    eyes: [ID3D12Resource; 2],
    lights: [ID3D12Resource; 2],
    abouts: [ID3D12Resource; 2],
    sums: ID3D12Resource,
    tally: ID3D12Resource,
    readback: ID3D12Resource,
    turn: AtomicU32,
    /// The present its last frame came before.
    last: AtomicU64,
}

fn texture(device: &ID3D12Device, size: [u32; 2], format: DXGI_FORMAT) -> Result<ID3D12Resource, &'static str> {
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
    unsafe {
        device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, GUIDES_READ, None, &mut resource)
    }
    .map_err(|_| "a texture of the water's mirror could not be made")?;
    let resource = resource.ok_or("a texture of the water's mirror was not made")?;
    crate::hostmem::committed(crate::hostmem::Pool::RayReconstruction, &heap, &resource);
    Ok(resource)
}

/// The mirror's size for a picture, whole at each of its smaller sizes, and how much of the view it covers.
fn map_of(render: [u32; 2]) -> ([u32; 2], [f32; 2]) {
    let map = render.map(|n| ((n as f32 * WIDER / COARSER).ceil() as u32).next_multiple_of(1 << SMALLER));
    (map, std::array::from_fn(|i| map[i] as f32 * COARSER / render[i] as f32))
}

/// The picture's texture has its smaller sizes beside it.
fn sheet(map: [u32; 2]) -> [u32; 2] {
    [map[0] + map[0] / 2, map[1]]
}

impl Kept {
    pub(super) fn new(device: &ID3D12Device, render: [u32; 2]) -> Result<Self, &'static str> {
        check_extent(render)?;
        let (map, zoom) = map_of(render);
        let pair = |size: [u32; 2], format| -> Result<[ID3D12Resource; 2], &'static str> {
            Ok([texture(device, size, format)?, texture(device, size, format)?])
        };
        let buffer = |words: u32| {
            hit::make_buffer(device, u64::from(words) * 4, D3D12_HEAP_TYPE_DEFAULT,
                D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)
        };
        Ok(Self {
            map,
            zoom,
            eyes: pair(EYE_TEXELS, DXGI_FORMAT_R32G32B32A32_FLOAT)?,
            lights: pair(sheet(map), DXGI_FORMAT_R16G16B16A16_FLOAT)?,
            abouts: pair(map, DXGI_FORMAT_R16G16_FLOAT)?,
            sums: buffer(map[0] * map[1] * SUMS)?,
            tally: buffer(TALLY)?,
            readback: hit::make_buffer(device, u64::from(TALLY) * 4, D3D12_HEAP_TYPE_READBACK,
                D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST)?,
            turn: AtomicU32::new(0),
            last: AtomicU64::new(0),
        })
    }

    fn sums(&self) -> WriteView<'_> {
        WriteView::buffer(&self.sums, 0, self.map[0] * self.map[1] * SUMS)
    }

    fn tally(&self) -> WriteView<'_> {
        WriteView::buffer(&self.tally, 0, TALLY)
    }

    /// Has the card tell what became of a frame's water, now and then.
    pub(super) fn tell(&self, list: &HostList) {
        if !DONE.load(Relaxed).is_multiple_of(EVERY) {
            return;
        }
        let mut told = TOLD.lock().unwrap_or_else(|e| e.into_inner());
        if told.is_none() {
            *told = Some(WordReadback::copy(list, &self.tally, &self.readback, TALLY));
        }
    }

    fn view(&self) -> [u32; 4] {
        [self.map[0], self.map[1], self.zoom[0].to_bits(), self.zoom[1].to_bits()]
    }
}

static KEPT: Mutex<Option<([u32; 2], Arc<Kept>)>> = Mutex::new(None);
static TOLD: Mutex<Option<WordReadback>> = Mutex::new(None);

/// Writes what the card has told by now to the play log.
pub(super) fn report() {
    let mut told = TOLD.lock().unwrap_or_else(|e| e.into_inner());
    let words = match told.as_ref().map(WordReadback::poll_raw) {
        None | Some(Ok(None)) => return,
        Some(Ok(words)) => words,
        Some(Err(_)) => None,
    };
    *told = None;
    if let Some(line) = words.as_deref().and_then(line) {
        tracing::info!("{line}");
    }
}

fn line(words: &[u32]) -> Option<String> {
    let &[_, near, _, looks, peak, water, shown, height] = words else { return None };
    let share = f64::from(shown) / 16.0 / f64::from(water.max(1)) * 100.0;
    Some(format!(
        "raw reflections: water's mirror pixels={water} shown_percent={share:.0} height_m={:.2} looks={looks} near={near} brightest={:.2}",
        f32::from_bits(height), f32::from_bits(peak)
    ))
}

pub(super) fn clear() {
    KEPT.lock().unwrap_or_else(|e| e.into_inner()).take();
}

/// What is kept at this size. Lists under way hold on to that of another size.
pub(super) fn kept(render: [u32; 2]) -> Result<Arc<Kept>, &'static str> {
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((size, kept)) = &*kept
        && *size == render
    {
        return Ok(kept.clone());
    }
    let host = crate::host::host().ok_or("no host device for the water's mirror")?;
    let made = super::made_once("the water's mirror", render, DXGI_FORMAT_R16G16B16A16_FLOAT, || {
        Kept::new(&host.device, render).map(Arc::new)
    })?;
    *kept = Some((render, made.clone()));
    Ok(made)
}

/// What a pass reads, writes and is told.
pub(super) struct Step<'a, const I: usize, const O: usize, const C: usize> {
    pub reads: [ReadView<'a>; I],
    pub writes: [WriteView<'a>; O],
    pub words: [u32; C],
    pub groups: [u32; 2],
    pub state: OutputState,
}

impl<'a, const I: usize, const O: usize, const C: usize> Step<'a, I, O, C> {
    fn plan(self, pass: &'static ComputePass) -> Result<Prepared<'a, I, O, C>, &'static str> {
        pass.plan(self.reads, self.writes, self.words, self.groups, self.state)
    }
}

const EYE_WORDS: usize = 20;
const PIXEL_WORDS: usize = 12;

pub(super) struct Steps<'a> {
    pub eye: Step<'a, 3, 2, EYE_WORDS>,
    pub add: Step<'a, 6, 2, PIXEL_WORDS>,
    pub keep: Step<'a, 4, 3, 4>,
    pub shrink: Step<'a, 0, 1, 4>,
    pub show: Step<'a, 9, 3, PIXEL_WORDS>,
}

/// The passes of a frame, in their order. The inputs, targets and limits are those of the water
/// pass of [`layers`], which they stand in for.
pub(super) fn steps<'a>(
    kept: &'a Kept,
    present: u64,
    inputs: layers::Inputs<'a>,
    water: Water<'a>,
    seen: &'a Seen,
    targets: [PackedTarget<'a>; 2],
    extent: [u32; 2],
    keep_mask: u16,
    tint: f32,
) -> Result<Steps<'a>, &'static str> {
    let turn = kept.turn.fetch_add(1, Relaxed);
    let (new, old) = ((turn & 1) as usize, (turn & 1 ^ 1) as usize);
    let ([samples, owners], [first, second], layer) =
        layers::bindings(layers::Layer::Water, inputs, targets, extent, keep_mask, tint)?;
    let forgotten = present.saturating_sub(kept.last.swap(present, Relaxed)) > FORGET;
    let (frame, bias, trim, card) = match water.bias {
        Bias::Cpu([bias, trim]) => (ReadView::Raw(None), bias.to_bits(), trim.to_bits(), 0),
        Bias::Card(slice) => {
            validate_slice(&slice, BIAS_AT + 4)?;
            (ReadView::Raw(Some(slice)), BIAS_AT, TRIM_AT, CARD_BIAS)
        }
    };
    let surface = ReadView::texture(water.surface, DXGI_FORMAT_R8G8B8A8_UNORM);
    let depth = depth_view(water.depth, extent)?;
    let hit = ReadView::texture(water.hit, DXGI_FORMAT_R16G16_FLOAT);
    let read = |of: &'a [ID3D12Resource; 2], which: usize, format| ReadView::texture(&of[which], format);
    let (eye_format, light_format, about_format) =
        (DXGI_FORMAT_R32G32B32A32_FLOAT, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R16G16_FLOAT);
    let light = |which: usize| WriteView::texture(&kept.lights[which], sheet(kept.map), light_format);
    let [map_x, map_y, zoom_x, zoom_y] = kept.view();
    let words = [
        layer[0], layer[1], layer[2], layer[3] | card, layer[4], bias, map_x, map_y, zoom_x, zoom_y, turn, trim,
    ];
    let stamped = |which: usize| seen.stamp.as_ref().map_or(ReadView::Raw(None), |stamp| ReadView::Stamp(&stamp[which]));
    Ok(Steps {
        eye: Step {
            reads: [stamped(0), stamped(1), read(&kept.eyes, old, eye_format)],
            writes: [WriteView::texture(&kept.eyes[new], EYE_TEXELS, eye_format)?, kept.tally()],
            words: eye_words(seen.told.as_ref(), extent, f32::from_bits(layer[4]), forgotten),
            groups: [1, 1],
            state: OutputState::Read,
        },
        add: Step {
            reads: [samples, owners, surface, depth, hit, read(&kept.eyes, new, eye_format)],
            writes: [kept.sums(), kept.tally()],
            words,
            groups: groups(extent, 8),
            state: OutputState::Uav,
        },
        keep: Step {
            reads: [
                read(&kept.eyes, new, eye_format), read(&kept.eyes, old, eye_format),
                read(&kept.lights, old, light_format), read(&kept.abouts, old, about_format),
            ],
            writes: [light(new)?, WriteView::texture(&kept.abouts[new], kept.map, about_format)?, kept.sums()],
            words: kept.view(),
            groups: groups(kept.map, 8),
            state: OutputState::Read,
        },
        shrink: Step {
            reads: [],
            writes: [light(new)?],
            words: kept.view(),
            groups: groups(kept.map.map(|n| n / 8), 8),
            state: OutputState::Read,
        },
        show: Step {
            reads: [
                samples, owners, surface, depth, hit, frame,
                read(&kept.lights, new, light_format), read(&kept.abouts, new, about_format),
                read(&kept.eyes, new, eye_format),
            ],
            writes: [first, second, kept.tally()],
            words,
            groups: groups(extent, 8),
            state: OutputState::Uav,
        },
    })
}

fn eye_words(told: Option<&Camera>, extent: [u32; 2], brightest: f32, forgotten: bool) -> [u32; EYE_WORDS] {
    let mut words = [0; EYE_WORDS];
    words[0] = u32::from(told.is_some()) | u32::from(forgotten) << 1;
    words[1] = brightest.to_bits();
    let Some(camera) = told else { return words };
    words[2..4].copy_from_slice(&camera.jitter_pixels(extent).map(f32::to_bits));
    let projection = &camera.projection;
    let last = [projection[0][0], projection[1][1], projection[3][2], projection[2][2]];
    let [right, up, back, _] = camera.view_to_world;
    let rows = [[right[0], right[1], right[2]], [up[0], up[1], up[2]], [back[0], back[1], back[2]], camera.position];
    for (row, axis) in rows.iter().enumerate() {
        words[4 + row * 4..7 + row * 4].copy_from_slice(&axis.map(f32::to_bits));
        words[7 + row * 4] = last[row].to_bits();
    }
    words
}

/// The passes of a frame, ready to be recorded. All of them are at hand, or none is recorded.
pub(super) struct Planned<'a> {
    eye: Prepared<'a, 3, 2, EYE_WORDS>,
    add: Prepared<'a, 6, 2, PIXEL_WORDS>,
    keep: Prepared<'a, 4, 3, 4>,
    shrink: Prepared<'a, 0, 1, 4>,
    show: Prepared<'a, 9, 3, PIXEL_WORDS>,
}

pub(super) fn plan(steps: Steps<'_>) -> Result<Planned<'_>, &'static str> {
    let [eye, add, keep, shrink, show] = passes()?;
    Ok(Planned {
        eye: steps.eye.plan(eye)?,
        add: steps.add.plan(add)?,
        keep: steps.keep.plan(keep)?,
        shrink: steps.shrink.plan(shrink)?,
        show: steps.show.plan(show)?,
    })
}

impl Planned<'_> {
    pub(super) fn record(self, list: &HostList) {
        self.eye.record(list);
        self.add.record(list);
        self.keep.record(list);
        self.shrink.record(list);
        self.show.record(list);
    }
}

/// Root signature, helpers and source of each pass.
fn programs() -> &'static [(String, String, String); 5] {
    static TEXT: OnceLock<[(String, String, String); 5]> = OnceLock::new();
    TEXT.get_or_init(|| {
        const SAMPLER: &str = ", StaticSampler(s0, filter = FILTER_MIN_MAG_LINEAR_MIP_POINT, \
            addressU = TEXTURE_ADDRESS_CLAMP, addressV = TEXTURE_ADDRESS_CLAMP)";
        let root = |words: usize, reads: usize, writes: usize, sampler: bool| {
            let srv = if reads > 0 { format!("SRV(t0, numDescriptors={reads}), ") } else { String::new() };
            format!(
                "RootConstants(num32BitConstants={words}, b0), DescriptorTable({srv}UAV(u0, numDescriptors={writes})){}",
                if sampler { SAMPLER } else { "" }
            )
        };
        let pixel = || format!("{PACKING}{}{PIXEL_SET}{PLACE}{PIXEL}", guides::SURFACE);
        // The light and what is known about it, wherever the pass has them.
        let sampled = |light: u32| {
            format!(
                "Texture2D<float4> light_in : register(t{light});\nTexture2D<float2> about_in : register(t{});\n{SHEET}{SAMPLE}",
                light + 1
            )
        };
        [
            (root(EYE_WORDS, 3, 2, false), String::new(), EYE.to_owned()),
            (root(PIXEL_WORDS, 6, 2, false), pixel(), ADD.to_owned()),
            (root(4, 4, 3, true), format!("{MAP_SET}{PLACE}{}", sampled(2)), KEEP.to_owned()),
            (root(4, 0, 1, false), format!("{MAP_SET}{SHEET}"), SHRINK.to_owned()),
            (root(PIXEL_WORDS, 9, 3, true), format!("{}{}", pixel(), sampled(6)), SHOW.to_owned()),
        ]
    })
}

fn passes() -> Result<[&'static ComputePass; 5], &'static str> {
    static PASSES: [OnceLock<Result<ComputePass, &'static str>>; 5] = [const { OnceLock::new() }; 5];
    let programs = programs();
    let pass = |i: usize| {
        let (root, helpers, source) = &programs[i];
        cached_pass(&PASSES[i], root, helpers, source)
    };
    Ok([pass(0)?, pass(1)?, pass(2)?, pass(3)?, pass(4)?])
}

pub(super) fn prepare() -> Result<(), &'static str> {
    // (It can be turned on while the game runs.)
    on();
    passes().map(|_| ())
}

/// What the passes over the picture are told, and read alike.
const PIXEL_SET: &str = r#"
cbuffer Set : register(b0) {
    uint2 extent;
    uint count;
    uint flags;
    float brightest_allowed;
    uint rough_bias_bits;
    uint2 map;
    float2 zoom;
    uint seed;
    uint trim_bits;
};
Texture2D<float4> samples : register(t0);
Texture2D<uint> owners : register(t1);
Texture2D<float4> water_in : register(t2);
Texture2D<float> depth_in : register(t3);
Texture2D<float2> hit_in : register(t4);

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
"#;

const MAP_SET: &str = r#"
cbuffer Set : register(b0) {
    uint2 map;
    float2 zoom;
};
"#;

/// The view of a frame, and where the mirror's picture has what is seen in it.
const PLACE: &str = r#"
// Right, up and back in the world, each with a scale of the view; the eye's place with the last of
// them; the jitter in pixels, the height of the water and whether any of it holds; how much a unit
// of light is added up as, and whether the picture of the frame before goes on.
groupshared float4 eye[6];

// In texels of the mirror's picture: something `m` away from the eye once mirrored in the water.
bool place(float4 right, float4 up, float3 back, float3 m, out float2 to) {
    float ahead = -dot(m, back);
    to = 0.0;
    if (!(ahead > 0.02 * length(m))) return false;
    float2 side = float2(dot(m, right.xyz) * right.w, -dot(m, up.xyz) * up.w) / (ahead * zoom);
    to = (0.5 + 0.5 * side) * float2(map);
    return true;
}

bool within(float2 at) {
    return all(at >= 0.0) && all(at < float2(map));
}
"#;

const PIXEL: &str = r#"
// From the eye through a pixel, one unit deep.
float3 look(int2 p) {
    float2 at = (float2(p) + 0.5) / float2(extent) * float2(2.0, -2.0) + float2(-1.0, 1.0);
    at += float2(-2.0, 2.0) * eye[4].xy / float2(extent);
    return at.x / eye[0].w * eye[0].xyz + at.y / eye[1].w * eye[1].xyz - eye[2].xyz;
}

// From the eye to the water at a pixel.
bool water_at(int2 p, out float3 from) {
    from = 0.0;
    float depth = depth_in[p];
    if (!any(water_in[p].rgb) || !(depth > 0.0)) return false;
    from = look(p) * (eye[2].w / max(depth + eye[3].w, 1e-9));
    return true;
}

// Where a flat mirror shows what a ray from the water met, from the eye, and one over how far that
// is. The sky is told by the way alone, and so is a ray that went on below the water: no mirror
// shows the ground there, but the title counts its light in.
float3 mirrored(float3 from, float3 way, float hit, out float close) {
    float3 p = from + way * hit;
    float over = eye[3].z - eye[4].z;
    close = 0.0;
    if (!(hit >= 0.0) || !(p.z + over >= -0.3)) return float3(way.xy, -way.z);
    float3 m = float3(p.xy, -p.z - 2.0 * over);
    close = 1.0 / max(length(m), 1e-3);
    return m;
}
"#;

/// The mirror's picture beside its smaller sizes, all on one sheet.
const SHEET: &str = r#"
uint2 corner(uint level) {
    if (level == 0u) return 0u;
    if (level == 1u) return uint2(map.x, 0u);
    return uint2(map.x + map.x / 2u - (map.x >> (level - 1u)), map.y / 2u);
}
"#;

const SAMPLE: &str = r#"
SamplerState soft : register(s0);

float4 light_of(uint level, float2 at) {
    float2 size = float2(map >> level);
    float2 to = clamp(at / float(1u << level), 0.5, size - 0.5) + float2(corner(level));
    return light_in.SampleLevel(soft, to / float2(map.x + map.x / 2u, map.y), 0.0);
}

// One over the distance, times how sure it is; the rays it is of; and how sure it is.
float3 about_at(float2 at) {
    if (!within(at)) return 0.0;
    return float3(about_in.SampleLevel(soft, at / float2(map), 0.0), light_of(0u, at).a);
}
"#;

const EYE: &str = r#"
cbuffer Set : register(b0) {
    uint told; // 1: the rows below are of this frame; 2: what was kept is not to go on
    float brightest;
    float2 told_jitter;
    float4 told_rows[4];
};
ByteAddressBuffer stamp : register(t0);
ByteAddressBuffer now : register(t1);
Texture2D<float4> last : register(t2);
RWTexture2D<float4> eye : register(u0);
RWBuffer<uint> tally : register(u1);

[RootSignature(RS)]
[numthreads(1, 1, 1)]
void main() {
    RAW_GATE
    float4 rows[4] = { told_rows[0], told_rows[1], told_rows[2], told_rows[3] };
    float2 jitter = told_jitter;
    // The trace of this very frame, as the card had it.
    bool stamped = stamp.Load(4) == 1u && stamp.Load(0) == stamp.Load(16) && stamp.Load(0) == now.Load(0);
    if (stamped) {
        jitter = asfloat(stamp.Load2(8));
        rows[0] = asfloat(stamp.Load4(20));
        rows[1] = asfloat(stamp.Load4(36));
        rows[2] = asfloat(stamp.Load4(52));
        rows[3] = float4(asfloat(stamp.Load3(72)), asfloat(stamp.Load(68)));
    }
    bool good = (stamped || (told & 1u) != 0u) && rows[0].w > 0.0 && rows[1].w > 0.0 && rows[2].w > 0.0
        && all(isfinite(rows[3])) && all(isfinite(jitter));

    float4 last_back = last.Load(int3(2, 0, 0));
    float4 last_place = last.Load(int3(3, 0, 0));
    float4 last_more = last.Load(int3(4, 0, 0));
    bool had = last_more.w == 1.0;
    // The height of the water, by how far the last frame's was off it: by most of what lay near it,
    // else by all.
    float height = rows[3].z - 3.0;
    if (had) {
        height = last_more.z;
        uint near = tally[1];
        uint all_of_it = tally[3];
        if (near > 0u && near * 4u >= all_of_it) {
            height += float(asint(tally[0])) / 256.0 / float(near);
        } else if (all_of_it > 0u) {
            height += float(asint(tally[2])) / 256.0 / float(all_of_it);
        }
    }
    // From below the water there is no mirror.
    good = good && rows[3].z > height + 0.05;
    bool goes_on = good && had && (told & 2u) == 0u && dot(last_back.xyz, rows[2].xyz) > 0.5 && distance(last_place.xyz, rows[3].xyz) < 20.0;
    // Light is added up in whole numbers, a million for the brightest that was there.
    float peak = asfloat(tally[4]);
    float most = had && peak > 0.0 ? clamp(peak * 1.5, 1e-3, brightest) : brightest;
    [unroll]
    for (uint i = 0u; i < 7u; ++i) tally[i] = 0u;
    tally[7] = asuint(height);

    [unroll]
    for (uint row = 0u; row < 4u; ++row) eye[uint2(row, 0u)] = good ? rows[row] : 0.0;
    eye[uint2(4u, 0u)] = float4(jitter, height, good ? 1.0 : 0.0);
    eye[uint2(5u, 0u)] = float4(1048576.0 / most, most, goes_on ? 1.0 : 0.0, 0.0);
}
"#;

const ADD: &str = r#"
Texture2D<float4> eye_in : register(t5);
RWBuffer<uint> sums : register(u0);
RWBuffer<uint> tally : register(u1);
groupshared uint peak_here;
groupshared int4 heights_here;

float chance(uint2 p) {
    uint n = p.x * 1973u + p.y * 9277u + seed * 26699u;
    n = (n << 13u) ^ n;
    n = n * (n * n * 15731u + 789221u) + 1376312589u;
    return float(n & 0x7fffffffu) / 2147483648.0;
}

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 at : SV_GroupThreadID, uint3 id : SV_DispatchThreadID) {
    RAW_GATE
    uint flat = at.y * 8u + at.x;
    if (flat < 6u) eye[flat] = eye_in.Load(int3(flat, 0, 0));
    if (flat == 0u) {
        peak_here = 0u;
        heights_here = 0;
    }
    GroupMemoryBarrierWithGroupSync();

    int2 p = int2(id.xy);
    float3 color, from;
    if (eye[4].w == 1.0 && own_ray(p, color) && water_at(p, from)) {
        uint word = owners[p];
        // (Filled in: the light of another pixel's ray.)
        if ((word & (1u << 29u)) == 0u) {
            // The title notes the facet it turned the ray at.
            float3 facet = unpack_normal(word, false);
            float3 way = normalize(from);
            way -= 2.0 * dot(way, facet) * facet;
            float close;
            float2 to;
            if (place(eye[0], eye[1], eye[2].xyz, mirrored(from, way, hit_in[p].x, close), to) && within(to)) {
                float brightest = max(color.r, max(color.g, color.b));
                InterlockedMax(peak_here, asuint(max(brightest, 0.0)));
                if (brightest > eye[5].y) color *= eye[5].y / brightest;
                uint3 light = uint3(max(color, 0.0) * eye[5].x + chance(id.xy));
                uint cell = (uint(to.y) * map.x + uint(to.x)) * 5u;
                InterlockedAdd(sums[cell], light.r);
                InterlockedAdd(sums[cell + 1u], light.g);
                InterlockedAdd(sums[cell + 2u], light.b);
                InterlockedAdd(sums[cell + 3u], 1u);
                InterlockedMax(sums[cell + 4u], asuint(close));
            }
        }
        if (all((at.xy & 3u) == 0u)) {
            float off = clamp(eye[3].z + from.z - eye[4].z, -200.0, 200.0);
            int steps = int(round(off * 256.0));
            if (abs(off) < 1.0) {
                InterlockedAdd(heights_here.x, steps);
                InterlockedAdd(heights_here.y, 1);
            }
            InterlockedAdd(heights_here.z, steps);
            InterlockedAdd(heights_here.w, 1);
        }
    }
    GroupMemoryBarrierWithGroupSync();
    if (flat != 0u) return;
    if (peak_here != 0u) InterlockedMax(tally[4], peak_here);
    if (heights_here.w == 0) return;
    InterlockedAdd(tally[0], asuint(heights_here.x));
    InterlockedAdd(tally[1], asuint(heights_here.y));
    InterlockedAdd(tally[2], asuint(heights_here.z));
    InterlockedAdd(tally[3], asuint(heights_here.w));
}
"#;

const KEEP: &str = r#"
Texture2D<float4> eye_in : register(t0);
Texture2D<float4> last_in : register(t1);
RWTexture2D<float4> light_out : register(u0);
RWTexture2D<float2> about_out : register(u1);
RWBuffer<uint> sums : register(u2);
groupshared float4 last[6];
groupshared float4 cells[64];

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 at : SV_GroupThreadID, uint3 id : SV_DispatchThreadID) {
    RAW_GATE
    uint flat = at.y * 8u + at.x;
    if (flat < 6u) {
        eye[flat] = eye_in.Load(int3(flat, 0, 0));
        last[flat] = last_in.Load(int3(flat, 0, 0));
    }
    GroupMemoryBarrierWithGroupSync();

    uint cell = (id.y * map.x + id.x) * 5u;
    float3 sum = float3(sums[cell], sums[cell + 1u], sums[cell + 2u]);
    float rays = float(sums[cell + 3u]);
    float close_now = asfloat(sums[cell + 4u]);
    if (rays > 0.0) {
        sums[cell] = 0u;
        sums[cell + 1u] = 0u;
        sums[cell + 2u] = 0u;
        sums[cell + 3u] = 0u;
        sums[cell + 4u] = 0u;
    }

    float3 color = 0.0;
    float held = 0.0;
    float close = 0.0;
    if (eye[4].w == 1.0 && eye[5].z == 1.0) {
        float2 side = ((float2(id.xy) + 0.5) / float2(map) * float2(2.0, -2.0) + float2(-1.0, 1.0)) * zoom;
        float3 way = normalize(side.x / eye[0].w * eye[0].xyz + side.y / eye[1].w * eye[1].xyz - eye[2].xyz);
        // The eye's move, as the mirrored world sees it: with the water's height, the mirror moves.
        float3 moved = eye[3].xyz - last[3].xyz;
        moved.z -= 2.0 * (eye[4].z - last[4].z);
        // By the turn alone, then with the distance found there.
        float2 to;
        bool seen = place(last[0], last[1], last[2].xyz, way, to);
        [unroll]
        for (uint i = 0u; i < 2u; ++i) {
            float3 about = seen ? about_at(to) : 0.0;
            if (about.z >= 0.05) seen = place(last[0], last[1], last[2].xyz, way + moved * (about.x / about.z), to);
        }
        if (seen && within(to)) {
            float4 before = light_of(0u, to);
            float3 about = about_at(to);
            if (before.a > 0.01) {
                color = before.rgb / before.a;
                close = about.x / before.a;
                held = min(about.y, 8.0);
            }
        }
    }
    if (rays > 0.0) {
        // Something else is there now: what was there goes at once.
        if (abs(close_now - close) > 0.2 * max(close_now, close)) held = min(held, 1.0);
        float whole = held + rays;
        color = (color * held + sum / max(eye[5].x, 1e-9)) / whole;
        close = close_now;
        held = whole;
    } else {
        held *= 0.97;
    }
    if (eye[4].w != 1.0 || !all(isfinite(color))) held = 0.0;
    float sure = saturate(held * 0.5);
    float4 light = float4(min(color, 65000.0) * sure, sure);
    light_out[id.xy] = light;
    about_out[id.xy] = float2(close * sure, held);

    cells[flat] = light;
    [unroll]
    for (uint level = 1u; level <= 3u; ++level) {
        GroupMemoryBarrierWithGroupSync();
        uint apart = 1u << (level - 1u);
        if (all((at.xy & (2u * apart - 1u)) == 0u)) {
            float4 mean = 0.25 * (cells[flat] + cells[flat + apart] + cells[flat + apart * 8u] + cells[flat + apart * 9u]);
            cells[flat] = mean;
            light_out[corner(level) + (id.xy >> level)] = mean;
        }
    }
}
"#;

const SHRINK: &str = r#"
RWTexture2D<float4> light : register(u0);
groupshared float4 cells[64];

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 at : SV_GroupThreadID, uint3 id : SV_DispatchThreadID) {
    RAW_GATE
    uint flat = at.y * 8u + at.x;
    cells[flat] = light[corner(3u) + id.xy];
    [unroll]
    for (uint level = 1u; level <= 3u; ++level) {
        GroupMemoryBarrierWithGroupSync();
        uint apart = 1u << (level - 1u);
        if (all((at.xy & (2u * apart - 1u)) == 0u)) {
            float4 mean = 0.25 * (cells[flat] + cells[flat + apart] + cells[flat + apart * 8u] + cells[flat + apart * 9u]);
            cells[flat] = mean;
            light[corner(3u + level) + (id.xy >> level)] = mean;
        }
    }
}
"#;

const SHOW: &str = r#"
ByteAddressBuffer frame_in : register(t5);
Texture2D<float4> eye_in : register(t8);
RWTexture2D<uint> lit : register(u0);
RWTexture2D<uint> second_lit : register(u1);
RWBuffer<uint> tally : register(u2);
groupshared uint water_here;
groupshared uint shown_here;

static const int2 beside[4] = { int2(1, 0), int2(-1, 0), int2(0, 1), int2(0, -1) };

float4 light_at(float level, float2 at) {
    if (!within(at)) return 0.0;
    level = clamp(level, 0.0, 6.0);
    uint finer = uint(level);
    return lerp(light_of(finer, at), light_of(min(finer + 1u, 6u), at), level - float(finer));
}

float2 slope_at(int2 p, out bool water) {
    float3 c = water_in[p].rgb;
    water = any(c);
    uint3 b = uint3(round(saturate(c) * 255.0));
    float3 n = unpack_normal(b.x | (b.y << 8u) | (b.z << 16u), false);
    return n.xy / max(n.z, 0.1);
}

// The light the water of a pixel shows, how sure that is, and over how many texels it is taken.
float3 shown(int2 p, float3 from, out float sure, out float size) {
    sure = 0.0;
    size = 0.0;
    // How the title spreads its rays: Beckmann's slopes, with the far end cut off.
    bool card = (flags & 8u) != 0u;
    float bias = asfloat(card ? frame_in.Load(rough_bias_bits) : rough_bias_bits);
    float trim = asfloat(card ? frame_in.Load(trim_bits) : trim_bits);
    uint mask = uint(round(saturate(water_in[p].a) * 255.0)) & 63u;
    float roughness = saturate(float(mask) / 63.0 + (isfinite(bias) ? bias : 0.0));
    float alpha = max(roughness * roughness, 0.001);
    float rest = trim > 0.0 && trim < 1.0 ? 1.0 + trim * log(trim) / (1.0 - trim) : 1.0;
    float rough = 0.5 * alpha * alpha * rest;
    // And how the slope goes on to the next pixels: x x, x y, y y.
    float3 spread = float3(rough, 0.0, rough);
    bool water;
    float2 slope = slope_at(p, water);
    float2 lean = 0.0;
    float others = 0.0;
    [unroll]
    for (uint i = 0u; i < 4u; ++i) {
        int2 q = p + beside[i];
        float2 next = slope_at(q, water);
        if (!water || any(q < 0) || any(q >= int2(extent))) continue;
        next -= slope;
        lean += next;
        others += 1.0;
        spread += 0.125 * float3(next.x * next.x, next.x * next.y, next.y * next.y);
    }
    // Rough water is told by slopes with a random part, of which the mean of a few has less.
    float steps = spread.x + spread.z - 2.0 * rough;
    slope += lean / (others + 1.0) * (2.0 * rough / max(2.0 * rough + steps, 1e-12));

    float3 n = normalize(float3(slope, 1.0));
    float far = length(from);
    float3 way = from / far;
    float facing = dot(way, n);
    float3 on = way - 2.0 * facing * n;
    float close;
    float hit = hit_in[p].x;
    float3 m = mirrored(from, on, hit, close);
    float2 to;
    if (!place(eye[0], eye[1], eye[2].xyz, m, to)) return 0.0;
    // How far away that is, the picture tells better than the one ray does.
    [unroll]
    for (uint j = 0u; j < 2u; ++j) {
        float3 about = about_at(to);
        if (about.z >= 0.05) {
            float there = about.x / about.z;
            hit = there < 2e-4 ? -1.0 : max(1.0 / there - far, 0.0);
            m = mirrored(from, on, hit, close);
            if (!place(eye[0], eye[1], eye[2].xyz, m, to)) return 0.0;
        }
    }

    // How the place moves with either slope.
    float reach = close > 0.0 ? hit : 1.0;
    float ahead = -dot(m, eye[2].xyz);
    float2 off = float2(dot(m, eye[0].xyz), dot(m, eye[1].xyz));
    float2 scale = float2(eye[0].w, -eye[1].w) / zoom * 0.5 * float2(map) / (ahead * ahead);
    float2 moves[2];
    [unroll]
    for (uint s = 0u; s < 2u; ++s) {
        float3 turn = n.z * ((s == 0u ? float3(1.0, 0.0, 0.0) : float3(0.0, 1.0, 0.0)) - n * n[s]);
        float3 bend = -2.0 * reach * (dot(way, turn) * n + facing * turn);
        bend.z = -bend.z;
        moves[s] = (float2(dot(bend, eye[0].xyz), dot(bend, eye[1].xyz)) * ahead + off * dot(bend, eye[2].xyz)) * scale;
    }
    float2 a = moves[0], b = moves[1];
    float xx = spread.x * a.x * a.x + 2.0 * spread.y * a.x * b.x + spread.z * b.x * b.x + 0.1;
    float yy = spread.x * a.y * a.y + 2.0 * spread.y * a.y * b.y + spread.z * b.y * b.y + 0.1;
    float xy = spread.x * a.x * a.y + spread.y * (a.x * b.y + b.x * a.y) + spread.z * b.x * b.y;
    float middle = 0.5 * (xx + yy);
    float apart = sqrt(0.25 * (xx - yy) * (xx - yy) + xy * xy);
    float longer = sqrt(middle + apart);
    float shorter = sqrt(max(middle - apart, 0.05));
    float2 along = xx > yy ? float2(middle + apart - yy, xy) : float2(xy, middle + apart - xx);
    along = dot(along, along) > 1e-12 ? normalize(along) : float2(0.0, 1.0);

    // Taps along the longer side, each about as wide as the shorter one.
    float wide = max(shorter * 1.6, longer * 4.0 / 9.0);
    float level = log2(max(wide * 1.2, 1.0));
    int half_taps = clamp(int(ceil(longer * 4.0 / wide)), 1, 9) >> 1;
    float share = 4.0 / float(2 * half_taps + 1);
    float4 sum = 0.0;
    float whole = 0.0;
    [loop]
    for (int t = -half_taps; t <= half_taps; ++t) {
        float part = float(t) * share;
        float weight = exp(-0.5 * part * part);
        sum += light_at(level, to + along * (part * longer)) * weight;
        whole += weight;
    }
    if (!(sum.a > 1e-5)) return 0.0;
    sure = sum.a / whole;
    size = longer * shorter * 6.28;
    return sum.rgb / sum.a;
}

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 at : SV_GroupThreadID, uint3 id : SV_DispatchThreadID) {
    RAW_GATE
    uint flat = at.y * 8u + at.x;
    if (flat < 6u) eye[flat] = eye_in.Load(int3(flat, 0, 0));
    if (flat == 0u) {
        water_here = 0u;
        shown_here = 0u;
    }
    GroupMemoryBarrierWithGroupSync();

    int2 p = int2(id.xy);
    float3 color, from;
    if (own_ray(p, color)) {
        if (eye[4].w == 1.0 && water_at(p, from)) {
            float sure, size;
            float3 light = shown(p, from, sure, size);
            // Still water, and what stands at it: a texel or less, and the own ray is as sharp as it gets.
            float share = saturate((size - 1.0) / 3.0) * saturate(sure * 4.0);
            if (all(isfinite(light)) && share > 0.0) color = lerp(color, light, share);
            InterlockedAdd(water_here, 1u);
            InterlockedAdd(shown_here, uint(share * 16.0 + 0.5));
        }
        uint packed = pack_title_rgb9e5(color);
        lit[p] = packed;
        if ((flags & 4u) != 0u) second_lit[p] = packed;
    }
    GroupMemoryBarrierWithGroupSync();
    if (flat == 0u && water_here != 0u) {
        InterlockedAdd(tally[5], water_here);
        InterlockedAdd(tally[6], shown_here);
    }
}
"#;

#[cfg(test)]
#[path = "mirror_tests.rs"]
mod tests;
