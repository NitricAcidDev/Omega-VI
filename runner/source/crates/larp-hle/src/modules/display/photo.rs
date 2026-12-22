use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, GetDC, GetDIBits, HDC, ReleaseDC, SelectObject,
};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClientRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
};

/// The time now (UTC) as `YYYY-MM-DD HH-MM-SS`, safe in a file name.
pub(super) fn stamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs()) as i64;
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Days to a civil date (H. Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02} {:02}-{:02}-{:02}", rest / 3_600, rest % 3_600 / 60, rest % 60)
}

/// Our largest shown top-level window: the one the title draws into.
fn window() -> Option<HWND> {
    struct Best {
        pid: u32,
        window: HWND,
        area: i64,
    }
    unsafe extern "system" fn each(window: HWND, data: LPARAM) -> i32 {
        // SAFETY: `data` is the `Best` below, alive for the call.
        let best = unsafe { &mut *(data as *mut Best) };
        let mut pid = 0u32;
        // SAFETY: plain queries of a window the system just named.
        unsafe {
            GetWindowThreadProcessId(window, &mut pid);
            if pid == best.pid && IsWindowVisible(window) != 0 && IsIconic(window) == 0 {
                let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                if GetClientRect(window, &mut r) != 0 {
                    let area = i64::from(r.right - r.left) * i64::from(r.bottom - r.top);
                    if area > best.area {
                        (best.area, best.window) = (area, window);
                    }
                }
            }
        }
        1
    }
    // SAFETY: our own process id.
    let mut best = Best { pid: unsafe { GetCurrentProcessId() }, window: std::ptr::null_mut(), area: 0 };
    // SAFETY: the callback reads `best` only during the call.
    unsafe { EnumWindows(Some(each), &mut best as *mut Best as LPARAM) };
    (!best.window.is_null()).then_some(best.window)
}

#[link(name = "user32")]
unsafe extern "system" {
    fn PrintWindow(window: HWND, dc: HDC, flags: u32) -> i32;
}

/// `PW_CLIENTONLY | PW_RENDERFULLCONTENT`: the client area as the window draws it, its
/// swap chain's picture included, whatever covers it on the screen.
const CLIENT_AS_DRAWN: u32 = 0x1 | 0x2;

/// The window's client area as the window draws it, top-down BGRA rows: drawn into a
/// bitmap of ours (PrintWindow), so a window over the game is not in the photo.
fn grab(window: HWND) -> Result<(u32, u32, Vec<u8>), &'static str> {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: our own window.
    if unsafe { GetClientRect(window, &mut r) } == 0 {
        return Err("the window's size is not known");
    }
    let (width, height) = (r.right - r.left, r.bottom - r.top);
    if width <= 0 || height <= 0 {
        return Err("the window is empty");
    }
    // SAFETY: our window's DC and objects of our own, all let go below. The window draws
    // itself into the bitmap (PrintWindow): a copy of the screen took whatever window was
    // in front of the game (tested 2026-11-30: a browser over the game was saved).
    unsafe {
        let screen = GetDC(window);
        if screen.is_null() {
            return Err("the window could not be read");
        }
        let memory = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let old = SelectObject(memory, bitmap);
        let copied = PrintWindow(window, memory, CLIENT_AS_DRAWN) != 0;
        SelectObject(memory, old);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut pixels = vec![0u8; width as usize * height as usize * 4];
        let rows = if copied {
            GetDIBits(screen, bitmap, 0, height as u32, pixels.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS)
        } else {
            0
        };
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(window, screen);
        if rows != height {
            return Err("the window could not be copied");
        }
        Ok((width as u32, height as u32, pixels))
    }
}

/// An 8-bit RGB PNG of `bgra` (top-down rows of `width` pixels), its
/// image data stored without compression.
pub(super) fn png(width: u32, height: u32, bgra: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity((width as usize * 3 + 1) * height as usize);
    for row in bgra.chunks_exact(width as usize * 4).take(height as usize) {
        raw.push(0);
        for px in row.chunks_exact(4) {
            raw.extend_from_slice(&[px[2], px[1], px[0]]);
        }
    }
    let mut z = vec![0x78, 0x01];
    let mut blocks = raw.chunks(65_535).peekable();
    if raw.is_empty() {
        z.extend_from_slice(&[1, 0, 0, 0xff, 0xff]);
    }
    while let Some(block) = blocks.next() {
        z.push(u8::from(blocks.peek().is_none()));
        let len = block.len() as u16;
        z.extend_from_slice(&len.to_le_bytes());
        z.extend_from_slice(&(!len).to_le_bytes());
        z.extend_from_slice(block);
    }
    z.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    header.extend_from_slice(&[8, 2, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &header);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

pub(super) fn crc32(bytes: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in bytes {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

pub(super) fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for part in bytes.chunks(5_552) {
        for &x in part {
            a += u32::from(x);
            b += a;
        }
        (a, b) = (a % 65_521, b % 65_521);
    }
    (b << 16) | a
}
use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{OnceLock, atomic::{AtomicBool, AtomicU64, Ordering}, mpsc},
    time::{Duration, SystemTime},
};

static DESTINATION: OnceLock<PathBuf> = OnceLock::new();
static CAPTURING: AtomicBool = AtomicBool::new(false);
static SEQUENCE: AtomicU64 = AtomicU64::new(0);

pub(super) fn configure(storage: &Path, game: &Path, title_id: u32) {
    // The album is named for the game's title (its manifest's display name), the folder it
    // is installed in only when the manifest has none.
    let title = std::fs::read_to_string(game.parent().unwrap_or(Path::new(".")).join("MicrosoftGame.config")).ok()
        .and_then(|manifest| crate::discord::title_name(&manifest));
    let name: String = title.as_deref().map(std::ffi::OsStr::new).or_else(|| game.parent().and_then(Path::file_name))
        .unwrap_or_default().to_string_lossy().chars()
        .filter(|c| !c.is_control() && !r#"<>:"/\|?*"#.contains(*c)).collect();
    let name = name.trim_matches([' ', '.']);
    let fallback = format!("{title_id:08X}");
    let dest = std::env::var_os("OMEGA_PHOTOS_DIR").filter(|dir| !dir.is_empty())
        .map(PathBuf::from).unwrap_or_else(|| {
            let pictures = std::env::var_os("OMEGA_PICTURES_DIR").filter(|dir| !dir.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join("Pictures"));
            // A prefix keeps Windows device names usable as album names.
            let reserved = name.split('.').next().unwrap_or_default().to_ascii_uppercase();
            let name = if name.is_empty() { fallback } else if
                matches!(reserved.as_str(), "CON" | "PRN" | "AUX" | "NUL")
                || ((reserved.starts_with("COM") || reserved.starts_with("LPT")) && reserved.len() == 4)
            { format!("_{name}") } else { name.into() };
            pictures.join("Omega VI").join(name)
        });
    if DESTINATION.set(dest.clone()).is_err() || std::env::var("OMEGA_PHONE_PHOTO_EXPORT").as_deref() == Ok("0") {
        return;
    }
    let storage = storage.to_owned();
    let mut exported = phone_files(&storage);
    if let Err(error) = std::thread::Builder::new().name("omega-phone-photos".into()).spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(200));
            let current = phone_files(&storage);
            exported.retain(|path, _| current.contains_key(path));
            for (path, version) in current {
                if exported.get(&path) == Some(&version) { continue; }
                match copy_phone_photo(&path, &dest) {
                    Ok(true) => { exported.insert(path, version); }
                    Ok(false) => {}
                    Err(error) => {
                        tracing::warn!(%error, "phone photo export will retry");
                        std::thread::sleep(Duration::from_secs(2));
                    }
                }
            }
        }
    }) {
        tracing::warn!(%error, "could not start phone photo export");
    }
}

fn phone_files(storage: &Path) -> HashMap<PathBuf, (u64, SystemTime)> {
    fs::read_dir(storage).into_iter().flatten().flatten().filter_map(|entry| {
        if !entry.file_name().to_str()?.starts_with("GA411_") || !entry.file_type().ok()?.is_file() {
            return None;
        }
        let metadata = entry.metadata().ok()?;
        Some((entry.path(), (metadata.len(), metadata.modified().ok()?)))
    }).collect()
}

fn phone_jpeg(bytes: &[u8]) -> Option<&[u8]> {
    let start = bytes.windows(3).position(|marker| marker == [0xff, 0xd8, 0xff])?;
    let jpeg = &bytes[start..];
    let end = jpeg.windows(2).rposition(|marker| marker == [0xff, 0xd9])? + 2;
    (end > 4).then_some(&jpeg[..end])
}

fn copy_phone_photo(source: &Path, dest: &Path) -> io::Result<bool> {
    // Share readers and deletion, but wait for the title to finish writing.
    const SHARE_READ_AND_DELETE: u32 = 0x1 | 0x4;
    let file = match OpenOptions::new().read(true).share_mode(SHARE_READ_AND_DELETE).open(source) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound || error.raw_os_error() == Some(32) => return Ok(false),
        Err(error) => return Err(error),
    };
    const MAX_PHOTO: u64 = 32 * 1024 * 1024;
    let mut bytes = Vec::new();
    file.take(MAX_PHOTO + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_PHOTO { return Ok(false); }
    let Some(jpeg) = phone_jpeg(&bytes) else { return Ok(false); };
    let (_, path) = save(dest, "Phone", "jpg", jpeg)?;
    tracing::info!(path = %path.display(), "phone photo exported");
    Ok(true)
}

fn save(dest: &Path, kind: &str, extension: &str, bytes: &[u8]) -> io::Result<(String, PathBuf)> {
    fs::create_dir_all(dest)?;
    loop {
        let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let id = format!("{kind} {} {}-{sequence}", stamp(), std::process::id());
        let path = dest.join(format!("{id}.{extension}"));
        match File::create_new(&path) {
            Ok(mut file) => {
                if let Err(error) = file.write_all(bytes) {
                    drop(file);
                    let _ = fs::remove_file(&path);
                    return Err(error);
                }
                return Ok((id, path));
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
}

pub(super) fn take() -> Result<(String, PathBuf), &'static str> {
    let dest = DESTINATION.get().ok_or("the photos folder is unavailable")?;
    let window = window().ok_or("no game window is shown")? as usize;
    if CAPTURING.swap(true, Ordering::AcqRel) { return Err("another capture is in progress"); }
    let (send, receive) = mpsc::channel();
    if std::thread::Builder::new().name("omega-photo-studio".into()).spawn(move || {
        // The presented frame first: the picture at the output size, the upscaler and the
        // rest in it, without the runner's own panel (`OMEGA_PHOTO_EXPORT_FRAME=0` keeps
        // the window copy). The window copy is the way out when no frame comes.
        let from_frame = !std::env::var("OMEGA_PHOTO_EXPORT_FRAME").is_ok_and(|v| v.trim() == "0");
        let frame = if from_frame {
            match larp_gpu::capture::photo::capture_png() {
                Ok((_, bytes)) => Some(save(dest, "Photo Studio", "png", &bytes)
                    .map_err(|_| "the photo could not be written")),
                Err(why) => {
                    tracing::warn!(%why, "Photo Studio: no presented frame, copying the window");
                    None
                }
            }
        } else {
            None
        };
        let result = frame.unwrap_or_else(|| grab(window as HWND).and_then(|(width, height, bgra)|
            save(dest, "Photo Studio", "png", &png(width, height, &bgra))
                .map_err(|_| "the photo could not be written")));
        let _ = send.send(result);
        CAPTURING.store(false, Ordering::Release);
    }).is_err() {
        CAPTURING.store(false, Ordering::Release);
        return Err("could not start the capture worker");
    }
    receive.recv_timeout(Duration::from_secs(8)).unwrap_or(Err("the capture did not finish in time"))
}

#[cfg(test)]
mod tests {
    use super::phone_jpeg;

    #[test]
    fn extracts_only_complete_jpeg_from_gallery_record() {
        let record = [0, 0, 0xff, 0xd8, 0xff, 7, 0xff, 0xd9, 0, 0];
        assert_eq!(phone_jpeg(&record), Some(&record[2..8]));
        assert_eq!(phone_jpeg(&record[..7]), None);
        assert_eq!(phone_jpeg(&record[..2]), None);
    }
}
