// Ported from larp-more-better v0.8.1 (GPL-3.0-or-later); the raw reflections are Beer by Foxhound's.
use std::sync::OnceLock;

use windows::Win32::Graphics::Direct3D12::{D3D12_SHADER_RESOURCE_VIEW_DESC, ID3D12Resource};
use windows::Win32::Graphics::Dxgi::Common::*;

use super::energy::{
    ComputePass, OutputState, PACKING, PackedTarget, Prepared, ReadView, WriteView, cached_pass,
    check_extent, check_texture, groups, packed_outputs, tint_flags, title_view,
};

/// The brightest a reflection on glass may be, in its brightest channel: where upstream drops it.
pub(super) const BRIGHTEST: f32 = 48.0;
/// As [`BRIGHTEST`], on water. The sky around a low sun is far above 48, and held there the sun's
/// path on the water misses parts. Still a limit, so one stray sample cannot flash as a speck.
const BRIGHTEST_WATER: f32 = 1024.0;

/// `OMEGA_RAW_WATER_LIMIT=48` (16 to 65000) sets another limit for water.
fn water_limit() -> f32 {
    static LIMIT: OnceLock<f32> = OnceLock::new();
    *LIMIT.get_or_init(|| water_limit_of(std::env::var("OMEGA_RAW_WATER_LIMIT").ok().as_deref()))
}

fn water_limit_of(asked: Option<&str>) -> f32 {
    asked.and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| (16.0..=65000.0).contains(v)).unwrap_or(BRIGHTEST_WATER)
}

pub(super) fn limit(layer: Layer) -> f32 {
    match layer {
        Layer::Water => water_limit(),
        Layer::Alpha => BRIGHTEST,
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Layer {
    Water,
    Alpha,
}

pub(crate) struct Inputs<'a> {
    pub samples: &'a ID3D12Resource,
    pub sample_format: DXGI_FORMAT,
    pub sample_srv: Option<D3D12_SHADER_RESOURCE_VIEW_DESC>,
    pub owners: &'a ID3D12Resource,
    pub owner_srv: Option<D3D12_SHADER_RESOURCE_VIEW_DESC>,
}

pub(super) const ROOT: &str = "RootConstants(num32BitConstants=5, b0), DescriptorTable(SRV(t0, numDescriptors=2), UAV(u0, numDescriptors=2))";
static PASS: OnceLock<Result<ComputePass, &'static str>> = OnceLock::new();

fn pass() -> Result<&'static ComputePass, &'static str> {
    cached_pass(&PASS, ROOT, PACKING, SOURCE)
}

pub(crate) fn prepare() -> Result<(), &'static str> {
    pass().map(|_| ())
}

/// Inputs must be compute-readable and both output bindings must be in unordered-access state.
pub(crate) fn plan<'a>(
    layer: Layer,
    inputs: Inputs<'a>,
    targets: [PackedTarget<'a>; 2],
    extent: [u32; 2],
    keep_mask: u16,
    tint: f32,
) -> Result<Prepared<'a, 2, 2, 5>, &'static str> {
    let (reads, writes, words) = bindings(layer, inputs, targets, extent, keep_mask, tint)?;
    pass()?.plan(reads, writes, words, groups(extent, 8), OutputState::Uav)
}

pub(crate) struct ColorPass<'a> {
    pub inputs: Inputs<'a>,
    pub targets: [PackedTarget<'a>; 2],
    pub extent: [u32; 2],
}

pub(crate) struct ColorPlan<'a> {
    pub opaque: super::energy::Plan<'a>,
    pub water: Option<Prepared<'a, 2, 2, 5>>,
    pub alpha: Option<Prepared<'a, 2, 2, 5>>,
}

/// Reserves the available color passes together, so they can record at their respective resolve sites.
pub(crate) fn plan_color<'a>(
    opaque_inputs: super::energy::Inputs<'a>,
    opaque_targets: [PackedTarget<'a>; 2],
    opaque_extent: [u32; 2],
    params: super::energy::Params<'a>,
    count_words: Option<u64>,
    water: Option<ColorPass<'a>>,
    alpha: Option<ColorPass<'a>>,
) -> Result<ColorPlan<'a>, &'static str> {
    let keep_mask = params.keep_mask;
    let tint = params.tint;
    let opaque = super::energy::plan(
        opaque_inputs,
        opaque_targets,
        opaque_extent,
        params,
        count_words,
    )?;
    let layer = |kind, pass: ColorPass<'a>| {
        plan(
            kind,
            pass.inputs,
            pass.targets,
            pass.extent,
            keep_mask,
            tint,
        )
    };
    let water = water.map(|pass| layer(Layer::Water, pass)).transpose()?;
    let alpha = alpha.map(|pass| layer(Layer::Alpha, pass)).transpose()?;
    Ok(ColorPlan {
        opaque,
        water,
        alpha,
    })
}

pub(super) fn bindings<'a>(
    layer: Layer,
    inputs: Inputs<'a>,
    targets: [PackedTarget<'a>; 2],
    extent: [u32; 2],
    keep_mask: u16,
    tint: f32,
) -> Result<([ReadView<'a>; 2], [WriteView<'a>; 2], [u32; 5]), &'static str> {
    let tint = tint_flags(tint, 1)?;
    check_extent(extent)?;
    if !matches!(
        inputs.sample_format,
        DXGI_FORMAT_R11G11B10_FLOAT
            | DXGI_FORMAT_R16G16B16A16_FLOAT
            | DXGI_FORMAT_R32G32B32A32_FLOAT
    ) {
        return Err("raw reflection layer sample format is invalid");
    }
    if inputs.sample_srv.is_none() {
        check_texture(inputs.samples, extent, inputs.sample_format)?;
    }
    let sample_srv = inputs.sample_srv.map(|mut view| {
        view.Format = inputs.sample_format;
        view
    });
    check_texture(inputs.owners, extent, DXGI_FORMAT_R32_UINT)?;
    let owner_srv = inputs.owner_srv.map(|mut view| {
        view.Format = DXGI_FORMAT_R32_UINT;
        view
    });
    let shift = match layer {
        Layer::Water => 8,
        Layer::Alpha => 4,
    };
    let flags = u32::from(matches!(layer, Layer::Water))
        | tint
        | (u32::from(targets[0].resource != targets[1].resource) << 2);
    let reads = [
        title_view(inputs.samples, extent, sample_srv)?,
        if owner_srv.is_some() {
            title_view(inputs.owners, extent, owner_srv)?
        } else {
            ReadView::texture(inputs.owners, DXGI_FORMAT_R32_UINT)
        },
    ];
    let writes = packed_outputs(targets, extent)?;
    Ok((
        reads,
        writes,
        [
            extent[0],
            extent[1],
            u32::from((keep_mask >> shift) & 7),
            flags,
            limit(layer).to_bits(),
        ],
    ))
}

/// The light of a pixel's own ray, for a shader with the constants and the first two textures of [`SOURCE`].
macro_rules! own_ray {
    () => {
        r#"
// Limited and weighted. False: the pixel has no ray to show.
bool own_ray(int2 p, out float3 color) {
    color = 0.0;
    if (any(p < 0) || any(p >= int2(extent))) return false;
    uint word = owners[p];
    bool filled = (word & (1u << 29u)) != 0u;
    if (word == 0xffffffffu || (filled && count == 0u && (flags & 1u) != 0u)) return false;

    color = samples[p].rgb;
    // Not a number: none. Too bright (the sky around the sun): held at the limit in its own
    // colour. Dropping it, as upstream does, leaves a dark disc around the sun on water.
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
    return true;
}

void show(uint2 p, float3 color) {
    color.r = (flags & 2u) != 0u ? color.r * tint_scale(flags) : color.r;
    uint packed = pack_title_rgb9e5(color);
    lit[p] = packed;
    if ((flags & 4u) != 0u) second_lit[p] = packed;
}
"#
    };
}
pub(super) use own_ray;

pub(super) const SOURCE: &str = concat!(
    r#"
cbuffer Set : register(b0) {
    uint2 extent;
    uint count;
    uint flags;
    float brightest_allowed;
};
Texture2D<float4> samples : register(t0);
Texture2D<uint> owners : register(t1);
RWTexture2D<uint> lit : register(u0);
RWTexture2D<uint> second_lit : register(u1);
"#,
    own_ray!(),
    r#"
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    RAW_GATE
    float3 color;
    if (own_ray(int2(id.xy), color)) show(id.xy, color);
}
"#
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rrraw::energy::tests::{Fixture, READ, bytes_u32, packed, r11g11b10_power};
    use windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_STATE_UNORDERED_ACCESS as UAV;

    #[test]
    fn rrraw_layers_own_sample_masks_bounds_and_second_output() {
        let alloc = [5, 1];
        let extent = [4, 1];
        let sentinel = 0xdeadbeef;
        let mut f = Fixture::new();
        let pass = f.pass(ROOT, PACKING, SOURCE);
        let open = SOURCE.replace("    if (any(p < 0) || any(p >= int2(extent))) return false;\n", "");
        assert_ne!(open, SOURCE);
        let unguarded = f.pass(ROOT, PACKING, &open);
        let color = f.texture(
            alloc,
            DXGI_FORMAT_R11G11B10_FLOAT,
            4,
            &bytes_u32([r11g11b10_power(0); 5]),
            READ,
            false,
        );
        let owner = f.texture(
            alloc,
            DXGI_FORMAT_R32_UINT,
            4,
            &bytes_u32([u32::MAX, 0x80000000, 0xa0000000, 0x40000000, 0x80000000]),
            READ,
            false,
        );
        let make_outputs = |f: &mut Fixture| {
            std::array::from_fn(|_| {
                f.texture(
                    alloc,
                    DXGI_FORMAT_R32_UINT,
                    4,
                    &bytes_u32([sentinel; 5]),
                    UAV,
                    true,
                )
            })
        };
        let dispatch =
            |f: &mut Fixture, pass: &ComputePass, layer, targets: &[ID3D12Resource; 2], mask| {
                let input = Inputs {
                    samples: &color,
                    sample_format: DXGI_FORMAT_R11G11B10_FLOAT,
                    sample_srv: None,
                    owners: &owner,
                    owner_srv: None,
                };
                let (reads, writes, words) = bindings(
                    layer,
                    input,
                    targets.each_ref().map(packed),
                    extent,
                    mask,
                    1.0,
                )
                .unwrap();
                f.dispatch(
                    pass,
                    &reads,
                    &writes,
                    &words,
                    groups(extent, 8),
                    OutputState::Uav,
                );
            };
        let water = make_outputs(&mut f);
        dispatch(&mut f, &pass, Layer::Water, &water, 0x010);
        let alpha = make_outputs(&mut f);
        dispatch(&mut f, &pass, Layer::Alpha, &alpha, 0x010);
        let control = make_outputs(&mut f);
        dispatch(&mut f, &unguarded, Layer::Alpha, &control, 0x010);
        let read =
            |targets: &[ID3D12Resource; 2]| targets.each_ref().map(|out| f.read(out, 4, UAV));
        let (water, alpha, control) = (read(&water), read(&alpha), read(&control));
        f.run();
        let own = 0x84020100;
        let four_times_own = 0x94020100;
        for (water, alpha, control) in water
            .into_iter()
            .zip(alpha)
            .zip(control)
            .map(|((w, a), c)| (w, a, c))
        {
            assert_eq!(water.u32_words(), [sentinel, own, sentinel, own, sentinel]);
            assert_eq!(
                alpha.u32_words(),
                [sentinel, four_times_own, 0, own, sentinel]
            );
            assert_eq!(control.u32_words()[4], four_times_own);
        }
    }

    #[test]
    fn rrraw_layers_hold_bright_sky_at_the_limit_instead_of_dropping_it() {
        let size = [5, 1];
        let mut f = Fixture::new();
        let pass = f.pass(ROOT, PACKING, SOURCE);
        let colors = [
            [1.0, 1.0, 1.0],
            [47.0, 47.0, 47.0],
            [96.0, 48.0, 24.0],
            [f32::INFINITY, 0.0, 0.0],
            [f32::NAN, 1.0, 1.0],
        ];
        let samples = f.texture(
            size,
            DXGI_FORMAT_R32G32B32A32_FLOAT,
            16,
            &bytes_u32(colors.iter().flat_map(|&[r, g, b]| [r, g, b, 1.0].map(f32::to_bits))),
            READ,
            false,
        );
        let owners = f.texture(size, DXGI_FORMAT_R32_UINT, 4, &bytes_u32([0x80000000; 5]), READ, false);
        // The targets are kept until the card has run the list.
        let mut reads_back = Vec::new();
        for layer in [Layer::Water, Layer::Alpha] {
            let targets: [ID3D12Resource; 2] =
                std::array::from_fn(|_| f.texture(size, DXGI_FORMAT_R32_UINT, 4, &bytes_u32([u32::MAX; 5]), UAV, true));
            let inputs = Inputs {
                samples: &samples,
                sample_format: DXGI_FORMAT_R32G32B32A32_FLOAT,
                sample_srv: None,
                owners: &owners,
                owner_srv: None,
            };
            let (reads, writes, words) =
                bindings(layer, inputs, targets.each_ref().map(packed), size, 0x444, 1.0).unwrap();
            f.dispatch(&pass, &reads, &writes, &words, [1, 1], OutputState::Uav);
            reads_back.push((layer, f.read(&targets[0], 4, UAV), targets));
        }
        f.run();
        // Shared exponent 6 (values below 64): each part is its value times 8.
        let word = |r: u32, g: u32, b: u32| (r * 8) | ((g * 8) << 9) | ((b * 8) << 18) | (21 << 27);
        for (layer, read, _) in reads_back {
            let bright = match layer {
                // Exponent 7 (below 128): times 4. Endless: the limit, 1024, as 256 at exponent 11.
                Layer::Water => [384 | (192 << 9) | (96 << 18) | (22 << 27), 256 | (26 << 27)],
                Layer::Alpha => [word(48, 24, 12), word(48, 0, 0)],
            };
            assert_eq!(read.u32_words(), [0x84020100, word(47, 47, 47), bright[0], bright[1], 0x0], "{layer:?}");
        }
    }

    #[test]
    fn the_water_limit_takes_a_sane_number_only() {
        for (asked, limit) in [(None, 1024.0), (Some("48"), 48.0), (Some(" 4096 "), 4096.0), (Some("0"), 1024.0), (Some("nan"), 1024.0), (Some("x"), 1024.0)] {
            assert_eq!(water_limit_of(asked), limit, "{asked:?}");
        }
        assert_eq!(limit(Layer::Alpha), 48.0);
    }

    #[test]
    fn rrraw_layers_tint_red_at_the_requested_scale() {
        let size = [1, 1];
        let mut f = Fixture::new();
        let pass = f.pass(ROOT, PACKING, SOURCE);
        let legacy_source = SOURCE.replace("color.r * tint_scale(flags)", "color.r * 1.3");
        assert_ne!(SOURCE, legacy_source);
        let legacy = f.pass(ROOT, PACKING, &legacy_source);
        let samples = f.texture(
            size,
            DXGI_FORMAT_R11G11B10_FLOAT,
            4,
            &bytes_u32([r11g11b10_power(0)]),
            READ,
            false,
        );
        let owners = f.texture(
            size,
            DXGI_FORMAT_R32_UINT,
            4,
            &bytes_u32([0x80000000]),
            READ,
            false,
        );
        let targets = std::array::from_fn(|_| {
            f.texture(
                size,
                DXGI_FORMAT_R32_UINT,
                4,
                &bytes_u32([u32::MAX]),
                UAV,
                true,
            )
        });
        let inputs = || Inputs {
            samples: &samples,
            sample_format: DXGI_FORMAT_R11G11B10_FLOAT,
            sample_srv: None,
            owners: &owners,
            owner_srv: None,
        };
        assert_eq!(
            plan(
                Layer::Alpha,
                inputs(),
                targets.each_ref().map(packed),
                size,
                0x444,
                2.0
            )
            .err(),
            Some("raw reflection tint must be finite and in 1.0..=1.3"),
        );
        let mut results = Vec::new();
        for layer in [Layer::Water, Layer::Alpha] {
            for (pass, scale, expected) in [
                (&pass, 1.0, 0x84020100),
                (&pass, 1.125, 0x84020120),
                (&pass, 1.3, 0x8402014d),
                (&legacy, 1.0, 0x84020100),
                (&legacy, 1.125, 0x8402014d),
            ] {
                let (reads, writes, words) = bindings(
                    layer,
                    inputs(),
                    targets.each_ref().map(packed),
                    size,
                    0x444,
                    scale,
                )
                .unwrap();
                f.dispatch(pass, &reads, &writes, &words, [1, 1], OutputState::Uav);
                results.push((targets.each_ref().map(|out| f.read(out, 4, UAV)), expected));
            }
        }
        f.run();
        for (reads, expected) in results {
            assert!(reads.iter().all(|read| read.u32_words() == [expected]));
        }
    }
}
