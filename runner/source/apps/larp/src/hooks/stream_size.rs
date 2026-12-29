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

use std::cell::Cell;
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
static FILL: AtomicUsize = AtomicUsize::new(0);
/// Where a scanned view keeps its part of the 3840x2160 value: the range of detailed models.
const VIEW_RANGE: usize = 0xC2C;

thread_local! {
    /// By how much the range of detailed models is short of the console's in the view being
    /// filled on this thread, as the last [`scale`] found it.
    static RANGE: Cell<f32> = const { Cell::new(1.0) };
}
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

/// What the range of detailed models still lacks once the bands count `told` for a view of `size`.
///
/// The range goes by the picture's area alone, without the upscaler's bias. The bias we set for
/// DLSS already takes the bands of a 720 line picture to the console's, so they are told nothing,
/// and the range stayed at half the console's.
fn range_more(size: (u32, u32), told: (u32, u32), main_width: u32, aspect: f32, lines: u32) -> f32 {
    let to = counted(size, main_width, aspect, 0.0, lines);
    if told.1 == 0 || to.1 <= told.1 {
        return 1.0;
    }
    (to.1 as f32 / told.1 as f32).powi(2)
}

extern "system" fn fill(view: usize, source: usize) {
    // SAFETY: set by the detour before any title code runs: the function as it was, which returns
    // nothing.
    let original: extern "system" fn(usize, usize) = unsafe { std::mem::transmute(FILL.load(Ordering::Acquire)) };
    RANGE.set(1.0);
    original(view, source);
    // 1 too where the title left the view as it was, without asking for the scale.
    let more = RANGE.replace(1.0);
    if more > 1.0 {
        // SAFETY: the view the title has just filled, on the thread that filled it.
        unsafe {
            let range = (view + VIEW_RANGE) as *mut f32;
            range.write(range.read() * more);
        }
    }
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
    let calm = WAIT.load(Ordering::Relaxed) == 0;
    let told = if calm { counted(real, main_width, aspect, bias, p.lines) } else { real };
    let more = if calm { range_more(real, told, main_width, aspect, p.lines) } else { 1.0 };
    RANGE.set(more);
    if width == main_width {
        larp_gpu::arrival::view(real, told);
        let key = u64::from(width) << 48 | u64::from(height) << 32 | u64::from(told.0) << 16 | u64::from(told.1);
        if SAID.swap(key, Ordering::Relaxed) != key {
            tracing::info!(
                width, height, told_width = told.0, told_height = told.1, bias,
                model_range = format_args!("x{:.2}", more.sqrt()), "stream size: the main view"
            );
        }
    }
    original(fov, told.0, told.1)
}

pub(super) fn install(hash: &str, base: usize) {
    let Some(lines) = lines(std::env::var("OMEGA_CONSOLE_STREAM_SIZE").ok().as_deref()) else {
        tracing::info!("stream size: off, streaming goes by the size drawn");
        return;
    };
    let Some(((f, m), v)) = larp_game::hooks::hooks(hash).and_then(|h| h.stream_scale.zip(h.mip_counts).zip(h.stream_view)) else {
        tracing::warn!("stream size: not known for this build");
        return;
    };
    let _ = PLACE.set(Place { view: base + m.view, bias: base + m.mip_bias, lines });
    // SAFETY: the table is for this exact image (its hash), mapped at `base`; the entry is compared
    // and no title code runs yet. The hook has the function's signature.
    match unsafe { larp_loader::detour(base + f.rva, f.entry, f.rip_relative, scale as *const () as usize, &ORIGINAL) } {
        Ok(()) => tracing::info!(lines, "stream size: installed"),
        Err(e) => {
            tracing::warn!("stream size: unchanged: {e}");
            return;
        }
    }
    // SAFETY: as above.
    if let Err(e) = unsafe { larp_loader::detour(base + v.rva, v.entry, v.rip_relative, fill as *const () as usize, &FILL) } {
        tracing::warn!("stream size: the range of detailed models is unchanged: {e}");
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
    fn the_range_of_models_reaches_the_consoles_whatever_the_bias() {
        // DLSS Quality with its own bias, as in play: the bands are at the console's, the range is not.
        let (real, bias) = ((1280, 720), -1.584_962_5);
        let told = counted(real, 1280, WIDE, bias, 1440);
        assert_eq!(told, real);
        assert_eq!(range_more(real, told, 1280, WIDE, 1440), 4.0);
        // Where the bands count more lines, only the rest is added.
        assert_eq!(range_more((960, 540), (1920, 1080), 960, WIDE, 1440), (1440.0f32 / 1080.0).powi(2));
        assert_eq!(range_more((2560, 1440), (2560, 1440), 2560, WIDE, 1440), 1.0);
        assert_eq!(range_more((3840, 2160), (3840, 2160), 3840, WIDE, 1440), 1.0);
        assert_eq!(range_more((512, 288), (512, 288), 1280, WIDE, 1440), 1.0, "a mirror");
        assert_eq!(range_more((0, 0), (0, 0), 0, f32::NAN, 1440), 1.0);
    }

    /// The title's fill reads the scale and keeps it; the range is raised behind it, the rest is not.
    #[test]
    fn only_the_range_of_the_view_is_raised() {
        extern "system" fn title(view: usize, source: usize) {
            // SAFETY: the test's own view.
            unsafe {
                for at in [0xC28, VIEW_RANGE, 0xC30] {
                    ((view + at) as *mut f32).write(0.25);
                }
            }
            RANGE.set(f32::from_bits(source as u32));
        }
        FILL.store(title as *const () as usize, Ordering::Release);
        let mut view = vec![0f32; 0x400];
        fill(view.as_mut_ptr() as usize, 4.0f32.to_bits() as usize);
        assert_eq!([view[0xC28 / 4], view[VIEW_RANGE / 4], view[0xC30 / 4]], [0.25, 1.0, 0.25]);
        assert_eq!(RANGE.get(), 1.0);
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
