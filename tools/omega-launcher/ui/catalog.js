// Every setting the launcher shows, in one table. DARNER_ keys and OMEGA_
// aliases (written as DARNER_) are lines of the runner's settings file, shared with its F1 menu. The others are
// fields of the launcher's own settings.json.
//
//   key      the line or field
//   label    shown name; help: one line under it
//   type     "choice" (a list), "toggle" (off/on), "folder"
//   choices  [value, label] pairs; a toggle has [off, on] (default ["", "1"])
//   def      the value the runner uses when the line is absent
//   needs    a flag of state.enabled that must be true (else greyed out)
//   unsetAs  the choice an unset (empty) line behaves as: shown as that choice, not as a
//            separate "Not set"
//   live     applies while the game runs (F1 shows it as LIVE)
//   test     an experiment: marked as a test
//   when     an info flag that must be true for the setting to be shown
"use strict";

// F1 mouse sensitivity steps (0.015 to 1.5, as menu.rs binds::sensitivity).
const SENS = Array.from({ length: 100 }, (_, i) => { const v = ((i + 1) * 0.015).toFixed(3); return [v, v]; });
const ON = ["", "1"];

// Tooltip lines for a setting that is greyed out.
const NEEDS_TEXT = {
  neural: "Choose a valid nvngx_dlssnr.dll first.",
  kerosene: "Install Kerosene first.",
  keroseneMulti: "Install Kerosene Multiplayer first.",
  meritline: "Install Meritline first.",
  viMp: "Install VI-MP first (Mods).",
  revivedMp: "Install ReVIvedMP first (Mods).",
};

// Longer tooltip text (docs/runner.md), for settings without a help line.
const TIPS = {
  OMEGA_DLSS_PRESET: "The DLSS model asked of Streamline. Default lets the driver pick.",
  OMEGA_FPS_LINE: "The frame rate counter at the top. Compact is a small see-through line, Card adds frame times.",
  OMEGA_VRAM_BUDGET_MB: "How much video memory the runner plans to use. Automatic reads the card.",
  OMEGA_PRELOAD_JOBS: "Workers used to prepare shaders. Auto lets the runner choose.",
};

// F1's sections, in its page order (menu.rs `page_of`): every F1 row is in the section of
// its F1 page, with F1's values. Launcher-only rows sit beside them; "runner" and
// "folders" are the launcher's own.
const SECTIONS = [
  {
    id: "picture", title: "Picture", icon: "display",
    items: [
      { key: "OMEGA_MENU_CONSOLE", label: "Console", type: "choice", choices: [["series-s", "Series S (faster)"], ["series-x", "Series X"]], def: "series-s", help: "The emulated console's graphics profile." },
      { key: "OMEGA_DLSS_PRESET", label: "DLSS model", type: "choice", choices: [["", "Default"], ["auto", "Auto (by mode)"], ["k", "K"], ["j", "J"], ["m", "M"], ["l", "L"]], def: "", needs: "dlss", help: "Auto: what NVIDIA recommends for the mode the picture is upscaled at (M for performance, L for ultra performance, K for the rest). Default: the model the game ships with." },
    ],
  },
  // Filled from the runner's own rows (app.js PREVIEW_SECTIONS).
  { id: "neural", title: "Neural Rendering", icon: "effects", items: [] },
  {
    id: "effects", title: "Screen effects", icon: "effects",
    items: [
    ],
  },
  {
    id: "lighting", title: "Lighting", icon: "sun",
    items: [
      { key: "OMEGA_ENV_OMEGA_THIN_PROBES", label: "Thin Ultra GI probes", type: "toggle", choices: ["0", ""], def: "", env: "OMEGA_THIN_PROBES", help: "Uses fewer screen probes for the Ultra GI row when Ray-traced reflection tuning is active. Can affect lighting detail. Applies at the next game launch." },
    ],
  },
  {
    id: "reflections", title: "Reflections", icon: "sun",
    items: [
      { key: "OMEGA_ENV_OMEGA_RT_DENOISE", label: "Ray-traced reflection tuning", type: "toggle", choices: ["0", "1"], def: "0", env: "OMEGA_RT_DENOISE", help: "Applies Omega's reflection denoising and trace-distance tuning on the supported game build. Off leaves the game's values. Applies when the game starts." },
      { key: "OMEGA_ENV_OMEGA_RT_DENOISE_HISTORY", label: "Longer reflection history", type: "toggle", choices: ["0", "1"], def: "0", env: "OMEGA_RT_DENOISE_HISTORY", help: "Reduces grain when Ray-traced reflection tuning is enabled. Applies at the next game launch." },
      { key: "OMEGA_ENV_OMEGA_RT_DENOISE_RAMP", label: "Reflection history length", type: "choice", choices: [["","Default"],["1","1 (shortest)"],["2","2"],["3","3"],["5","5"],["8","8 (console)"]], def: "", status: "experimental", env: "OMEGA_RT_DENOISE_RAMP", help: "How long the game keeps reflections from earlier frames. Shorter trails less behind moving cars and shows more grain. Needs Ray-traced reflection tuning, and replaces the length Longer reflection history picks. Applies at the next start." },
      { key: "OMEGA_ENV_LARP_RR_MIRROR_BIAS", label: "Sharper moving chrome", type: "choice", choices: [["","Off"],["0.3","Low"],["0.6","Medium"],["0.9","High"]], def: "", status: "experimental", env: "LARP_RR_MIRROR_BIAS", help: "Tells Ray Reconstruction to trust the newest frame on polished metal. May cut streaks on chrome and add grain or shimmer. Needs Ray Reconstruction. Applies at the next start." },
    ],
  },
  {
    id: "memory", title: "Memory", icon: "gauge",
    items: [
      { key: "OMEGA_VRAM_BUDGET_MB", label: "Video memory limit", type: "choice", choices: [["", "Auto"], ["4096", "4 GB"], ["6144", "6 GB"], ["8192", "8 GB"], ["10240", "10 GB"], ["12288", "12 GB"]], def: "" },
    ],
  },
  {
    id: "framegen", title: "Frame generation", icon: "rocket",
    items: [
      { key: "OMEGA_FG_FPS_CAP", label: "Frame generation FPS cap", type: "choice", choices: [["", "Unlimited"], ["60", "60"], ["90", "90"], ["120", "120"], ["144", "144"], ["165", "165"], ["240", "240"]], def: "", help: "Limits displayed FPS while frame generation is active. Applies on restart." },
      { key: "OMEGA_MFG_UNLOCK", label: "Multi frame generation on RTX 20, 30 and 40", type: "toggle", choices: ["", "1"], def: "", status: "experimental", help: "Loads the community MFG-Unlocker (dashdogy) so DLSS frame generation can go above what these cards allow. Then pick 3x or 4x under Frame generation. NVIDIA cards only; RTX 20 support is experimental. Neural rendering pauses above 2x. Switch it off if the game crashes. Applies at the next start." },
      // AMD and Intel cards have no switch of Omega's for more than 2x: the row's help says what works today.
    ],
  },
  {
    id: "game", title: "Game", icon: "effects",
    items: [
      { key: "OMEGA_ENV_LARP_GAME_LANGUAGE", label: "Game language", type: "choice", choices: [
        ["", "System default"], ["en-US", "English"], ["fr-FR", "Français"], ["de-DE", "Deutsch"],
        ["it-IT", "Italiano"], ["es-ES", "Español (España)"], ["es-MX", "Español (Latinoamérica)"],
        ["pt-BR", "Português (Brasil)"], ["pt-PT", "Português (Portugal)"], ["ru-RU", "Русский"],
        ["pl-PL", "Polski"], ["ko-KR", "한국어"], ["zh-CN", "简体中文"], ["zh-TW", "繁體中文"]],
        def: "", env: "LARP_GAME_LANGUAGE", help: "Changes game text and subtitles at the next launch." },
      { key: "OMEGA_SKIP_BINK", label: "Skip intro videos", type: "toggle", choices: ["", "1"], def: "", help: "Skips the logos and intro videos at the start. Videos during play still play." },
      { key: "OMEGA_STEADIER_SOUND", label: "Steadier sound", type: "toggle", choices: ["", "1"], def: "", help: "Decodes sound up to 150 ms ahead and uses Windows' audio scheduling, against crackling and dropouts. Applies at the next start." },
      { key: "OMEGA_ENV_OMEGA_FIRST_PERSON_GAME_SWITCH", label: "First person uses the game's own view switch", type: "toggle", choices: ["0", ""], def: "", status: "default-on", env: "OMEGA_FIRST_PERSON_GAME_SWITCH", help: "On: first person asks the game to change view, as Kerosene does, instead of making a second camera. Off: the old camera. Applies at the next start." },
      { key: "OMEGA_ENV_LARP_WEATHER_FIX", label: "Dynamic weather fix", type: "toggle", choices: ["", "1"], def: "", env: "LARP_WEATHER_FIX", status: "experimental", help: "Keeps story-mode weather changing with the seasons, on the supported game build. Leave Kerosene’s Fix Game Weather off with it. Turn it off for the hurricane mission, which may stop progressing with it. Applies at the next start." },
      { key: "OMEGA_ENV_LARP_RAIN_FIX", label: "Rain fix", type: "toggle", choices: ["0", "1"], def: "1", env: "LARP_RAIN_FIX", when: "gameRainFix", status: "experimental", help: "Restores missing rain in free roam on supported game builds. Applies at the next launch unless an in-game override is active." },
      { key: "OMEGA_OWN_DLC_1", label: "DLC 1", type: "toggle", choices: ["", "1"], def: "1", when: "showSpecialEdition", help: "On for a new install. Turn off if you do not own this content. The name comes from the pack files or a local names file. Applies at the next launch." },
      { key: "OMEGA_OWN_DLC_2", label: "DLC 2", type: "toggle", choices: ["", "1"], def: "1", when: "showBonusPack", help: "On for a new install. Turn off if you do not own this content. The name comes from the pack files or a local names file. Applies at the next launch." },
    ],
  },
  {
    id: "display", title: "Display and info", icon: "display",
    items: [
      { key: "OMEGA_GAME_DISPLAY", label: "Game display", type: "choice", def: "", env: "LARP_DISPLAY",
        get choices() {
          const options = [["", "Automatic"], ["primary", "Primary display"]];
          for (const display of info.gameDisplays || []) options.push([display.id, display.label]);
          const saved = raw(this.key);
          if (saved && !options.some(([id]) => id === saved)) options.push([saved, "Disconnected display (using primary)"]);
          return options;
        },
        help: "Choose where the game opens. If the display is disconnected, the game uses the primary display until it returns." },
      { key: "FillWideScreens", label: "Fill wide screens", type: "toggle",
        help: "Auto uses a wide resolution on 21:9 and 32:9 screens. Choose a 16:9 resolution to keep side bars." },
      { key: "OMEGA_ENV_LARP_WINDOW_MEMORY", label: "Remember window placement", type: "toggle", choices: ["", "1"], def: "", env: "LARP_WINDOW_MEMORY",
        help: "Reopen a window at its previous size and position. With Automatic, also remember the last display. Applies at the next launch." },
      { key: "OMEGA_FPS_LINE", label: "FPS at the top", type: "choice", choices: [["0", "Off"], ["compact", "Compact"], ["1", "Card"]], def: "1", live: true, help: "Compact: a small see-through line with FPS, and the frame generation rate while it runs. Card: with frame times too." },
      { key: "OMEGA_HUD_SIDE", label: "FPS and stats position", type: "choice", unsetAs: "left", choices: [["left", "Top left"], ["right", "Top right"], ["bottom-left", "Bottom left"], ["bottom-right", "Bottom right"]], def: "left", live: true, help: "Chooses where the frame rate and F3 panel appear." },
    ],
  },
  {
    id: "stats", title: "Stats panel", icon: "stats",
    items: [
      { key: "OMEGA_PANEL", label: "Stats panel (F3)", type: "toggle", choices: ["0", "1"], def: "0", live: true, help: "F3 in game. Also keeps the performance log." },
      { key: "OMEGA_PANEL_FPS", label: "FPS and frame time", type: "toggle", choices: ["0", ""], def: "", live: true, help: "Frames a second, how long a frame takes, and the longest frame lately (a stutter shows up there)." },
      { key: "OMEGA_PANEL_PICTURE", label: "Resolution and frame generation", type: "toggle", choices: ["0", ""], def: "", live: true, help: "The size the game draws at, the size shown, and frame generation." },
      { key: "OMEGA_PANEL_GPU", label: "GPU use", type: "toggle", choices: ["0", ""], def: "", live: true, help: "How busy the GPU is, and how much is copied each frame. A busy GPU means the GPU limits your FPS." },
      { key: "OMEGA_PANEL_MEMORY", label: "Game RAM and VRAM", type: "toggle", choices: ["0", ""], def: "", live: true, help: "The RAM the game uses, and the video memory it uses out of what Windows gives it, plus shared memory." },
      { key: "OMEGA_PANEL_CPU", label: "CPU use and pipelines", type: "toggle", choices: ["0", ""], def: "", live: true, help: "How busy the CPU is: the game, the whole PC and the busiest thread. How many pipelines are ready." },
    ],
  },
  {
    id: "controls", title: "Controls", icon: "keyboard",
    items: [
      { key: "OMEGA_MOUSE_KEYBOARD", label: "Mouse and keyboard", type: "toggle", choices: ["0", ""], def: "", help: "Off leaves gameplay input to the controller. Keys are changed in game with F2 (F1 for VI-MP)." },
      { key: "OMEGA_PROMPTS", label: "Button prompts", type: "choice", choices: [["", "Auto (follows the device in use)"], ["keys", "Keyboard keys"], ["playstation", "PlayStation"], ["xbox", "Xbox"]], def: "", help: "Auto: keys with Mouse and keyboard, PlayStation buttons when a PlayStation controller is connected at start, Xbox otherwise." },
      { key: "OMEGA_ENV_OMEGA_PROMPT_ROUTES", label: "Button prompts follow presses", type: "toggle", choices: ["0", ""], def: "", status: "default-on", env: "OMEGA_PROMPT_ROUTES", help: "With Button prompts on Auto, the prompt glyphs follow the last device pressed, as on a console. Off: the glyphs only switch with the device the game detects. Applies at the next start." },
      { key: "OMEGA_DS_TRIGGERS", label: "DualSense adaptive triggers", type: "toggle", choices: ["0", ""], def: "", help: "Trigger resistance and rumble from the game on a PlayStation 5 controller." },
      { key: "OMEGA_DS_LIGHTBAR", label: "DualSense light bar", type: "choice", choices: [["", "The game's"], ["red", "Red"], ["amber", "Amber"], ["magenta", "Magenta"], ["white", "White"], ["000000", "Off"]], def: "" },

    ],
  },
  {
    id: "tools", title: "Tools", icon: "folder",
    items: [
      { key: "OMEGA_PRELOAD_JOBS", label: "Precompile workers", type: "choice", choices: [["0", "Auto"]], def: "0", help: "Workers for the next shader and pipeline preload. Auto uses each step's default. Fewer use less memory." },
    ],
  },
  {
    id: "advanced-ng", title: "Advanced", icon: "gauge",
    items: [
      { type: "heading", label: "Speed patches (A/B tests)", help: "Each is on by default. None is statistically proven yet: runs differ by about 15 %, and patches 92 and 93 together gave 18.8 against 18.0 FPS at 4K Quality. Switch one off, compare, keep what helps." },
      { key: "OMEGA_ENV_OMEGA_SEND_FINE", label: "Send work to the GPU in finer pieces", type: "toggle", choices: ["0", ""], def: "", status: "default-on", env: "OMEGA_SEND_FINE", help: "Patch 93. On: the title's early work is handed to the card in smaller pieces so it starts sooner. Off restores the upstream values. Applies at the next start." },
      { key: "OMEGA_ENV_OMEGA_RAW_OWN_LEVEL", label: "Raw reflections at your quality", type: "toggle", choices: ["", "1"], def: "", status: "experimental", env: "OMEGA_RAW_OWN_LEVEL", test: true, help: "Test. With Raw reflections on, keeps your Reflections quality instead of forcing Ultra. May give more FPS; reflections may smear or go back to the game's own." },
      { key: "OMEGA_ENV_OMEGA_SCOPED_BARRIERS", label: "Narrower GPU waits", type: "toggle", choices: ["0", ""], def: "", status: "default-on", env: "OMEGA_SCOPED_BARRIERS", help: "Patch 92. On: the waits between GPU steps cover only what was used. Off: the wider upstream waits. Switch it off first if the picture breaks. Not used while Raw reflections are on." },
      { key: "OMEGA_ENV_OMEGA_BATCH_DETILE", label: "Batch texture detiling", type: "toggle", choices: ["0", ""], def: "", status: "default-on", env: "OMEGA_BATCH_DETILE", help: "Patch 92. On: textures are unpacked in batches, so fewer separate GPU jobs. Off: one by one, as upstream." },
      { key: "OMEGA_ENV_LARP_RT_FAST_TRACE", label: "Ray tracing fast trace", type: "choice", choices: [["","Runner default"],["all","All"],["0","Off"]], def: "", status: "experimental", env: "LARP_RT_FAST_TRACE", help: "Upstream switch. All promotes the big ray tracing structures for faster tracing; Off turns that off. Empty uses the runner's own default." },
      { key: "OMEGA_ENV_LARP_RR_PRESET", label: "Ray Reconstruction model preset", type: "choice", choices: [["","Runner default (F)"],["D","D"],["E","E"]], def: "", status: "experimental", env: "LARP_RR_PRESET", help: "Which NVIDIA Ray Reconstruction model runs. Empty is the runner's own (F). Another preset may cost less or look different: compare by eye and in the stats panel. Applies at the next start. The Ray Reconstruction switch is under Picture." },
      { key: "OMEGA_ENV_LARP_PINGPONG_EXCHANGE", label: "Wave32 shader exchange", type: "toggle", choices: ["", "1"], def: "", status: "experimental", env: "LARP_PINGPONG_EXCHANGE", test: true, help: "Leave this off. It is an older shader shortcut that upstream turned off after reports of doubled and smeared reflections on NVIDIA cards. Changing it means all shaders are translated again." },
      { type: "heading", label: "Runner graphics defaults", help: "Used when the corresponding quality setting is set to Title default. Apply at the next game launch." },
      { key: "OMEGA_ENV_OMEGA_REFLECTION_DEFAULTS", label: "Omega graphics defaults", type: "toggle", choices: ["0", ""], def: "", env: "OMEGA_REFLECTION_DEFAULTS", help: "Uses Omega's defaults for water reflections, screen-space reflection samples, indirect lighting and sun shadows." },
      { key: "OMEGA_ENV_OMEGA_SUN_SHADOWS", label: "Default to Medium sun shadows", type: "toggle", choices: ["0", ""], def: "", env: "OMEGA_SUN_SHADOWS", help: "Uses Medium sun shadows as an Omega default when Omega graphics defaults are on. Off leaves the title's default. An explicit sun-shadow setting takes priority." },
      { key: "OMEGA_ENV_OMEGA_GI_MEDIUM", label: "Default to Medium global illumination", type: "toggle", choices: ["0", ""], def: "", env: "OMEGA_GI_MEDIUM", help: "On: indirect light and ray-traced reflections are calculated at half size, which is faster. Off: the Ultra default below can apply, with smoother reflections on glossy cars." },
      { key: "OMEGA_ENV_OMEGA_FULL_RES_REFLECTIONS", label: "Default to Ultra global illumination", type: "toggle", choices: ["0", ""], def: "", env: "OMEGA_FULL_RES_REFLECTIONS", help: "Applies when the Medium default above is off. Reflections are then calculated at full size. Costs up to about 1 FPS in our tests, and may cost more in heavy scenes." },
      { key: "OMEGA_ENV_OMEGA_SSR_SAMPLES", label: "Default to two screen-space reflection samples", type: "toggle", choices: ["0", ""], def: "", env: "OMEGA_SSR_SAMPLES", help: "Uses two samples as Omega's default. Turning this off uses four samples." },
      { type: "heading", label: "CPU resource setup" },
      { key: "OMEGA_ENV_LARP_SUBRENDER_WORKERS", label: "Recording threads", type: "choice", choices: [["", "Auto"], ["5", "Title default (5)"], ["6", "6"], ["7", "7"], ["8", "8"]], def: "", env: "LARP_SUBRENDER_WORKERS", help: "Auto follows the runner’s CPU-based default. Title default lets the card work on the game’s compute passes beside its drawing, as on the console (not its reflections). Untested in long play. Applies at the next start." },
      { type: "heading", label: "Measuring", help: "Switches for finding out what the game is doing. Leave them off for normal play and for FPS comparisons unless the test needs them." },
      { key: "OMEGA_ENV_OMEGA_CONSOLE_STREAM_SIZE", label: "Load detail as early as the console", type: "toggle", choices: ["0", ""], def: "", env: "OMEGA_CONSOLE_STREAM_SIZE", help: "The game loads models and textures later at a lower render resolution. On: it loads them at the console's distances. May cost some FPS and video memory. Applies at the next start." },
      { key: "OMEGA_ENV_OMEGA_PLAY_TEST", label: "Measure changes while I play", type: "choice", choices: [["", "Automatic"], ["1", "On"], ["0", "Off"]], def: "", env: "OMEGA_PLAY_TEST", help: "Turns speed changes that keep the picture off and on for a few seconds at a time while you play, and shows on Home what each one saves. Automatic: on in the developer launcher only. Applies at the next start." },
      { key: "OMEGA_ENV_OMEGA_PRESENT_QUEUE", label: "Separate queue for showing frames", type: "toggle", choices: ["0", ""], def: "", status: "experimental", env: "OMEGA_PRESENT_QUEUE", help: "Lets the card work on the next frame while DLSS frame generation runs. Off: everything on one queue, as before. Switch it off first if frame generation breaks or crashes. Applies at the next start." },
      { key: "OMEGA_ENV_OMEGA_DIRECT_WRITES", label: "Write game data straight to the card", type: "toggle", choices: ["0", ""], def: "", status: "experimental", env: "OMEGA_DIRECT_WRITES", help: "Puts the data the game makes for each frame directly into video memory, so the card does not stand still while it is copied. Needs Resizable BAR. Switch it off first if objects flicker or look broken. Applies at the next start." },
      { key: "OMEGA_ENV_LARP_CARD_TIMES", label: "GPU time per pass", type: "toggle", choices: ["", "1"], def: "", status: "default-off", env: "LARP_CARD_TIMES", help: "Logs the milliseconds the card spends on each pass, every few seconds, in the runner log. Small cost. Used for the 15 December table." },
      { key: "OMEGA_GPU_CRASH_AUTO", label: "Crash details after a graphics failure", type: "toggle", choices: ["0", ""], def: "", help: "Collects light GPU crash details in the next runs after a graphics failure, until three clean exits. Helps crash reports. Applies at the next start." },
      { key: "OMEGA_ENV_LARP_LOG", label: "Runner log detail", type: "choice", choices: [["","Info (normal)"],["warn","Warnings only"],["debug","Debug (large)"]], def: "", status: "default-on", env: "LARP_LOG", help: "How much the runner writes to game-stderr.log. Info is what the launcher uses normally; Debug is large and slows the game." },
    ],
  },
  {
    id: "runner", title: "Runner and launch", icon: "rocket",
    items: [
      { key: "LaunchArgs", label: "Launch arguments", type: "args", noDefault: true, help: "Passed to the game each time you press Launch, in this order. A space separates two arguments; put quotes around one that contains spaces. A wrong argument can stop the game from starting: remove it here." },
      { key: "OMEGA_ENV_OMEGA_SIMULATION_STEP", label: "Reduce low-FPS slow motion", type: "toggle", choices: ["0", "1"], def: "0", env: "OMEGA_SIMULATION_STEP", help: "Lets the supported build advance more simulation time per frame below 15 FPS in single player. Does not raise FPS. Disable if physics feels unstable." },
      { key: "OMEGA_OMEGA_START_MENU", label: "Start menu", type: "toggle", choices: ["0", ""], def: "", help: "On: the game opens on Omega's start menu (Continue, GitHub, Multiplayer when a multiplayer mod is installed, Settings). Off: straight to the game's own start screen. Costs nothing once you are in the game." },
      { key: "WindowTitleStats", label: "Stats in window title", type: "toggle", help: "Show rendered FPS, frame time, shown FPS with frame generation, and draw calls in the runner's window title." },
      { key: "CpuLimit", label: "CPU limit", type: "choice", choices: [["", "Off"], ...[50, 60, 70, 75, 80, 85, 90, 95].map(n => [String(n), n + "%"])], help: "Caps the share of CPU time the game and its child processes can use." },
      { key: "RamLimit", label: "RAM commit limit", type: "choice", choices: [["", "Off"], ...[12, 16, 20, 24, 28, 32, 40, 48, 56, 64].map(n => [String(n), n + " GiB"])], help: "Caps committed memory, including memory backed by the page file. The game can crash if the cap is too low." },
      { type: "heading", label: "Start menu looks", help: "On by default, with off switches for the newest start menu touches. Apply at the next start." },
      { key: "OMEGA_ENV_OMEGA_START_ICONS", label: "Start menu icons", type: "toggle", choices: ["0", ""], def: "", status: "default-on", env: "OMEGA_START_ICONS", help: "The tile icons on the start menu. Applies at the next start." },
      { key: "OMEGA_ENV_OMEGA_START_GROUND", label: "Start menu skyline", type: "toggle", choices: ["0", ""], def: "", status: "default-on", env: "OMEGA_START_GROUND", help: "The shore, lamps and horizon line behind the start menu. Applies at the next start." },
      { key: "OMEGA_ENV_OMEGA_EARLY_WINDOW_BRAND", label: "Name the early window", type: "toggle", choices: ["0", ""], def: "", status: "default-on", env: "OMEGA_EARLY_WINDOW_BRAND", help: "Names the first window Omega VI instead of leaving it blank. Applies at the next start." },
    ],
  },
  {
    id: "folders", title: "Folders", icon: "folder",
    items: [
      { key: "CacheFolder", label: "Preview cache folder", type: "folder", placeholder: "Default: Local AppData\\Omega\\cache", help: "Shader warm-up and gameplay use the omega-runner-cache subfolder of your chosen folder." },
      { key: "OMEGA_PHOTOS_DIR", label: "Photo exports", type: "folder", placeholder: "Default: Pictures\\Omega VI\\<Game Name>", help: "Destination for Photo Studio and phone photo copies. Applies at next launch." },
      { key: "StorageRoot", label: "Storage location", type: "storage", placeholder: "Default: Local AppData\\Omega", onChange: v => run("storage", { to: v || "" }), help: "Runners, saves, shader caches and settings. Move… moves them to another folder (the launcher restarts) and Local AppData\\Omega links there; ✕ moves them back." },
      { key: "StreamlineFolder", label: "Streamline (DLSS) folder", type: "folder", placeholder: "Default NVIDIA SDK location", help: "Must contain sl.interposer.dll." },
    ],
  },
];


// Settings whose defaults come from the launcher's settings.json (booleans).
const LAUNCHER_DEFAULTS = {
   FillWideScreens: true, WindowTitleStats: false, StreamlineFolder: "", CpuLimit: "", RamLimit: "", SaveBackupsOn: true, KeepAutosavesOn: true };

