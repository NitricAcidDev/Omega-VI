# Handoff: Whiplash port into the classic NVIDIA runner

State on 3 Dec 2026. This covers the **classic** NVIDIA runner (VIctory-NVIDIA pinned at
`8fc22547`, built by `scripts/Build-OmegaNvidia.ps1`). The Darner-based runner
(`scripts/Build-OmegaDarner.ps1`, `scripts/darner-*.patch`) is separate and already has its own
F1 menu, stats panel and folder settings from Darner itself.

## What Whiplash is

Whiplash is a GPL-3.0 build of VIctory (after VIctory `13091f6e`), in `E:\Whiplash`
(`Whiplash-NVIDIA`, `Whiplash-AMD`, `Whiplash-Launcher`). It is credited in `CREDITS.md`
("Code adapted from other projects") and in the code comments of each ported piece.

## What was ported (three patches, applied by Build-OmegaNvidia.ps1)

The patches go after `nvidia-native-1080p.patch` and the send stage patch, and before
`nvidia-state-cache.patch` and the safe defaults patch. The undo list has them in reverse.

1. `scripts/nvidia-output-and-folders.patch`
   - `VICTORY_OUTPUT=WxH` (Series X only; Series S ignores it and logs why) and
     `VICTORY_RENDER_SCALE=0.5..1.0`, with Whiplash's names and meaning. The parsing and patch
     sites come from Whiplash-AMD's `resolution.rs`, now `crates/victory-loader/src/resolution.rs`.
   - Routing in `apps/victory/src/run.rs`: `2560x1440` uses DexNom's 1440p image patch
     (`native_1440p::prepare_output`). `3840x2160` is the stock output. `1920x1080`, `1280x720` and
     `1664x936` (and `VICTORY_MENU_RES=1080`, which sets `VICTORY_NATIVE_1080P=1`) use Whiplash's
     patch after mapping: the OUTPUT site (+0x224352b, settings size to screen size) and the
     POOL_CHECK site (+0x247af25, the back buffer pool keeps its stock 64 MB and its check is
     jumped). The test `the_output_sites_are_the_retail_images` checks the sites against the retail
     exe (set `VICTORY_DISPLAY_PROFILE_TEST_IMAGE`).
   - **Do not route 1080p back through the 1440p image patch.** That made Series X stop 3 s in
     (exit 0x80000003, the title's allocator `int3` at +0x56a2afd under its back buffer setup
     +0x247aeb6). The patch shrank the buffer pool to 1080p while the title still made 2560x1440
     buffers. `VICTORY_OUTPUT_ROUTE=image` brings that route back for testing only (fix 42f4561).
   - With DLSS on, the DLSS mode sets the render size and `VICTORY_RENDER_SCALE` is ignored.
   - `VICTORY_SHADER_CACHE_DIR`: the folder for `shaders` and `pipelines`
     (`Config::shader_dir` in `crates/victory-core/src/config.rs`). Unset means the cache folder.
     `play.rs` keeps it from the environment (the KEPT list).

2. `scripts/nvidia-whiplash-shaders.patch`
   - Two translator fixes from Whiplash: one interpolation mode per signature row
     (`container::same_mode_per_row`), and the level query (op 81) reading only its spatial
     coordinates. With both on, 48 more of the title's shaders validate in the census.
   - **Off by default since b36bbea (V204)**: they run only with `VICTORY_WHIPLASH_SHADERS=1`,
     which is part of the shader cache key (`crates/victory-gpu/src/shader_cache.rs`). Reason:
     NitricAcidDev's Series S runs flickered (walls and arms black every other frame). These fixes were
     the only active part of the port there, and the shaders they unlock then draw. NitricAcidDev has not
     yet said whether V204 stopped the flicker. If it still flickers with them off, the cause is
     elsewhere.

3. `scripts/nvidia-menu-groups.patch`
   - The F1 menu in Whiplash's layout (`crates/victory-gpu/src/host/menu.rs`): group headings
     (Graphics, Frame rate, Ray tracing and lighting, Water and effects, Overlay, Keyboard and
     mouse, Folders, Advanced, Advanced: command submission), a help area with up to 3 lines per
     row, 80x26 cells, and an apostrophe glyph in `font.rs`.
   - Ray tracing rows: `VICTORY_BVH_BUILDER`, `VICTORY_RT_RESOLVE` (ray resolve without the BVH;
     turning it on clears `VICTORY_AMBIENT`, `VICTORY_AMBIENT_AIR` and `VICTORY_AMBIENT_SPECULAR`,
     and turning it off sets back `0.8`, `1.5` and unset, through the row's `ties`),
     `VICTORY_ACTIVATE_RAYS` (unset = on), `VICTORY_BVH_QUARANTINE`.
   - Folder rows (Enter opens Explorer): `VICTORY_GAME_DIR`, `VICTORY_DATA_DIR`,
     `VICTORY_CACHE_DIR`, `VICTORY_SHADER_CACHE_DIR`, `VICTORY_HOME`, filled from `run.rs` through
     `victory_hle::set_menu_folders`. The folders are changed in the launcher or
     `victory-settings.txt`, not in F1.
   - It also holds the rows other threads added in the old layout: `VICTORY_SEND_STAGE` and
     `VICTORY_MENU_RES=1080`. **A patch that changes menu.rs must be made on top of this one**,
     in the `item(GROUP, var, label, values, [help; 3])` form.

## Settings spec

`docs/nvidia-settings.md`, section "Settings file": every key with type, default, allowed
values and live or restart, grouped by the launcher's Settings page sections. It also explains
`VICTORY_OUTPUT`, `VICTORY_RENDER_SCALE`, `VICTORY_RT_RESOLVE` and `VICTORY_WHIPLASH_SHADERS`.
Keep it in step when a key is added. The launcher's `tools/omega-launcher/ui/catalog.js` reads
the same names.

## How to change these patches

- Work in a private copy, never in the shared source `%LOCALAPPDATA%\victory\nvidia-source-8fc22547`
  (other threads build there). Mine is `E:\Omega\whiplash-runner` (a clone at `8fc22547`), with
  `E:\Omega\whiplash-repo` as a private clone of this repo.
- Prep a copy: `git -C <copy> reset --hard 8fc2254; git -C <copy> clean -fd`, then run
  `Build-OmegaNvidia.ps1 -SourceDir <copy> -OverwriteSourceChanges`, or a local copy of it cut
  before the "Omega version" step (`scripts/Prep-OmegaNvidia.local.ps1`, untracked) with the
  apply list stopped before `$outputFoldersPatch`. Commit that as a base, `git apply` the three
  patches one at a time (commit each), edit, then regenerate each patch with `git diff` between
  the commits. Then do a clean full prep and check that the tree matches.
- "Could not undo: nvidia-menu-groups.patch" during a build is expected after a patch changed:
  the script resets the source to the pinned commit and applies everything again.
- Build hidden, with a time limit, and never with `-NoExit` or a visible window (NitricAcidDev had 20
  terminals open):
  `timeout 900 powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts\Build-OmegaNvidia.ps1 -SourceDir <copy> -OverwriteSourceChanges > log 2>&1`.
  Calling it from PowerShell with `2>&1` fails, because cargo's stderr is treated as an error.
  The script installs to `%LOCALAPPDATA%\victory\nvidia-runner\omega-options-v1\victory.exe`
  (`victory.next` if the game runs). The F1 footer shows `V<commit count> (<commit>)`.
- Tests: `cargo test -p victory-gpu menu`, `cargo test -p victory-shader container`, and
  `VICTORY_DISPLAY_PROFILE_TEST_IMAGE="E:/GTA6 Dump/game_scarlett_master.exe" cargo test -p victory`.
- Pushing from a second clone needs `git config credential.https://github.com.username NitricAcidDev`,
  or Git Credential Manager waits for a sign-in.
- Crash reports from the game are in `%LOCALAPPDATA%\victory\data\7952987A\crashes.log` (the
  play logs often show nothing). Symbols: dbghelp `SymFromAddrW` on `target\release\victory.pdb`.
- No game launches for measuring: NitricAcidDev plays and judges. Rebase onto `origin/Main` before
  pushing and push straight to `Main`. Commits have NitricAcidDev as author, plus the co-author trailer
  of whoever helped.

## Open items

- NitricAcidDev has not yet tested V204: did the black flicker stop with `VICTORY_WHIPLASH_SHADERS` off?
- The Series X outputs `1920x1080`, `1280x720` and `1664x936` through Whiplash's patch have not
  been played. The Series X start at 1440p on an older build (3 Dec, 00:10) died with nothing in
  `crashes.log`. That is not explained.
- Not ported from Whiplash (too large or risky): its larger `ambient.rs`, its residency changes,
  and its FFX scale and upscaler picker switches.
- The Darner runner already has a menu, a stats panel and folder settings of its own. Port Omega
  pieces to it as `scripts/darner-*.patch`; that work belongs to the Darner thread, so take the
  next free number.
