# The runner

Omega VI's runner, `omega.exe`, is built from the source of Darner (GPL-3.0,
`https://git.gtahub.st/TrustNo1/Darner`) with Omega's changes; the credits are in the README. Its source is part of this repository, so a build never
depends on another server being up.

## Vodka preview

The preview uses [Vodka v0.6.3](https://github.com/skuza-oss/vodka/releases/tag/v0.6.3)
by skuza-oss at commit b41937665944205050d39aca516887a53b2796c9 under
GPL-3.0. It retains the upstream renderer and replacement shaders.
With the game closed, run `./Build-Omega.ps1 -VodkaPreview` in PowerShell
to build the preview and launcher. To build only the preview, run
`./scripts/Build-OmegaVodka.ps1`.
Pass `-Upstream` to use an existing checkout at the pinned commit and
`-RuntimeDirectory` to reuse an existing copy of the runtime files.

Select **Open Vodka Preview Launcher** on the standard launcher's Home
page. The separate launcher always starts and warms up the Vodka runner.
Its preferences and logs are stored under `%LOCALAPPDATA%\Omega\vodka\launcher`.
On first open it borrows the game folder and console selection from the
standard launcher. System → Update builds the runner for the launcher
that opened it and checks the preview files before reusing the build.
Repair requests a full rebuild.
The preview has its own `omega.exe` and runtime directory under
`%LOCALAPPDATA%\Omega\vodka-runner`. Its settings and cache are under
`%LOCALAPPDATA%\Omega\vodka`. On the first preview launch for a title,
the launcher copies its Omega saves and persistent storage into that
preview folder. Further save changes stay in the profile where they were
made. The launcher publishes the exact graphics choices from the preview
runner under Omega's settings categories and Game quality. F1 opens these options in
the game, F3 shows base frame timings, and F11 switches fullscreen. The
Warm-up page can prepare the preview's shaders and show its live progress.
The preview includes the Omega skyline, Continue, GitHub and Settings start
tiles and waits for queued shaders before Continue opens the game menu.
Use mouse, keyboard or controller. Alt+Enter is ignored. The preview leaves first-person controls to mods.

Preview Settings sorts the pinned runner's graphics options into Omega's existing
categories and **Game quality**. Preview shows the settings its runner
supports. Its launcher and F1 use the same preview bindings file.
F1 shows all 109 graphics rows, including output resolution. Both F1 and
the launcher write the next resolution to `output.txt`. A change takes
effect when the launcher starts the game again. The separate hardware
RT switch lives in the launcher. The two 1080p presets set hardware RT,
Ray Reconstruction and DLSS Native or Balanced and disable frame generation.
The Home page has Quick Settings for the preview runner and a Play time
card with a per-save breakdown. The preview copies the original meter
only when it imports a title's saves. Subsequent time stays in each
profile. F1 also shows the active profile's total and time for the current save.

In the preview's Mods page, enable Kerosene and Kerosene MP before a
story launch. In the start screen, Kerosene MP continues into the game.
The in-game Kerosene menu controls when its multiplayer connects.
The **Load VI-MP** switch selects a separate freeroam save folder and
ViceHook for the next launch. The VI-MP start-screen page opens the
VI-MP client for server selection. The two multiplayer mods use separate
directories and load in separate sessions.

The expanded F3 view reports preparation, copy time, GPU waits, draws,
drops, render sizes, upscaler, CPU and memory. The F3 panel uses Omega's font, colours and compact stat rows. Some counter groups differ from the original because this runner exposes different measurements. Set
`LARP_OVERLAY_THEME=ember` to use the upstream style.

Shader preparation applies the same replacement eligibility checks as
gameplay, including the fallback for a replacement with its own interface.
Set `OMEGA_WARM_REPLACEMENTS=0` to compare with the original preloader.
Look for `shader skipped` and `pipeline refused` in the warm-up log to
distinguish translation failures from host pipeline creation failures.

Keep the preview opt-in until the start screen, F1, F3, multiplayer,
mods and other runner-specific options have been checked in game.
Compare the same scene and graphics settings on the preview with Frame
Generation off before attributing FPS or rendering changes to the port.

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
