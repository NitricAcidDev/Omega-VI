//! The picture size the game's streaming goes by.
//!
//! The game asks for textures, detailed models and detailed people by how many pixels they cover:
//! the distance at which it asks for one goes with the picture's height. The console draws 1440
//! lines. At 720 lines every one of those distances is half the console's, so a finer texture, or
//! a person's own textures, are asked for twice as late, and at speed they are seen arriving.
//!
//! Here the streaming is told the console's height when the picture has fewer lines. Nothing is
//! drawn at another size, and no setting changes. A picture with 1440 lines or more is left as it
//! is, and so are small views (mirrors, screens in the world). When the card's memory gets short
//! (streaming pressure 2 or more) every view keeps its own size until memory has been free again for
//! [`CALM_FRAMES`]: the pressure's own thinning comes first, and the two do not take turns. `OMEGA_CONSOLE_STREAM_SIZE=0` turns it off; a number is the height to use.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};

/// Lines the Series X version draws.
const CONSOLE_LINES: u32 = 1440;
/// Lines of its output: with the upscaler's texture bias the mip bands go by this many.
const CONSOLE_OUTPUT: f32 = 2160.0;

struct Place {
    /// `MipCounts::view`: field of view, aspect, width of the main view.
    view: usize,
    /// The samplers' global mip bias, minus the upscaler's scale in powers of two.
    bias: usize,
    lines: u32,
}

static PLACE: OnceLock<Place> = OnceLock::new();
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static SAID: AtomicU64 = AtomicU64::new(0);
/// Calm frames left before the console's size is told again, after a shortage of card memory.
static WAIT: AtomicU32 = AtomicU32::new(0);
const CALM_FRAMES: u32 = 1800;

/// [`WAIT`] after a frame with streaming pressure `level`.
fn wait_after(wait: u32, level: u32) -> u32 {
    match level {
        0 => wait.saturating_sub(1),
        1 => wait,
        _ => CALM_FRAMES,
    }
}

/// The switch: none for off, else the lines to count at least.
fn lines(value: Option<&str>) -> Option<u32> {
    match value.map(str::trim) {
        Some("0" | "off" | "false" | "no") => None,
        Some(v) => Some(v.parse().ok().filter(|n| (360..=2160).contains(n)).unwrap_or(CONSOLE_LINES)),
        None => Some(CONSOLE_LINES),
    }
}

/// The size to count for a view of `size`, the main view being `main_width` wide with `aspect`.
///
/// The upscaler's bias makes the mip bands finer by the same factor in height. An upscaler with a
/// larger factor than the console's would then ask for more than the console does: the height
/// stops where the two together reach the console's output.
fn counted(size: (u32, u32), main_width: u32, aspect: f32, bias: f32, lines: u32) -> (u32, u32) {
    let (w, h) = size;
    if w == 0 || h == 0 || w < main_width || !((w as f32 / h as f32) / aspect - 1.0).abs().lt(&0.02) {
        return size;
    }
    let finer = (-bias).exp2();
    let most = if finer.is_finite() && finer > 1.0 { (CONSOLE_OUTPUT / finer).round() as u32 } else { u32::MAX };
    let to = lines.min(most);
    if h >= to {
        return size;
    }
    ((f64::from(w) * f64::from(to) / f64::from(h)).round() as u32, to)
}

extern "system" fn scale(fov: f32, width: u32, height: u32) -> f32 {
    // SAFETY: set by the detour before any title code runs: the function as it was.
    let original: extern "system" fn(f32, u32, u32) -> f32 =
        unsafe { std::mem::transmute(ORIGINAL.load(Ordering::Acquire)) };
    let Some(p) = PLACE.get() else { return original(fov, width, height) };
    // SAFETY: the exact build's mapped, aligned globals.
    let (aspect, main_width, bias) = unsafe {
        (
            ((p.view + 4) as *const f32).read_volatile(),
            ((p.view + 8) as *const u32).read_volatile(),
            (p.bias as *const f32).read_volatile(),
        )
    };
    let real = (width, height);
    // Only a guide: two views at once may each count a frame.
    if width == main_width {
        let wait = wait_after(WAIT.load(Ordering::Relaxed), larp_hle::cardmem::pressure_level());
        WAIT.store(wait, Ordering::Relaxed);
    }
    let told = if WAIT.load(Ordering::Relaxed) == 0 { counted(real, main_width, aspect, bias, p.lines) } else { real };
    if width == main_width {
        larp_gpu::arrival::view(real, told);
        let key = u64::from(width) << 48 | u64::from(height) << 32 | u64::from(told.0) << 16 | u64::from(told.1);
        if SAID.swap(key, Ordering::Relaxed) != key {
            tracing::info!(width, height, told_width = told.0, told_height = told.1, bias, "stream size: the main view");
        }
    }
    original(fov, told.0, told.1)
}

pub(super) fn install(hash: &str, base: usize) {
    let Some(lines) = lines(std::env::var("OMEGA_CONSOLE_STREAM_SIZE").ok().as_deref()) else {
        tracing::info!("stream size: off, streaming goes by the size drawn");
        return;
    };
    let Some((f, m)) = larp_game::hooks::hooks(hash).and_then(|h| h.stream_scale.zip(h.mip_counts)) else {
        tracing::warn!("stream size: not known for this build");
        return;
    };
    let _ = PLACE.set(Place { view: base + m.view, bias: base + m.mip_bias, lines });
    // SAFETY: the table is for this exact image (its hash), mapped at `base`; the entry is compared
    // and no title code runs yet. The hook has the function's signature.
    match unsafe { larp_loader::detour(base + f.rva, f.entry, f.rip_relative, scale as *const () as usize, &ORIGINAL) } {
        Ok(()) => tracing::info!(lines, "stream size: installed"),
        Err(e) => tracing::warn!("stream size: unchanged: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDE: f32 = 16.0 / 9.0;

    #[test]
    fn a_smaller_picture_counts_as_the_consoles() {
        let quality = -(1.5f32.log2());
        assert_eq!(counted((1280, 720), 1280, WIDE, quality, 1440), (2560, 1440));
        assert_eq!(counted((1920, 1080), 1920, WIDE, 0.0, 1440), (2560, 1440));
        assert_eq!(counted((2560, 1440), 2560, WIDE, quality, 1440), (2560, 1440));
        assert_eq!(counted((3840, 2160), 3840, WIDE, 0.0, 1440), (3840, 2160));
        // Performance: the bands already count twice the lines.
        assert_eq!(counted((960, 540), 960, WIDE, -1.0, 1440), (1920, 1080));
    }

    #[test]
    fn small_and_square_views_keep_their_size() {
        assert_eq!(counted((512, 288), 1280, WIDE, 0.0, 1440), (512, 288));
        assert_eq!(counted((2048, 2048), 1280, WIDE, 0.0, 1440), (2048, 2048));
        assert_eq!(counted((0, 0), 0, f32::NAN, 0.0, 1440), (0, 0));
        assert_eq!(counted((1280, 720), 1280, f32::NAN, 0.0, 1440), (1280, 720));
    }

    #[test]
    fn short_memory_keeps_the_real_size_until_it_has_been_calm() {
        assert_eq!(wait_after(0, 0), 0);
        assert_eq!(wait_after(0, 1), 0);
        assert_eq!(wait_after(0, 2), CALM_FRAMES);
        assert_eq!(wait_after(CALM_FRAMES, 1), CALM_FRAMES);
        assert_eq!((0..CALM_FRAMES).fold(CALM_FRAMES, |w, _| wait_after(w, 0)), 0);
    }

    #[test]
    fn the_switch() {
        assert_eq!(lines(None), Some(1440));
        assert_eq!(lines(Some("0")), None);
        assert_eq!(lines(Some("off")), None);
        assert_eq!(lines(Some("1")), Some(1440));
        assert_eq!(lines(Some("1080")), Some(1080));
    }
}
