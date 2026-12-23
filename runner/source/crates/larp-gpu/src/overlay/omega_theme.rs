//! The launcher's themes for the F1 menu and the overlays, kept in step
//! through `%LOCALAPPDATA%\Omega\theme.txt`: the launcher writes its theme and
//! the custom ones there, and a theme picked in the F1 menu rewrites the
//! file's `current=` line, which the launcher reads back.
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use larp_overlay::{Rgb, Theme};

/// What a theme is made from: the launcher's own colours.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Choice {
    pub id: String,
    pub name: String,
    pub bg: Rgb,
    pub accent: Rgb,
    /// The launcher's two-colour swatch, upper left and lower right.
    pub swatch: [Rgb; 2],
    /// The background's soft lights, top right and bottom left.
    pub glows: [Rgb; 2],
    panel: Rgb,
    on_accent: Rgb,
    line: Rgb,
    muted: Rgb,
    subtle: Rgb,
}

struct State {
    choices: Vec<Choice>,
    picked: String,
    read: Instant,
}

impl State {
    fn current(&self) -> usize {
        self.choices.iter().position(|c| c.id == self.picked).unwrap_or(0)
    }
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// The launcher's `app.css`: id, name, background, card, accent, text on the
/// accent, line, muted and faint text; then the swatch's two colours and the
/// two glows.
const BUILT_IN: [(&str, &str, [u32; 7], [u32; 4]); 5] = [
    ("omega", "Omega", [0x100c18, 0x211930, 0xbe78ff, 0x1b0a2e, 0xa082c8, 0xc9bdd8, 0xa294b4], [0xbe78ff, 0x1e172e, 0x5b2fa0, 0x3b2a8f]),
    ("classic", "Classic", [0x120d1a, 0x251d36, 0x8ce8e1, 0x0c272b, 0xa082c8, 0xc9bdd8, 0xa294b4], [0x8ce8e1, 0xb685f7, 0x5b2fa0, 0x1f7f86]),
    ("sunset", "Sunset", [0x160b14, 0x2f1829, 0xff6896, 0x2e0514, 0xc882a5, 0xc9bdd8, 0xa294b4], [0xff6896, 0xff965a, 0xa0285f, 0xb4542a]),
    ("ocean", "Ocean", [0x09111c, 0x14263d, 0x56b4ff, 0x04192e, 0x78a0c8, 0xc9bdd8, 0xa294b4], [0x56b4ff, 0x14263d, 0x1c4f94, 0x13706c]),
    ("black", "Black", [0x000000, 0x141417, 0xbe78ff, 0x1b0a2e, 0x9696a5, 0xc3c3cc, 0x92929e], [0x000000, 0xbe78ff, 0x000000, 0x000000]),
];

fn built_in() -> Vec<Choice> {
    BUILT_IN
        .iter()
        .map(|&(id, name, [bg, panel, accent, on_accent, line, muted, subtle], [a, b, top, bottom])| Choice {
            id: id.into(),
            name: name.into(),
            bg: Rgb::hex(bg),
            panel: Rgb::hex(panel),
            accent: Rgb::hex(accent),
            swatch: [Rgb::hex(a), Rgb::hex(b)],
            glows: [Rgb::hex(top), Rgb::hex(bottom)],
            on_accent: Rgb::hex(on_accent),
            line: Rgb::hex(line),
            muted: Rgb::hex(muted),
            subtle: Rgb::hex(subtle),
        })
        .collect()
}

fn colour(text: &str) -> Option<Rgb> {
    let digits = text.strip_prefix('#')?;
    (digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| u32::from_str_radix(digits, 16).ok().map(Rgb::hex))
        .flatten()
}

/// Perceived lightness, 0 to 1.
fn light(Rgb([r, g, b]): Rgb) -> f32 {
    (f32::from(r) * 299.0 + f32::from(g) * 587.0 + f32::from(b) * 114.0) / 255_000.0
}

/// A custom theme, coloured as the launcher's `themeColours` does it.
fn custom(line: &str) -> Option<Choice> {
    let mut parts = line.split('|');
    let (id, name) = (parts.next()?, parts.next()?);
    let (mut bg, accent) = (colour(parts.next()?)?, colour(parts.next()?)?);
    let second = parts.next().and_then(colour).unwrap_or(accent);
    let chosen = bg;
    if light(bg) > 0.16 {
        bg = Rgb([0; 3]).mix(bg, 0.16 / light(bg));
    }
    Some(Choice {
        id: id.into(),
        name: name.into(),
        bg,
        panel: bg.mix(Rgb([255; 3]), 0.08),
        accent,
        swatch: [accent, chosen],
        glows: [bg.mix(accent, 0.5), bg.mix(second, 0.4)],
        on_accent: if light(accent) > 0.5 { Rgb::hex(0x14101c) } else { Rgb([255; 3]) },
        line: accent.mix(Rgb([150; 3]), 0.6),
        muted: Rgb::hex(0xc9bdd8),
        subtle: Rgb::hex(0xa294b4),
    })
}

fn parse(text: &str) -> State {
    let mut state = State { choices: built_in(), picked: "omega".into(), read: Instant::now() };
    for line in text.lines() {
        if let Some(id) = line.strip_prefix("current=") {
            state.picked = id.trim().into();
        } else {
            state.choices.extend(custom(line.trim()));
        }
    }
    state
}

/// `text` with `id` as its current theme, its other lines as they were.
fn with_current(text: &str, id: &str) -> String {
    let others = text.lines().filter(|line| !line.starts_with("current="));
    std::iter::once(format!("current={id}").as_str()).chain(others).map(|line| format!("{line}\n")).collect()
}

fn file() -> Option<PathBuf> {
    // Tests draw with the default theme, whatever this PC has picked.
    if cfg!(test) {
        return None;
    }
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Omega").join("theme.txt"))
}

fn load() -> State {
    parse(&file().and_then(|path| std::fs::read_to_string(path).ok()).unwrap_or_default())
}

/// How old the reading may get: the launcher may change the theme while the
/// game runs.
const STALE: Duration = Duration::from_secs(1);

fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if state.as_ref().is_some_and(|s| s.read.elapsed() >= STALE) {
        *state = None;
    }
    f(state.get_or_insert_with(load))
}

/// Reads the file again.
pub(super) fn reload() {
    let fresh = load();
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = Some(fresh);
}

/// The themes to choose from, and which of them shows.
pub(super) fn choices() -> (Vec<Choice>, usize) {
    with(|s| (s.choices.clone(), s.current()))
}

/// Picks the theme at `index` of [`choices`].
pub(super) fn pick(index: usize) {
    with(|s| {
        let Some(id) = s.choices.get(index).map(|c| c.id.clone()) else { return };
        s.picked = id;
        let Some(path) = file() else { return };
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            // Writing now could drop the custom themes.
            Err(_) => return,
        };
        // A theme that cannot be saved still shows for a moment.
        let _ = path.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(path, with_current(&text, &s.picked));
    });
}

/// The colours the overlays are drawn in.
pub(super) fn current() -> Theme {
    with(|s| colours(&s.choices[s.current()]))
}

fn colours(c: &Choice) -> Theme {
    // Tinted with the accent, as the launcher's are: white would turn them grey.
    Theme {
        bg: c.bg,
        panel: c.panel,
        surface: c.panel.mix(c.accent, 0.05),
        hover: c.panel.mix(c.accent, 0.12),
        line: c.panel.mix(c.accent, 0.16),
        line_strong: c.panel.mix(c.accent, 0.34),
        fg: Rgb::hex(0xf1eaf6),
        muted: c.muted,
        subtle: c.subtle,
        accent: c.accent,
        on_accent: c.on_accent,
        ok: Rgb::hex(0x7fe6b4),
        warn: Rgb::hex(0xf4c46c),
        danger: Rgb::hex(0xf07185),
        ..Theme::parse("vice")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn omega_theme_is_shared_with_the_launcher() {
        let file = "current=custom-1\ncustom-1|Mine|#101018|#4cc9f0|#7b61ff\nbroken|x|red|blue|green\n";
        let state = parse(file);
        assert_eq!(state.choices.len(), 6);
        assert_eq!(state.choices[state.current()].name, "Mine");
        assert_eq!(colours(&state.choices[state.current()]).accent, Rgb::hex(0x4cc9f0));
        // A pick in the game keeps the custom themes and is read back.
        let picked = with_current(file, "ocean");
        assert!(picked.starts_with("current=ocean\ncustom-1|Mine|"));
        let state = parse(&picked);
        assert_eq!((state.choices.len(), state.choices[state.current()].id.as_str()), (6, "ocean"));
        assert_eq!(with_current("", "black"), "current=black\n");
        let state = parse("current=gone");
        assert_eq!(state.choices[state.current()].id, "omega");
    }

    #[test]
    fn omega_theme_keeps_a_light_background_dark() {
        assert!(light(custom("a|b|#ffffff|#000000|#000000").unwrap().bg) <= 0.17);
    }
}
