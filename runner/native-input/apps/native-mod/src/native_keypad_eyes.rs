//! Where a safe's keypad has its highlight, read from the picture: the highlighted key is the one bright outline among
//! dim ones. The game's window is copied without what lies over it (our dot), a few times a second while a keypad is up.

use std::ffi::c_void;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use windows_sys::Win32::Graphics::Gdi::{BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, HDC, SelectObject};

use crate::native_keypad::Seen;

#[link(name = "user32")]
unsafe extern "system" {
    fn PrintWindow(window: *mut c_void, dc: HDC, flags: u32) -> i32;
}

/// `PW_CLIENTONLY | PW_RENDERFULLCONTENT`: the inside, as the compositor has it.
const INSIDE: u32 = 3;
/// Between looks, and how long after the last asking they go on.
const BETWEEN: Duration = Duration::from_millis(80);
const ASKED_FOR: Duration = Duration::from_secs(1);
/// Each of red, green and blue of a lit outline is above this; an unlit one's is under 80.
const BRIGHT: u8 = 130;

struct State {
    seen: Option<Seen>,
    asked: Option<Instant>,
    looking: bool,
}

static STATE: Mutex<State> = Mutex::new(State { seen: None, asked: None, looking: false });

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The last sight of the highlight. Asking keeps the looking going.
pub fn look() -> Option<Seen> {
    let mut s = state();
    s.asked = Some(Instant::now());
    if !s.looking {
        s.looking = std::thread::Builder::new().name("keypad eyes".into()).spawn(run).is_ok();
    }
    s.seen
}

fn run() {
    let mut told = false;
    loop {
        {
            let mut s = state();
            if s.asked.is_none_or(|at| at.elapsed() > ASKED_FOR) {
                (s.looking, s.seen) = (false, None);
                return;
            }
        }
        if let Some((window, (width, height))) = crate::window::in_front() {
            let when = Instant::now();
            let found = copy(window, width, height, |pixels| find(pixels, width as usize, height as usize)).flatten();
            if let Some(([x, y], [w, h])) = found {
                let high = height as f32;
                state().seen = Some(Seen { at: [(x - width as f32 / 2.0) / high, (y - high / 2.0) / high], size: [w / high, h / high], when });
                if !told {
                    told = true;
                    tracing::info!(x, y, w, h, "native input: the keypad's highlight is read from the picture");
                }
            }
        }
        std::thread::sleep(BETWEEN);
    }
}

/// `read` of the window's inside as blue, green, red, any; top row first.
fn copy<T>(window: *mut c_void, width: i32, height: i32, read: impl FnOnce(&[u8]) -> T) -> Option<T> {
    crate::window::in_real_pixels(|| {
        // SAFETY: a memory picture of this size, made, filled, read and freed here.
        unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            if dc.is_null() {
                return None;
            }
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: width, biHeight: -height, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let picture = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            let mut out = None;
            if !picture.is_null() && !bits.is_null() {
                let was = SelectObject(dc, picture);
                if PrintWindow(window, dc, INSIDE) != 0 {
                    GdiFlush();
                    out = Some(read(std::slice::from_raw_parts(bits.cast::<u8>(), width as usize * height as usize * 4)));
                }
                SelectObject(dc, was);
            }
            if !picture.is_null() {
                DeleteObject(picture);
            }
            DeleteDC(dc);
            out
        }
    })
}

/// The lit key in the middle of the picture, as its centre and size in pixels: a bright outline about twice as wide as
/// high, closed on all four sides.
fn find(pixels: &[u8], width: usize, height: usize) -> Option<([f32; 2], [f32; 2])> {
    let high = height as f32;
    let reach = (high * 0.3) as usize;
    let (left, top) = ((width / 2).saturating_sub(reach), (height / 2).saturating_sub(reach));
    let (wide, tall) = ((width / 2 + reach).min(width) - left, (height / 2 + reach).min(height) - top);
    let mut lit: Vec<bool> = (0..wide * tall)
        .map(|i| {
            let at = ((top + i / wide) * width + left + i % wide) * 4;
            pixels[at..at + 3].iter().all(|&c| c > BRIGHT)
        })
        .collect();
    let (mut best, mut most, mut group) = (None, 0, Vec::new());
    for start in 0..lit.len() {
        if !std::mem::take(&mut lit[start]) {
            continue;
        }
        group.clear();
        group.push(start);
        let mut next = 0;
        while let Some(&i) = group.get(next) {
            next += 1;
            let (x, y) = (i % wide, i / wide);
            for ny in y.saturating_sub(1)..(y + 2).min(tall) {
                for nx in x.saturating_sub(1)..(x + 2).min(wide) {
                    if std::mem::take(&mut lit[ny * wide + nx]) {
                        group.push(ny * wide + nx);
                    }
                }
            }
        }
        if group.len() <= most {
            continue;
        }
        let xs = || group.iter().map(|&i| i % wide);
        let ys = || group.iter().map(|&i| i / wide);
        let (x0, x1, y0, y1) = (xs().min()?, xs().max()?, ys().min()?, ys().max()?);
        let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
        let shaped = (high * 0.025..high * 0.12).contains(&(w as f32)) && (1.6..2.5).contains(&(w as f32 / h as f32));
        if !shaped {
            continue;
        }
        // How much of each side has a lit pixel within a few of the edge.
        let near = 3;
        let mut sides = [vec![false; w], vec![false; w], vec![false; h], vec![false; h]];
        for &i in &group {
            let (x, y) = (i % wide - x0, i / wide - y0);
            sides[0][x] |= y < near;
            sides[1][x] |= y + near >= h;
            sides[2][y] |= x < near;
            sides[3][y] |= x + near >= w;
        }
        if sides.iter().any(|side| side.iter().filter(|&&s| s).count() * 10 < side.len() * 6) {
            continue;
        }
        most = group.len();
        best = Some(([(left + x0) as f32 + w as f32 / 2.0, (top + y0) as f32 + h as f32 / 2.0], [w as f32, h as f32]));
    }
    best
}

#[cfg(test)]
mod tests {
    use super::find;

    /// A dark picture with outlines of the grey given, each at (x, y) and 48 by 24.
    fn picture(keys: &[(usize, usize, u8)]) -> Vec<u8> {
        let mut pixels = vec![20u8; 1920 * 1080 * 4];
        for &(left, top, grey) in keys {
            for y in 0..24 {
                for x in 0..48 {
                    if y < 2 || y >= 22 || x < 2 || x >= 46 {
                        pixels[((top + y) * 1920 + left + x) * 4..][..3].fill(grey);
                    }
                }
            }
        }
        pixels
    }

    #[test]
    fn the_lit_key_is_found_among_dim_ones() {
        let found = find(&picture(&[(904, 425, 70), (966, 530, 200), (1027, 530, 70)]), 1920, 1080);
        assert_eq!(found, Some(([990.0, 542.0], [48.0, 24.0])));
        assert_eq!(find(&picture(&[(904, 425, 70)]), 1920, 1080), None);
    }

    /// `KEYPAD_SHOT`: a screen 1920 by 1080 as raw blue, green, red, any.
    #[test]
    #[ignore = "needs a picture of the game"]
    fn a_real_picture() {
        let pixels = std::fs::read(std::env::var("KEYPAD_SHOT").expect("KEYPAD_SHOT")).unwrap();
        println!("{:?}", find(&pixels, 1920, 1080));
    }
}
