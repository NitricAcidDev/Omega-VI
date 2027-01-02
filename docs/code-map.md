# Code map

Where a change belongs, so that a session can go straight to it. Search inside the folder named
here, then read the lines around the match. Correct this page when you move something.

## Areas

| Change | Start here | Check with |
|---|---|---|
| Launcher page (layout, text, buttons) | `tools/omega-launcher/ui/`: `index.html`, `app.js`, `app.css`; setting rows and texts in `catalog.js` | launcher tests |
| Launcher feature (C# behind the page) | `tools/omega-launcher/Web/Backend.<Feature>.cs`; message dispatch and shared state in `Backend.cs` | launcher tests |
| Launching, repair and runner choice | `Web/Backend.Runner.cs`, `Web/GameFolder.cs`, `RunnerPackage.cs`, `RunnerSlots.cs`, `RunnerFolder.cs` | launcher tests, `Test-LauncherRecovery.ps1` |
| Launcher updates | `Updater.cs`, `StandaloneRelease.cs`, `Web/UpdateWindow*.cs`, `Web/Backend.AutoUpdate.cs` | launcher tests |
| Presets | `Web/Backend.QualityPresets.cs`, `Web/Backend.PresetShare.cs`, `Web/PresetFile.cs` | launcher tests |
| Saves and storage | `SaveBackups.cs`, `Storage*.cs`, `Web/Backend.SaveBackups.cs` | launcher tests |
| Mods | `Web/Backend.<Mod>.cs`, `Web/Backend.Mod*.cs`, `scripts/Install-<Mod>.ps1` | launcher tests |
| Native keys (keyboard and mouse mod) | `runner/native-input/apps/native-mod/src/`; key list in `runner/native-input/docs/native-input-defaults.md` | `cargo test --locked --lib -p native-mod` in `runner/native-input` |
| Runner input, pad emulation, prompts | `larp-hle/src/modules/gameinput.rs` and `gameinput/`, `larp-hle/src/native_actions.rs`, `larp-game/src/prompts.rs` | `cargo test --lib -p larp-hle` |
| Runner settings, F1 menu | definitions in `larp-game/src/settings.rs`; menu logic in `larp-hle/src/settings/menu.rs`; drawing in `larp-gpu/src/overlay/omega_menu.rs` | same, `-p larp-game` |
| Rendering | `larp-gpu/src/`: recording `draw.rs`, submission and queues `host.rs`, ray tracing `rt.rs`, raw reflections `rrraw/`, pipelines `pipeline/`, DLSS `dlss*`, memory `pager.rs` and `poolheap.rs`, thin lists `list/thin.rs` | `cargo test --lib -p larp-gpu`, then the owner's game check |
| Shader translation | `larp-shader/src/`; replaced shaders in `runner/source/shaders/replace/` (its README explains them) | may need a new `shaderCacheRevision` |
| Runner start, command line, warm-up | `runner/source/apps/larp/src/` | |
| Building and packaging | `scripts/Build-OmegaRunnerNG.ps1`, `scripts/lib/RunnerBuild.ps1`, `runner/manifest.json`, `scripts/Pack-OmegaRelease.ps1` | `scripts/tests/Test-RunnerBuild.ps1` |
| GitHub builds and releases | `.github/workflows/`, [release guide](release.md) | |
| Commit policy | `xtask/src/policy.rs` | `cargo test -p xtask` |
| Graphics test scenes (glass, foliage, chrome, lights) | `runner/test-scenes/` ([its README](../runner/test-scenes/README.md)); launcher side `TestScenes.cs`, `Web/Backend.TestScenes.cs` | `cargo test` there, launcher tests |
| A/B tests and benchmarks (fixed scenes, scores, the place map) | `bench/` ([its README](../bench/README.md)); launcher side `Web/Backend.AbTest.cs`, frame bursts `larp-gpu/src/capture/shots.rs` | `bench/Score-AbTest.ps1` on a result |

`larp-*` crates are in `runner/source/crates/`. Launcher paths without a folder are in
`tools/omega-launcher/`. The runner's own
[architecture page](../runner/source/docs/development/architecture.md) says what else to check
for each kind of change.

## Traps

- **Two copies of the crates.** `runner/native-input` is a separate project with its own copy of
  the `larp-*` crates; most of its files match `runner/source`. A repository-wide search finds
  everything twice. The runner is built from `runner/source`; change the other copy only for the
  native keys mod.
- **F1 help text** is the `about` text in `larp-game/src/settings.rs`, not in the menu code.
- **`.ignore`** hides the generated shaders, digests, lock files and vendored libraries from
  ripgrep. Give the full file path, or `rg --no-ignore`, when you want them.

## Files too large to read whole

Over 250 KB. Find the function (`rg -n "fn name"`), then read about 100 lines.

- `runner/source/crates/larp-gpu/src/host.rs` (1252 KB)
- `runner/source/crates/larp-gpu/src/draw.rs` (988 KB)
- `runner/source/crates/larp-shader/src/emit/lower.rs` (916 KB)
- `runner/source/crates/larp-shader/src/emit/bitcode/opt.rs` (811 KB)
- `runner/source/crates/larp-gpu/src/rt.rs` (474 KB)
- `runner/source/crates/larp-gpu/src/list/thin.rs` (460 KB)
- `runner/source/crates/larp-hle/src/modules/gameinput/mnk.rs` (428 KB)
- `runner/source/crates/larp-gpu/src/shadow.rs` (407 KB)
- `runner/source/crates/larp-gpu/src/texevents.rs` (363 KB)
- `runner/source/crates/larp-gpu/src/descriptor/host.rs` (298 KB)
- `runner/source/apps/larp/src/subrender.rs` (292 KB)
- `runner/source/crates/larp-gpu/src/pipeline/make.rs` (273 KB)
- `runner/source/crates/larp-gpu/src/heapfeed.rs` (256 KB)
- `runner/native-input/apps/native-mod/src/native_input.rs` (253 KB)

In the launcher only `ui/app.js` (about 120 KB) and `Web/Backend.cs` (about 60 KB) need the same
care.

## Splits to do later

`host.rs`, `draw.rs`, `rt.rs`, `list/thin.rs` and `gameinput/mnk.rs` cost the most to work in, and
`ui/app.js` changes most often. Unmerged branches touch them, and moving code would make those
merges expensive. Split them by moving code only, one file per commit, once the branches are in.
