//! Samplers as the host describes them, from the console's sampler
//! description (`CreateSamplerX`), which names the hardware's sampler
//! fields. (Immediate samplers in shader code come decoded with the
//! translation.)

use windows::Win32::Graphics::Direct3D12::*;

/// The fields both forms share.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Fields {
    /// Point 0, bilinear 1, anisotropic point 2, anisotropic bilinear 3.
    mag: u32,
    min: u32,
    /// None 0, point 1, linear 2.
    mip: u32,
    /// Plain 0, minimum 1, maximum 2.
    mode: u32,
    /// Host address modes.
    address: [u32; 3],
    anisotropy: u32,
    /// Host comparison function.
    compare: u32,
    min_lod: f32,
    max_lod: f32,
    bias: f32,
    border: [f32; 4],
}

impl Fields {
    fn host(&self) -> D3D12_SAMPLER_DESC {
        let linear = |f: u32| u32::from(f == 1 || f == 3);
        // Anisotropic point with one tap reads one texel: a point sampler.
        // As an anisotropic one the host would smooth it. (larp-more-better)
        let one_tap = self.mag == 2 && self.min == 2 && self.anisotropy <= 1;
        let aniso = !one_tap && (self.mag >= 2 || self.min >= 2);
        // The console compares when the instruction says so, with the
        // sampler's function; the host needs a comparison sampler for that.
        // A sampler given a real test (less ... greater-or-equal) is one;
        // never, always and none are plain samplers.
        const LESS: u32 = 2;
        const GREATER_EQUAL: u32 = 7;
        let compares = (LESS..=GREATER_EQUAL).contains(&self.compare);
        let reduction = match self.mode {
            1 => 2,
            2 => 3,
            _ => u32::from(compares),
        };
        let filter = if aniso {
            0x55
        } else {
            linear(self.min) << 4 | linear(self.mag) << 2 | u32::from(self.mip == 2)
        };
        D3D12_SAMPLER_DESC {
            Filter: D3D12_FILTER((reduction << 7 | filter) as i32),
            AddressU: D3D12_TEXTURE_ADDRESS_MODE(self.address[0] as i32),
            AddressV: D3D12_TEXTURE_ADDRESS_MODE(self.address[1] as i32),
            AddressW: D3D12_TEXTURE_ADDRESS_MODE(self.address[2] as i32),
            // Tequila 94e3ef8: leave LARP_MIP_BIAS to the shared host policy.
            MipLODBias: self.bias,
            MaxAnisotropy: if aniso {
                self.anisotropy.clamp(1, 16)
            } else {
                1
            },
            ComparisonFunc: D3D12_COMPARISON_FUNC(self.compare.max(1) as i32),
            BorderColor: self.border,
            MinLOD: self.min_lod,
            // Without a mip filter the console samples mip 0 only.
            MaxLOD: if self.mip == 0 {
                self.min_lod
            } else {
                self.max_lod
            },
        }
    }
}

/// What becomes of the bias the title sets for its upscaler: the second LOD
/// bias word of its samplers (word 12), chosen with the option
/// `texture_sharpness` or `LARP_SECONDARY_MIP_BIAS`.
///
/// The title leaves the primary bias (word 11) at 0 and writes
/// `log2(render / output) - 1` into word 12 of its numbered material
/// samplers. That is NVIDIA's recommended bias for DLSS, and the title uses it
/// with every upscaler, its own included. The samplers its code makes for
/// post-processing carry 0. A `manual_mip_bias` other than 0 takes the place
/// of the formula, in the same word. So word 12 does not stack on another
/// bias: without it, materials are sampled for the render size and look
/// blurry once upscaled.
///
/// When the render scale changes, the title makes these samplers again with
/// the new value, so nothing here has to rewrite descriptors.
///
/// The numbers are the option's (`larp_game::settings`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum UpscalerBias {
    /// Word 12 as the title gives it: textures one level sharper than the
    /// output size alone calls for.
    Sharp = 0,
    /// One level softer and never above 0, which is `log2(render / output)`:
    /// the level the output size calls for. Fine repeating textures (metal
    /// grating, woven fabric) shimmer less (#3849, #3960).
    Soft = 1,
    /// Word 12 ignored, as in the 0.9.0 pre-releases and before 0.7.7.
    Off = 2,
}

/// The mode unless another is asked for.
const DEFAULT_UPSCALER_BIAS: UpscalerBias = UpscalerBias::Sharp;

/// The mode [`ask_texture_sharpness`] was given last.
static ASKED: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(DEFAULT_UPSCALER_BIAS as u8);

/// Chooses how much of the title's upscaler bias its textures get: 0 all of
/// it, 1 one level less, 2 none. Given by `larp_hle::settings` when it loads,
/// before the title runs. Read once, with the first sampler, so a later call
/// changes nothing until the next start.
pub fn ask_texture_sharpness(mode: u32) {
    ASKED.store(UpscalerBias::from_number(mode) as u8, std::sync::atomic::Ordering::Relaxed);
}

/// The number [`ask_texture_sharpness`] takes for a word of
/// `LARP_SECONDARY_MIP_BIAS`. `None`: it names no mode.
pub fn parse_texture_sharpness(word: &str) -> Option<u32> {
    UpscalerBias::parse(word).map(|mode| mode as u32)
}

impl UpscalerBias {
    /// The mode a value names, with the words the switch took when it was on
    /// or off only. `None`: a value that names no mode.
    fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "sharp" | "1" | "on" | "true" | "yes" => Some(Self::Sharp),
            "soft" => Some(Self::Soft),
            "off" | "0" | "false" | "no" => Some(Self::Off),
            _ => None,
        }
    }

    /// The mode of a number, the default for one that is none.
    fn from_number(mode: u32) -> Self {
        match mode {
            0 => Self::Sharp,
            1 => Self::Soft,
            2 => Self::Off,
            _ => DEFAULT_UPSCALER_BIAS,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Sharp => "sharp",
            Self::Soft => "soft",
            Self::Off => "off",
        }
    }

    /// What this mode makes of word 12, within the console field's signed 1.4
    /// range. Only a negative value is the upscaler's: a positive one (none
    /// was seen) is a sampler's own blur and is added whole unless off.
    fn of(self, secondary: f32) -> f32 {
        let given = if secondary.is_finite() { secondary } else { 0.0 };
        let taken = match self {
            Self::Off => return 0.0,
            // Before the clamp, so that Ultra Performance (-2.585) gives
            // log2(1/3) and not -1.
            Self::Soft if given < 0.0 => (given + 1.0).min(0.0),
            Self::Sharp | Self::Soft => given,
        };
        taken.clamp(-2.0, 31.0 / 16.0)
    }

    /// Whether this mode takes an upscaler bias from `words`.
    fn takes(self, words: &[u32; 27]) -> bool {
        let secondary = f32::from_bits(words[12]);
        self != Self::Off && secondary.is_finite() && secondary < 0.0
    }
}

/// The mode for this run, logged once, when the first sampler is made.
fn upscaler_bias() -> UpscalerBias {
    static MODE: std::sync::OnceLock<UpscalerBias> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| {
        let mode = UpscalerBias::from_number(ASKED.load(std::sync::atomic::Ordering::Relaxed).into());
        tracing::info!(mode = mode.name(), "sampler: the title's upscaler LOD bias (texture_sharpness, LARP_SECONDARY_MIP_BIAS)");
        mode
    })
}

/// Whether the title's `manual_mip_bias` was other than 0 at the start.
static MANUAL_BIAS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Says what the title's `manual_mip_bias` is at the start of the run (`None`:
/// its default, 0). Given by `larp_hle::settings` like
/// [`ask_texture_sharpness`]. A change in the menu while the title runs is not
/// told: programs are chosen once.
pub fn ask_manual_mip_bias(bias: Option<f64>) {
    MANUAL_BIAS.store(bias.is_some_and(|b| b != 0.0), std::sync::atomic::Ordering::Relaxed);
}

/// Whether the title's material samplers carry its upscaler bias whole: Sharp,
/// with no level bias of the player's own (`manual_mip_bias`, a number in
/// `LARP_MIP_BIAS`). A bundled replacement that takes that bias back for some of
/// its reads is right only then (`crate::shader_replace`). Fixes the mode for
/// the run, like a first sampler, but not the anisotropy.
pub fn upscaler_bias_is_whole() -> bool {
    whole(upscaler_bias(), MANUAL_BIAS.load(std::sync::atomic::Ordering::Relaxed), crate::mip_bias::by_hand())
}

fn whole(mode: UpscalerBias, manual: bool, offset: bool) -> bool {
    mode == UpscalerBias::Sharp && !manual && !offset
}

/// The levels of anisotropic filtering that can be asked for. 0 leaves the
/// title's own (2x to 8x), 1 is none: only the levels of detail are blended.
const ANISO_LEVELS: [u32; 6] = [0, 1, 2, 4, 8, 16];

/// The level unless another is asked for.
const DEFAULT_ANISO: u32 = 16;

/// What [`ask_aniso`] was given last.
static ASKED_ANISO: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(DEFAULT_ANISO);

/// Chooses the level the title's anisotropic samplers filter at: 1, 2, 4, 8 or
/// 16 (the default), or 0 for its own. Given like [`ask_texture_sharpness`], but
/// read once with the device: the static samplers are part of the pipelines.
pub fn ask_aniso(level: u32) {
    let level = if ANISO_LEVELS.contains(&level) { level } else { DEFAULT_ANISO };
    ASKED_ANISO.store(level, std::sync::atomic::Ordering::Relaxed);
}

/// The level a word of `LARP_ANISO_16` or of the settings file names, with the
/// words of the time when it was only 16x or the title's own. `None`: no level.
pub fn parse_aniso(word: &str) -> Option<u32> {
    match word.trim().to_ascii_lowercase().as_str() {
        "game" | "0" | "off" | "false" | "no" => Some(0),
        "none" => Some(1),
        "2x" => Some(2),
        "4x" => Some(4),
        "8x" => Some(8),
        "16x" | "1" | "on" | "true" | "yes" => Some(16),
        _ => None,
    }
}

/// The level this run filters at, logged once.
pub(crate) fn aniso() -> u32 {
    static LEVEL: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *LEVEL.get_or_init(|| {
        let level = ASKED_ANISO.load(std::sync::atomic::Ordering::Relaxed);
        tracing::info!(level, "sampler: anisotropic filtering, 0 the title's own (anisotropic_filtering, LARP_ANISO_16)");
        level
    })
}

/// `level` in the identities of the stored pipelines. The title's own and 16x
/// keep the numbers from when they were the only two, and so what is stored.
pub(crate) fn aniso_mark(level: u32) -> u8 {
    match level {
        0 => 0,
        16 => 1,
        1 => 255,
        other => other as u8,
    }
}

/// The anisotropy of a sampler with this `D3D12_FILTER`, `own` the title's:
/// `level` for every one that filters anisotropically already, however little.
/// Others stay as they are: point, linear, comparison, minimum and maximum
/// ones. The choice of samplers is larp-more-better's.
pub(crate) fn ratio(filter: u32, own: u32, level: u32) -> u32 {
    if level != 0 && filter == D3D12_FILTER_ANISOTROPIC.0 as u32 { level } else { own }
}

/// `desc`, a sampler the title makes while it runs, with the anisotropy asked
/// for. `pipeline::samplers::asked` does it for the static ones.
pub(crate) fn filtered(mut desc: D3D12_SAMPLER_DESC) -> D3D12_SAMPLER_DESC {
    desc.MaxAnisotropy = ratio(desc.Filter.0 as u32, desc.MaxAnisotropy, aniso());
    desc
}

/// What [`ask_texture_filtering`] was given last.
static ASKED_HIGH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Chooses whether the material textures the title filters without anisotropy
/// get it too (off by default). Given and read like [`ask_texture_sharpness`].
pub fn ask_texture_filtering(high: bool) {
    ASKED_HIGH.store(high, std::sync::atomic::Ordering::Relaxed);
}

/// Whether this run filters every material texture anisotropically, logged once.
pub fn texture_filtering_high() -> bool {
    static HIGH: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *HIGH.get_or_init(|| {
        let high = ASKED_HIGH.load(std::sync::atomic::Ordering::Relaxed);
        tracing::info!(high, "sampler: anisotropic filtering for every material texture (texture_filtering, OMEGA_TEXTURE_FILTERING)");
        high
    })
}

/// `desc`, made from the console's `words`, as an anisotropic sampler when it
/// is a material's and only bilinear or trilinear. The title marks its material
/// samplers with its upscaler bias in word 12, at every render size; what it
/// samples for post-processing, tables and shadows has none and stays.
pub(crate) fn material_filtered(desc: D3D12_SAMPLER_DESC, words: &[u32; 27]) -> D3D12_SAMPLER_DESC {
    if !texture_filtering_high() {
        return desc;
    }
    let raised = material_at(desc, words, aniso());
    if raised.Filter != desc.Filter {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| tracing::info!(filter = desc.Filter.0, level = raised.MaxAnisotropy, "sampler: a material sampler without anisotropy gets it"));
    }
    raised
}

fn material_at(mut desc: D3D12_SAMPLER_DESC, words: &[u32; 27], level: u32) -> D3D12_SAMPLER_DESC {
    let bias = f32::from_bits(words[12]);
    let linear = desc.Filter == D3D12_FILTER_MIN_MAG_MIP_LINEAR || desc.Filter == D3D12_FILTER_MIN_MAG_LINEAR_MIP_POINT;
    if level != 1 && linear && bias.is_finite() && bias < 0.0 && desc.MinLOD < desc.MaxLOD {
        desc.Filter = D3D12_FILTER_ANISOTROPIC;
        // The title's own level is not known for these.
        desc.MaxAnisotropy = if level == 0 { DEFAULT_ANISO } else { level };
    }
    desc
}

/// What this run's samplers are made with: the sharpness as
/// [`ask_texture_sharpness`] takes it and the level as [`ask_aniso`] does.
/// Fixes both for the run, like a first sampler.
pub fn sampler_options() -> (u32, u32) {
    (upscaler_bias() as u32, aniso())
}

/// The part of [`sampler_options`] that changes pipelines, for the name of a
/// record of the pipelines made ([`aniso_mark`]).
pub fn sampler_pipeline_mark() -> u8 {
    aniso_mark(aniso())
}

/// `host` with its static samplers as the title's pipelines are given them, for
/// a pipeline made from it outside of `HostPipeline`, as offline preparation does.
pub fn with_asked_samplers(mut host: larp_shader::emit::HostShader) -> larp_shader::emit::HostShader {
    host.static_samplers = crate::pipeline::samplers::asked(&host.static_samplers);
    host
}

/// Whether [`console`] gives the sampler of `words` the title's upscaler bias,
/// so that `crate::mip_bias` does not add the same curve again.
pub(crate) fn takes_upscaler_bias(words: &[u32; 27]) -> bool {
    upscaler_bias().takes(words)
}

/// The most distinct values of word 12 logged by [`note_secondary`].
const SEEN_MOST: usize = 32;

/// Logs each distinct word 12 the title asks for once, with the primary bias
/// it came with and the result. A change of the render scale brings a new one.
fn note_secondary(primary: f32, secondary: f32, mode: UpscalerBias) {
    static SEEN: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(Vec::new());
    if secondary == 0.0 {
        return;
    }
    let mut seen = SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let bits = secondary.to_bits();
    if seen.len() >= SEEN_MOST || seen.contains(&bits) {
        return;
    }
    seen.push(bits);
    tracing::info!(
        primary,
        secondary,
        mode = mode.name(),
        result = level_bias(primary, secondary, mode),
        "sampler: the title gave a secondary LOD bias (word 12)"
    );
}

/// Combine the title's two bias fields before the shared host policy runs,
/// preserving a lone primary (including -0).
fn level_bias(primary: f32, secondary: f32, mode: UpscalerBias) -> f32 {
    let primary = if primary.is_finite() { primary } else { 0.0 };
    let secondary = mode.of(secondary);
    let sum = if secondary == 0.0 { primary } else { primary + secondary };
    sum.clamp(D3D12_MIP_LOD_BIAS_MIN, D3D12_MIP_LOD_BIAS_MAX)
}

/// The console's sampler description (27 words): flags, magnification,
/// minification, mip and depth filters, filter mode, three address modes,
/// minimum and maximum LOD, LOD bias, secondary bias, anisotropy, its bias
/// and threshold, comparison, border color, then tuning words.
pub(crate) fn console(words: &[u32; 27]) -> D3D12_SAMPLER_DESC {
    console_with(words, upscaler_bias())
}

/// [`console`] with the upscaler bias mode given, so tests don't depend on the
/// environment they run in.
fn console_with(words: &[u32; 27], mode: UpscalerBias) -> D3D12_SAMPLER_DESC {
    let f = |i: usize| f32::from_bits(words[i]);
    Fields {
        mag: words[1],
        min: words[2],
        mip: words[3],
        mode: words[5],
        address: [words[6], words[7], words[8]],
        min_lod: f(9),
        max_lod: f(10),
        bias: {
            note_secondary(f(11), f(12), mode);
            level_bias(f(11), f(12), mode)
        },
        anisotropy: words[13],
        compare: words[16],
        border: [f(17), f(18), f(19), f(20)],
    }
    .host()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODES: [UpscalerBias; 3] = [UpscalerBias::Sharp, UpscalerBias::Soft, UpscalerBias::Off];

    #[test]
    fn upscaler_bias_is_whole_only_in_sharp_without_a_bias_by_hand() {
        for mode in MODES {
            for (manual, offset) in [(false, false), (true, false), (false, true), (true, true)] {
                assert_eq!(whole(mode, manual, offset), mode == UpscalerBias::Sharp && !manual && !offset);
            }
        }
    }

    /// Sharp takes both words before the shared host policy, off keeps the
    /// primary bias alone.
    #[test]
    fn combine_bias_words_before_host_policy() {
        let mut words = [0; 27];
        for (primary, secondary, sharp, soft, off) in [
            (0.0f32, -1.5f32, -1.5f32, -0.5f32, 0.0f32),
            (-0.25, -2.0, -2.25, -1.25, -0.25),
            (-0.0, -0.0, -0.0, -0.0, -0.0),
            (-0.0, -1.0, -1.0, -0.0, -0.0),
            // A positive secondary bias is not the upscaler's.
            (1.0, 31.0 / 16.0, 2.9375, 2.9375, 1.0),
            (1.0, 3.0, 2.9375, 2.9375, 1.0),
            (f32::NAN, -4.0, -2.0, -2.0, 0.0),
            (0.5, f32::INFINITY, 0.5, 0.5, 0.5),
            (0.5, f32::NEG_INFINITY, 0.5, 0.5, 0.5),
            (f32::NEG_INFINITY, f32::NAN, 0.0, 0.0, 0.0),
            (15.0, 1.0, D3D12_MIP_LOD_BIAS_MAX, D3D12_MIP_LOD_BIAS_MAX, 15.0),
            (-15.0, -2.0, D3D12_MIP_LOD_BIAS_MIN, D3D12_MIP_LOD_BIAS_MIN, -15.0),
            (f32::MAX, 0.0, D3D12_MIP_LOD_BIAS_MAX, D3D12_MIP_LOD_BIAS_MAX, D3D12_MIP_LOD_BIAS_MAX),
        ] {
            words[11] = primary.to_bits();
            words[12] = secondary.to_bits();
            for (mode, expected) in MODES.into_iter().zip([sharp, soft, off]) {
                assert_eq!(
                    console_with(&words, mode).MipLODBias.to_bits(),
                    expected.to_bits(),
                    "{mode:?} {primary} {secondary}"
                );
            }
        }
    }

    /// The bias of each mode at each DLSS mode, from the word 12 the title
    /// writes there.
    #[test]
    fn each_mode_follows_the_render_scale() {
        for (scale, sharp, soft) in [
            (1.0f32, -1.0f32, 0.0f32),    // DLAA
            (2.0 / 3.0, -1.585, -0.585),  // Quality
            (0.58, -1.786, -0.786),       // Balanced
            (0.5, -2.0, -1.0),            // Performance
            (1.0 / 3.0, -2.0, -1.585),    // Ultra Performance, at the field's end
        ] {
            let title = scale.log2() - 1.0;
            for (mode, expected) in MODES.into_iter().zip([sharp, soft, 0.0]) {
                let bias = level_bias(0.0, title, mode);
                assert!((bias - expected).abs() < 1e-3, "{mode:?} at {scale}: {bias}");
            }
            assert!((level_bias(0.0, title, UpscalerBias::Soft) - scale.log2()).abs() < 1e-3);
        }
    }

    #[test]
    fn the_switch_takes_its_modes_and_the_old_words() {
        for (words, mode) in [
            (&["sharp", "1", "on", "true", "yes", " Sharp ", "1 ", "Yes\r\n"][..], Some(UpscalerBias::Sharp)),
            (&["soft", "SOFT", " soft\t"][..], Some(UpscalerBias::Soft)),
            (&["off", "0", "false", "no", "OFF", " 0 "][..], Some(UpscalerBias::Off)),
            (&["", "  ", "2", "-0.5", "auto", "softer"][..], None),
        ] {
            for word in words {
                assert_eq!(UpscalerBias::parse(word), mode, "{word:?}");
            }
        }
        for mode in MODES {
            assert_eq!(UpscalerBias::parse(mode.name()), Some(mode));
            assert_eq!(UpscalerBias::from_number(mode as u32), mode);
            assert_eq!(parse_texture_sharpness(mode.name()), Some(mode as u32));
        }
    }

    fn sampler(mag: u32, min: u32, anisotropy: u32, change: impl FnOnce(&mut [u32; 27])) -> D3D12_SAMPLER_DESC {
        let mut words = [0; 27];
        (words[1], words[2], words[3], words[13]) = (mag, min, 2, anisotropy);
        words[10] = 12.0f32.to_bits();
        change(&mut words);
        console_with(&words, UpscalerBias::Sharp)
    }

    #[test]
    fn a_level_is_for_what_the_title_filters_anisotropically_and_nothing_else() {
        let ratios = |desc: D3D12_SAMPLER_DESC| {
            [0, 16].map(|level| ratio(desc.Filter.0 as u32, desc.MaxAnisotropy, level))
        };
        for (mag, min) in [(3, 3), (1, 3), (3, 1), (2, 3), (2, 1)] {
            for own in [1, 2, 4, 8, 16] {
                let desc = sampler(mag, min, own, |_| ());
                assert_eq!(ratios(desc), [own, 16], "{mag} {min} {own}");
                // A lower level takes the title's down to it as well.
                for level in [1, 2, 4, 8] {
                    assert_eq!(ratio(desc.Filter.0 as u32, desc.MaxAnisotropy, level), level);
                }
            }
        }
        // Clamped ones too.
        assert_eq!(ratios(sampler(3, 3, 4, |w| w[6..9].fill(3))), [4, 16]);
        for (what, desc) in [
            ("trilinear", sampler(1, 1, 4, |_| ())),
            ("point", sampler(0, 0, 4, |_| ())),
        ] {
            assert_eq!(ratios(desc), [1, 1], "{what}");
        }
        for (what, desc) in [
            ("comparison", sampler(3, 3, 4, |w| w[16] = 4)),
            ("minimum", sampler(3, 3, 4, |w| w[5] = 1)),
            ("maximum", sampler(3, 3, 4, |w| w[5] = 2)),
        ] {
            assert_eq!(ratios(desc), [4, 4], "{what}");
        }
    }

    #[test]
    fn the_levels_have_words_and_marks_of_their_own() {
        for (word, level) in [("game", 0), ("none", 1), ("2x", 2), (" 4X ", 4), ("8x", 8), ("16x", 16)] {
            assert_eq!(parse_aniso(word), Some(level), "{word}");
        }
        // What the switch took when it was on or off only.
        for (word, level) in [("off", 0), ("0", 0), ("no", 0), ("on", 16), ("1", 16), ("true", 16)] {
            assert_eq!(parse_aniso(word), Some(level), "{word}");
        }
        for word in ["", "2", "3x", "32x", "high"] {
            assert_eq!(parse_aniso(word), None, "{word:?}");
        }
        assert_eq!((aniso_mark(0), aniso_mark(16)), (0, 1), "stored pipelines keep their identity");
        let marks: std::collections::HashSet<_> = ANISO_LEVELS.map(aniso_mark).into();
        assert_eq!(marks.len(), ANISO_LEVELS.len());
    }

    #[test]
    fn high_filtering_is_for_linear_material_samplers_alone() {
        let made = |mag, min, mip, bias: f32, level, change: fn(&mut [u32; 27])| {
            let mut words = [0u32; 27];
            (words[1], words[2], words[3], words[13]) = (mag, min, mip, 4);
            (words[10], words[12]) = (12.0f32.to_bits(), bias.to_bits());
            change(&mut words);
            let desc = console_with(&words, UpscalerBias::Off);
            let out = material_at(desc, &words, level);
            assert_eq!((out.MipLODBias, out.MinLOD, out.MaxLOD), (desc.MipLODBias, desc.MinLOD, desc.MaxLOD));
            (out.Filter != desc.Filter, out.MaxAnisotropy)
        };
        for mip in [1, 2] {
            for (level, given) in [(0, 16), (2, 2), (8, 8), (16, 16)] {
                assert_eq!(made(1, 1, mip, -1.0, level, |_| ()), (true, given));
            }
            assert_eq!(made(1, 1, mip, -1.0, 1, |_| ()), (false, 1), "no anisotropy asked for");
        }
        for (what, kept) in [
            ("not a material's", made(1, 1, 2, 0.0, 16, |_| ())),
            ("a blur of its own", made(1, 1, 2, 1.0, 16, |_| ())),
            ("no number", made(1, 1, 2, f32::NAN, 16, |_| ())),
            ("point", made(0, 0, 2, -1.0, 16, |_| ())),
            ("linear one way", made(1, 0, 2, -1.0, 16, |_| ())),
            ("one level", made(1, 1, 0, -1.0, 16, |_| ())),
            ("comparison", made(1, 1, 2, -1.0, 16, |w| w[16] = 4)),
            ("minimum", made(1, 1, 2, -1.0, 16, |w| w[5] = 1)),
        ] {
            assert_eq!(kept, (false, 1), "{what}");
        }
        assert_eq!(made(3, 3, 2, -1.0, 16, |_| ()), (false, 4), "anisotropic already");
    }

    #[test]
    fn an_anisotropic_point_sampler_with_one_tap_is_a_point_sampler() {
        for own in [0, 1] {
            for (mip, filter) in [(1, D3D12_FILTER_MIN_MAG_MIP_POINT), (2, D3D12_FILTER_MIN_MAG_POINT_MIP_LINEAR)] {
                let desc = sampler(2, 2, own, |w| w[3] = mip);
                assert_eq!((desc.Filter, desc.MaxAnisotropy), (filter, 1));
                assert_eq!(ratio(desc.Filter.0 as u32, desc.MaxAnisotropy, 16), 1);
            }
        }
        // Without a mip filter it reads its first mip, as every sampler does.
        let flat = sampler(2, 2, 1, |w| (w[3], w[9], w[10]) = (0, 2.0f32.to_bits(), 9.0f32.to_bits()));
        assert_eq!((flat.Filter, flat.MinLOD, flat.MaxLOD), (D3D12_FILTER_MIN_MAG_MIP_POINT, 2.0, 2.0));
        // The rest of it stays, its bias too.
        let own = sampler(2, 2, 1, |w| (w[9], w[10], w[11]) = (1.0f32.to_bits(), 9.0f32.to_bits(), (-0.5f32).to_bits()));
        assert_eq!((own.MinLOD, own.MaxLOD, own.MipLODBias), (1.0, 9.0, -0.5));
        let more = sampler(2, 2, 2, |_| ());
        assert_eq!((more.Filter, more.MaxAnisotropy), (D3D12_FILTER_ANISOTROPIC, 2));
    }

    #[test]
    fn textures_are_sharp_unless_asked() {
        assert_eq!(DEFAULT_UPSCALER_BIAS, UpscalerBias::Sharp);
        assert_eq!(UpscalerBias::from_number(u32::MAX), UpscalerBias::Sharp);
    }

    #[test]
    fn only_a_negative_word_12_in_use_is_the_upscalers() {
        let mut words = [0; 27];
        for (secondary, upscaler) in [
            (-1.5f32, true),
            (-4.0, true),
            (0.0, false),
            (-0.0, false),
            (0.5, false),
            (f32::NAN, false),
            (f32::NEG_INFINITY, false),
        ] {
            words[12] = secondary.to_bits();
            for mode in MODES {
                assert_eq!(mode.takes(&words), upscaler && mode != UpscalerBias::Off, "{mode:?} {secondary}");
            }
        }
    }

    #[test]
    fn console_passes_title_bias_to_the_shared_policy_unchanged() {
        let mut words = [0; 27];
        words[10] = 8.0f32.to_bits();
        for filters in [[1, 1, 2], [3, 3, 2], [0, 0, 1], [1, 1, 0]] {
            words[1..=3].copy_from_slice(&filters);
            for bias in [-1.5f32, -0.0, 0.5] {
                words[11] = bias.to_bits();
                for mode in MODES {
                    assert_eq!(console_with(&words, mode).MipLODBias.to_bits(), words[11]);
                }
            }
        }
    }
}
