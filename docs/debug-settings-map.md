# Where the debug and diagnostic settings are

A short map, written 15 December 2026 from the launcher catalog (`tools/omega-launcher/ui/catalog.js`), the Runner NG patches (`scripts/vodka-*.patch`) and the upstream Vodka 0.7.3 docs. Nothing here needs the game to be run to read it.

## The four places

| Place | How to reach it | What lives there |
| --- | --- | --- |
| **F1 menu** (in game) | F1 | Picture, frame generation, controls, display. Most rows write `settings.ini` and take effect live or on a frame reset; rows that need a restart say so. |
| **Launcher settings** | Launcher → the settings pages (Picture, Screen effects, Lighting, Memory, Frame generation, Display and info, Stats panel, Controls, Tools, **Advanced**, Runner and launch, Folders) | The same options as `OMEGA_*` values the launcher passes to the runner at start. A row marked *live* also changes while the game runs. |
| **Launcher debug card** | Launcher → About, click the title five times (it toggles) | Debug mode: **Use local menu art** and **Import image pack (.zip)**. The card's visibility is debug mode itself and is saved. |
| **Environment switches** | Set before launch (PowerShell `$env:NAME = 'value'`), or via the launcher row that writes them | `OMEGA_*` (Omega's patches), `LARP_*` (upstream Vodka/larp), `VODKA_*` (build). Omega's patches name their off switch in the patch file and in `docs/current-issues.md`. |

`settings.ini` and `bindings.ini` sit in the runner folder under `%LOCALAPPDATA%\Omega` (Storage location in the launcher moves it). The runner reads settings.ini again every half second for live options such as `discord_presence`.

## The Advanced page (Runner NG)

One page for the switches that are tests, measurements or off switches. Each row has a status chip: ON BY DEFAULT, OFF BY DEFAULT, EXPERIMENTAL or PROVEN (nothing is proven yet; patches 92 and 93 gave 18.8 against 18.0 FPS at 4K Quality, inside the ~15 % run noise). A row named `OMEGA_ENV_<NAME>` is saved in settings.ini and the launcher passes it to the runner as the environment variable `<NAME>` at the next start; empty means not set, so the runner's own default stays. Only OMEGA_, LARP_ and VODKA_ names are passed. Rows: speed patches (OMEGA_SEND_FINE, VODKA_SCOPED_BARRIERS, VODKA_BATCH_DETILE, OMEGA_SR_STANDBY_SQUEEZE, LARP_RT_FAST_TRACE, LARP_RR_PRESET), measuring (LARP_CARD_TIMES, LARP_LOG), the controls and first-person off switches, start menu extras, and copies of the rows for ray tracing, Ray Reconstruction, Reflex, frame warp, VSync, Discord presence and the stats panel (same keys as on their own pages, so they stay in step). A switch becomes ON by default only after a measured gain. OMEGA_PROFILE and the F2 advisor are not in Runner NG, so they have no row.

## Most useful ones

**See what the game is doing**
- **F3 stats panel** (`OMEGA_PANEL`, launcher Stats panel page): FPS, frame time, GPU time and draws, RAM and VRAM, CPU, specs, graphs. Turning it on also keeps the performance log. Each block has its own toggle (`OMEGA_PANEL_*`); `OMEGA_PANEL_SEE` sets see-through.
- **F2 What limits FPS** (`OMEGA_ADVISOR`): one line saying whether the card, the CPU or unfinished shaders hold the frame rate back.
- **FPS line** (`OMEGA_FPS_LINE`), its position (`OMEGA_HUD_SIDE`), **Stats in window title** (`WindowTitleStats`).
- **Ray tracing row of the F3 panel**: shows `Off`, `Hardware requested` or `Hardware (DXR)` (ready), so it shows whether RT really started.

**Measure**
- `LARP_CARD_TIMES=1`: milliseconds per pass on the card, per frame (used for the 15 December per-pass table).
- `OMEGA_PROFILE=1` (launcher Runner and launch → Profiling): samples the busiest threads, writes `profile-top.txt` beside the game log every 20 s. Costs a little FPS.
- `OMEGA_PANEL_COST=1`: what the panel itself costs per frame.
- `LARP_LOG=info` (or `debug`): the runner's log level; the logs are `game-stderr.log` and the `omega-play-*` logs in the runner folder.
- `LARP_CAPTURE`, `LARP_CAPTURE_FULLRES`, `LARP_CAPTURE_WORLD`, `LARP_CAPTURE_FRAMES`: capture back buffers (see upstream `docs/visual-regression.md`).
- PresentMon: not a setting; run it on the game process for the official score (README, Port watch score). If PresentMon does not list omega.exe (Streamline's proxy swap chain), turn on Advanced > Measuring > PresentMon-friendly present (`OMEGA_PLAIN_PRESENT=1`, vodka-106): plain DXGI present, no DLSS frame generation or Streamline Reflex while on.

**Flicker and picture bugs** (Advanced / Lighting pages, marked as tests)
- `OMEGA_FLICKER_DETECT` Flicker capture, `OMEGA_FLICKER_PASSES` Flicker draw counts (per-frame counters beside each captured event), `OMEGA_BVH_QUARANTINE`, `OMEGA_TEXTURE_BACK_PROBE`.
- `OMEGA_THIN`, `OMEGA_RELAY`, `OMEGA_CARD_STEPS`, `OMEGA_INDIRECT_BATCH`, `OMEGA_JOIN_PARTS`, `OMEGA_ASYNC_SUBMIT`, `OMEGA_NARROW_BARRIERS`, `OMEGA_PLACED_FILLS`, `OMEGA_PORT_CONSTANTS`: Advanced (for tests); each is an A/B for speed or a picture fault. Change one at a time.

**Ray tracing and upscaling**
- `LARP_RT=off`: hardware RT builds nothing and rays hit an empty scene. Read once at start.
- `LARP_RT_FAST_TRACE`: BLAS promotion (`all`) or off (`0`).
- Ray Reconstruction: F1 / launcher row `ray_reconstruction` (on by default since vodka-99; `LARP_RR=0` turns it off).

**Controls and prompts** (each patch has an `=0` off switch; the list is in `docs/current-issues.md`)
`OMEGA_FOOT_KEYS_UNGATED`, `OMEGA_DRIVE_X`, `OMEGA_SPACE_CONFIRM`, `OMEGA_WHEEL_KEYS`, `OMEGA_PROMPT_ROUTES`, `OMEGA_CONTEXT_X_ALL`, `OMEGA_PAD_A_ALL`, `OMEGA_CROUCH_KEY`, `OMEGA_BLOCK_KEY`, `OMEGA_AIM_R_RELOAD`, `OMEGA_RADIO_SCROLL_TRIGGERS`, `OMEGA_T_DPAD_RIGHT`, `OMEGA_MINIGAME_PAD_FALLBACK`. The log lines `native actions: menu accept context changed`, `first key press sent` and `mouse wheel notch` show what each key did.

**Start and other**
- `OMEGA_OMEGA_START_MENU` start menu, `OMEGA_SKIP_BINK` skip intro videos, `OMEGA_DISCORD=0` no Rich Presence, `OMEGA_PLAYTIME=0` no play-time counting, `OMEGA_WARM_REPLACEMENTS=0` original shader preloader, `OMEGA_PRELOAD_JOBS` precompile workers, `OMEGA_REVIVED_LAYER=0` no ReVIvedMP layer.
- `CpuLimit`, `RamLimit`, `ShowPowerShell`, `AudioTrace` (Runner and launch page).
- Folders: `F1_HOME` runner folder, `F1_CACHE` shader cache folder. A `DARNER_HOME` / `LARP_CACHE_DIR` set in Windows wins.

For the full list of switches, search `scripts/vodka-*.patch` for `OMEGA_` and the upstream docs for `LARP_`.

- Upscaler mode default: Quality (the console picture) on both consoles since vodka-100. Vodka's own Series X default was Performance (half size); `OMEGA_FULL_RENDER_SCALE=0` gives that back. An explicit `upscaler_mode` in settings.ini is untouched.
