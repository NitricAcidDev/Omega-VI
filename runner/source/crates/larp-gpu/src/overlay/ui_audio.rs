use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    /// The selection moved, or another tab: `TABS`.
    Move,
    /// Something chosen: `ENTER`.
    Choose,
    /// Back, or quit: `BACK`.
    Back,
    /// Settings put back to their defaults: `RESET`.
    Reset,
    /// A setting's value changed: `CHANGE VALUE`.
    Change,
    /// The F1 menu closed over the game: `CLOSE MENU`.
    Close,
}

const ALL: [Sound; 6] = [Sound::Move, Sound::Choose, Sound::Back, Sound::Reset, Sound::Change, Sound::Close];
/// The files' rate (Opus always decodes at 48 kHz here).
const RATE: u32 = 48_000;
/// How loud they play: a quarter.
const VOLUME: f32 = 0.25;
/// TABS and CHANGE VALUE play this much higher, and as much shorter: resampled once, when they are made.
const PITCH_UP: f32 = 1.5;
/// CLOSE MENU plays at this share of [`VOLUME`].
const CLOSE_QUIETER: f32 = 0.75;
/// The most samples one Opus packet holds at 48 kHz (120 ms).
const LONGEST_PACKET: usize = 5760;

/// The packets of the Ogg stream `bytes`, and the last page's granule position (the samples
/// in all, the pre-skip included). `None` when a page is cut short.
fn packets(bytes: &[u8]) -> Option<(Vec<Vec<u8>>, u64)> {
    let (mut packets, mut current, mut granule, mut at) = (Vec::new(), Vec::new(), 0u64, 0usize);
    while at < bytes.len() {
        let page = bytes.get(at..)?;
        if page.get(..4)? != b"OggS" {
            return None;
        }
        granule = u64::from_le_bytes(*page.get(6..14)?.first_chunk()?);
        let segments = usize::from(*page.get(26)?);
        let table = page.get(27..27 + segments)?;
        let mut body = 27 + segments;
        for &len in table {
            let len = usize::from(len);
            current.extend_from_slice(page.get(body..body + len)?);
            body += len;
            if len < 255 {
                packets.push(std::mem::take(&mut current));
            }
        }
        at += body;
    }
    Some((packets, granule))
}

/// The mono Ogg Opus file `ogg` as samples at [`RATE`], the pre-skip left out.
pub(crate) fn decoded(ogg: &[u8]) -> Option<Vec<f32>> {
    let (packets, granule) = packets(ogg)?;
    let head = packets.first().filter(|p| p.starts_with(b"OpusHead"))?;
    let channels = usize::from(*head.get(9)?);
    let pre_skip = usize::from(u16::from_le_bytes(*head.get(10..12)?.first_chunk()?));
    let mut decoder = opus_pure::OpusDecoder::new(RATE as i32, channels).ok()?;
    let mut samples = Vec::new();
    let mut frame = vec![0f32; LONGEST_PACKET * channels];
    // After the head and the tags, the audio.
    for packet in packets.iter().skip(2) {
        let n = decoder.decode(packet, LONGEST_PACKET, &mut frame).ok()?;
        // Mixed to one channel.
        samples.extend(frame[..n * channels].chunks_exact(channels).map(|c| c.iter().sum::<f32>() / channels as f32));
    }
    let end = usize::try_from(granule).ok()?.min(samples.len());
    Some(samples.get(pre_skip.min(end)..end)?.to_vec())
}

/// `samples` played `factor` times faster (higher by as much): each new sample the mean of
/// the old ones it spans, so that the faster play does not alias.
pub(crate) fn pitched(samples: &[f32], factor: f32) -> Vec<f32> {
    let count = (samples.len() as f32 / factor) as usize;
    (0..count)
        .map(|i| {
            let from = (i as f32 * factor) as usize;
            let to = (((i + 1) as f32 * factor) as usize).clamp(from + 1, samples.len());
            samples[from.min(samples.len() - 1)..to].iter().sum::<f32>() / (to - from).max(1) as f32
        })
        .collect()
}

/// What [`wav`] writes before the samples.
#[cfg(windows)]
const WAV_HEADER: usize = 44;

/// `samples` at `volume` as a 16-bit mono WAV file in memory, played at `rate`.
fn wav(samples: &[f32], rate: u32, volume: f32) -> Vec<u8> {
    let data = u32::try_from(samples.len() * 2).unwrap_or(0);
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend(b"RIFF");
    out.extend((36 + data).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(rate.to_le_bytes());
    out.extend((rate * 2).to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(data.to_le_bytes());
    for &v in samples {
        out.extend((((v * volume).clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16).to_le_bytes());
    }
    out
}

/// The sound's WAV file; empty when its file does not decode.
pub(crate) fn made(sound: Sound) -> Vec<u8> {
    let ogg = match sound {
        Sound::Move => super::ui_sounds::TABS,
        Sound::Choose => super::ui_sounds::ENTER,
        Sound::Back => super::ui_sounds::BACK,
        Sound::Reset => super::ui_sounds::RESET,
        Sound::Change => super::ui_sounds::CHANGE,
        Sound::Close => super::ui_sounds::CLOSE,
    };
    let pitch = if matches!(sound, Sound::Move | Sound::Change) { PITCH_UP } else { 1.0 };
    match decoded(ogg).map(|samples| if pitch == 1.0 { samples } else { pitched(&samples, pitch) }) {
        Some(samples) if !samples.is_empty() => wav(&samples, RATE, VOLUME * if sound == Sound::Close { CLOSE_QUIETER } else { 1.0 }),
        _ => {
            tracing::warn!(?sound, "UI sounds: a sound did not decode");
            Vec::new()
        }
    }
}

/// The WAV files, made the first time they are asked for.
fn sounds() -> &'static [Vec<u8>; 6] {
    static SOUNDS: OnceLock<[Vec<u8>; 6]> = OnceLock::new();
    SOUNDS.get_or_init(|| ALL.map(made))
}

/// Makes the WAV files on a thread of its own now, so that the first sound waits for nothing.
pub fn warm() {
    static WARMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if on() && !WARMED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        let _ = std::thread::Builder::new().name("omega-ui-sounds".into()).spawn(|| {
            sounds();
        });
    }
}

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("OMEGA_UI_SOUNDS").map_or(true, |v| v.trim() != "0"))
}

/// The sound [`queue`] asked for last and [`flush`] has not played yet (0: none, else the
/// sound's number plus one).
static QUEUED: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Asks for `sound` at the next [`flush`], in place of one asked for before it: an action
/// that does several things (a click that changes a value) plays only its last sound, as
/// two sounds asked for at once can leave only the first heard.
pub fn queue(sound: Sound) {
    QUEUED.store(sound as u8 + 1, std::sync::atomic::Ordering::Relaxed);
}

/// Plays the sound [`queue`] asked for last, if any.
pub fn flush() {
    let queued = QUEUED.swap(0, std::sync::atomic::Ordering::Relaxed);
    if let Some(&sound) = queued.checked_sub(1).and_then(|i| ALL.get(usize::from(i))) {
        play(sound);
    }
}

/// Plays `sound` now, over any still playing. The first call decodes them all.
#[cfg(windows)]
pub(crate) fn play(sound: Sound) {
    if !on() {
        return;
    }
    let bytes = &sounds()[sound as usize];
    if bytes.len() > WAV_HEADER {
        voices::play(&bytes[WAV_HEADER..]);
    }
}

/// Several outputs of the system's mixer, taken in turn: `PlaySoundW` has only one, and
/// each sound cut off the one before it.
#[cfg(windows)]
mod voices {
    use super::RATE;
    use std::sync::{Mutex, OnceLock};
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};

    /// How many sounds are heard at once; one more takes the oldest's place.
    const VOICES: usize = 8;

    /// `WAVEFORMATEX`.
    #[repr(C, packed)]
    struct Format {
        tag: u16,
        channels: u16,
        rate: u32,
        bytes_per_second: u32,
        align: u16,
        bits: u16,
        extra: u16,
    }

    /// `WAVEHDR`.
    #[repr(C)]
    struct Header {
        data: *const u8,
        length: u32,
        recorded: u32,
        user: usize,
        flags: u32,
        loops: u32,
        next: *mut Header,
        reserved: usize,
    }

    type Device = *mut core::ffi::c_void;
    type Open = unsafe extern "system" fn(*mut Device, u32, *const Format, usize, usize, u32) -> u32;
    type WithHeader = unsafe extern "system" fn(Device, *mut Header, u32) -> u32;
    type Reset = unsafe extern "system" fn(Device) -> u32;

    struct Calls {
        open: Open,
        prepare: WithHeader,
        write: WithHeader,
        unprepare: WithHeader,
        reset: Reset,
    }

    struct Voice {
        device: Device,
        header: Box<Header>,
    }

    // SAFETY: the device handle and the header are used only under `OUTPUT`'s lock.
    unsafe impl Send for Voice {}

    struct Output {
        voices: Vec<Voice>,
        next: usize,
    }

    static OUTPUT: Mutex<Output> = Mutex::new(Output { voices: Vec::new(), next: 0 });

    fn calls() -> Option<&'static Calls> {
        static CALLS: OnceLock<Option<Calls>> = OnceLock::new();
        CALLS
            .get_or_init(|| {
                let name: Vec<u16> = "winmm.dll".encode_utf16().chain([0]).collect();
                // SAFETY: a NUL-terminated name; the library stays loaded for the run, and
                // each export has the signature of its type.
                unsafe {
                    let module = LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
                    if module.is_null() {
                        return None;
                    }
                    let find = |name: &core::ffi::CStr| GetProcAddress(module, name.as_ptr().cast());
                    Some(Calls {
                        open: std::mem::transmute::<_, Open>(find(c"waveOutOpen")?),
                        prepare: std::mem::transmute::<_, WithHeader>(find(c"waveOutPrepareHeader")?),
                        write: std::mem::transmute::<_, WithHeader>(find(c"waveOutWrite")?),
                        unprepare: std::mem::transmute::<_, WithHeader>(find(c"waveOutUnprepareHeader")?),
                        reset: std::mem::transmute::<_, Reset>(find(c"waveOutReset")?),
                    })
                }
            })
            .as_ref()
    }

    fn open(calls: &Calls) -> Option<Voice> {
        let format = Format { tag: 1, channels: 1, rate: RATE, bytes_per_second: RATE * 2, align: 2, bits: 16, extra: 0 };
        let mut device: Device = std::ptr::null_mut();
        // SAFETY: a PCM format that lives through the call; no callback is asked for.
        // `u32::MAX` is the system's own choice of output.
        if unsafe { (calls.open)(&mut device, u32::MAX, &format, 0, 0, 0) } != 0 {
            return None;
        }
        let header = Header {
            data: std::ptr::null(),
            length: 0,
            recorded: 0,
            user: 0,
            flags: 0,
            loops: 0,
            next: std::ptr::null_mut(),
            reserved: 0,
        };
        Some(Voice { device, header: Box::new(header) })
    }

    /// Plays 16-bit mono samples at [`RATE`]; false where no output took them.
    pub(super) fn play(samples: &'static [u8]) -> bool {
        const SIZE: u32 = std::mem::size_of::<Header>() as u32;
        let Some(calls) = calls() else { return false };
        let mut output = OUTPUT.lock().unwrap_or_else(|e| e.into_inner());
        if output.voices.len() < VOICES {
            let Some(voice) = open(calls) else { return false };
            output.voices.push(voice);
            output.next = output.voices.len() - 1;
        }
        let at = output.next % output.voices.len();
        output.next = at + 1;
        let voice = &mut output.voices[at];
        let header: *mut Header = &mut *voice.header;
        // SAFETY: the voice's own device and header. The reset gives the header back
        // before it is changed, the header stays boxed while the device has it, and the
        // samples are static.
        unsafe {
            (calls.reset)(voice.device);
            if !voice.header.data.is_null() {
                (calls.unprepare)(voice.device, header, SIZE);
            }
            voice.header.data = samples.as_ptr();
            voice.header.length = samples.len() as u32;
            voice.header.flags = 0;
            (calls.prepare)(voice.device, header, SIZE) == 0 && (calls.write)(voice.device, header, SIZE) == 0
        }
    }

    #[cfg(test)]
    mod tests {
        /// Silence, so nothing is heard; needs a sound output.
        #[test]
        #[ignore = "opens the PC's sound output"]
        fn omega_sounds_play_over_each_other() {
            static SILENCE: [u8; 9600] = [0; 9600];
            assert!((0..20).all(|_| super::play(&SILENCE)));
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn play(_: Sound) {}
