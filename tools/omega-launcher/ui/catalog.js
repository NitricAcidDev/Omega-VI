// Every setting the launcher shows, in one table. Keys that start with
// VICTORY_ are lines of the runner's victory-settings.txt (the file the F1
// menu also writes; docs/nvidia-settings.md describes them). The others are
// fields of the launcher's own settings.json, passed to scripts/play.ps1.
//
//   key      the line or field
//   label    shown name; help: one line under it
//   type     "choice" (a list), "toggle" (off/on), "folder"
//   choices  [value, label] pairs; a toggle has [off, on] (default ["", "1"])
//   def      the value the runner uses when the line is absent
//   needs    a flag of state.enabled that must be true (else greyed out); every
//            VICTORY_ row also needs the NVIDIA runner, except BOTH_RUNNERS
//   (the backend writes the same preset values: Web/Backend.cs ApplyPreset)
//   live     applies while the game runs (F1 shows it as LIVE)
//   test     an experiment: marked as a test
//   when     an info flag that must be true for the setting to be shown
"use strict";

const FPS = [["", "No cap (runner default)"], ["15", "15 FPS"], ["30", "30 FPS"], ["40", "40 FPS (experimental)"], ["45", "45 FPS (experimental)"],
  ["50", "50 FPS (experimental)"], ["60", "60 FPS (experimental)"], ["120", "120 FPS (experimental)"], ["1000", "Unlimited"]];
const STAGES = [["2", "2"], ["1", "1"], ["0", "Off"]];
const ON = ["", "1"];

// Picture presets, after the Whiplash launcher's list. Each sets the console,
// the Series X picture and the DLSS mode (and the output size and render
// scale once the runner reads VICTORY_OUTPUT and VICTORY_RENDER_SCALE).
const PRESETS = [
  { key: "1440p-4k", output: "3840x2160", scale: "", label: "1440p → 4K", note: "Series X · 4K output · DLSS Quality", console: "series-x", res: "4k", dlss: "quality", tag: "Sharpest upscale" },
  { key: "960p-1440p", output: "2560x1440", scale: "", label: "960p → 1440p", note: "Series X · 1440p output · DLSS Quality", console: "series-x", res: "1440", dlss: "quality", tag: "Balanced" },
  { key: "1080p-1440p", output: "", scale: "", label: "1080p → 1440p", note: "Series X · the game's own upscale", console: "series-x", res: "1080to1440", dlss: "off" },
  { key: "720p-1080p", output: "1920x1080", scale: "", label: "720p → 1080p", note: "Series S · 1080p output · DLSS Quality", console: "series-s", dlss: "quality", tag: "Fastest look" },
  { key: "540p-1080p", output: "1920x1080", scale: "", label: "540p → 1080p", note: "Series S · 1080p output · DLSS Performance", console: "series-s", dlss: "performance", tag: "Most FPS" },
  { key: "1080p-native", output: "1920x1080", scale: "1.0", label: "1080p native", note: "Series S · DLAA", console: "series-s", dlss: "dlaa" },
  { key: "720p-1080p-x", output: "1920x1080", scale: "", label: "720p → 1080p", note: "Series X · 1080p output · DLSS Quality", console: "series-x", res: "1080", dlss: "quality", when: "runner1080p" },
  { key: "540p-1080p-x", output: "1920x1080", scale: "", label: "540p → 1080p", note: "Series X · 1080p output · DLSS Performance", console: "series-x", res: "1080", dlss: "performance", when: "runner1080p" },
  { key: "720p-1440p", output: "2560x1440", scale: "", label: "720p → 1440p", note: "Series X · 1440p output · DLSS Performance", console: "series-x", res: "1440", dlss: "performance" },
  { key: "1080p-4k", output: "3840x2160", scale: "", label: "1080p → 4K", note: "Series X · 4K output · DLSS Performance", console: "series-x", res: "4k", dlss: "performance" },
  { key: "1080p-native-x", output: "1920x1080", scale: "1.0", label: "1080p native", note: "Series X · 1080p · DLAA", console: "series-x", res: "1080", dlss: "dlaa", when: "runner1080p" },
  { key: "1440p-native", output: "2560x1440", scale: "1.0", label: "1440p native", note: "Series X · 1440p · DLAA", console: "series-x", res: "1440", dlss: "dlaa" },
  { key: "4k-native", output: "3840x2160", scale: "1.0", label: "4K native", note: "Series X · 4K · DLAA", console: "series-x", res: "4k", dlss: "dlaa", tag: "Heaviest" },
];

// The VICTORY_ settings the built-in runner reads too (through its own switches).
const BOTH_RUNNERS = new Set(["VICTORY_MENU_CONSOLE", "VICTORY_BVH_BUILDER", "VICTORY_PANEL", "VICTORY_MENU_FPS"]);

// Profiles on Home: each picks a resolution preset and ray tracing. Changing
// any of them by hand shows Custom.
const PROFILES = [
  { key: "performance", label: "Performance", note: "Series S · 540p → 1080p · ray tracing off", preset: "540p-1080p", rt: false },
  { key: "balanced", label: "Balanced", note: "Series S · 720p → 1080p · ray tracing off", preset: "720p-1080p", rt: false },
  { key: "x1080", label: "Series X 1080p", note: "Series X · 1080p native · DLAA · ray tracing off", preset: "1080p-native-x", rt: false },
  { key: "quality", label: "Quality", note: "Series X · 960p → 1440p · ray tracing off", preset: "960p-1440p", rt: false },
  { key: "ultra", label: "Ultra", note: "Series X · 1440p → 4K · ray tracing off", preset: "1440p-4k", rt: false },
  { key: "raytracing", label: "Ray tracing", note: "Series X · 960p → 1440p · ray tracing on (experimental)", preset: "960p-1440p", rt: true },
  { key: "s-raytracing", label: "Series S ray tracing", note: "Series S · 720p → 1080p · ray tracing on (experimental)", preset: "720p-1080p", rt: true },
  { key: "x1080-rt", label: "Series X 1080p ray tracing", note: "Series X · 1080p native · DLAA · ray tracing on (experimental)", preset: "1080p-native-x", rt: true },
];

// Tooltip lines for a setting that is greyed out.
const NEEDS_TEXT = {
  usingNvidia: "Needs the NVIDIA runner (Settings → Runner and launch).",
  dlss: "Needs the NVIDIA runner with Original graphics off.",
  frameGeneration: "Needs DLSS on.",
  unifiedTuning: "Needs the NVIDIA runner with Low memory off.",
  shadowBoost: "Only with the built-in runner, ray tracing and Original graphics off.",
  waterWave64: "Only with the built-in runner.",
  warmupRestart: "Needs the NVIDIA runner.",
  darnerRunner: "Needs the NVIDIA runner and the Darner runner built (scripts\Build-OmegaDarner.ps1).",
  windowTitleStats: "Select the Darner runner to use this setting.",
  nvidia: "Build the NVIDIA runner first (System → Update or Build-OmegaNvidia).",
  trainer: "Install ScriptHook VI first (Mods).",
};

// Longer tooltip text (docs/nvidia-settings.md), for settings without a help line.
const TIPS = {
  __target: "The size DLSS upscales to (the picture's output size). The DLSS mode picks the size it renders at. Series S always outputs 1080p, so 1440p and 4K switch to Series X.",
  __resolution: "Internal render size → output size, as on Home. Each choice sets the console, the Series X picture and DLSS (see the values under Game settings on Home).",
  VICTORY_MENU_RES: "Series X only: 2560 × 1440 output, a 1080p scene upscaled to 1440p, the stock 3840 × 2160, or a native 1920 × 1080 output (needs the latest NVIDIA runner). In 1440p or 1080p, DLAA or DLSS off renders at the output size.",
  VICTORY_MENU_DLSS: "NVIDIA upscaling. DLAA renders at the output size with NVIDIA's anti-aliasing; Quality, Balanced and Performance render smaller and upscale.",
  VICTORY_DLSS_PRESET: "The DLSS model asked of Streamline. Default lets the driver pick.",
  VICTORY_MFG_UNLOCKER: "The optional third-party frame generation mod for older RTX cards.",
  VICTORY_ACTIVATE_RAYS: "The screen probes' ray requests. Off leaves them out: probes keep stale light and surfaces turn magenta. Keep it on.",
  VICTORY_BVH_QUARANTINE: "With the full BVH: nothing the builder stores comes back to the game's memory. Safer (a half-working builder crashed the game), but the game cannot read the structures' sizes.",
  VICTORY_OMEGA_MOUSE_DEADZONE: "The part of a stick push the mouse skips, so slow moves still turn.",
  VICTORY_OMEGA_MOUSE_CURVE: "How mouse speed maps to stick push. Lower is gentler for small moves.",
  VICTORY_SHADER_CACHE_DIR: "Holds the translated shaders and pipelines. Unset keeps them in the cache folder.",
  VICTORY_MENU_FG_TYPE: "DLSS or FSR 3 frame generation. Auto picks the one the card supports.",
  VICTORY_FPS_LINE: "The small base FPS and frame generation counter at the top.",
  VICTORY_OMEGA_KEYS: "GTA V's PC keys with on-foot and driving tables (from mandy), or the runner's classic layout. Caps Lock switches tables by hand.",
  VICTORY_OMEGA_MOUSE_SPEED: "How far the mouse turns the camera. Higher turns faster.",
  VICTORY_OMEGA_MOUSE_INVERT_Y: "Moving the mouse up looks down.",
  VICTORY_MOUSE_CAPTURE: "Keeps mouse movement for the game while its window has focus.",
  VICTORY_WATER_LIGHT: "On NVIDIA: Off skips both experimental tiled water passes, Transmission Only runs the base pass, Both Passes adds tiled local lighting.",
  VICTORY_OMEGA_WATER_WAVE64: "Paired-wave lowering for three water transmission shaders on 32-lane GPUs.",
  VICTORY_LEAVE_OUT: "Left Out skips heat haze and decal defrag; Decals Only runs decal relocation; Run Both adds heat haze.",
  VICTORY_AMBIENT: "Strength of Omega's estimate for indirect lighting.",
  VICTORY_AMBIENT_SPECULAR: "The reflection fallback: uses scene depth along the reflection ray and nearby surfaces' light.",
  VICTORY_ROOM_REFLECTION_LEVEL: "Indoors, the share of the reflection estimate kept. Lower it if clothes or skin look washed out. Needs Reflection estimate.",
  VICTORY_AMBIENT_AIR: "Limits the lighting fed into the fog estimate.",
  VICTORY_ROOM_DEBUG: "Test: draws indoor pixels magenta and outdoor ones green instead of reflections.",
  VICTORY_TEXTURE_BACK_PROBE: "Test: logs textures drawn into or written, for the phone photo investigation.",
  VICTORY_VRAM_BUDGET_MB: "How much video memory the runner plans to use. Automatic reads the card.",
  VICTORY_LEVELS_ON_DEMAND: "Which texture detail levels load.",
  VICTORY_TEXTURES_IN_PC: "New textures use system RAM when video memory is full, instead of waiting (green or black walls and props).",
  VICTORY_PRELOAD_JOBS: "Workers used to prepare shaders. Auto lets the runner choose.",
  VICTORY_EARLY_DEPTH: "Lets supported shaders reject hidden pixels before shading.",
  VICTORY_WC_NO_BACK: "Avoids some large GPU-to-CPU copies of write-combined memory.",
  VICTORY_WC_NO_BACK_ALONE_KB: "Test: unshared write-combined copies from this size also stay on the card.",
  VICTORY_SOFT_VIEWS: "Keeps eligible resource views in the runner's books and makes them when needed, fewer waits while copying.",
  VICTORY_TEXTURE_NO_WAIT: "Nonblocking texture memory locks. A new texture can appear a frame later.",
  VICTORY_RELAY: "Overlaps submissions and GPU readback. Higher stages send more ahead and can show sync artifacts.",
  VICTORY_CARD_STEPS: "Does eligible constant-buffer work, and at stage 2 copies, on the GPU to avoid CPU waits.",
  VICTORY_INDIRECT_BATCH: "Groups indirect GPU commands. Higher stages keep more in one batch.",
  VICTORY_CARD_BUFFERS_MIN_KB: "Buffers from this size get their comparisons done on the GPU, instead of reading them across the bus.",
  VICTORY_PORT_CONSTANTS: "Lets eligible shader constants use the shared title-memory heap directly.",
  VICTORY_THIN: "Records the title's command list calls on the runner's own threads. Frame generation needs it or Async submit.",
  VICTORY_JOIN_PARTS: "How many submission parts are joined into one (16 measured 3–6 % shorter frames than 8).",
  VICTORY_ASYNC_SUBMIT: "Submits GPU work in order from a thread of its own. Gives frame generation its line of submissions without Thin lists.",
  ShowPowerShell: "Shows play.ps1's window while the game runs, with its log lines.",
  WaterWave64: "The built-in runner's paired-wave water lowering.",
};

// Settings without a row of their own: the Resolution row sets them through the presets.
const HIDDEN_ITEMS = [
  { key: "__target", label: "Target resolution", type: "choice", virtual: true },
  { key: "VICTORY_MENU_RES", label: "Series X picture", type: "choice", choices: [["1440", "2560 × 1440"], ["1080to1440", "1080p upscaled to 1440p"], ["4k", "3840 × 2160"], ["1080", "1920 × 1080 (native)"]], def: "1440" },
];

const SECTIONS = [
  {
    id: "display", title: "Display and upscaling", icon: "display",
    items: [
      { key: "VICTORY_MENU_CONSOLE", label: "Console profile", type: "choice", choices: [["series-s", "Series S · 1080p (faster)"], ["series-x", "Series X"]], def: "series-s", help: "The emulated console's graphics profile." },
      { key: "__resolution", label: "Resolution preset", type: "choice", virtual: true },
      { key: "VICTORY_OUTPUT", label: "Output size", type: "choice", choices: [["", "Console default"], ["1920x1080", "1920 × 1080"], ["2560x1440", "2560 × 1440"], ["3840x2160", "3840 × 2160"], ["1664x936", "1664 × 936"], ["1280x720", "1280 × 720"]], def: "", when: "runnerOutput", help: "The window's picture size, whatever the console." },
      { key: "VICTORY_RENDER_SCALE", label: "Render scale", type: "choice", choices: [["", "2/3 (the game's)"], ["0.5", "1/2"], ["0.75", "3/4"], ["1.0", "Native"]], def: "", when: "runnerOutput", help: "Used with DLSS off; with DLSS on, its mode picks the render size." },
      { key: "VICTORY_MENU_DLSS", label: "DLSS", type: "choice", choices: [["off", "Off"], ["dlaa", "DLAA (native)"], ["quality", "Quality"], ["balanced", "Balanced"], ["performance", "Performance"]], def: "quality", needs: "dlss" },
      { key: "VICTORY_DLSS_PRESET", label: "DLSS model", type: "choice", choices: [["", "Default"], ["k", "K"], ["j", "J"], ["m", "M"], ["l", "L"]], def: "", needs: "dlss" },
      { key: "VICTORY_MENU_FRAMEGEN", label: "Frame generation", type: "choice", choices: [["0", "Off"], ["2", "2×"], ["3", "3×"], ["4", "4×"], ["5", "5×"], ["6", "6× (most)"]], def: "0", needs: "frameGeneration", help: "Frames shown per rendered frame. Input still runs at the base rate." },
      { key: "VICTORY_MFG_UNLOCKER", label: "MFG unlocker", type: "toggle", choices: ON, def: "", probe: true, needs: "frameGeneration" },
      { key: "VICTORY_MENU_FG_TYPE", label: "Frame generation type", type: "choice", choices: [["auto", "Auto"], ["dlss", "DLSS"], ["fsr", "FSR 3 (older cards)"]], def: "auto", needs: "frameGeneration" },
      { key: "VICTORY_MENU_FPS", label: "Frame rate cap", type: "choice", choices: FPS, def: "", help: "Above 30 is experimental." },
      { key: "VICTORY_FULLSCREEN", label: "Borderless fullscreen", type: "toggle", choices: ON, def: "", live: true, help: "F11 in game." },
      { key: "VICTORY_FPS_LINE", label: "FPS counter", type: "toggle", choices: ["0", "1"], def: "1", live: true },
      { key: "VICTORY_PANEL", label: "Stats panel and logs", type: "toggle", choices: ["0", "1"], def: "0", live: true, help: "F3 in game. Also keeps the performance log." },
    ],
  },
  {
    id: "input", title: "Keyboard and mouse", icon: "keyboard",
    items: [
      { key: "VICTORY_GAME_KEYBOARD", label: "Game keyboard", type: "toggle", choices: ["0", ""], def: "", live: true, help: "Keyboard to controller. Pads and ScriptHook VI have their own input." },
      { key: "VICTORY_OMEGA_KEYS", label: "Key layout", type: "choice", choices: [["", "GTA V (like mandy)"], ["classic", "Classic"]], def: "" },
      { key: "VICTORY_OMEGA_MOUSE_LOOK", label: "Mouse look", type: "toggle", choices: ON, def: "", live: true, help: "Click in the game to hold the mouse; Esc gives it back." },
      { key: "VICTORY_OMEGA_MOUSE_SPEED", label: "Mouse look speed", type: "choice", choices: [["0.5", "0.5"], ["0.75", "0.75"], ["", "1"], ["1.5", "1.5"], ["2", "2"], ["3", "3"]], def: "" },
      { key: "VICTORY_OMEGA_MOUSE_INVERT_Y", label: "Invert mouse Y", type: "toggle", choices: ON, def: "" },
      { key: "VICTORY_OMEGA_MOUSE_DEADZONE", label: "Mouse look dead zone", type: "choice", choices: [["0.1", "0.1"], ["0.16", "0.16"], ["", "0.24"], ["0.32", "0.32"], ["0.4", "0.4"]], def: "", probe: true },
      { key: "VICTORY_OMEGA_MOUSE_CURVE", label: "Mouse look curve", type: "choice", choices: [["0.4", "0.4"], ["0.5", "0.5"], ["", "0.6"], ["0.8", "0.8"], ["1", "1 (straight)"]], def: "", probe: true },
      { key: "VICTORY_MOUSE_CAPTURE", label: "Mouse capture", type: "toggle", choices: ON, def: "" },
      { key: "VICTORY_IME_ENGLISH", label: "English keyboard layout", type: "toggle", choices: ON, def: "", help: "Selects an installed US English layout at start." },
    ],
  },
  {
    id: "lighting", title: "Lighting and materials", icon: "sun",
    items: [
      { key: "VICTORY_RT_RESOLVE", label: "Ray resolve without BVH (slower)", type: "toggle", choices: ON, def: "", probe: true,
        help: "Temporarily turns off the light, reflection and fog estimates while the ray resolve runs without a BVH." },
      { key: "VICTORY_ACTIVATE_RAYS", label: "Probe ray activation", type: "toggle", choices: ["0", ""], def: "", probe: true },
      { key: "VICTORY_BVH_QUARANTINE", label: "BVH: keep its writes on the card", type: "toggle", choices: ON, def: "", probe: true, test: true },
      { key: "VICTORY_BVH_BUILDER", label: "Ray tracing", type: "toggle", choices: ON, def: "", help: "Experimental. Leave off if you see rendering artifacts." },
      { key: "OriginalGraphics", label: "Original graphics", type: "toggle", help: "The game's own lighting, without Omega's estimates. Turns DLSS off." },
      { key: "ShadowBoost", label: "Shadow boost", type: "toggle", needs: "shadowBoost", help: "Lifts dark areas (built-in runner, ray tracing and original graphics off)." },
      { key: "VICTORY_WATER_LIGHT", label: "Water light", type: "choice", choices: [["", "Off"], ["base", "Transmission only"], ["1", "Both passes"]], def: "1" },
      { key: "VICTORY_OMEGA_WATER_WAVE64", label: "Water Wave64", type: "toggle", choices: ["0", "1"], def: "1" },
      { key: "VICTORY_GPU_PIPES", label: "Ocean tile layout", type: "choice", choices: [["", "8×4 (Series S guess)"], ["8x8", "8×8"], ["16x8", "16×8 (Series X?)"], ["16x16", "16×16"]], def: "", test: true, help: "If boats bob or sink wrong, try 8×8, then 16×8." },
      { key: "VICTORY_LOOPS_WAVE", label: "Loop fix for all compute shaders", type: "toggle", choices: ["", "2"], def: "", help: "Aimed at blocky squares. Its own shader cache, prepared once." },
      { key: "VICTORY_LEAVE_OUT", label: "Heat haze and decal defrag", type: "choice", choices: [["02384a60fda6f2d0", "Heat haze only (faster)"], ["02384a60fda6f2d0,731a39171b568298", "Left out"], ["731a39171b568298", "Decals only"], ["", "Run both"]], def: "02384a60fda6f2d0" },
      { key: "VICTORY_AMBIENT", label: "Light estimate", type: "choice", choices: [["0.8", "0.8"], ["1", "1.0"], ["0.5", "0.5"], ["", "Off"]], def: "0.8" },
      { key: "VICTORY_AMBIENT_SPECULAR", label: "Reflection estimate", type: "toggle", choices: ON, def: "" },
      { key: "VICTORY_ROOM_REFLECTION_LEVEL", label: "Indoor reflection strength", type: "choice", choices: [["", "0.6"], ["0.3", "0.3"], ["1", "1.0"]], def: "" },
      { key: "VICTORY_AMBIENT_AIR", label: "Fog cap", type: "choice", choices: [["1.5", "1.5"], ["1", "1.0"], ["2", "2.0"], ["", "None"]], def: "1.5" },
      { key: "VICTORY_ROOM_DEBUG", label: "Room flags view", type: "toggle", choices: ON, def: "", test: true },
      { key: "VICTORY_TEXTURE_BACK_PROBE", label: "Phone photo probe", type: "toggle", choices: ON, def: "", test: true },
      { key: "VICTORY_FLICKER_DETECT", label: "Flicker capture", type: "toggle", choices: ON, def: "", needs: "usingDarner", test: true,
        help: "On the next launch, saves small before-and-after images of detected flashes in Darner's logs folder." },
    ],
  },
  {
    id: "performance", title: "Performance", icon: "gauge",
    items: [
      { key: "UnifiedTuning", label: "Unified tuning", type: "toggle", needs: "unifiedTuning", help: "Six recording workers and up to 1 GiB of Resizable BAR upload memory." },
      { key: "LowMemory", label: "Low-memory mode", type: "toggle", help: "Smaller memory windows for buffer copies." },
      { key: "VICTORY_VRAM_BUDGET_MB", label: "VRAM budget", type: "choice", choices: [["", "Auto"], ["8192", "8 GiB"], ["10240", "10 GiB"], ["12288", "12 GiB"], ["14336", "14 GiB"], ["16384", "16 GiB"], ["20480", "20 GiB"], ["24576", "24 GiB"]], def: "" },
      { key: "VICTORY_LEVELS_ON_DEMAND", label: "Texture loading", type: "choice", choices: [["0", "All detail levels"], ["1", "On demand"]], def: "0" },
      { key: "VICTORY_TEXTURES_IN_PC", label: "Use system RAM when VRAM is full", type: "toggle", choices: ["0", "1"], def: "1" },
      { key: "VICTORY_PRELOAD_JOBS", label: "Shader preparation threads", type: "choice", choices: [["", "Auto"], ["2", "2"], ["4", "4"], ["8", "8"]], def: "" },
      { key: "VICTORY_EARLY_DEPTH", label: "Early depth test", type: "toggle", choices: ["", "1"], def: "1" },
      { key: "VICTORY_WC_NO_BACK", label: "Skip big copy-backs", type: "toggle", choices: ["", "1"], def: "1" },
      { key: "VICTORY_WC_NO_BACK_ALONE_KB", label: "Skip unshared copy-backs", type: "toggle", choices: ["", "1024"], def: "", test: true },
      { key: "VICTORY_SOFT_VIEWS", label: "Soft views", type: "toggle", choices: ["", "copies"], def: "copies" },
      { key: "VICTORY_TEXTURE_NO_WAIT", label: "Texture no wait", type: "toggle", choices: ["", "1"], def: "1" },
      { key: "VICTORY_RELAY", label: "Relay", type: "choice", choices: STAGES, def: "2" },
      { key: "VICTORY_CARD_STEPS", label: "Card steps", type: "choice", choices: STAGES, def: "2" },
      { key: "VICTORY_INDIRECT_BATCH", label: "Indirect batch", type: "choice", choices: STAGES, def: "2" },
      { key: "VICTORY_CARD_BUFFERS_MIN_KB", label: "Card compares from", type: "choice", choices: [["64", "64 KiB"], ["1024", "1024 KiB"]], def: "64" },
      { key: "VICTORY_PORT_CONSTANTS", label: "Constants heap in place", type: "toggle", choices: ON, def: "" },
      { key: "VICTORY_THIN", label: "Thin lists", type: "toggle", choices: ["", "1"], def: "1" },
      { key: "VICTORY_JOIN_PARTS", label: "Join submissions", type: "toggle", choices: ["", "16"], def: "16" },
      { key: "VICTORY_ASYNC_SUBMIT", label: "Async submit", type: "toggle", choices: ON, def: "" },
    ],
  },
  {
    id: "runner", title: "Runner and launch", icon: "rocket",
    items: [
      { key: "Nvidia", label: "Use the NVIDIA runner", type: "toggle", needs: "nvidia", help: "DLSS, frame generation and the F1 menu. Most settings here need it." },
      { key: "DarnerRunner", label: "Use the Darner runner (new, faster)", type: "toggle", needs: "darnerRunner", help: "Darner's newer engine with Omega's changes. Same saves as the classic runner. The picture settings here go to its darner-settings.txt too. Off: the classic runner." },
      { key: "WindowTitleStats", label: "Stats in window title", type: "toggle", needs: "windowTitleStats", help: "Show rendered FPS, frame time, shown FPS with frame generation, and draw calls in Darner's window title." },
      { key: "CpuLimit", label: "CPU limit", type: "choice", choices: [["", "Off"], ...[50, 60, 70, 75, 80, 85, 90, 95].map(n => [String(n), n + "%"])], help: "Caps the share of CPU time the game and its child processes can use." },
      { key: "RamLimit", label: "RAM commit limit", type: "choice", choices: [["", "Off"], ...[12, 16, 20, 24, 28, 32, 40, 48, 56, 64].map(n => [String(n), n + " GiB"])], help: "Caps committed memory, including memory backed by the page file. The game can crash if the cap is too low." },
      { key: "WarmupRestart", label: "Restart once after a new runner build", type: "toggle", needs: "warmupRestart", help: "A new build's first run otherwise stays near 14 FPS." },
      { key: "ShowPowerShell", label: "Show the PowerShell window", type: "toggle" },
      { key: "AudioTrace", label: "Audio tracing", type: "toggle", help: "Leave off for performance comparisons." },
      { key: "WaterWave64", label: "Water Wave64 (built-in runner)", type: "toggle", needs: "waterWave64" },
    ],
  },
  {
    id: "folders", title: "Folders", icon: "folder",
    items: [
      { key: "VICTORY_DATA_DIR", label: "Data folder (saves)", type: "folder", placeholder: "Default: Local AppData\victory\data", probe: true, help: "Saves and game data. Close the game before moving it, and copy the old folder over." },
      { key: "VICTORY_SHADER_CACHE_DIR", label: "Shader and pipeline folder", type: "folder", placeholder: "Default: inside the cache folder", probe: true },
      { key: "CacheFolder", label: "Shader cache folder", type: "folder", placeholder: "Default: Local AppData\\victory", help: "The two runners keep separate subfolders inside it." },
      { key: "StreamlineFolder", label: "Streamline (DLSS) folder", type: "folder", placeholder: "Default NVIDIA SDK location", help: "Must contain sl.interposer.dll." },
    ],
  },
];

// Settings whose defaults come from the launcher's settings.json (booleans).
const LAUNCHER_DEFAULTS = { OriginalGraphics: false, ShadowBoost: false, UnifiedTuning: true, LowMemory: false, Nvidia: false,
  WarmupRestart: true, DarnerRunner: true, WindowTitleStats: false, ShowPowerShell: false, AudioTrace: false, WaterWave64: false, CacheFolder: "", StreamlineFolder: "", CpuLimit: "", RamLimit: "" };
