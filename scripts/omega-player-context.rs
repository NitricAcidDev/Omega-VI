//! Omega: what the player is in, on foot or in a vehicle, read from the title and told to the keyboard layout
//! (`victory_hle::modules::gameinput`, `omega_kbm`): the right trigger shoots on foot and accelerates in a
//! vehicle, so the layout has two tables and has to know which one counts.
//!
//! Copied by `scripts/Build-OmegaNvidia.ps1` into the NVIDIA runner as `apps/victory/src/omega_player_context.rs`.
//!
//! Adapted from mandy (Leonida, https://github.com/ProjectLeonida/mandy, GPL-3.0, as this project is):
//! `d3d12/apps/leonida/src/player_context.rs` and the two patterns of `d3d12/crates/leonida-loader/src/
//! game_actions.rs` it reads (`Site::PlayerPed`, `Site::PlayerVehicle`). A thread of ours reads two words of the
//! title's memory every 16 ms through `ReadProcessMemory` on our own process (a page that is gone is a failed
//! read, not a fault): the global of the player's ped and the global of the player's vehicle, null on foot.
//! Nothing is written and none of the title's code is called. With no ped (loading, the menus) the context is
//! unknown, and a change counts after three equal reads.
//!
//! `VICTORY_OMEGA_PLAYER_VEHICLE_AT=off` turns it off (the layout is then the on-foot one, Caps Lock switching
//! by hand); `=0x<offset in the image>` names another global.

use std::ffi::c_void;
use std::time::Duration;

use victory_hle::modules::gameinput::{self, PlayerContext};

/// The thread's step.
const TICK: Duration = Duration::from_millis(16);
/// A change of what is read counts once it was read so many times in a row.
const STEADY_READS: u32 = 3;
const SCN_MEM_EXECUTE: u32 = 0x2000_0000;

/// A place in the title's code: its bytes (`??` any), and where a 32-bit displacement in it is and what it counts
/// from (offsets in the pattern).
struct Place {
    what: &'static str,
    pattern: &'static str,
    at: usize,
    next: usize,
}

/// sub rsp, 38h; mov rax, [player]; mov rdx, rcx; test rax, rax; je +1Bh; vmovaps xmm0, [rax + 70h]
const PLAYER_PED: Place = Place {
    what: "the function that gives the player's position",
    pattern: "48 83 EC 38 48 8B 05 ?? ?? ?? ?? 48 89 CA 48 85 C0 74 1B C5 F8 28 40 70",
    at: 7,
    next: 11,
};

/// push rsi, rdi; sub rsp, 38h; mov rsi, rcx; lea rcx, [player's vehicle]; mov rdx, rsi; call; test rsi, rsi; je;
/// mov rcx, rsi; call; test al, al; jne
const PLAYER_VEHICLE: Place = Place {
    what: "the function that records the vehicle the player is in",
    pattern: "56 57 48 83 EC 38 48 89 CE 48 8D 0D ?? ?? ?? ?? 48 89 F2 E8 ?? ?? ?? ?? 48 85 F6 0F 84 ?? ?? ?? ?? \
              48 89 F1 E8 ?? ?? ?? ?? 84 C0 0F 85",
    at: 12,
    next: 16,
};

fn parse_pattern(text: &str) -> Option<Vec<Option<u8>>> {
    text.split_whitespace()
        .map(|t| if t == "??" { Some(None) } else { u8::from_str_radix(t, 16).ok().map(Some) })
        .collect()
}

/// Where `place` is in `code` (offset in the image, bytes) if it is there exactly once, and the offset in the
/// image its displacement points to.
fn resolve(place: &Place, code: &[(usize, &[u8])], image_size: usize) -> Result<usize, String> {
    let pattern = parse_pattern(place.pattern).ok_or_else(|| format!("{}: its pattern does not read", place.what))?;
    let Some(Some(first)) = pattern.first().copied() else {
        return Err(format!("{}: its pattern does not start with a byte", place.what));
    };
    let mut found = None;
    for &(start, bytes) in code {
        let Some(last) = bytes.len().checked_sub(pattern.len()) else { continue };
        let mut at = 0;
        while at <= last {
            let Some(hit) = memchr::memchr(first, &bytes[at..=last]) else { break };
            let here = at + hit;
            if pattern.iter().zip(&bytes[here..]).all(|(p, b)| p.is_none_or(|p| p == *b)) {
                if found.is_some() {
                    return Err(format!("{}: its code is there more than once", place.what));
                }
                let disp = i32::from_le_bytes(bytes[here + place.at..here + place.at + 4].try_into().unwrap());
                found = Some((start + here + place.next) as i64 + i64::from(disp));
            }
            at = here + 1;
        }
    }
    let target = found.ok_or_else(|| format!("{}: its code is not in this executable", place.what))?;
    usize::try_from(target)
        .ok()
        .filter(|t| *t > 0 && *t < image_size)
        .ok_or_else(|| format!("{}: it does not lead into the image", place.what))
}

/// A number as the switch gives it: `0x1a2b` or `6699`.
fn parse_offset(text: &str) -> Option<usize> {
    let text = text.trim();
    match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(hex) => usize::from_str_radix(hex, 16).ok(),
        None => text.parse().ok(),
    }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> *mut c_void;
    fn ReadProcessMemory(
        process: *mut c_void,
        address: *const c_void,
        buffer: *mut c_void,
        size: usize,
        read: *mut usize,
    ) -> i32;
}

/// The 64-bit word at `address`, `None` where it does not read.
fn read_u64(address: usize) -> Option<u64> {
    let mut word = 0u64;
    let mut read = 0usize;
    // SAFETY: a read of our own process into a local; a page that is gone fails the call.
    let ok = unsafe {
        ReadProcessMemory(GetCurrentProcess(), address as *const c_void, (&raw mut word).cast(), 8, &mut read)
    };
    (ok != 0 && read == 8).then_some(word)
}

/// What a word that should point at the player's vehicle says: null is on foot, an address is in a vehicle, and a
/// read that failed or anything else says nothing.
fn pointer_says(word: Option<u64>) -> PlayerContext {
    match word {
        Some(0) => PlayerContext::OnFoot,
        Some(p) if (0x1_0000..0x8000_0000_0000).contains(&p) => PlayerContext::InVehicle,
        _ => PlayerContext::Unknown,
    }
}

/// A read counts once it is the same [`STEADY_READS`] times in a row: we read while the title writes.
struct Steady {
    shown: PlayerContext,
    seen: PlayerContext,
    times: u32,
}

impl Steady {
    fn step(&mut self, read: PlayerContext) -> PlayerContext {
        if read == self.shown {
            self.times = 0;
        } else if read == self.seen && self.times > 0 {
            self.times += 1;
            if self.times >= STEADY_READS {
                self.shown = read;
                self.times = 0;
            }
        } else {
            self.seen = read;
            self.times = 1;
        }
        self.shown
    }
}

fn say(line: &str) {
    eprintln!("Omega: player context: {line}");
}

/// Starts the reading thread when the keyboard layout follows the player's context.
///
/// # Safety
/// `base` is the title's executable `info` describes, mapped, and none of its code runs yet.
pub(super) unsafe fn start(base: usize, info: &victory_pe::ImageInfo) {
    if !gameinput::player_context_wanted() {
        return;
    }
    let named = std::env::var("VICTORY_OMEGA_PLAYER_VEHICLE_AT").ok();
    if named.as_deref().is_some_and(|v| matches!(v.trim(), "off" | "0")) {
        say("off (VICTORY_OMEGA_PLAYER_VEHICLE_AT=off): Caps Lock switches to the driving keys");
        return;
    }
    let size = info.size_of_image as usize;
    let code: Vec<(usize, &[u8])> = info
        .sections
        .iter()
        .filter(|s| s.characteristics & SCN_MEM_EXECUTE != 0)
        .filter(|s| u64::from(s.rva) + u64::from(s.virtual_size) <= u64::from(info.size_of_image))
        .map(|s| {
            let (start, len) = (s.rva as usize, s.virtual_size as usize);
            // SAFETY: a section of the mapped image, readable, which nothing writes now.
            (start, unsafe { std::slice::from_raw_parts((base + start) as *const u8, len) })
        })
        .collect();
    let vehicle = match named.as_deref().and_then(parse_offset) {
        Some(at) if at < size => Ok(at),
        _ => resolve(&PLAYER_VEHICLE, &code, size),
    };
    let ped = resolve(&PLAYER_PED, &code, size);
    let (vehicle_at, ped_at) = match (vehicle, ped) {
        (Ok(vehicle), Ok(ped)) => (base + vehicle, base + ped),
        (vehicle, ped) => {
            for why in [vehicle.err(), ped.err()].into_iter().flatten() {
                say(&why);
            }
            say("not read: Caps Lock switches to the driving keys");
            return;
        }
    };
    say(&format!(
        "read from the title's global of the player's vehicle at {:#x} in the image",
        vehicle_at - base
    ));
    let spawned = std::thread::Builder::new().name("omega-player-context".into()).spawn(move || {
        let mut steady = Steady { shown: PlayerContext::Unknown, seen: PlayerContext::Unknown, times: 0 };
        let mut told = PlayerContext::Unknown;
        loop {
            std::thread::sleep(TICK);
            let ped = read_u64(ped_at).filter(|&p| p > 0x10000);
            let read = if ped.is_some() { pointer_says(read_u64(vehicle_at)) } else { PlayerContext::Unknown };
            let shown = steady.step(read);
            gameinput::set_player_context(shown);
            if shown != told {
                told = shown;
                say(&format!("{shown:?}"));
            }
        }
    });
    if let Err(why) = spawned {
        say(&format!("the thread did not start: {why}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_found_once_and_lead_into_the_image() {
        // The pattern at 0x1010 in a section that starts at 0x1000, displacement 0x100 from its end.
        let mut bytes = vec![0xCCu8; 0x40];
        let pattern: Vec<u8> = PLAYER_PED
            .pattern
            .split_whitespace()
            .map(|t| if t == "??" { 0 } else { u8::from_str_radix(t, 16).unwrap() })
            .collect();
        bytes[0x10..0x10 + pattern.len()].copy_from_slice(&pattern);
        bytes[0x10 + 7..0x10 + 11].copy_from_slice(&0x100i32.to_le_bytes());
        assert_eq!(resolve(&PLAYER_PED, &[(0x1000, &bytes)], 0x10_0000), Ok(0x1010 + 11 + 0x100));
        // Twice is no answer, nor is a target outside the image.
        let twice = [(0x1000, &bytes[..]), (0x2000, &bytes[..])];
        assert!(resolve(&PLAYER_PED, &twice, 0x10_0000).is_err());
        assert!(resolve(&PLAYER_PED, &[(0x1000, &bytes)], 0x1000).is_err());
        assert!(resolve(&PLAYER_VEHICLE, &[(0x1000, &bytes)], 0x10_0000).is_err());
    }

    #[test]
    fn reads_count_when_steady() {
        let mut s = Steady { shown: PlayerContext::Unknown, seen: PlayerContext::Unknown, times: 0 };
        assert_eq!(s.step(PlayerContext::InVehicle), PlayerContext::Unknown);
        assert_eq!(s.step(PlayerContext::InVehicle), PlayerContext::Unknown);
        assert_eq!(s.step(PlayerContext::InVehicle), PlayerContext::InVehicle);
        assert_eq!(pointer_says(Some(0)), PlayerContext::OnFoot);
        assert_eq!(pointer_says(Some(0x7ff6_0000_0000)), PlayerContext::InVehicle);
        assert_eq!(pointer_says(Some(5)), PlayerContext::Unknown);
        assert_eq!(pointer_says(None), PlayerContext::Unknown);
        let word = 0x1234_5678_9abc_def0u64;
        assert_eq!(read_u64(&raw const word as usize), Some(word));
    }
}
