# Omega VI Launcher handoff

State on 3 December 2026 (Main at 9d3048d2 and later). This is written for a
Codex session picking up the launcher with no other context. The runner and
Darner side is in [HANDOFF-codex.md](HANDOFF-codex.md).

## Ground rules from the owner (NitricAcidDev)

- Push straight to `Main` (capital M). No pull requests. Fetch and rebase
  first, because several sessions push.
- Author commits as `Nitric Acid <73795881+NitricAcidDev@users.noreply.github.com>`.
  Never rewrite pushed commits.
- `E:\Omega\repo` is a checkout other sessions share. Stage explicit paths
  only. Never `git commit -a` and never a bare `git stash`. Use your own
  worktree for edits (this work was done in `E:\Omega\new-launcher`, branch
  `new-launcher`, pushed with `git push origin HEAD:Main`).
- Every script or command must exit on its own: hidden, non-interactive,
  with a timeout. No `-NoExit`, no `Read-Host`, no `pause`. NitricAcidDev once had 20
  terminals left open and does not want that again.
- Don't launch the game while NitricAcidDev plays. Don't run the Darner build or any
  third-party release exe without his OK.
- Keep the launcher's look: a purple background with teal accents and an
  icon rail on the left. A restyle was reverted (c4ec46af). Add pages and
  features without restyling.

## What the launcher is

`tools/omega-launcher` is a .NET 10 WinForms exe, `Omega Launcher.exe`. It
has two front ends:

- **The web launcher (default):** a WebView2 page in a WinForms window. Its
  files, `ui/index.html`, `app.css`, `app.js` and `catalog.js`, are embedded
  as resources and served at `https://omega.local/` by
  `Web/WebLauncher.cs` (`ServePage`). The page talks to C# through a JSON
  bridge: the page calls `run(cmd, args)`, and C# replies or pushes events
  such as `state`, `values`, `toast`, `confirm` and `caps`.
- **The classic window:** the older WinForms UI (`Program.cs`, `Shell.cs`,
  `NvidiaSettings.cs`, `SystemCheck.cs`, `DarkControls.cs`). It opens with
  `--classic`, when the WebView2 runtime is missing or fails to start, or
  from About. Keep it working.

### Files

| File | What it holds |
|---|---|
| `Program.cs` | `Launcher` class: paths (`StateDir`, `SettingsFile`, `NvidiaRunnerDir`, `DarnerRunnerDir`), the `Settings` record, `FrameLimits`/`DlssModes`/`FrameMultipliers`, the classic window |
| `Updater.cs` | `UpdateScript`: the PowerShell update and repair script, plus `BuiltVersion` and `BuiltCommit` |
| `Web/WebLauncher.cs` | WebView2 host, resource serving, the bridge (`Receive`, `Post`, `OnUi`), test switches |
| `Web/Backend.cs` | Commands (`Handle`), settings read and write, `victory-settings.txt` mirror, Launch, shader preparation, Open, the Darner mirror |
| `Web/Backend.System.cs` | System checks and fixes, versions and updates (`CheckForUpdates`, `StartUpdate`, `ForceUpdate`, `VerifyFiles`, `DropBrokenRemoteHeads`), runner feature detection |
| `Web/Backend.Warmup.cs` | Warm-up page state: speed, time left, free RAM, recent runs, Darner `warm-up.json` progress and cancel |
| `ui/catalog.js` | Every setting: sections, keys, choices, defaults, help, tooltips (`TIPS`, `NEEDS_TEXT`), `PRESETS`, `PROFILES`, `BOTH_RUNNERS`, `HIDDEN_ITEMS` |
| `ui/app.js` | Rendering: pages, rows, drop-downs, the Game settings card, tooltips, dialog, Warm-up page, updates |
| `build.ps1` | Draws the icon (`obj/launcher.png`, `obj/omega.ico`), bakes `OmegaVersion` (commit count) and `OmegaCommit`, then publishes to `target/omega-launcher` |

## Where things are stored

- `%LOCALAPPDATA%\Omega\launcher\settings.json`: the `Settings` record
  (game folder, NVIDIA runner on or off, DLSS, frame generation, frame
  limit, cache and Streamline folders, WarmupRestart, DarnerRunner,
  ShowPowerShell and so on). Logs go in the same folder:
  `game-stdout.log`, `game-stderr.log`, `shader-stdout.log`,
  `shader-stderr.log`, `warmup-runs.json`, `updated.txt` and `dry-run.txt`.
- `%LOCALAPPDATA%\Omega\victory-settings.txt`: the `VICTORY_*` keys,
  shared with the runner's F1 menu. The launcher keeps comments and line
  order, polls the file every second (`SyncFile`, `Reconcile`), and keeps
  F1 changes. Some keys mirror `Settings` fields (`ApplyMirror` and the
  `VICTORY_MENU_FPS`, `FRAMEGEN` and `DLSS` cases).
- `%LOCALAPPDATA%\Omega\darner\darner-settings.txt`: when `DarnerRunner` is on,
  every `VICTORY_X` write is also written there as `DARNER_X`, and turning
  the switch on copies every key. This is one-way: the launcher does not
  read Darner's F1 saves back.
- Setting keys must match `docs/nvidia-settings.md`.

## Pages (web launcher)

- **Home:** status card (system check summary), game folder, the Game
  settings card, Quick settings, and the Launch bar.
  - The Game settings card has profiles (Performance, Balanced, Series X
    1080p, Quality, Ultra, Ray tracing) plus Custom, a Series X/S switch,
    a Resolution preset and Ray tracing. A profile is a preset plus ray
    tracing (`PROFILES`). A preset sets console, `MENU_RES`, DLSS, output
    and scale (`PRESETS` in catalog.js and `ApplyPreset` in C#).
  - Quick settings has two columns of 10 items. `__target` (Target
    resolution, the output DLSS upscales to) is a virtual item with its own
    `onChange`.
- **Settings:** every catalog section, with search, section chips, a
  reset button per row, tooltips and folder pickers (data, shader cache,
  pipeline, Streamline).
  - A row is greyed out when its `needs` is not met. VICTORY_ keys need
    the NVIDIA runner, except `BOTH_RUNNERS`.
  - Items marked `probe` show only when the installed runner exe contains
    that key's string (`ProbeKeys` in C#).
- **Mods:** the ScriptHook VI trainer (install or update) and mods.
- **Warm-up:** shader preparation.
  - Start/Cancel button, a segmented progress bar showing done/total and
    percent, speed, time left, free RAM, Show log, and the last 20 runs.
  - While a run is going, its percent shows under the tab and in a small
    card at the bottom of the rail.
  - Classic NVIDIA runner: the launcher runs `play.ps1 -PrepareShadersOnly`
    hidden and parses its stdout (`ShaderLine`).
  - Darner runner: the launcher polls
    `%LOCALAPPDATA%\Omega\darner\logs\warm-up.json` each second (format 1:
    state, step/steps, stepName, done, total, perSecond, secondsLeft). It
    ignores a file older than the run. Cancel creates `warm-up.json.cancel`
    (a stale one is deleted at start), and the process is killed if it
    still runs 6 s later. Show log opens `warm-up.json.log`.
- **System:** an Updates card at the top (Check for updates, Repair, Force
  update, Update now/Rebuild), then the PC checks with one-click fixes.
- **About:** the same Updates card, both icons (launcher and runner), and
  credits. Leila and Whiplash supplied ideas only; no code from either.

The rail's version number (bottom left) is a button. It opens System and
checks for updates, and it shows a dot when an update is waiting.

## Launching

`Backend.Launch` → `PlayArguments` → `powershell.exe -NoProfile
-NonInteractive -ExecutionPolicy RemoteSigned -File scripts\play.ps1 ...`
in the checkout.

- With `ShowPowerShell` on, the window is visible. It still closes when
  play.ps1 ends.
- Otherwise the window is hidden, and output goes to `game-stdout.log` and
  `game-stderr.log`.

play.ps1 flags the launcher uses:

- `-Exe` and `-Console series-x|series-s`
- `-Nvidia`, and `-Runner darner` when DarnerRunner is on
- `-Dlss`, `-FrameGeneration` and `-FrameLimit` (omitted when the cap is
  "No cap")
- `-RayTracing`, `-OriginalGraphics`, `-LowMemory`, `-ShadowBoost`,
  `-AudioTrace` and `-UnifiedTuning`
- `-Trainer`, `-WaterWave64` and `-WarmupRestart` (classic NVIDIA runner
  only)
- `-CacheDirectory` and `-StreamlineDirectory`
- `-PrepareShadersOnly` for Warm-up
- `-Build diag` with Diagnostics

The full list of play.ps1 parameters: Safe, RayTracing, ShadowBoost,
LowMemory, OriginalGraphics, PerformanceLog, PipelineTrace, AudioTrace,
Nvidia, WaterLight, WaterWave64, PreloadShaders, PrepareShadersOnly,
UnifiedTuning, Trainer, Runner, WarmupRestart, Dlss, FrameGeneration,
FrameLimit, LegacyRoot, CacheDirectory, StreamlineDirectory, Console,
Build, More.

For the NVIDIA runner, play.ps1 hands the launch values to the runner in
`VICTORY_OMEGA_LAUNCH`. The warm-up restart reads only
victory-settings.txt. That is why the first run must not add values the
file lacks: cb25ea70 removed a hidden 30 FPS cap that only the first run
had.

## Updates, Repair, Force update

- **Checking:** at start and every 5 minutes while the launcher is open,
  quietly (`updateTimer`, `CheckForUpdates(quiet: true)`). It runs
  `git fetch` and then `rev-list --count HEAD..@{u}`, both hidden with
  timeouts. The Home pill and the rail dot update live.
- **Update now:** `StartUpdate` calls `UpdateWindow.Start`
  (`Web/UpdateWindow.cs`). It copies the launcher exe to
  `%TEMP%\omega-update-<id>\` and starts that copy with `--update`, then
  closes the launcher. Because the copy runs outside
  `target\omega-launcher`, the launcher there can be rebuilt and replaced
  while the update window is open. The window (`ui/update.html`,
  `update.css`, `update.js`, in the launcher's look) runs `UpdateScript`
  with `-Ui`, hidden (no console window), and reads its `@@` lines:
  `step`, `progress`, `finish`, `log`, `ok` and `fail`. It shows the
  overall bar (each step weighted, the runner build is 80 %), the
  current step and its detail (the cargo crate count), the step list,
  the time taken and a folded live log. The script:
  - waits for the launcher to close and checks that the game is closed
  - stashes local changes when asked
  - pulls
  - builds and installs the Darner runner (`Build-OmegaDarner.ps1`)
  - builds the launcher (`Build-Victory.ps1 -LauncherOnly`)

  On success the window opens the new launcher after 5 s, or at once from
  its button. On failure it opens the log and offers Retry, Open the
  launcher and Open log file. Closing the window, after it asks, stops
  the build and opens the launcher. Each launcher start deletes earlier
  copies from `%TEMP%`. Without WebView2 the script runs in its own
  console window as before, reopens the launcher, and closes by itself
  (after 4 s on success, after 60 s on failure). To check the look
  without building, run
  `"Omega Launcher.exe" --update --demo running|ok|failed`, optionally with
  `--screenshot <png>`.
- **Force update:** asks first, then runs the same script with overwrite
  even when it is up to date.
- **Repair:** `VerifyFiles`.
  - It first removes a remote's broken HEAD pointer
    (`DropBrokenRemoteHeads`; `refs/remotes/upstream/HEAD` pointing at a
    missing branch made every check fail).
  - Then it runs `git fsck --connectivity-only` and `git status`.
  - It checks that `target\release\victory.exe`, the launcher and the
    NVIDIA runner exist, and counts waiting commits.
  - Finally it offers Repair, which is the update script with overwrite.

## Build, install, test

Run these from the worktree:

```powershell
powershell -NoProfile -NonInteractive -File tools\omega-launcher\build.ps1
```

That builds to `<worktree>\target\omega-launcher`. To install into NitricAcidDev's
copy while the launcher may be open:

```powershell
cd E:\Omega\repo\target\omega-launcher
Remove-Item 'Omega Launcher.old.exe','Omega Launcher.old.pdb' -ErrorAction SilentlyContinue
Rename-Item 'Omega Launcher.exe' 'Omega Launcher.old.exe'; Rename-Item 'Omega Launcher.pdb' 'Omega Launcher.old.pdb'
Copy-Item E:\Omega\new-launcher\target\omega-launcher\'Omega Launcher.exe',E:\Omega\new-launcher\target\omega-launcher\'Omega Launcher.pdb' .
```

The last pre-web exe is kept as `Omega Launcher.classic-backup.exe`. A full
launcher build from the shared checkout is
`Build-Victory.ps1 -LauncherOnly -ShortcutDirectory 'E:\Omega'`.

Isolated tests never touch NitricAcidDev's files:

- Environment variables:
  - `OMEGA_LAUNCHER_STATE` (folder for settings.json and logs)
  - `OMEGA_LAUNCHER_RENDERER_FILE` (stands in for victory-settings.txt)
  - `OMEGA_LAUNCHER_DARNER_FILE` (stands in for darner-settings.txt)
  - `OMEGA_LAUNCHER_DRY_RUN=1` (writes the play.ps1 arguments to
    dry-run.txt instead of launching)
- Arguments: `--screenshot <folder> home,settings,warmup,system,about
  --size 1280x800 --eval "<js>"`. Pages are comma-separated, and `x`
  means "don't navigate". The window is off-screen, saves the PNGs and
  exits. `--devtools` is also available.

CI checks file types through `xtask/src/policy.rs`, which already allows
html, css and js. A new file type needs adding there.

## Private copies, paths and uncommitted work

- `E:\Omega\new-launcher`: the worktree used for launcher work (branch
  `new-launcher`, always pushed to Main). It has nothing uncommitted apart
  from this file, until this file is pushed. Reuse it, or make a new
  worktree from Main.
- `E:\Omega\runner-1080p`: a throwaway clone of the NVIDIA runner source
  (VIctory-NVIDIA 8fc22547) with the Omega patches applied by
  `Build-OmegaNvidia.ps1 -SourceDir`. Its modified files are only those
  applied patches. The real change lives in
  `scripts/nvidia-native-1080p.patch` on Main. Don't commit from it. It
  can be deleted once the default source is reset.
- `E:\Omega\repo`: NitricAcidDev's shared checkout. The launcher he uses is
  installed in its `target\omega-launcher`. Other sessions leave
  uncommitted work there (on 3 Dec: the Darner thread's
  `scripts/play.ps1`). Never overwrite it.
- Other worktrees (`codex-launcher`, `codex-renderer`,
  `branches/Secondary`, `C:\Users\NitricAcidDev\.codex\worktrees\...`) belong to
  other sessions or to earlier Codex runs. Leave them alone unless NitricAcidDev
  says otherwise.
- `%LOCALAPPDATA%\Omega\darner-runner\omega-v1`: the installed Darner
  runner, detected through `darner.exe` plus `omega-darner-v1`.
  `%LOCALAPPDATA%\Omega\nvidia-runner\omega-options-v1`: the classic
  NVIDIA runner.

## Already done: don't redo

- The web launcher, classic fallback, settings catalog, tooltips, profiles
  and presets, and Series X 1080p presets (1b455a0f to 619a0df7).
- Updates on System and About, the 5-minute background check, Force
  update, and the update window closing by itself (fcdda23a, adb07f1a,
  386f3f4c).
- The Repair false alarm (94cf8612). The broken
  `refs/remotes/upstream/HEAD` is already gone from `E:\Omega\repo`.
- The first-run 30 FPS cap (cb25ea70).
- The Warm-up page, including Darner progress and cancel (269ba375), the
  previous look restored (c4ec46af), and the Darner settings mirror
  (9d3048d2).
- The runner's native 1080p patch (f9c08348). It is built and installed
  from `E:\Omega\runner-1080p`.

## Known issues and loose ends

- Darner's F1 saves are not read back into the launcher (one-way mirror).
- The Darner warm-up needs the Darner thread's play.ps1 change
  (`darner.exe warm-up <folder> --progress ...`), which was uncommitted
  in `E:\Omega\repo` on 3 Dec. Until it lands, `E:\Omega\repo` can't be
  fast-forwarded, so the FPS fix in play.ps1 (cb25ea70) is on Main but not
  in NitricAcidDev's working copy.
- The update window is visible on purpose, because the launcher is closed
  while it runs. It closes itself.
- The default NVIDIA runner source
  (`%LOCALAPPDATA%\Omega\nvidia-source-8fc22547`) can't undo
  `nvidia-texture-due-index.patch`. Fixing it needs
  `Build-OmegaNvidia.ps1 -OverwriteSourceChanges`, which needs NitricAcidDev's OK.
  A clean clone with `-SourceDir` works instead (E:\Omega\runner-1080p
  was used for the 1080p patch).
- Series X native 1080p needs `scripts/nvidia-native-1080p.patch` in the
  runner. The launcher offers the 1080p presets only when the runner exe
  contains `VICTORY_NATIVE_1080P`.
- The renderer and visual bugs (flicker, black textures, water, mirrors,
  FPS) belong to the runner threads, not to the launcher.

## Ideas not done yet

- Read darner-settings.txt back, so the two F1 menus and the launcher stay
  in step.
- Run the first-launch shader preparation automatically for each runner
  version (AGENTS.md, Foxhound checklist), with a Getting ready dialog
  that reuses the Warm-up page.
- Player profiles (deferred in AGENTS.md).
