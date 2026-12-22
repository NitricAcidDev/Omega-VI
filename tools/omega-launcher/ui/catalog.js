// Every setting the launcher shows, in one table. DARNER_ keys and OMEGA_
// aliases (written as DARNER_) are lines of the runner's settings file, shared with its F1 menu. The others are
// fields of the launcher's own settings.json, passed to scripts/play.ps1.
//
//   key      the line or field
//   label    shown name; help: one line under it
//   type     "choice" (a list), "toggle" (off/on), "folder"
//   choices  [value, label] pairs; a toggle has [off, on] (default ["", "1"])
//   def      the value the runner uses when the line is absent
//   needs    a flag of state.enabled that must be true (else greyed out)
//   (the backend writes the same preset values: Web/Backend.cs ApplyPreset)
//   unsetAs  the choice an unset (empty) line behaves as: shown as that choice, not as a
//            separate "Not set"
//   live     applies while the game runs (F1 shows it as LIVE)
//   test     an experiment: marked as a test
//   when     an info flag that must be true for the setting to be shown
"use strict";

const FPS = [["1000", "None"], ["120", "120"], ["60", "60"], ["30", "30 (the game)"]];
// F1 mouse sensitivity steps (0.015 to 1.5, as menu.rs binds::sensitivity).
const SENS = Array.from({ length: 100 }, (_, i) => { const v = ((i + 1) * 0.015).toFixed(3); return [v, v]; });
const STAGES = [["2", "2"], ["1", "1"], ["0", "Off"]];
const ON = ["", "1"];

// Picture presets, after the Whiplash launcher's list. Each sets the console,
// the Series X picture and the DLSS mode.
const PRESETS = [
  { key: "1440p-4k", output: "3840x2160", scale: "", label: "1440p → 4K", note: "Series X · 4K output · DLSS Quality", console: "series-x", res: "4k", dlss: "quality", tag: "Sharpest upscale" },
  { key: "960p-1440p", output: "2560x1440", scale: "", label: "960p → 1440p", note: "Series X · 1440p output · DLSS Quality", console: "series-x", res: "1440", dlss: "quality", tag: "Balanced" },
  { key: "1080p-1440p", output: "", scale: "", label: "1080p → 1440p", note: "Series X · the game's own upscale", console: "series-x", res: "1080to1440", dlss: "off" },
  { key: "720p-1080p", output: "1920x1080", scale: "", label: "720p → 1080p", note: "Series S · 1080p output · DLSS Quality", console: "series-s", dlss: "quality", tag: "Fastest look" },
  { key: "540p-1080p", output: "1920x1080", scale: "", label: "540p → 1080p", note: "Series S · 1080p output · DLSS Performance", console: "series-s", dlss: "performance", tag: "Most FPS" },
  { key: "1080p-native", output: "1920x1080", scale: "1.0", label: "1080p native", note: "Series S · DLAA", console: "series-s", dlss: "dlaa" },
  { key: "720p-1080p-x", output: "1920x1080", scale: "", label: "720p → 1080p", note: "Series X · 1080p output · DLSS Quality", console: "series-x", res: "1080", dlss: "quality" },
  { key: "540p-1080p-x", output: "1920x1080", scale: "", label: "540p → 1080p", note: "Series X · 1080p output · DLSS Performance", console: "series-x", res: "1080", dlss: "performance" },
  { key: "720p-1440p", output: "2560x1440", scale: "", label: "720p → 1440p", note: "Series X · 1440p output · DLSS Performance", console: "series-x", res: "1440", dlss: "performance" },
  { key: "1080p-4k", output: "3840x2160", scale: "", label: "1080p → 4K", note: "Series X · 4K output · DLSS Performance", console: "series-x", res: "4k", dlss: "performance" },
  { key: "1080p-native-x", output: "1920x1080", scale: "1.0", label: "1080p native", note: "Series X · 1080p · DLAA", console: "series-x", res: "1080", dlss: "dlaa" },
  { key: "1440p-native", output: "2560x1440", scale: "1.0", label: "1440p native", note: "Series X · 1440p · DLAA", console: "series-x", res: "1440", dlss: "dlaa" },
  { key: "4k-native", output: "3840x2160", scale: "1.0", label: "4K native", note: "Series X · 4K · DLAA", console: "series-x", res: "4k", dlss: "dlaa", tag: "Heaviest" },
];

// Tooltip lines for a setting that is greyed out.
const NEEDS_TEXT = {
  dlss: "Needs Original graphics off.",
  frameGeneration: "Needs DLSS on.",
  runner: "Build the runner first: run Build-Omega.ps1 or System → Update.",
  neural: "Choose a valid nvngx_dlssnr.dll first.",
  kerosene: "Install Kerosene first.",
  keroseneMulti: "Install Kerosene Multiplayer first.",
  meritline: "Install Meritline first.",
  viMp: "Install VI-MP first (Mods).",
  revivedMp: "Install ReVIvedMP first (Mods).",
};

// Longer tooltip text (docs/runner.md), for settings without a help line.
const TIPS = {
  __output: "The picture's size. Series S: larger than 1920 × 1080 needs DLSS and forces a smaller DLSS mode (the game has room for a 1280 × 720 scene); 3840 × 2160 may struggle or crash on cards under 10 GB. Series X: 1920 × 1080, 2560 × 1440 (in the Aspect ratio's shape) or 3840 × 2160.",
  __dlss: "Each mode with the size the game really renders at, for this console and output resolution (the runner's own rules). Series S has no DLAA (it runs as Quality) and its mode also sets F1's Series S resolution. Series X: DLAA at a 3840 × 2160 output runs as Quality. Off at a 1440p output: the full size, or 1920 × 1080 scaled up by the game.",
  __resolution: "Internal render size → output size, as on Home. Each choice sets the console, the Series X picture and DLSS (see the values under Game settings on Home).",
  OMEGA_MENU_RES: "Series X only: 2560 × 1440 output, a 1080p scene upscaled to 1440p, the stock 3840 × 2160, or a native 1920 × 1080 output. In 1440p or 1080p, DLAA or DLSS off renders at the output size.",
  OMEGA_MENU_DLSS: "NVIDIA upscaling. DLAA renders at the output size with NVIDIA's anti-aliasing; Quality, Balanced and Performance render smaller and upscale.",
  OMEGA_DLSS_PRESET: "The DLSS model asked of Streamline. Default lets the driver pick.",
  OMEGA_MFG_UNLOCKER: "The optional third-party frame generation mod for older RTX cards.",
  OMEGA_ACTIVATE_RAYS: "The screen probes' ray requests. Off leaves them out: probes keep stale light and surfaces turn magenta. Keep it on.",
  OMEGA_BVH_QUARANTINE: "With the full BVH: nothing the builder stores comes back to the game's memory. Safer (a half-working builder crashed the game), but the game cannot read the structures' sizes.",
  OMEGA_MENU_FG_TYPE: "DLSS or FSR 3 frame generation. Auto picks the one the card supports.",
  OMEGA_FPS_LINE: "The small base FPS and frame generation counter at the top.",
  DARNER_MOUSE_SENS: "How far the mouse turns the camera. Higher turns faster.",
  DARNER_MOUSE_INVERT_Y: "Moving the mouse up looks down.",
  OMEGA_WATER_LIGHT: "On NVIDIA: Off skips both experimental tiled water passes, Transmission Only runs the base pass, Both Passes adds tiled local lighting.",
  OMEGA_LEAVE_OUT: "Two steps of the game. The decal tidy-up (02384a60fda6f2d0) repacks tyre marks, bullet holes and blood in memory: nothing you can see, 7 to 12 ms of the card a frame. The heat haze (731a39171b568298) is the shimmer over hot roads and exhausts. Default: the tidy-up is left out and the heat haze runs. The console runs both.",
  OMEGA_AMBIENT: "Strength of Omega's estimate for indirect lighting.",
  OMEGA_AMBIENT_SPECULAR: "The reflection fallback: uses scene depth along the reflection ray and nearby surfaces' light.",
  OMEGA_AMBIENT_AIR: "Limits the lighting fed into the fog estimate.",
  OMEGA_TEXTURE_BACK_PROBE: "Test: logs textures drawn into or written, for the phone photo investigation.",
  OMEGA_VRAM_BUDGET_MB: "How much video memory the runner plans to use. Automatic reads the card.",
  OMEGA_LEVELS_ON_DEMAND: "Which texture detail levels load.",
  OMEGA_PRELOAD_JOBS: "Workers used to prepare shaders. Auto lets the runner choose.",
  OMEGA_EARLY_DEPTH: "Lets supported shaders reject hidden pixels before shading.",
  OMEGA_WC_NO_BACK: "Avoids some large GPU-to-CPU copies of write-combined memory.",
  OMEGA_SOFT_VIEWS: "Keeps eligible resource views in the runner's books and makes them when needed, fewer waits while copying.",
  OMEGA_TEXTURE_NO_WAIT: "Nonblocking texture memory locks. A new texture can appear a frame later.",
  OMEGA_RELAY: "Overlaps submissions and GPU readback. Higher stages send more ahead and can show sync artifacts.",
  OMEGA_CARD_STEPS: "Does eligible constant-buffer work, and at stage 2 copies, on the GPU to avoid CPU waits.",
  OMEGA_INDIRECT_BATCH: "Groups indirect GPU commands. Higher stages keep more in one batch.",
  OMEGA_CARD_BUFFERS_MIN_KB: "Buffers from this size get their comparisons done on the GPU, instead of reading them across the bus.",
  OMEGA_PORT_CONSTANTS: "Lets eligible shader constants use the shared title-memory heap directly.",
  OMEGA_THIN: "Records the title's command list calls on the runner's own threads. Frame generation needs it or Async submit.",
  OMEGA_JOIN_PARTS: "How many submission parts are joined into one (16 measured 3–6 % shorter frames than 8).",
  OMEGA_ASYNC_SUBMIT: "Submits GPU work in order from a thread of its own. Gives frame generation its line of submissions without Thin lists.",
  ShowPowerShell: "Shows play.ps1's window while the game runs, with its log lines.",
  OMEGA_PROFILE: "DARNER_PROFILE=1 in the runner's settings file: the sampling profiler. Turn it on, play the slow stretch for at least 20 seconds, then send profile-top.txt.",
};

// Settings without a row of their own: the Resolution preset sets them. F1 still changes
// them; the launcher keeps what F1 saved and shows Custom when no preset matches.
const HIDDEN_ITEMS = [
  { key: "OMEGA_MENU_DLSS", label: "DLSS", type: "choice", choices: [["quality", "Quality"], ["balanced", "Balanced"], ["performance", "Performance"], ["ultraperformance", "Ultra performance"], ["dlaa", "DLAA (native)"], ["off", "Off"]], def: "quality", needs: "dlss" },
  { key: "OMEGA_MENU_RES", label: "Series X resolution", type: "choice", choices: [["1440", "2560 × 1440"], ["1080to1440", "1920 × 1080 to 2560 × 1440"], ["4k", "3840 × 2160"], ["1080", "1920 × 1080"]], def: "1440", help: "Series X only: the size the game draws at. In 1440p or 1080p, DLAA or DLSS off renders at the output size." },
  { key: "OMEGA_MENU_S_RES", label: "Series S resolution", type: "choice", choices: [["720", "1280 × 720 (the game)"], ["626", "1113 × 626"], ["540", "960 × 540"], ["360", "640 × 360 (arms flicker)"]], def: "720", help: "Series S only: the size the game draws at before DLSS makes the 1920 × 1080 picture. With DLSS on it also picks the DLSS mode. The resolution presets set it." },
  { key: "OMEGA_ASPECT", label: "Aspect ratio", type: "choice", choices: [["", "16:9"], ["16:10", "16:10 (2304 × 1440)"], ["21:9", "21:9 (3440 × 1440)"], ["32:9", "32:9 (5120 × 1440)"], ["4:3", "4:3 (1920 × 1440)"]], def: "", help: "The shape of the picture (Series X at 1440 lines; not at 3840 × 2160). Pick your monitor's shape to fill it; another shape is shown with black bars. 16:9 is 2560 × 1440." },
  { key: "OMEGA_MENU_S_OUT", label: "Picture size (Series S)", type: "choice", choices: [["", "1920 × 1080 (the game)"], ["1440", "2560 × 1440"], ["4k", "3840 × 2160"]], def: "", help: "The picture's size. Larger needs DLSS, next start. 3840 × 2160 (ultra perf) may struggle or crash on cards under 10 GB: It used 5.6 GB in a short test." },
];

// F1's key bindings (menu.rs `binds::ROWS`): the name in bindings.ini, the label, the default.
const BINDINGS = [
  ["MoveUp", "Move forward", "W"], ["MoveDown", "Move back", "S"], ["MoveLeft", "Move left", "A"], ["MoveRight", "Move right", "D"],
  ["RT", "RT (shoot, accelerate)", "Mouse1"], ["LT", "LT (aim, brake)", "Mouse2"], ["A", "A (confirm)", "Enter"], ["B", "B (reload, back)", "R, Backspace, C"],
  ["X", "X", "Space"], ["Y", "Y (car in or out)", "F"], ["LB", "LB", "Tab"], ["RB", "RB", "Q"], ["LS", "Crouch and B", "C"], ["RS", "Right stick click", "Mouse3"],
  ["Sprint", "Sprint (jog, then sprint)", "Shift"], ["Block", "Block / counter", "E"], ["Crouch", "Crouch only", "Ctrl"], ["Focus", "Focus (LS+RS)", "CapsLock"],
  ["Menu", "Menu", "Esc"], ["View", "View", "M"], ["DpadUp", "D-pad up", "Up"], ["DpadDown", "D-pad down", "Down"], ["DpadLeft", "D-pad left", "Left"], ["DpadRight", "D-pad right", "Right"],
  ["LookUp", "Look up (keys)", "I"], ["LookDown", "Look down (keys)", "K"], ["LookLeft", "Look left (keys)", "J"], ["LookRight", "Look right (keys)", "L"],
];

// F1's sections, in its page order (menu.rs `page_of`): every F1 row is in the section of
// its F1 page, with F1's values. Launcher-only rows sit beside them; "runner" and
// "folders" are the launcher's own.
const SECTIONS = [
  {
    id: "picture", title: "Picture", icon: "display",
    items: [
      { key: "OMEGA_MENU_PRESET", label: "Profile", type: "choice", choices: [
        ["custom", "Custom", "Your own mix of the rows below."],
        ["ultra", "Ultra performance", "Series S · 540p → 1080p · DLSS Performance · ray tracing off · no light estimates · low textures"],
        ["low", "Low", "Series S · 540p → 1080p · DLSS Performance · ray tracing off · half textures"],
        ["medium", "Medium", "Series S · 720p → 1080p · DLSS Quality · ray tracing off · half textures"],
        ["high", "High", "Series X · 1080p → 1440p · DLSS Quality · ray tracing off · medium textures"],
        ["veryhigh", "Very high", "Series X · 1440p · DLAA · software ray tracing · full textures"],
        ["max", "Max (highest quality)", "Series X · 4K · DLAA · hardware ray tracing · full textures, repainted every 4 frames"]],
        def: "custom", emptyLabel: "Custom", help: "F1's presets, also on Home: each sets the console, resolution, DLSS, ray tracing, light estimates and texture quality. Changing one of those rows by hand shows Custom.", onChange: v => applyF1Preset(v) },
      { key: "OMEGA_MENU_CONSOLE", label: "Console", type: "choice", choices: [["series-s", "Series S (faster)"], ["series-x", "Series X"]], def: "series-s", help: "The emulated console's graphics profile." },
      { key: "__resolution", label: "Resolution preset", type: "choice", virtual: true },
      { key: "__output", label: "Output resolution", type: "choice", virtual: true },
      { key: "__dlss", label: "DLSS", type: "choice", virtual: true, needs: "dlss" },
      { key: "DARNER_MENU_RT", label: "Ray tracing", type: "choice", choices: [["off", "Off"], ["software", "Software"], ["hardware", "Hardware"]], def: "off", help: "Off by default; Hardware is being measured." },
      { key: "OMEGA_REFLEX", label: "NVIDIA Reflex", type: "choice", choices: [["", "Off"], ["on", "On"], ["boost", "On + boost"]], def: "", help: "Cuts input lag by pacing CPU submission to the GPU and bypassing extra frame queueing. Helps GPU-bound play, ray tracing and frame gen. Boost keeps GPU clocks up." },
      { key: "OMEGA_ADAPTER", label: "GPU", type: "choice", choices: [["", "Auto"]], def: "", help: "Which graphics card runs the game, on a PC with more than one. Auto lets Windows and the game pick." },
      { key: "OMEGA_DLSS_PRESET", label: "DLSS model", type: "choice", choices: [["", "Default"], ["auto", "Auto (by mode)"], ["k", "K"], ["j", "J"], ["m", "M"], ["l", "L"]], def: "", needs: "dlss", help: "Auto: what NVIDIA recommends for the mode the picture is upscaled at (M for performance, L for ultra performance, K for the rest). Default: the model the game ships with." },
      { key: "OMEGA_SHARPEN", label: "Sharpen amount", type: "choice", choices: [["0", "Off"], ["0.05", "0.05"], ["0.1", "0.1"], ["0.15", "0.15"], ["0.2", "0.2"], ["0.25", "0.25"], ["0.3", "0.3"], ["0.35", "0.35"], ["0.4", "0.4"], ["0.45", "0.45"], ["0.5", "0.5"], ["0.55", "0.55"], ["0.6", "0.6"], ["0.65", "0.65"], ["0.7", "0.7"], ["0.75", "0.75"], ["0.8", "0.8"], ["0.85", "0.85"], ["0.9", "0.9"], ["0.95", "0.95"], ["1", "1.0"], ["1.1", "1.1"], ["1.2", "1.2"], ["1.3", "1.3"], ["1.4", "1.4"], ["1.5", "1.5"], ["1.6", "1.6"], ["1.7", "1.7"], ["1.8", "1.8"], ["1.9", "1.9"], ["2", "2.0 (max)"]], def: "0", live: true, help: "Sharpens the picture DLSS makes, before the interface is drawn. Higher is sharper. Only with DLSS on. Applies live and saves. Above 1.0 goes past the filter's own most.", needs: "dlss" },
      { key: "OMEGA_SHARPENER", label: "Sharpener", type: "choice", choices: [["", "NIS"], ["cas", "CAS"]], def: "", live: true, help: "NIS follows edges. CAS sharpens fine texture too. Amount is sharpen amount. CAS only works on a picture of 8-bit colour (the presented scene); else NIS. Live, saved.", needs: "dlss" },
      { key: "OMEGA_MIP_BIAS", label: "Texture LOD bias", type: "choice", choices: [["", "Off"], ["auto", "Auto (DLSS)"], ["auto-soft", "Auto soft"], ["-3", "-3.00"], ["-2.75", "-2.75"], ["-2.5", "-2.50"], ["-2.25", "-2.25"], ["-2", "-2.00"], ["-1.75", "-1.75"], ["-1.5", "-1.50"], ["-1.25", "-1.25"], ["-1", "-1.00"], ["-0.75", "-0.75"], ["-0.5", "-0.50"], ["-0.25", "-0.25"], ["0", "0.00 (same as Off)"], ["0.25", "+0.25"], ["0.5", "+0.50"], ["0.75", "+0.75"], ["1", "+1.00"]], def: "", live: true, help: "Sharper or softer textures for the game's samplers. Auto follows DLSS's render scale; Off is the game's own." },
      { key: "OMEGA_WORLD_DETAIL", label: "World detail", type: "choice", choices: [
        ["", "Game default"], ["high", "High", "1.5× object distance and at least 8× anisotropic filtering."],
        ["ultra", "Ultra", "2× object distance and at least 16× anisotropic filtering."]],
        def: "", live: false, help: "Requires the supported retail game build. Higher settings can increase CPU and VRAM usage. Applies when you restart the game." },
      { key: "OMEGA_MENU_FPS", label: "Frame rate cap", type: "choice", choices: FPS, def: "1000", unsetAs: "1000", help: "None: no cap (the runner's default). 30 is the game's own; above 30 is experimental." },
    ],
  },
  // Filled from the runner's own rows (app.js PREVIEW_SECTIONS).
  { id: "neural", title: "Neural Rendering", icon: "effects", items: [] },
  {
    id: "effects", title: "Screen effects", icon: "effects",
    items: [
      { key: "OMEGA_NO_VIGNETTE", label: "Vignette", type: "toggle", choices: ["1", ""], def: "", help: "Off: The picture's vignette is left out. Shaders are translated again, once." },
      { key: "OMEGA_NO_AIM_VIGNETTE", label: "Aim and speed vignette", type: "toggle", choices: ["1", ""], def: "", help: "Off: None when aiming or moving fast; exposure stays too. Needs the 1.0.2.1 game executable." },
      { key: "OMEGA_NO_SCREEN_GRADIENT", label: "Dark screen edges", type: "toggle", choices: ["1", ""], def: "", help: "Off: Top, bottom and sides are not darkened. Shaders are translated again, once." },
      { key: "OMEGA_NO_SCREEN_OVERLAY", label: "Screen overlay", type: "toggle", choices: ["1", ""], def: "", help: "Off: No full-screen texture over the picture. Experiment against a dark band at the top." },
      { key: "OMEGA_NO_LENS_FLARE", label: "Lens flare", type: "toggle", choices: ["1", ""], def: "", help: "Off: No lens flare. Needs the 1.0.2.1 game executable." },
      { key: "OMEGA_NO_DOF", label: "Depth of field", type: "toggle", choices: ["1", ""], def: "", help: "Off: No blur of what is nearer or farther than the focus." },
      { key: "OMEGA_ENV_LARP_WEATHER_FIX", label: "Weather fix", type: "toggle", choices: ["", "1"], def: "", env: "LARP_WEATHER_FIX", previewOnly: true, status: "experimental", help: "Keeps story-mode weather changing with the seasons, on the supported game build. Leave Kerosene’s Fix Game Weather off with it. Applies at the next start." },
    ],
  },
  {
    id: "lighting", title: "Lighting", icon: "sun",
    items: [
      { key: "OMEGA_AMBIENT", label: "Light estimate", type: "choice", choices: [["0.8", "0.8"], ["1", "1"], ["0.5", "0.5"], ["", "Off"]], def: "0.8" },
      { key: "OMEGA_SHADOW_LIFT", label: "Gray shadow lift", type: "choice", choices: [["0", "0% (off)"], ["0.03", "10%"], ["0.06", "20%"], ["0.09", "30%"], ["0.12", "40%"], ["0.15", "50%"], ["0.18", "60%"], ["0.21", "70%"], ["0.24", "80%"], ["0.27", "90%"], ["0.3", "100% (max)"]], def: "0", live: true, help: "Lifts the darkest shadows toward gray." },
      { key: "OMEGA_EXPOSURE", label: "Exposure", type: "choice", choices: [["-1", "-1 EV"], ["-0.5", "-0.5 EV"], ["0", "0 (off)"], ["0.5", "+0.5 EV"], ["1", "+1 EV"]], def: "0", live: true, help: "Brighter or darker picture, in exposure steps." },
      { key: "OMEGA_PROBE_NEUTRAL", label: "Neutral probe light", type: "toggle", choices: ["0", "0.3"], def: "0.3", help: "On: Plain gray light where the light estimate has none, in place of a coloured cast. No effect with ray tracing on or light estimate off." },
      { key: "OMEGA_ENV_OMEGA_THIN_PROBES", label: "Thin Ultra GI probes", type: "toggle", choices: ["0", ""], def: "", env: "OMEGA_THIN_PROBES", previewOnly: true, help: "Uses fewer screen probes for the Ultra GI row when Ray-traced reflection tuning is active. Can affect lighting detail. Applies at the next game launch." },
      { key: "OMEGA_AMBIENT_SPECULAR", label: "Reflection estimate", type: "toggle", choices: ON, def: "" },
      { key: "OMEGA_AMBIENT_AIR", label: "Fog cap", type: "choice", choices: [["0.5", "0.5"], ["0.6", "0.6"], ["0.75", "0.75"], ["1", "1"], ["1.5", "1.5"], ["2", "2"], ["", "None"]], def: "1.5" },
      { key: "OMEGA_WATER_LIGHT", label: "Water light", type: "toggle", choices: ON, def: "", help: "Left out by default on 32-lane cards to avoid dark blocks underwater. On runs them, for testing." },
      { key: "OMEGA_LEAVE_OUT", label: "Decal tidy-up and heat haze", type: "choice", choices: [["02384a60fda6f2d0", "Decal tidy-up left out"], ["02384a60fda6f2d0,731a39171b568298", "Both left out (fastest)"], ["731a39171b568298", "Heat haze left out"], ["", "Run both (slower)"]], def: "02384a60fda6f2d0" },
      { key: "OMEGA_PAINTED_EVERY", label: "Repainted textures", type: "choice", choices: [["", "Off"], ["1", "Every frame"], ["4", "Every 4 frames"]], def: "", help: "Textures the game paints again without saying so are looked at this often. Oftener shows changes sooner, but costs time. Off: The usual checks." },
      { key: "OriginalGraphics", label: "Original graphics", type: "toggle", help: "Launcher only: the game's own lighting, without Omega's estimates. Turns DLSS off." },
      { key: "OMEGA_RT_RESOLVE", label: "Ray resolve without BVH (slower)", type: "toggle", choices: ON, def: "",
        help: "Temporarily turns off the light, reflection and fog estimates while the ray resolve runs without a BVH." },
      { key: "OMEGA_ACTIVATE_RAYS", label: "Probe ray activation", type: "toggle", choices: ["0", ""], def: "" },
      { key: "OMEGA_BVH_QUARANTINE", label: "BVH: keep its writes on the card", type: "toggle", choices: ON, def: "", test: true },
      { key: "OMEGA_LOOPS_WAVE", label: "Loop fix for all compute shaders", type: "toggle", choices: ["", "2"], def: "", help: "Aimed at blocky squares. Its own shader cache, prepared once." },
      { key: "OMEGA_TEXTURE_BACK_PROBE", label: "Phone photo probe", type: "toggle", choices: ON, def: "", test: true },
      { key: "OMEGA_FLICKER_DETECT", label: "Flicker capture", type: "toggle", choices: ON, def: "", test: true,
        help: "On the next launch, saves small before-and-after images of detected flashes in the runner's logs folder." },
      { key: "OMEGA_FLICKER_PASSES", label: "Flicker draw counts", type: "toggle", choices: ON, def: "", test: true,
        help: "Use with Flicker capture. Saves draw and dispatch counts beside each captured flash on the next launch." },
    ],
  },
  {
    id: "reflections", title: "Reflections", icon: "sun",
    items: [
      { key: "OMEGA_ENV_OMEGA_RT_DENOISE", label: "Ray-traced reflection tuning", type: "toggle", choices: ["0", "1"], def: "0", env: "OMEGA_RT_DENOISE", previewOnly: true, help: "Applies Omega's reflection denoising and trace-distance tuning on the supported game build. Off leaves the game's values. Applies when the game starts." },
      { key: "OMEGA_ENV_OMEGA_RT_DENOISE_HISTORY", label: "Longer reflection history", type: "toggle", choices: ["0", "1"], def: "0", env: "OMEGA_RT_DENOISE_HISTORY", previewOnly: true, help: "Reduces grain when Ray-traced reflection tuning is enabled. Applies at the next game launch." },
    ],
  },
  {
    id: "memory", title: "Memory", icon: "gauge",
    items: [
      { key: "OMEGA_INPLACE_VIEW", label: "Card reads game memory", type: "choice", choices: [["", "Off (copies)"], ["1", "Part"], ["2", "Part and buffers"]], def: "", help: "On: The card reads parts of the game memory where they are, not a copy. Less PC memory. May be slower or not work with every card. Off: Copies, as before." },
      { key: "OMEGA_VRAM_BUDGET_MB", label: "Video memory limit", type: "choice", choices: [["", "Auto"], ["4096", "4 GB"], ["6144", "6 GB"], ["8192", "8 GB"], ["10240", "10 GB"], ["12288", "12 GB"]], def: "" },
      { key: "OMEGA_SOFT_VIEWS", label: "Soft views (no cut freezes)", type: "toggle", choices: ["", "copies"], def: "copies" },
      { key: "OMEGA_TEXTURE_NO_WAIT", label: "Texture no wait", type: "toggle", choices: ["", "1"], def: "1" },
      { key: "OMEGA_TEXTURE_QUALITY", label: "Texture quality", type: "choice", choices: [["", "Full"], ["high", "High (less video memory)"], ["medium", "Medium (less video memory)"], ["half", "Half (less still)"], ["low", "Low (quarter size, least)"]], def: "", help: "Less video memory, blurrier up close. High: Textures of 2048+ at half size. Medium: 1024+ (4096+ at a quarter). Half: All of 256+. Low: 64+, 512+ at a quarter. Restart." },
      { key: "OMEGA_WC_NO_BACK", label: "Skip big copy-backs", type: "toggle", choices: ["", "1"], def: "1" },
      { key: "OMEGA_LEVELS_ON_DEMAND", label: "Texture loading", type: "choice", choices: [["0", "All detail levels"], ["1", "On demand"]], def: "0" },
    ],
  },
  {
    id: "framegen", title: "Frame generation", icon: "rocket",
    items: [
      { key: "OMEGA_MENU_FRAMEGEN", label: "Frame generation", type: "choice", choices: [["0", "Off"], ["2", "2×"], ["3", "3×"], ["4", "4×"], ["5", "5×"], ["6", "6× (most)"]], def: "0", needs: "frameGeneration", help: "Frames shown per rendered frame. Input still runs at the base rate." },
      { key: "OMEGA_FG_FPS_CAP", label: "Frame generation FPS cap", type: "choice", choices: [["", "Unlimited"], ["60", "60"], ["90", "90"], ["120", "120"], ["144", "144"], ["165", "165"], ["240", "240"]], def: "", help: "Limits displayed FPS while frame generation is active. Applies on restart.", previewOnly: true },
      { key: "OMEGA_MENU_FG_TYPE", label: "Frame gen type", type: "choice", choices: [["auto", "Auto"], ["dlss", "DLSS"], ["fsr", "FSR 3 (RTX 20/30, needs DLSS)"], ["fsr4", "FSR 4.0.2 (experimental)"]], def: "auto", needs: "frameGeneration" },
      { key: "OMEGA_MOVIE_GATE", label: "Frame gen paused in movies", type: "toggle", choices: ["", "1"], def: "", help: "On: Frame generation pauses while the game plays a movie. In the world the game works on a movie nearly every frame, so on may leave frame generation off the whole time.", needs: "frameGeneration" },
      { key: "OMEGA_MFG_UNLOCKER", label: "MFG unlocker (mod, RTX 20/30)", type: "toggle", choices: ON, def: "", needs: "frameGeneration", help: "Someone else's mod: downloaded at the next start, then loaded." },
      { key: "OMEGA_FORCE_MFG_RTX40", label: "Force 3× on RTX 40 (mod)", type: "toggle", choices: ["", "1"], def: "", help: "With the MFG unlocker: 3× frame generation on an RTX 40 card.", needs: "frameGeneration" },
    ],
  },
  {
    id: "display", title: "Display and info", icon: "display",
    items: [
      { key: "OMEGA_ADVISOR", label: "What limits FPS (F2)", type: "toggle", choices: ["0", "1"], def: "0", live: true, help: "A line at the top says what holds the frame rate back (the card, the CPU, shaders still being made) and what may help. F2 turns it on or off while you play." },
      { key: "OMEGA_FPS_LINE", label: "FPS at the top", type: "toggle", choices: ["0", "1"], def: "1", live: true },
      { key: "OMEGA_HUD_SIDE", label: "FPS and stats position", type: "choice", unsetAs: "left", choices: [["left", "Top left"], ["right", "Top right"], ["bottom-left", "Bottom left"], ["bottom-right", "Bottom right"]], def: "left", live: true, help: "Chooses where the frame rate and F3 panel appear." },
      { key: "OMEGA_FULLSCREEN", label: "Borderless fullscreen", type: "toggle", choices: ON, def: "", live: true, help: "F11 in game." },
      { key: "OMEGA_HDR", label: "HDR (turn on Windows HDR)", type: "toggle", choices: ["", "1"], def: "", help: "On: The game renders HDR for your screen's brightness. Turn on HDR in Windows first. Off: SDR, as before." },
      { key: "OMEGA_MENU_LANGUAGE", label: "Interface language", type: "choice", choices: [["auto", "System language"], ["en", "English"], ["zh-CN", "简体中文 (Chinese)"]], def: "auto", help: "The language of the runner's menus and startup messages. Restart to apply." },
      { key: "OMEGA_SKIP_BINK", label: "Skip intro videos", type: "toggle", choices: ["", "1"], def: "", help: "Skips the logos and intro videos at the start. Videos during play still play." },
    ],
  },
  {
    id: "stats", title: "Stats panel", icon: "stats",
    items: [
      { key: "OMEGA_PANEL", label: "Stats panel (F3)", type: "toggle", choices: ["0", "1"], def: "0", live: true, help: "F3 in game. Also keeps the performance log." },
      { key: "OMEGA_PANEL_SEE", label: "See-through", type: "choice", choices: [["", "Off (solid)"], ["25", "25%"], ["50", "50%"], ["75", "75%"], ["100", "100%"]], def: "", live: true, help: "How much of the game shows through the FPS and stats. Its text stays solid. Changes at once." },
      { key: "OMEGA_PANEL_FPS", label: "FPS and frame time", type: "toggle", choices: ["0", ""], def: "", live: true, help: "Frames a second, how long a frame takes, and the longest frame lately (a stutter shows up there)." },
      { key: "OMEGA_PANEL_GAME", label: "Console and build", type: "toggle", choices: ["0", ""], def: "", live: true, help: "Which console the game thinks it runs on (Series X or S) and which build of the runner this is." },
      { key: "OMEGA_PANEL_PICTURE", label: "Resolution, DLSS, rays", type: "toggle", choices: ["0", ""], def: "", live: true, help: "The size the game draws at and the size shown, DLSS and its model, frame generation, and which ray tracing runs." },
      { key: "OMEGA_PANEL_GPU", label: "GPU time and draws", type: "toggle", choices: ["0", ""], def: "", live: true, help: "How long the GPU works on a frame and how long the game waits for it. Draws a frame, and draws skipped. A busy GPU means the GPU limits your FPS." },
      { key: "OMEGA_PANEL_MEMORY", label: "Game RAM and VRAM", type: "toggle", choices: ["0", ""], def: "", live: true, help: "The RAM the game uses, and the video memory it uses out of what Windows gives it, plus shared memory." },
      { key: "OMEGA_PANEL_CPU", label: "CPU use and free RAM", type: "toggle", choices: ["0", ""], def: "", live: true, help: "How busy the CPU is: The game and the whole PC. Free RAM on the PC and how much more can be committed." },
      { key: "OMEGA_PANEL_SPECS", label: "PC specs (CPU, RAM, GPU)", type: "toggle", choices: ["0", ""], def: "", live: true, help: "The CPU and its clock now, the RAM and its speed, the GPU and its video memory." },
      { key: "OMEGA_PANEL_GRAPHS", label: "Graphs", type: "toggle", choices: ["0", ""], def: "", live: true, help: "The last two minutes as graphs: FPS, the game CPU use, its RAM and its video memory. Bars: Submit thread time (line at 30 FPS) and what fills VRAM. Point at a part." },
      { key: "OMEGA_PANEL_COST", label: "What the panel costs", type: "toggle", choices: ["", "1"], def: "", live: true, help: "How many microseconds the panel itself takes a frame. For testing. Off by default." },
    ],
  },
  {
    id: "controls", title: "Controls", icon: "keyboard",
    items: [
      { key: "BIND_AimSensitivity", label: "Mouse look speed", type: "choice", def: "0.0015", needs: "previewBindings", previewOnly: true,
        choices: ["0.00075", "0.001125", "0.0015", "0.00225", "0.003", "0.0045"].map((v, i) => [v, ["0.5×", "0.75×", "1×", "1.5×", "2×", "3×"][i]]) },
      { key: "BIND_VehicleAutoCenter", label: "Vehicle auto-center", type: "choice", def: "auto", needs: "previewBindings", previewOnly: true,
        choices: [["auto", "Auto"], ["off", "Off"], ["on", "On"]] },
      { key: "BIND_SprintMode", label: "Sprint mode", type: "choice", def: "console", needs: "previewBindings", previewOnly: true,
        choices: [["console", "Console (jog, then sprint)"]], help: "On foot, press the Sprint key (Shift) once to jog (a lighter run), again to sprint, a third time to stop. Standing still starts over. Shift never crouches: crouch is C and Ctrl." },
      { key: "BIND_FocusMode", label: "Focus key", type: "choice", def: "toggle", needs: "previewBindings", previewOnly: true,
        choices: [["toggle", "Toggle"], ["hold", "Hold"]], help: "Toggle: each press of the Focus key (Caps Lock) turns focus on or off. Hold: focus while held." },
      { key: "BIND_AutoPadLayout", label: "Follow the game's button layout", type: "toggle", def: "1", choices: ["0", "1"], needs: "previewBindings", previewOnly: true },
      ...[
        ["InvertY", "Invert mouse Y", "0"], ["KeyboardDriving", "Keyboard driving", "1"],
        ["NativeActions", "Native PC actions", "1"], ["WheelWeaponSwitch", "Scroll wheel weapon switch", "1"],
        ["MenuMouse", "Mouse in menus", "1"],
      ].map(([name, label, def]) => ({ key: "BIND_" + name, label, type: "toggle", def,
        choices: ["0", "1"], needs: "previewBindings", previewOnly: true })),
      { key: "OMEGA_MOUSE_KEYBOARD", label: "Mouse and keyboard", type: "toggle", choices: ["0", ""], def: "", previewOnly: true, help: "Off leaves gameplay input to the controller. Change key bindings in F1." },
      { key: "OMEGA_CONTROLS", label: "Controls", type: "choice", choices: [["", "Auto"], ["keyboard", "Mouse and keyboard"], ["gamepad", "Controller only"], ["dualsense", "DualSense (native)"]], def: "", help: "Auto: a controller and the mouse and keyboard; prompts follow the last one used. Mouse look, the key bindings and mouse capture are on with Auto and Mouse and keyboard, off with Controller only and DualSense." },
      ...BINDINGS.map(([name, label, def], i) => ({ key: "BIND_" + name, label: "Key: " + label, type: "key", def,
        previewOnly: ["Sprint", "Block", "Crouch", "Focus"].includes(name) || undefined,
        help: i ? undefined : "F1's key bindings (bindings.ini, saved at once). Click, then press a key or mouse button; Esc cancels. Used with Controls on Auto or Mouse and keyboard." })),
      { key: "BIND_Sensitivity", label: "Mouse sensitivity", type: "choice", choices: SENS, def: "0.135", help: "Stick deflection per cursor pixel (bindings.ini). F1 steps it by 0.015." },
      { key: "OMEGA_VEHICLE_AUTO_CENTER", label: "Vehicle auto-center", type: "toggle", choices: ["0", ""], def: "", live: true, help: "On (default, as on the console): The game swings the camera back behind a vehicle you drive. Off: The camera stays where you turned it." },
      { key: "OMEGA_KEY_STICK_MENU", label: "Map key speed", type: "choice", choices: [["0.25", "0.25"], ["0.4", "0.4"], ["", "0.5 (default)"], ["0.75", "0.75"], ["1", "1 (full)"]], def: "", live: true, help: "How far the keys push the stick in the map and menus, so WASD moves the selection slower. 1 is full speed, as the game has it. Default 0.5. On foot keys are not changed." },
      { key: "OMEGA_IME_ENGLISH", label: "English keyboard", type: "toggle", choices: ON, def: "", help: "Selects an installed US English layout at start." },
      { key: "OMEGA_PROMPTS", label: "Button prompts", type: "choice", choices: [["", "Auto (follows the device in use)"], ["keys", "Keyboard keys"], ["playstation", "PlayStation"], ["xbox", "Xbox"]], def: "", help: "Auto: keys with Mouse and keyboard, PlayStation buttons when a PlayStation controller is connected at start, Xbox otherwise." },
      { key: "OMEGA_ENV_OMEGA_PROMPT_ROUTES", label: "Button prompts follow presses", type: "toggle", choices: ["0", ""], def: "", status: "default-on", env: "OMEGA_PROMPT_ROUTES", previewOnly: true, help: "With Button prompts on Auto, the prompt glyphs follow the last device pressed, as on a console. Off: the glyphs only switch with the device the game detects. Applies at the next start." },
      { key: "OMEGA_DS_TRIGGERS", label: "DualSense adaptive triggers", type: "toggle", choices: ["0", ""], def: "", help: "Trigger resistance and rumble from the game on a PlayStation 5 controller." },
      { key: "OMEGA_DS_LIGHTBAR", label: "DualSense light bar", type: "choice", choices: [["", "The game's"], ["red", "Red"], ["amber", "Amber"], ["magenta", "Magenta"], ["white", "White"], ["000000", "Off"]], def: "" },
      { key: "DARNER_MOUSE_SENS", label: "Mouse look speed", type: "choice", choices: [["0.00075", "0.5×"], ["0.001125", "0.75×"], ["0.0015", "1×"], ["0.00225", "1.5×"], ["0.003", "2×"], ["0.0045", "3×"]], def: "0.0015" },
      { key: "DARNER_MOUSE_INVERT_Y", label: "Invert mouse Y", type: "toggle", choices: ON, def: "" },
      { type: "heading", label: "Camera", help: "On by default, each with an off switch that restores the older behaviour. Apply at the next start." },
      { key: "OMEGA_ENV_OMEGA_FIRST_PERSON_GAME_SWITCH", label: "First person uses the game's own view switch", type: "toggle", choices: ["0", ""], def: "", status: "default-on", env: "OMEGA_FIRST_PERSON_GAME_SWITCH", previewOnly: true, help: "Patch 89. On: first person asks the game to change view, as Kerosene does, instead of making a second camera. Off: the old camera. Applies at the next start." },
      { type: "heading", label: "Keyboard and mouse actions", help: "On by default, each with an off switch that restores the older behaviour. Apply at the next start." },
      { key: "OMEGA_ENV_OMEGA_PAD_A_ALL", label: "Controller A on every action", type: "toggle", choices: ["0", ""], def: "", status: "default-on", env: "OMEGA_PAD_A_ALL", previewOnly: true, help: "Gives the keys the same actions as pad A in every place the foot layout uses it. Applies at the next start." },
      { key: "OMEGA_ENV_OMEGA_MELEE_A", label: "Melee on A", type: "toggle", choices: ["0", ""], def: "", status: "default-on", env: "OMEGA_MELEE_A", previewOnly: true, help: "Pad A also does the melee actions, with the prompt showing the sprint key. Applies at the next start." },
      { key: "OMEGA_ENV_OMEGA_SPACE_CONFIRM", label: "Space confirms in menus", type: "toggle", choices: ["0", ""], def: "", status: "default-on", env: "OMEGA_SPACE_CONFIRM", previewOnly: true, help: "Space accepts in menus and dialogue. Applies at the next start." },
      { key: "OMEGA_ENV_OMEGA_WHEEL_KEYS", label: "Space and X in the weapon wheel", type: "toggle", choices: ["0", ""], def: "", status: "default-on", env: "OMEGA_WHEEL_KEYS", previewOnly: true, help: "Wheel notches act as keys in the weapon and radio wheels. Applies at the next start." },
      { key: "OMEGA_ENV_OMEGA_AIM_R_RELOAD", label: "Aim key reloads", type: "toggle", choices: ["0", ""], def: "", status: "default-on", env: "OMEGA_AIM_R_RELOAD", previewOnly: true, help: "R reloads while aiming. Off keeps the aim key's dialogue keys always. Applies at the next start." },
      { key: "OMEGA_ENV_OMEGA_RADIO_SCROLL_TRIGGERS", label: "Radio wheel scroll triggers", type: "toggle", choices: ["0", ""], def: "", status: "default-on", env: "OMEGA_RADIO_SCROLL_TRIGGERS", previewOnly: true, help: "Scrolling steps through the radio. Off restores the quick-select. Applies at the next start." },
      { key: "OMEGA_ENV_OMEGA_CONTEXT_X_ALL", label: "X sends every contextual action", type: "toggle", choices: ["0", ""], def: "", status: "default-on", env: "OMEGA_CONTEXT_X_ALL", previewOnly: true, help: "The X key sends all pad-X context actions. Applies at the next start." },
      { key: "OMEGA_ENV_OMEGA_DRIVE_X", label: "X while driving", type: "toggle", choices: ["0", ""], def: "", status: "default-on", env: "OMEGA_DRIVE_X", previewOnly: true, help: "X works while driving. Applies at the next start." },
      { key: "OMEGA_ENV_OMEGA_BINDINGS_SAVE_RETRY", label: "Retry saving key bindings", type: "toggle", choices: ["0", ""], def: "", status: "default-on", env: "OMEGA_BINDINGS_SAVE_RETRY", previewOnly: true, help: "Saves bindings.ini again when the launcher or a scanner holds it for a moment. Applies at the next start." },
    ],
  },
  {
    id: "tools", title: "Tools", icon: "folder",
    items: [
      { key: "F1_HOME", label: "Runner folder", type: "folder", placeholder: "Default: Local AppData\\Omega\\darner", help: "F1's runner folder: where the runner's settings, saves, logs and downloads are kept. The next start copies them over and moves the shader cache. A DARNER_HOME set in Windows wins over this." },
      { key: "F1_CACHE", label: "Runner shader cache folder", type: "folder", placeholder: "Default cache folder", help: "F1's shader cache folder: where translated shaders and pipelines are kept (several GB). The next start moves the cache there. A DARNER_CACHE_DIR set in Windows wins over this." },
      { key: "OMEGA_PRELOAD_JOBS", label: "Precompile workers", type: "choice", choices: [["0", "Auto"]], def: "0", help: "Workers for the next shader and pipeline preload. Auto uses each step's default. Fewer use less memory." },
    ],
  },
  {
    id: "advanced", title: "Advanced (for tests)", icon: "gauge",
    items: [
      { key: "OMEGA_EARLY_DEPTH", label: "Early depth test", type: "toggle", choices: ["", "1"], def: "1" },
      { key: "OMEGA_RELAY", label: "Relay (speed, triangles)", type: "choice", choices: STAGES, def: "2" },
      { key: "OMEGA_CARD_STEPS", label: "Card steps", type: "choice", choices: STAGES, def: "2" },
      { key: "OMEGA_PLACED_FILLS", label: "Constants after placed copies", type: "toggle", choices: ["", "1"], def: "", help: "On: A fill that reads what a copy just wrote takes it from the card, not after a wait. Faster on some PCs." },
      { key: "OMEGA_NARROW_BARRIERS", label: "Narrow GPU barriers", type: "toggle", choices: ["", "1"], def: "", help: "On: The waits between GPU work cover only what is used, not everything. Can be faster. A test: Off if the picture breaks." },
      { key: "OMEGA_INDIRECT_BATCH", label: "Indirect batch", type: "choice", choices: STAGES, def: "2" },
      { key: "OMEGA_CARD_BUFFERS_MIN_KB", label: "Card compares from (KB)", type: "choice", choices: [["64", "64"], ["1024", "1024"]], def: "64" },
      { key: "OMEGA_PORT_CONSTANTS", label: "Constants heap in place", type: "choice", choices: [["", "Auto (off on RTX 30, on otherwise)"], ["0", "Off"], ["1", "On"]], def: "" },
      { key: "OMEGA_THIN", label: "Thin lists", type: "toggle", choices: ["", "1"], def: "1" },
      { key: "OMEGA_JOIN_PARTS", label: "Join parts", type: "choice", choices: [["16", "16"], ["8", "8"], ["", "1 (off)"]], def: "16" },
      { key: "OMEGA_ASYNC_SUBMIT", label: "Async submit (frame gen without Thin)", type: "toggle", choices: ON, def: "" },
    ],
  },
  {
    id: "advanced-ng", title: "Advanced", icon: "gauge",
    items: [
      { type: "heading", label: "Speed patches (A/B tests)", help: "Each is on by default. None is statistically proven yet: runs differ by about 15 %, and patches 92 and 93 together gave 18.8 against 18.0 FPS at 4K Quality. Switch one off, compare, keep what helps." },
      { key: "OMEGA_ENV_OMEGA_SEND_FINE", label: "Send work to the GPU in finer pieces", type: "toggle", choices: ["0", ""], def: "", status: "default-on", env: "OMEGA_SEND_FINE", previewOnly: true, help: "Patch 93. On: the title's early work is handed to the card in smaller pieces so it starts sooner. Off restores the upstream values. Applies at the next start." },
      { key: "OMEGA_ENV_OMEGA_SCOPED_BARRIERS", label: "Narrower GPU waits", type: "toggle", choices: ["0", ""], def: "", status: "default-on", env: "OMEGA_SCOPED_BARRIERS", previewOnly: true, help: "Patch 92. On: the waits between GPU steps cover only what was used. Off: the wider upstream waits. Switch it off first if the picture breaks." },
      { key: "OMEGA_ENV_OMEGA_BATCH_DETILE", label: "Batch texture detiling", type: "toggle", choices: ["0", ""], def: "", status: "default-on", env: "OMEGA_BATCH_DETILE", previewOnly: true, help: "Patch 92. On: textures are unpacked in batches, so fewer separate GPU jobs. Off: one by one, as upstream." },
      { key: "OMEGA_ENV_OMEGA_SR_STANDBY_SQUEEZE", label: "Free the DLSS standby memory", type: "toggle", choices: ["0", ""], def: "", status: "default-on", env: "OMEGA_SR_STANDBY_SQUEEZE", previewOnly: true, help: "Patch 92. On: the unused Super Resolution model is moved out of video memory while Ray Reconstruction runs, then back. Off keeps it resident (more video memory, no moving)." },
      { key: "OMEGA_ENV_LARP_RT_FAST_TRACE", label: "Ray tracing fast trace", type: "choice", choices: [["","Runner default"],["all","All"],["0","Off"]], def: "", status: "experimental", env: "LARP_RT_FAST_TRACE", previewOnly: true, help: "Upstream switch. All promotes the big ray tracing structures for faster tracing; Off turns that off. Empty uses the runner's own default." },
      { key: "OMEGA_ENV_LARP_RR_PRESET", label: "Ray Reconstruction model preset", type: "choice", choices: [["","Runner default (F)"],["D","D"],["E","E"]], def: "", status: "experimental", env: "LARP_RR_PRESET", previewOnly: true, help: "Which NVIDIA Ray Reconstruction model runs. Empty is the runner's own (F). Another preset may cost less or look different: compare by eye and in the stats panel. Applies at the next start. The Ray Reconstruction switch is under Picture." },
      { key: "OMEGA_ENV_LARP_PINGPONG_EXCHANGE", label: "Wave32 shader exchange", type: "toggle", choices: ["", "1"], def: "", status: "experimental", env: "LARP_PINGPONG_EXCHANGE", previewOnly: true, test: true, help: "Leave this off. It is an older shader shortcut that upstream turned off after reports of doubled and smeared reflections on NVIDIA cards. Changing it means all shaders are translated again." },
      { key: "OMEGA_ENV_OMEGA_SECONDARY_MIP_BIAS", label: "Extra texture sharpness", type: "toggle", choices: ["", "1"], def: "", status: "experimental", env: "OMEGA_SECONDARY_MIP_BIAS", previewOnly: true, help: "On: some signs and decals look sharper, but fine patterns such as cloth and grilles can shimmer. Applies at the next start." },
      { type: "heading", label: "Runner graphics defaults", help: "Used when the corresponding quality setting is set to Title default. Apply at the next game launch." },
      { key: "OMEGA_ENV_OMEGA_REFLECTION_DEFAULTS", label: "Omega graphics defaults", type: "toggle", choices: ["0", ""], def: "", env: "OMEGA_REFLECTION_DEFAULTS", previewOnly: true, help: "Uses Omega's defaults for water reflections, screen-space reflection samples, indirect lighting and sun shadows." },
      { key: "OMEGA_ENV_OMEGA_SUN_SHADOWS", label: "Default to Medium sun shadows", type: "toggle", choices: ["0", ""], def: "", env: "OMEGA_SUN_SHADOWS", previewOnly: true, help: "Uses Medium sun shadows as an Omega default when Omega graphics defaults are on. Off leaves the title's default. An explicit sun-shadow setting takes priority." },
      { key: "OMEGA_ENV_OMEGA_GI_MEDIUM", label: "Default to Medium global illumination", type: "toggle", choices: ["0", ""], def: "", env: "OMEGA_GI_MEDIUM", previewOnly: true, help: "On: indirect light and ray-traced reflections are calculated at half size, which is faster. Off: the Ultra default below can apply, with smoother reflections on glossy cars." },
      { key: "OMEGA_ENV_OMEGA_FULL_RES_REFLECTIONS", label: "Default to Ultra global illumination", type: "toggle", choices: ["0", ""], def: "", env: "OMEGA_FULL_RES_REFLECTIONS", previewOnly: true, help: "Applies when the Medium default above is off. Reflections are then calculated at full size. Costs up to about 1 FPS in our tests, and may cost more in heavy scenes." },
      { key: "OMEGA_ENV_OMEGA_SSR_SAMPLES", label: "Default to two screen-space reflection samples", type: "toggle", choices: ["0", ""], def: "", env: "OMEGA_SSR_SAMPLES", previewOnly: true, help: "Uses two samples as Omega's default. Turning this off uses four samples." },
      { type: "heading", label: "CPU resource setup" },
      { key: "OMEGA_ENV_LARP_SUBRENDER_WORKERS", label: "Recording threads", type: "choice", choices: [["", "Auto"], ["5", "Title default (5)"], ["6", "6"], ["7", "7"], ["8", "8"]], def: "", env: "LARP_SUBRENDER_WORKERS", previewOnly: true, help: "Auto follows the runner’s CPU-based default. Title default keeps the game’s asynchronous compute available. Applies at the next start." },
      { key: "OMEGA_ENV_OMEGA_SUBMIT_FULL_RESERVE", label: "Reserve GPU submission lists", type: "toggle", choices: ["0", ""], def: "", env: "OMEGA_SUBMIT_FULL_RESERVE", previewOnly: true, help: "Reduces possible command-list vector growth. Off restores the old allocation behavior. FPS impact has not been measured." },
      { key: "OMEGA_ENV_OMEGA_TEXTURE_LAYOUT_CACHE", label: "Cache texture layouts", type: "toggle", choices: ["0", ""], def: "", env: "OMEGA_TEXTURE_LAYOUT_CACHE", previewOnly: true, help: "Reuses a bounded number of CPU texture calculations. Uses some RAM; FPS and memory impact have not been measured. Off restores uncached calculations." },
      { key: "OMEGA_ENV_OMEGA_SHADOW_FAST_HASH", label: "Optimized buffer-range tracking", type: "toggle", choices: ["0", ""], def: "", env: "OMEGA_SHADOW_FAST_HASH", previewOnly: true, help: "Uses a different hash for internal buffer-range tracking. Off restores the original hash. FPS impact has not been measured." },
      { type: "heading", label: "Measuring", help: "Switches for finding out what the game is doing. Leave them off for normal play and for FPS comparisons unless the test needs them." },
      { key: "OMEGA_ENV_LARP_CARD_TIMES", label: "GPU time per pass", type: "toggle", choices: ["", "1"], def: "", status: "default-off", env: "LARP_CARD_TIMES", previewOnly: true, help: "Logs the milliseconds the card spends on each pass, every few seconds, in the runner log. Small cost. Used for the 15 December table." },
      { key: "OMEGA_ENV_LARP_LOG", label: "Runner log detail", type: "choice", choices: [["","Info (normal)"],["warn","Warnings only"],["debug","Debug (large)"]], def: "", status: "default-on", env: "LARP_LOG", previewOnly: true, help: "How much the runner writes to game-stderr.log. Info is what the launcher uses normally; Debug is large and slows the game." },
    ],
  },
  {
    id: "runner", title: "Runner and launch", icon: "rocket",
    items: [
      { key: "OMEGA_ENV_OMEGA_SIMULATION_STEP", label: "Reduce low-FPS slow motion", type: "toggle", choices: ["0", "1"], def: "0", env: "OMEGA_SIMULATION_STEP", previewOnly: true, help: "Lets the supported build advance more simulation time per frame below 15 FPS in single player. Does not raise FPS. Disable if physics feels unstable." },
      { key: "OMEGA_ENV_OMEGA_SAFE_EXIT", label: "SafeExit protection", type: "toggle", choices: ["0", "1"], def: "0", env: "OMEGA_SAFE_EXIT", previewOnly: true, help: "Shows a confirmation before Alt+F4 or a window close in single player. Save & Exit uses ViceHook when available." },
      { key: "OMEGA_ENV_OMEGA_SIX_M", label: "Load SixM", type: "toggle", choices: ["0", "1"], def: "0", env: "OMEGA_SIX_M", previewOnly: true, help: "Shows the SixM tile when the official launcher is installed." },
      { key: "OMEGA_OMEGA_START_MENU", label: "Start menu", type: "toggle", choices: ["0", ""], def: "", help: "On: the game opens on Omega's start menu (Continue, GitHub, Multiplayer when a multiplayer mod is installed, Settings). Off: straight to the game's own start screen. Costs nothing once you are in the game." },
      { key: "OMEGA_OMEGA_UI_SOUNDS", label: "Menu sounds", type: "toggle", choices: ["0", ""], def: "", help: "On: the start menu and the F1 menu click as you move, choose, change a value, go back or reset, at about half volume. Off: silent menus." },
      { key: "WindowTitleStats", label: "Stats in window title", type: "toggle", help: "Show rendered FPS, frame time, shown FPS with frame generation, and draw calls in the runner's window title." },
      { key: "CpuLimit", label: "CPU limit", type: "choice", choices: [["", "Off"], ...[50, 60, 70, 75, 80, 85, 90, 95].map(n => [String(n), n + "%"])], help: "Caps the share of CPU time the game and its child processes can use." },
      { key: "RamLimit", label: "RAM commit limit", type: "choice", choices: [["", "Off"], ...[12, 16, 20, 24, 28, 32, 40, 48, 56, 64].map(n => [String(n), n + " GiB"])], help: "Caps committed memory, including memory backed by the page file. The game can crash if the cap is too low." },
      { key: "ShowPowerShell", label: "Show the PowerShell window", type: "toggle" },
      { key: "AudioTrace", label: "Audio tracing", type: "toggle", help: "Leave off for performance comparisons." },
      { key: "OMEGA_PROFILE", label: "Profiling", type: "toggle", choices: ON, def: "", test: true, help: "Off by default. Next start: samples where the runner's busiest threads spend their time and writes profile-top.txt beside the game log every 20 seconds and when the game closes. Costs a little FPS. Open it with Profile report under System > Folders." },
      { type: "heading", label: "Start menu looks", help: "On by default, with off switches for the newest start menu touches. Apply at the next start." },
      { key: "OMEGA_ENV_OMEGA_START_ICONS", label: "Start menu icons", type: "toggle", choices: ["0", ""], def: "", status: "default-on", env: "OMEGA_START_ICONS", previewOnly: true, help: "The tile icons on the start menu. Applies at the next start." },
      { key: "OMEGA_ENV_OMEGA_START_GROUND", label: "Start menu skyline", type: "toggle", choices: ["0", ""], def: "", status: "default-on", env: "OMEGA_START_GROUND", previewOnly: true, help: "The shore, lamps and horizon line behind the start menu. Applies at the next start." },
      { key: "OMEGA_ENV_OMEGA_EARLY_WINDOW_BRAND", label: "Name the early window", type: "toggle", choices: ["0", ""], def: "", status: "default-on", env: "OMEGA_EARLY_WINDOW_BRAND", previewOnly: true, help: "Names the first window Omega VI instead of leaving it blank. Applies at the next start." },
    ],
  },
  {
    id: "folders", title: "Folders", icon: "folder",
    items: [
      { key: "CacheFolder", label: "Preview cache folder", type: "folder", previewOnly: true, placeholder: "Default: Local AppData\\Omega\\cache", help: "Shader warm-up and gameplay use the omega-runner-cache subfolder of your chosen folder." },
      { key: "OMEGA_PHOTOS_DIR", label: "Photo exports", type: "folder", previewOnly: true, placeholder: "Default: Pictures\\Omega VI\\<Game Name>", help: "Destination for Photo Studio and phone photo copies. Applies at next launch." },
      { key: "StorageRoot", label: "Storage location", type: "storage", placeholder: "Default: Local AppData\\Omega", onChange: v => run("storage", { to: v || "" }), help: "Runners, saves, shader caches and settings. Move… moves them to another folder (the launcher restarts) and Local AppData\\Omega links there; ✕ moves them back." },
      { key: "OMEGA_DATA_DIR", label: "Data folder (saves)", type: "folder", placeholder: "Default: Local AppData\\Omega\\data", help: "Saves and game data. Close the game before moving it, and copy the old folder over." },
      { key: "StreamlineFolder", label: "Streamline (DLSS) folder", type: "folder", placeholder: "Default NVIDIA SDK location", help: "Must contain sl.interposer.dll." },
    ],
  },
];


// Settings whose defaults come from the launcher's settings.json (booleans).
const LAUNCHER_DEFAULTS = { OriginalGraphics: false,
  WindowTitleStats: false, ShowPowerShell: false, AudioTrace: false, StreamlineFolder: "", CpuLimit: "", RamLimit: "" };

