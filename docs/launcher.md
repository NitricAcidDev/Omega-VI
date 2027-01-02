# Launcher, mods and multiplayer

## Omega VI Launcher

The launcher is a .NET window whose page is drawn by Windows' WebView2 runtime (built into
Windows 11; Windows 10 gets it with Edge). If WebView2 is missing or does not start, a small
window asks you to install it and try again (`web-startup.log` in the launcher's folder,
`%LOCALAPPDATA%\Omega\launcher-ng` for profile 1, says why). The old classic window is gone.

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
  in-game override is active. Owned-content switches use the pack display
  name from `MicrosoftGame.config` or the package manifest when the selected
  game folder, or a pack beside or under it, carries those packs. If those
  files have no name, the launcher reads `dlc-names.txt` in the selected
  folder or in the launcher state folder. If the name still cannot be read,
  the labels fall back to **DLC 1** and **DLC 2**. If the search cannot
  tell, both fallback labels stay. A new install turns both switches on.
  A saved off value stays off. The saved keys are own DLC 1 and own
  DLC 2; an older saved key is still read.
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
- **About** shows the version and commit.

Settings are saved as you change them in `%LOCALAPPDATA%\Omega\launcher-ng\settings.json`
(profile 1) and the runner's `settings.ini` at the profile root; launcher edits apply on the next launch.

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

- **Ray Reconstruction** and **Neural rendering** are toggles in F1 (the runner turns Ray
  Reconstruction on by default; neural rendering needs your own NVIDIA-signed `nvngx_dlssnr.dll`).
- **Discord Rich Presence** can be switched off in the launcher or with `OMEGA_DISCORD=0`.

### Anti-cheat warning

The launcher warns before it starts the game or prepares shaders while a game or service with
kernel anti-cheat is running (Fortnite, Easy Anti-Cheat, BattlEye, Riot Vanguard, FACEIT and
others): the runner maps and patches a game executable and feeds it input, which such anti-cheat
can take for a cheat tool. Close that game first.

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
