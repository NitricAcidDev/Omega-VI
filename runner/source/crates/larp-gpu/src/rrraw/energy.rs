// Ported from larp-more-better v0.8.1 (GPL-3.0-or-later); the raw reflections are Beer by Foxhound's.
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::s;

use crate::host::{HostList, QueueFence};

#[derive(Clone, Copy)]
pub(crate) struct BufferSlice<'a> {
    pub resource: &'a ID3D12Resource,
    pub offset: u64,
    pub size: u32,
}

pub(crate) enum Constants<'a, T> {
    Cpu(T),
    Gpu(BufferSlice<'a>),
}

pub(crate) struct Inputs<'a> {
    pub samples: &'a ID3D12Resource,
    /// Neighbours have lent their rays already ([`super::reuse`]), with bright ones counting less.
    pub shared: bool,
    pub rays: &'a ID3D12Resource,
    pub ray_grid: [u32; 2],
    pub material: &'a ID3D12Resource,
    pub material_srv: Option<D3D12_SHADER_RESOURCE_VIEW_DESC>,
    pub exposure: &'a ID3D12Resource,
    pub exposure_srv: Option<D3D12_SHADER_RESOURCE_VIEW_DESC>,
}

pub(crate) struct Params<'a> {
    pub scales: Constants<'a, [f32; 2]>,
    pub frame: Constants<'a, [f32; 3]>,
    pub keep_mask: u16,
    pub force_unit_factor: f32,
    pub tint: f32,
}

#[derive(Clone, Copy)]
pub(crate) struct PackedTarget<'a> {
    pub resource: &'a ID3D12Resource,
    pub format: DXGI_FORMAT,
}

pub(super) const ROOT: &str = "RootConstants(num32BitConstants=12, b0), DescriptorTable(SRV(t0, numDescriptors=6), UAV(u0, numDescriptors=2))";

pub(super) const COUNTS_ROOT: &str = "RootConstants(num32BitConstants=12, b0), DescriptorTable(SRV(t0, numDescriptors=6), UAV(u0, numDescriptors=3))";

pub(super) const PACKING: &str = r#"
uint pack_title_rgb9e5(float3 color) {
    color = float3(color.r > 0.0 ? min(color.r, 65408.0) : 0.0,
                   color.g > 0.0 ? min(color.g, 65408.0) : 0.0,
                   color.b > 0.0 ? min(color.b, 65408.0) : 0.0);
    float peak = max(asfloat(0x37800000u), max(color.r, max(color.g, color.b)));
    uint bias_bits = (asuint(peak) + 0x07804000u) & 0x7f800000u;
    precise float3 mantissa = color + asfloat(bias_bits);
    uint3 m = asuint(mantissa) & 511u;
    uint exponent = (bias_bits << 4u) + 0x10000000u;
    return m.r | (m.g << 9u) | (m.b << 18u) | exponent;
}

float3 decode_normal(uint p) {
    float2 o = float2(p & 0xfffu, (p >> 12) & 0xfffu) * (2.0 / 4095.0) - 1.0;
    float z = 1.0 - abs(o.x) - abs(o.y);
    float t = saturate(-z);
    o.x += (o.x >= 0.0) ? -t : t;
    o.y += (o.y >= 0.0) ? -t : t;
    return normalize(float3(o.x, o.y, z));
}

float ray_rate(uint word, uint flags, float inv_rate) {
    uint tag = (word >> 24u) & 3u;
    float rt_scale = (flags & 4u) != 0u
        ? exp2(float(4u - tag))
        : ((flags & 8u) != 0u ? (4.0 / float(tag + 1u)) : inv_rate);
    return (word & 0x80000000u) != 0u ? rt_scale : 1.0;
}

float tint_scale(uint flags) {
    return asfloat(0x3f800000u | (flags >> 8u));
}
"#;

static PASS: OnceLock<Result<ComputePass, &'static str>> = OnceLock::new();

// The rough-ground filter is adapted from sh4rron/vcrr b2e0331 (GPL-3.0-or-later).
// Compile out both the extra 8 KiB of shared memory and the neighbour colour
// reads on the ordinary path. This is a host pass, outside the title shader cache.
fn energy_source() -> &'static str {
    static SOURCE_CHOICE: OnceLock<Option<String>> = OnceLock::new();
    SOURCE_CHOICE
        .get_or_init(|| {
            (std::env::var("OMEGA_RAW_ROUGH_MEAN").as_deref() == Ok("1")).then(|| {
                tracing::info!("raw reflections: rough surface neighbour mean enabled");
                rough_source()
            })
        })
        .as_deref()
        .unwrap_or(SOURCE)
}

fn rough_source() -> String {
    format!("#define RR_ROUGH_MEAN 1\n{SOURCE}")
}

/// The pass with a short way through groups of one surface: the same sums, added in another
/// order, so the last step of a colour may differ. `OMEGA_RAW_FAST_ENERGY=1` asks for it.
fn fast_energy() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("OMEGA_RAW_FAST_ENERGY").is_ok_and(|value| value.trim() == "1");
        if on {
            tracing::info!("raw reflections: the short way through even groups is on (OMEGA_RAW_FAST_ENERGY)");
        }
        on
    })
}

const EVEN: &str = "#define RR_EVEN 1\n";

fn even_pass() -> Result<&'static ComputePass, &'static str> {
    static EVEN_PASS: OnceLock<Result<ComputePass, &'static str>> = OnceLock::new();
    static HELPERS: OnceLock<String> = OnceLock::new();
    cached_pass(&EVEN_PASS, ROOT, HELPERS.get_or_init(|| format!("{EVEN}{PACKING}")), SOURCE)
}

/// `OMEGA_REFLECTION_DOTS=0`: every pixel of a glossy floor keeps the light of its own ray alone.
///
/// A floor's bumps send the rays of a few pixels to a bright opening and those of the pixels beside
/// them to the dark. The title spreads the rays over their neighbours behind this pass, which raw mode
/// leaves out, and Ray Reconstruction keeps the lone bright pixels as dots that stick to the floor.
/// Where the light around a pixel is in such dots, it takes most of its light from its surroundings.
pub(super) fn calms_dots() -> bool {
    static ON: crate::playtest::Trial = crate::playtest::Trial::by_hand("reflection_dots", "OMEGA_REFLECTION_DOTS", true);
    // The rough mean is a choice of its own for the same light.
    ON.on() && std::ptr::eq(energy_source(), SOURCE)
}

pub(super) const DOTS: &str = "#define RR_DOTS 1\n";

fn dots_pass() -> Result<&'static ComputePass, &'static str> {
    static DOTS_PASS: OnceLock<Result<ComputePass, &'static str>> = OnceLock::new();
    static HELPERS: OnceLock<String> = OnceLock::new();
    cached_pass(&DOTS_PASS, ROOT, HELPERS.get_or_init(|| format!("{DOTS}{PACKING}")), SOURCE)
}

fn pass() -> Result<&'static ComputePass, &'static str> {
    // One that could not be made leaves the ordinary way.
    if calms_dots()
        && let Ok(pass) = dots_pass()
    {
        return Ok(pass);
    }
    // The rough mean needs the neighbours' colours, which the short way does not add up.
    if std::ptr::eq(energy_source(), SOURCE)
        && fast_energy()
        && let Ok(pass) = even_pass()
    {
        return Ok(pass);
    }
    cached_pass(&PASS, ROOT, PACKING, energy_source())
}

fn counting_pass() -> Result<&'static ComputePass, &'static str> {
    static COUNTING: OnceLock<Result<ComputePass, &'static str>> = OnceLock::new();
    static HELPERS: OnceLock<String> = OnceLock::new();
    let helpers = HELPERS.get_or_init(|| format!("#define RR_COUNT_WORDS 1\n{PACKING}"));
    cached_pass(&COUNTING, COUNTS_ROOT, helpers, energy_source())
}

fn blended_pass(count_words: bool) -> Result<&'static ComputePass, &'static str> {
    static BLENDED: OnceLock<Result<ComputePass, &'static str>> = OnceLock::new();
    static BLENDED_COUNTS: OnceLock<Result<ComputePass, &'static str>> = OnceLock::new();
    static HELPERS: OnceLock<String> = OnceLock::new();
    static COUNT_HELPERS: OnceLock<String> = OnceLock::new();
    if count_words {
        let helpers = COUNT_HELPERS.get_or_init(|| {
            format!("#define RR_BLEND_UNIT 1\n#define RR_COUNT_WORDS 1\n{PACKING}")
        });
        cached_pass(&BLENDED_COUNTS, COUNTS_ROOT, helpers, energy_source())
    } else {
        let helpers = HELPERS.get_or_init(|| format!("#define RR_BLEND_UNIT 1\n{PACKING}"));
        cached_pass(&BLENDED, ROOT, helpers, energy_source())
    }
}

pub(crate) fn prepare_counts() -> Result<(), &'static str> {
    counting_pass().map(|_| ())
}

pub(crate) fn prepare() -> Result<(), &'static str> {
    if fast_energy()
        && std::ptr::eq(energy_source(), SOURCE)
        && let Err(why) = even_pass()
    {
        tracing::warn!("raw reflections: the short way through even groups is not used: {why}");
    }
    // (It can be turned on while the game runs.)
    calms_dots();
    if let Err(why) = dots_pass() {
        tracing::warn!("raw reflections: dots on glossy floors stay: {why}");
    }
    cached_pass(&PASS, ROOT, PACKING, energy_source()).map(|_| ())
}

fn params<'a, const N: usize>(
    value: Constants<'a, [f32; N]>,
    required: u32,
) -> Result<([u32; N], ReadView<'a>), &'static str> {
    match value {
        Constants::Cpu(values) => Ok((values.map(f32::to_bits), ReadView::Raw(None))),
        Constants::Gpu(slice) => {
            validate_slice(&slice, required)?;
            Ok(([0; N], ReadView::Raw(Some(slice))))
        }
    }
}

/// Inputs must be compute-readable and both output bindings must be in unordered-access state.
pub(super) fn record(
    glow: Option<Result<super::glow::Inputs<'_>, &'static str>>,
    list: &HostList,
    inputs: Inputs<'_>,
    targets: [PackedTarget<'_>; 2],
    extent: [u32; 2],
    params: Params<'_>,
    count_words: Option<u64>,
    serial: u64,
) -> Result<Option<WordReadback>, &'static str> {
    let half_rays = inputs.ray_grid != extent;
    let blend = params.force_unit_factor;
    let (reads, writes, words) = bindings(inputs, targets, extent, params)?;
    // Reuse the validated views while their title bindings are readable.
    let [samples, rays, material, ..] = reads;
    super::profile::look_opaque(list, [samples, rays, material], extent, half_rays, serial);
    if blend == 0.0 && count_words.is_none() && let Some(view) = glow {
        match view.and_then(|view| super::glow::record(list, view, extent, reads, writes, words)) {
            Ok(()) => return Ok(None),
            Err(why) => super::glow::fallback(why),
        }
    }
    Ok(plan_bound(reads, writes, words, extent, intermediate_blend(blend), count_words)?.record(list))
}

pub(crate) struct Plan<'a> {
    pass: &'static ComputePass,
    slot: DescriptorSlot,
    reads: [ReadView<'a>; 6],
    writes: [WriteView<'a>; 2],
    words: [u32; 12],
    groups: [u32; 2],
    counts: Option<(u64, WordBuffers)>,
}

pub(crate) fn plan<'a>(
    inputs: Inputs<'a>,
    targets: [PackedTarget<'a>; 2],
    extent: [u32; 2],
    params: Params<'a>,
    count_words: Option<u64>,
) -> Result<Plan<'a>, &'static str> {
    let blend = intermediate_blend(params.force_unit_factor);
    let (reads, writes, words) = bindings(inputs, targets, extent, params)?;
    plan_bound(reads, writes, words, extent, blend, count_words)
}

fn plan_bound<'a>(
    reads: [ReadView<'a>; 6], writes: [WriteView<'a>; 2], words: [u32; 12], extent: [u32; 2],
    blend: bool, count_words: Option<u64>,
) -> Result<Plan<'a>, &'static str> {
    let groups = groups(extent, 16);
    let pass = match (blend, count_words.is_some()) {
        (true, counts) => blended_pass(counts)?,
        (false, true) => counting_pass()?,
        (false, false) => pass()?,
    };
    let counts = count_words
        .map(|serial| WordBuffers::new(&pass.device, groups).map(|buffers| (serial, buffers)))
        .transpose()?;
    let slot = pass.reserve(&reads, &writes)?;
    Ok(Plan {
        pass,
        slot,
        reads,
        writes,
        words,
        groups,
        counts,
    })
}

impl Plan<'_> {
    pub(crate) fn record(self, list: &HostList) -> Option<WordReadback> {
        let Self {
            pass,
            slot,
            reads,
            writes,
            words,
            groups,
            counts,
        } = self;
        if let Some((serial, buffers)) = counts {
            let [first, second] = writes;
            pass.record_reserved(
                list,
                slot,
                &reads,
                &[first, second, buffers.view()],
                &words,
                groups,
                OutputState::Uav,
            );
            Some(buffers.finish(list, serial))
        } else {
            pass.record_reserved(
                list,
                slot,
                &reads,
                &writes,
                &words,
                groups,
                OutputState::Uav,
            );
            None
        }
    }
}

fn opaque_inverse_rate(code: u16) -> f32 {
    match code {
        1..=3 => 4.0 / f32::from(code),
        _ => 1.0,
    }
}

fn intermediate_blend(blend: f32) -> bool {
    blend > 0.0 && blend < 1.0
}

pub(super) fn tint_flags(scale: f32, enabled_bit: u32) -> Result<u32, &'static str> {
    if !(1.0..=1.3).contains(&scale) {
        return Err("raw reflection tint must be finite and in 1.0..=1.3");
    }
    let mantissa = scale.to_bits() & 0x007f_ffff;
    Ok((mantissa << 8) | (u32::from(mantissa != 0) << enabled_bit))
}

pub(super) fn bindings<'a>(
    inputs: Inputs<'a>,
    targets: [PackedTarget<'a>; 2],
    extent: [u32; 2],
    settings: Params<'a>,
) -> Result<([ReadView<'a>; 6], [WriteView<'a>; 2], [u32; 12]), &'static str> {
    let blend = settings.force_unit_factor;
    if !(0.0..=1.0).contains(&blend) {
        return Err("raw reflection unit-factor blend must be finite and in 0.0..=1.0");
    }
    let tint = tint_flags(settings.tint, 4)?;
    check_extent(extent)?;
    check_texture(inputs.samples, extent, DXGI_FORMAT_R11G11B10_FLOAT)?;
    let half = inputs.ray_grid != extent;
    if half && inputs.ray_grid != extent.map(|n| n.div_ceil(2)) {
        return Err("raw energy ray grid is neither full nor half size");
    }
    check_texture(inputs.rays, inputs.ray_grid, DXGI_FORMAT_R32_UINT)?;
    let material = title_view(inputs.material, extent, inputs.material_srv)?;
    let exposure = title_view(inputs.exposure, [1, 1], inputs.exposure_srv)?;
    let outputs = packed_outputs(targets, extent)?;
    let gpu_scales = matches!(&settings.scales, Constants::Gpu(_));
    let gpu_frame = matches!(&settings.frame, Constants::Gpu(_));
    let opaque_code = settings.keep_mask & 7;
    let flags = u32::from(gpu_scales)
        | (u32::from(gpu_frame) << 1)
        | (u32::from(matches!(opaque_code, 5 | 6)) << 2)
        | (u32::from(opaque_code == 7) << 3)
        | tint
        | (u32::from(targets[0].resource != targets[1].resource) << 5)
        | (u32::from(blend == 1.0) << 6)
        | (u32::from(inputs.shared) << 7);
    let ([in_scale, out_scale], scales) = params(settings.scales, 8)?;
    let ([s1, s2, taps], frame) = params(settings.frame, 0x194)?;
    let reads = [
        ReadView::texture(inputs.samples, DXGI_FORMAT_R11G11B10_FLOAT),
        ReadView::texture(inputs.rays, DXGI_FORMAT_R32_UINT),
        material,
        exposure,
        scales,
        frame,
    ];
    let words = [
        flags,
        in_scale,
        out_scale,
        s1,
        s2,
        taps,
        if intermediate_blend(blend) {
            blend.to_bits()
        } else {
            4
        },
        0.1f32.to_bits(),
        opaque_inverse_rate(opaque_code).to_bits(),
        extent[0],
        extent[1],
        u32::from(half),
    ];
    Ok((reads, outputs, words))
}

const SLOTS: usize = 256;
const STRIDE: usize = 13;
pub(super) const GUIDES_READ: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATES(
    D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE.0 | D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE.0,
);

struct DescriptorRing {
    heap: ID3D12DescriptorHeap,
    free: Mutex<(usize, [bool; SLOTS])>,
}

impl DescriptorRing {
    fn new(device: &ID3D12Device) -> windows::core::Result<Arc<Self>> {
        let heap = unsafe {
            device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: (SLOTS * STRIDE) as u32,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })?
        };
        Ok(Arc::new(Self {
            heap,
            free: Mutex::new((0, [true; SLOTS])),
        }))
    }

    fn take(self: &Arc<Self>) -> Result<DescriptorSlot, &'static str> {
        let mut free = self.free.lock().unwrap_or_else(|e| e.into_inner());
        let index = (0..SLOTS)
            .map(|i| (free.0 + i) % SLOTS)
            .find(|&i| free.1[i])
            .ok_or("raw reflection descriptor ring is full")?;
        free.0 = (index + 1) % SLOTS;
        free.1[index] = false;
        Ok(DescriptorSlot {
            ring: self.clone(),
            index,
        })
    }
}

struct DescriptorSlot {
    ring: Arc<DescriptorRing>,
    index: usize,
}

impl Drop for DescriptorSlot {
    fn drop(&mut self) {
        self.ring.free.lock().unwrap_or_else(|e| e.into_inner()).1[self.index] = true;
    }
}

pub(super) struct ComputePass {
    device: ID3D12Device,
    plain: Pipeline,
    gated: Option<Pipeline>,
    ring: Arc<DescriptorRing>,
}

struct Pipeline {
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
}

pub(super) fn cached_pass(
    pass: &'static OnceLock<Result<ComputePass, &'static str>>,
    root: &str,
    helpers: &str,
    source: &str,
) -> Result<&'static ComputePass, &'static str> {
    static RING: OnceLock<Result<Arc<DescriptorRing>, &'static str>> = OnceLock::new();

    if let Some(pass) = pass.get() {
        return pass.as_ref().map_err(|&why| why);
    }
    let host = crate::host::host().ok_or("no host device for raw reflections")?;
    let ring = RING.get_or_init(|| {
        DescriptorRing::new(&host.device)
            .map_err(|_| "raw reflection descriptor ring creation failed")
    });
    let ring = ring.as_ref().map_err(|&why| why)?;
    pass.get_or_init(|| ComputePass::new(&host.device, ring.clone(), root, helpers, source))
        .as_ref()
        .map_err(|&why| why)
}

#[derive(Clone, Copy)]
pub(super) enum OutputState {
    Uav,
    Read,
}

pub(crate) struct Prepared<'a, const I: usize, const O: usize, const C: usize> {
    pass: &'static ComputePass,
    slot: DescriptorSlot,
    reads: [ReadView<'a>; I],
    writes: [WriteView<'a>; O],
    words: [u32; C],
    groups: [u32; 2],
    state: OutputState,
}

impl<const I: usize, const O: usize, const C: usize> Prepared<'_, I, O, C> {
    pub(super) fn reads(&self) -> [ReadView<'_>; I] {
        self.reads
    }

    pub(crate) fn record(self, list: &HostList) {
        self.pass.record_reserved(
            list,
            self.slot,
            &self.reads,
            &self.writes,
            &self.words,
            self.groups,
            self.state,
        );
    }
}

impl ComputePass {
    pub(super) fn device(&self) -> &ID3D12Device {
        &self.device
    }

    fn new(
        device: &ID3D12Device,
        ring: Arc<DescriptorRing>,
        root: &str,
        helpers: &str,
        source: &str,
    ) -> Result<Self, &'static str> {
        let plain = Pipeline::new(device, root, helpers, source, false)?;
        let gated = crate::vendor::runs_under_wine()
            .then(|| Pipeline::new(device, root, helpers, source, true))
            .transpose()?;
        Ok(Self { device: device.clone(), plain, gated, ring })
    }
}

impl Pipeline {
    fn new(
        device: &ID3D12Device,
        root: &str,
        helpers: &str,
        source: &str,
        gated: bool,
    ) -> Result<Self, &'static str> {
        // A CBV gives the entire group the same decision before any write or
        // group barrier. Direct work needs neither a dummy binding nor a load.
        let (extra, guard) = if gated {
            (", CBV(b1)", "cbuffer RawGate : register(b1) { uint rawCount; };\n#define RAW_GATE if (rawCount == 0u) return;")
        } else {
            ("", "#define RAW_GATE")
        };
        let text = format!("#define RS \"{root}{extra}\"\n{guard}\n{helpers}\n{source}");
        let bytecode = crate::host::compile(&text, s!("main"), s!("cs_5_1"))
            .map_err(|_| "raw reflection shader compilation failed")?;
        let root: ID3D12RootSignature = unsafe { device.CreateRootSignature(0, &bytecode) }
            .map_err(|_| "raw reflection root signature creation failed")?;
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::ManuallyDrop::new(Some(root.clone())),
            CS: D3D12_SHADER_BYTECODE {
                pShaderBytecode: bytecode.as_ptr().cast(),
                BytecodeLength: bytecode.len(),
            },
            ..Default::default()
        };
        let mut desc = desc;
        let pso = unsafe { device.CreateComputePipelineState(&desc) };
        unsafe { std::mem::ManuallyDrop::drop(&mut desc.pRootSignature) };
        let pso = pso.map_err(|_| "raw reflection PSO creation failed")?;
        Ok(Self { root, pso })
    }
}

impl ComputePass {
    pub(super) fn plan<'a, const I: usize, const O: usize, const C: usize>(
        &'static self,
        reads: [ReadView<'a>; I],
        writes: [WriteView<'a>; O],
        words: [u32; C],
        groups: [u32; 2],
        state: OutputState,
    ) -> Result<Prepared<'a, I, O, C>, &'static str> {
        let slot = self.reserve(&reads, &writes)?;
        Ok(Prepared {
            pass: self,
            slot,
            reads,
            writes,
            words,
            groups,
            state,
        })
    }

    fn reserve(
        &self,
        reads: &[ReadView<'_>],
        writes: &[WriteView<'_>],
    ) -> Result<DescriptorSlot, &'static str> {
        debug_assert!(reads.len() + writes.len() <= STRIDE);
        for (index, write) in writes.iter().enumerate() {
            if let Some(out) = write.resource {
                if reads.iter().any(|read| read.resource() == Some(out)) {
                    return Err("raw reflection input aliases an output");
                }
                if writes[..index]
                    .iter()
                    .any(|prior| prior.resource == Some(out))
                {
                    return Err("raw reflection outputs alias each other");
                }
            }
        }
        self.ring.take()
    }

    fn record_reserved(
        &self,
        list: &HostList,
        slot: DescriptorSlot,
        reads: &[ReadView<'_>],
        writes: &[WriteView<'_>],
        words: &[u32],
        groups: [u32; 2],
        state: OutputState,
    ) {
        self.encode(&list.list, &slot, reads, writes, words, groups, state);
        list.mark_work();
        list.hold(Box::new(slot));
        for resource in reads
            .iter()
            .filter_map(ReadView::resource)
            .chain(writes.iter().filter_map(|view| view.resource))
        {
            list.keep(resource);
        }
    }

    #[cfg(test)]
    fn record_on(
        &self,
        list: &ID3D12GraphicsCommandList,
        reads: &[ReadView<'_>],
        writes: &[WriteView<'_>],
        words: &[u32],
        groups: [u32; 2],
        state: OutputState,
    ) -> Result<DescriptorSlot, &'static str> {
        let slot = self.reserve(reads, writes)?;
        self.encode(list, &slot, reads, writes, words, groups, state);
        Ok(slot)
    }

    fn encode(
        &self,
        list: &ID3D12GraphicsCommandList,
        slot: &DescriptorSlot,
        reads: &[ReadView<'_>],
        writes: &[WriteView<'_>],
        words: &[u32],
        groups: [u32; 2],
        state: OutputState,
    ) {
        let heap = &slot.ring.heap;
        let offset = slot.index * STRIDE;
        let device = &self.device;
        let uav = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        let barrier = |(view, resource): (&WriteView<'_>, _), after| match state {
            _ if view.elements.is_some() => uav_barrier(resource),
            OutputState::Uav => uav_barrier(resource),
            OutputState::Read if after => crate::host::transition(resource, uav, GUIDES_READ),
            OutputState::Read => crate::host::transition(resource, GUIDES_READ, uav),
        };
        let outputs = || {
            writes
                .iter()
                .filter_map(|view| view.resource.map(|r| (view, r)))
        };
        let stamp_barriers = |after| {
            let common = D3D12_RESOURCE_STATE_COMMON;
            let read = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
            reads.iter().filter_map(move |view| {
                let ReadView::Stamp(resource) = view else {
                    return None;
                };
                Some(if after {
                    crate::host::transition(resource, read, common)
                } else {
                    crate::host::transition(resource, common, read)
                })
            })
        };

        unsafe {
            let step =
                device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
            let cpu = heap.GetCPUDescriptorHandleForHeapStart().ptr + offset * step as usize;
            let gpu =
                heap.GetGPUDescriptorHandleForHeapStart().ptr + offset as u64 * u64::from(step);
            let at = |index: usize| D3D12_CPU_DESCRIPTOR_HANDLE {
                ptr: cpu + index * step as usize,
            };
            for (index, view) in reads.iter().enumerate() {
                view.write(device, at(index));
            }
            for (index, view) in writes.iter().enumerate() {
                view.write(device, at(reads.len() + index));
            }
            let barriers: Vec<_> = outputs()
                .map(|r| barrier(r, false))
                .chain(stamp_barriers(false))
                .collect();
            list.ResourceBarrier(&barriers);
            list.SetDescriptorHeaps(&[Some(heap.clone())]);
            let count = super::indirect::dispatch_count();
            let pipeline = match count {
                Some(_) => self.gated.as_ref().expect("Wine raw gate pipeline"),
                None => &self.plain,
            };
            list.SetComputeRootSignature(&pipeline.root);
            crate::pipeline::host::set_pipeline(&list, &pipeline.pso);
            if let Some((buffer, at)) = count {
                list.SetComputeRootConstantBufferView(2, buffer.GetGPUVirtualAddress() + at);
            }
            list.SetComputeRoot32BitConstants(0, words.len() as u32, words.as_ptr().cast(), 0);
            list.SetComputeRootDescriptorTable(1, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: gpu });
            list.Dispatch(groups[0], groups[1], 1);
            let barriers: Vec<_> = outputs()
                .map(|r| barrier(r, true))
                .chain(stamp_barriers(true))
                .collect();
            list.ResourceBarrier(&barriers);
        }
    }
}

pub(super) fn groups(extent: [u32; 2], group: u32) -> [u32; 2] {
    extent.map(|n| n.div_ceil(group))
}

pub(super) fn check_extent(extent: [u32; 2]) -> Result<(), &'static str> {
    if extent.contains(&0)
        || extent
            .iter()
            .any(|&n| n > D3D12_REQ_TEXTURE2D_U_OR_V_DIMENSION)
    {
        return Err("raw reflection extent is invalid");
    }
    Ok(())
}

pub(super) fn texture_desc(
    resource: &ID3D12Resource,
    extent: [u32; 2],
) -> Result<D3D12_RESOURCE_DESC, &'static str> {
    let desc = unsafe { resource.GetDesc() };
    if desc.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D
        || desc.DepthOrArraySize != 1
        || desc.SampleDesc.Count != 1
        || desc.Width < u64::from(extent[0])
        || desc.Height < extent[1]
    {
        return Err("raw reflection texture layout or extent is invalid");
    }
    Ok(desc)
}

pub(super) fn check_texture(
    resource: &ID3D12Resource,
    extent: [u32; 2],
    format: DXGI_FORMAT,
) -> Result<(), &'static str> {
    let desc = texture_desc(resource, extent)?;
    if desc.Format != format
        && !(desc.Format == DXGI_FORMAT_R32_TYPELESS && format == DXGI_FORMAT_R32_UINT)
    {
        return Err("raw reflection texture format is invalid");
    }
    Ok(())
}

pub(super) fn title_view(
    resource: &ID3D12Resource,
    extent: [u32; 2],
    desc: Option<D3D12_SHADER_RESOURCE_VIEW_DESC>,
) -> Result<ReadView<'_>, &'static str> {
    let resource_desc = texture_desc(resource, extent)?;
    if let Some(desc) = desc {
        if desc.ViewDimension != D3D12_SRV_DIMENSION_TEXTURE2D {
            return Err("raw reflection SRV must be a Texture2D");
        }
        let tex = unsafe { desc.Anonymous.Texture2D };
        if tex.MostDetailedMip != 0 || tex.PlaneSlice != 0 || tex.MipLevels == 0 {
            return Err("raw reflection SRV is not on mip zero and plane zero");
        }
        return Ok(ReadView::Texture(Some(resource), desc));
    }
    Ok(ReadView::texture(resource, resource_desc.Format))
}

pub(super) fn validate_slice(slice: &BufferSlice<'_>, required: u32) -> Result<(), &'static str> {
    let desc = unsafe { slice.resource.GetDesc() };
    let valid = desc.Dimension == D3D12_RESOURCE_DIMENSION_BUFFER
        && slice.size >= required
        && slice.size.is_multiple_of(4)
        && slice.offset.is_multiple_of(4)
        && slice
            .offset
            .checked_add(u64::from(slice.size))
            .is_some_and(|end| end <= desc.Width);
    if !valid {
        return Err("raw reflection constant buffer range is invalid");
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub(super) enum ReadView<'a> {
    Texture(Option<&'a ID3D12Resource>, D3D12_SHADER_RESOURCE_VIEW_DESC),
    Raw(Option<BufferSlice<'a>>),
    Stamp(&'a ID3D12Resource),
}

impl<'a> ReadView<'a> {
    pub(super) fn texture(resource: &'a ID3D12Resource, format: DXGI_FORMAT) -> Self {
        Self::optional_texture(Some(resource), format)
    }

    pub(super) fn optional_texture(
        resource: Option<&'a ID3D12Resource>,
        format: DXGI_FORMAT,
    ) -> Self {
        Self::Texture(
            resource,
            D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: format,
                ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_SRV {
                        MipLevels: 1,
                        ..Default::default()
                    },
                },
            },
        )
    }

    fn resource(&self) -> Option<&'a ID3D12Resource> {
        match self {
            Self::Texture(resource, _) => *resource,
            Self::Raw(slice) => slice.as_ref().map(|slice| slice.resource),
            Self::Stamp(resource) => Some(resource),
        }
    }

    unsafe fn write(&self, device: &ID3D12Device, at: D3D12_CPU_DESCRIPTOR_HANDLE) {
        match self {
            Self::Texture(resource, desc) => unsafe {
                device.CreateShaderResourceView(*resource, Some(desc), at)
            },
            Self::Raw(_) | Self::Stamp(_) => {
                let (first, count) = match self {
                    Self::Raw(Some(s)) => (s.offset / 4, s.size / 4),
                    Self::Stamp(resource) => (0, (unsafe { resource.GetDesc() }.Width / 4) as u32),
                    _ => (0, 1),
                };
                let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
                    Format: DXGI_FORMAT_R32_TYPELESS,
                    ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
                    Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                    Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                        Buffer: D3D12_BUFFER_SRV {
                            FirstElement: first,
                            NumElements: count,
                            Flags: D3D12_BUFFER_SRV_FLAG_RAW,
                            ..Default::default()
                        },
                    },
                };
                unsafe { device.CreateShaderResourceView(self.resource(), Some(&desc), at) };
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct WriteView<'a> {
    resource: Option<&'a ID3D12Resource>,
    format: DXGI_FORMAT,
    elements: Option<(u64, u32)>,
}

impl<'a> WriteView<'a> {
    pub(super) fn texture(
        resource: &'a ID3D12Resource,
        extent: [u32; 2],
        format: DXGI_FORMAT,
    ) -> Result<Self, &'static str> {
        check_texture(resource, extent, format)?;
        if !unsafe { resource.GetDesc() }
            .Flags
            .contains(D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS)
        {
            return Err("raw reflection texture does not support UAV access");
        }
        Ok(Self {
            resource: Some(resource),
            format,
            elements: None,
        })
    }

    pub(super) fn buffer(resource: &'a ID3D12Resource, first: u64, count: u32) -> Self {
        Self {
            resource: Some(resource),
            format: DXGI_FORMAT_R32_UINT,
            elements: Some((first, count)),
        }
    }

    unsafe fn write(&self, device: &ID3D12Device, at: D3D12_CPU_DESCRIPTOR_HANDLE) {
        let (dimension, view) = match self.elements {
            Some((first, elements)) => (
                D3D12_UAV_DIMENSION_BUFFER,
                D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Buffer: D3D12_BUFFER_UAV {
                        FirstElement: first,
                        NumElements: elements,
                        ..Default::default()
                    },
                },
            ),
            None => (
                D3D12_UAV_DIMENSION_TEXTURE2D,
                D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_UAV::default(),
                },
            ),
        };
        let desc = D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: self.format,
            ViewDimension: dimension,
            Anonymous: view,
        };
        unsafe {
            device.CreateUnorderedAccessView(
                self.resource,
                None::<&ID3D12Resource>,
                Some(&desc),
                at,
            )
        };
    }
}

pub(super) fn packed_outputs(
    targets: [PackedTarget<'_>; 2],
    extent: [u32; 2],
) -> Result<[WriteView<'_>; 2], &'static str> {
    if targets
        .iter()
        .any(|target| target.format != DXGI_FORMAT_R32_UINT)
    {
        return Err(
            "raw reflection color output host UAV format is unsupported (expected R32_UINT)",
        );
    }
    let [first, second] = targets;
    let second_view = if first.resource == second.resource {
        WriteView {
            resource: None,
            format: second.format,
            elements: None,
        }
    } else {
        WriteView::texture(second.resource, extent, second.format)?
    };
    Ok([
        WriteView::texture(first.resource, extent, first.format)?,
        second_view,
    ])
}

pub(crate) struct WordReadback {
    serial: u64,
    buffer: ID3D12Resource,
    groups: u32,
    submission: Arc<Mutex<Submission>>,
}

#[derive(Clone, Copy)]
pub(crate) struct WordCounts {
    pub serial: u64,
    pub sentinel: u32,
    pub canon_nan: u32,
}

enum Submission {
    Pending,
    Sent(QueueFence),
    Discarded,
}

struct PendingSubmission(Arc<Mutex<Submission>>);

impl PendingSubmission {
    fn submitted(self, fence: QueueFence) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Submission::Sent(fence);
    }
}

impl Drop for PendingSubmission {
    fn drop(&mut self) {
        let mut submission = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(*submission, Submission::Pending) {
            *submission = Submission::Discarded;
        }
    }
}

impl WordReadback {
    /// Copies the first words of a buffer passes write to into `readback`, to be polled once `list`
    /// was submitted.
    pub(super) fn copy(list: &HostList, source: &ID3D12Resource, readback: &ID3D12Resource, words: u32) -> Self {
        let (written, copied) = (D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE);
        // SAFETY: an open list, and buffers of at least as many words, which it keeps.
        unsafe {
            list.list.ResourceBarrier(&[crate::host::transition(source, written, copied)]);
            list.list.CopyBufferRegion(readback, 0, source, 0, u64::from(words) * 4);
            list.list.ResourceBarrier(&[crate::host::transition(source, copied, written)]);
        }
        list.keep(source);
        list.keep(readback);
        let submission = Arc::new(Mutex::new(Submission::Pending));
        let pending = PendingSubmission(submission.clone());
        list.after_signal(move |fence| pending.submitted(fence));
        Self { serial: 0, buffer: readback.clone(), groups: words, submission }
    }

    /// Returns this token's exact counts after the submitting queue completes.
    pub(crate) fn poll(&self) -> Result<Option<WordCounts>, &'static str> {
        let submitted = self.submission.lock().unwrap_or_else(|e| e.into_inner());
        match *submitted {
            Submission::Discarded => Err("raw reflection word-count list was discarded"),
            Submission::Sent(fence) if fence.is_complete() => {
                read_counts(&self.buffer, self.groups, self.serial).map(Some)
            }
            _ => Ok(None),
        }
    }

    /// As [`Self::poll`], the words as the card wrote them.
    pub(super) fn poll_raw(&self) -> Result<Option<Vec<u32>>, &'static str> {
        let submitted = self.submission.lock().unwrap_or_else(|e| e.into_inner());
        match *submitted {
            Submission::Discarded => Err("raw reflection word-count list was discarded"),
            Submission::Sent(fence) if fence.is_complete() => {
                read_rows(&self.buffer, self.groups, <[u32]>::to_vec).map(Some)
            }
            _ => Ok(None),
        }
    }
}

fn read_counts(
    buffer: &ID3D12Resource,
    groups: u32,
    serial: u64,
) -> Result<WordCounts, &'static str> {
    let (sentinel, canon_nan) = read_rows(buffer, groups, |rows| {
        rows.iter().fold((0, 0), |(sentinel, canon_nan), &row| {
            (sentinel + (row & 0xffff), canon_nan + (row >> 16))
        })
    })?;
    Ok(WordCounts {
        serial,
        sentinel,
        canon_nan,
    })
}

fn read_rows<T>(
    buffer: &ID3D12Resource,
    groups: u32,
    read: impl FnOnce(&[u32]) -> T,
) -> Result<T, &'static str> {
    let mut mapped = std::ptr::null_mut();
    let range = D3D12_RANGE {
        Begin: 0,
        End: groups as usize * 4,
    };
    unsafe { buffer.Map(0, Some(&range), Some(&mut mapped)) }
        .map_err(|_| "raw reflection word counts could not be mapped")?;
    if mapped.is_null() {
        unsafe { buffer.Unmap(0, Some(&D3D12_RANGE::default())) };
        return Err("raw reflection word count map returned no data");
    }
    let rows = unsafe { std::slice::from_raw_parts(mapped.cast::<u32>(), groups as usize) };
    let result = read(rows);
    unsafe { buffer.Unmap(0, Some(&D3D12_RANGE::default())) };
    Ok(result)
}

pub(super) struct WordBuffers {
    output: ID3D12Resource,
    readback: ID3D12Resource,
    count: u32,
}

impl WordBuffers {
    pub(super) fn new(device: &ID3D12Device, groups: [u32; 2]) -> Result<Self, &'static str> {
        let count = groups[0] * groups[1];
        let make = |heap, flags, state| {
            let heap = D3D12_HEAP_PROPERTIES {
                Type: heap,
                ..Default::default()
            };
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: u64::from(count) * 4,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                Flags: flags,
                ..Default::default()
            };
            let mut resource = None;
            unsafe {
                device.CreateCommittedResource(
                    &heap,
                    D3D12_HEAP_FLAG_NONE,
                    &desc,
                    state,
                    None,
                    &mut resource,
                )
            }
            .map_err(|_| "raw reflection word-count buffer creation failed")?;
            resource.ok_or("raw reflection word-count buffer creation returned no resource")
        };
        let output = make(
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        )?;
        let readback = make(
            D3D12_HEAP_TYPE_READBACK,
            D3D12_RESOURCE_FLAG_NONE,
            D3D12_RESOURCE_STATE_COPY_DEST,
        )?;
        Ok(Self {
            output,
            readback,
            count,
        })
    }

    pub(super) fn view(&self) -> WriteView<'_> {
        WriteView::buffer(&self.output, 0, self.count)
    }

    fn copy(&self, list: &ID3D12GraphicsCommandList) {
        unsafe {
            list.ResourceBarrier(&[crate::host::transition(
                &self.output,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            )]);
            list.CopyBufferRegion(
                &self.readback,
                0,
                &self.output,
                0,
                u64::from(self.count) * 4,
            );
        }
    }

    #[cfg(test)]
    pub(super) fn read_after(&self, f: &tests::Fixture) -> Vec<u32> {
        self.copy(&f.list);
        f.run();
        read_rows(&self.readback, self.count, <[u32]>::to_vec).unwrap()
    }

    pub(super) fn finish(self, list: &HostList, serial: u64) -> WordReadback {
        self.copy(&list.list);
        list.keep(&self.readback);
        let submission = Arc::new(Mutex::new(Submission::Pending));
        let pending = PendingSubmission(submission.clone());
        list.after_signal(move |fence| pending.submitted(fence));
        WordReadback {
            serial,
            buffer: self.readback,
            groups: self.count,
            submission,
        }
    }
}

fn uav_barrier(resource: &ID3D12Resource) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER {
                pResource: unsafe { std::mem::transmute_copy(resource) },
            }),
        },
    }
}

pub(super) const SOURCE: &str = r#"
#if defined(RR_ROUGH_MEAN) || defined(RR_DOTS)
#define RR_MEAN 1
#endif
cbuffer Set : register(b0) {
    uint flags;
    float cpu_in_scale;
    float cpu_out_scale;
    float cpu_s1_const;
    float cpu_s2_const;
    float cpu_spatial_taps;
#ifdef RR_BLEND_UNIT
    float unit_factor_blend;
#else
    uint win_radius;
#endif
    float max_rough_diff;
    float inv_rate;
    uint width;
    uint height;
    uint half_rays;
};
Texture2D<float4> samples : register(t0);
Texture2D<uint> rays : register(t1);
Texture2D<float4> material : register(t2);
Texture2D<float4> exposure : register(t3);
ByteAddressBuffer scales_buf : register(t4);
ByteAddressBuffer frame_buf : register(t5);
RWTexture2D<uint> lit : register(u0);
RWTexture2D<uint> second_lit : register(u1);
#ifdef RR_GLOW
RWTexture2D<float4> neighbourhood : register(u2);
#endif
#ifdef RR_COUNT_WORDS
RWBuffer<uint> word_counts : register(u2);
groupshared uint counts_by_row[16];
#endif

static const float3 LUMA = float3(0.2125, 0.7154, 0.0721);

groupshared float2 tile_yr[1024];
groupshared uint tile_n[1024];
#ifdef RR_MEAN
groupshared uint2 tile_rgb[1024];
#endif
groupshared float w2_tile[576];
#ifdef RR_DOTS
groupshared float lone_tile[576];
#endif
groupshared float w1m_tile[256];
groupshared uint tile_has_traced;
#ifdef RR_EVEN
groupshared uint tile_uneven;
groupshared uint tile_first;
groupshared float2 row_tile[384];
#endif

uint hash_u32(uint x) {
    x ^= x >> 16;
    x *= 0x7feb352du;
    x ^= x >> 15;
    x *= 0x846ca68bu;
    x ^= x >> 16;
    return x;
}

uint pack_n10(float3 n) {
    int3 q = int3(round(clamp(n, -1.0, 1.0) * 511.0));
    return (uint(q.x) & 1023u) | ((uint(q.y) & 1023u) << 10) | ((uint(q.z) & 1023u) << 20);
}

int3 unpack_n10(uint p) {
    return int3(int(p << 22) >> 22, int(p << 12) >> 22, int(p << 2) >> 22);
}

static const int NORMAL_DOT_MIN = 235009;
#ifdef RR_DOTS
// What a pixel among dots takes from around it. The rest is the glitter the floor has.
static const float DOTS_MOST = 0.85;
#endif
#ifdef RR_EVEN
// Two texels that are each this near to a third pass both tests on each other: a.b is
// (a.a + b.b - (a-b).(a-b)) / 2, quantised normals are at least 509 long, and so a.b is at
// least 509 * 509 - 2 * 11000 = 237081. Roughness has half its limit, less the rounding.
static const int NORMAL_NEAR = 11000;
static const float ROUGH_NEAR = 0.499;
#endif

#ifdef RR_BLEND_UNIT
float blend_factor(float factor) {
    return factor * (1.0 - unit_factor_blend) + unit_factor_blend;
}
#endif

void store_sample(uint2 p, float3 rgb) {
    rgb.r = (flags & 16u) != 0u ? rgb.r * tint_scale(flags) : rgb.r;
    uint word = pack_title_rgb9e5(rgb);
    lit[p] = word;
    if ((flags & 32u) != 0u) second_lit[p] = word;
}

[RootSignature(RS)]
[numthreads(16, 16, 1)]
void main(uint3 gid : SV_GroupID, uint3 gtid : SV_GroupThreadID, uint3 dtid : SV_DispatchThreadID) {
    RAW_GATE
    int2 dims = int2(width, height);
    int2 base = int2(gid.xy) * 16 - 8;

    float in_scale = (flags & 1u) != 0u ? asfloat(scales_buf.Load(0u)) : cpu_in_scale;
    float out_scale = (flags & 1u) != 0u ? asfloat(scales_buf.Load(4u)) : cpu_out_scale;
    float s1_const = (flags & 2u) != 0u ? asfloat(frame_buf.Load(0x190u)) : cpu_s1_const;
    float s2_const = (flags & 2u) != 0u ? asfloat(frame_buf.Load(0x90u)) : cpu_s2_const;
    float spatial_taps = (flags & 2u) != 0u ? asfloat(frame_buf.Load(0x74u)) : cpu_spatial_taps;

    float exp_v = exposure[uint2(0, 0)].r;
    bool valid_params = isfinite(exp_v) && exp_v > 0.0
        && isfinite(in_scale) && in_scale > 0.0
        && isfinite(out_scale) && out_scale > 0.0
        && isfinite(s1_const) && s1_const >= 0.0
        && isfinite(s2_const) && s2_const > 0.0;
    valid_params = valid_params && isfinite(in_scale * out_scale)
        && isfinite(s1_const * in_scale * exp_v) && isfinite(s2_const * in_scale * exp_v);
    float s1 = valid_params ? max(s1_const * in_scale * exp_v, 0.0) : 0.0;
    float s2 = valid_params ? max(s2_const * in_scale * exp_v, 0.0) : 0.0;
    // The title weighs bright rays down twice: among the rays a pixel is lent, then over time. Where
    // they were lent already only the second is left.
    float first = (flags & 128u) != 0u ? 0.0 : s1;
    float out_mul = valid_params ? (in_scale * out_scale) : 1.0;
    uint group_size = (isfinite(spatial_taps) && spatial_taps >= 1.0)
        ? (1u + min(uint(round(min(spatial_taps, 24.0))), 24u))
        : 3u;

    uint tid = gtid.y * 16u + gtid.x;
#ifdef RR_COUNT_WORDS
    if (gtid.x == 0u) counts_by_row[gtid.y] = 0u;
#endif
    if (tid == 0u) {
        tile_has_traced = 0u;
#ifdef RR_EVEN
        tile_uneven = 0u;
        tile_first = 0xffffffffu;
#endif
    }
    GroupMemoryBarrierWithGroupSync();

    uint own_word = 0xffffffffu;
    bool own_inside = all(dtid.xy < uint2(width, height));
    float3 own_rgb = own_inside ? samples[dtid.xy].rgb : 0.0;
    [unroll]
    for (uint oy = 0; oy < 32; oy += 16) {
        [unroll]
        for (uint ox = 0; ox < 32; ox += 16) {
            uint lx = (gtid.x + 8u + ox) & 31u;
            uint ly = (gtid.y + 8u + oy) & 31u;
            int2 coord = base + int2(lx, ly);
            bool inside = coord.x >= 0 && coord.y >= 0 && coord.x < dims.x && coord.y < dims.y;
            float2 yr = float2(0.0, -1.0);
            uint npack = 0u;
            if (inside) {
                uint word = rays[half_rays ? (uint2(coord) >> 1) : uint2(coord)];
                if (ox == 0u && oy == 0u) {
                    own_word = word;
                }
                if (word != 0xffffffffu && (word & 0x20000000u) == 0u) {
                    float4 mat = material[uint2(coord)];
                    if (isfinite(mat.a) && mat.a >= 0.0 && mat.a <= 1.0) {
                        bool own = ox == 0u && oy == 0u;
                        float3 c = own ? own_rgb : samples[uint2(coord)].rgb;
                        c = isfinite(c) ? max(c, 0.0) : 0.0;
                        if (own) {
#ifdef RR_EVEN
                            InterlockedMin(tile_first, ly * 32u + lx);
#else
                            InterlockedOr(tile_has_traced, 1u);
#endif
                        }
                        uint3 b = uint3(saturate(mat.rgb) * 255.0 + 0.5);
                        yr = float2(dot(c, LUMA), mat.a);
#ifdef RR_MEAN
                        // The input is R11G11B10_FLOAT. Half precision represents
                        // every finite channel exactly. Only valid taps read this.
                        tile_rgb[ly * 32u + lx] = uint2(f32tof16(c.r) | (f32tof16(c.g) << 16), f32tof16(c.b));
#endif
                        npack = pack_n10(decode_normal(b.r | (b.g << 8) | (b.b << 16)));
                    }
                }
            }
            tile_yr[ly * 32u + lx] = yr;
            tile_n[ly * 32u + lx] = npack;
        }
    }
#ifdef RR_COUNT_WORDS
    if (own_inside && (half_rays == 0u || all((dtid.xy & 1u) == 0u))) {
        uint subtotal = uint(own_word == 0xffffffffu)
            | (uint((own_word & 0x7fffffffu) == 0x7fc00000u) << 16u);
        if (subtotal != 0u) InterlockedAdd(counts_by_row[gtid.y], subtotal);
    }
#endif
    GroupMemoryBarrierWithGroupSync();
#ifdef RR_COUNT_WORDS
    if (tid == 0u) {
        uint subtotal = 0u;
        [unroll]
        for (uint row = 0u; row < 16u; ++row) subtotal += counts_by_row[row];
        word_counts[gid.y * ((width + 15u) / 16u) + gid.x] = subtotal;
    }
#endif

    bool filled = own_word != 0xffffffffu && (own_word & 0x20000000u) != 0u;
    bool valid_roughness = tile_yr[(gtid.y + 8u) * 32u + gtid.x + 8u].y >= 0.0;
    float rate_scale = ray_rate(own_word, flags, inv_rate);
    bool force_unit_factor = (flags & 64u) != 0u;
#ifdef RR_EVEN
    bool has_traced = tile_first != 0xffffffffu;
#else
    bool has_traced = tile_has_traced != 0u;
#endif
    if (!has_traced || !valid_params || force_unit_factor) {
        if (own_inside) {
#ifdef RR_GLOW
            neighbourhood[dtid.xy] = float4(0, 0, 0, -1);
#endif
            float scale = !valid_params && valid_roughness && !force_unit_factor ? rate_scale : 1.0;
            float3 raw = own_rgb;
            if (scale != 1.0) {
#ifdef RR_BLEND_UNIT
                scale = blend_factor(scale);
#endif
                raw = (isfinite(raw) ? max(raw, 0.0) : 0.0) * scale;
            }
            store_sample(dtid.xy, filled ? 0.0 : raw);
        }
        return;
    }

#ifdef RR_EVEN
    // Whether every texel the group reads is near the first it traced: then no pair of them
    // fails a test, and the second stage needs none.
    {
        uint first = tile_first;
        float ref_r = tile_yr[first].y;
        int3 ref_n = unpack_n10(tile_n[first]);
        bool uneven = false;
        [unroll]
        for (uint quarter = 0u; quarter < 4u; ++quarter) {
            uint at = quarter * 256u + tid;
            float r = tile_yr[at].y;
            int3 d = unpack_n10(tile_n[at]) - ref_n;
            uneven = uneven || (r >= 0.0 && (abs(r - ref_r) > ROUGH_NEAR * max_rough_diff || dot(d, d) > NORMAL_NEAR));
        }
        if (uneven) tile_uneven = 1u;
    }
#endif

    for (uint idx = tid; idx < 576u; idx += 256u) {
        uint wy = idx / 24u;
        uint wx = idx - wy * 24u;
        uint lx = wx + 4u;
        uint ly = wy + 4u;
        float2 yr0 = tile_yr[ly * 32u + lx];
        if (yr0.y < 0.0) {
            w2_tile[wy * 24u + wx] = -1.0;
#ifdef RR_DOTS
            lone_tile[wy * 24u + wx] = 0.0;
#endif
            continue;
        }
        float y0 = yr0.x;
        float r0 = yr0.y;
        int3 n0 = unpack_n10(tile_n[ly * 32u + lx]);
        float w1_0 = 1.0 / (1.0 + first * y0);
        float sum_wy = w1_0 * y0;
        float sum_w1 = w1_0;
        uint cnt = 1u;

#ifdef RR_DOTS
        // What the pixel has over the second brightest of the eight beside it, weighed as below so
        // that one very bright ray does not speak for all. A pixel of a lamp's mirror image, of an
        // edge or of a line has two as bright beside it. Pixels of a half sized grid share a ray.
        {
            int beside = half_rays ? 2 : 1;
            float2 most = 0.0;
            uint seen = 0u;
            [unroll]
            for (uint around = 0u; around < 9u; ++around) {
                if (around == 4u)
                    continue;
                float2 next = tile_yr[uint(int(ly) + (int(around / 3u) - 1) * beside) * 32u + uint(int(lx) + (int(around % 3u) - 1) * beside)];
                if (next.y < 0.0 || abs(next.y - r0) > max_rough_diff)
                    continue;
                most = next.x > most.x ? float2(next.x, most.x) : float2(most.x, max(most.y, next.x));
                seen += 1u;
            }
            lone_tile[wy * 24u + wx] = seen >= 6u ? max(y0 / (1.0 + s1 * y0) - most.y / (1.0 + s1 * most.y), 0.0) : 0.0;
        }
#endif

        int2 gpos = base + int2(lx, ly);
        uint h0 = hash_u32(uint(gpos.x) * 1973u ^ uint(gpos.y) * 9277u ^ 17u);
        uint start = h0 % 81u;
        uint stride = 11u + 3u * ((h0 >> 8) & 15u);

#ifdef RR_EVEN
        // The same places in the same order, without a division: the stride is below 81.
        uint next = start;
        for (uint step = 0u; step < 81u && cnt < group_size; ++step) {
            uint k = next;
            next += stride;
            next = next >= 81u ? next - 81u : next;
#else
        for (uint step = 0u; step < 81u && cnt < group_size; ++step) {
            uint k = (start + step * stride) % 81u;
#endif
            if (k == 40u)
                continue;
            int dy = int(k / 9u) - 4;
            int dx = int(k % 9u) - 4;
            uint nx = uint(int(lx) + dx);
            uint ny = uint(int(ly) + dy);
            float2 yrn = tile_yr[ny * 32u + nx];
            if (yrn.y < 0.0 || abs(yrn.y - r0) > max_rough_diff)
                continue;
            if (dot(unpack_n10(tile_n[ny * 32u + nx]), n0) < NORMAL_DOT_MIN)
                continue;
            float w1n = 1.0 / (1.0 + first * yrn.x);
            sum_wy += w1n * yrn.x;
            sum_w1 += w1n;
            cnt += 1u;
        }
        float a = sum_wy / sum_w1;
        w2_tile[wy * 24u + wx] = 1.0 / (1.0 + s2 * a);
        if (wx >= 4u && wx < 20u && wy >= 4u && wy < 20u) {
            w1m_tile[(wy - 4u) * 16u + (wx - 4u)] = sum_w1 / float(cnt);
        }
    }
    GroupMemoryBarrierWithGroupSync();
#ifdef RR_EVEN
    // An even group: the window's sum in two halves, first along the rows.
    if (tile_uneven == 0u) {
        for (uint cell = tid; cell < 384u; cell += 256u) {
            uint from = (cell / 16u) * 24u + (cell & 15u);
            float2 sum = 0.0;
            [unroll]
            for (uint i = 0u; i < 9u; ++i) {
                float w2n = w2_tile[from + i];
                sum += w2n > 0.0 ? float2(w2n, 1.0) : 0.0;
            }
            row_tile[cell] = sum;
        }
    }
    GroupMemoryBarrierWithGroupSync();
#endif

    if (dtid.x >= width || dtid.y >= height)
        return;
    uint lx = gtid.x + 8u;
    uint ly = gtid.y + 8u;
    uint wx = gtid.x + 4u;
    uint wy = gtid.y + 4u;
    float2 yr0 = tile_yr[ly * 32u + lx];
    if (!valid_roughness) {
#ifdef RR_GLOW
        neighbourhood[dtid.xy] = float4(0, 0, 0, -1);
#endif
        store_sample(dtid.xy, filled ? 0.0 : own_rgb);
        return;
    }

    float y0 = yr0.x;
    float r0 = yr0.y;
    int3 n0 = unpack_n10(tile_n[ly * 32u + lx]);
#ifdef RR_BLEND_UNIT
    int wr = 4;
#else
    int wr = int(min(win_radius, 4u));
#endif
    float sum_w2 = 0.0;
    float cnt_w2 = 0.0;
#ifdef RR_ROUGH_MEAN
    float wide = smoothstep(0.35, 0.60, r0);
#endif
#ifdef RR_DOTS
    // A mirror keeps its own rays.
    float wide = DOTS_MOST * smoothstep(0.08, 0.20, r0);
    float2 dots = 0.0;
#endif
#ifdef RR_MEAN
    float4 mean = 0.0;
#endif
#ifdef RR_EVEN
    if (tile_uneven == 0u && wr == 4) {
        float2 sum = 0.0;
        [unroll]
        for (uint i = 0u; i < 9u; ++i) sum += row_tile[tid + i * 16u];
        sum_w2 = sum.x;
        cnt_w2 = sum.y;
        wr = -1;
    }
#endif
    for (int dy = -wr; dy <= wr; ++dy) {
        for (int dx = -wr; dx <= wr; ++dx) {
            float w2n = w2_tile[(uint(int(wy) + dy)) * 24u + (uint(int(wx) + dx))];
            if (w2n <= 0.0)
                continue;
            uint nx = uint(int(lx) + dx);
            uint ny = uint(int(ly) + dy);
            if (abs(tile_yr[ny * 32u + nx].y - r0) > max_rough_diff)
                continue;
            if (dot(unpack_n10(tile_n[ny * 32u + nx]), n0) < NORMAL_DOT_MIN)
                continue;
            sum_w2 += w2n;
            cnt_w2 += 1.0;
#ifdef RR_DOTS
            float lit = tile_yr[ny * 32u + nx].x;
            dots += float2(lone_tile[(uint(int(wy) + dy)) * 24u + (uint(int(wx) + dx))], lit / (1.0 + s1 * lit));
#endif
#ifdef RR_MEAN
            if (wide > 0.0) {
                uint2 c = tile_rgb[ny * 32u + nx];
                float4 tap = float4(f16tof32(c.x), f16tof32(c.x >> 16), f16tof32(c.y), 1.0);
#ifdef RR_GLOW
                mean += tap;
#else
                mean += tap / (1.0 + s1 * tile_yr[ny * 32u + nx].x);
#endif
            }
#endif
        }
    }
    float w1_0 = 1.0 / (1.0 + first * y0);
    float w1_m = w1m_tile[gtid.y * 16u + gtid.x];
    float w2_0 = w2_tile[wy * 24u + wx];
    float w2_m = cnt_w2 > 0.0 ? (sum_w2 / cnt_w2) : w2_0;
    float factor = (w1_0 / w1_m) * (w2_0 / w2_m) * out_mul * rate_scale;
#ifdef RR_BLEND_UNIT
    factor = blend_factor(factor);
#endif
    float3 weighted = isfinite(own_rgb) ? max(own_rgb, 0.0) : 0.0;
    float3 result = weighted * factor;
#ifdef RR_DOTS
    // How much of the light around is in lone pixels.
    float share = dots.y > 0.0 ? smoothstep(0.04, 0.16, dots.x / dots.y) : 0.0;
#ifdef RR_GLOW
    // Keep scene light independent of the exposure and ray rate used to show this frame.
    neighbourhood[dtid.xy] = mean.a > 0.0 ? float4(mean.rgb / mean.a, share) : float4(0, 0, 0, -1);
#else
    wide *= share;
#endif
#endif
#if defined(RR_MEAN) && !defined(RR_GLOW)
    if (wide > 0.0 && mean.a > 0.0 && sum_w2 > 0.0) {
        float3 m = mean.rgb / mean.a;
        // Reconstruct the second-stage weighted luminance using
        // s2 * A * w2(A) = 1 - w2(A). Avoid cancellation near black.
        float y = s2 * dot(m, LUMA);
        if (y > 0.001)
            m *= (cnt_w2 - sum_w2) / (sum_w2 * y);
        m *= out_mul * rate_scale;
#ifdef RR_BLEND_UNIT
        m = lerp(m, weighted, unit_factor_blend);
#endif
        result = lerp(result, m, wide);
    }
#endif
    store_sample(dtid.xy, result);
}
"#;

#[cfg(test)]
#[path = "floor_tests.rs"]
mod floor_tests;

#[cfg(test)]
pub(super) mod tests {
    use std::time::{Duration, Instant};

    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
    use windows::core::Interface;

    use super::*;

    pub(in super::super) const READ: D3D12_RESOURCE_STATES =
        D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;

    pub(in super::super) struct Fixture {
        pub device: ID3D12Device,
        pub list: ID3D12GraphicsCommandList,
        queue: ID3D12CommandQueue,
        _allocator: ID3D12CommandAllocator,
        ring: Arc<DescriptorRing>,
        slots: Vec<DescriptorSlot>,
        uploads: Vec<ID3D12Resource>,
    }

    pub(in super::super) struct Readback {
        resource: ID3D12Resource,
        size: [u32; 2],
        bpp: usize,
    }

    pub(in super::super) fn packed(resource: &ID3D12Resource) -> PackedTarget<'_> {
        PackedTarget {
            resource,
            format: DXGI_FORMAT_R32_UINT,
        }
    }

    pub(in super::super) fn bytes_u32(words: impl IntoIterator<Item = u32>) -> Vec<u8> {
        words.into_iter().flat_map(u32::to_le_bytes).collect()
    }

    pub(in super::super) fn bytes_u16(words: impl IntoIterator<Item = u16>) -> Vec<u8> {
        words.into_iter().flat_map(u16::to_le_bytes).collect()
    }

    impl Fixture {
        pub fn new() -> Self {
            let mut device = None;
            unsafe { D3D12CreateDevice(None, D3D_FEATURE_LEVEL_11_0, &mut device).unwrap() };
            Self::on_device(device.unwrap())
        }

        pub fn on_device(device: ID3D12Device) -> Self {
            let desc = D3D12_COMMAND_QUEUE_DESC {
                Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                ..Default::default()
            };
            let queue = unsafe { device.CreateCommandQueue(&desc).unwrap() };
            let allocator: ID3D12CommandAllocator = unsafe {
                device
                    .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
                    .unwrap()
            };
            let list = unsafe {
                device
                    .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)
                    .unwrap()
            };
            let ring = DescriptorRing::new(&device).unwrap();
            Self {
                device,
                list,
                queue,
                _allocator: allocator,
                ring,
                slots: Vec::new(),
                uploads: Vec::new(),
            }
        }

        pub(in super::super) fn pass(
            &self,
            root: &str,
            helpers: &str,
            source: &str,
        ) -> ComputePass {
            ComputePass::new(&self.device, self.ring.clone(), root, helpers, source)
                .expect("raw RR PSO")
        }

        fn resource(
            &self,
            desc: D3D12_RESOURCE_DESC,
            heap: D3D12_HEAP_TYPE,
            state: D3D12_RESOURCE_STATES,
        ) -> ID3D12Resource {
            let heap = D3D12_HEAP_PROPERTIES {
                Type: heap,
                ..Default::default()
            };
            let mut res = None;
            unsafe {
                self.device
                    .CreateCommittedResource(
                        &heap,
                        D3D12_HEAP_FLAG_NONE,
                        &desc,
                        state,
                        None,
                        &mut res,
                    )
                    .unwrap()
            };
            res.unwrap()
        }

        fn buffer(
            &self,
            heap: D3D12_HEAP_TYPE,
            bytes: u64,
            state: D3D12_RESOURCE_STATES,
        ) -> ID3D12Resource {
            self.resource(
                D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                    Width: bytes,
                    Height: 1,
                    DepthOrArraySize: 1,
                    MipLevels: 1,
                    Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    ..Default::default()
                },
                heap,
                state,
            )
        }

        pub fn texture(
            &mut self,
            size: [u32; 2],
            format: DXGI_FORMAT,
            bpp: usize,
            data: &[u8],
            state: D3D12_RESOURCE_STATES,
            writable: bool,
        ) -> ID3D12Resource {
            let flags = if writable {
                D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS
            } else {
                D3D12_RESOURCE_FLAG_NONE
            };
            let texture = self.resource(
                D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                    Width: u64::from(size[0]),
                    Height: size[1],
                    DepthOrArraySize: 1,
                    MipLevels: 1,
                    Format: format,
                    Flags: flags,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    ..Default::default()
                },
                D3D12_HEAP_TYPE_DEFAULT,
                D3D12_RESOURCE_STATE_COPY_DEST,
            );
            let row = size[0] as usize * bpp;
            let pitch = row.next_multiple_of(256);
            let buffer = self.buffer(
                D3D12_HEAP_TYPE_UPLOAD,
                (pitch * size[1] as usize) as u64,
                D3D12_RESOURCE_STATE_GENERIC_READ,
            );
            assert_eq!(data.len(), row * size[1] as usize);
            unsafe {
                let mut ptr = std::ptr::null_mut();
                buffer.Map(0, None, Some(&mut ptr)).unwrap();
                for y in 0..size[1] as usize {
                    std::ptr::copy_nonoverlapping(
                        data.as_ptr().add(y * row),
                        ptr.cast::<u8>().add(y * pitch),
                        row,
                    );
                }
                buffer.Unmap(0, None);
                self.list.CopyTextureRegion(
                    &subresource(&texture),
                    0,
                    0,
                    0,
                    &footprint(&buffer, size, format, pitch),
                    None,
                );
                self.list.ResourceBarrier(&[crate::host::transition(
                    &texture,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    state,
                )]);
            }
            self.uploads.push(buffer);
            // (A test may drop it before the list has run.)
            self.uploads.push(texture.clone());
            texture
        }

        /// A buffer with `data`, which any pass may read.
        pub(in super::super) fn upload(&mut self, data: &[u8]) -> ID3D12Resource {
            let buffer = self.buffer(D3D12_HEAP_TYPE_UPLOAD, data.len() as u64, D3D12_RESOURCE_STATE_GENERIC_READ);
            unsafe {
                let mut ptr = std::ptr::null_mut();
                buffer.Map(0, None, Some(&mut ptr)).unwrap();
                std::ptr::copy_nonoverlapping(data.as_ptr(), ptr.cast::<u8>(), data.len());
                buffer.Unmap(0, None);
            }
            self.uploads.push(buffer.clone());
            buffer
        }

        pub(in super::super) fn readback_buffer(&self, bytes: u64) -> ID3D12Resource {
            self.buffer(D3D12_HEAP_TYPE_READBACK, bytes, D3D12_RESOURCE_STATE_COPY_DEST)
        }

        pub(in super::super) fn ticks_a_second(&self) -> u64 {
            unsafe { self.queue.GetTimestampFrequency().unwrap() }
        }

        pub(in super::super) fn dispatch(
            &mut self,
            pass: &ComputePass,
            reads: &[ReadView<'_>],
            writes: &[WriteView<'_>],
            words: &[u32],
            groups: [u32; 2],
            state: OutputState,
        ) {
            self.slots.push(
                pass.record_on(&self.list, reads, writes, words, groups, state)
                    .unwrap(),
            );
        }

        pub fn read(
            &self,
            texture: &ID3D12Resource,
            bpp: usize,
            state: D3D12_RESOURCE_STATES,
        ) -> Readback {
            let desc = unsafe { texture.GetDesc() };
            let size = [desc.Width as u32, desc.Height];
            let pitch = (size[0] as usize * bpp).next_multiple_of(256);
            let resource = self.buffer(
                D3D12_HEAP_TYPE_READBACK,
                (pitch * size[1] as usize) as u64,
                D3D12_RESOURCE_STATE_COPY_DEST,
            );
            let copy = D3D12_RESOURCE_STATE_COPY_SOURCE;
            unsafe {
                self.list
                    .ResourceBarrier(&[crate::host::transition(texture, state, copy)]);
                self.list.CopyTextureRegion(
                    &footprint(&resource, size, desc.Format, pitch),
                    0,
                    0,
                    0,
                    &subresource(texture),
                    None,
                );
                self.list
                    .ResourceBarrier(&[crate::host::transition(texture, copy, state)]);
            }
            Readback {
                resource,
                size,
                bpp,
            }
        }

        pub fn run(&self) {
            self.run_lists(&[&self.list]);
        }

        pub fn run_lists(&self, lists: &[&ID3D12GraphicsCommandList]) {
            unsafe {
                for list in lists {
                    list.Close().unwrap();
                    self.queue
                        .ExecuteCommandLists(&[Some(list.cast().unwrap())]);
                }
                let fence: ID3D12Fence = self.device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
                self.queue.Signal(&fence, 1).unwrap();
                let deadline = Instant::now() + Duration::from_secs(5);
                while fence.GetCompletedValue() == 0 {
                    assert!(Instant::now() < deadline, "raw RR test GPU fence timed out");
                    std::thread::yield_now();
                }
                self.device.GetDeviceRemovedReason().unwrap();
            }
        }
    }

    fn footprint(
        buffer: &ID3D12Resource,
        size: [u32; 2],
        format: DXGI_FORMAT,
        pitch: usize,
    ) -> D3D12_TEXTURE_COPY_LOCATION {
        D3D12_TEXTURE_COPY_LOCATION {
            pResource: unsafe { std::mem::transmute_copy(buffer) },
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: 0,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                        Format: format,
                        Width: size[0],
                        Height: size[1],
                        Depth: 1,
                        RowPitch: pitch as u32,
                    },
                },
            },
        }
    }

    fn subresource(texture: &ID3D12Resource) -> D3D12_TEXTURE_COPY_LOCATION {
        D3D12_TEXTURE_COPY_LOCATION {
            pResource: unsafe { std::mem::transmute_copy(texture) },
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: 0,
            },
        }
    }

    impl Readback {
        pub(in super::super) fn bytes(&self) -> Vec<u8> {
            let row = self.size[0] as usize * self.bpp;
            let pitch = row.next_multiple_of(256);
            let mut result = Vec::with_capacity(row * self.size[1] as usize);
            unsafe {
                let mut ptr = std::ptr::null_mut();
                self.resource.Map(0, None, Some(&mut ptr)).unwrap();
                for y in 0..self.size[1] as usize {
                    result.extend_from_slice(std::slice::from_raw_parts(
                        ptr.cast::<u8>().add(y * pitch),
                        row,
                    ));
                }
                self.resource.Unmap(0, None);
            }
            result
        }

        pub fn u32_words(&self) -> Vec<u32> {
            self.bytes()
                .chunks_exact(4)
                .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
                .collect()
        }

        pub fn u16_words(&self) -> Vec<u16> {
            self.bytes()
                .chunks_exact(2)
                .map(|b| u16::from_le_bytes(b.try_into().unwrap()))
                .collect()
        }
    }

    pub(in super::super) fn r11g11b10_power(exponent: u32) -> u32 {
        ((exponent + 15) << 6) | ((exponent + 15) << 17) | ((exponent + 15) << 27)
    }

    pub(in super::super) struct EnergyTextures {
        samples: ID3D12Resource,
        rays: ID3D12Resource,
        material: ID3D12Resource,
        exposure: ID3D12Resource,
        pub(in super::super) targets: [ID3D12Resource; 2],
        extent: [u32; 2],
    }

    const SENTINEL: u32 = 0xdeadbeef;
    const UAV: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;

    impl EnergyTextures {
        fn make(f: &mut Fixture, exponents: &[u32], rays: &[u32], roughness: &[f32]) -> Self {
            let samples = exponents.iter().copied().map(r11g11b10_power).collect::<Vec<_>>();
            Self::grid(f, [samples.len() as u32, 1], &samples, rays, roughness)
        }

        pub(in super::super) fn grid(
            f: &mut Fixture,
            extent: [u32; 2],
            colors: &[u32],
            rays: &[u32],
            roughness: &[f32],
        ) -> Self {
            assert_eq!(colors.len(), (extent[0] * extent[1]) as usize);
            assert_eq!(colors.len(), rays.len());
            assert_eq!(colors.len(), roughness.len());
            let samples = f.texture(
                extent,
                DXGI_FORMAT_R11G11B10_FLOAT,
                4,
                &bytes_u32(colors.iter().copied()),
                READ,
                false,
            );
            let ray_texture = f.texture(
                extent,
                DXGI_FORMAT_R32_UINT,
                4,
                &bytes_u32(rays.iter().copied()),
                READ,
                false,
            );
            let material =
                f.texture(
                    extent,
                    DXGI_FORMAT_R32G32B32A32_FLOAT,
                    16,
                    &bytes_u32(roughness.iter().flat_map(|&r| {
                        [1.0f32, 251.0 / 255.0, 127.0 / 255.0, r].map(f32::to_bits)
                    })),
                    READ,
                    false,
                );
            let exposure = f.texture(
                [1, 1],
                DXGI_FORMAT_R32_FLOAT,
                4,
                &1.0f32.to_le_bytes(),
                READ,
                false,
            );
            let targets = std::array::from_fn(|_| {
                f.texture(
                    extent,
                    DXGI_FORMAT_R32_UINT,
                    4,
                    &bytes_u32(std::iter::repeat_n(SENTINEL, colors.len())),
                    UAV,
                    true,
                )
            });
            Self {
                samples,
                rays: ray_texture,
                material,
                exposure,
                targets,
                extent,
            }
        }

        fn dispatch(
            &self,
            f: &mut Fixture,
            pass: &ComputePass,
            frame: [f32; 3],
            force_unit_factor: f32,
        ) {
            self.dispatch_with(
                f,
                pass,
                Params {
                    scales: Constants::Cpu([1.0, 1.0]),
                    frame: Constants::Cpu(frame),
                    keep_mask: 0x444,
                    force_unit_factor,
                    tint: 1.0,
                },
            );
        }

        pub(in super::super) fn inputs(&self) -> Inputs<'_> {
            Inputs {
                samples: &self.samples,
                shared: false,
                rays: &self.rays,
                ray_grid: self.extent,
                material: &self.material,
                material_srv: None,
                exposure: &self.exposure,
                exposure_srv: None,
            }
        }

        fn dispatch_with(&self, f: &mut Fixture, pass: &ComputePass, params: Params<'_>) {
            let target_views = self.targets.each_ref().map(packed);
            let (reads, writes, words) =
                bindings(self.inputs(), target_views, self.extent, params).unwrap();
            f.dispatch(
                pass,
                &reads,
                &writes,
                &words,
                groups(self.extent, 16),
                OutputState::Uav,
            );
        }

        fn read(&self, f: &Fixture) -> [Readback; 2] {
            self.targets.each_ref().map(|target| f.read(target, 4, UAV))
        }
    }

    pub(in super::super) fn red(word: u32) -> f32 {
        (word & 0x1ff) as f32 * 2.0f32.powi((word >> 27) as i32 - 24)
    }

    fn shuffle(mut x: u32) -> u32 {
        x = (x ^ (x >> 16)).wrapping_mul(0x7feb352d);
        x = (x ^ (x >> 15)).wrapping_mul(0x846ca68b);
        x ^ (x >> 16)
    }

    fn two_stage(values: &[f32], s1: f32, s2: f32, samples: usize) -> Vec<f32> {
        let w1 = |x: f32| 1.0 / (1.0 + s1 * x);
        let mut mean_w1 = Vec::new();
        let mut w2 = Vec::new();
        for (x, &center) in values.iter().enumerate() {
            let seed = shuffle((x as u32 * 1973) ^ 17);
            let start = seed % 81;
            let stride = 11 + 3 * ((seed >> 8) & 15);
            let neighbors = (0..81)
                .map(|step| (start + step * stride) % 81)
                .filter(|&tap| (36..45).contains(&tap) && tap != 40)
                .filter_map(|tap| values.get((x as isize + tap as isize - 40) as usize))
                .copied()
                .take(samples - 1);
            let window: Vec<_> = std::iter::once(center).chain(neighbors).collect();
            let total_w1: f32 = window.iter().map(|&y| w1(y)).sum();
            let weighted = window.iter().map(|&y| y * w1(y)).sum::<f32>() / total_w1;
            mean_w1.push(total_w1 / window.len() as f32);
            w2.push(1.0 / (1.0 + s2 * weighted));
        }
        values
            .iter()
            .enumerate()
            .map(|(x, &luma)| {
                let window = &w2[x.saturating_sub(4)..(x + 5).min(w2.len())];
                let mean_w2 = window.iter().sum::<f32>() / window.len() as f32;
                luma * (w1(luma) / mean_w1[x]) * (w2[x] / mean_w2)
            })
            .collect()
    }

    /// What the pass costs the card at the owner's render size: `--ignored --nocapture`.
    #[test]
    #[ignore = "a timing, not a check"]
    fn rrraw_energy_time_at_720p() {
        let mut f = Fixture::new();
        let [long, even, dots] = ["", EVEN, DOTS].map(|how| f.pass(ROOT, &format!("{how}{PACKING}"), SOURCE));
        let size = [1280u32, 720];
        let n = (size[0] * size[1]) as usize;
        let seed = |i: usize| shuffle(i as u32 + 1);
        for (what, traced, pass) in [("every pixel traced", 100), ("half", 50), ("one tile in eight", 0)]
            .into_iter().flat_map(|(what, traced)| [("the long way", &long), ("the short way", &even), ("with dots spread", &dots)]
                .map(|(way, pass)| (format!("{what}, {way}"), traced, pass)))
        {
            let on = |i: usize| match traced {
                0 => (i % 1280 / 16 + i / 1280 / 16) % 8 == 0,
                share => seed(i) % 100 < share,
            };
            let colors: Vec<_> = (0..n).map(|i| r11g11b10_power(seed(i) % 5)).collect();
            let rays: Vec<_> = (0..n).map(|i| if on(i) { 0x0040_0000 } else { u32::MAX }).collect();
            let rough: Vec<_> = (0..n).map(|i| 0.05 + (i % 1280 / 64) as f32 * 0.01).collect();
            let t = EnergyTextures::grid(&mut f, size, &colors, &rays, &rough);
            let mut heap: Option<ID3D12QueryHeap> = None;
            let desc = D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 64, NodeMask: 0 };
            unsafe { f.device.CreateQueryHeap(&desc, &mut heap).unwrap() };
            let heap = heap.unwrap();
            let out = f.buffer(D3D12_HEAP_TYPE_READBACK, 512, D3D12_RESOURCE_STATE_COPY_DEST);
            for k in 0..32 {
                unsafe { f.list.EndQuery(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 2 * k) };
                t.dispatch(&mut f, pass, [1.0, 1.0, 0.0], 0.0);
                unsafe {
                    f.list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER {
                        Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
                        ..Default::default()
                    }]);
                    f.list.EndQuery(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 2 * k + 1);
                }
            }
            unsafe { f.list.ResolveQueryData(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 0, 64, &out, 0) };
            f.run();
            let mut ms: Vec<f64> = unsafe {
                let mut at = std::ptr::null_mut();
                out.Map(0, None, Some(&mut at)).unwrap();
                let ticks = std::slice::from_raw_parts(at.cast::<u64>(), 64);
                let rate = f.queue.GetTimestampFrequency().unwrap() as f64;
                ticks.chunks(2).map(|t| (t[1] - t[0]) as f64 / rate * 1e3).collect()
            };
            ms.sort_by(f64::total_cmp);
            println!("{what}: median {:.3} ms, least {:.3} ms", ms[16], ms[0]);
            f.slots.clear();
            unsafe {
                f._allocator.Reset().unwrap();
                f.list.Reset(&f._allocator, None).unwrap();
            }
        }
    }

    /// The short way gives what the long one does, to the last step of the packed colour, on
    /// flat ground, on edges, on roughness that changes, and with rays missing.
    #[test]
    fn rrraw_energy_short_way_matches_the_long_one() {
        let mut f = Fixture::new();
        let [long, even] = [f.pass(ROOT, PACKING, SOURCE), f.pass(ROOT, &format!("{EVEN}{PACKING}"), SOURCE)];
        let size = [160u32, 96];
        let n = (size[0] * size[1]) as usize;
        let seed = |i: usize| shuffle(i as u32 + 1);
        let mut results = Vec::new();
        let scenes = [(100, 0.0, 0.0, 0), (60, 0.0, 0.0, 0), (90, 0.004, 0.0, 30), (60, 0.02, 6.0, 200), (15, 0.0, 6.0, 900)];
        for (share, slope, taps, bumps) in scenes {
            let colors: Vec<_> = (0..n).map(|i| r11g11b10_power(seed(i) % 9)).collect();
            let rays: Vec<_> = (0..n)
                .map(|i| match seed(i * 3) % 100 {
                    x if x >= share => u32::MAX,
                    x if x == 7 => 0x2000_0000,
                    x if x % 5 == 0 => 0x8000_0000 | (x % 4) << 24,
                    _ => 0x0040_0000,
                })
                .collect();
            let rough: Vec<_> = (0..n).map(|i| 0.1 + (i % 160) as f32 * slope % 0.6).collect();
            // Two walls and bumps on them.
            let material = bytes_u32((0..n).flat_map(|i| {
                let bump = |k: usize| if bumps == 0 { 0 } else { seed(i * 7 + k) % bumps };
                let x = 1500 + bump(0) + if i % 160 > 100 { 1800 } else { 0 };
                let word = x.min(4095) | (1700 + bump(1)) << 12;
                [word & 255, word >> 8 & 255, word >> 16].map(|b| (b as f32 / 255.0).to_bits())
                    .into_iter().chain([rough[i].to_bits()])
            }));
            for pass in [&long, &even] {
                let mut t = EnergyTextures::grid(&mut f, size, &colors, &rays, &rough);
                t.material = f.texture(size, DXGI_FORMAT_R32G32B32A32_FLOAT, 16, &material, READ, false);
                t.dispatch(&mut f, pass, [0.7, 0.2, taps], 0.0);
                results.push(t.read(&f));
            }
        }
        f.run();
        for (scene, pair) in results.chunks(2).enumerate() {
            for target in 0..2 {
                let [a, b] = [pair[0][target].u32_words(), pair[1][target].u32_words()];
                assert!(!b.contains(&SENTINEL));
                let steps = |a: u32, b: u32| (red(a) - red(b)).abs() / red(a).max(1e-9);
                let worst = a.iter().zip(&b).map(|(&a, &b)| steps(a, b)).fold(0.0, f32::max);
                let other = a.iter().zip(&b).filter(|(a, b)| a != b).count();
                assert!(worst < 1.0 / 250.0, "scene {scene}: {worst}");
                assert!(other * 50 < n, "scene {scene}: {other} of {n} differ by a step");
            }
        }
    }

    #[test]
    fn rrraw_rough_mean_fills_dark_rays_without_smoothing_polished_surfaces() {
        let mut f = Fixture::new();
        let old = f.pass(ROOT, PACKING, SOURCE);
        let rough = f.pass(ROOT, PACKING, &rough_source());
        let _counts = f.pass(
            COUNTS_ROOT,
            &format!("#define RR_COUNT_WORDS 1\n#define RR_BLEND_UNIT 1\n{PACKING}"),
            &rough_source(),
        );
        // A quarter of the rays meet a dark object. Include partial groups and
        // both sides of a group boundary in the comparison.
        const N: usize = 35 * 21;
        let colors: Vec<_> = (0..N)
            .map(|i| if shuffle(i as u32) >> 30 == 0 { 0 } else { r11g11b10_power(0) })
            .collect();
        let [road, chrome] = [0.8, 0.1].map(|r| {
            EnergyTextures::grid(&mut f, [35, 21], &colors, &[0; N], &[r; N])
        });
        let [before, after, polished] = [(&road, &old), (&road, &rough), (&chrome, &rough)]
            .map(|(surface, pass)| {
                surface.dispatch(&mut f, pass, [1.0, 1.0, 8.0], 0.0);
                surface.read(&f)
            });
        f.run();
        let single = before[0].u32_words();
        assert_eq!(polished[0].u32_words(), single);
        assert!(single.contains(&0));
        let mixed = after[0].u32_words();
        assert_eq!(mixed, after[1].u32_words());
        let mean = |v: &[u32]| v.iter().copied().map(red).sum::<f32>() / v.len() as f32;
        assert!(mixed.iter().all(|&pixel| red(pixel) > 0.0));
        assert!((mean(&mixed) - mean(&single)).abs() < 0.05 * mean(&single));
    }

    /// Dots on a glossy floor are spread over it, with its light kept. A mirror, even light, an edge and
    /// a thin line come out to the bit as without.
    #[test]
    fn rrraw_dots_on_a_glossy_floor_are_spread_and_shapes_are_kept() {
        let mut f = Fixture::new();
        let plain = f.pass(ROOT, PACKING, SOURCE);
        let calm = f.pass(ROOT, &format!("{DOTS}{PACKING}"), SOURCE);
        const WIDE: usize = 96;
        const N: usize = WIDE * 64;
        let [bright, dark] = [r11g11b10_power(4), r11g11b10_power(0)];
        let picture = |lit: &dyn Fn(usize, usize) -> bool| -> Vec<u32> {
            (0..N).map(|i| if lit(i % WIDE, i / WIDE) { bright } else { dark }).collect()
        };
        let dots = picture(&|x, y| shuffle((y * WIDE + x) as u32 + 1) % 100 < 6);
        let scenes = [
            ("dots", dots.clone(), 0.3),
            ("dots in a mirror", dots, 0.05),
            ("even", picture(&|_, _| true), 0.3),
            ("an edge", picture(&|x, _| x > 40), 0.3),
            ("a line", picture(&|_, y| y == 30), 0.3),
            ("a lamp", picture(&|x, y| x.abs_diff(48) < 4 && y.abs_diff(32) < 4), 0.3),
        ];
        let read = scenes.each_ref().map(|(_, colors, rough)| {
            let floor = EnergyTextures::grid(&mut f, [WIDE as u32, 64], colors, &[0; N], &[*rough; N]);
            [&plain, &calm].map(|pass| {
                floor.dispatch(&mut f, pass, [0.1, 0.1, 8.0], 0.0);
                floor.read(&f)
            })
        });
        f.run();
        for ((name, ..), [own, calmed]) in scenes.iter().zip(&read) {
            let [own, calmed] = [own, calmed].map(|read| read[0].u32_words());
            if *name != "dots" {
                assert_eq!(own, calmed, "{name}");
                continue;
            }
            let [own, calmed] = [own, calmed].map(|words| words.into_iter().map(red).collect::<Vec<_>>());
            let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
            let spread = |v: &[f32]| (v.iter().map(|x| (x - mean(v)).powi(2)).sum::<f32>() / v.len() as f32).sqrt();
            println!("light {} then {}, spread {} then {}", mean(&own), mean(&calmed), spread(&own), spread(&calmed));
            assert!(spread(&calmed) < 0.3 * spread(&own));
            assert!((mean(&calmed) / mean(&own) - 1.0).abs() < 0.15);
        }
    }

    /// What a frame loses that goes by the ray words of the one before, where half of the rays are
    /// culled and other ones in each frame.
    #[test]
    fn rrraw_the_words_of_another_frame_darken_the_picture() {
        let mut f = Fixture::new();
        let pass = f.pass(ROOT, PACKING, SOURCE);
        const N: usize = 48 * 32;
        let words = |frame: u32| -> Vec<u32> {
            (0..N as u32).map(|i| if shuffle(i ^ (frame << 16)) >> 31 == 0 { 0 } else { 0x20000000 }).collect()
        };
        let [own, before] = [words(2), words(1)];
        let colors: Vec<_> = own.iter().map(|&word| if word == 0 { r11g11b10_power(0) } else { 0 }).collect();
        // (The list does not keep them.)
        let surfaces = [&own, &before].map(|rays| EnergyTextures::grid(&mut f, [48, 32], &colors, rays, &[0.2; N]));
        let [right, wrong] = surfaces.each_ref().map(|surface| {
            surface.dispatch(&mut f, &pass, [1.0, 1.0, 8.0], 0.0);
            surface.read(&f)
        });
        f.run();
        let [right, wrong] = [right, wrong].map(|read| read[0].u32_words().into_iter().map(red).sum::<f32>());
        assert!((0.3..0.7).contains(&(wrong / right)), "{wrong} of {right}");
    }

    #[test]
    fn rrraw_rough_mean_excludes_other_materials_and_untraced_rays() {
        let mut f = Fixture::new();
        let pass = f.pass(ROOT, PACKING, &rough_source());
        let surface = EnergyTextures::make(
            &mut f,
            &[0, 8, 8, 8, 8, 0],
            &[0, 0, 0xffffffff, 0x20000000, 0, 0],
            &[0.8, 0.1, 0.8, 0.8, f32::NAN, 0.8],
        );
        surface.dispatch(&mut f, &pass, [0.7, 0.2, 2.0], 0.0);
        let got = surface.read(&f);
        f.run();
        let values: Vec<_> = got[0].u32_words().into_iter().map(red).collect();
        assert_eq!(values, [1.0, 256.0, 256.0, 0.0, 256.0, 1.0]);
    }

    #[test]
    fn rrraw_energy_two_stage_numerics_and_unit_factor_control() {
        let mut f = Fixture::new();
        let pass = f.pass(ROOT, PACKING, SOURCE);
        let powers = [0, 0, 3, 0, 1, 2, 0, 3, 0];
        let frame = [0.7, 0.2, 2.0];
        let rays = [0x80000000; 9];
        let roughness = [0.5; 9];
        let fixture = EnergyTextures::make(&mut f, &powers, &rays, &roughness);
        fixture.dispatch(&mut f, &pass, frame, 0.0);
        let got = fixture.read(&f);
        fixture.dispatch(&mut f, &pass, frame, 1.0);
        let control = fixture.read(&f);
        let flat = EnergyTextures::make(&mut f, &[3; 9], &rays, &roughness);
        flat.dispatch(&mut f, &pass, frame, 0.0);
        let uniform = flat.read(&f);
        f.run();

        let original = powers.map(|n| (1u32 << n) as f32);
        let oracle = two_stage(&original, frame[0], frame[1], 3);
        let mean = |pixels: &[f32]| pixels.iter().sum::<f32>() / pixels.len() as f32;
        let check = |words: &[u32]| {
            let pixels: Vec<_> = words.iter().copied().map(red).collect();
            (mean(&pixels) - mean(&oracle)).abs() < 0.01
                && words
                    .iter()
                    .zip(pixels)
                    .zip(&oracle)
                    .all(|((&word, actual), expected)| {
                        let unit = 2.0f32.powi((word >> 27) as i32 - 24);
                        (actual - expected).abs() <= unit
                    })
        };
        let words = got[0].u32_words();
        assert!(
            check(&words),
            "GPU {:?}, oracle {oracle:?}",
            words.iter().copied().map(red).collect::<Vec<_>>()
        );
        assert_eq!(got[1].u32_words(), words);
        let unweighted = control[0].u32_words();
        assert_eq!(
            unweighted.iter().copied().map(red).collect::<Vec<_>>(),
            original
        );
        assert!(!check(&unweighted));
        assert!(!check(&control[1].u32_words()));
        assert!(
            uniform
                .iter()
                .all(|read| read.u32_words().into_iter().all(|word| red(word) == 8.0))
        );
        assert!((mean(&oracle) - mean(&two_stage(&original, frame[0], 0.0, 3))).abs() > 0.01);
    }

    #[test]
    fn rrraw_energy_blends_toward_unit_factor() {
        let host = crate::host::host().unwrap();
        let list = host.new_list().unwrap();
        let mut f = Fixture::on_device(host.device.clone());
        let helpers = format!("#define RR_BLEND_UNIT 1\n{PACKING}");
        let control_source = SOURCE.replace(
            "return factor * (1.0 - unit_factor_blend) + unit_factor_blend;",
            "return factor;",
        );
        assert_ne!(SOURCE, control_source);
        let control = f.pass(ROOT, &helpers, &control_source);
        let fixture = EnergyTextures::make(&mut f, &[0], &[0x80000000], &[0.5]);
        let params = |force_unit_factor, fallback| Params {
            scales: Constants::Cpu([1.0, 2.0]),
            frame: Constants::Cpu([0.7, if fallback { 0.0 } else { 0.2 }, 2.0]),
            keep_mask: if fallback { 0x442 } else { 0x444 },
            force_unit_factor,
            tint: 1.0,
        };
        for invalid in [f32::NAN, f32::INFINITY, -0.25, 1.25] {
            assert_eq!(
                plan(
                    fixture.inputs(),
                    fixture.targets.each_ref().map(packed),
                    fixture.extent,
                    params(invalid, false),
                    None
                )
                .err(),
                Some("raw reflection unit-factor blend must be finite and in 0.0..=1.0"),
            );
        }
        let upload = std::mem::replace(&mut f.list, list.list.clone());
        let mut results = Vec::new();
        for fallback in [false, true] {
            for (blend, expected) in [(0.0, 0x8c020100), (0.25, 0x870381c0), (1.0, 0x84020100)] {
                plan(
                    fixture.inputs(),
                    fixture.targets.each_ref().map(packed),
                    fixture.extent,
                    params(blend, fallback),
                    None,
                )
                .unwrap()
                .record(&list);
                results.push((fixture.read(&f), expected));
            }
        }
        fixture.dispatch_with(&mut f, &control, params(0.25, false));
        let ignored_blend = fixture.read(&f);
        f.run_lists(&[&upload, &f.list]);
        for (reads, expected) in results {
            assert!(reads.iter().all(|read| read.u32_words() == [expected]));
        }
        assert!(
            ignored_blend
                .iter()
                .all(|read| read.u32_words() == [0x8c020100])
        );
    }

    #[test]
    fn rrraw_energy_tints_red_at_the_requested_scale() {
        let mut f = Fixture::new();
        let pass = f.pass(ROOT, PACKING, SOURCE);
        let legacy_source = SOURCE.replace("rgb.r * tint_scale(flags)", "rgb.r * 1.3");
        assert_ne!(SOURCE, legacy_source);
        let legacy = f.pass(ROOT, PACKING, &legacy_source);
        let fixture = EnergyTextures::make(&mut f, &[0], &[0x80000000], &[0.5]);
        let params = |tint| Params {
            scales: Constants::Cpu([1.0, 1.0]),
            frame: Constants::Cpu([0.7, 0.2, 2.0]),
            keep_mask: 0x444,
            force_unit_factor: 0.0,
            tint,
        };
        for invalid in [f32::NAN, f32::NEG_INFINITY, 0.99, 1.31] {
            assert_eq!(
                plan(
                    fixture.inputs(),
                    fixture.targets.each_ref().map(packed),
                    fixture.extent,
                    params(invalid),
                    None
                )
                .err(),
                Some("raw reflection tint must be finite and in 1.0..=1.3"),
            );
        }
        let mut results = Vec::new();
        for (pass, scale, expected) in [
            (&pass, 1.0, 0x84020100),
            (&pass, 1.125, 0x84020120),
            (&pass, 1.3, 0x8402014d),
            (&legacy, 1.0, 0x84020100),
            (&legacy, 1.125, 0x8402014d),
        ] {
            fixture.dispatch_with(&mut f, pass, params(scale));
            results.push((fixture.read(&f), expected));
        }
        f.run();
        for (reads, expected) in results {
            assert!(reads.iter().all(|read| read.u32_words() == [expected]));
        }
    }

    #[test]
    fn rrraw_energy_store_coverage_and_early_return_control() {
        let mut f = Fixture::new();
        let pass = f.pass(ROOT, PACKING, SOURCE);
        let original_early_return = SOURCE.replacen(
            "if (!has_traced || !valid_params || force_unit_factor) {",
            "if (!has_traced) return;\n    if (!valid_params || force_unit_factor) {",
            1,
        );
        assert_ne!(original_early_return, SOURCE);
        let control = f.pass(ROOT, PACKING, &original_early_return);
        let mut rays = [u32::MAX; 34];
        rays[0] = 0x80000000;
        rays[1] = 0x80000000;
        rays[2] = 0xa0000000;
        let mut roughness = [0.5; 34];
        roughness[1] = f32::NAN;
        let mut samples = [1; 34];
        samples[17] = 16;
        let active = EnergyTextures::make(&mut f, &samples, &rays, &roughness);
        active.dispatch(&mut f, &pass, [0.7, 0.2, 2.0], 0.0);
        let active_result = active.read(&f);
        let invalid = EnergyTextures::make(&mut f, &samples, &rays, &roughness);
        invalid.dispatch(&mut f, &pass, [0.7, 0.0, 2.0], 0.0);
        let invalid_result = invalid.read(&f);
        let missing = EnergyTextures::make(&mut f, &[1; 34], &rays, &roughness);
        missing.dispatch(&mut f, &control, [0.7, 0.2, 2.0], 0.0);
        let missing_result = missing.read(&f);
        f.run();
        for read in active_result.into_iter().chain(invalid_result) {
            let words = read.u32_words();
            assert!(!words.contains(&SENTINEL));
            assert_eq!(red(words[1]), 2.0);
            assert_eq!(red(words[2]), 0.0);
            assert_eq!(red(words[16]), 2.0);
            assert_eq!(words[17], u32::MAX);
        }
        for read in missing_result {
            let words = read.u32_words();
            assert_eq!(words[16..], [SENTINEL; 18]);
        }
    }

    #[test]
    fn rrraw_rgb9e5_title_words_round_trip_and_carry_control() {
        const SHADER: &str = r#"
Texture2D<float4> colors : register(t0);
RWTexture2D<uint> packed : register(u0);
RWTexture2D<uint> round_trip : register(u1);
[RootSignature(RS)]
[numthreads(8, 1, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    RAW_GATE
    uint width, height;
    colors.GetDimensions(width, height);
    if (id.x >= width) return;
    uint word = pack_title_rgb9e5(colors[id.xy].rgb);
    packed[id.xy] = word;
    uint3 mantissas = (word >> uint3(0, 9, 18)) & 511u;
    float scale = asfloat((103u + (word >> 27u)) << 23u);
    round_trip[id.xy] = pack_title_rgb9e5(float3(mantissas) * scale);
}
"#;
        let vectors: [([f32; 4], u32); 8] = [
            ([0.0, -0.0, -1.0, 0.0], 0),
            ([2.0f32.powi(-25), 3.0 * 2.0f32.powi(-25), 0.0, 0.0], 0x400),
            ([1.0, 0.5, 0.25, 0.0], 0x81010100),
            ([1.0 + 0.5 / 256.0, 0.5, 0.25, 0.0], 0x81010100),
            ([511.5 / 256.0, 0.5, 0.25, 0.0], 0x88808100),
            ([65408.0, 32768.0, 16384.0, 0.0], 0xfa0201ff),
            ([f32::INFINITY, 65536.0, 65408.0, 0.0], u32::MAX),
            ([f32::NAN, 0.0, f32::NEG_INFINITY, 0.0], 0),
        ];
        let size = [vectors.len() as u32, 1];
        let mut f = Fixture::new();
        let root = "RootConstants(num32BitConstants=1, b0), DescriptorTable(SRV(t0), UAV(u0, numDescriptors=2))";
        let pass = f.pass(root, PACKING, SHADER);
        let no_carry = f.pass(root, &PACKING.replace("0x07804000u", "0x07800000u"), SHADER);
        let input = f.texture(
            size,
            DXGI_FORMAT_R32G32B32A32_FLOAT,
            16,
            &bytes_u32(
                vectors
                    .into_iter()
                    .flat_map(|(rgba, _)| rgba.map(f32::to_bits)),
            ),
            READ,
            false,
        );
        let outputs = std::array::from_fn(|_| {
            f.texture(
                size,
                DXGI_FORMAT_R32_UINT,
                4,
                &bytes_u32([SENTINEL; 8]),
                UAV,
                true,
            )
        });
        let writes = packed_outputs(outputs.each_ref().map(packed), size).unwrap();
        let reads = [ReadView::texture(&input, DXGI_FORMAT_R32G32B32A32_FLOAT)];
        f.dispatch(
            &pass,
            &reads,
            &writes,
            &[0],
            groups(size, 8),
            OutputState::Uav,
        );
        let result = outputs.each_ref().map(|t| f.read(t, 4, UAV));
        f.dispatch(
            &no_carry,
            &reads,
            &writes,
            &[0],
            groups(size, 8),
            OutputState::Uav,
        );
        let control = f.read(&outputs[0], 4, UAV);
        f.run();
        let title_words = vectors.map(|(_, word)| word);
        assert!(result.iter().all(|r| r.u32_words() == title_words));
        assert_ne!(control.u32_words()[4], title_words[4]);
    }

    #[test]
    fn rrraw_energy_word_counts_both_nan_signs_and_rejects_non_uint_host_view() {
        let mut f = Fixture::new();
        let helpers = format!("#define RR_COUNT_WORDS 1\n{PACKING}");
        let pass = f.pass(COUNTS_ROOT, &helpers, SOURCE);
        let control_source = SOURCE.replace("own_word & 0x7fffffffu", "own_word & 0xffffffffu");
        assert_ne!(control_source, SOURCE);
        let control = f.pass(COUNTS_ROOT, &helpers, &control_source);
        let mut rays = [0x80000000; 18];
        rays[0] = 0xffffffff;
        rays[1] = 0x7fc00000;
        rays[15] = 0xffc00000;
        rays[16] = 0xffffffff;
        rays[17] = 0xffc00001;
        let textures = EnergyTextures::make(&mut f, &[0; 18], &rays, &[0.5; 18]);
        let targets = textures.targets.each_ref().map(packed);
        let invalid = PackedTarget {
            resource: targets[0].resource,
            format: DXGI_FORMAT_R16G16B16A16_FLOAT,
        };
        assert!(packed_outputs([invalid, targets[1]], textures.extent).is_err());
        let settings = Params {
            scales: Constants::Cpu([1.0, 1.0]),
            frame: Constants::Cpu([0.7, 0.2, 2.0]),
            keep_mask: 0x444,
            force_unit_factor: 0.0,
            tint: 1.0,
        };
        let inputs = Inputs {
            samples: &textures.samples,
            shared: false,
            rays: &textures.rays,
            ray_grid: textures.extent,
            material: &textures.material,
            material_srv: None,
            exposure: &textures.exposure,
            exposure_srv: None,
        };
        let (reads, [first, second], words) =
            bindings(inputs, targets, textures.extent, settings).unwrap();
        let groups = groups(textures.extent, 16);
        let counters = WordBuffers::new(&f.device, groups).unwrap();
        f.dispatch(
            &pass,
            &reads,
            &[first, second, counters.view()],
            &words,
            groups,
            OutputState::Uav,
        );
        counters.copy(&f.list);
        let [first, second] = packed_outputs(targets, textures.extent).unwrap();
        let control_counters = WordBuffers::new(&f.device, groups).unwrap();
        f.dispatch(
            &control,
            &reads,
            &[first, second, control_counters.view()],
            &words,
            groups,
            OutputState::Uav,
        );
        control_counters.copy(&f.list);
        f.run();
        let counts = read_counts(&counters.readback, counters.count, 47).unwrap();
        assert_eq!(
            (counts.serial, counts.sentinel, counts.canon_nan),
            (47, 2, 2)
        );
        let broken = read_counts(&control_counters.readback, control_counters.count, 47).unwrap();
        assert_eq!((broken.sentinel, broken.canon_nan), (2, 1));
    }

    #[test]
    fn rrraw_energy_half_grid_uses_active_extent_and_derived_rate() {
        let mut f = Fixture::new();
        let pass = f.pass(ROOT, PACKING, SOURCE);
        let textures = EnergyTextures::make(&mut f, &[0; 5], &[0x80000000; 5], &[0.5; 5]);
        let owners = f.texture(
            [5, 1],
            DXGI_FORMAT_R32_UINT,
            4,
            &bytes_u32([0x80000000, 0xa0000000, 0x80000000, 0xa0000000, 0xa0000000]),
            READ,
            false,
        );
        let inputs = |ray_grid| Inputs {
            samples: &textures.samples,
            shared: false,
            rays: &owners,
            ray_grid,
            material: &textures.material,
            material_srv: None,
            exposure: &textures.exposure,
            exposure_srv: None,
        };
        let params = || Params {
            scales: Constants::Cpu([1.0, 1.0]),
            frame: Constants::Cpu([0.7, 0.0, 2.0]),
            keep_mask: 1,
            force_unit_factor: 0.0,
            tint: 1.0,
        };
        let targets = textures.targets.each_ref().map(packed);
        let run = |f: &mut Fixture, grid| {
            let (reads, writes, words) =
                bindings(inputs(grid), targets, textures.extent, params()).unwrap();
            f.dispatch(&pass, &reads, &writes, &words, [1, 1], OutputState::Uav);
            f.read(&textures.targets[0], 4, UAV)
        };
        assert!(bindings(inputs([4, 1]), targets, textures.extent, params()).is_err());
        let half = run(&mut f, [3, 1]);
        let wrong = run(&mut f, [5, 1]);
        f.run();
        assert_eq!(
            half.u32_words().into_iter().map(red).collect::<Vec<_>>(),
            [4.0, 4.0, 0.0, 0.0, 4.0]
        );
        assert_eq!(
            wrong.u32_words().into_iter().map(red).collect::<Vec<_>>(),
            [4.0, 0.0, 4.0, 0.0, 0.0]
        );
    }

    #[test]
    fn rrraw_opaque_material_uses_title_low_x() {
        let mut f = Fixture::new();
        let helpers = SOURCE.split("[RootSignature(RS)]").next().unwrap();
        let source = r#"
[RootSignature(RS)]
[numthreads(1, 1, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    RAW_GATE
    uint3 b = uint3(saturate(material[id.xy].rgb) * 255.0 + 0.5);
    uint word = b.r | (b.g << 8u) | (b.b << 16u);
    lit[id.xy] = pack_n10(decode_normal(word));
}
"#;
        let prefix = format!("{PACKING}\n{helpers}");
        let correct = f.pass(ROOT, &prefix, source);
        let wrong_source = source.replace("decode_normal(word)", "decode_normal(word).yxz");
        let swapped = f.pass(ROOT, &prefix, &wrong_source);
        let textures = EnergyTextures::make(&mut f, &[0], &[0x80000000], &[0.5]);
        let reads = [
            ReadView::texture(&textures.samples, DXGI_FORMAT_R11G11B10_FLOAT),
            ReadView::texture(&textures.rays, DXGI_FORMAT_R32_UINT),
            ReadView::texture(&textures.material, DXGI_FORMAT_R32G32B32A32_FLOAT),
            ReadView::texture(&textures.exposure, DXGI_FORMAT_R32_FLOAT),
            ReadView::Raw(None),
            ReadView::Raw(None),
        ];
        let writes = packed_outputs(textures.targets.each_ref().map(packed), [1, 1]).unwrap();
        f.dispatch(
            &correct,
            &reads,
            &writes,
            &[0; 12],
            [1, 1],
            OutputState::Uav,
        );
        let a = f.read(&textures.targets[0], 4, UAV);
        f.dispatch(
            &swapped,
            &reads,
            &writes,
            &[0; 12],
            [1, 1],
            OutputState::Uav,
        );
        let b = f.read(&textures.targets[0], 4, UAV);
        f.run();
        let signed = |w: u32| ((w << 22) as i32) >> 22;
        let decode = |w| [signed(w), signed(w >> 10)];
        let [x, y] = decode(a.u32_words()[0]);
        assert!(x > 350 && y.abs() < 2);
        assert_eq!(decode(b.u32_words()[0]), [y, x]);
    }

    #[test]
    fn rrraw_dispatch_preflight_refuses_aliases_and_releases_unrecorded_reservations() {
        let mut f = Fixture::new();
        let pass = f.pass(ROOT, PACKING, SOURCE);
        let tex = f.texture(
            [1, 1],
            DXGI_FORMAT_R32_UINT,
            4,
            &bytes_u32([SENTINEL]),
            UAV,
            true,
        );
        let ready = [WriteView::texture(&tex, [1, 1], DXGI_FORMAT_R32_UINT).unwrap()];
        let used = || {
            f.ring
                .free
                .lock()
                .unwrap()
                .1
                .iter()
                .filter(|&&free| !free)
                .count()
        };
        let reserved = pass.reserve(&[], &ready).unwrap();
        assert_eq!(used(), 1);
        assert!(
            pass.reserve(&[ReadView::texture(&tex, DXGI_FORMAT_R32_UINT)], &ready)
                .is_err()
        );
        assert_eq!(used(), 1);
        drop(reserved);
        assert_eq!(used(), 0);
    }
}
