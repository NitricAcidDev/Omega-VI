# Omega VI

<img src="branding/omega.png" alt="Omega VI logo" width="120" align="right">

**Omega VI is a quality-focused build. Its current aim is perfect console parity: the picture, lighting, reflections and behaviour of the Xbox Series build, with no loss of visual quality.** That is the goal, not a claim that it is there yet; the known differences are listed in [current issues](docs/current-issues.md).

**Omega VI runs the Xbox Series build of the game natively on a Windows PC.** It ports the
title's renderer to Direct3D 12 instead of emulating the console: shaders are translated
ahead of time, ray tracing runs on the card's own DXR hardware, and NVIDIA DLSS (DLAA, Ray
Reconstruction, Frame Generation) is built in. One launcher installs, updates, checks and
starts everything.

**This repository contains no game files, code or assets.** You need your own copy of the
game. It is not affiliated with or endorsed by the game's developer or publisher.

If you've tried Omega VI, help others discover it by selecting **Endorse** on our
[PortWatch VI listing](https://portwatch-vi.xyz/lab/#builds:~:text=Endorse-,Omega%2DVI,-NitricAcidDev/Omega%2DVI).

[Join the Omega VI community on Fluxer](https://fluxer.gg/q8FDrM1F)

[Support Omega VI on Ko-fi](https://ko-fi.com/nitricacid17)

## What you get

- **Omega Runner NG**, the runner: the game's renderer on Direct3D 12 with ahead-of-time shader
  translation, hardware ray tracing and reflections, DLSS upscaling, Ray Reconstruction (off by
  default) and Frame Generation (above 2x needs an RTX 50 series card with DLSS). It has an
  in-game menu (**F1**) for picture and controls, and a start menu with Single Player (Story or Sandbox), multiplayer and settings
  tiles.
- **Omega VI Launcher**, a desktop app with **Home**, **Settings**, **Mods**, **System** and
  **About** pages: picture presets, every setting with search, a system check with fixes, shader
  preparation, updates and repair.
- **Controls**: Xbox and DualSense controllers, or keyboard and mouse through Omega native keys:
  a binding per action, direct mouse look, the phone by touch, and prompts that show your key.
- **Mods**, each with its own on/off switch: Kerosene, Meritline achievements and DLSS neural
  rendering, plus the multiplayer options VI-MP and ReVIvedMP.
- **Benchmark**: fixed routes through the city, flown and measured by
  [VIrage](https://github.com/VIrage-bench/VIrage) on the newest release, with your settings or PortWatch’s Series X and S presets, a scene list that takes your own scenes, and a result history.
- **Discord Rich Presence** (on by default, switch in the launcher or F1): it shows Story,
  Sandbox or the multiplayer option, and for VI-MP and ReVIved the server and player count, with no
  paths, accounts or addresses.
- **Single Player Story and Sandbox**: Sandbox has its own saves, starts from a chapter-one
  save, and never unlocks achievements (the list stays viewable).

## Progress

The card below shows one setting for both test rigs: **Series X, hardware ray tracing on, 1080p
output, DLSS Quality**. A cell reads **Measurement pending** until a real gameplay measurement at
that setting is recorded; nothing on it is a prediction. For reference, the owner sees about
23–26 base FPS playing on the RTX 5060 Ti rig, and busy city streets are the slowest place.

<img src="docs/images/omega-progress.svg" alt="Omega VI base FPS on both test rigs: Series X, ray tracing on, 1080p output, DLSS Quality" width="100%">

### Test rigs

| Rig | CPU | GPU | Memory | Notes |
| --- | --- | --- | --- | --- |
| High-end rig | Ryzen 9 9900X | RTX 5080 | 64 GB DDR5 | An earlier run held a stable 30 FPS with DLSS 5, hardware RT on and every setting maxed; the resolution was not recorded, so it is not on the card |
| RTX 5060 Ti rig | Ryzen 5 9600X | RTX 5060 Ti 16 GB | 32 GB DDR5 | The original test PC; the measurements below were taken on it |

### Measured runs, RTX 5060 Ti, 15 December 2026

Base FPS (frame generation off) on the 5060 Ti rig, Series X profile, hardware ray tracing, Ray
Reconstruction on, the owner's other graphics settings, mods off. Each row is four unattended
runs of 4 minutes from the same story save, walking and panning the camera after a 1-minute
warm-up; the runs agree within 1 %. The 1% low is the 99th-percentile time between presents. It
is a scripted walk near the start, not busy city streets.

| Output → render | Upscaling | Base FPS | 1% low | Worst frame | GPU busy | VRAM |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 1920×1080 → 1920×1080 | DLAA + RR | **28.0** | 26.3 | 41–54 ms | 99 % | 9.9 GB |
| 3840×2160 → 2560×1440 | DLSS Quality + RR | **19.1** | 18.3 | 57 ms | 99 % | 12.2 GB |

The card is the limit at both sizes (CPU preparation is about 4 ms a frame). Later runs on newer
builds, including 1080p DLSS Quality walks of 39–46 base FPS in the start area, are in the
[performance report](docs/performance.md); they are not gameplay figures and are not on the card.

### Port watch score

**The score is the base FPS of Omega VI at 3840×2160 output with DLSS Quality, hardware ray
tracing on and every graphic working, measured with PresentMon.**

| | |
| --- | --- |
| **Port watch score** | **Pending the official PresentMon run:** `__` FPS, 1% low `__` |
| Output → render | 3840×2160 → 2560×1440, DLSS Quality |
| Ray tracing | Hardware, on. Ray Reconstruction on, frame generation off |
| CPU | AMD Ryzen 5 9600X |
| GPU | NVIDIA GeForce RTX 5060 Ti 16 GB, driver 621.47 |
| Memory | 32 GB DDR5 |
| Runner | Omega Runner NG; build and commit are recorded with the run |

The official number is captured by the owner with PresentMon once the owner says the game is
ready; it then replaces the blanks above. The closest measured numbers on the same PC are two 4K
Quality runs from 15 December 2026 (Series X, hardware RT, Ray Reconstruction on, Neural
Rendering off, frame generation off): **18.8 FPS (1% low 15.5) and 18.0 FPS**. Scenes differ
between runs, so read them as a range, not a score.

FPS is the base rendering rate before generated frames. See the
[performance report](docs/performance.md) for test details and
[current issues](docs/current-issues.md) for visual problems. To change the card, edit
[progress.json](docs/progress.json) and run `.\scripts\New-OmegaProgressCard.ps1`.

## The goal

**A stable 30 base FPS (33.3 ms a frame) at native 1080p with the Series X profile, hardware ray
tracing on and DLAA plus Ray Reconstruction**, measured with Frame Generation off. The RTX 5080
rig has reached it; the work now is closing the gap on mid-range cards such as the RTX 5060 Ti.

The way there is **porting, not emulating**: patching the title's renderer so it behaves the way
a PC renderer does, rather than having a layer watch and copy the console's shared memory every
frame. Shaders are translated ahead of time into a versioned store kept between builds. The
picture comes with the frame rate: flickering foliage and briefly wrong colours are next in line.

## Quick start

**Requirements:** Windows x64, an AVX2 CPU, and a Direct3D 12 GPU with shader model 6.6 and mesh
shader support. Omega VI targets NVIDIA GeForce RTX 50 Series.

Download **Omega.Launcher.exe** from the [latest launcher release](https://github.com/NitricAcidDev/Omega-VI/releases/latest).
The standalone launcher includes the .NET runtime. On a fresh install, select **Set up
runner** and choose your own complete Xbox game folder in **Setup & Updates**. Omega uses the
included runner ZIP when available or downloads the published package and its runtimes.
Choose **Build from source** to have Omega prepare the build tools and compile the runner
locally. Select **Launch** on Home, or prepare shaders first on the **Warm-up** page.
See the [release guide](docs/release.md) to package a release from source.

Choose **Nightly** in **Setup & Updates** to download the prerelease for the
latest Main commit. If GitHub has no build for that commit yet, wait or choose
to build locally. Omega shows a free-space estimate before installing any
missing build tools.

To build both components manually, install Git, Rust via rustup, the MSVC x64/x86 tools,
a Windows SDK with DXC and the resource compiler, and the .NET 10 SDK. Then run in PowerShell.

```powershell
git clone --branch Main https://github.com/NitricAcidDev/Omega-VI.git Omega
Set-Location Omega
.\Build-Omega.ps1
Start-Process '.\Omega VI Launcher.lnk'
```

The default profile is Series S at 1080p with ray tracing off. **F1** opens the in-game menu,
**F2** edits the keys, **F3** cycles the performance overlay and **F11** toggles borderless
fullscreen.

## Omega VI Launcher

The launcher is a .NET window whose page is drawn by Windows' WebView2 runtime (built into
Windows 11; Windows 10 gets it with Edge). If WebView2 is missing or does not start, the classic
window opens instead (`web-startup.log` in `%LOCALAPPDATA%\Omega\launcher` says why);
`"Omega Launcher.exe" --classic` and **About → Open the classic launcher** open it on purpose.

- **FPS at the top** (Off, Compact or Card, in the launcher and F1): Compact is a small
  see-through line with FPS, plus the frame generation rate while it runs; Card, the default, adds
  frame times. **F3** cycles the overlay through Off, Compact, Simple and Full.
- **Home** has the console, output resolution, ray tracing and quality preset choices, quick
  settings, the Meritline card and **Launch**.
- **Last session** on Home shows the frame rates of the run that just ended, made from the play
  log when the game closes: average base FPS (frames the game rendered; frames added by frame
  generation are not counted), the typical 99th percentile frame time (each five-second log report
  has its own 99th percentile; this is the middle of them, weighted by frames, so it is not the
  1% low of the whole run) and the slowest five-second interval. Only gameplay is counted: reports
  under 1,500 draws a frame (menus, loading, very light scenes) are left out, and a run with less
  than a minute of gameplay is not kept. **History** holds the newest 100 sessions of each player
  profile with their graphics settings; tick two to compare them. Differences under about 15 %
  between runs are noise. **Copy as text** and **Clear history** are under it.
- **Quality preset** is available on Home and under Settings → Quality.
  On an RTX card new installations start with Raw reflections, Ray Reconstruction and Omega's
  tuning on. Other cards cannot run Raw reflections and start with the game's own reflections
  and Ray Reconstruction off. Neural Rendering starts off on both.
  **Max FPS**, **Performance**, **Balanced** and **Quality** are in the same list, and
  **Add preset…** at its end saves your current settings as your own preset. The four set
  the upscaler mode, textures, draw distance, crowds, traffic and 2x frame generation. On RTX
  cards Performance, Balanced and Quality also turn on Raw reflections, Ray Reconstruction and
  Omega's tuning, and Max FPS turns them off for frame rate. An update does not change your
  settings: choose the preset again to get its new values, and **Restore custom settings** to go
  back. The four presets follow
  those of the upstream runner's launcher (GPL-3.0).
  Under Settings → Quality, **Export…** writes a saved preset or the current settings to a
  `.omega-preset.json` file and **Import…** adds such a file to your list without applying it.
  Only settings and values the launcher offers are taken from a file.
- **Settings** lists every setting with search, grouped as display and upscaling, keyboard and
  mouse, lighting and materials, performance, runner and launch, and folders. A dot marks a
  setting changed from its default and its arrow sets it back. Edits made in the in-game F1 menu
  appear in the open launcher within a second.
- **Settings → Game** groups game language, intro videos, camera, and weather.
  On compatible runners, **Rain fix** follows the launcher setting unless an
  in-game override is active.
- **Mods** installs, removes and switches mods (see below).
- **System** checks Windows, AVX2, memory and the page file, the graphics card and driver, the
  Visual C++ runtime, the .NET 10 SDK, Rust and Git, the game files, the runner, the DLSS files,
  free space for the shader cache and running anti-cheat games. Each line shows a mark, a detail
  and a fix where one is possible. **Copy system report** puts the results on the clipboard for a
  bug report. **Create bug report** lists what goes in, takes an optional description and saves one
  ZIP to a folder you choose: the system report, the last exit code, graphics settings, the latest
  warm-up results and the launcher, game and installed mod logs, with names, addresses and secrets
  removed where recognized. Nothing is uploaded; look through it before you share it.
  **Folders** open the logs, data, cache, settings and game folders.
- **About** shows the version and commit, and opens the classic launcher.

Settings are saved as you change them in `%LOCALAPPDATA%\Omega\launcher\settings.json` and the
runner's settings file; launcher edits apply on the next launch.

### Updates and repair

Choose the update channel in **Setup & Updates**. The launcher checks when it opens and
every five minutes, and **Update** appears on Home when the selected channel has an update.

- **Stable** is the default. A new release installs by itself when the launcher
  opens and no game is running: the launcher closes, updates the runner and
  itself, and reopens. Turn off **Install new releases automatically** to
  choose the time with **Update now**. Current pinned and standalone launchers use
  the same installer. If v1.5.0 fails while reading the runner manifest,
  open the new standalone EXE directly and select **Set up runner**.
- **Nightly** is opt-in. Omega downloads a verified prerelease for the latest Main commit.
  When no download is available, you can wait or choose a local build.

**Change folder** on the Omega Runner NG card moves the runner to a folder you choose, on any drive
inside the PC; setup, updates, repair and launch then use it. Saves, settings and shader caches stay
where they are. **Use default folder** moves it back.

After an update the launcher deletes the older runner folders and keeps the one in use. On
Nightly, and until a roll back to Stable is done, it keeps the last Stable runner too.

**Repair** checks the installed runner and can reinstall it. If an update requires a new shader cache,
Home offers **Go to Warm-up** and **Do it later**.

### Save backups

Before each start the launcher copies the Story, Sandbox, VI-MP and ReVIvedMP saves that
changed since the last backup. Turn this off with **Back up saves before playing** on the
**Saves** page, or make a copy yourself with **Back up now**. A failed backup shows a
message and the game still starts.

**Restore** puts one back while the game, installs and Warm-up are stopped. It checks the backup
first and backs up the current saves before replacing them. Omega keeps the newest 20 automatic
backups of each category and one a day for 14 days; manual backups and those made before a
restore stay until you delete them. They are in `save-backups` in the active player profile's
folder. Play time counts and settings files are not included.

The game keeps one autosave and replaces it. While the launcher is open it copies each new autosave
to `autosaves` in the same place and keeps the newest 5 of each category. **Restore** beside one
replaces only the autosave, after a backup of all current saves. **Keep the last 5 autosaves of
each category** on the same page turns the copying off.

### Shaders

**Warm-up → Start warm-up** translates shaders and warms known pipelines for the selected
profile. The button becomes **Cancel** while it runs, and the Shaders card shows live counts.
Two defaults help start-up: the
**start gate** keeps A and Start from the game until start-up work is done and shows a progress
bar (`OMEGA_START_GATE=0` turns it off), and the **shader pack** keeps a shader's cache entries in
one file after the first start (`OMEGA_SHADER_PACK=0` turns it off).

### Settings worth knowing

- **Ray Reconstruction** and **Neural rendering** are toggles in F1 (Ray Reconstruction is off by
  default; neural rendering needs your own NVIDIA-signed `nvngx_dlssnr.dll`).
- **Discord Rich Presence** can be switched off in the launcher or with `OMEGA_DISCORD=0`.

### Anti-cheat warning

The launcher warns before it starts the game or prepares shaders while a game or service with
kernel anti-cheat is running (Fortnite, Easy Anti-Cheat, BattlEye, Riot Vanguard, FACEIT and
others): the runner maps and patches a game executable and feeds it input, which such anti-cheat
can take for a cheat tool. Close that game first.

## The runner

Omega Runner NG is built by `scripts\Build-OmegaRunnerNG.ps1` from `runner/manifest.json` (the
source in `runner/source`); see
[Runner build](docs/runner-build.md). `Build-Omega.ps1` runs it as part of the base package and
installs the runner under `%LOCALAPPDATA%\Omega\Omega-RunnerNG`. Settings, mods and the shader
cache are under `%LOCALAPPDATA%\Omega`, and the launcher's **Storage location** setting moves all
of it to another folder.

Every runner setting is described in a comment where it is read, and the F1 menu lists the ones
players change.

## Controls

**Keyboard and mouse:** play with **Omega native keys** (Settings → Controls, on by default). Keys
and mouse buttons go to the game's own actions instead of posing as a controller, so each action
has its own binding, prompts show the key you bound and the mouse turns the camera 1:1. Press
**F2** in game to change keys. A controller still works beside them.

| Action | Default |
| --- | --- |
| Move / sprint / jump / crouch | W A S D / Shift / Space / Ctrl |
| Aim / fire | Right / left mouse |
| Interact / enter or leave a vehicle | E / F |
| Reload and attack / take cover | R / Q |
| Weapon wheel | Tab (hold); left mouse equips, A / D or the wheel step through items |
| Drive / handbrake / horn | W S A D / Space / E |
| Fly: throttle / yaw / pitch / roll | W S / A D / Numpad 8 5 / Numpad 4 6 |
| Phone | Middle mouse; the mouse is your finger on its screen, right mouse goes back |
| Look behind / first or third person | C / V |
| Map / pause | M / Esc or P |

The full list is in the [native keys defaults](runner/native-input/docs/native-input-defaults.md),
and [Keyboard and mouse](docs/native-keyboard-mouse.md) says what the switch does and where keys
are saved. Native keys work in single player on game build 1.0.2.1. VI-MP and ReVIvedMP still use
the older keyboard mode, which is being phased out.

Omega native keys are a fork of [JF PC Native Controls](https://git.gtahub.st/jfmmm/jf-pc-native-controls)
by jfmmm (GPL-3.0-or-later), itself a port of
[NativeKeyboardandMouse](https://github.com/Night6767/NativeKeyboardandMouse) by Night6767.

**Controllers:** Xbox controllers and the DualSense work as they are; the DualSense's adaptive
triggers and light bar are in the launcher's input settings. **Button prompts** picks keyboard,
Xbox or PlayStation pictures (Auto follows the controls).

## Mods and multiplayer

Everything here is optional and installed from the launcher's **Mods** page with the game closed.
Installers download a pinned release, check it against a published hash and put it in Omega's
folders; **Mod updates** at the top of the page checks for newer releases and updates installed mods
while the game is closed. Each installed item has a **Load** switch: off, it stays installed with its
own settings but loads nothing from the next start on.

### Mods

| Mod | What it does | Switch | In game |
| --- | --- | --- | --- |
| [Kerosene](https://github.com/ACDevkit/Kerosene) by ACDevkit | A story-mode mod menu: vehicles, weapons, wardrobe, teleports, noclip and more, offline only. Recommended: it fixes the game's weather bug. Leave its **Fix Game Weather** off for now (in Kerosene 0.13.0 it stalls the game under Omega) | **Load Kerosene** | **F4** (controller: RB + d-pad left); **F5** toggles Omega's first-person view |
| [VISE](https://github.com/letilav0/VISE) by letilav0 | Useful for manually installed mods that need it: loads ASI plugins and Luau scripts, with a trainer menu. Single player only | **Load VISE**, then **Story** and **Sandbox** for each plugin and script | **Insert** |
| [Meritline](https://github.com/iamdopamine/Meritline) by iamdopamine | Console-style achievement pop-ups and a list of the game's 54 achievements with progress and local Gamerscore. Unlocks are kept in Omega's folder. Sandbox never unlocks achievements | **Load Meritline** | **Home** or the Xbox Guide button; Ctrl+Shift+F11 |
| DLSS neural rendering | NVIDIA's neural rendering model on the DLSS picture. Needs DLSS and an RTX 50 card, and your own NVIDIA-signed `nvngx_dlssnr.dll`: Omega never downloads or ships it | **Neural rendering** (also live in F1) | F1 |
| Custom mods | Your own compatible `.asi` or `.dll` files in the custom folder, and any you put in the mods folder yourself | **Load custom mods** for the custom folder, then **Story** and **Sandbox** for each mod | |

New profiles start with optional mods off. If Kerosene is installed, it
loads only in Sandbox by default. Choose **Load custom mods** before launching
with files from the custom folder. Existing saved mod choices take precedence.

### Runner options

**Reduce low-FPS slow motion** is off by default in the launcher's
**Settings**. It applies to offline play and raises the supported build's
simulation step cap from about 67 ms to 150 ms. It can reduce slow-motion
effects at low frame rates. It does not increase FPS.

Credits go to [luciadesanta for the simulation patch reference](https://github.com/luciadesanta/vodka-simulation-patch).

Key and mouse prompt pictures are from [Kenney Input Prompts](https://kenney.nl/assets/input-prompts),
released under CC0 (public domain).

### Multiplayer

These are separate multiplayer projects, not mods, but they are installed and switched from the same
page. Multiplayer uses its own saves and starts from the Sandbox default save; the start menu shows
a **Multiplayer** tile when one is installed.

| Option | What it is | Switch |
| --- | --- | --- |
| [VI-MP](https://portwatch-vi.xyz/mods/#vi-mp) by bcortezf | Dedicated-server multiplayer with a server browser. VI-MP freeroam uses separate saves and loads in place of Kerosene for that session | **Load VI-MP** |
| [ReVIvedMP](https://github.com/ReVIvedMP/ReVIved-MP) | Community multiplayer. Omega installs and verifies the official Windows package, then opens its **Host or join** setup; current connections use a home network or VPN | **Load ReVivedMP** |

### Removed

The **ScriptHook VI** trainer card, **4 Players Co-op** and the old First Person mod are no longer
offered (Kerosene has a first-person view), and the Kerosene Multiplayer addon has no card on the
Mods page. The **SixM** card is gone too: if you installed its launcher, remove it in Windows Settings.

The switches are stored in the launcher's `settings.json`. Off renames a mod's loadable file to
`<name>.off` (the runner loads only `*.dll` from its mods folder). Single custom mods and VISE plugins and
scripts work the same way, for each mode; one nobody switched is left as it is. `scripts/Set-KeroseneKeys.ps1` sets
Kerosene's menu to F4 and noclip to Page Up, because its defaults clash with the runner's fullscreen
and memory-flush keys. The installers (`scripts/Install-*.ps1`) say where each item comes from and
how it is checked.

## Migrate an old installation

If an old install still keeps a `data` folder under its install root, close the game normally and
run the migrator from this checkout:

```powershell
.\scripts\Migrate-OldStorage.ps1 -LegacyRoot '<old install root>'
```

It copies missing files into `%LOCALAPPDATA%\Omega\data` and `%LOCALAPPDATA%\Omega\cache`, merges
the early pipeline list, and keeps the old folders as a backup.

## Contributing

Read [AGENTS.md](AGENTS.md), [current issues](docs/current-issues.md) and the
[performance report](docs/performance.md) first. Runner changes are edits in
`runner/source`; commit to `Main` after the policy check
(`cargo run -q --offline -p xtask -- policy --staged`). Keep game files, saves, captures and raw
logs out of the repository.

## Credits

Omega Runner NG, the default runner, is built from [Vodka](https://git.vodka.build/skuza/vodka) by
skuza-oss and its contributors (GPL-3.0). Its source, with Omega's changes, is in
[`runner/source`](runner/source). Many of those changes port fixes from other projects: larp and
LarpCity (larpcity/larp), vodka-rdna and vodka-fw, whiskey, Kerosene and others.
[Runner build](docs/runner-build.md) explains how the runner is built.
Multi frame generation on RTX 20, 30 and 40 cards (off by default) uses [MFG-Unlocker](https://github.com/dashdogy/MFG-Unlocker) by dashdogy (MIT; it embeds Intel XeSS data under Intel's terms), downloaded unchanged from its release.
The launcher's Benchmark page runs [VIrage](https://github.com/VIrage-bench/VIrage) (GPL-3.0-or-later), downloaded unchanged from its release.
Its test scenes (`runner/test-scenes`) are loaded by [ViceHook](https://github.com/0x000NULL/vicehook) (MIT), use native ids from the GTA VI NativeDB (CC BY 4.0), and place props the way [Kerosene](https://github.com/ACDevkit/Kerosene) (MIT) and its Spooner by Kyuhl do.
The launcher's PS5 Pro setting values are adapted from [recompdev/tequila v0.3.0](https://github.com/recompdev/tequila) and LMB v0.6.3 (GPL-3.0), by way of Vodka's launcher.
The 27 December 2026 fixes for raw reflections, frame generation, ray tracing scratch memory and buffer views are ported from [Vodka Continued](https://codefloe.com/ClemEsBot1/vodka-continued) (GPL-3.0-or-later); each commit names its author. Display choice and window memory are adapted from upstream 2c9af7d8 by ge1st and skuzadev, and the rough-surface reflection filter from [sh4rron/vcrr](https://github.com/sh4rron/vcrr) (GPL-3.0-or-later).
The 30 December 2026 fixes for reflections on worn metal, leaves at night, lamp shadows, decals and exposure come by way of [Suspect Native 3.2.0](https://github.com/DKSus17/Suspect) by DKSuspect (GPL-3.0-or-later). They are the work of Darner (TrustNo1 and its contributors), pixzl, Mandy (OreoFR), clancy-larp (ka1qux), the Coroq contributors, Bionov (larp-more-better) and Kosko4578 (yotikz); each commit names its author.

Two fixes for reflections, odd colours on repeated objects and the old colour of untraced rays, are from [Mandy](https://github.com/MandyFR/mandy) (GPL-3.0-or-later), which says it adapted them from a GPL-3.0-or-later port.

No skipped rays on glass with raw reflections is from Darner (TrustNo1 and its contributors), the order of a sound's two input buffers from the Coroq contributors, and the own file handles of the extra streaming workers from the measurements of [yotikz](https://github.com/Kosko4578/yotikz) (Kosko4578), all GPL-3.0-or-later.
The submission-list reservation fix is adapted from [upstream #4159](https://github.com/skuza-oss/vodka/pull/4159). The bounded texture-layout cache is adapted from the [v0.8.0 release](https://github.com/skuza-oss/vodka/releases/tag/v0.8.0), including work credited there to [PengVIn](https://git.gtahub.st/joshdude/PengVIn) (GPL-3.0-or-later).
Shadow-range hashing is adapted from [upstream #4270](https://github.com/skuza-oss/vodka/pull/4270), credited there to Finesse9x (GPL-3.0-or-later).
The December 2026 shader and decode fixes are adapted from upstream (GPL-3.0): the shader exchange default from [#2835](https://github.com/skuza-oss/vodka/pull/2835), the material mask from [#4684](https://github.com/skuza-oss/vodka/pull/4684), the ray-hit reads from [#2060](https://github.com/skuza-oss/vodka/pull/2060) by slashkeyvalue and FrancescoGrazioso, the private-data lock from [#4696](https://github.com/skuza-oss/vodka/pull/4696) by Nik1313132, and the shadow compare from [#4683](https://github.com/skuza-oss/vodka/pull/4683) by akaydesu.

Omega's earlier runner, removed in December 2026 and kept in Git history, was built on
[Darner](https://git.gtahub.st/TrustNo1/Darner) by its authors (GPL-3.0). Omega VI began as a
fork of fxceless's victory-fork. Ports from other projects are credited where they are used: larp by gamingwithhomie
and CNF (raw mouse look, keyboard bindings, the graphics heap feed), [mandy (Leonida)](https://github.com/MandyFR/mandy) for the
keyboard layout and for ending the driver's background compiles during frame generation, larp-more-better (the crisp ray-traced reflection tuning), ReVIctory, VIctoryUnified, Whiplash and Foxhound (see the
[performance report](docs/performance.md)).

**Codex** and **Claude Code** assisted with Omega development, testing and documentation. [Codex](https://openai.com/codex/) · [Claude Code](https://claude.com/claude-code)

## License

GPL-3.0-or-later, See [LICENSE](LICENSE); the one file that is not
covered is named in [docs/asset-policy.md](docs/asset-policy.md).
