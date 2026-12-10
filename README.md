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

## Progress

<img src="docs/images/omega-progress.svg" alt="Omega VI base FPS for Series S and Series X with ray tracing on and off" width="100%">

### Test rigs

| Rig | CPU | GPU | Memory | Settings | Result |
| --- | --- | --- | --- | --- | --- |
| **High-end rig** | Ryzen 9 9900X | RTX 5080 | 64 GB DDR5 | DLSS 5, hardware RT on, every setting maxed | **Stable 30 FPS** |
| Original test rig | Ryzen 5 9600X | RTX 5060 Ti 16 GB | — | Varies, see the table below | **15–25 FPS** in story gameplay |

### High-end rig: RTX 5080

On the RTX 5080 with a Ryzen 9 9900X and 64 GB of DDR5, the game holds a **stable
30 FPS** with DLSS 5, hardware ray tracing on and every setting turned up to the
maximum. This is the experience Omega VI is aiming for on every RTX 50 card.

### Original test rig: RTX 5060 Ti, FPS by category

Base FPS (before generated frames) on the original test PC (Ryzen 5 9600X, RTX 5060 Ti 16 GB),
native 1920×1080 output, 6× DLSS Frame Generation, the owner's own settings. Each row is the
median of the gameplay intervals in one of his play logs (intervals with more than 1,500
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
rig, Series X with hardware RT runs at a median of 18.5 base FPS (see the table
above), so the remaining work is bringing mid-range cards up to the same line.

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

**Restart once after a new runner build** (on **Home**, on by default) lets the runner do its one-time warm-up: the first start of a new `omega.exe` restarts by itself 10 seconds after it loads into the world, because a new build's first run otherwise stays at about 14 FPS. The runner keeps a mark per build, so later starts are not restarted.

**Original graphics** bypasses the lighting and reflection corrections. **Water Light** is under **Settings → Lighting and materials** and in F1; switch it to **Off** if you see dark or green water tiles.

The launcher passes the console, DLSS mode, frame generation and frame limit; the F1 menu holds the runner's picture settings and marks the ones that apply at once. [RTX 5060 Ti performance report](docs/performance.md)

## The runner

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

## Mods: ScriptHook VI trainer

With the game closed, use **Mods → Install / update ScriptHook VI** to install or refresh the
supported version in the selected game folder (it needs CMake 3.24 or newer and the Visual
Studio C++ build tools with MASM), then **Enable the trainer** on **Mods**. In offline story
gameplay, press **F4** to open the trainer: the arrow keys navigate, Enter selects and Backspace
goes back. The trainer starts with **Status line** off; turn it on in its **Settings** menu. In
**F1**, set **Game keyboard** to Off to keep the runner's keyboard input away from the trainer;
this applies at once. The trainer targets Xbox build 1.0.2.1.
[ScriptHook VI](https://github.com/modpapi/scripthook-vi)

## Mods: Kerosene mod menu

**Mods → Install Kerosene** adds [Kerosene](https://github.com/ACDevkit/Kerosene) by ACDevkit
(MIT), a story-mode mod menu (vehicles, peds, weapons, wardrobe, teleports, noclip, world and
weather) built on its ViceHook script hook. `scripts/Install-Kerosene.ps1` downloads the pinned
release (0.10.1-alpha, the VIctory/darner zip) from its GitHub page, checks it against the
SHA-256 GitHub publishes, and copies `ViceHook.dll`, `Kerosene.asi` and `Kerosene\` into the
runner's mods folder (`%LOCALAPPDATA%\Omega\darner\mods`); its own `install.bat` is not used.
Press **F6** in offline story mode (controller: RB + d-pad left). **Remove** takes both files
out (its settings wait in `mods-off`), so nothing of it loads and a start costs what it did
before. Kerosene and the ScriptHook VI trainer are separate hooks and have not been tried together.

## Mods: Kerosene Multiplayer

**Mods → Install Kerosene Multiplayer** adds [Kerosene Multiplayer](https://github.com/Satanas1275/Kerosene-multiplayer)
by Satanas1275 (CC BY-NC-SA 4.0), an online free-roam co-op addon for Kerosene: players in one
lobby see each other, ride in each other's cars, and the host's clock, weather, wanted level and
nearby peds and traffic are copied to the others. It is an early build its author has not yet
played. It needs Kerosene (above). `scripts/Install-KeroseneMulti.ps1` downloads the pinned
release (1.1.0) from its GitHub page, checks it against the SHA-256 GitHub publishes and
`Multi.asi` against a pinned hash, and copies `Multi.asi` and `Multi\settings.ini` into the
runner's mods folder, always with `enabled=0`. It goes online only when turned on in
Kerosene (**F6**) → **Addons → Kerosene Multi → Multiplayer**: it then reads the node list at
`online-services.rocknite-studio.com` and keeps a TLS WebSocket to one of the
`node-*.rocknite-studio.com` relays, run by the mod's author, which see your IP address, player
name and in-game state. No account is used, and no Rockstar or console service is contacted (the
game itself stays offline under darner; only this mod DLL uses the PC's network). **F8** toggles
its status line (4 Players Co-op also uses F8) and holding **alt** shows the player list.
**Remove** takes `Multi.asi` out (its settings wait in `mods-off\Multi`), so nothing of it loads
and a start costs what it did before. Not yet tried in game under Omega's runner.

## Mods: First Person

**Mods → Install First Person** adds [First Person Mod](https://github.com/mexht/first-person-mod)
by mexht (MIT), a ViceHook plugin that turns on the game's own hidden first-person camera on foot
and in vehicles. It drops back to third person for food, drink and smoking, the wardrobe and
clothing shops, beds, and drawn melee weapons or guns (sniper scopes and binoculars keep their
first-person view). It needs Kerosene (above), whose `ViceHook.dll` loads it.
`scripts/Install-FirstPerson.ps1` downloads the pinned release (0.1.1) from its GitHub page, checks
it against the SHA-256 GitHub publishes and `first_person.asi` against a pinned hash, and copies the
plugin and a `first_person.ini` into the runner's mods folder. The plugin checks the game build and
the exact code bytes it patches and does nothing if they differ; it has no network or
process-creation imports. **F5** switches views (the mod's own default, F7, is the runner's hard
memory flush, so the installer moves it). **Remove** takes `first_person.asi` out (its settings
wait in `mods-off`), so nothing of it loads and a start costs what it did before. Not yet tried
in game under Omega's runner.

## Mods: 4 Players Co-op

**Mods → Install 4 Players Co-op** adds [4 Players Co-op](https://github.com/vyksav/4PlayersCoop)
by vyksav, story mode for 2 to 4 players on one screen with a shared camera: each friend drives a
clone of the protagonist with their own controller. The project publishes no licence, so Omega
only downloads it from its GitHub page on request. `scripts/Install-4PlayersCoop.ps1` downloads
the pinned release (1.0.0), checks it against the SHA-256 GitHub publishes and the plugin, core
and native table against pinned hashes, and copies `story_probe.asi`, `coop.ini` and the co-op
build of `shvi_core.dll` into the game folder's `shvi` folder (Omega's own core waits in
`shvi\omega-core.dll`). The release's `larp-coop.exe`, a runner of its own, and its scripts are
never copied or run. Installed, a start passes `play.ps1 -Coop`: ScriptHook VI on and
`DARNER_ONE_PAD=0`, so each controller is its own device and the second to fourth controllers
drive their clones, not the protagonist too. Player 1 uses the first controller. Press **F8** in
offline story mode (controller: L3 + R3; RB + d-pad left also opens Kerosene). The number of
players is `clones` in `shvi\coop.ini`. **Remove** takes the plugin out and puts Omega's core
back, so nothing of it loads and a start costs what it did before. While it is installed, update
ScriptHook VI only after removing it; the trainer, if on, loads beside it. Not yet tried in game
under Omega's runner.

## Mods: Meritline achievements

**Mods → Install Meritline** adds [Meritline](https://github.com/iamdopamine/Meritline) by
iamdopamine (MIT code licence; the achievement art is not covered): console-style pop-ups when an
achievement unlocks and a list of the game's 54 achievements with progress and local Gamerscore. Its
published DLL only hooks the game under larp's image name, so `scripts/Install-Meritline.ps1`
downloads the pinned v1.1.0 source, checks every file against a pinned hash, adds darner's name for
the same game build (`darner-image-b99f876b74d4a77f.dll`, same size and import slots), moves its
files to `%LOCALAPPDATA%\Omega\meritline`, moves its open key from Ctrl+Shift+F8 (F8 is the runner's
memory flush and the co-op mods' key) to **Ctrl+Shift+F11**, and builds it with the PC's Rust (no
dependencies, offline) into `darner\mods\Achievements.dll`. It reads the game's own achievement
reports (libHttpClient request bodies) without changing them and has no network code. The Xbox Guide
button also opens it. Remove deletes the DLL; unlocks and its settings (`HKCU\Software\Meritline`)
stay for a later install. Keys pressed in its list also reach the game (its input lock is larp-only).

## Mods: DLSS neural rendering

**Mods → DLSS neural rendering** runs NVIDIA's DLSS neural rendering model on the DLSS
picture, before the game's tone mapping and interface. It needs DLSS on and an RTX 50 card.
Omega never downloads or ships the model: drop your own `nvngx_dlssnr.dll` on the card or use
**Choose file**. Only an unmodified file validly signed by NVIDIA Corporation is accepted, by
the launcher and again by the runner. **Strength** (also F1's **NEURAL RENDERING** row, which
applies at once) blends the model's picture over DLSS's; Off loads nothing. Runner patch 191:
`DARNER_NEURAL` (0 to 1), `DARNER_NEURAL_DLL` (the file), `DARNER_NEURAL_COLOUR` (how much of
the model's own colour is taken; default 0 keeps DLSS's hues, as the model repaints some
materials such as car paint much darker), `DARNER_NEURAL_LIMIT` (the most the model may change a
pixel's brightness, default 25 %) and `DARNER_NEURAL_EXPOSURE` (the brightness shown to the
model, default 1). All are on the Mods card and live in F1.

## Build and command line

`Build-Omega.ps1` builds and installs the runner (`scripts\Build-OmegaRunner.ps1`) and builds the
launcher in `target\omega-launcher`. To put the shortcut in an existing Omega folder, add
`-ShortcutDirectory 'E:\Omega'`.

```powershell
.\scripts\play.ps1 -Exe 'D:\Games\MyDump\game_scarlett_master.exe' -Console series-x -Dlss dlaa -PerformanceLog
```

Every runner setting (`DARNER_...`, the runner's own names) is described in a comment where it
is read, and the F1 menu lists the ones players change.

### Migrate an old installation

If an old install still keeps a `data` folder under its install root, close the game normally
and run the migrator from this checkout:

```powershell
.\scripts\Migrate-OldStorage.ps1 -LegacyRoot 'E:\OldInstall'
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

Omega's runner is built on [Darner](https://git.gtahub.st/TrustNo1/Darner) by its authors
(GPL-3.0), vendored unchanged in `third_party/runner` with its own licence and credits; Omega's
changes to it are the `scripts/runner-*.patch` files. Omega VI began as a fork of fxceless's
victory-fork. Ports from other projects are credited where they are used: larp by gamingwithhomie
and CNF (raw mouse look, keyboard bindings, the graphics heap feed), mandy (Leonida) for the
keyboard layout, ReVIctory, VIctoryUnified, Whiplash and Foxhound (see the patch headers and the
[performance report](docs/performance.md)).

**Codex** and **Claude Code** assisted with Omega development, testing and documentation. [Codex](https://openai.com/codex/) · [Claude Code](https://claude.com/claude-code)

## License

GPL-3.0-or-later, See [LICENSE](LICENSE); the one file that is not
covered is named in [docs/asset-policy.md](docs/asset-policy.md).
