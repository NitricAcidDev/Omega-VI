# Omega VI

<img src="crates/victory-gpu/assets/omega.png" alt="Omega VI logo" width="160">

## Run Omega VI on Windows

Omega VI targets NVIDIA GeForce RTX 50 Series. The RTX 5060 Ti 16 GB is the local Windows test card. To build, install Git, Rust via rustup, Visual Studio Build Tools with **Desktop development with C++** and a Windows SDK, and the .NET 10 SDK. Run these commands in PowerShell:

```powershell
git clone --branch Main https://github.com/NitricAcidDev/Omega-VI.git Omega
Set-Location Omega
.\Build-Victory.ps1 -Diagnostics
Start-Process '.\Omega VI Launcher.lnk'
```

In Omega VI Launcher, browse to your own complete Xbox game folder and select **Launch game**. The default profile is Series S at 1080p with ray tracing off. F3 toggles the performance overlay in a diagnostics build. Alt+Enter toggles borderless fullscreen. Windows x64, an AVX2 CPU, and a Direct3D 12 GPU with shader model 6.6 and mesh shader support are required.

The tag at the bottom left of Omega VI Launcher shows its version (`v` and the number of commits), the commit, its date and when the copy was last updated. At start the launcher checks the checkout's branch on GitHub; when there are new commits, select **Update available … update now** at the bottom right. With the game closed it pulls the commits, rebuilds the game runner and the launcher (and the diagnostics build and the NVIDIA runner when they are installed), and opens the launcher again. If files of the checkout have local changes, it asks whether to overwrite them; they are kept in a git stash first (`git stash list`). **Verify files** checks git's objects, local changes, the built game runner, launcher and NVIDIA runner and waiting commits, and offers a repair: the same update with local changes overwritten (NVIDIA source changes are backed up beside the files), which rebuilds and reinstalls everything. A failed step leaves its message in the update window and reopens the launcher as it was. If the shaders changed, the first start prepares them again.

Omega VI Launcher has a side rail with **Home**, **NVIDIA**, **Mods**, **System** and **About**. **System** checks Windows, AVX2, memory and the page file, the graphics card and its driver, the Visual C++ runtime, the .NET 10 SDK, Rust and Git (which updates need), the game files, the runners, the DLSS files, the ScriptHook VI trainer, free space for the shader cache and running anti-cheat games. Each line shows a mark and a detail, and a fix where one is possible (**Install** downloads Microsoft's Visual C++ runtime, **Download** runs the NVIDIA runner's `get-dlss`, others open the right settings or download page). The **Home** card sums up the check, the rail shows a count when something must be fixed, **Copy system report** puts the results on the clipboard for a bug report, and **Helpers** open the logs, data, cache, game and checkout folders.

**Restart once after a new runner build** (on **Home**, on by default) lets the NVIDIA runner do its one-time warm-up: the first start of a new `victory.exe` restarts by itself 10 seconds after it loads into the world, because a new build's first run otherwise stays at about 14 FPS. The runner keeps a mark per build, so later starts are not restarted. The runner only arms the warm-up with DLSS Frame Generation on; with it off, close the game and launch again if a new build stays near 14 FPS. PowerShell users can pass `-WarmupRestart` to `play.ps1 -Nvidia`.

Omega VI Launcher warns before it starts the game or prepares shaders while a game or service with kernel anti-cheat is running (Fortnite, Easy Anti-Cheat, BattlEye, Riot Vanguard, FACEIT and others): the runner maps and patches a game executable and feeds it input, which such anti-cheat can take for a cheat tool, and Fortnite removed a player from matches with "Easy Anti-Cheat error: Forbidden Tool" while the runner was open. Close that game first.

The launcher saves your settings when you launch or close it. Changes in the in-game NVIDIA F1 menu appear in the open launcher within a second. Launcher edits apply on the next launch. The F1 menu marks settings that apply immediately in game.

`Build-Victory.ps1 -Diagnostics` builds the game in `target\diag` and the launcher in `target\omega-launcher`. Omit `-Diagnostics` for a release build. To put the shortcut in an existing Omega folder, add `-ShortcutDirectory 'E:\Omega'`.

**Shadow boost** is off by default. Turn it on to lift the darkest areas of the diffuse lighting with ray tracing off. **Original graphics** bypasses the lighting and reflection corrections. **Low-memory mode** uses smaller buffer-copy windows.

### Migrate an existing installation

Close Victory normally and run the migrator from this checkout. Use the old Victory folder that contains `data`.

```powershell
.\scripts\Migrate-VictoryStorage.ps1 -LegacyRoot 'E:\Victory'
```

The migrator copies missing files into `%LOCALAPPDATA%\victory\data` and `%LOCALAPPDATA%\victory\cache`, merges the early pipeline list, and keeps the old folders as a backup. It uses the old `cache\cache-coolfox` directory when present and the old `cache` directory otherwise. The launcher also runs it when the shortcut opens from a recognized legacy root. PowerShell users can pass `-LegacyRoot` to `play.ps1`. Explicit storage directories take precedence for the default Omega runner. The NVIDIA runner uses its own compiled cache and the same saves.

### NVIDIA fork features and Omega support

Enable the NVIDIA runner on **Home** and open the **NVIDIA** tab to configure the frame limit, DLSS, Frame Generation, lighting, and performance options. Audio tracing is on **Home**. Enable **Show PowerShell window** on **Home** to watch live launch output. The NVIDIA runner still writes its session log under `%LOCALAPPDATA%\victory\logs`. **F1** opens its graphics menu in game. Press **F11** to toggle borderless fullscreen immediately, or change **Fullscreen (F11)** in the F1 menu. Use **Save** in the menu to keep the setting for the next launch.

With the NVIDIA runner set to **15 FPS**, light frames such as menus and intro videos target **30 FPS**. The runner uses draw count to distinguish those frames from 3D gameplay, so menus that keep drawing the world may still follow the gameplay cap. Video playback keeps its source cadence.

The optional NVIDIA build requires an existing local Git checkout of the pinned runner revision. The build uses the checkout in `%LOCALAPPDATA%\victory\nvidia-source-8fc22547` by default. Pass `-SourceDir` if your checkout is elsewhere. With the source in place, build the runner and install Streamline once:

```powershell
.\scripts\Build-OmegaNvidia.ps1
& "$env:LOCALAPPDATA\victory\nvidia-runner\omega-options-v1\victory.exe" get-dlss
```

Reopen Omega VI Launcher, check **Use NVIDIA runner**, and select **Launch game**. You can also launch it directly with the command below.

```powershell
.\scripts\play.ps1 -Exe 'D:\Games\MyDump\game_scarlett_master.exe' -Console series-s -Nvidia -Dlss quality -FrameGeneration 0
```

For a fresh NVIDIA launch, Omega VI Launcher applies the console, ray tracing, graphics, low-memory and diagnostics choices. Game default uses 30 FPS. Original graphics uses the game's upscaler and lighting. F1 still saves its settings and can restart the game when requested. The launcher skips the automatic first-run restart and gives streamed textures more time to catch up when the queue is large. Series X defaults to 1440p in the NVIDIA runner. [RTX 5060 Ti performance report](docs/performance-nvidia.md)

In Omega VI Launcher, select **NVIDIA → Prepare shaders** to translate shaders
and warm known pipelines for the selected profile and cache. The button
becomes **Cancel shader preparation** while it runs. The NVIDIA tab shows
live shader counts and pipeline progress. `shader-stdout.log` and
`shader-stderr.log` under **Open logs** update as each line arrives.

For NVIDIA shader precompilation with the selected launch profile, add `-PreloadShaders` to the command above. It uses the NVIDIA runner and its cache, then starts the game. The **Preload Shaders** action in F1 uses the same NVIDIA preloader.

**Unified tuning** in the NVIDIA tab lets the NVIDIA runner use up to 1 GiB of Resizable BAR upload memory and six draw-recording workers. The launcher enables it by default when Low-memory mode is off. PowerShell users can pass `-UnifiedTuning` to `play.ps1`. To try whole-program optimization, add `-OptimizedBuild` to `Build-OmegaNvidia.ps1`. This build takes longer. See the [comparison notes](docs/performance-nvidia.md).

**Water Light** is on the **NVIDIA** tab and in F1. The launcher defaults to **Both Passes**. Switch to **Off** if you see dark or green water tiles. **Transmission Only** keeps base water shading without tiled local lighting. Apply the change on the next start. [NVIDIA settings reference](docs/nvidia-settings.md)

**Water Wave64** is on by default in the NVIDIA runner. A daylight gameplay check on the RTX 5060 Ti found that the water looked better with it enabled. Turn it off in the NVIDIA **F1** menu and restart to compare. The built-in runner exposes its own opt-in checkbox on Home. PowerShell users can pass `-WaterWave64` to `play.ps1`. The setting uses paired-wave translation for three non-tiled water shaders on 32-lane GPUs. **Water Light** still controls the tiled passes separately.

### ScriptHook VI trainer

Install CMake 3.24 or newer and the Visual Studio C++ build tools with MASM. Build the NVIDIA runner and install the trainer beside your Xbox game executable:

```powershell
.\scripts\Build-OmegaNvidia.ps1 -TrainerGameDirectory '<Xbox game folder>'
```

With the game closed, use **Mods → Install / update ScriptHook VI** to install or refresh the supported version in the selected game folder. The button uses the same pinned source as the build script and requires CMake and the Visual Studio C++ build tools.

The trainer starts with **Status line** off. To show the position, heading, and speed again, enable it in the trainer's **Settings** menu.

The build installs the pinned ScriptHook VI revision when the trainer files are missing. In Omega VI Launcher, select **Use NVIDIA runner** on **Home**, then **Enable trainer** on **Mods**. In offline story gameplay, press **F4** to open the trainer. Use the arrow keys to navigate, Enter to select and Backspace to go back. In **F1**, set **Game Keyboard** to Off to stop the runner from sending keyboard input to the game and its emulated controller. This applies live. ScriptHook VI has its own keyboard handler. The trainer targets Xbox build 1.0.2.1. [ScriptHook VI](https://github.com/modpapi/scripthook-vi)

A fork of [VIctory](https://github.com/Marvisak/VIctory), a compatibility layer
that runs an Xbox Series title natively on Windows from files the user supplies.

## The goal

**RTX 5060 Ti 16 GB:** Reported story gameplay ranges from **15–25 FPS** depending on the scene. [Performance report](docs/performance-nvidia.md)

**RTX 5080 + Ryzen 7 9800X3D:** Reported story gameplay ranges from **20–25 FPS**.

**The first milestone is a stable 15 FPS at 1080p in story on NVIDIA GeForce RTX 50 Series, with console-like rendering.** The longer-term target is 30 FPS. Ray tracing is experimental. A warmed Series X ray-tracing run on the RTX 5060 Ti measured 2.3 FPS median indoors.

The way there is **porting, not emulating**: patching the title's renderer so it
behaves the way a PC renderer does, rather than having the layer watch and copy
the console's shared memory every frame. Shaders are translated ahead of time
into a versioned store that is kept between builds. Ray tracing stays optional
and off by default. The picture comes after the frame rate: texture pop-in and
lighting that is too bright or too dark when walking indoors are next in line.

**This repository contains no game files, code or assets.** You need your own
copy of the game. It is not affiliated with or endorsed by the game's developer
or publisher.

## Upstream AMD benchmark (2026-11-26)

Tested on one machine only: Windows 11, Intel i9-12900K, 64 GB RAM, Radeon
RX 7900 XTX, the Series X profile, ray tracing off.

| | |
|---|---|
| City street, renderer patches 1+2 on | about 53 ms a frame (about 19 fps) |
| Same scene before the patches | 57-75 ms (13-17 fps) |
| Shaders the title uses that translate | all of them (25,790 of 25,985; the rest are unused geometry shaders) |
| Memory | about 35 GB of private memory: **64 GB of RAM recommended** for now |

It started at 280 ms a frame in the same scenes three days earlier.

### Renderer patches (off by default while they are tested)

| Switch | What it does |
|---|---|
| `VICTORY_PORT_CONSTANTS=1` | The title's 174 MB constants heap is read by the card where the title writes it: no uploads, no fills |
| `VICTORY_PORT_DESCRIPTORS=1` | The title's descriptor-table stores are patched (byte-checked) to report the slots they write, instead of a scan of ~600,000 slots a frame |

Phone calls and TV audio worked in a recent player test. Other audio situations may still need testing.

What is known to be wrong:

- Trees, signs and far objects flicker in the distance in some places.
- Lighting is too bright or too dark after walking indoors, until the title has
  run for a while; rooms with little direct light are too dark without `-RayTracing`.
- Textures of what just came into view appear late while the title streams.
- The first run of a new build stutters while the driver makes pipelines
  (`victory warm` makes them ahead).
- Recording a frame in the world makes the title's own watchdog end it.

## Launch from PowerShell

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

## Credits

This is a tree of other people's work with more on top. The history is kept, and
commits taken from elsewhere name the commit and its author.

- **[VIctory](https://github.com/Marvisak/VIctory)** by Marvisak and its
  contributors: the loader, the runtime services, the Direct3D 12 back end and
  the shader recompiler.
- **[fxceless/victory-fork](https://github.com/fxceless/victory-fork)**: the fork
  this one started from, and the people whose pull requests it carries.
- **[DexNom/VIctory](https://github.com/DexNom/VIctory)**: ray tracing fixes,
  cube gradients, sparse textures.
- **[Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD)**:
  the ambient light idea, pipeline workers, and work by romainhedouin.
- **[FQY55kai/ZJOU-VICTORY](https://github.com/FQY55kai/ZJOU-VICTORY)**.
- **[myokex/victory-amd](https://github.com/myokex/victory-amd)**: the guard over
  every view of a page (with Spexivus, joroyt and tightfall), and Joshua Odom's
  reads into title memory.
- **Geckomacabre** and **cxy0072019-sketch**: the texture read-back.
- **Foxhound** by readmet3xt-lab and its contributors supplied the NVIDIA
  base used by Omega and the upstream fixes reviewed for texture streaming,
  memory residency, frame pacing, Series X output and probe lighting.
  [Foxhound project](https://github.com/readmet3xt-lab/foxhound) · [Release notes](https://github.com/readmet3xt-lab/foxhound/releases)
- **Yve** contributed the audio DSP convolution port, **shawn** the frame-time
  logging, and **Dastano** the texture-pass cap and earlier worker wake-up.
  **Ahyildiz** contributed the violet probe-light correction, **edsuuu** the
  synchronous material-bake path reported by **MrEjecutor**, and **JokerAttack**
  the Wave32 underwater transmission fix.
  [Foxhound changelog](https://github.com/readmet3xt-lab/foxhound/releases)
- **[Keel62155/VIctoryUnified](https://github.com/Keel62155/VIctoryUnified)**
  published the Resizable BAR and worker-count tuning results and tested the
  whole-program build. Its notes also identified fxceless's pipeline panic
  recovery from pull request #1353.
- **[modpapi/ScriptHook VI](https://github.com/modpapi/scripthook-vi)** supplied
  the hosted startup interface and optional offline story trainer.
- **[NVIDIA Streamline](https://github.com/NVIDIA-RTX/Streamline)** provides the
  NVIDIA runner's DLSS and Frame Generation integration.
- **[AMD FidelityFX SDK](https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK)**
  supplies the optional FSR 3 Frame Generation path in the NVIDIA runner.
- **[dashdogy/MFG Unlocker](https://github.com/dashdogy/MFG-Unlocker)** is the
  third-party mod offered by the NVIDIA runner's optional MFG Unlocker setting.
- **[XCL](https://github.com/ivall/xcl)** (GPL-2.0-only) was read for how the same
  title behaves under another layer; no code of it is here.
- **[Leila](https://github.com/tshadofr/Leila)** by tshado (GPL-3.0) inspired the
  launcher's side rail, its System check with one-click fixes, the Home status
  card and the restart after a new runner build. They were written for Omega
  after studying Leila v1.0.0; no Leila code is included.
- **Codex** and **Claude Code** assisted with Omega development, testing and documentation. [Codex](https://openai.com/codex/) · [Claude Code](https://claude.com/claude-code)

## License

GPL-3.0-or-later, as VIctory. See [LICENSE](LICENSE); the one file that is not
covered is named in [docs/asset-policy.md](docs/asset-policy.md).
