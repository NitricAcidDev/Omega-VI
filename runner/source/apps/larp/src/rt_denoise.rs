//! Omega: crisper ray-traced reflections. The title's stochastic-reflection
//! denoiser keeps its history long (ramp 8, blend 0.05) and clamps roughness low,
//! which shows as boiling, grainy reflections once Ray Reconstruction follows it.
//! The "Crisp" values here are a live reflection tuning from another project
//! (credited in the README, GPL-3.0-or-later, checked there against
//! this retail build): a shorter history ramp (the blend floor stays, so moonlit glitter does not pulse), a higher
//! roughness floor and 3x trace distance (fewer misses to the sky fallback).
//! With raw reflections the trace distance stays the title's own: its rays go to
//! Ray Reconstruction unfiltered, and large dark areas showed on open water with
//! the longer distance. `OMEGA_RT_DENOISE_FAR=1` keeps 3x there too.
//! Each global is written only while it holds the shipped value, so anything else
//! that changed it wins. Off unless `OMEGA_RT_DENOISE=1`: without it the title keeps its values.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
const SR_MIN_ALPHA2: usize = 0x06B4_DF00;
const SR_RAMP: usize = 0x06B4_DF48;
const SR_TRACE4: usize = 0x06B4_E010;
// Ultra global illumination row (stride 0x100 from the table at 0x06B4_D760, row 3).
const Q3: usize = 0x06B4_DA60;
const Q3_PROBE_SPACING: usize = Q3;
const Q3_PROBE_MULT: usize = Q3 + 0x04;
const Q3_PROBE_SCALE: usize = Q3 + 0x0C;

const STOCK_MIN_ALPHA2: [f32; 2] = [0.025, 0.05];
const STOCK_TRACE4: [f32; 4] = [75.0, 150.0, 75.0, 75.0];
const CRISP_MIN_ALPHA2: [f32; 2] = [0.05, 0.1];
const CRISP_TRACE4: [f32; 4] = [225.0, 450.0, 225.0, 225.0];

/// Ultra's screen-probe row as the title ships it (spacing, multiplier, scale)
/// and the thinner one larp-more-better runs with it. Reflections stay at full size.
const Q3_STOCK: (i32, i32, f32) = (8, 1, 4.0);
const Q3_THIN: (i32, i32, f32) = (32, 4, 2.0);

static WRITES: AtomicU32 = AtomicU32::new(0);

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

/// Writes `ours` over `stock` at `base + rva`, only while the title holds `stock`.
///
/// # Safety
/// `base` is the mapped title image and `rva` is `N` writable `f32`s.
unsafe fn swap<const N: usize>(base: usize, rva: usize, stock: [f32; N], ours: [f32; N]) {
    let at = (base + rva) as *mut f32;
    // SAFETY: the caller's contract.
    unsafe {
        let now: [f32; N] = std::array::from_fn(|i| at.add(i).read_volatile());
        if now.iter().zip(stock).all(|(a, b)| near(*a, b)) {
            for (i, v) in ours.iter().enumerate() {
                at.add(i).write_volatile(*v);
            }
            if WRITES.fetch_add(1, Relaxed) < 4 {
                tracing::info!(rva = format_args!("{rva:#x}"), "RT denoise: crisp reflection value written");
            }
        }
    }
}

/// Thins the Ultra probe row, only while the whole row is as shipped.
///
/// # Safety
/// As [`swap`], for the three words of the row.
unsafe fn thin_probes(base: usize) {
    // SAFETY: the caller's contract.
    unsafe {
        let ints = |rva: usize| ((base + rva) as *const i32).read_volatile();
        let scale = ((base + Q3_PROBE_SCALE) as *const f32).read_volatile();
        if ints(Q3_PROBE_SPACING) == Q3_STOCK.0 && ints(Q3_PROBE_MULT) == Q3_STOCK.1 && near(scale, Q3_STOCK.2) {
            ((base + Q3_PROBE_SPACING) as *mut i32).write_volatile(Q3_THIN.0);
            ((base + Q3_PROBE_MULT) as *mut i32).write_volatile(Q3_THIN.1);
            ((base + Q3_PROBE_SCALE) as *mut f32).write_volatile(Q3_THIN.2);
            tracing::info!("RT denoise: Ultra probe row thinned (full-size reflections kept)");
        }
    }
}

/// Whether a switch that is off by default was turned on.
fn chosen(raw: Option<&str>) -> bool {
    raw.map(str::trim).is_some_and(|v| !v.is_empty() && v != "0" && !v.eq_ignore_ascii_case("off"))
}

/// Keeps more history against grain with `OMEGA_RT_DENOISE_HISTORY=1`. Without it the tuning is shorter and sharper.
fn long_history() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| chosen(std::env::var("OMEGA_RT_DENOISE_HISTORY").ok().as_deref()))
}

/// A history ramp asked for with `OMEGA_RT_DENOISE_RAMP` (1 to 8, 8 being the
/// title's own), to compare how much reflections trail behind moving things.
fn ramp_of(raw: Option<&str>) -> Option<f32> {
    raw?.trim().parse::<u8>().ok().filter(|n| (1..=8).contains(n)).map(f32::from)
}

/// The asked-for ramp, else 5 with the longer history and 3 without it.
fn ramp(long: bool, asked: Option<f32>) -> f32 {
    asked.unwrap_or(if long { 5.0 } else { 3.0 })
}

fn asked_ramp() -> Option<f32> {
    static ASKED: std::sync::OnceLock<Option<f32>> = std::sync::OnceLock::new();
    *ASKED.get_or_init(|| ramp_of(std::env::var("OMEGA_RT_DENOISE_RAMP").ok().as_deref()))
}

fn thin_probes_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !std::env::var("OMEGA_THIN_PROBES").is_ok_and(|v| v.trim() == "0"))
}

fn far_in_raw() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| chosen(std::env::var("OMEGA_RT_DENOISE_FAR").ok().as_deref()))
}

/// The trace distances to replace and what to write: with raw reflections the
/// title's own again, in case ours went in before those were set up.
fn trace_swap(raw: bool, far_in_raw: bool) -> ([f32; 4], [f32; 4]) {
    if raw && !far_in_raw { (CRISP_TRACE4, STOCK_TRACE4) } else { (STOCK_TRACE4, CRISP_TRACE4) }
}

fn tick(base: usize) {
    // SAFETY: the retail image (the hash was checked), whose globals these are.
    unsafe {
        let long = long_history();
        swap(base, SR_RAMP, [8.0], [ramp(long, asked_ramp())]);
        // The longer history keeps the title's own blend floor, against grain.
        if !long {
            swap(base, SR_MIN_ALPHA2, STOCK_MIN_ALPHA2, CRISP_MIN_ALPHA2);
        }
        let (from, to) = trace_swap(larp_hle::beer::armed(), far_in_raw());
        swap(base, SR_TRACE4, from, to);
        if thin_probes_on() {
            thin_probes(base);
        }
    }
}

/// Starts the tuning thread on the retail build with `OMEGA_RT_DENOISE=1`.
pub fn start(blake3_hex: &str, base: usize) {
    if !blake3_hex.eq_ignore_ascii_case(BUILD) || !chosen(std::env::var("OMEGA_RT_DENOISE").ok().as_deref()) {
        return;
    }
    let started = std::thread::Builder::new().name("omega-rt-denoise".to_owned()).spawn(move || {
        loop {
            tick(base);
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    });
    if let Err(error) = started {
        tracing::warn!("RT denoise: thread did not start: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tuning_is_off_unless_chosen() {
        for off in [None, Some(""), Some(" "), Some("0"), Some(" 0 "), Some("off")] {
            assert!(!chosen(off), "{off:?}");
        }
        for on in ["1", " 1 ", "on"] {
            assert!(chosen(Some(on)), "{on:?}");
        }
    }

    #[test]
    fn writes_only_over_the_shipped_values() {
        let mut mem = vec![0f32; 8];
        let base = mem.as_mut_ptr() as usize;
        mem[0] = 8.0;
        unsafe { swap(base, 0, [8.0], [3.0]) };
        assert_eq!(mem[0], 3.0);
        mem[1] = 5.0;
        unsafe { swap(base, 4, [8.0], [3.0]) };
        assert_eq!(mem[1], 5.0);
    }

    #[test]
    fn an_asked_ramp_wins_and_junk_does_not() {
        assert_eq!(ramp(false, None), 3.0);
        assert_eq!(ramp(true, None), 5.0);
        assert_eq!(ramp(true, ramp_of(Some(" 1 "))), 1.0);
        for junk in [None, Some(""), Some("0"), Some("9"), Some("2.5"), Some("off")] {
            assert_eq!(ramp_of(junk), None, "{junk:?}");
        }
    }

    #[test]
    fn raw_reflections_keep_the_title_trace_distance() {
        assert_eq!(trace_swap(true, false), (CRISP_TRACE4, STOCK_TRACE4));
        for (raw, far) in [(false, false), (false, true), (true, true)] {
            assert_eq!(trace_swap(raw, far), (STOCK_TRACE4, CRISP_TRACE4));
        }
    }

    #[test]
    fn crisp_values_stay_in_range() {
        assert!(CRISP_MIN_ALPHA2.iter().all(|a| (0.005..=0.5).contains(a)));
        assert!(CRISP_TRACE4.iter().zip(STOCK_TRACE4).all(|(c, s)| (c / s - 3.0).abs() < 1e-4));
    }
}
