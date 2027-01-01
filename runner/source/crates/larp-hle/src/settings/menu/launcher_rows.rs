//! The launcher's own settings, offered in F1 too. They are lines of its
//! `runner-preferences.txt` (`OMEGA_X` is saved as `DARNER_X`); the launcher reads
//! the file every second and gives them to the runner at its next start.
//! `ROWS` mirrors `tools/omega-launcher/ui/catalog.js`; a test holds the two together.

use std::path::{Path, PathBuf};

#[derive(Debug)]
pub(super) struct Row {
    pub key: &'static str,
    pub page: usize,
    pub label: &'static str,
    pub about: &'static str,
    /// The value an unsaved line stands for.
    def: &'static str,
    /// (saved value, shown text); a switch is `off` then `on`.
    pub choices: &'static [(&'static str, &'static str)],
}

const fn row(
    key: &'static str,
    page: usize,
    label: &'static str,
    about: &'static str,
    def: &'static str,
    choices: &'static [(&'static str, &'static str)],
) -> Row {
    Row { key, page, label, about, def, choices }
}

pub(super) const ROWS: &[Row] = &[
    row("OMEGA_MENU_CONSOLE", 0, "Console", "The emulated console's graphics profile.", "series-s",
        &[("series-s", "Series S (faster)"), ("series-x", "Series X")]),
    row("OMEGA_DLSS_PRESET", 0, "DLSS model", "Auto: what NVIDIA recommends for the mode the picture is upscaled at (M for performance, L for ultra performance, K for the rest). Default: the model the game ships with.", "",
        &[("", "Default"), ("auto", "Auto (by mode)"), ("k", "K"), ("j", "J"), ("m", "M"), ("l", "L")]),
    row("OMEGA_ENV_OMEGA_THIN_PROBES", 3, "Thin Ultra GI probes", "Uses fewer screen probes for the Ultra GI row when Ray-traced reflection tuning is active. Can affect lighting detail.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_ENV_OMEGA_RT_DENOISE", 4, "Ray-traced reflection tuning", "Applies Omega's reflection denoising and trace-distance tuning on the supported game build. Off leaves the game's values.", "0",
        &[("0", "off"), ("1", "on")]),
    row("OMEGA_ENV_OMEGA_RT_DENOISE_HISTORY", 4, "Longer reflection history", "Reduces grain when Ray-traced reflection tuning is enabled.", "0",
        &[("0", "off"), ("1", "on")]),
    row("OMEGA_ENV_OMEGA_RT_DENOISE_RAMP", 4, "Reflection history length", "How long the game keeps reflections from earlier frames. Shorter trails less behind moving cars and shows more grain. Needs Ray-traced reflection tuning, and replaces the length Longer reflection history picks.", "",
        &[("", "Default"), ("1", "1 (shortest)"), ("2", "2"), ("3", "3"), ("5", "5"), ("8", "8 (console)")]),
    row("OMEGA_ENV_LARP_RR_MIRROR_BIAS", 4, "Sharper moving chrome", "Tells Ray Reconstruction to trust the newest frame on polished metal. May cut streaks on chrome and add grain or shimmer. Needs Ray Reconstruction.", "",
        &[("", "Off"), ("0.3", "Low"), ("0.6", "Medium"), ("0.9", "High")]),
    row("OMEGA_VRAM_BUDGET_MB", 11, "Video memory limit", "", "",
        &[("", "Auto"), ("4096", "4 GB"), ("6144", "6 GB"), ("8192", "8 GB"), ("10240", "10 GB"), ("12288", "12 GB")]),
    row("OMEGA_MFG_UNLOCK", 5, "Multi frame generation on RTX 20, 30 and 40", "Loads the experimental MFG-Unlocker at the next start for 3x or 4x DLSS frame generation. Neural rendering pauses above 2x. Switch it off if the game crashes.", "",
        &[("", "off"), ("1", "on")]),
    row("OMEGA_FG_FPS_CAP", 5, "Frame generation FPS cap", "Limits displayed FPS while frame generation is active. Applies on restart.", "",
        &[("", "Unlimited"), ("60", "60"), ("90", "90"), ("120", "120"), ("144", "144"), ("165", "165"), ("240", "240")]),
    row("OMEGA_ENV_LARP_GAME_LANGUAGE", 7, "Game language", "Changes game text and subtitles at the next launch.", "",
        &[("", "System default"), ("en-US", "English"), ("fr-FR", "Français"), ("de-DE", "Deutsch"), ("it-IT", "Italiano"), ("es-ES", "Español (España)"), ("es-MX", "Español (Latinoamérica)"), ("pt-BR", "Português (Brasil)"), ("pt-PT", "Português (Portugal)"), ("ru-RU", "Русский"), ("pl-PL", "Polski"), ("ko-KR", "한국어"), ("zh-CN", "简体中文"), ("zh-TW", "繁體中文")]),
    row("OMEGA_SKIP_BINK", 7, "Skip intro videos", "Skips the logos and intro videos at the start. Videos during play still play.", "",
        &[("", "off"), ("1", "on")]),
    row("OMEGA_STEADIER_SOUND", 7, "Steadier sound", "Decodes sound up to 150 ms ahead and uses Windows' audio scheduling, against crackling and dropouts.", "",
        &[("", "off"), ("1", "on")]),
    row("OMEGA_ENV_OMEGA_FIRST_PERSON_GAME_SWITCH", 7, "First person uses the game's own view switch", "On: first person asks the game to change view, as Kerosene does, instead of making a second camera. Off: the old camera.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_ENV_LARP_WEATHER_FIX", 7, "Dynamic weather fix", "Keeps story-mode weather changing with the seasons, on the supported game build. Leave Kerosene’s Fix Game Weather off with it. Turn it off for the hurricane mission, which may stop progressing with it.", "",
        &[("", "off"), ("1", "on")]),
    row("OMEGA_FPS_LINE", 9, "FPS at the top", "Compact: a small see-through line with FPS, and the frame generation rate while it runs. Card: with frame times too.", "1",
        &[("0", "Off"), ("compact", "Compact"), ("1", "Card")]),
    row("OMEGA_HUD_SIDE", 9, "FPS and stats position", "Chooses where the frame rate and F3 panel appear.", "left",
        &[("left", "Top left"), ("right", "Top right"), ("bottom-left", "Bottom left"), ("bottom-right", "Bottom right")]),
    row("OMEGA_PANEL_FPS", 10, "FPS and frame time", "Frames a second, how long a frame takes, and the longest frame lately (a stutter shows up there).", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_PANEL_PICTURE", 10, "Resolution and frame generation", "The size the game draws at, the size shown, and frame generation.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_PANEL_GPU", 10, "GPU use", "How busy the GPU is, and how much is copied each frame. A busy GPU means the GPU limits your FPS.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_PANEL_MEMORY", 10, "Game RAM and VRAM", "The RAM the game uses, and the video memory it uses out of what Windows gives it, plus shared memory.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_PANEL_CPU", 10, "CPU use and pipelines", "How busy the CPU is: the game, the whole PC and the busiest thread. How many pipelines are ready.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_MOUSE_KEYBOARD", 8, "Mouse and keyboard", "Off leaves gameplay input to the controller. Native keys are changed with F2.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_ENV_OMEGA_PROMPT_ROUTES", 8, "Button prompts follow presses", "With Button prompts on Auto, the prompt glyphs follow the last device pressed, as on a console. Off: the glyphs only switch with the device the game detects.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_DS_TRIGGERS", 8, "DualSense adaptive triggers", "Trigger resistance and rumble from the game on a PlayStation 5 controller.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_DS_LIGHTBAR", 8, "DualSense light bar", "", "",
        &[("", "The game's"), ("red", "Red"), ("amber", "Amber"), ("magenta", "Magenta"), ("white", "White"), ("000000", "Off")]),
    row("OMEGA_ENV_OMEGA_PAD_A_ALL", 8, "Controller A on every action", "Gives the keys the same actions as pad A in every place the foot layout uses it.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_ENV_OMEGA_MELEE_A", 8, "Melee on A", "Pad A also does the melee actions, with the prompt showing the sprint key.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_ENV_OMEGA_SPACE_CONFIRM", 8, "Space confirms in menus", "Space accepts in menus and dialogue.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_ENV_OMEGA_WHEEL_KEYS", 8, "Space and X in the weapon wheel", "Wheel notches act as keys in the weapon and radio wheels.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_ENV_OMEGA_AIM_R_RELOAD", 8, "Aim key reloads", "R reloads while aiming. Off keeps the aim key's dialogue keys always.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_ENV_OMEGA_RADIO_SCROLL_TRIGGERS", 8, "Radio wheel scroll triggers", "Scrolling steps through the radio. Off restores the quick-select.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_ENV_OMEGA_CONTEXT_X_ALL", 8, "X sends every contextual action", "The X key sends all pad-X context actions.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_ENV_OMEGA_DRIVE_X", 8, "X while driving", "X works while driving.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_ENV_OMEGA_BINDINGS_SAVE_RETRY", 8, "Retry saving key bindings", "Saves bindings.ini again when the launcher or a scanner holds it for a moment.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_ENV_OMEGA_SEND_FINE", 13, "Send work to the GPU in finer pieces", "Patch 93. On: the title's early work is handed to the card in smaller pieces so it starts sooner. Off restores the upstream values.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_ENV_OMEGA_RAW_OWN_LEVEL", 13, "Raw reflections at your quality", "Test. With Raw reflections on, keeps your Reflections quality instead of forcing Ultra. May give more FPS; reflections may smear or go back to the game's own.", "",
        &[("", "off"), ("1", "on")]),
    row("OMEGA_ENV_OMEGA_SCOPED_BARRIERS", 13, "Narrower GPU waits", "Patch 92. On: the waits between GPU steps cover only what was used. Off: the wider upstream waits. Switch it off first if the picture breaks. Not used while Raw reflections are on.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_ENV_OMEGA_BATCH_DETILE", 13, "Batch texture detiling", "Patch 92. On: textures are unpacked in batches, so fewer separate GPU jobs. Off: one by one, as upstream.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_ENV_LARP_RT_FAST_TRACE", 13, "Ray tracing fast trace", "Upstream switch. All promotes the big ray tracing structures for faster tracing; Off turns that off. Empty uses the runner's own default.", "",
        &[("", "Runner default"), ("all", "All"), ("0", "Off")]),
    row("OMEGA_ENV_LARP_RR_PRESET", 13, "Ray Reconstruction model preset", "Which NVIDIA Ray Reconstruction model runs. Empty is the runner's own (F). Another preset may cost less or look different: compare by eye and in the stats panel. The Ray Reconstruction switch is under Picture.", "",
        &[("", "Runner default (F)"), ("D", "D"), ("E", "E")]),
    row("OMEGA_ENV_LARP_PINGPONG_EXCHANGE", 13, "Wave32 shader exchange", "Leave this off. It is an older shader shortcut that upstream turned off after reports of doubled and smeared reflections on NVIDIA cards. Changing it means all shaders are translated again.", "",
        &[("", "off"), ("1", "on")]),
    row("OMEGA_ENV_OMEGA_REFLECTION_DEFAULTS", 13, "Omega graphics defaults", "Uses Omega's defaults for water reflections, screen-space reflection samples, indirect lighting and sun shadows.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_ENV_OMEGA_SUN_SHADOWS", 13, "Default to Medium sun shadows", "Uses Medium sun shadows as an Omega default when Omega graphics defaults are on. Off leaves the title's default. An explicit sun-shadow setting takes priority.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_ENV_OMEGA_GI_MEDIUM", 13, "Default to Medium global illumination", "On: indirect light and ray-traced reflections are calculated at half size, which is faster. Off: the Ultra default below can apply, with smoother reflections on glossy cars.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_ENV_OMEGA_FULL_RES_REFLECTIONS", 13, "Default to Ultra global illumination", "Applies when the Medium default above is off. Reflections are then calculated at full size. Costs up to about 1 FPS in our tests, and may cost more in heavy scenes.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_ENV_OMEGA_SSR_SAMPLES", 13, "Default to two screen-space reflection samples", "Uses two samples as Omega's default. Turning this off uses four samples.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_ENV_LARP_SUBRENDER_WORKERS", 13, "Recording threads", "Auto follows the runner’s CPU-based default. Title default lets the card work on the game’s compute passes beside its drawing, as on the console (not its reflections). Untested in long play.", "",
        &[("", "Auto"), ("5", "Title default (5)"), ("6", "6"), ("7", "7"), ("8", "8")]),
    row("OMEGA_ENV_OMEGA_CONSOLE_STREAM_SIZE", 13, "Load detail as early as the console", "The game loads models and textures later at a lower render resolution. On: it loads them at the console's distances. May cost some FPS and video memory.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_ENV_OMEGA_PLAY_TEST", 13, "Measure changes while I play", "Turns speed changes that keep the picture off and on for a few seconds at a time while you play, and shows on the launcher's Home page what each one saves. Automatic: on in the developer launcher only.", "",
        &[("", "Automatic"), ("1", "On"), ("0", "Off")]),
    row("OMEGA_ENV_OMEGA_PRESENT_QUEUE", 13, "Separate queue for showing frames", "Lets the card work on the next frame while DLSS frame generation runs. Off: everything on one queue, as before. Switch it off first if frame generation breaks or crashes.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_ENV_OMEGA_DIRECT_WRITES", 13, "Write game data straight to the card", "Puts the data the game makes for each frame directly into video memory, so the card does not stand still while it is copied. Needs Resizable BAR. Switch it off first if objects flicker or look broken.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_ENV_LARP_CARD_TIMES", 13, "GPU time per pass", "Logs the milliseconds the card spends on each pass, every few seconds, in the runner log. Small cost. Used for the 15 December table.", "",
        &[("", "off"), ("1", "on")]),
    row("OMEGA_GPU_CRASH_AUTO", 13, "Crash details after a graphics failure", "Collects light GPU crash details in the next runs after a graphics failure, until three clean exits. Helps crash reports.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_ENV_LARP_LOG", 13, "Runner log detail", "How much the runner writes to game-stderr.log. Info is what the launcher uses normally; Debug is large and slows the game.", "",
        &[("", "Info (normal)"), ("warn", "Warnings only"), ("debug", "Debug (large)")]),
    row("OMEGA_ENV_OMEGA_SIMULATION_STEP", 12, "Reduce low-FPS slow motion", "Lets the supported build advance more simulation time per frame below 15 FPS in single player. Does not raise FPS. Disable if physics feels unstable.", "0",
        &[("0", "off"), ("1", "on")]),
    row("OMEGA_ENV_OMEGA_SIX_M", 12, "Load SixM", "Shows the SixM tile when the official launcher is installed.", "0",
        &[("0", "off"), ("1", "on")]),
    row("OMEGA_OMEGA_START_MENU", 12, "Start menu", "On: the game opens on Omega's start menu (Continue, GitHub, Multiplayer when a multiplayer mod is installed, Settings). Off: straight to the game's own start screen. Costs nothing once you are in the game.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_ENV_OMEGA_START_ICONS", 12, "Start menu icons", "The tile icons on the start menu.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_ENV_OMEGA_START_GROUND", 12, "Start menu skyline", "The shore, lamps and horizon line behind the start menu.", "",
        &[("0", "off"), ("", "on")]),
    row("OMEGA_ENV_OMEGA_EARLY_WINDOW_BRAND", 12, "Name the early window", "Names the first window Omega VI instead of leaving it blank.", "",
        &[("0", "off"), ("", "on")]),
];

#[cfg(test)]
thread_local! {
    pub(super) static TEST_PATH: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// The launcher's file, if there is one to save to.
fn path() -> Option<PathBuf> {
    #[cfg(test)]
    return TEST_PATH.with(|path| path.borrow().clone());
    #[cfg(not(test))]
    {
        if let Some(path) = std::env::var_os("OMEGA_LAUNCHER_PREFS") {
            return Some(PathBuf::from(path));
        }
        let path = Path::new(&std::env::var_os("LOCALAPPDATA")?).join("Omega/launcher-ng/runner-preferences.txt");
        path.is_file().then_some(path)
    }
}

/// The rows of a page; none without a launcher.
pub(super) fn on(page: usize) -> impl Iterator<Item = usize> {
    let there = path().is_some();
    (0..ROWS.len()).filter(move |&i| there && ROWS[i].page == page)
}

fn file_key(key: &str) -> String {
    format!("DARNER_{}", key.strip_prefix("OMEGA_").unwrap_or(key))
}

fn saved(text: &str, key: &str) -> Option<String> {
    let key = file_key(key);
    text.lines()
        .filter_map(|line| line.split_once('='))
        .filter(|(name, _)| name.trim() == key)
        .map(|(_, value)| value.trim().to_owned())
        .last()
}

impl Row {
    /// The choice in effect from the next start.
    pub(super) fn current(&self) -> usize {
        let text = path().and_then(|path| std::fs::read_to_string(path).ok()).unwrap_or_default();
        let value = match saved(&text, self.key) {
            // An older launcher saved "on" as empty for these two.
            Some(v) if v.is_empty() && matches!(self.key, "OMEGA_ENV_OMEGA_RT_DENOISE" | "OMEGA_ENV_OMEGA_RT_DENOISE_HISTORY") => "1".to_owned(),
            Some(v) => v,
            None => self.def.to_owned(),
        };
        self.choices
            .iter()
            .position(|&(v, _)| v == value)
            .or_else(|| self.choices.iter().position(|&(v, _)| v == self.def))
            .unwrap_or(self.choices.len() - 1)
    }

    pub(super) fn text(&self) -> &'static str {
        self.choices[self.current()].1
    }

    /// Saves the choice one step on or back.
    pub(super) fn step(&self, forward: bool) -> std::io::Result<()> {
        let n = self.choices.len();
        let next = (self.current() + if forward { 1 } else { n - 1 }) % n;
        let path = path().ok_or(std::io::ErrorKind::NotFound)?;
        save(&path, &file_key(self.key), self.choices[next].0)
    }
}

/// Replaces the key's lines and keeps the rest, as the launcher writes it.
fn save(path: &Path, key: &str, value: &str) -> std::io::Result<()> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let mut found = false;
    let mut out = String::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        if line.split_once('=').is_some_and(|(name, _)| name.trim() == key) {
            found = true;
            out += &format!("{key}={value}");
        } else {
            out += line;
        }
        out += "\r\n";
    }
    if !found {
        out += &format!("{key}={value}\r\n");
    }
    let pending = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&pending, out)?;
    let result = std::fs::rename(&pending, path);
    if result.is_err() {
        let _ = std::fs::remove_file(&pending);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn omega_every_launcher_setting_is_in_the_menu() {
        let catalog = include_str!("../../../../../../../tools/omega-launcher/ui/catalog.js");
        let sections = &catalog[catalog.find("const SECTIONS").unwrap()..catalog.find("const LAUNCHER_DEFAULTS").unwrap()];
        // In F1 under its own name, the launcher's alone, or owned content.
        let left_out = ["OMEGA_ENV_LARP_RAIN_FIX", "OMEGA_PROMPTS", "OMEGA_PANEL", "OMEGA_PRELOAD_JOBS",
            "OMEGA_OWN_ULTIMATE_EDITION", "OMEGA_OWN_VICE_CITY_PACK", "OMEGA_PHOTOS_DIR",
            "OMEGA_GAME_DISPLAY", "OMEGA_ENV_LARP_WINDOW_MEMORY"];
        for part in sections.split("key: \"OMEGA_").skip(1) {
            let key = format!("OMEGA_{}", &part[..part.find('"').unwrap()]);
            assert!(left_out.contains(&key.as_str()) || ROWS.iter().any(|r| r.key == key), "{key} is not in F1");
        }
    }

    #[test]
    fn omega_launcher_rows_save_where_the_launcher_reads() {
        let path = std::env::temp_dir().join(format!("omega-prefs-{}.txt", std::process::id()));
        std::fs::write(&path, "# keep\nDARNER_MENU_CONSOLE=series-x\n").unwrap();
        TEST_PATH.with(|p| *p.borrow_mut() = Some(path.clone()));
        let row = ROWS.iter().find(|r| r.key == "OMEGA_ENV_LARP_WEATHER_FIX").unwrap();
        assert_eq!(row.text(), "off");
        row.step(true).unwrap();
        assert_eq!(row.text(), "on");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "# keep\r\nDARNER_MENU_CONSOLE=series-x\r\nDARNER_ENV_LARP_WEATHER_FIX=1\r\n");
        TEST_PATH.with(|p| *p.borrow_mut() = None);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(on(row.page).count(), 0);
    }
}
