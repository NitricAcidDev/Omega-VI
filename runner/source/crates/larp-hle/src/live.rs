//! Switches and settings changed while the game runs, from one small text file.
//!
//! `%LOCALAPPDATA%\Omega\live-switches.txt` holds lines like these:
//!
//! ```text
//! switch.water_albedo = off
//! setting.sharpening = 0.6
//! ```
//!
//! A `switch.` line holds a live switch of `larp_gpu::playtest` on or off. A `setting.` line gives
//! an F1 setting that takes effect while the game runs another value for this run, named and written
//! as in settings.ini, which is not changed. A line taken out gives its switch or setting back.
//!
//! The file is looked at twice a second and read once it has stopped changing. What it holds when
//! the game starts is left alone until someone changes it, so nothing of an earlier run is used by
//! surprise. F1 shows the switches under Advanced and writes the same file. Each change, and each
//! line that cannot be used, is one line in the log. `OMEGA_LIVE_SWITCHES=0` turns all of it off.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, SystemTime};

const LOOK_EVERY: Duration = Duration::from_millis(500);
/// A longer file is not one of these.
const LONGEST: u64 = 64 * 1024;

/// What the file asks for, the last line of a name counting.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Asked {
    switches: Vec<(String, bool)>,
    settings: Vec<(String, String)>,
}

static NOW: Mutex<Asked> = Mutex::new(Asked { switches: Vec::new(), settings: Vec::new() });

fn now() -> MutexGuard<'static, Asked> {
    NOW.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("OMEGA_LIVE_SWITCHES").is_ok_and(|v| v.trim() == "0"))
}

fn file() -> Option<PathBuf> {
    // Tests leave this PC's file alone.
    if cfg!(test) {
        return None;
    }
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Omega").join("live-switches.txt"))
}

fn put<T>(list: &mut Vec<(String, T)>, name: &str, value: Option<T>) {
    list.retain(|(of, _)| of != name);
    list.extend(value.map(|value| (name.to_owned(), value)));
}

/// The file's lines, and those that say nothing we know.
fn parse(text: &str) -> (Asked, Vec<String>) {
    let mut asked = Asked::default();
    let mut unknown = Vec::new();
    for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((name, value)) = line.split_once('=').map(|(name, value)| (name.trim(), value.trim())) else {
            unknown.push(line.to_owned());
            continue;
        };
        if let Some(name) = name.strip_prefix("switch.") {
            match value.to_ascii_lowercase().as_str() {
                "on" | "1" => put(&mut asked.switches, name, Some(true)),
                "off" | "0" => put(&mut asked.switches, name, Some(false)),
                _ => unknown.push(line.to_owned()),
            }
        } else if let Some(name) = name.strip_prefix("setting.").filter(|_| !value.is_empty()) {
            put(&mut asked.settings, name, Some(value.to_owned()));
        } else {
            unknown.push(line.to_owned());
        }
    }
    (asked, unknown)
}

fn text_of(asked: &Asked) -> String {
    let mut text = "# Read while the game runs. Take a line out to give it back.\n".to_owned();
    for (name, on) in &asked.switches {
        text += &format!("switch.{name} = {}\n", if *on { "on" } else { "off" });
    }
    for (name, value) in &asked.settings {
        text += &format!("setting.{name} = {value}\n");
    }
    text
}

/// The settings to change from one state to the next: a value, or `None` to give it back.
fn changes<'a>(before: &'a Asked, after: &'a Asked) -> Vec<(&'a str, Option<&'a str>)> {
    let gone = before
        .settings
        .iter()
        .filter(|(name, _)| !after.settings.iter().any(|(of, _)| of == name))
        .map(|(name, _)| (name.as_str(), None));
    let given = after
        .settings
        .iter()
        .filter(|setting| !before.settings.contains(setting))
        .map(|(name, value)| (name.as_str(), Some(value.as_str())));
    gone.chain(given).collect()
}

/// Brings in what the file asks for. [`NOW`] is not held while the settings are: F1 takes the two the
/// other way round ([`hold`]).
fn apply(asked: Asked) {
    let before = now().clone();
    for (key, value) in changes(&before, &asked) {
        match crate::settings::set_for_this_run(key, value) {
            Ok(()) => tracing::info!(key, value = value.unwrap_or("given back"), "live setting: set"),
            Err(why) => tracing::warn!(key, value = value.unwrap_or("given back"), why, "live setting: not changed"),
        }
    }
    let known = larp_gpu::playtest::switches();
    for (name, _) in asked.switches.iter().filter(|switch| !before.switches.contains(switch)) {
        if !known.iter().any(|switch| switch.name == name) {
            tracing::warn!(name, "live switch: not in use so far; it is set if this run comes to use it");
        }
    }
    larp_gpu::playtest::set_by_hand(asked.switches.clone());
    *now() = asked;
}

/// The file's time and length; `None` without a file.
type Stamp = Option<(SystemTime, u64)>;

fn stamp(path: &Path) -> Stamp {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// Tells when the file is to be read: it is not as it was last read, and has stayed so for a look,
/// so that a file half written is not taken.
struct Watch {
    read: Stamp,
    last: Stamp,
}

impl Watch {
    fn new(at_start: Stamp) -> Self {
        Self { read: at_start, last: at_start }
    }

    fn look(&mut self, stamp: Stamp) -> bool {
        let still = std::mem::replace(&mut self.last, stamp) == stamp;
        still && stamp != self.read
    }
}

fn read(path: &Path, stamp: Stamp) -> std::io::Result<String> {
    match stamp {
        None => Ok(String::new()),
        Some((_, length)) if length > LONGEST => Err(std::io::ErrorKind::FileTooLarge.into()),
        Some(_) => std::fs::read_to_string(path),
    }
}

/// Starts watching the file. The settings are loaded before.
pub fn start() {
    let Some(path) = file().filter(|_| enabled()) else { return };
    let mut watch = Watch::new(stamp(&path));
    let started = std::thread::Builder::new().name("omega-live-switches".into()).spawn(move || {
        loop {
            std::thread::sleep(LOOK_EVERY);
            let stamp = stamp(&path);
            if !watch.look(stamp) {
                continue;
            }
            match read(&path, stamp) {
                Ok(text) => {
                    watch.read = stamp;
                    let (asked, unknown) = parse(&text);
                    for line in unknown {
                        tracing::warn!(line, "live switches: line not understood");
                    }
                    apply(asked);
                }
                // A writer that has it open: the next look tries again.
                Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied || error.raw_os_error() == Some(32) => {}
                Err(error) => {
                    watch.read = stamp;
                    tracing::warn!(%error, "live switches: the file cannot be read");
                }
            }
        }
    });
    if let Err(error) = started {
        tracing::warn!(%error, "live switches: not watched");
    }
}

/// F1: holds a switch on or off, or lets it go. Written to the file too, so both show the same.
/// Called with the settings' lock held: it must not come to a setting.
pub(crate) fn hold(name: &str, side: Option<bool>) -> std::io::Result<()> {
    let mut asked = now().clone();
    put(&mut asked.switches, name, side);
    // From what is in effect, not from the file: it may hold lines of an earlier run.
    if let Some(path) = file() {
        std::fs::write(path, text_of(&asked))?;
    }
    larp_gpu::playtest::set_by_hand(asked.switches.clone());
    now().switches = asked.switches;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_names_switches_and_settings() {
        let (asked, unknown) = parse(
            "\u{feff}# note\r\n switch.a = OFF\r\nswitch.b=1\nswitch.a = on\nsetting.sharpening = 0.6\nsetting.x =\nswitch.c = maybe\nhello\n",
        );
        assert_eq!(asked.switches, [("b".to_owned(), true), ("a".to_owned(), true)]);
        assert_eq!(asked.settings, [("sharpening".to_owned(), "0.6".to_owned())]);
        assert_eq!(unknown, ["setting.x =", "switch.c = maybe", "hello"]);
        assert_eq!(parse(&text_of(&asked)), (asked, Vec::new()));
    }

    #[test]
    fn a_line_taken_out_gives_its_setting_back() {
        let before = parse("setting.a = 1\nsetting.b = 2\nsetting.c = 3").0;
        let after = parse("setting.b = 2\nsetting.c = 4\nsetting.d = 5").0;
        assert_eq!(changes(&before, &after), [("a", None), ("c", Some("4")), ("d", Some("5"))]);
        assert!(changes(&after, &after).is_empty());
    }

    #[test]
    fn the_file_is_read_after_a_change_and_once_it_stands_still() {
        let at = |s: u64, length| Some((SystemTime::UNIX_EPOCH + Duration::from_secs(s), length));
        let mut watch = Watch::new(at(1, 10));
        assert!(!watch.look(at(1, 10)), "an earlier run's lines");
        assert!(!watch.look(at(2, 0)), "still being written");
        assert!(!watch.look(at(2, 20)));
        assert!(watch.look(at(2, 20)));
        watch.read = at(2, 20);
        assert!(!watch.look(at(2, 20)));
        assert!(!watch.look(None));
        assert!(watch.look(None), "taken away: everything is given back");
    }
}
