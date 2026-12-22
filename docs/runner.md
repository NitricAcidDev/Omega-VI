# The runner

Omega VI's default runner is described below. The Darner-based runner is
available under **About → Legacy runner**. Build it with `./Build-Omega.ps1 -Legacy`.

## Omega Runner NG

Omega builds its runner from an upstream source pinned in
[`runner/manifest.json`](../runner/manifest.json) (v0.7.3, commit
8ae22b02f19c15bf0da60a8f0d4fb076004e88f7, GPL-3.0; credited in the README)
with Omega's patches in `runner/patches`. [Runner build](runner-build.md)
explains the manifest and how to add a feature from another repository.
Patches 55 and 65 are part of v0.7.3 and were removed; patch 71 holds the
fixes the rebase needed. Build slots keep the `v063-` prefix because the
launcher and packer match it. The build copies NVIDIA's signed DLSS 5
Neural Rendering model (`nvngx_dlssnr.dll`, the hash v0.7.3 pins) from
`%LOCALAPPDATA%\Omega\nvidia-sdk\dlssnr` into the slot's `dlss` folder.
Neural Rendering stays off by default and needs an RTX 50 card.
With the game closed, run `./Build-Omega.ps1` in PowerShell to build the
runner and launcher. To build only the runner, use
`./scripts/Build-OmegaRunnerNG.ps1` (`-ShowPlan` lists what it would build). Pass `-Upstream` for a local checkout at
the pinned revision and `-RuntimeDirectory` to reuse the runtime files.

The existing **Omega VI Launcher** shortcut runs Omega. **About → Legacy
runner** opens the former launcher. **Setup & Updates** installs and
repairs packaged runners, and builds from a source checkout. See the
[release guide](release.md) for the Windows bundle.

The current build lives in `%LOCALAPPDATA%\Omega\Omega-RunnerNG`. Cache,
mods, VI-MP, settings, and bindings now live directly under the Omega
folder. The launcher moves former preview files on first start without
overwriting an existing destination. Launcher state lives in
`launcher-ng`. The previous preview save folder stays available for
one-time import when an original story profile is absent.

Omega looks for the original story saves, storage and play-time meter in
`%LOCALAPPDATA%\Omega\data`. For titles missing from that folder, the
launcher can import the corresponding profile from the former preview
folder. It keeps both copies when the original profile already exists.
Achievements continue to use the shared Meritline progress file. If
Meritline was installed for Legacy, Omega imports its plugin on first
story launch. Multiplayer uses a separate profile.

The start screen waits for queued shaders before Continue. Use F1 for
settings, F3 for base timings and F11 for fullscreen. Press F5 during
gameplay to toggle Omega's first-person camera on supported game builds;
the camera option is also available in F1. The optional first-person FOV
setting leaves the game camera unchanged until you select a value. F1 opens with the
tab strip focused. Use Left/Right to switch tabs and Down to select settings.
Use Left/Right on a setting to change it, or press Tab to return to the tabs.
Hover over a row to highlight it and see its help. Click a value or its
arrows to change it in one click. Q/E and the controller shoulder buttons
switch tabs. Under Controls, rebind **Open Omega settings** or **Toggle
performance stats** to a function key. The launcher and F1 share graphics settings
and bindings. Resolution changes take effect on restart. The launcher has
Game Settings, Quick Settings, per-save play time and shader warm-up.
The Game quality tab includes draw distance, population density and TAA.
The Frame generation FPS cap applies only while a generator is running.

The current multiplayer setup is **ReVIvedMP**. Install or update it from
**Mods**, then choose **Host** or **Join** in its official launcher. Omega
prepares a private Larp-compatible adapter at
`%LOCALAPPDATA%\Omega\revived-mp\data\localappdata\CNF-Larp`; ReVIvedMP
auto-detects that adapter, and its Host/Join scripts launch Omega Runner NG.
The session inherits the selected graphics, DLSS, resolution, bindings,
cache, and custom-mod settings. ReVIvedMP launcher settings live under
`revived-mp\data\appdata`, and multiplayer saves live under
`revived-mp\data\saves`, apart from personal story saves. The install/update
button verifies the official GitHub SHA-256. Current ReVIvedMP connections
use a home network or VPN.

The **SixM (sixm.win)** Mods card downloads the current official Windows
setup, verifies its release checksum and installs it in the background.
**Reinstall** uses the same flow. **Remove** opens SixM’s own uninstaller.
When installed and enabled, SixM has a separate start-menu
tile alongside ReVIvedMP and any enabled VI-MP tile. Sign in,
prepare a [supported host](https://sixm.win/docs/player-alpha/) and pick a
server in SixM. Opening from Omega stages the installed runner in the
external host layout and fills the folders in the Omega Runner NG profile.
The staged runner keeps its actual Omega build identity. Omega refreshes
the game and runner paths on each handoff. When either path changes, use
Prepare again in SixM. ReVIvedMP and VI-MP also use the current game path
each time they open. An existing configured SixM host stays selected.
Prepare in SixM creates its private copy
and saves. A live join still needs verification.

SixM controls mods in its prepared host. For the Omega host, SixM uses
F2–F6, a conflicting Omega stats shortcut moves to F9, a conflicting
settings shortcut falls back to F1, and first person uses Ctrl+Alt+F7.
Set OMEGA_SIXM_KEYS=0 in the host environment to restore the normal Omega
shortcut routing. The Mods button and start tile share a warning with
Do not show again. New installs from Omega have Start with Windows off. **Mod updates** includes SixM's installed version, individual
updates and **Update all**. **Load SixM** starts off on new installations
and can be enabled in Mods or Settings.

**SafeExit** and **Reduce low-FPS slow motion** start off in launcher
Settings and apply to offline sessions when enabled. Their off switches are
`OMEGA_SAFE_EXIT=0` and `OMEGA_SIMULATION_STEP=0`. SafeExit's save
support requires ViceHook. The simulation change checks the game build
and original cap before changing it.

The previous Kerosene MP runner tile and session commands are retired in
Omega Runner NG. Its files and existing `kerosene-mp-saves` and sandbox data
are retained; Omega does not migrate, overwrite, or delete them. Kerosene's
offline menu remains an optional mod. Its Mods card has independent **Load
in Story** and **Load in Sandbox** switches. New profiles load Kerosene only
in Sandbox after it is installed. Saved choices take precedence. Either mode uses the same
Kerosene install and menu settings. The launcher applies the mode's switch
on entry and on a settings restart.

The VI-MP tile opens its
server browser directly and waits until its window appears before closing Omega.
Choose a server to start Omega with VI-MP and separate saves. The Mods
page also opens the server browser directly when the game is closed.
VI-MP requires game build 1.0.2.1.

**Home → Player profiles** has four slots. Choose a profile or rename the
active one. Profile 1 retains the existing settings and saves. Other
profiles have their own graphics settings, bindings, story and multiplayer
saves, and achievement progress. The runner, installed mods, and default
shader cache are shared. Switching profiles reopens the launcher when the
game is closed.

The launcher updates installed mods while the game is closed. It checks
compatible developer releases and verifies the release assets before
installation. **Mods → Check for updates** shows available
versions and offers per-mod updates.

Phone captures save to the in-game gallery and also export a JPEG copy
per capture. Photo Studio exports PNGs. Both use
`Pictures\Omega VI\<Game Name>` by default. To change the export path,
use **Settings → Folders → Photo exports** before launching the game.

Use **Mods → Custom mods → Open folder** to open
`%LOCALAPPDATA%\Omega\mod-data\custom` (an older install keeps `custom-mods` until the
launcher has moved it; every mod folder other than the runner's `mods` now lives in
`mod-data`: `kerosene`, `kerosene-multi`, `meritline-build`, `custom`, `off`, `backup`). Place compatible native `.asi` or `.dll`
plugins directly inside. The launcher lists files it finds, and Omega
checks the folder on the next story launch after checking its normal mod
folders. VI-MP sessions skip the custom folder.

The preview runner's start screen can use local tile artwork. In About, click
**Omega VI Launcher** five times quickly to reveal **Debug settings**. Turn on
**Enable debug mode** before using custom art; when it is off, custom art is
disabled and the runner uses built-in artwork. Import a ZIP made from the
`menu-art` folder, or containing its BMP files at the archive root.
The launcher accepts only recognized 24-bit BMP filenames and stores them in
`%LOCALAPPDATA%\Omega\menu-art`; matching names replace existing files and
unmatched files stay. With Debug mode enabled, toggle **Use local menu art** off
to use the runner's built-in artwork. Supported names are `continue.bmp`, `vi-mp.bmp`,
`kerosene.bmp`, `settings.bmp`, `sandbox.bmp`, `co-op.bmp`, `fluxer.bmp`, and
`continue-01.bmp` through `continue-09.bmp` for the fading carousel. Packs
remain on that PC; the launcher neither fetches nor ships them. Keep game
screenshots and other user artwork outside the repository. The preview launch
passes the artwork directory only while the toggle is enabled. With it off or
an image missing, the runner uses its built-in fallback. The start-screen
tile and launcher sidebar both use the [Omega VI Fluxer invite](https://fluxer.gg/q8FDrM1F).
The sidebar also links to GitHub.

The GitHub link tile uses the [Primer Octicons mark](https://primer.style/octicons/icon/mark-github-16/).
Copyright (c) 2026 GitHub Inc. The mark source is distributed under the
[Octicons MIT license](https://github.com/primer/octicons/blob/main/LICENSE)
and used as a link to GitHub.

The expanded F3 view reports preparation, copy time, GPU waits, draws,
drops, render sizes, upscaler, CPU and memory. The F3 panel uses Omega's font, colours and compact stat rows. Some counter groups differ from the original because this runner exposes different measurements. Set
`LARP_OVERLAY_THEME=ember` to use the upstream style.

Shader preparation applies the same replacement eligibility checks as
gameplay, including the fallback for a replacement with its own interface.
Set `OMEGA_WARM_REPLACEMENTS=0` to compare with the original preloader.
Look for `shader skipped` and `pipeline refused` in the warm-up log to
distinguish translation failures from host pipeline creation failures.

The start waits for the pipelines the game is known to use and makes the rest
behind the game (patch 211). `OMEGA_PIPELINE_EARLY_START=0` waits for all of
them. Warm-up also makes the needed ones; `OMEGA_PREPARE_PIPELINES=0` leaves
them to the game. Patch 210 changes the names in the shader cache once, so
`shaderCacheRevision` is 2.

Use the Legacy launcher for comparison while verifying the start screen,
F1, F3 and multiplayer in the default runner.
Compare the same scene and graphics settings with Frame
Generation off before attributing FPS or rendering changes to the port.

On 13 December at 23:06, Runner NG build 54b9ff46 loaded all six prompt
styles and reached a Kerosene Sandbox play session. The earlier build
aborted on its first live icon movie because the slot array was still
sized for four styles. The repaired array is sized from the style list.
The headless prompt suite also covered all six styles.

## Discord presence

The runner shows "Playing <title>" on Discord with the Omega VI icon ("Using Omega VI") and a **Download Omega VI** button that opens the repository's releases page (`patch 94`, `crates/larp-hle/src/discord.rs`). It talks to the Discord app's local pipe, so nothing is sent unless Discord is open, and Discord clears it when the game closes.

- **Switch:** `discord_presence` (on by default) in settings.ini, **Discord presence** on the Display page of F1 and in the launcher's Display settings. Both change it live while the game runs (the runner reads settings.ini every half second for this one option). `OMEGA_DISCORD=0` turns it off for a run.
- **Dynamic to the running title (`patch 95`):** the title's name comes from its `MicrosoftGame.config`, and the large picture is its store art, looked up once at start in Microsoft's public catalog by the manifest's store id (`curl.exe`, an https address Discord shows directly; nothing is uploaded). It falls back to `large_image` of `discord.ini`, then the Omega VI icon. The small picture is the Omega VI icon, an https address in this repository (`branding/omega.png`), so no art needs uploading to Discord. `art_lookup = 0` in `discord.ini` skips the lookup.
- **Application id:** Discord only shows presence for a registered application. The Omega VI application's id (public, not a secret) is `DEFAULT_APP_ID` in `discord.rs`, so every install has it. `OMEGA_DISCORD_APP_ID` or `app_id = <id>` in `%LOCALAPPDATA%\Omega\discord.ini` overrides it. The big "Playing …" text is the application's name, so the title's name shows on the line under it.
- **`discord.ini` keys** (all optional): `app_id`, `large_image`, `small_image`, `small_text` (`Using Omega VI`), `button_label`, `button_url` (HTTPS only), `art_lookup`, `show_server`, `show_players`.
- **What the two text lines say (`patch 127`):** the mode first, then who is playing with you.

  | Mode | First line | Second line |
  | --- | --- | --- |
  | Story | `Story mode` | `Single player` |
  | Sandbox (Single Player page or Kerosene sandbox) | `Sandbox mode` | `Single player` |
  | VI-MP | `Multiplayer · VI-MP` | the server's announced name and `2 of 32 players` |
  | ReVIved MP | `Multiplayer · ReVIved MP` | `3 of 16 players` (the mod does not name its server) |

  The launcher names the mode in `OMEGA_PRESENCE_MODE` (`story`, `sandbox`, `vimp`, `revived`); a runner started without it works the mode out from `OMEGA_SINGLE_MODE`, `OMEGA_SANDBOX`, `VIMP_CONFIG`, `OMEGA_REVIVED_RUNNER` and . A save folder moved for Single Player is not a multiplayer mode. For the two mods that log who is in, the runner reads the mod's own log every 3 s while the presence is on (`OMEGA_PRESENCE_LOG_DIR`: VI-MP's `session-mods` folder, ReVIved's `sessions` folder) and updates Discord when the text changed, at most every 5 s. VI-MP's count is the player itself plus the named players its log has shown and not dropped; ReVIved's is the join/leave list of its client log. Both are best effort: a mod that stops logging leaves the last count.
- **Privacy:** only the mode, a server name and a count leave the PC. Player names, addresses, ports, file paths and account names are never read into the text. A server name that looks like an IPv4 or IPv6 address, `host:port`, a host name with dots, `localhost`, a mail address or a path is dropped (VI-MP then shows only the count), control characters are removed and the name is cut to 40 characters. `show_server = 0` and `show_players = 0` in `discord.ini` hide either part; the `discord_presence` switch (and `OMEGA_DISCORD=0`) still turns the whole presence off.

## Runner NG update recovery

On 18 December 2026, the stack `39fc1e5ead6558e9` failed at line 31969.
Patches 155 and 156 had invalid hunk lengths and stale context. Regenerating
both against the output of the preceding patches preserved their settings
and off switches. On Windows x64, `scripts/Build-OmegaRunnerNG.ps1 -IfChanged`
applied stack `989d043606fca60c` to `8ae22b0` with strict whitespace checks,
built the release, validated the graphics catalog and activated the slot.
Gameplay performance remains unmeasured.

On 15 December 2026, `git apply --cached --whitespace=error-all` rejected
line 22181 of `patches-271f2a3602f346fc.patch` before Cargo started. The last
hunk of `runner/patches/091-single-player-ground-and-direct-start.patch` added
only a blank line after the closing brace of `crates/larp-gpu/src/overlay/start.rs`.
Removing that hunk changed the stack hash to `2587eb608205e62d`.

On Windows x64, `scripts/Build-OmegaRunnerNG.ps1 -IfChanged` applied the corrected
stack to `8ae22b0` with strict whitespace checks, compiled the release,
ran the graphics catalog check and activated the new slot. For a similar
failure, locate the offending hunk in the source patch. The updater generates
the combined patch again on each build.

## Layout

- `third_party/runner/` is the upstream release v2026.12.04.01 (commit `9b288a70`) as it was
  published, less `apps/darner/darner.ico` and `docs/darner-logo.png`. The build puts the
  Omega icon in place of the first one, and the second one is only used by the runner's README.
  Its own `AGENTS.md`, `CLAUDE.md` and `README.md` there describe the upstream project,
  not Omega VI.
- `scripts/runner-*.patch` are Omega's changes, applied in name order on top of that copy.
- `scripts/Build-OmegaRunner.ps1` copies `third_party/runner` into its managed source
  folder (`%LOCALAPPDATA%\Omega\darner-source-<commit>`, now `darner-source-9b288a70`), checks that
  the copy is the vendored release byte for byte (its git tree, `b997374a`), applies the patches, builds
  and installs `omega.exe`. Only a checkout without `third_party/runner` still fetches
  the release from upstream's server.
- The patches and the icon are applied to a tree in the source folder's git store, not to its files,
  and the folder is checked out at that tree: git writes only the files that differ from the last
  build, so cargo compiles only the crates that changed. When nothing changed the folder is not
  touched and cargo has nothing to do. (Resetting the folder and applying every patch at each
  build rewrote the locales, which `darner-core`'s build script watches, and every crate was
  compiled again.) The managed folder's HEAD is the patched source, so `git diff` there shows only
  your own change when you make a new patch.
- The build's name (`Omega V<count> (<commit>)`, F3 and the F1 footer) is the version of the last
  commit that changed the runner: `third_party/runner`, a patch, the icon or the build script. It is
  embedded in `omega.exe` and passed to the renderer at startup. Changing the label or checking
  out an app-only patch no longer marks the GPU and HLE libraries as changed. A checkout with
  uncommitted runner changes adds `modified`. The launcher shows the newest commit.
- Normal launcher updates reuse the installed runner when its receipt has the current runner
  revision and the verified `omega.exe` hash. Force update and repair still run the builder.
  Cargo writes a timing report in the shared build cache's `cargo-timings` folder.
- Every release builds in one cache, `%LOCALAPPDATA%\Omega\darner-target`, so a new
  release recompiles only what changed. Its first build takes over the newest
  `darner-source-*\target` when no build is using it.

## Rules

- Do not edit `third_party/runner`: the build refuses a copy that differs from the
  vendored tree. Put each change in a new `scripts/runner-NN-*.patch`, with a header
  that says what it changes and why, and make it against the managed source folder after
  `Build-OmegaRunner.ps1` has applied the patches before it.
- Moving to a newer upstream release means replacing the folder with that release (less the
  same two pictures), updating `$commit`, `$release` and `$vendoredTree` in
  `Build-OmegaRunner.ps1`, and checking that every patch still applies.
- The repository policy (`xtask/src/policy.rs`) allows the folder's own file types
  (`.py`, `.cpp`, `.ini`, `.darner-root`), files up to 2 MiB, its generated offset table
  `crates/darner-loader/src/heap_sites/frame_users.rs` and the BCPack tables, which are
  the format's own constant tables. The upstream source follows the same rule: no game files.
- Building still downloads Rust crates from crates.io (`Cargo.lock` pins them).

## Moving to v2026.12.04.01 (5 December 2026)

Upstream v2026.12.04.01 is 760 commits past v2026.12.02.02. Omega's patches were ported onto it
one by one. Where upstream now does the same thing, the Omega patch was dropped:

| Patch | Now |
| --- | --- |
| 03 BCPack history | Upstream keeps the history rings itself. |
| 04 buffer index | Upstream. |
| 14, 15 sample-mask pipelines | Upstream makes the masked variants an earlier run drew with at creation (`DARNER_MASKED_EARLY`). |
| 22 indoor fog | Replaced by upstream's `DARNER_AMBIENT_AIR_ROOM`, which the patch now turns on. |
| 26, 33 frame generation | Folded into 24. |
| 32 ray-miss with RT | Upstream (`miss_left_out` keeps the miss pass when rays are found). |
| 46 fresh TLAS buffers | Upstream (`DARNER_HW_RT_TLAS_FRESH`), with PR #279, which stops two thin-list workers from making the GPU trace an unbuilt TLAS. |

Patch 31 (Series X 1920x1080 output) now uses upstream's output-sized UI pool; upstream alone still
refuses outputs under 1440 lines. Patches 53-57 were added with the move: 53 recovers the frame
generation multiplier, 54-57 are Codex's opt-in write-watch, RAM, VRAM and TLAS-view changes.

### GPU defaults (patch 92)

Patch 92 turns on three GPU-side changes that upstream 0.7.3 ships off or never
trims, each with an off switch: narrower barrier waits
(`OMEGA_SCOPED_BARRIERS=0` off), batched texture detiling
(`OMEGA_BATCH_DETILE=0` off), and freeing the standby Super Resolution
feature while the card is at 90 % of its memory budget, which stops 4K spill
into PC memory (`OMEGA_SR_STANDBY_SQUEEZE=0` off). Untimed: the owner tests
it in play; if a flicker or stall appears, set the switch to 0 and report which.

### Finer early submission (patch 93)

Patch 93 makes send-as-prepared split a submission into up to 3 groups of
256-weight steps whatever the CPU's thread count (upstream uses 2 groups and
512 on 12 threads or fewer), to cut the 2.6 ms a frame the card idles waiting
for an unsent submission at 4K. `OMEGA_SEND_FINE=0` restores upstream values;
`LARP_SEND_AS_PREPARED_PARTS` and `..._MIN_WEIGHT` still override. Untimed.

### Idle-gap patches 101-103 (overnight 16 December)

Three patches from the FPS revamp plan (card idle gaps, no picture change).
Each change has an off switch (`NAME=0`). Untimed; the owner tests in play.

- **101 Reflex queue ahead** (`OMEGA_REFLEX_AHEAD=0` off): when both queues
  sat empty for part of the last frame, the frame-start sleep is shortened by
  that idle time (at most 2 ms and half the sleep) so recording queues ahead
  of the card. Bounded, one tick in three at most; may add up to a frame of
  input latency. Frame generation and XeLL keep the driver's pacing.
- **102 Copy queue gaps**: `OMEGA_COPY_EARLY_SIGNAL=0` signals the final copy
  before heap-upload bookkeeping; `OMEGA_COPY_LATE_WAIT=0` checks tile and heap
  scatter fences just before the copy list is submitted, saving a queue wait
  when graphics finished meanwhile. `OMEGA_COPY_TWIN_EDGES=1` (opt-in, off by
  default) trims partly synchronized depth-twin copies.
- **103 Sharpen scope and thin boost**: `OMEGA_4K_SHARPEN_SYNC=0` restores
  the wider sync scope around the RCAS dispatch; `OMEGA_THIN_EARLY_BOOST=0`
  stops boosting a thin-list owner's priority before its list closes.

### Shader and decode fixes (patches 149 and 202-206, 21 December)

- **202 Shader exchange off**: `LARP_PINGPONG_EXCHANGE` is now off unless set
  to `1`. Upstream turned it off after reports of doubled and smeared
  reflections on Wave32 NVIDIA cards. Omega's parked-car runs showed no
  visible difference. The same patch stops a read-only load from moving above the
  barrier it depends on, so the option is also safer when turned on.
- **203 Material mask**: the replacement for `CS_GenerateMaterialMasks`
  squares the specular color before the curve, `x² (2 - x²)`, as the title's
  own shader does.
- **204 Ray hits**: triangle and instance values are read from a finished ray
  query only when it hit something. Reading them after a miss is not allowed
  by DirectX and could return anything.
- **149 Secondary mip bias**: now opt-in with `OMEGA_SECONDARY_MIP_BIAS=1`,
  because it makes dot patterns on fine grilles and cloth
  ([measurement](performance.md#parked-car-before-and-after--21-december-2026)).
- **205 Private data lock** and **206 Shadow compare** cut processor work:
  a lock that most calls no longer need, and a faster search for changed
  bytes in shadowed buffers. No separate timing exists.

202 and 204 change what the translator writes, so `shaderCacheRevision` in
`runner/manifest.json` went up. The first start after this update prepares
the shaders again.

### Reflection tuning off by default (patch 208, 22 December)

`OMEGA_RT_DENOISE` and `OMEGA_RT_DENOISE_HISTORY` are off unless set to `1`,
so the title keeps its own reflection denoising, history and trace distance.
Before, both were on unless set to `0`. `OMEGA_THIN_PROBES` still needs
`OMEGA_RT_DENOISE=1`: Ultra global illumination on its own runs with all its
probes.
