//! The raw reflection forms of the five programs Beer RR swaps (larp-more-better v0.8.1, GPL-3.0),
//! made beside the stock pipeline on its root signature. A program whose raw form binds anything
//! else keeps the stock pipeline.

use std::sync::OnceLock;

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

use super::host::Stage;
use crate::rrraw::state::{MATERIAL, Refusal, SiblingResult, Token};

const KEEP_SLOTS: usize = 4;

/// The material masks (`f0c91b4d2578f5bf`) choose for each pixel between a ray and the light
/// probes. The title holds how rough the surface is, and how steeply it is seen, against a pattern
/// that moves with the frames, so the one goes over into the other. The raw form has a hard bound
/// in its place: on worn metal that is a torn edge, and as the view is in the term the edge slides
/// when the camera moves. On, the title's own pattern stays under raw reflections.
///
/// That the hard bound breaks worn surfaces into flakes was found in Darner by TrustNo1 and its
/// contributors, which Suspect Native 3.2.0 is made from (GPL-3.0-or-later); written anew here.
static SOFT_EDGE: crate::playtest::Trial =
    crate::playtest::Trial::by_hand("soft_reflection_edge", "OMEGA_SOFT_REFLECTION_EDGE", true);

fn served(program: u64, pso: usize, raw: usize, title: usize) -> bool {
    pso == raw || program == MATERIAL && pso == title
}

struct KeepSlot<T> {
    key: u16,
    made: OnceLock<Option<T>>,
}

struct KeepSlots<T>([OnceLock<KeepSlot<T>>; KEEP_SLOTS]);

impl<T> KeepSlots<T> {
    fn new() -> Self {
        Self(Default::default())
    }

    fn made(&self, key: u16) -> Option<&T> {
        self.0.iter().filter_map(OnceLock::get).find(|slot| slot.key == key)?.made.get()?.as_ref()
    }

    fn fill(&self, key: u16, make: impl FnOnce() -> Result<T, Refusal>) -> Option<SiblingResult> {
        let slot = self
            .0
            .iter()
            .map(|slot| slot.get_or_init(|| KeepSlot { key, made: OnceLock::new() }))
            .find(|slot| slot.key == key);
        let Some(slot) = slot else { return Some(Err(Refusal::NoSlot)) };
        let mut published = None;
        slot.made.get_or_init(|| {
            let made = make();
            published = Some(made.as_ref().map(|_| ()).map_err(|refusal| *refusal));
            made.ok()
        });
        published
    }
}

fn raw_key(program: u64, keep: u16) -> u16 {
    if program == crate::rrraw::state::CULL { keep } else { 0 }
}

pub(crate) struct RawSibling {
    pub(crate) program: u64,
    device: ID3D12Device,
    made: KeepSlots<ID3D12PipelineState>,
}

pub(crate) fn program_of(stage: &Stage) -> Option<u64> {
    u64::from_str_radix(&stage.shader.hash, 16).ok()
}

impl RawSibling {
    /// The raw form of the compute program `stage` runs, where it is one of the five and this boot asked for them.
    pub(crate) fn of(stage: &Stage, root: &ID3D12RootSignature) -> Option<Box<Self>> {
        if !crate::rrraw::state::preparing() {
            return None;
        }
        let program = program_of(stage).filter(|&hash| larp_shader::emit::rr_raw(hash))?;
        let device = crate::host::host()?.device.clone().into();
        let sibling = Self { program, device, made: KeepSlots::new() };
        sibling.make(stage, root, crate::rrraw::state::boot_keep());
        Some(Box::new(sibling))
    }

    #[inline]
    fn raw(&self, token: Token) -> Option<&ID3D12PipelineState> {
        self.made.made(token.raw.then(|| raw_key(self.program, token.knobs.keep))?)
    }

    /// What a dispatch under `token` runs in place of the title's own program.
    #[inline]
    pub(crate) fn bound(&self, token: Token) -> Option<&ID3D12PipelineState> {
        self.raw(token).filter(|_| self.program != MATERIAL || !SOFT_EDGE.on())
    }

    /// Whether a dispatch that ran `pso` is what a raw frame wants of this program. The material
    /// masks may run either form, and the switch may change between binding and counting.
    pub(crate) fn serves(&self, token: Token, pso: usize, title: usize) -> bool {
        self.raw(token).is_some_and(|raw| served(self.program, pso, raw.as_raw() as usize, title))
    }

    pub(crate) fn make(&self, stage: &Stage, root: &ID3D12RootSignature, keep: u16) {
        let key = raw_key(self.program, keep);
        if let Some(result) = self.made.fill(key, || made(stage, &self.device, root, keep)) {
            crate::rrraw::state::note_sibling(self.program, keep, result);
        }
    }
}

type AbiField = (&'static str, fn(&larp_shader::emit::HostShader, &larp_shader::emit::HostShader) -> bool);

const ABI_FIELDS: [AbiField; 13] = [
    ("stage", |a, b| a.stage == b.stage),
    ("user_data", |a, b| a.user_data == b.user_data),
    ("samplers", |a, b| a.samplers == b.samplers),
    ("static_samplers", |a, b| a.static_samplers == b.static_samplers),
    ("root_cbvs", |a, b| a.root_cbvs == b.root_cbvs),
    ("root_srvs", |a, b| a.root_srvs == b.root_srvs),
    ("root_uavs", |a, b| a.root_uavs == b.root_uavs),
    ("root_indexed_views", |a, b| a.root_indexed_views == b.root_indexed_views),
    ("half_views", |a, b| a.half_views == b.half_views),
    ("slot_views", |a, b| a.slot_views == b.slot_views),
    ("promoted_cbvs", |a, b| a.promoted_cbvs == b.promoted_cbvs),
    ("promoted_srvs", |a, b| a.promoted_srvs == b.promoted_srvs),
    ("promoted_table_srvs", |a, b| a.promoted_table_srvs == b.promoted_table_srvs),
];

/// The first thing the two bind differently. What no binding depends on (the code and its counts) is left out.
fn abi_difference(a: &larp_shader::emit::HostShader, b: &larp_shader::emit::HostShader) -> Option<&'static str> {
    if let Some((name, _)) = ABI_FIELDS.iter().find(|(_, same)| !same(a, b)) {
        return Some(name);
    }
    let bare = |shader: &larp_shader::emit::HostShader| larp_shader::emit::HostShader {
        dxil: Vec::new(),
        half_accesses: 0,
        lds_meetings: [0; 2],
        constant_reads: Vec::new(),
        ..shader.clone()
    };
    (bare(a) != bare(b)).then_some("other")
}

fn made(
    stage: &Stage,
    device: &ID3D12Device,
    root: &ID3D12RootSignature,
    keep: u16,
) -> Result<ID3D12PipelineState, Refusal> {
    let hash = &stage.shader.hash;
    let stock = stage.translated();
    if stage.quad || stage.fallback || stock.replaced {
        return Err(Refusal::BoundOther);
    }
    if stage.shader.container.is_empty() {
        return Err(Refusal::NoDxil);
    }
    let raw = larp_shader::emit::RrRaw { keep };
    let plain = || larp_shader::emit::translate_rr_raw(&stage.shader.container, raw);
    let first = if stage.lean { larp_shader::emit::with_promote_cbvs_disabled(plain) } else { plain() };
    let mut variant = first.map_err(|error| {
        tracing::warn!(%hash, keep, %error, "rr raw variant: does not translate, the stock program stays bound");
        Refusal::NoDxil
    })?;
    if abi_difference(&stock.host, &variant).is_some() && !stage.lean {
        // The stock program may be bound with nothing promoted.
        if let Ok(unpromoted) = larp_shader::emit::with_promote_cbvs_disabled(plain)
            && abi_difference(&stock.host, &unpromoted).is_none()
        {
            variant = unpromoted;
        }
    }
    if let Some(field) = abi_difference(&stock.host, &variant) {
        return Err(Refusal::Abi(field));
    }
    if variant.dxil.is_empty() {
        return Err(Refusal::NoDxil);
    }
    let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
        // SAFETY: a borrowed pointer the description never releases.
        pRootSignature: unsafe { std::mem::transmute_copy(root) },
        CS: D3D12_SHADER_BYTECODE { pShaderBytecode: variant.dxil.as_ptr().cast(), BytecodeLength: variant.dxil.len() },
        ..Default::default()
    };
    // SAFETY: the code and the root signature outlive the call.
    match unsafe { device.CreateComputePipelineState::<ID3D12PipelineState>(&desc) } {
        Ok(pso) => {
            crate::host::name(&pso, || format!("{hash} rr raw {keep:03x}"));
            Ok(pso)
        }
        Err(error) => {
            tracing::warn!(%hash, keep, %error, "rr raw variant: refused, the stock program stays bound");
            Err(Refusal::PsoRefused)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rrraw::state::{CULL, PROGRAMS};

    #[test]
    fn only_the_material_masks_may_run_the_titles_own_form_in_a_raw_frame() {
        let (raw, title, other) = (1, 2, 3);
        for program in PROGRAMS {
            assert!(served(program, raw, raw, title));
            assert_eq!(served(program, title, raw, title), program == MATERIAL);
            assert!(!served(program, other, raw, title));
        }
        assert_ne!(MATERIAL, CULL);
    }
}
