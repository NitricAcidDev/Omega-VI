# Omega VI

<img src="branding/omega.png" alt="Omega VI logo" width="120" align="right">

**Omega VI runs the Xbox Series build of the game natively on a Windows PC.** It
ports the title's renderer to Direct3D 12 instead of emulating the console:
shaders are translated ahead of time, ray tracing runs on the card's own DXR
hardware, and DLSS (DLAA, Ray Reconstruction, Frame Generation) is built in.
One launcher builds, updates, checks and starts everything.

**This repository contains no game files, code or assets.** You need your own
copy of the game. It is not affiliated with or endorsed by the game's developer
or publisher.

If you've tried Omega VI, help others discover it by selecting **Endorse** on our
[PortWatch VI listing](https://portwatch-vi.xyz/lab/#builds:~:text=Endorse-,Omega%2DVI,-NitricAcidDev/Omega%2DVI).

[Join the Omega VI community on Fluxer](https://fluxer.gg/q8FDrM1F)

## Progress

**The RTX 5060 Ti table below is from matched runs of Omega Runner NG on 15 December 2026.** The progress card shows Series X with hardware ray tracing on at 1080p output with DLSS Quality for both rigs; a cell reads pending until a gameplay measurement at that setting is recorded. The older per-build table is from the previous runner.

<img src="docs/images/omega-progress.svg" alt="Omega VI base FPS on both test rigs: Series X, ray tracing on, 1080p output, DLSS Quality" width="100%">

### Test rigs

| Rig | CPU | GPU | Memory | Settings | Resolution | Result |
| --- | --- | --- | --- | --- | --- | --- |
| **High-end rig** | Ryzen 9 9900X | RTX 5080 | 64 GB DDR5 | DLSS 5, hardware RT on, every setting maxed | Render and output resolution not recorded | **Stable 30 FPS** |
| Original test rig | Ryzen 5 9600X | RTX 5060 Ti 16 GB | 32 GB DDR5 | Series X, hardware RT, DLAA + RR, frame generation off | 1920×1080 render and output | **28.0 base FPS**, 1% low 26.3 |

### High-end rig: RTX 5080

On the RTX 5080 with a Ryzen 9 9900X and 64 GB of DDR5, the game holds a **stable
30 FPS** with DLSS 5, hardware ray tracing on and every setting turned up to the
maximum. The render and output resolution for this result were not recorded. This
is the experience Omega VI is aiming for on every RTX 50 card.

### Original test rig: RTX 5060 Ti, Omega Runner NG (15 December 2026)

Base FPS (frame generation off) on the original test PC, Series X profile, hardware ray
tracing, Ray Reconstruction on, the owner's other graphics settings, mods off. Each row is
four unattended runs of 4 minutes from the same story save, walking and panning the camera
after a 1-minute warm-up; the runs agree within 1 %. The 1% low is the 99th-percentile time
between presents. Build: Omega Runner NG before the upstream 0.7.3 rebase.

| Output → render | Upscaling | Base FPS | 1% low | Worst frame | GPU busy | VRAM |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 1920×1080 → 1920×1080 | DLAA + RR | **28.0** | 26.3 | 41–54 ms | 99 % | 9.9 GB |
| 3840×2160 → 2560×1440 | DLSS Quality + RR | **19.1** | 18.3 | 57 ms | 99 % | 12.2 GB |

The card is the limit at both sizes (CPU preparation is about 4 ms a frame). Matched runs
on the upstream 0.7.3 build are pending; one unmatched run reached 31.9 base FPS with a 1% low
of 28.2 at 1080p native. Busy city streets are not covered by this walk and are slower.

### Port watch score

**The score is the base FPS of Omega VI at 3840×2160 output with DLSS Quality, hardware ray tracing on and every graphic working, measured with PresentMon.**

| | |
| --- | --- |
| **Port watch score** | **Pending the official PresentMon run:** `__` FPS, 1% low `__` |
| Output → render | 3840×2160 → 2560×1440, DLSS Quality |
| Ray tracing | Hardware, on. Ray Reconstruction on, frame generation off |
| CPU | AMD Ryzen 5 9600X |
| GPU | NVIDIA GeForce RTX 5060 Ti 16 GB, driver 621.47 |
| Memory | 32 GB DDR5 |
| Runner | Omega Runner NG; build and commit are recorded with the run |

Until that run is done, the closest measured numbers on the same PC are two 4K Quality
runs from 15 December 2026 (Series X, hardware RT, Ray Reconstruction on, Neural
Rendering off, frame generation off, the owner's settings): **18.8 FPS (1% low 15.5)
and 18.0 FPS**. Scenes differ between runs, so read them as a range, not a score. The
official number is captured by the owner with PresentMon once the owner says the game
is ready; it then replaces the blanks above. Nothing here is a prediction.

### Original test rig: older runner, FPS by category (historical)

Base FPS (before generated frames) on the original test PC (Ryzen 5 9600X, RTX 5060 Ti 16 GB),
1920×1080 output, 6× DLSS Frame Generation, the owner's own settings. The internal render
resolution was not recorded for these runs. Each row is the
median of the gameplay intervals in one of the owner's play logs (intervals with more than 1,500
draws a frame, so menus and loading screens are left out). The slow and fast columns are
the slowest and fastest tenth of those intervals.

| Runner | Profile | Ray tracing | Upscaling | Slow 10 % | Median | Fast 10 % | Build and log |
| --- | --- | --- | --- | ---: | ---: | ---: | --- |
| Omega runner | Series X | Hardware RT | DLSS Quality + RR | 5.9 | **18.5** | 26.4 | V448, 8 Dec 2026 |
| Omega runner | Series X | Off | DLSS Quality | 11.8 | **22.5** | 29.8 | V448, 7–8 Dec 2026 (2 h run) |
| Omega runner | Series S | Off | DLSS Quality | 15.2 | **20.7** | 29.2 | V444, 7 Dec 2026; the owner saw 25–31 in lighter areas |
| Omega runner | Series X | Hardware RT | DLAA + RR | 2.3 | **3.2** | 4.0 | V444, 7 Dec 2026: the slow-cutscene bug, gone in V448 |
| Omega runner | Series X | Hardware RT | DLAA + RR | — | **15.9** | 18.0 | V440, 7 Dec 2026 morning |
| Classic runner | Series S | Off | DLSS Quality + RR | — | **18–20** | — | 2 Dec 2026 bench, before the move to the Omega runner |

By scene: on the beach V439 reached about 27 FPS at 2,300 draws a frame and fell to
15–18 FPS in dense streets at 7,400–9,700 draws, so busy city streets are the slowest
place today. Indoor and driving numbers are not yet split out in the logs.

FPS is the base rendering rate before generated frames. The card labels player
reports and historical runs because routes and settings vary. See the
[performance report](docs/performance.md) for test details and
[current issues](docs/current-issues.md) for visual regressions.

Update [progress.json](docs/progress.json), then run `.\scripts\New-OmegaProgressCard.ps1`
to regenerate the SVG.

## Quick start

For a packaged install, extract the Windows x64 bundle and open **Omega Launcher.exe**.
On **Setup & Updates**, install Omega Runner NG and choose your Xbox game folder.
Setup downloads the required runner runtimes. See the [release guide](docs/release.md)
if you are packaging a release from source.

Omega VI targets NVIDIA GeForce RTX 50 Series. It is tested on two rigs: an RTX 5080 with a Ryzen 9 9900X, and the original RTX 5060 Ti 16 GB with a Ryzen 5 9600X. To build, install Git, Rust via rustup, Visual Studio Build Tools with **Desktop development with C++** and a Windows SDK, and the .NET 10 SDK. Run these commands in PowerShell:

```powershell
git clone --branch Main https://github.com/NitricAcidDev/Omega-VI.git Omega
Set-Location Omega
.\Build-Omega.ps1
Start-Process '.\Omega VI Launcher.lnk'
```

In Omega VI Launcher, browse to your own complete Xbox game folder on **Home**, pick a picture preset and select **Launch**. The default profile is Series S at 1080p with ray tracing off. F3 toggles the performance overlay in a diagnostics build. F11 toggles borderless fullscreen.

**Requirements:** Windows x64, an AVX2 CPU, and a Direct3D 12 GPU with shader model 6.6 and mesh shader support.

## The goal

**A stable 30 base FPS (33.3 ms a frame) at native 1080p with the Series X
profile, hardware ray tracing on and DLAA plus Ray Reconstruction**, measured with
Frame Generation off.

**The high-end rig is already there:** the RTX 5080 holds a stable 30 FPS with
DLSS 5, hardware ray tracing on and every setting maxed. On the original RTX 5060 Ti
rig, Omega Runner NG measures 28.0 base FPS with a 1% low of 26.3 at native 1080p
(see the table above), so the remaining work is closing that gap on mid-range cards.

The way there is **porting, not emulating**: patching the title's renderer so it
behaves the way a PC renderer does, rather than having the layer watch and copy
the console's shared memory every frame. Shaders are translated ahead of time
into a versioned store that is kept between builds. The picture comes with the
frame rate: foliage that flickers for a frame and objects that briefly show the
wrong colour are next in line.

## Omega VI Launcher

### Updates and repair

Omega VI Launcher shows its version (`v` and the number of commits) on **Home**, and the commit, its date and when the copy was last updated on **System** and **About**. At start the launcher checks the checkout's branch on GitHub; when there are new commits, select **Update available** on **Home** (or **Update now** on **System**). With the game closed it pulls the commits, rebuilds and reinstalls the runner and the launcher, and opens the launcher again. If files of the checkout have local changes, it asks whether to overwrite them; they are kept in a git stash first (`git stash list`). **Verify files** checks git's objects, local changes, the installed runner, the launcher and waiting commits, and offers a repair: the same update with local changes overwritten, which rebuilds and reinstalls everything. The update window shows each step, the overall progress, the time taken and the build log as it runs, and opens the new launcher when it is done. After a failure it keeps the message and the log open and offers **Retry**, or **Open the launcher** to go back to the launcher as it was. If the shaders changed, the first start prepares them again.

### Pages

Omega VI Launcher is a .NET window whose page is drawn by Windows' own WebView2 runtime (built into Windows 11; Windows 10 gets it with Edge). If WebView2 is missing or does not start, the classic window opens instead (when the page itself fails to start, the reason goes to `web-startup.log` in `%LOCALAPPDATA%\Omega\launcher`); `"Omega Launcher.exe" --classic` and **About → Open the classic launcher** open it on purpose. It has a side rail with **Home**, **Settings**, **Mods**, **System** and **About**.

- **Home** has the picture presets (after the Whiplash launcher's list: 1440p → 4K, 960p → 1440p, 1080p → 1440p, 720p → 1080p, 540p → 1080p, and 1080p, 1440p and 4K native; each sets the console, the Series X picture and the DLSS mode), quick settings and **Launch**.
- **Settings** lists every setting, with search, grouped as display and upscaling, keyboard and mouse, lighting and materials, performance, runner and launch, and folders; a dot marks a setting changed from its default, and its arrow sets it back.
- **System** checks Windows, AVX2, memory and the page file, the graphics card and its driver, the Visual C++ runtime, the .NET 10 SDK, Rust and Git (which updates need), the game files, the runners, the DLSS files, the ScriptHook VI trainer, free space for the shader cache and running anti-cheat games. Each line shows a mark and a detail, and a fix where one is possible (**Install** downloads Microsoft's Visual C++ runtime, **Download** runs the runner's `get-dlss`, others open the right settings or download page). The **Home** card sums up the check, the rail shows a count when something must be fixed, **Copy system report** puts the results on the clipboard for a bug report, and **Folders** open the logs, data, cache, settings file, game and checkout folders.

The launcher saves each setting as you change it, in `%LOCALAPPDATA%\Omega\launcher\settings.json` and in the runner's `darner-settings.txt` (the F1 menu's file, under `DARNER_HOME` when set). Changes in the in-game NVIDIA F1 menu appear in the open launcher within a second, and the changed line flashes. Launcher edits apply on the next launch. The F1 menu marks settings that apply immediately in game.

### Anti-cheat warning

Omega VI Launcher warns before it starts the game or prepares shaders while a game or service with kernel anti-cheat is running (Fortnite, Easy Anti-Cheat, BattlEye, Riot Vanguard, FACEIT and others): the runner maps and patches a game executable and feeds it input, which such anti-cheat can take for a cheat tool, and Fortnite removed a player from matches with "Easy Anti-Cheat error: Forbidden Tool" while the runner was open. Close that game first.

### Shaders

In Omega VI Launcher, select **Settings → Prepare shaders** to translate shaders
and warm known pipelines for the selected profile and cache. The button
becomes **Cancel** while it runs. The Shaders card shows
live shader counts and pipeline progress. `shader-stdout.log` and
`shader-stderr.log` under **Open logs** update as each line arrives. From
PowerShell, `play.ps1 -PrepareShadersOnly` does the same.

### Settings worth knowing

**Getting the game ready** (patch 141, on by default): before the world, the runner keeps A and Start (Enter and Space) from the game while it still has start-up work, and shows a progress bar at the top of the picture: pipelines still waiting to be made, and the pipeline library's file read into memory. The start opens when both are done (at least 8 s after the first frame, at most 90 s, `DARNER_OMEGA_START_GATE_MAX_S`), or when you hold A (or Enter) for 3 seconds. `DARNER_OMEGA_START_GATE=0` turns it off. When the pipelines still waiting can't be made within that time, it says so and asks you to run **Settings → Prepare shaders** in the launcher. A build that translates shaders differently now runs the preload by itself at its first start (patch 181; `DARNER_OMEGA_PRELOAD_NEW_TRANSLATOR=0` skips it).

**Shader pack** (patch 190, on by default): each start used to read about 12,500 small files from the shader cache, one per translated shader and one per shader's draw details, which cost the loading screens 30-90 s of worker time. After the loading, the runner now writes the entries that run used into one file (`shader-pack.bin` in the shader cache folder) and the next start maps it and looks shaders up in memory. Nothing changes in what is drawn: entries are found by the same key as their files and checked by hash, and a missing or damaged pack just means the files are read as before. The first start after updating writes the pack; the speed-up shows from the second. `DARNER_OMEGA_SHADER_PACK=0` turns it off. The play log's `shader cache hits` line counts the entries served from the pack.

**Restart once after a new runner build** (on **Home**, on by default) lets the runner do its one-time warm-up: the first start of a new `omega.exe` restarts by itself 10 seconds after it loads into the world, because a new build's first run otherwise stays at about 14 FPS. The resolution for that startup observation was not recorded. The runner keeps a mark per build, so later starts are not restarted.

**Original graphics** bypasses the lighting and reflection corrections. **Water Light** is under **Settings → Lighting and materials** and in F1; switch it to **Off** if you see dark or green water tiles.

The launcher passes the console, DLSS mode, frame generation and frame limit; the F1 menu holds the runner's picture settings and marks the ones that apply at once. [RTX 5060 Ti performance report](docs/performance.md)

## The runner

Omega Runner NG is built by `scripts\Build-OmegaRunnerNG.ps1` from `runner/manifest.json` (the
pinned upstream source, optional extra sources, and the patches in `runner/patches`); see
[Runner build](docs/runner-build.md). The rest of this section describes the legacy runner.

`omega.exe` is Omega's runner. `scripts\Build-OmegaRunner.ps1` builds it from the upstream
release vendored in `third_party\runner` (see [the runner](docs/runner.md) and the credits
below) with Omega's `scripts\runner-*.patch` files, and installs it as
`%LOCALAPPDATA%\Omega\runner\omega.exe`. `Build-Omega.ps1` runs it, so the runner is part of the
base package. The window and executable show the Omega icon (`omega-icon.png` beside
`omega.exe`; `--set DARNER_ICON=game` shows the title's own logo). F11 switches between windowed
and borderless fullscreen. The runner keeps its settings file, shader cache and logs in
`%LOCALAPPDATA%\Omega\darner` and the saves in `%LOCALAPPDATA%\Omega\data`.

```powershell
.\scripts\Build-OmegaRunner.ps1
.\scripts\play.ps1 -Exe 'D:\Games\MyDump\game_scarlett_master.exe' -Console series-s -Dlss quality
```

The runner downloads NVIDIA's DLSS files (Streamline) once with
`& "$env:LOCALAPPDATA\Omega\runner\omega.exe" get-dlss`, or **System → Download** in the launcher.

## Controls

### Keyboard and mouse

Turn on **Mouse and keyboard** in the launcher or in F1 (**Controls** on Auto or Keyboard and
mouse, **Game keyboard** on). Click in the game window: it holds the mouse, and moving it turns
the camera (Raw Input, so it never stops at the window's edge). Esc, F1 or switching to another
window gives the mouse back. The keys follow Grand Theft Auto V's PC layout and are changed in
F1 → **Key bindings** (`bindings.ini`); a `controls.ini` written for larp works there as it is.
`InvertY = 1` in that file turns mouse look upside down.

### Controllers

Xbox controllers and the DualSense work as they are; the DualSense's adaptive triggers and light
bar are in the launcher's input settings. **Button prompts** picks keyboard, Xbox or PlayStation
pictures (Auto follows the controls).

## Mods

Optional, all off until installed on the launcher's **Mods** page; each installs or removes
with the game closed. Every installed mod has an on/off switch on its card: off, it stays
installed (with its own settings) but loads nothing from the next start on, so the game runs as
if it were not there. A switch flipped while the game runs counts from the next start.

| Mod | Switch | Key in game |
| --- | --- | --- |
| [Kerosene](https://github.com/ACDevkit/Kerosene) mod menu, with its own first-person view | **Load Kerosene** | F4 menu (RB + d-pad left); F5 first person (Omega) |
| [Kerosene Multiplayer](https://github.com/Satanas1275/Kerosene-multiplayer) (needs Kerosene on) | **Load Kerosene Multiplayer** | Kerosene > Addons > Kerosene Multi |
| [Meritline](https://github.com/iamdopamine/Meritline) achievements | **Load Meritline** | Home or Guide (Runner NG; Ctrl+Shift+F11 on Darner) |
| [ReVivedMP](https://github.com/ReVIvedMP/ReVIved-MP) multiplayer | **Load ReVivedMP** | Host or join from its setup window |
| DLSS neural rendering (your own `nvngx_dlssnr.dll`) | **Neural rendering** | live in F1 |

See the external [VI-MP listing on PortWatch VI](https://portwatch-vi.xyz/mods/#vi-mp) for requirements and setup.

Off renames a mod's loadable file to `<name>.off` (the runner loads only `*.dll` from
`%LOCALAPPDATA%\Omega\darner\mods`, ViceHook only `*.asi`); the switches are `KeroseneOn`, `KeroseneMultiOn`,
`MeritlineOn` and `RevivedMpOn` in the launcher's `settings.json`. ReVivedMP's **Load ReVivedMP** switch
controls whether its **Host or join** setup can be opened; it keeps its installation and
multiplayer data when switched off. Kerosene's keys are set once by
`scripts/Set-KeroseneKeys.ps1` to menu F4 and noclip Page Up (its default F11 is the runner's fullscreen key), with its
first-person hotkey off (its default F7 is the runner's memory flush; Omega uses F5 for first person). The installers
(`scripts/Install-*.ps1`) say where each mod comes from and how it is checked.

## Build and command line

`Build-Omega.ps1` builds and installs the runner (`scripts\Build-OmegaRunner.ps1`) and builds the
launcher in `target\omega-launcher`. To put the shortcut in an existing Omega folder, add
`-ShortcutDirectory '<install root>'`.

```powershell
.\scripts\play.ps1 -Exe 'D:\Games\MyDump\game_scarlett_master.exe' -Console series-x -Dlss dlaa -PerformanceLog
```

Every runner setting (`DARNER_...`, the runner's own names) is described in a comment where it
is read, and the F1 menu lists the ones players change.

### Migrate an old installation

If an old install still keeps a `data` folder under its install root, close the game normally
and run the migrator from this checkout:

```powershell
.\scripts\Migrate-OldStorage.ps1 -LegacyRoot '<old install root>'
```

It copies missing files into `%LOCALAPPDATA%\Omega\data` and `%LOCALAPPDATA%\Omega\cache`, merges
the early pipeline list, and keeps the old folders as a backup. PowerShell users can pass
`-LegacyRoot` to `play.ps1`.

## How the runner gets its speed

The measurements are in the [performance report](docs/performance.md).

- **List calls are written down, not carried out, on the title's threads**
  (`DARNER_THIN`): up to eight threads of ours translate them.
- **Submissions are prepared by a thread of ours and joined**
  (`DARNER_ASYNC_SUBMIT`, `DARNER_JOIN_PARTS`), with what can be spread over
  threads spread: refreshes, compares (AVX2), descriptor records, landings.
- **What shaders wrote comes back beside the write guards**, by the dwords that
  changed, on a thread of its own (`DARNER_RELAY`, `DARNER_LAND`).
- **Buffer fills that need bytes still on the card are done on the card**
  (`DARNER_CARD_STEPS`) instead of waiting for it.
- **Textures go up on a copy queue of their own** and a slot shows one only after
  its upload ran.
- **Boats float**: textures that shaders write and the title's CPU reads go back
  to title memory (from fxceless and Geckomacabre).

## Credits

Omega Runner NG, the default runner, is built from [Vodka](https://github.com/skuza-oss/vodka) by
skuza-oss and its contributors (GPL-3.0). The exact upstream commit and every other source are
pinned in [`runner/manifest.json`](runner/manifest.json); Omega's changes to them are the patches in
`runner/patches`. Many of those patches port fixes from other projects, credited in each patch's
header: larp and LarpCity (larpcity/larp), vodka-rdna and vodka-fw, whiskey, Kerosene and others.
[Runner build](docs/runner-build.md) explains how another upstream's features are added.

The legacy runner is built on [Darner](https://git.gtahub.st/TrustNo1/Darner) by its authors
(GPL-3.0), vendored unchanged in `third_party/runner` with its own licence and credits; Omega's
changes to it are the `scripts/runner-*.patch` files. Omega VI began as a fork of fxceless's
victory-fork. Ports from other projects are credited where they are used: larp by gamingwithhomie
and CNF (raw mouse look, keyboard bindings, the graphics heap feed), mandy (Leonida) for the
keyboard layout, larp-more-better (the crisp ray-traced reflection tuning), ReVIctory, VIctoryUnified, Whiplash and Foxhound (see the patch headers and the
[performance report](docs/performance.md)).

**Codex** and **Claude Code** assisted with Omega development, testing and documentation. [Codex](https://openai.com/codex/) · [Claude Code](https://claude.com/claude-code)

## License

GPL-3.0-or-later, See [LICENSE](LICENSE); the one file that is not
covered is named in [docs/asset-policy.md](docs/asset-policy.md).
