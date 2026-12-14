# The runner

Omega VI's default runner is described below. The Darner-based runner is
available under **About → Legacy runner**. Build it with `./Build-Omega.ps1 -Legacy`.

## Omega Runner NG

Omega uses [Vodka v0.6.3](https://github.com/skuza-oss/vodka/releases/tag/v0.6.3)
by skuza-oss at commit b41937665944205050d39aca516887a53b2796c9 under GPL-3.0.
Omega also selectively ports the first-person FOV and shader-cache write
fallback from [Vodka v0.7.1](https://github.com/skuza-oss/vodka/commit/0585b4086b34ce767e0e2e16274ddab240ceba9a),
authored by skuza-oss. The base stays on v0.6.3; the broader v0.7.1 changes
are not included.
With the game closed, run `./Build-Omega.ps1` in PowerShell to build the
runner and launcher. To build only the runner, use
`./scripts/Build-OmegaVodka.ps1`. Pass `-Upstream` for a local checkout at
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

Enable each multiplayer mod in Mods to show its own start-screen tile.
Choose **Kerosene MP → Co-op MP** on the runner's start screen to open
**Host lobby** or **Join lobby**. Type or paste the six-character code in
the code field to join. **Host lobby** resumes co-op Story from the host's local
`kerosene-mp-saves` folder inside the active Omega profile. **Join** uses
a temporary guest save folder that is discarded after the session.
**Continue** uses the profile's personal story saves and starts without
the multiplayer addon. At first host launch Omega can copy a local
**Building a Life** checkpoint into the co-op profile. If that checkpoint is unavailable, use **Mods → Kerosene
Multiplayer** to pick the story save from just after Lucia leaves prison. A prepared checkpoint under
`kerosene-mp-chapter1\<title ID>\saves` is also supported. Existing co-op
saves take precedence. Omega prepares its own autosave from the selected
checkpoint when the co-op profile has no autosave yet. The tile switches
sessions so the title opens the co-op save folder with the same graphics,
input, and launcher settings.

Choose **Kerosene MP → Sandbox MP** to host or join a multiplayer
Sandbox lobby. Sandbox needs the Kerosene Multiplayer addon and a compatible
checkpoint. Each session starts from a fresh copy of the fixed checkpoint,
and any story saves created during play are discarded at exit. Sandbox
and co-op guests retain their own game-written Player profile so the
title can remember completed setup across launches. Sandbox runs
without achievement mods. Home tracks Sandbox MP and Co-op MP separately
and includes both in the total. Both multiplayer
modes use the active profile's graphics and controls and carry over the
latest Kerosene menu settings.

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
installation. When 4 Players Co-op supplies the active ScriptHook core,
the launcher preserves it. **Mods → Check for updates** shows available
versions and offers per-mod updates.

Phone captures save to the in-game gallery and also export a JPEG copy
per capture. Photo Studio exports PNGs. Both use
`Pictures\Omega VI\<Game Name>` by default. To change the export path,
use **Settings → Folders → Photo exports** before launching the game.

Use **Mods → Custom mods → Open folder** to open
`%LOCALAPPDATA%\Omega\custom-mods`. Place compatible native `.asi` or `.dll`
plugins directly inside. The launcher lists files it finds, and Omega
checks the folder on the next story launch after checking its normal mod
folders. VI-MP sessions skip the custom folder.

The preview runner's start screen can use local tile artwork. In About, click
**Omega VI Launcher** five times quickly to reveal **Debug settings**. Import a ZIP made
from the `menu-art` folder, or containing its BMP files at the archive root.
The launcher accepts only recognized 24-bit BMP filenames and stores them in
`%LOCALAPPDATA%\Omega\menu-art`; matching names replace existing files and
unmatched files stay. Toggle **Use local menu art** off to use the runner's
built-in artwork. Supported names are `continue.bmp`, `vi-mp.bmp`,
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

Use the Legacy launcher for comparison while verifying the start screen,
F1, F3 and multiplayer in the default runner.
Compare the same scene and graphics settings with Frame
Generation off before attributing FPS or rendering changes to the port.

On 13 December at 23:06, Runner NG build 54b9ff46 loaded all six prompt
styles and reached a Kerosene Sandbox play session. The earlier build
aborted on its first live icon movie because the slot array was still
sized for four styles. The repaired array is sized from the style list.
The headless prompt suite also covered all six styles.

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
