//! Omega: Discord Rich Presence ("Playing <title>", Using Omega VI, and a
//! Download Omega VI button) over Discord's local IPC pipe, with no crate.
//!
//! The large picture follows the running title: its store page's art from
//! Microsoft's public catalog (by the manifest's store id, fetched with
//! curl.exe, an https address Discord shows directly), else `large_image`
//! of discord.ini, else the Omega VI icon. `art_lookup = 0` in discord.ini
//! skips the lookup. The small picture is the Omega VI icon (an https
//! address in the repository).
//!
//! The two text lines say what is being played: the mode (Story, Sandbox, or
//! the multiplayer mod: VI-MP, ReVIved MP) and, online, the
//! server's announced name and how many players are in, read from the mod's
//! own log (`OMEGA_PRESENCE_LOG_DIR`, else the mods folder for VI-MP). Only a
//! count and a server name leave the PC: no player names, addresses, ports or
//! paths. A server name that looks like an address or a path is dropped.
//! `show_server = 0` and `show_players = 0` in discord.ini hide either one.
//!
//! The switch is the `discord_presence` option (F1, the launcher,
//! `discord_presence` in settings.ini); it works live: off clears the
//! presence at once, on shows it again. `OMEGA_DISCORD=0` leaves it off for
//! the run. The application id and the art keys come from
//! `OMEGA_DISCORD_APP_ID` or `discord.ini` in the Omega folder
//! (`%LOCALAPPDATA%\Omega\discord.ini`); with no id there is nothing to show
//! and the thread does not start. Discord clears the presence by itself
//! when the pipe closes with the game.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::windows::io::AsRawHandle;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// 0 not given (on), 1 off, 2 on.
static ASKED: AtomicU8 = AtomicU8::new(0);
static STATUS: Mutex<String> = Mutex::new(String::new());
static STARTED: std::sync::Once = std::sync::Once::new();

/// Sets the option (`None`: its default, on). Takes effect within a second.
pub fn ask(on: Option<bool>) {
    let v = match on {
        None => 0,
        Some(false) => 1,
        Some(true) => 2,
    };
    if ASKED.swap(v, Ordering::Relaxed) != v {
        tracing::info!(on = enabled(), "Discord presence option changed");
    }
}

fn enabled() -> bool {
    if std::env::var("OMEGA_DISCORD").is_ok_and(|v| v.trim() == "0") {
        return false;
    }
    ASKED.load(Ordering::Relaxed) != 1
}

/// The option's line for the menu.
pub fn status() -> String {
    let s = STATUS.lock().map(|s| s.clone()).unwrap_or_default();
    if s.is_empty() { "Starts with the game.".into() } else { s }
}

fn set_status(text: &str) {
    if let Ok(mut s) = STATUS.lock() {
        *s = text.to_owned();
    }
}

/// The Omega VI Discord application (public, not a secret). Empty until
/// the application exists; `OMEGA_DISCORD_APP_ID` and discord.ini override.
const DEFAULT_APP_ID: &str = "1582521569094148242";
/// The small picture and the large one's fallback.
const OMEGA_ICON: &str = "https://raw.githubusercontent.com/NitricAcidDev/Omega-VI/Main/branding/omega.png";

struct Config {
    app_id: String,
    art_lookup: bool,
    large_image: String,
    small_image: String,
    small_text: String,
    button_label: String,
    button_url: String,
    show_server: bool,
    show_players: bool,
}

fn truthy(v: &str) -> bool {
    !matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "no" | "false")
}

fn config() -> Config {
    let mut c = Config {
        app_id: DEFAULT_APP_ID.into(),
        art_lookup: true,
        show_server: true,
        show_players: true,
        large_image: String::new(),
        small_image: OMEGA_ICON.into(),
        small_text: "Using Omega VI".into(),
        button_label: "Download Omega VI".into(),
        button_url: "https://github.com/NitricAcidDev/Omega-VI/releases".into(),
    };
    let ini = std::env::var_os("LOCALAPPDATA")
        .map(|d| std::path::PathBuf::from(d).join("Omega").join("discord.ini"))
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default();
    for line in ini.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let v = v.trim().to_owned();
        match k.trim().to_ascii_lowercase().as_str() {
            "app_id" | "application_id" => c.app_id = v,
            "art_lookup" => c.art_lookup = truthy(&v),
            "show_server" => c.show_server = truthy(&v),
            "show_players" => c.show_players = truthy(&v),
            "large_image" => c.large_image = v,
            "small_image" => c.small_image = v,
            "small_text" => c.small_text = v,
            "button_label" => c.button_label = v,
            "button_url" => c.button_url = v,
            _ => {}
        }
    }
    if let Ok(id) = std::env::var("OMEGA_DISCORD_APP_ID") {
        if !id.trim().is_empty() {
            c.app_id = id.trim().to_owned();
        }
    }
    c
}

/// The title's name from its manifest (`DefaultDisplayName` of
/// `MicrosoftGame.config`).
pub fn title_name(manifest: &str) -> Option<String> {
    let key = "DefaultDisplayName=\"";
    let at = manifest.find(key)? + key.len();
    let end = manifest[at..].find('"')?;
    let name = manifest[at..at + end].replace("&amp;", "&").replace("&apos;", "'").replace("&quot;", "\"");
    (!name.trim().is_empty()).then(|| name.trim().to_owned())
}

/// The title's picture from the store catalog, by store id: an https
/// address (Discord takes up to 256 characters), or `None`.
fn catalog_art(store_id: &str) -> Option<String> {
    use std::os::windows::process::CommandExt;
    if store_id.is_empty() || !store_id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let url = format!("https://displaycatalog.mp.microsoft.com/v7.0/products?bigIds={store_id}&market=US&languages=en-US");
    let out = std::process::Command::new("curl.exe")
        .args(["-s", "-f", "--max-time", "12", "-A", "OmegaVI", &url])
        .creation_flags(0x0800_0000) // no console window
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    pick_art(&String::from_utf8_lossy(&out.stdout))
}

/// The best picture of a catalog answer: box art, poster, logo, then tile.
fn pick_art(json: &str) -> Option<String> {
    for purpose in ["BoxArt", "Poster", "BrandedKeyArt", "Logo", "Tile"] {
        let mark = format!("\"ImagePurpose\":\"{purpose}\"");
        let mut from = 0;
        while let Some(i) = json[from..].find(&mark) {
            let at = from + i + mark.len();
            let window = &json[at..json.len().min(at + 600)];
            if let Some(u) = window.find("\"Uri\":\"") {
                let rest = &window[u + 7..];
                if let Some(end) = rest.find('"') {
                    let uri = &rest[..end];
                    let url = if let Some(r) = uri.strip_prefix("//") { format!("https://{r}") } else { uri.to_owned() };
                    if url.starts_with("https://") && url.len() <= 256 {
                        return Some(url);
                    }
                }
            }
            from = at;
        }
    }
    None
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    for ch in s.chars() {
        match ch {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o
}

fn frame(op: u32, json: &str) -> Vec<u8> {
    let mut f = Vec::with_capacity(8 + json.len());
    f.extend_from_slice(&op.to_le_bytes());
    f.extend_from_slice(&(json.len() as u32).to_le_bytes());
    f.extend_from_slice(json.as_bytes());
    f
}

/// What the player is doing, as the launcher reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Story,
    Sandbox,
    ViMp,
    Revived,
}

/// The mode of this run. `OMEGA_PRESENCE_MODE` (story, sandbox, vimp,
/// revived) is the launcher's word; without it the mode follows
/// the variables the launch paths already set.
fn mode_from(get: &dyn Fn(&str) -> Option<String>) -> Mode {
    let set = |k: &str| get(k).is_some_and(|v| !v.trim().is_empty());
    let is = |k: &str, want: &str| get(k).is_some_and(|v| v.trim().eq_ignore_ascii_case(want));
    match get("OMEGA_PRESENCE_MODE").map(|m| m.trim().to_ascii_lowercase()).as_deref() {
        Some("story") => return Mode::Story,
        Some("sandbox") => return Mode::Sandbox,
        Some("vimp" | "vi-mp") => return Mode::ViMp,
        Some("revived" | "revivedmp") => return Mode::Revived,
        _ => {}
    }
    if set("OMEGA_REVIVED_RUNNER") {
        Mode::Revived
    } else if set("VIMP_CONFIG") {
        Mode::ViMp
    } else if is("OMEGA_SANDBOX", "1") || is("OMEGA_SINGLE_MODE", "sandbox") {
        Mode::Sandbox
    } else {
        Mode::Story
    }
}

impl Mode {
    fn details(self) -> &'static str {
        match self {
            Mode::Story => "Story mode",
            Mode::Sandbox => "Sandbox mode",
            Mode::ViMp => "Multiplayer · VI-MP",
            Mode::Revived => "Multiplayer · ReVIved MP",
        }
    }

    /// The second line when nothing more is known.
    fn plain_state(self) -> &'static str {
        match self {
            Mode::Story | Mode::Sandbox => "Single player",
            Mode::ViMp | Mode::Revived => "In an online session",
        }
    }

    fn online(self) -> bool {
        !matches!(self, Mode::Story | Mode::Sandbox)
    }
}

/// What a multiplayer mod's log says about the session.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Online {
    server: Option<String>,
    players: Option<u32>,
    max: Option<u32>,
}

/// A server name that is safe to show, or `None`: printable, at most 40
/// characters, and nothing that is an address (IPv4, IPv6, `host:port`,
/// a host name with dots, `localhost`), a path or a mail address.
fn clean_server(raw: &str) -> Option<String> {
    let s: String = raw.chars().filter(|c| !c.is_control()).collect();
    let s = s.trim();
    if s.is_empty() || s.contains(['\\', '/', '@']) || s.to_ascii_lowercase().contains("localhost") {
        return None;
    }
    for token in s.split_whitespace() {
        let t = token.trim_matches(|c: char| matches!(c, '[' | ']' | '(' | ')' | ',' | ';'));
        // host:port, or an IPv6 address.
        if t.matches(':').count() >= 2 {
            return None;
        }
        if let Some((_, port)) = t.rsplit_once(':') {
            if (2..=5).contains(&port.len()) && port.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
        }
        let host = t.split(':').next().unwrap_or(t);
        let labels: Vec<&str> = host.split('.').collect();
        if labels.len() >= 2 {
            let numeric = |l: &&str| !l.is_empty() && l.bytes().all(|b| b.is_ascii_digit());
            // Dotted numbers (an IPv4 address; three or four groups).
            if labels.len() >= 3 && labels.iter().all(numeric) {
                return None;
            }
            // A host name: dot-separated labels of letters, digits and dashes
            // that end in letters (`play.example.com`).
            let label_ok = |l: &&str| !l.is_empty() && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
            let tld = labels[labels.len() - 1];
            if labels.iter().all(label_ok) && tld.len() >= 2 && tld.bytes().all(|b| b.is_ascii_alphabetic()) {
                return None;
            }
        }
    }
    Some(s.chars().take(40).collect::<String>().trim().to_owned())
}

/// The two text lines of the presence.
fn lines(mode: Mode, online: &Online, c: &Config) -> (String, String) {
    let state = if mode.online() {
        let mut parts: Vec<String> = Vec::new();
        if c.show_server {
            if let Some(server) = &online.server {
                parts.push(server.clone());
            }
        }
        if c.show_players {
            match (online.players, online.max) {
                (Some(n), Some(max)) if max >= n && max > 1 => parts.push(format!("{n} of {max} players")),
                (Some(1), _) => parts.push("1 player".to_owned()),
                (Some(n), _) => parts.push(format!("{n} players")),
                _ => {}
            }
        }
        if parts.is_empty() { mode.plain_state().to_owned() } else { parts.join(" · ") }
    } else {
        mode.plain_state().to_owned()
    };
    (mode.details().to_owned(), state)
}

/// Follows the log of the running multiplayer mod, adding what is new.
#[derive(Default)]
struct Follower {
    path: Option<std::path::PathBuf>,
    offset: u64,
    carry: String,
}

enum Log {
    /// VI-MP: `vimp-*.log` in the mods folder of the session.
    ViMp(ViMpLog),
    /// ReVIved: `sessions\*\client.log`.
    Revived(ReLog),
}

impl Log {
    fn feed(&mut self, line: &str) {
        match self {
            Log::ViMp(l) => l.feed(line),
            Log::Revived(l) => l.feed(line),
        }
    }

    fn online(&self) -> Online {
        match self {
            Log::ViMp(l) => l.online(),
            Log::Revived(l) => l.online(),
        }
    }

    fn clear(&mut self) {
        match self {
            Log::ViMp(l) => *l = ViMpLog::default(),
            Log::Revived(l) => *l = ReLog::default(),
        }
    }
}

/// The newest log of the kind in `dir` written since `since`.
fn newest_log(dir: &std::path::Path, vimp: bool, since: SystemTime) -> Option<std::path::PathBuf> {
    let mut best: Option<(SystemTime, std::path::PathBuf)> = None;
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        let candidate = if vimp {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            // vimp-<profile>.log is the session's log; a file of a few bytes
            // (vimp-<profile>-<server>.log) is not.
            let big = entry.metadata().map_or(false, |m| m.len() >= 1024);
            (name.starts_with("vimp-") && name.ends_with(".log") && big).then_some(path)
        } else {
            entry.file_type().ok().filter(|t| t.is_dir()).map(|_| path.join("client.log"))
        };
        let Some(path) = candidate else { continue };
        let Ok(modified) = std::fs::metadata(&path).and_then(|m| m.modified()) else { continue };
        if modified >= since && best.as_ref().map_or(true, |(t, _)| modified > *t) {
            best = Some((modified, path));
        }
    }
    best.map(|(_, p)| p)
}

impl Follower {
    /// Reads what the log gained since the last call (at most 4 MB at once).
    fn poll(&mut self, dir: &std::path::Path, vimp: bool, since: SystemTime, log: &mut Log) {
        let Some(path) = newest_log(dir, vimp, since) else { return };
        let len = std::fs::metadata(&path).map_or(0, |m| m.len());
        if self.path.as_deref() != Some(path.as_path()) || len < self.offset {
            self.path = Some(path.clone());
            self.offset = 0;
            self.carry.clear();
            log.clear();
        }
        if len <= self.offset {
            return;
        }
        let Ok(mut f) = File::open(&path) else { return };
        use std::io::Seek;
        if f.seek(std::io::SeekFrom::Start(self.offset)).is_err() {
            return;
        }
        let mut bytes = Vec::new();
        if f.take((len - self.offset).min(4 << 20)).read_to_end(&mut bytes).is_err() {
            return;
        }
        self.offset += bytes.len() as u64;
        self.carry.push_str(&String::from_utf8_lossy(&bytes));
        while let Some(i) = self.carry.find('\n') {
            let line: String = self.carry.drain(..=i).collect();
            log.feed(line.trim_end());
        }
        // A line that never ends is not a line of ours.
        if self.carry.len() > 64 * 1024 {
            self.carry.clear();
        }
    }
}

/// The text between `open` and `close` in `s`, after the first `open`.
fn between<'a>(s: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let at = s.find(open)? + open.len();
    let end = s[at..].find(close)?;
    Some(&s[at..at + end])
}

fn leading_number(s: &str) -> Option<u32> {
    let end = s.bytes().position(|b| !b.is_ascii_digit()).unwrap_or(s.len());
    s[..end].parse().ok()
}

/// `kind ID (NAME)` with a name, anywhere in the line: the id and that the
/// name is not empty. `kind` is a whole word (`player`, `ent`, `entity`).
fn named(line: &str, kind: &str) -> Option<(u32, bool, usize)> {
    let mut from = 0;
    while let Some(i) = line[from..].find(kind) {
        let at = from + i;
        from = at + kind.len();
        let before_ok = at == 0 || line.as_bytes()[at - 1] == b' ' || line.as_bytes()[at - 1] == b']';
        let rest = &line[at + kind.len()..];
        if !before_ok || !rest.starts_with(' ') {
            continue;
        }
        let rest = &rest[1..];
        let Some(id) = leading_number(rest) else { continue };
        let after = &rest[id.to_string().len()..];
        let Some(inner) = after.strip_prefix(" (") else { continue };
        let Some(close) = inner.find(')') else { continue };
        return Some((id, !inner[..close].trim().is_empty(), at + kind.len() + 1 + id.to_string().len() + 2 + close + 1));
    }
    None
}

/// VI-MP's own log (`vimp-<profile>.log`): the server it announced, its
/// capacity and the named players seen and not gone since.
#[derive(Default)]
struct ViMpLog {
    server: Option<String>,
    max: Option<u32>,
    me: Option<u32>,
    others: std::collections::BTreeSet<u32>,
}

impl ViMpLog {
    fn feed(&mut self, line: &str) {
        if let Some(rest) = line.split_once("welcome: we are player ").map(|(_, r)| r) {
            self.me = leading_number(rest);
            return;
        }
        if let Some(rest) = line.split_once("freeroam: server \"").map(|(_, r)| r) {
            if let Some((name, tail)) = rest.split_once('"') {
                self.server = clean_server(name);
                // (A/B players): B is how many the server takes.
                if let Some(counts) = between(tail, "(", " players)") {
                    if let Some((_, b)) = counts.split_once('/') {
                        self.max = b.trim().parse().ok();
                    }
                }
            }
            return;
        }
        if let Some((id, true, end)) = named(line, "entity") {
            if line[end..].trim_start().starts_with("gone") {
                self.others.remove(&id);
                return;
            }
        }
        for kind in ["player", "ent"] {
            if let Some((id, true, _)) = named(line, kind) {
                if Some(id) != self.me {
                    self.others.insert(id);
                }
                return;
            }
        }
    }

    fn online(&self) -> Online {
        Online {
            server: self.server.clone(),
            players: Some(1 + self.others.len() as u32),
            max: self.max.filter(|m| *m > 0),
        }
    }
}

/// ReVIved's client log: who is in (`joined as #N; already in: [...]`,
/// `#N "name" joined`, `#N "name" left`) and the room's size
/// (`(max N players)`). Names are read only to be ignored.
#[derive(Default)]
struct ReLog {
    me: Option<u32>,
    others: std::collections::BTreeSet<u32>,
    max: Option<u32>,
    seen: bool,
}

impl ReLog {
    fn feed(&mut self, line: &str) {
        if let Some(rest) = line.split_once("joined as #").map(|(_, r)| r) {
            // Only the first form (`#N; already in: [...]`) carries the list.
            let id = leading_number(rest);
            if let (Some(id), Some(list)) = (id, rest[id.map_or(0, |i| i.to_string().len())..].strip_prefix("; already in: [")) {
                self.me = Some(id);
                self.seen = true;
                let list = list.split(']').next().unwrap_or("");
                let mut found = 0u32;
                for part in list.split('#').skip(1) {
                    if let Some(other) = leading_number(part) {
                        self.others.insert(other);
                        found += 1;
                    }
                }
                // A list without ids still counts its entries.
                if found == 0 && !list.trim().is_empty() {
                    for k in 0..list.split(',').count() as u32 {
                        self.others.insert(u32::MAX - k);
                    }
                }
            }
            return;
        }
        if let Some(max) = between(line, "(max ", " players)") {
            self.max = max.trim().parse().ok().filter(|m: &u32| *m > 0);
            return;
        }
        // `#N "name" joined` / `#N "name" left`
        if let Some(rest) = line.split_once("] #").map(|(_, r)| r) {
            if let Some(id) = leading_number(rest) {
                let after = &rest[id.to_string().len()..];
                if after.starts_with(" \"") {
                    if after.trim_end().ends_with(" joined") && Some(id) != self.me {
                        self.others.insert(id);
                    } else if after.trim_end().ends_with(" left") {
                        self.others.remove(&id);
                    }
                }
            }
        }
    }

    fn online(&self) -> Online {
        Online { server: None, players: self.seen.then(|| 1 + self.others.len() as u32), max: self.max }
    }
}

fn activity(c: &Config, title: &str, mode: Mode, online: &Online, start: u64, nonce: u64) -> String {
    let (details, state) = lines(mode, online, c);
    let mut assets = String::new();
    if !c.large_image.is_empty() {
        assets.push_str(&format!("\"large_image\":\"{}\",\"large_text\":\"{}\"", esc(&c.large_image), esc(&format!("{title} · {details}"))));
    }
    if !c.small_image.is_empty() {
        if !assets.is_empty() {
            assets.push(',');
        }
        assets.push_str(&format!("\"small_image\":\"{}\",\"small_text\":\"{}\"", esc(&c.small_image), esc(&c.small_text)));
    }
    let buttons = if c.button_url.starts_with("https://") && !c.button_label.is_empty() {
        format!(",\"buttons\":[{{\"label\":\"{}\",\"url\":\"{}\"}}]", esc(&c.button_label), esc(&c.button_url))
    } else {
        String::new()
    };
    format!(
        "{{\"cmd\":\"SET_ACTIVITY\",\"nonce\":\"{nonce}\",\"args\":{{\"pid\":{},\"activity\":{{\"name\":\"{}\",\"details\":\"{}\",\"state\":\"{}\",\"timestamps\":{{\"start\":{start}}},\"assets\":{{{assets}}}{buttons}}}}}}}",
        std::process::id(),
        esc(&format!("{title} with Omega VI")),
        esc(&details),
        esc(&state),
    )
}

fn clear(nonce: u64) -> String {
    format!("{{\"cmd\":\"SET_ACTIVITY\",\"nonce\":\"{nonce}\",\"args\":{{\"pid\":{}}}}}", std::process::id())
}

fn connect(app_id: &str) -> Option<File> {
    for n in 0..10 {
        let Ok(mut f) = OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{n}")) else {
            continue;
        };
        let hello = format!("{{\"v\":1,\"client_id\":\"{}\"}}", esc(app_id));
        if f.write_all(&frame(0, &hello)).is_ok() {
            return Some(f);
        }
    }
    None
}

/// Reads and drops what Discord sent (its answers), without blocking.
/// False once the pipe is gone.
fn drain(f: &mut File) -> bool {
    use windows_sys::Win32::System::Pipes::PeekNamedPipe;
    loop {
        let mut avail = 0u32;
        // SAFETY: a valid pipe handle owned by `f`, and one out pointer.
        let ok = unsafe {
            PeekNamedPipe(f.as_raw_handle(), std::ptr::null_mut(), 0, std::ptr::null_mut(), &mut avail, std::ptr::null_mut())
        };
        if ok == 0 {
            return false;
        }
        if avail == 0 {
            return true;
        }
        let mut buf = vec![0u8; avail.min(65536) as usize];
        if f.read(&mut buf).is_err() {
            return false;
        }
    }
}

/// Starts the presence for a running game titled `title` (once). Does
/// nothing without an application id.
pub fn start(title: String, store_id: String) {
    STARTED.call_once(|| {
        let c = config();
        if c.app_id.is_empty() {
            set_status("No Discord application id (OMEGA_DISCORD_APP_ID or discord.ini).");
            tracing::info!("Discord presence: no application id, not started");
            return;
        }
        let title = if title.is_empty() { "Omega VI".to_owned() } else { title };
        if std::thread::Builder::new().name("omega-discord".into()).spawn(move || run(c, title, store_id)).is_err() {
            set_status("Could not start.");
        }
    });
}

fn run(mut c: Config, title: String, store_id: String) {
    // The title's own picture, once, off the game's threads; the Omega icon
    // shows meanwhile and when the catalog has none.
    if c.large_image.is_empty() {
        c.large_image = OMEGA_ICON.into();
        if c.art_lookup {
            if let Some(url) = catalog_art(&store_id) {
                tracing::info!(%url, "Discord presence: title picture found");
                c.large_image = url;
            } else {
                tracing::info!(store_id, "Discord presence: no catalog picture, showing the Omega icon");
            }
        }
    }
    let start = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let mode = mode_from(&|k| std::env::var(k).ok());
    // The multiplayer mod's own log says who is in; only for those modes.
    let since = SystemTime::now().checked_sub(Duration::from_secs(120)).unwrap_or(UNIX_EPOCH);
    let log_dir = std::env::var_os("OMEGA_PRESENCE_LOG_DIR")
        .or_else(|| (mode == Mode::ViMp).then(|| std::env::var_os("LARP_MODS_DIR")).flatten())
        .map(std::path::PathBuf::from)
        .filter(|d| d.is_absolute());
    let mut log = match mode {
        Mode::ViMp => Some(Log::ViMp(ViMpLog::default())),
        Mode::Revived => Some(Log::Revived(ReLog::default())),
        _ => None,
    };
    let mut follower = Follower::default();
    let mut last_read: Option<Instant> = None;
    let mut online = Online::default();
    let mut shown_lines = (String::new(), String::new());
    let mut pipe: Option<File> = None;
    let mut shown = false;
    let mut last_send = Instant::now();
    let mut last_try: Option<Instant> = None;
    let mut nonce = 1u64;
    let mut seen = None;
    loop {
        std::thread::sleep(Duration::from_millis(500));
        // The launcher's switch is a change of settings.ini; F1's is at once.
        crate::settings::poll_external("discord_presence", &mut seen);
        let want = enabled();
        // The mod's log, every 3 s while the presence is on.
        if want && last_read.map_or(true, |t| t.elapsed() >= Duration::from_secs(3)) {
            last_read = Some(Instant::now());
            if let (Some(dir), Some(log)) = (log_dir.as_deref(), log.as_mut()) {
                follower.poll(dir, mode == Mode::ViMp, since, log);
                online = log.online();
            }
        }
        if let Some(f) = pipe.as_mut() {
            if !drain(f) {
                pipe = None;
                shown = false;
            }
        }
        match (want, pipe.is_some()) {
            (true, false) => {
                set_status("On, waiting for Discord.");
                if last_try.is_some_and(|t| t.elapsed() < Duration::from_secs(15)) {
                    continue;
                }
                last_try = Some(Instant::now());
                pipe = connect(&c.app_id);
                shown = false;
                if pipe.is_some() {
                    // Discord answers the hello before it takes an activity.
                    std::thread::sleep(Duration::from_millis(500));
                }
            }
            (true, true) => {
                // Sent again every 30 s, so a Discord that restarts is not missed,
                // and when the text changed (at most every 5 s: Discord limits updates).
                let now_lines = lines(mode, &online, &c);
                let changed = now_lines != shown_lines && last_send.elapsed() >= Duration::from_secs(5);
                if !shown || changed || last_send.elapsed() > Duration::from_secs(30) {
                    nonce += 1;
                    let ok = pipe.as_mut().is_some_and(|f| f.write_all(&frame(1, &activity(&c, &title, mode, &online, start, nonce))).is_ok());
                    if ok {
                        shown = true;
                        shown_lines = now_lines;
                        last_send = Instant::now();
                        set_status("On: shown on Discord.");
                    } else {
                        pipe = None;
                        shown = false;
                    }
                }
            }
            (false, true) => {
                nonce += 1;
                if let Some(f) = pipe.as_mut() {
                    let _ = f.write_all(&frame(1, &clear(nonce)));
                }
                pipe = None;
                shown = false;
                set_status("Off.");
            }
            (false, false) => set_status("Off."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_name_reads_the_manifest() {
        assert_eq!(
            title_name("<ShellVisuals DefaultDisplayName=\"Grand Theft Auto VI\" X=\"1\"/>").as_deref(),
            Some("Grand Theft Auto VI")
        );
        assert_eq!(title_name("<Game/>"), None);
    }

    #[test]
    fn catalog_answer_gives_the_box_art() {
        let j = r#"{"Images":[{"ImagePurpose":"Logo","Uri":"//img.example/logo.png"},{"ImagePurpose":"BoxArt","Height":1,"Uri":"//img.example/box.png"}]}"#;
        assert_eq!(pick_art(j).as_deref(), Some("https://img.example/box.png"));
        assert_eq!(pick_art("{}"), None);
    }

    fn config_for_tests() -> Config {
        Config {
            app_id: "1".into(),
            art_lookup: true,
            large_image: "title".into(),
            small_image: "omega".into(),
            small_text: "Using Omega VI".into(),
            button_label: "Download Omega VI".into(),
            button_url: "https://example.org/r".into(),
            show_server: true,
            show_players: true,
        }
    }

    fn env_of(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |k| pairs.iter().find(|(name, _)| *name == k).map(|(_, v)| (*v).to_owned())
    }

    #[test]
    fn activity_has_the_expected_shape() {
        let c = config_for_tests();
        let j = activity(&c, "A \"B\"", Mode::Story, &Online::default(), 5, 2);
        assert!(j.contains("\"details\":\"Story mode\""));
        assert!(j.contains("\"state\":\"Single player\""));
        assert!(j.contains("\"name\":\"A \\\"B\\\" with Omega VI\""));
        assert!(j.contains("\"large_text\":\"A \\\"B\\\" · Story mode\""));
        assert!(j.contains("\"buttons\":[{\"label\":\"Download Omega VI\""));
        assert!(j.starts_with('{') && j.ends_with('}'));
    }

    #[test]
    fn the_mode_follows_the_launcher() {
        assert_eq!(mode_from(&env_of(&[])), Mode::Story);
        assert_eq!(mode_from(&env_of(&[("OMEGA_SINGLE_MODE", "sandbox")])), Mode::Sandbox);
        assert_eq!(mode_from(&env_of(&[("OMEGA_SINGLE_MODE", "story")])), Mode::Story);
        assert_eq!(mode_from(&env_of(&[("OMEGA_SANDBOX", "1")])), Mode::Sandbox);
        // A save folder moved for Single Player is not a multiplayer mode.
        assert_eq!(mode_from(&env_of(&[("OMEGA_COOP_SAVE_DIR", "x"), ("OMEGA_SINGLE_MODE", "sandbox")])), Mode::Sandbox);
        assert_eq!(mode_from(&env_of(&[("OMEGA_COOP_SAVE_DIR", "x")])), Mode::Story);
        assert_eq!(mode_from(&env_of(&[("OMEGA_PRESENCE_MODE", "kerosene")])), Mode::Story);
        assert_eq!(mode_from(&env_of(&[("VIMP_CONFIG", "x")])), Mode::ViMp);
        assert_eq!(mode_from(&env_of(&[("OMEGA_REVIVED_RUNNER", "x")])), Mode::Revived);
        // The launcher's word wins over what else is set.
        assert_eq!(mode_from(&env_of(&[("OMEGA_PRESENCE_MODE", "vimp"), ("OMEGA_SINGLE_MODE", "sandbox")])), Mode::ViMp);
        assert_eq!(mode_from(&env_of(&[("OMEGA_PRESENCE_MODE", "Revived")])), Mode::Revived);
        assert_eq!(mode_from(&env_of(&[("OMEGA_PRESENCE_MODE", "story"), ("VIMP_CONFIG", "x")])), Mode::Story);
    }

    #[test]
    fn server_names_never_show_an_address_or_a_path() {
        assert_eq!(clean_server("AUTHENTIC VI:MP").as_deref(), Some("AUTHENTIC VI:MP"));
        assert_eq!(clean_server("  Vice City RP v1.2  ").as_deref(), Some("Vice City RP v1.2"));
        assert_eq!(clean_server("Caf\u{e9} \u{d1}o\u{f1}o").as_deref(), Some("Caf\u{e9} \u{d1}o\u{f1}o"));
        for bad in [
            "",
            "   ",
            "203.0.113.7",
            "203.0.113.7:7788",
            "Play on 10.0.0.2 now",
            "example.com",
            "play.example.com:30140",
            "my-home.ddns.net",
            "[2001:db8::1]:7777",
            "2001:db8::1",
            "localhost",
            "C:\\Users\\someone",
            "/home/someone",
            "someone@example.org",
            "host:7788",
        ] {
            assert_eq!(clean_server(bad), None, "{bad:?}");
        }
        let long = "x".repeat(80);
        assert_eq!(clean_server(&long).map(|s| s.chars().count()), Some(40));
        assert_eq!(clean_server("bad\u{7}name").as_deref(), Some("badname"));
    }

    #[test]
    fn the_text_says_the_mode_the_server_and_the_players() {
        let c = config_for_tests();
        let online = Online { server: Some("AUTHENTIC VI:MP".into()), players: Some(2), max: Some(32) };
        assert_eq!(lines(Mode::Story, &online, &c), ("Story mode".into(), "Single player".into()));
        assert_eq!(lines(Mode::Sandbox, &online, &c), ("Sandbox mode".into(), "Single player".into()));
        assert_eq!(
            lines(Mode::ViMp, &online, &c),
            ("Multiplayer · VI-MP".into(), "AUTHENTIC VI:MP · 2 of 32 players".into())
        );
        let room = Online { server: None, players: Some(3), max: None };
        assert_eq!(lines(Mode::Revived, &room, &c), ("Multiplayer · ReVIved MP".into(), "3 players".into()));
        let alone = Online { server: None, players: Some(1), max: Some(16) };
        assert_eq!(lines(Mode::Revived, &Online { server: None, players: Some(1), max: None }, &c).1, "1 player");
        assert_eq!(lines(Mode::Revived, &alone, &c).1, "1 of 16 players");
        assert_eq!(lines(Mode::Revived, &Online::default(), &c).1, "In an online session");
        // The switches hide each part.
        let mut hidden = config_for_tests();
        hidden.show_server = false;
        assert_eq!(lines(Mode::ViMp, &online, &hidden).1, "2 of 32 players");
        hidden.show_players = false;
        assert_eq!(lines(Mode::ViMp, &online, &hidden).1, "In an online session");
    }

    #[test]
    fn vimp_log_gives_the_server_and_the_players_in() {
        let mut log = ViMpLog::default();
        for line in [
            "[14:19:11.690 s23279.388] welcome: we are player 14349",
            "[14:19:11.690] freeroam: server \"AUTHENTIC VI:MP\" (1/32 players), no spawn point",
            "[14:19:11.878 s1] pvp: player 13935 (barwi): copy in the civilians' group, invincible (1 so far)",
            "[14:19:12.000 s1] player 14225 (): no news for 5 s, removed (kept 60 s in case its news comes again)",
            "[14:19:13.528 s1] ent 14349 (Someone): made | off 1.00 m",
            "[14:19:13.600 s1] ent 20001 (Other): made | off 1.00 m",
        ] {
            log.feed(line);
        }
        let on = log.online();
        assert_eq!(on.server.as_deref(), Some("AUTHENTIC VI:MP"));
        assert_eq!(on.max, Some(32));
        // Me, barwi and Other; the unnamed ghost and my own entity do not count.
        assert_eq!(on.players, Some(3));
        log.feed("[14:19:20.545 s1] entity 13935 (barwi) gone");
        log.feed("[14:19:20.545 s1] entity 14313 () gone");
        assert_eq!(log.online().players, Some(2));
        log.feed("[14:19:21.000 s1] entity 20001 (Other) gone");
        assert_eq!(log.online().players, Some(1));
    }

    #[test]
    fn vimp_log_hides_a_server_that_is_an_address() {
        let mut log = ViMpLog::default();
        log.feed("[0] freeroam: server \"203.0.113.7:7788\" (1/8 players)");
        assert_eq!(log.online().server, None);
        assert_eq!(log.online().max, Some(8));
    }

    #[test]
    fn revived_log_counts_who_joined_and_left() {
        let mut log = ReLog::default();
        assert_eq!(log.online().players, None);
        for line in [
            "[    0.205] net: connecting to 203.0.113.7:7777 as \"SomeName\"",
            "[    0.220] joined as #1; already in: []",
            "[    1.221] player list: this server sends ping and voice (max 16 players)",
            "[    5.221] joined as #1, in world false, sent 0, snapshots 100, rtt 2.1 ms",
            "[   24.925] #2 \"gooseman\" joined",
            "[   77.169] #2 outfit: 5 items",
        ] {
            log.feed(line);
        }
        let on = log.online();
        assert_eq!(on.players, Some(2));
        assert_eq!(on.max, Some(16));
        assert_eq!(on.server, None);
        log.feed("[  524.447] #2 \"gooseman\" left");
        assert_eq!(log.online().players, Some(1));
        // Joining a room that already has people.
        let mut log = ReLog::default();
        log.feed("[    0.220] joined as #3; already in: [#1 \"a\", #2 \"b\"]");
        assert_eq!(log.online().players, Some(3));
        log.feed("[    9.000] #4 \"c\" joined");
        log.feed("[    9.100] #2 \"b\" left");
        assert_eq!(log.online().players, Some(3));
    }

    #[test]
    fn a_followed_log_is_read_as_it_grows_and_restarts_with_a_new_file() {
        let dir = std::env::temp_dir().join(format!("omega-discord-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("20261217-010101")).unwrap();
        let first = dir.join("20261217-010101").join("client.log");
        std::fs::write(&first, "[    0.220] joined as #1; already in: []\n[    1.0] #2 \"x\" joi").unwrap();
        let since = SystemTime::now().checked_sub(Duration::from_secs(60)).unwrap();
        let mut log = Log::Revived(ReLog::default());
        let mut follower = Follower::default();
        follower.poll(&dir, false, since, &mut log);
        // The cut line waits for its end.
        assert_eq!(log.online().players, Some(1));
        let mut text = std::fs::read_to_string(&first).unwrap();
        text.push_str("ned\n");
        std::fs::write(&first, text).unwrap();
        follower.poll(&dir, false, since, &mut log);
        assert_eq!(log.online().players, Some(2));
        // A file older than the run is not ours.
        let future = SystemTime::now() + Duration::from_secs(3600);
        assert!(newest_log(&dir, false, future).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}