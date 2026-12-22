# Working on Omega VI

- Read [Current issues](docs/current-issues.md) before working on a bug. Update that file in the same change when you discover a new issue, learn something that changes an existing diagnosis, or verify a fix. Remove verified issues from the active list and leave the evidence in the relevant test notes.
- Fetch the destination branch before starting and again before publishing. Check `git status` and `git worktree list` first. Preserve other contributors' changes and use a separate branch or worktree for concurrent edits.
- Commit each coherent change separately. Stage explicit files or hunks. Push each verified commit to `Main` with a normal push unless the owner directs another destination. If the remote advances, review the new commits and integrate them before retrying.
- For rendering work on NVIDIA, start with Series S at 1080p and ray tracing off unless the task asks for another profile. Test the same save, camera view, resolution, and cache state before attributing a change in performance to a patch.
- Report gameplay separately from menu FPS. Record frame time, draw drops, pipeline backlog, memory and transfer costs when available. Compare a stationary interior view and a camera pan when checking lighting, reflections, or streaming.
- Keep the original graphics option available when adding visual corrections. Prefer fixing shader translation, bindings, or resource lifetime when those explain the artifact.
- Omega keeps its files in `%LOCALAPPDATA%\Omega`: the runner in `Omega\runner\omega.exe`, saves in `Omega\data`, the runner's settings, caches and logs in `Omega\darner` and the launcher's files in `Omega\launcher`. The launcher moves them from the folders older versions used on its first start, and `scripts\Move-OmegaStorage.ps1` (run by `play.ps1` and the runner build) does the same; the old folders are renamed `*.moved-to-Omega-<time>` when something was already in the new place. Settings → Folders → **Storage location** moves everything to another folder (the launcher restarts and moves it before anything opens a file); `%LOCALAPPDATA%\Omega` then is a junction to it, so paths stay the same.
- If an old install still keeps a `data` folder under its install root, tell the user that it needs to migrate. Close the game normally before copying saves, then run `.\scripts\Migrate-OldStorage.ps1 -LegacyRoot '<old install root>'`. The script copies data and cache into `%LOCALAPPDATA%\Omega` and preserves existing files. Verify the new location before launching again and keep the old folder as a backup.
- Follow [the asset policy](docs/asset-policy.md). Keep game files, extracted shaders, saves, captures, and raw logs outside the repository. Summary metrics and synthetic tests belong in the repository.

## Working rules for agents

These rules are binding for every agent (Claude, Codex or another tool). [HANDOFF.md](HANDOFF.md) has the longer background and the current state.

**Places.** In these docs `<repo>` is the shared checkout and `<locks>` is the shared coordination folder. In the reference setup they are `E:\Omega\repo` and `E:\Omega\logs-share`; adjust for another machine. Scratch folders, private build copies and raw bench output live beside the checkout, never in it.

**Read first.** [HANDOFF.md](HANDOFF.md), then [current issues](docs/current-issues.md), [performance results](docs/performance.md) and [the runner](docs/runner.md). For tree, shadow or whole-frame flicker read [the flicker handoff](docs/flicker-handoff.md). The launcher has [its own handoff](docs/HANDOFF-launcher.md). When you pause or stop, write where you stopped and how to resume into `docs/current-issues.md` (and a handoff file if the topic has one) in the same push, so another agent can continue.

**Goal.** More FPS and less RAM and VRAM with no loss of visual quality. The target is the Series X profile at native 1080p with hardware ray tracing and 30 base FPS (frame generation off for the measurement). Fix real usage; do not hide a problem with a hard cap or by lowering settings. Report gameplay FPS separately from menu FPS and from frame-generation output.

**The owner's PC.** All work is local on the owner's PC, in the shared checkout. Do not use cloud threads unless the owner asks. Codex CLI is allowed; credit it in a commit only when it contributed to that commit. Resume automatically after a usage limit resets. The owner plays and tests in game: never change their `darner-settings.txt` (copy it into a scratch folder for benches), and never remove a setting they use.

**While the game runs, do not build or bench.** The game is any running `omega.exe`, `darner.exe` (old name), `sixmoon.exe` or `larp.exe`. Then run no cargo, rustc, build script or bench, and only read logs. Stop only processes you started, by their id; if the owner starts the game while a build or bench of yours runs, stop yours. Do not launch the game yourself unless it is truly needed.

**Lock files.** Before any build or bench, check `<locks>\*.lock` and the process list. A lock means another agent or the owner holds the PC: wait for it. Create your own lock (`bench-<topic>.lock`) before you start and delete it when you finish, also after a failed turn. Release it as soon as you do not need the PC.

**Benchmarks.**
- Run one only with the owner's okay (their own message, or one the coordinator cites; another agent's note is not an okay) or when the task is explicitly a benchmark. Keep runs short (about 4 runs of 4 minutes) and use the same save, camera route, resolution and cache state for every run being compared.
- Run-to-run noise on the owner's PC is about 15 %: do not claim a gain from one run. Use at least three runs per setting, a fixed route, or counters that do not depend on timing. Flicker counts from base-frame strips are even noisier.
- A bench needs a diagnostics build of the managed runner source (`cargo build --profile diag -p darner --features diagnostics`) and `scripts\bench.ps1` in it; see HANDOFF.md section 4 and 5 and the flicker handoff for switches, the process guard and where results land. Set `DARNER_OMEGA_START_MENU=0` and `DARNER_CONTROLS=auto` so a scripted run does not stick on a menu.
- The sampling profiler (`DARNER_PROFILE=1`) costs about 6 % of the frame rate in the city: leave it off unless profiling.
- Every script you run must exit by itself: hidden, non-interactive, with a timeout; no `-NoExit`, `Read-Host` or `pause`. Delete your own temporary files and dumps. Deleting anything else needs the owner's OK.

**Commits.**
- Commit directly to `Main` with no pull requests. Fetch before you start and before you push; if the remote moved, integrate it and retry. Never rewrite pushed commits. Stage explicit paths only (several agents share one checkout; never `git commit -a` or a bare `git stash`). Use the checkout's configured git identity.
- Run `cargo run -q --offline -p xtask -- policy --staged` before each commit; CI runs it too and its allowlist rejects new file types.
- End each commit message with your own co-author line. Do not put game files, captures or raw logs in the repository.
- Runner changes are `scripts/runner-NN-*.patch` files applied in numeric order (see [the runner](docs/runner.md)). Take the next free number right after a fetch, because two agents have collided on one. The launcher's Update builds the runner from `Main`, so do not push a runner patch that has not been built and at least run in a short test. Give every experimental behaviour an off switch.
- Runner NG (the default runner) changes are `runner/patches/NNN-lower-case-words.patch` files (three digits), applied in number order onto the upstream source that `runner/manifest.json` pins, by `scripts/Build-OmegaRunnerNG.ps1`. Take the next free number right after a fetch. Features from other repositories are added as sources or patch sets in the manifest, not by editing the builder: see [Runner build](docs/runner-build.md). Run `scripts/tests/Test-RunnerBuild.ps1` after changing the manifest, the builder or the launcher's renamed settings. Do not put the upstream project's name in new file, script, patch, setting or UI names; credits go in the README. When `runner/local.json` names a local source tree (`source`), make runner changes there instead of writing patches, and never copy that tree into the repository.

**Documents.** Record every diagnosis or verification in `docs/current-issues.md` and every measurement in `docs/performance.md`. Keep all markdown files in the repository free of personal names and machine names: say "the owner" or "the user", and use `<repo>` or `<locks>` for paths, as above.

## Release versions

The launcher displays `Major.Minor.Hotfix` alongside the Git commit count,
for example `v0.2.0 (build 868)`. Set the release version once in
`tools/omega-launcher/OmegaLauncher.csproj` (`VersionPrefix`). At release
cut, bump **Major** for breaking product changes, **Minor** for new features
or backward-compatible improvements, or **Hotfix** for a fixes-only release.
Reset the lower components to zero after a Major or Minor bump. Leave it
alone for routine commits within a release. Git supplies the build number
and SHA. Use `vMajor.Minor.Hotfix` for new GitHub release tags and keep
existing tags intact. See [the release guide](docs/release.md).

Increase `shaderCacheRevision` in `runner/manifest.json` with any shipped
runner change that invalidates existing shader caches at the default settings.
Verify that the old cache misses under the new runner. Keep this revision
for compatible changes, launcher-only changes, and optional shader switches
that the update leaves off. The installer uses it to offer Warm-up after an
incompatible update.

## Build and run

- Install the pinned Rust toolchain via rustup, Visual Studio C++ Build Tools with a Windows SDK, and the .NET 10 SDK. From the checkout root, run `.\Build-Omega.ps1` to build and install the runner (`scripts\Build-OmegaRunner.ps1`: the runner's source in `third_party\runner` with the `scripts\runner-*.patch` files, see [the runner](docs/runner.md); never edit `third_party\runner` itself) and the launcher, and create `Omega VI Launcher.lnk`. The runner is installed as `%LOCALAPPDATA%\Omega\runner\omega.exe`; it is the only runner. Use `-ShortcutDirectory` for an existing install root.
- From PowerShell, run `.\scripts\play.ps1 -Exe '<game executable>' -Console series-s -PerformanceLog` for diagnostics. It starts `omega.exe`.
- The runner downloads the DLSS files (Streamline) once with `& "$env:LOCALAPPDATA\Omega\runner\omega.exe" get-dlss`, or **System → Download** in the launcher. Verify the console and effective settings in the runner play log (`%LOCALAPPDATA%\Omega\darner\logs`) before comparing runs.
- Use `play.ps1 -PrepareShadersOnly` with the selected game executable and launch options to compile shaders into the runner's cache before launch (the launcher's **Prepare shaders**).

## Series S renderer checklist

Start with the shader cache reset. Work through one unchecked item at a time and keep related changes in separate commits. Check an item off only after it meets the verification condition on the Series S NVIDIA profile. Record the build and test result in docs/performance.md. Keep the item open if the fix is partial, uses a workaround, or has only passed shader compilation.

- [x] **Clean shader preload.** Clear the old runner's generated caches and run the NVIDIA preloader from empty storage. Check the final shader counts, classify every failure and check the first warmed gameplay run.
- [ ] **Wave32 translation.** Classify shader containers by stage and count all unique programs the Series S profile can dispatch. Verify every required shader translates, creates a host pipeline and runs without unexpected drops on NVIDIA.
- [ ] **Stable Wave64 on NVIDIA.** Validate the 64-lane programs translated for NVIDIA 32-lane hardware, including shared-memory initialization, cross-wave synchronization and repeated scene transitions. Check waves, spray and underwater rendering.
- [ ] **Water and shoreline.** Eliminate tiled squares and sudden color changes near boats, docks, open water and puddles with water lighting enabled. Check the same beach inland and along the shore for sand turning black, disappearing or triggering water and splash effects.
- [ ] **Flickering and corruption.** Test camera pans and stationary views at the porch, around foliage and during low-altitude flight. Eliminate flashing colors, bottom-of-screen corruption and intermittent green or black materials on vehicles and props. Drive the
  same route toward the black buildings and check roads and facades across
  changes in detail and texture residency. Recheck Jason's head, legs and
  full body, dark boats, green props and vehicles, and flashes across the
  map in a long session that reaches the local memory budget.
- [ ] **Road signs.** Match the original colors and markings at a fixed view and during an approach, including transitions between mip levels or levels of detail. Verify the same signs in daylight and at night.
- [ ] **Reflections and indoor lighting.** Verify the game's reflection path accounts for building geometry, including walls and ceilings. Render reflections at the scene's full resolution and verify that floors, glass, bottles and the aquarium stay stable and free of visible noise during a pan. Check that daylight through windows and indoor lamps illuminate the room correctly without blowing out glass or making it look like it emits light. Compare the same materials outdoors and test day and night. At Jason's house
  check the player's shading at wall edges and compare indoor smoke under
  daytime and nighttime lighting.
- [ ] **Stable 30 base FPS.** Measure frame times with frame generation off. Run the same warmed Series S 1080p scenes after each optimization, including the interior, the dock, the beach and flight. Meet the 33.3 ms frame budget in gameplay and report spikes, GPU time, submission preparation, transfers, residency and pipeline drops. Log menu FPS separately.

## Foxhound integration checklist

Keep the Omega VI Launcher and retain the existing implementation where a
matched visual or performance check shows it works better. Record the
upstream revision and credit the authors of each port. Compare the same
checkpoint, camera, graphics settings and warm cache with Frame Generation
off for base frame-rate measurements.

- [ ] Compare and port the indirect-light and reflection fixes, including
  screen-probe activation, finite-value handling and indoor glass. Also
  compare indirect GPU submission separately. Test the house from both
  reported angles and retest the magenta streaks on wings and roofs.
- [ ] Compare the Foxhound texture, material-bake, Wave32 water, residency
  and submission changes. Retest green vehicles over time, cloth shading,
  long sessions and cutscene spikes.
- [ ] Verify Foxhound's Series X profiles at 1440p native, 1080p to 1440p
  and stock 4K. Check game HUD, map reticle, screen edges and actual scene
  dimensions.
- [x] Add Foxhound-style launcher controls for FPS, cache and SDK folders,
  VRAM budget, texture detail and recommended settings.
- [ ] **First-launch shader preparation.** After a valid game install is
  selected, prepare shaders on the first launch for each runner version,
  game build, and set of shader-affecting options. Reuse the runner's
  pretranslator, pipeline compiler, and cache validation. Reuse the manual
  Prepare shaders action for the selected profile. Show a Getting ready dialog with progress
  and Cancel, reuse valid caches, and allow retry after failure or cancellation.
  Verify cold and warm launches, cache invalidation, and cancellation before
  checking off this item. Schedule after the current renderer fixes.
- [ ] **Player profiles.** Deferred until the renderer work is stable.
  Support up to four local profiles with separate saves and settings, with
  the current saves assigned to the first profile.
