//! The launcher's themes for the F1 menu and the overlays. The launcher writes
//! its theme and the custom ones to `%LOCALAPPDATA%\Omega\theme.txt`; a theme
//! picked in the F1 menu is kept beside it in `theme-game.txt`, and picking the
//! launcher's own again removes it, so the game follows the launcher.
use std::path::PathBuf;
use std::sync::Mutex;

use larp_overlay::{Rgb, Theme};

/// What a theme is made from: the launcher's own colours.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Choice {
    pub id: String,
    pub name: String,
    pub bg: Rgb,
    pub accent: Rgb,
    panel: Rgb,
    on_accent: Rgb,
    line: Rgb,
    muted: Rgb,
    subtle: Rgb,
}

struct State {
    choices: Vec<Choice>,
    launcher: String,
    picked: Option<String>,
}

impl State {
    fn current(&self) -> usize {
        let wanted = self.picked.as_deref().unwrap_or(&self.launcher);
        self.choices.iter().position(|c| c.id == wanted).unwrap_or(0)
    }
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// The launcher's `app.css`: id, name, background, card, accent, text on the
/// accent, line, muted and faint text.
const BUILT_IN: [(&str, &str, [u32; 7]); 5] = [
    ("omega", "Omega", [0x100c18, 0x211930, 0xbe78ff, 0x1b0a2e, 0xa082c8, 0xc9bdd8, 0xa294b4]),
    ("classic", "Classic", [0x120d1a, 0x251d36, 0x8ce8e1, 0x0c272b, 0xa082c8, 0xc9bdd8, 0xa294b4]),
    ("sunset", "Sunset", [0x160b14, 0x2f1829, 0xff6896, 0x2e0514, 0xc882a5, 0xc9bdd8, 0xa294b4]),
    ("ocean", "Ocean", [0x09111c, 0x14263d, 0x56b4ff, 0x04192e, 0x78a0c8, 0xc9bdd8, 0xa294b4]),
    ("black", "Black", [0x000000, 0x141417, 0xbe78ff, 0x1b0a2e, 0x9696a5, 0xc3c3cc, 0x92929e]),
];

fn built_in() -> Vec<Choice> {
    BUILT_IN
        .iter()
        .map(|&(id, name, [bg, panel, accent, on_accent, line, muted, subtle])| Choice {
            id: id.into(),
            name: name.into(),
            bg: Rgb::hex(bg),
            panel: Rgb::hex(panel),
            accent: Rgb::hex(accent),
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
    if light(bg) > 0.16 {
        bg = Rgb([0; 3]).mix(bg, 0.16 / light(bg));
    }
    Some(Choice {
        id: id.into(),
        name: name.into(),
        bg,
        panel: bg.mix(Rgb([255; 3]), 0.08),
        accent,
        on_accent: if light(accent) > 0.5 { Rgb::hex(0x14101c) } else { Rgb([255; 3]) },
        line: accent.mix(Rgb([150; 3]), 0.6),
        muted: Rgb::hex(0xc9bdd8),
        subtle: Rgb::hex(0xa294b4),
    })
}

fn parse(launcher: &str, picked: &str) -> State {
    let mut state = State { choices: built_in(), launcher: "omega".into(), picked: None };
    for line in launcher.lines() {
        if let Some(id) = line.strip_prefix("current=") {
            state.launcher = id.trim().into();
        } else {
            state.choices.extend(custom(line.trim()));
        }
    }
    let picked = picked.trim();
    state.picked = state.choices.iter().any(|c| c.id == picked).then(|| picked.into());
    state
}

fn file(name: &str) -> Option<PathBuf> {
    // Tests draw with the default theme, whatever this PC has picked.
    if cfg!(test) {
        return None;
    }
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Omega").join(name))
}

fn load() -> State {
    let read = |name| file(name).and_then(|path| std::fs::read_to_string(path).ok()).unwrap_or_default();
    parse(&read("theme.txt"), &read("theme-game.txt"))
}

fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(state.get_or_insert_with(load))
}

/// Reads the files again: the launcher may have changed them.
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
        s.picked = (id != s.launcher).then_some(id);
        let Some(path) = file("theme-game.txt") else { return };
        // A theme that cannot be saved still shows until the game closes.
        let _ = match &s.picked {
            Some(id) => std::fs::write(path, id),
            None => std::fs::remove_file(path),
        };
    });
}

/// The colours the overlays are drawn in.
pub(super) fn current() -> Theme {
    with(|s| colours(&s.choices[s.current()]))
}

fn colours(c: &Choice) -> Theme {
    let white = Rgb([255; 3]);
    Theme {
        bg: c.bg,
        panel: c.panel,
        surface: c.panel.mix(white, 0.05),
        hover: c.panel.mix(white, 0.10),
        line: c.panel.mix(c.line, 0.18),
        line_strong: c.panel.mix(c.line, 0.42),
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
    fn omega_theme_follows_the_launcher_and_a_pick_in_the_game() {
        let file = "current=custom-1\ncustom-1|Mine|#101018|#4cc9f0|#7b61ff\nbroken|x|red|blue|green\n";
        let state = parse(file, "");
        assert_eq!(state.choices.len(), 6);
        assert_eq!(state.choices[state.current()].name, "Mine");
        assert_eq!(colours(&state.choices[state.current()]).accent, Rgb::hex(0x4cc9f0));
        let state = parse(file, "ocean\n");
        assert_eq!(state.choices[state.current()].id, "ocean");
        let state = parse("", "gone");
        assert_eq!(state.choices[state.current()].id, "omega");
    }

    #[test]
    fn omega_theme_keeps_a_light_background_dark() {
        assert!(light(custom("a|b|#ffffff|#000000|#000000").unwrap().bg) <= 0.17);
    }
}
