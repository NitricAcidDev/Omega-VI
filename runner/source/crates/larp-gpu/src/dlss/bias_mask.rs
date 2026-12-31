//! Isolate the two sources of DLSS history rejection when diagnosing shimmer.
//! Inspired by ZerefDragnee1l's LarpCity #1558. VODKA normally supplies the
//! title mask to SR and RR, with a luminance fallback only for RR.
//! Raw reflections go without the fallback: their lone bright samples need the
//! frames before them, or each one shows as a flickering speck (water at night).
//! `LARP_DLSS_BIAS_MASK=fallback` brings it back.

use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Policy {
    Auto,
    Disabled,
    Title,
    Fallback,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    None,
    Title,
    Luminance,
}

impl Policy {
    fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "0" | "off" | "false" => Self::Disabled,
            "title" => Self::Title,
            "fallback" => Self::Fallback,
            _ => Self::Auto,
        }
    }

    fn title_allowed(self) -> bool {
        matches!(self, Self::Auto | Self::Title)
    }

    fn select(self, rr: bool, title: bool, fallback: bool, raw: bool) -> Source {
        if title && self.title_allowed() {
            Source::Title
        } else if rr && fallback && (self == Self::Fallback || self == Self::Auto && !raw) {
            Source::Luminance
        } else {
            Source::None
        }
    }
}

fn policy() -> Policy {
    static MODE: OnceLock<Policy> = OnceLock::new();
    *MODE.get_or_init(|| Policy::parse(&std::env::var("LARP_DLSS_BIAS_MASK").unwrap_or_default()))
}

/// Live switch `rr_light_lines` (F1 > Advanced "Test: rr_light_lines", `OMEGA_RR_LIGHT_LINES`):
/// with raw reflections, Ray Reconstruction gets a mask of thin bright lines only (`line_bias` in
/// `rr/convert.rs`), so lit tubes and neon strips are not broken into dashes. Lone specks stay
/// out of it. Off by default until compared in the game.
static LIGHT_LINES: crate::playtest::Trial =
    crate::playtest::Trial::by_hand("rr_light_lines", "OMEGA_RR_LIGHT_LINES", false);

pub(crate) fn light_lines() -> bool {
    policy() == Policy::Auto && LIGHT_LINES.on()
}

pub(super) fn use_title() -> bool {
    policy().title_allowed()
}

// A readable glass pair is passed as the title mask after conversion.
// Without one, a generated texture can only be the luminance fallback.
fn needs_generated(mode: Policy, raw: bool, combining: bool) -> bool {
    combining || mode.select(true, false, true, raw) == Source::Luminance
}

pub(crate) fn generate(raw: bool, combining: bool) -> bool {
    static SKIP: OnceLock<bool> = OnceLock::new();
    !*SKIP.get_or_init(|| std::env::var("OMEGA_RR_SKIP_UNUSED_MASK").as_deref() == Ok("1"))
        || needs_generated(policy(), raw, combining)
}

pub(super) fn for_dispatch(
    rr: bool,
    title: Option<*mut c_void>,
    fallback: Option<*mut c_void>,
) -> Option<*mut c_void> {
    static SEEN: AtomicU32 = AtomicU32::new(0);
    let mode = policy();
    let raw = crate::rrraw::state::boot_mode();
    let mut source = mode.select(rr, title.is_some(), fallback.is_some(), raw);
    // With raw reflections the generated texture is the line mask when that is on.
    if source == Source::None && rr && raw && fallback.is_some() && light_lines() {
        source = Source::Luminance;
    }
    // At most one record per distinct path and source, even when RR toggles.
    let bit = 1 << (source as u32 + 3 * u32::from(rr));
    if SEEN.load(Relaxed) & bit == 0 && SEEN.fetch_or(bit, Relaxed) & bit == 0 {
        tracing::info!(rr, raw, ?mode, ?source, "DLSS: current color bias mask");
    }
    match source {
        Source::Title => title,
        Source::Luminance => fallback,
        Source::None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skip_only_when_dispatch_cannot_consume_the_generated_mask() {
        for mode in [Policy::Auto, Policy::Disabled, Policy::Title, Policy::Fallback] {
            for raw in [false, true] {
                assert!(needs_generated(mode, raw, true));
                if !needs_generated(mode, raw, false) {
                    for title in [false, true] {
                        assert_eq!(mode.select(true, title, true, raw), mode.select(true, title, false, raw));
                    }
                }
            }
        }
        assert!(!needs_generated(Policy::Auto, true, false));
        assert!(needs_generated(Policy::Fallback, true, false));
        assert!(needs_generated(Policy::Auto, false, false));
    }

    #[test]
    fn default_uses_the_title_then_rr_luminance() {
        for setting in ["", "1", "auto", "unexpected"] {
            let mode = Policy::parse(setting);
            for rr in [false, true] {
                assert_eq!(mode.select(rr, true, true, false), Source::Title);
                assert_eq!(mode.select(rr, false, false, false), Source::None);
            }
            assert_eq!(mode.select(true, false, true, false), Source::Luminance);
            assert_eq!(mode.select(false, false, true, false), Source::None);
        }
    }

    #[test]
    fn raw_reflections_drop_only_the_automatic_luminance_fallback() {
        assert_eq!(Policy::Auto.select(true, false, true, true), Source::None);
        assert_eq!(Policy::Auto.select(true, true, true, true), Source::Title);
        assert_eq!(Policy::Fallback.select(true, false, true, true), Source::Luminance);
    }

    #[test]
    fn isolation_does_not_silently_reenable_the_other_mask() {
        for setting in ["0", " OFF ", "false"] {
            let mode = Policy::parse(setting);
            assert!(!mode.title_allowed());
            assert_eq!(mode.select(true, true, true, false), Source::None);
            assert_eq!(mode.select(false, true, false, false), Source::None);
        }
        let title = Policy::parse("title");
        assert_eq!(title.select(true, false, true, false), Source::None);
        assert_eq!(title.select(false, true, false, false), Source::Title);
        let fallback = Policy::parse("fallback");
        assert!(!fallback.title_allowed());
        assert_eq!(fallback.select(true, true, true, false), Source::Luminance);
        assert_eq!(fallback.select(false, true, true, false), Source::None);
    }
}
