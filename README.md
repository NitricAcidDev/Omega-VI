# Omega VI

<img src="crates/victory-gpu/assets/omega.png" alt="Omega VI logo" width="120" align="right">

**Omega VI runs the Xbox Series build of the game natively on a Windows PC.** It
ports the title's renderer to Direct3D 12 instead of emulating the console:
shaders are translated ahead of time, ray tracing runs on the card's own DXR
hardware, and DLSS (DLAA, Ray Reconstruction, Frame Generation) is built in.
One launcher builds, updates, checks and starts everything.

**This repository contains no game files, code or assets.** You need your own
copy of the game. It is not affiliated with or endorsed by the game's developer
or publisher.

## Progress

<img src="docs/images/omega-progress.svg" alt="Omega VI progress card: overall score, stages reached and the measured frame rate, fidelity, memory, shader and stability scores" width="100%">

Measured on @NitricAcidDev's PC: AMD Ryzen 5 9600X (6 cores, 12 threads), 31 GB DDR5-6000
(two sticks), GeForce RTX 5060 Ti 16 GB, with the profile Omega aims at: **Series X,
native 1080p, hardware ray tracing on, DLAA plus Ray Reconstruction**, in warmed
story gameplay. Frame rates are base FPS with Frame Generation off. The open
problems behind the fidelity score are in [current issues](docs/current-issues.md)
and the runs behind the numbers in the [performance report](docs/performance-nvidia.md).

### How the scores are calculated

Every part scores 0–100. The big number is their weighted average, and a part
with no measurement yet (shown as *not measured yet*) is left out and the other
weights are scaled up. The label under it is the furthest stage reached in order.

| Part | Weight | Score | Now |
|---|---:|---|---|
| Stages | 15 | Share of the five stages reached: Exe runs, First frame, Main menu, In the world, Playable | 5 of 5: 100 |
| Frame rate | 30 | Middle of the measured base FPS range ÷ the 30 FPS target (33.3 ms), at most 100 | 15–19 FPS: 17 ÷ 30 = 57 |
| 1% lows | 10 | Middle of the 1% low range ÷ 30 FPS | 12–15 FPS: 45 |
| Graphical fidelity | 20 | 100, minus 10 for each target feature that is off (Series X profile, native 1080p, hardware RT, DLAA, Ray Reconstruction) and 5, 3 or 1 for each open high, medium or low visual issue | All on; foliage flicker (5), foliage RT shadows vanishing for a frame (3), wrong-coloured objects that fix themselves (3): 89 |
| Memory use | 10 | Average of 16 GB ÷ peak game RAM (half of the PC's memory left to Windows) and 12 GB ÷ peak VRAM; VRAM scores 0 above the 14.5 GB budget | 28 GB RAM: 57, 13.5 GB VRAM: 89, so 73 |
| Shader readiness | 5 | Shader containers that translate ÷ all containers | 25,785 of 25,985: 99 (of the 200 left, 195 are unused geometry shaders and 2 matter) |
| Draws when warm | 5 | 100 minus one per draw dropped in a warmed run | 0 dropped: 100 |
| Stability | 5 | 100 ÷ (1 + crashes an hour) over logged play time | Not measured yet |

Overall today: **75.3 %**. The card's *Frame budget* bar is the frame rate score
shown as frame time (58.8 ms against 33.3 ms).

To update the card, edit [`docs/progress.json`](docs/progress.json) and run:

```powershell
.\scripts\New-OmegaProgressCard.ps1
```

It rewrites [`docs/images/omega-progress.svg`](docs/images/omega-progress.svg)
and prints each score. Commit both files together.

## Quick start

Omega VI targets NVIDIA GeForce RTX 50 Series. The RTX 5060 Ti 16 GB is the local Windows test card. To build, install Git, Rust via rustup, Visual Studio Build Tools with **Desktop development with C++** and a Windows SDK, and the .NET 10 SDK. Run these commands in PowerShell:

```powershell
git clone --branch Main https://github.com/NitricAcidDev/Omega-VI.git Omega
Set-Location Omega
.\Build-Victory.ps1
Start-Process '.\Omega VI Launcher.lnk'
```

In Omega VI Launcher, browse to your own complete Xbox game folder on **Home**, pick a picture preset and select **Launch**. The default profile is Series S at 1080p with ray tracing off. F3 toggles the performance overlay in a diagnostics build. F11 toggles borderless fullscreen.

**Requirements:** Windows x64, an AVX2 CPU, and a Direct3D 12 GPU with shader model 6.6 and mesh shader support.

## The goal

**A stable 30 base FPS (33.3 ms a frame) at native 1080p with the Series X
profile, hardware ray tracing on and DLAA plus Ray Reconstruction**, measured with
Frame Generation off on an RTX 5060 Ti 16 GB. Today that profile runs at 15–19
base FPS with 1% lows of 12–15 FPS. Reported story gameplay elsewhere: **15–25 FPS**
on the RTX 5060 Ti depending on the scene and profile, and **20–25 FPS** on an RTX 5080
with a Ryzen 7 9800X3D.

The way there is **porting, not emulating**: patching the title's renderer so it
behaves the way a PC renderer does, rather than having the layer watch and copy
the console's shared memory every frame. Shaders are translated ahead of time
into a versioned store that is kept between builds. The picture comes with the
frame rate: foliage that flickers for a frame and objects that briefly show the
wrong colour are next in line.

## Omega VI Launcher

### Updates and repair

Omega VI Launcher shows its version (`v` and the number of commits) on **Home**, and the commit, its date and when the copy was last updated on **System** and **About**. At start the launcher checks the checkout's branch on GitHub; when there are new commits, select **Update available** on **Home** (or **Update now** on **System**). With the game closed it pulls the commits, rebuilds and reinstalls the Darner runner and the launcher, and opens the launcher again. If files of the checkout have local changes, it asks whether to overwrite them; they are kept in a git stash first (`git stash list`). **Verify files** checks git's objects, local changes, the installed Darner runner, the launcher and waiting commits, and offers a repair: the same update with local changes overwritten, which rebuilds and reinstalls everything. The update window shows each step, the overall progress, the time taken and the build log as it runs, and opens the new launcher when it is done. After a failure it keeps the message and the log open and offers **Retry**, or **Open the launcher** to go back to the launcher as it was. If the shaders changed, the first start prepares them again.

### Pages

Omega VI Launcher is a .NET window whose page is drawn by Windows' own WebView2 runtime (built into Windows 11; Windows 10 gets it with Edge). If WebView2 is missing or does not start, the classic window opens instead (when the page itself fails to start, the reason goes to `web-startup.log` in `%LOCALAPPDATA%\Omega\launcher`); `"Omega Launcher.exe" --classic` and **About → Open the classic launcher** open it on purpose. It has a side rail with **Home**, **Settings**, **Mods**, **System** and **About**.

- **Home** has the picture presets (after the Whiplash launcher's list: 1440p → 4K, 960p → 1440p, 1080p → 1440p, 720p → 1080p, 540p → 1080p, and 1080p, 1440p and 4K native; each sets the console, the Series X picture and the DLSS mode), quick settings and **Launch**.
- **Settings** lists every setting, with search, grouped as display and upscaling, keyboard and mouse, lighting and materials, performance, runner and launch, and folders; a dot marks a setting changed from its default, and its arrow sets it back.
- **System** checks Windows, AVX2, memory and the page file, the graphics card and its driver, the Visual C++ runtime, the .NET 10 SDK, Rust and Git (which updates need), the game files, the runners, the DLSS files, the ScriptHook VI trainer, free space for the shader cache and running anti-cheat games. Each line shows a mark and a detail, and a fix where one is possible (**Install** downloads Microsoft's Visual C++ runtime, **Download** runs the Darner runner's `get-dlss`, others open the right settings or download page). The **Home** card sums up the check, the rail shows a count when something must be fixed, **Copy system report** puts the results on the clipboard for a bug report, and **Folders** open the logs, data, cache, settings file, game and checkout folders.

The launcher saves each setting as you change it, in `%LOCALAPPDATA%\Omega\launcher\settings.json` and in the runner's `victory-settings.txt` (the F1 menu's file, under `VICTORY_HOME` when set). Changes in the in-game NVIDIA F1 menu appear in the open launcher within a second, and the changed line flashes. Launcher edits apply on the next launch. The F1 menu marks settings that apply immediately in game.

### Anti-cheat warning

Omega VI Launcher warns before it starts the game or prepares shaders while a game or service with kernel anti-cheat is running (Fortnite, Easy Anti-Cheat, BattlEye, Riot Vanguard, FACEIT and others): the runner maps and patches a game executable and feeds it input, which such anti-cheat can take for a cheat tool, and Fortnite removed a player from matches with "Easy Anti-Cheat error: Forbidden Tool" while the runner was open. Close that game first.

### Shaders

In Omega VI Launcher, select **Settings → Prepare shaders** to translate shaders
and warm known pipelines for the selected profile and cache. The button
becomes **Cancel** while it runs. The Shaders card shows
live shader counts and pipeline progress. `shader-stdout.log` and
`shader-stderr.log` under **Open logs** update as each line arrives.

For NVIDIA shader precompilation with the selected launch profile, add `-PreloadShaders` to the `play.ps1 -Nvidia` command (see [the classic NVIDIA runner](#the-classic-nvidia-runner-comparisons-only)). It uses the NVIDIA runner and its cache, then starts the game. The **Preload Shaders** action in F1 uses the same NVIDIA preloader.

### Settings worth knowing

**Restart once after a new runner build** (on **Home**, on by default) lets the NVIDIA runner do its one-time warm-up: the first start of a new `victory.exe` restarts by itself 10 seconds after it loads into the world, because a new build's first run otherwise stays at about 14 FPS. The runner keeps a mark per build, so later starts are not restarted. The runner only arms the warm-up with DLSS Frame Generation on; with it off, close the game and launch again if a new build stays near 14 FPS. PowerShell users can pass `-WarmupRestart` to `play.ps1 -Nvidia`.

**Shadow boost** is off by default. Turn it on to lift the darkest areas of the diffuse lighting with ray tracing off. **Original graphics** bypasses the lighting and reflection corrections. **Low-memory mode** uses smaller buffer-copy windows.

**Unified tuning** under **Settings → Performance** lets the NVIDIA runner use up to 1 GiB of Resizable BAR upload memory and six draw-recording workers. The launcher enables it by default when Low-memory mode is off. PowerShell users can pass `-UnifiedTuning` to `play.ps1`. To try whole-program optimization, add `-OptimizedBuild` to `Build-OmegaNvidia.ps1`. This build takes longer. See the [comparison notes](docs/performance-nvidia.md).

**Water Light** is under **Settings → Lighting and materials** and in F1. The launcher defaults to **Both Passes**. Switch to **Off** if you see dark or green water tiles. **Transmission Only** keeps base water shading without tiled local lighting. Apply the change on the next start. [NVIDIA settings reference](docs/nvidia-settings.md)

**Water Wave64** is on by default in the NVIDIA runner. A daylight gameplay check on the RTX 5060 Ti found that the water looked better with it enabled. Turn it off in the NVIDIA **F1** menu and restart to compare. The built-in runner exposes its own opt-in checkbox on Home. PowerShell users can pass `-WaterWave64` to `play.ps1`. The setting uses paired-wave translation for three non-tiled water shaders on 32-lane GPUs. **Water Light** still controls the tiled passes separately.

With the NVIDIA runner set to **15 FPS**, light frames such as menus and intro videos target **30 FPS**. The runner uses draw count to distinguish those frames from 3D gameplay, so menus that keep drawing the world may still follow the gameplay cap. Video playback keeps its source cadence.

For a fresh NVIDIA launch, Omega VI Launcher applies the console, ray tracing, graphics, low-memory and diagnostics choices. Game default uses 30 FPS. Original graphics uses the game's upscaler and lighting. F1 still saves its settings and can restart the game when requested. The launcher skips the automatic first-run restart and gives streamed textures more time to catch up when the queue is large. Series X defaults to 1440p in the NVIDIA runner. [RTX 5060 Ti performance report](docs/performance-nvidia.md)

## Runners

### Darner (the bundled runner)

[Darner](https://git.gtahub.st/TrustNo1/Darner) (GPL-3.0) is the NVIDIA runner's upstream continued under a new name; its December releases measured about 15-18 % more FPS than the code our classic runner is pinned to. `Build-OmegaDarner.ps1` builds its release v2026.12.04.01 (vendored in `third_party\darner`) with Omega's `scripts\darner-*.patch` files and installs it in `%LOCALAPPDATA%\Omega\darner-runner\omega-v1`. `Build-Victory.ps1` runs it, so Darner is part of the base package. It is the default and the launcher's only runner. The classic NVIDIA runner is no longer offered in the launcher; `play.ps1 -Runner classic` still starts an installed one for comparisons. The runner window and executable show the Omega icon (`omega-icon.png` beside `darner.exe`; `--set DARNER_ICON=game` shows the title's own logo). Use F11 to switch between windowed and borderless fullscreen on all runners. Darner keeps its own folder, `%LOCALAPPDATA%\Omega\darner` (settings file `darner-settings.txt`, shader cache, logs), but it plays the same saves as the classic runner, in `%LOCALAPPDATA%\Omega\data` (nothing is copied; before its first start the saves are backed up to `%LOCALAPPDATA%\Omega\save-backups`). It never moves `%LOCALAPPDATA%\Omega`. Its F1 menu holds its picture settings; the launcher passes the console, DLSS mode, frame generation and frame limit.

```powershell
.\scripts\Build-OmegaDarner.ps1
.\scripts\play.ps1 -Exe 'D:\Games\MyDump\game_scarlett_master.exe' -Console series-s -Dlss quality
```

### The classic NVIDIA runner (comparisons only)

Enable the NVIDIA runner on **Home** and open **Settings** to configure the frame limit, DLSS, Frame Generation, lighting, and performance options. Audio tracing is under **Settings → Runner and launch**. Enable **Show the PowerShell window** there to watch live launch output. The NVIDIA runner still writes its session log under `%LOCALAPPDATA%\Omega\logs`. **F1** opens its graphics menu in game. Press **F11** to toggle borderless fullscreen immediately, or change **Fullscreen (F11)** in the F1 menu. Use **Save** in the menu to keep the setting for the next launch.

The optional NVIDIA build requires an existing local Git checkout of the pinned runner revision. The build uses the checkout in `%LOCALAPPDATA%\Omega\nvidia-source-8fc22547` by default. Pass `-SourceDir` if your checkout is elsewhere. With the source in place, build the runner and install Streamline once:

```powershell
.\scripts\Build-OmegaNvidia.ps1
& "$env:LOCALAPPDATA\Omega\nvidia-runner\omega-options-v1\victory.exe" get-dlss
```

Reopen Omega VI Launcher, turn on **Use the NVIDIA runner**, and select **Launch**. You can also launch it directly with the command below.

```powershell
.\scripts\play.ps1 -Exe 'D:\Games\MyDump\game_scarlett_master.exe' -Console series-s -Nvidia -Dlss quality -FrameGeneration 0
```

## Controls

### Keyboard and mouse

The keyboard follows Grand Theft Auto V's PC keys, as in [mandy](https://github.com/ProjectLeonida/mandy) (Leonida), whose layout and mouse look this is adapted from. On foot: W A S D move, Space jumps, Left Shift runs, Left Ctrl crouches, F enters a vehicle, E interacts, R reloads, Q takes cover, Tab opens the weapon wheel, C looks behind, M opens the map, Esc or P pauses, the arrows work the phone, the left mouse button shoots and the right one aims. In a vehicle: W accelerates, S brakes and reverses, Space is the handbrake, E is the horn, F leaves, Q opens the radio, X or H is B, the left mouse button shoots from the vehicle, and Left Shift, Left Ctrl and Num 8/5/4/6 lean a bike or fly an aircraft. The runner reads whether the player is in a vehicle from the game; if it cannot, **Caps Lock** switches between the on-foot and driving keys. A key held while the keys switch does nothing until you press it again. Set **Key layout** to **Classic** (F1 or the **NVIDIA** tab, next start) for the old layout.

**Mouse look** is off by default. Turn it on in **F1** (applies at once) or on the **NVIDIA** tab. Then click in the game window: the window holds the mouse and moving it turns the camera. Esc, F1 or switching to another window gives the mouse back. **Mouse look speed** and **Mouse look invert Y** sit beside it.

## Mods: ScriptHook VI trainer

Install CMake 3.24 or newer and the Visual Studio C++ build tools with MASM. Build the NVIDIA runner and install the trainer beside your Xbox game executable:

```powershell
.\scripts\Build-OmegaNvidia.ps1 -TrainerGameDirectory '<Xbox game folder>'
```

With the game closed, use **Mods → Install / update ScriptHook VI** to install or refresh the supported version in the selected game folder. The button uses the same pinned source as the build script and requires CMake and the Visual Studio C++ build tools.

The trainer starts with **Status line** off. To show the position, heading, and speed again, enable it in the trainer's **Settings** menu.

The build installs the pinned ScriptHook VI revision when the trainer files are missing. In Omega VI Launcher, turn on **Use the NVIDIA runner** on **Home**, then **Enable the trainer** on **Mods**. In offline story gameplay, press **F4** to open the trainer. Use the arrow keys to navigate, Enter to select and Backspace to go back. In **F1**, set **Game Keyboard** to Off to stop the runner from sending keyboard input to the game and its emulated controller. This applies live. ScriptHook VI has its own keyboard handler. The trainer targets Xbox build 1.0.2.1. [ScriptHook VI](https://github.com/modpapi/scripthook-vi)

## Build and command line

### Build options

`Build-Victory.ps1` builds and installs the Darner runner (`scripts\Build-OmegaDarner.ps1`, above) and builds the launcher in `target\omega-launcher`. Darner is the only runner the launcher starts. `-Diagnostics` and `-Victory` also build this checkout's own `victory.exe` in `target\diag` or `target\release` for `play.ps1 -Runner victory`. To put the shortcut in an existing Omega folder, add `-ShortcutDirectory 'E:\Omega'`.

### Launch from PowerShell

```powershell
.\scripts\play.ps1 -Exe 'D:\Games\MyDump\game_scarlett_master.exe' -Console series-s -Build diag -PerformanceLog
```

Use `-Build release` if you built without `-Diagnostics`. Use `-Safe` to try the more conservative submission settings, or `-RayTracing` to test experimental ray-traced indirect light. `-Console series-x` selects the higher-resolution profile.

Before the first run, ahead of time (both can be stopped and go on later):

```powershell
.\target\diag\victory.exe shaders 'D:\Games\MyDump\shaders.rpf' 'D:\Games\MyDump\game_scarlett_master.exe'
.\target\diag\victory.exe warm --used
```

Commands, debugging switches and upstream's own description:
[docs/README-fxceless.md](docs/README-fxceless.md). Every `VICTORY_...` switch is
described in a comment where it is read.

### Migrate an existing installation

Close Victory normally and run the migrator from this checkout. Use the old Victory folder that contains `data`.

```powershell
.\scripts\Migrate-VictoryStorage.ps1 -LegacyRoot 'E:\Victory'
```

The migrator copies missing files into `%LOCALAPPDATA%\Omega\data` and `%LOCALAPPDATA%\Omega\cache`, merges the early pipeline list, and keeps the old folders as a backup. It uses the old `cache\cache-coolfox` directory when present and the old `cache` directory otherwise. The launcher also runs it when the shortcut opens from a recognized legacy root. PowerShell users can pass `-LegacyRoot` to `play.ps1`. Explicit storage directories take precedence for the default Omega runner. The NVIDIA runner uses its own compiled cache and the same saves.

## What is different here

In short; the reasons and the measurements are in [docs/findings.md](docs/findings.md).

- **List calls are written down, not carried out, on the title's threads**
  (`VICTORY_THIN`): eight threads of ours translate them.
- **Submissions are prepared by a thread of ours and joined**
  (`VICTORY_ASYNC_SUBMIT`, `VICTORY_JOIN_PARTS`), with what can be spread over
  threads spread: refreshes, compares (AVX2), descriptor records, landings.
- **What shaders wrote comes back beside the write guards**, by the dwords that
  changed, on a thread of its own (`VICTORY_RELAY`, `VICTORY_LAND`).
- **Buffer fills that need bytes still on the card are done on the card**
  (`VICTORY_CARD_STEPS`) instead of waiting for it.
- **The title's writes are caught more cheaply**: one view opened at a fault,
  blocks that rest, places in the title's code that look before they write.
- **Textures go up on a copy queue of their own** and a slot shows one only after
  its upload ran, which also ended a device loss that came every 15 minutes or so.
- **Boats float**: textures that shaders write and the title's CPU reads go back
  to title memory (from fxceless and Geckomacabre, on by default here).
- **Frame record and replay** with per-pass times and shader variants compared
  turn by turn ([docs/replay.md](docs/replay.md)).

### Renderer patches (off by default while they are tested)

| Switch | What it does |
|---|---|
| `VICTORY_PORT_CONSTANTS=1` | The title's 174 MB constants heap is read by the card where the title writes it: no uploads, no fills |
| `VICTORY_PORT_DESCRIPTORS=1` | The title's descriptor-table stores are patched (byte-checked) to report the slots they write, instead of a scan of ~600,000 slots a frame |

### Upstream AMD benchmark (2026-11-26)

Tested on one machine only: Windows 11, Intel i9-12900K, 64 GB RAM, Radeon
RX 7900 XTX, the Series X profile, ray tracing off.

| | |
|---|---|
| City street, renderer patches 1+2 on | about 53 ms a frame (about 19 fps) |
| Same scene before the patches | 57-75 ms (13-17 fps) |
| Shaders the title uses that translate | all of them (25,790 of 25,985; the rest are unused geometry shaders) |
| Memory | about 35 GB of private memory: **64 GB of RAM recommended** for now |

It started at 280 ms a frame in the same scenes three days earlier.

Phone calls and TV audio worked in a recent player test. Other audio situations may still need testing.

What was known to be wrong at the time of that benchmark (the current list is [docs/current-issues.md](docs/current-issues.md)):

- Trees, signs and far objects flicker in the distance in some places.
- Lighting is too bright or too dark after walking indoors, until the title has
  run for a while; rooms with little direct light are too dark without `-RayTracing`.
- Textures of what just came into view appear late while the title streams.
- The first run of a new build stutters while the driver makes pipelines
  (`victory warm` makes them ahead).
- Recording a frame in the world makes the title's own watchdog end it.

## Credits

**Codex** and **Claude Code** assisted with Omega development, testing and documentation. [Codex](https://openai.com/codex/) · [Claude Code](https://claude.com/claude-code)

## License

GPL-3.0-or-later, See [LICENSE](LICENSE); the one file that is not
covered is named in [docs/asset-policy.md](docs/asset-policy.md).
