# Working on Omega VI

- Read [Current issues](docs/current-issues.md) before working on a bug. Update that file in the same change when you discover a new issue, learn something that changes an existing diagnosis, or verify a fix. Remove verified issues from the active list and leave the evidence in the relevant test notes.
- Fetch the destination branch before starting and again before publishing. Check `git status` and `git worktree list` first. Preserve other contributors' changes and use a separate branch or worktree for concurrent edits.
- Commit each coherent change separately. Stage explicit files or hunks. Push each verified commit to `Main` with a normal push unless the owner directs another destination. If the remote advances, review the new commits and integrate them before retrying.
- For rendering work on NVIDIA, start with Series S at 1080p and ray tracing off unless the task asks for another profile. Test the same save, camera view, resolution, and cache state before attributing a change in performance to a patch.
- Report gameplay separately from menu FPS. Record frame time, draw drops, pipeline backlog, memory and transfer costs when available. Compare a stationary interior view and a camera pan when checking lighting, reflections, or streaming.
- Keep the original graphics option available when adding visual corrections. Prefer fixing shader translation, bindings, or resource lifetime when those explain the artifact.
- Omega keeps its files in `%LOCALAPPDATA%\Omega` (runners, saves, caches), Darner's home in `Omega\darner` and the launcher's files in `Omega\launcher`. The launcher moves them from the old `victory`, `darner` and `Omega Launcher` folders on its first start, and `scripts\Move-OmegaStorage.ps1` (run by `play.ps1` and the runner build) does the same; the old folders are renamed `*.moved-to-Omega-<time>` when something was already in the new place. Settings → Folders → **Storage location** moves everything to another folder (the launcher restarts and moves it before anything opens a file); `%LOCALAPPDATA%\Omega` then is a junction to it, so paths stay the same.
- If Victory still uses the old `data` folder under its install root, tell the user that it needs to migrate. Close Victory normally before copying saves, then run `.\scripts\Migrate-VictoryStorage.ps1 -LegacyRoot '<old install root>'`. The script copies data and cache into `%LOCALAPPDATA%\Omega` and preserves existing files. Verify the new location before launching again and keep the old folder as a backup.
- Follow [the asset policy](docs/asset-policy.md). Keep game files, extracted shaders, saves, captures, and raw logs outside the repository. Summary metrics and synthetic tests belong in the repository.

## Build and run

- Install the pinned Rust toolchain via rustup, Visual Studio C++ Build Tools with a Windows SDK, and the .NET 10 SDK. From the checkout root, run `.\Build-Victory.ps1` to build and install the Darner runner (`scripts\Build-OmegaDarner.ps1`: Darner's source in `third_party\darner` with the `scripts\darner-*.patch` files, see [the Darner runner](docs/darner-runner.md); never edit `third_party\darner` itself) and the launcher, and create `Omega VI Launcher.lnk`. Darner is the default and the launcher's only runner. Add `-Diagnostics` or `-Victory` to also build this checkout's own `victory.exe`. Use `-ShortcutDirectory` for an existing install root.
- From PowerShell, run `.\scripts\play.ps1 -Exe '<game executable>' -Console series-s -PerformanceLog` for diagnostics. It starts Darner; `-Runner victory -Build diag` starts this checkout's own runner instead.
- Darner downloads the DLSS files (Streamline) once with `& "$env:LOCALAPPDATA\Omega\darner-runner\omega-v1\darner.exe" get-dlss`, or **System → Download** in the launcher. The classic NVIDIA runner (`.\scripts\Build-OmegaNvidia.ps1`, `play.ps1 -Runner classic`) is kept only for comparisons and is no longer offered in the launcher. Verify the console and effective settings in the Darner play log (`%LOCALAPPDATA%\Omega\darner\logs`) before comparing runs.
- Pass `-TrainerGameDirectory '<Xbox game folder>'` to the NVIDIA build to install the pinned ScriptHook VI trainer if it is missing. Use `play.ps1 -Nvidia -PreloadShaders` with the selected game executable and launch options to precompile shaders into the NVIDIA cache before launch.

## Series S renderer checklist

Start with the shader cache reset. Work through one unchecked item at a time and keep related changes in separate commits. Check an item off only after it meets the verification condition on the Series S NVIDIA profile. Record the build and test result in docs/performance-nvidia.md. Keep the item open if the fix is partial, uses a workaround, or has only passed shader compilation.

- [x] **Clean shader preload.** Clear Victory's generated caches and run the NVIDIA preloader from empty storage. Check the final shader counts, classify every failure and check the first warmed gameplay run.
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
