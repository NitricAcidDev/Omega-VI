# Omega VI agent handoff

Read this first, then `AGENTS.md` (binding), `docs/current-issues.md` (every open issue with its
evidence and what to check), `docs/performance.md` (all bench results) and `docs/runner.md`.
Older, longer handoffs with more history: `OMEGA-HANDOFF-2026-12-06.md` (outside the
repo, beside the checkout), `docs/HANDOFF-launcher.md`, `docs/HANDOFF-v425-performance.md`.

---

## Current pickup — 21 December 2026

- **Start here.** The [Claude handoff prompt](docs/claude-handoff-prompt.md)
  links the current notes and gives the next agent the operating constraints.
- **Shipped builds.** [Stable v1.7.0](https://github.com/NitricAcidDev/Omega-VI/releases/tag/v1.7.0)
  is tagged at a596456f since 22 December 2026 and holds GitHub's own build of
  that commit. [What was tested](docs/HANDOFF-launcher.md#stable-v170). The
  earlier [verified Nightly at 8c34ecb8](https://github.com/NitricAcidDev/Omega-VI/releases/tag/nightly-8c34ecb871d865446205c2518317b6f2b0ee5fd9)
  includes the pinned launcher fallback, matching runner and launcher
  versions, Chapter 1 Sandbox wording, and the new mod defaults. The Nightly
  was packaged locally from the tested runner and the exact Main commit.
  See the [launcher handoff](docs/HANDOFF-launcher.md#verification-and-open-checks)
  for what was tested and what still needs checking.
- **Pinned and standalone.** Current Runner NG launchers share the Stable
  installer. A request to merge the separate Legacy runner with Runner NG
  has not been clarified. Confirm the scope before changing Legacy.
- **Next checks.** Verify one ordinary Nightly publish and a warm runner
  cache hit. Have the owner check the Sandbox tile and Story/Sandbox mod
  switches in gameplay. Preserve existing profile choices and saves.

## Previous pickup — 20 December 2026

- **Native controls.** The [isolated TrueKeys demo](docs/truekeys-demo.md)
  stages the stock native mapping and the title's streamed world data.
  The earlier demo crashed on a resource lookup before the crash reporter
  hit an allocation failure. Use the demo's title crash log for the first
  exception. The
  [native controls handoff](docs/HANDOFF-native-controls.md) has the editor
  design and implementation order.
- **Quality and FPS.** First launch leaves Omega's reflection tuning off. The
  built-in presets were removed on 22 December 2026; "Omega FPS" and "Omega
  Quality" in older notes mean the tuning off and on. Follow the
  [reflection cost plan](docs/reflection-stability-plan.md#reflection-cost-plan)
  to attribute the reported 10 FPS difference before changing any reflection
  pass. Keep the model and graphics inputs fixed within each comparison.

## Previous pickup — 14 December 2026

- **The launcher release was v658, built from `670eaec7`.** It contains the
  self-contained launcher only; it does not contain a runner build. Later commits
  on Main update the handoff and do not change that released binary. The launcher
  change adds the ReVivedMP Mods-page enable/disable control, forwards the active
  bindings on ReVivedMP launches, and replaces the stale “Omega Preview” shader
  preparation label. The launcher compiled successfully. This says nothing about
  whether the runner's in-game controls work.
- **Controls are still reported broken in game.** The owner explicitly said the
  latest changes left them in the same state. Do not mark the input issues fixed
  or infer gameplay success from a build. The open reports include keyboard
  sprint/jump, Enter/Space confirmation and equipping, Ctrl crouch, radio wheel
  scroll up/down, vehicle X/Space emulation, wrong or stale glyphs, and contextual
  Break Open. Read the current-controls entry in `docs/current-issues.md` and
  reproduce from its listed code paths before making another remap. Preserve the
  requested defaults: Shift sprint, Space jump, Enter confirm, M map, Tab weapon
  wheel, Q cover/hide; X must send X and Space must send A while driving. The
  owner wants the radio station up/down actions on the scroll wheel.
- **FPS remains a primary open goal.** No FPS improvement was made or measured
  in v658. Read `docs/performance.md` and the Series X renderer checklist in
  `AGENTS.md`. Existing results are historical and often lack internal render
  resolution; do not treat them as a current before/after. Establish a fresh
  comparable baseline when the owner authorizes a bench, report base gameplay FPS
  separately from menu and generated FPS, and include render/output resolution,
  frame time, drops, pipeline backlog, memory and transfer costs where available.
  Prioritize actual bottlenecks and preserve image quality; do not hide costs with
  lower settings or caps.
- **Next agent:** first read `AGENTS.md`, `docs/current-issues.md`,
  `docs/performance.md`, `docs/runner.md`, and `docs/flicker-handoff.md` for
  renderer/input work. Check game processes and `<locks>` before any build. Runner
  work goes in the next numeric `runner/patches/*.patch` after fetching `Main`.
  Keep the generated source out of Git. Record the diagnosis and verification in the
  docs in the same commit. The owner performs gameplay verification.

---

## 0. State on 9 December (read this before sections 6-10, which are older)

- Builds: V473 is the last build the logs in `docs/current-issues.md` cover. Per the owner, V476 fixed a
  VRAM problem, and shader pack loading fix `51bde423` is on Main but **not built or played yet**
  (patch 190 reads shaders from one packed file at start). Check `git log` for anything newer.
- Open bugs (details and evidence in `docs/current-issues.md`):
  1. Whole-screen dark flashes: one frame with no sun or sun shadows. In 19 of 30 cases a fixed set of
     compute pipelines did not run that frame (listed in current-issues). Find why the title skips them.
  2. Tree and foliage flicker. `DARNER_THIN=0` steadies it but costs ~3 base FPS, so thin lists stay on.
  3. Pressed-button icon outline (prompt glyphs, patches 119/162/182).
  4. Ray-traced night-road contour blotches. Lead: DXR hit order; upstream `DARNER_HWRT_MIN_T=1` (needs the owner's OK to bench).
  5. Noisy RT reflections.
  6. **Ray Reconstruction is written (patch 250) but not yet run in the game:** F1 > RAY RECONSTRUCTION, off by default.
     See `docs/current-issues.md` for the G-buffer layout it reads and what to check.
  7. VRAM spill to PC memory (windows onto title memory took 5.2 GB). Patch 185 makes `DARNER_WINDOW_GROW` and
     `DARNER_WINDOW_BUFFER_END` the default (bench 9 Dec: card memory 11.0 -> 9.6 GB).
- DLSS 5 is not in NVIDIA's public Streamline SDK (2.14.16 has no DLSS 5 feature, DLL or guide). The owner asked
  for an OptiScaler-based route; that is being checked. Do not use unofficial "DLSS 5" DLLs.
- The red flash from the club scene (V473 17:20) is the game's own light, not a bug.
- The sampling profiler (`DARNER_PROFILE=1`) costs 22% of a core: off unless profiling.

### Rules added or changed since 6 December
- **Local only:** work only in the shared checkout (`<repo>`) on the owner's PC. No cloud threads (Codex CLI is allowed).
- **Priority:** higher FPS and lower RAM/VRAM with no loss of visual quality.
- **Never build or bench while `omega.exe` or `darner.exe` is running.** Launch the game only when truly needed.
- **Resume automatically** after a usage limit resets.
- Commit directly to `Main`, no pull requests.


**Flicker (trees, shadows, flashes): read `docs/flicker-handoff.md` first.**

## 1. What this is

- Omega VI runs an Xbox Series title (GTA VI) on Windows from the owner's own dumped files.
  It has two parts: the **runner** (`omega.exe`, Rust) and the **Omega VI Launcher** (C#/.NET 10,
  WebView2 UI, `tools/omega-launcher`).
- Repo `<repo>` (the shared checkout), GitHub `NitricAcidDev/Omega-VI`, branch **`Main`** (capital M).
  The launcher and runner share the three-part Omega release version.
  The launcher also shows its build number and source commit. Setup shows
  the installed runner's short build ID alongside its release version.
- Runner NG builds from runner/manifest.json and runner/patches using
  scripts/Build-OmegaRunnerNG.ps1. The vendored tree and scripts/runner-*.patch
  belong to the optional Legacy runner.
- Keep the GPL credits in README and the launcher's About: Darner, fxceless's victory-fork,
  larp (gamingwithhomie/larp), mandy, ReVIctory, VIctoryUnified, Whiplash, Foxhound.

## 2. The owner's standing rules (do not break these)

1. **Commit straight to `Main`, no pull requests.** Fetch before starting and before pushing.
   Stage explicit files only. Never rewrite pushed commits.
   - Author: the checkout's configured git identity. Don't change it.
   - Every commit message ends with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`
     (or the agent's own line). Add a Codex co-author line only when Codex really contributed.
   - Before each commit run `cargo run -q --offline -p xtask -- policy --staged`. CI also runs it,
     and its allowlist rejects new file types.
2. **Never build, bench or run cargo while the game runs.** The game is any of `omega.exe`,
   `darner.exe` (old name), `sixmoon.exe` or `larp.exe`. If one runs,
   The owner is playing: only read logs. Kill any build of yours that is still running when the
   owner starts the game.
3. **Never open or launch the game yourself** unless it is truly needed. The owner
   tests in-game and asked for the game not to be opened by agents.
4. **No bench without the owner's own okay**, as the owner's own message or one the coordinator cites.
   A note from another agent is not the owner's okay. Keep benches short, about **4 runs of 4 minutes**
   ("dont run the bench for this long").
5. **The exe is always `omega.exe`** in every build (patch 108, release and diag).
6. Everything runs **locally** on the owner's PC. All storage lives in `%LOCALAPPDATA%\Omega` (there is
   a Storage location setting, a junction).
7. **Goal:** Series X profile, native 1080p, hardware RT on, DLAA + Ray Reconstruction,
   **30 base FPS** with good 1 % lows, and less RAM and VRAM, **with no visual loss**. Never
   suggest lowering settings or using DLSS Quality: "the software is the limit". Report
   gameplay FPS separately from menu FPS and from frame-generation output.
8. **Fix usage, don't cap it.** On 6 December 23:01 the owner complained that RAM and VRAM growth was
   "fixed" with hard limits. Optimise the actual usage instead.
9. **Deleting files needs the owner's OK.** Scripts you write must exit by themselves.
10. **Docs:** keep `docs/current-issues.md` current (AGENTS.md requires it), and record every
    perf result in `docs/performance.md`.
11. The owner is direct and dislikes regressions and half-done work. Do the whole job, check it,
    then report briefly in plain words. Don't remove settings the owner uses, and don't add duplicate
    launcher rows.

## 3. Locks and coordination

- Folder `<locks>` (the shared coordination folder, see `AGENTS.md`):
  - A lock file made by the owner means the owner is busy or playing: wait.
  - `bench-speed.lock` is the speed thread's bench lock.
  - Wait for any other `*.lock` too.
  - Create your own lock while benching and delete it afterwards.
- Several agent threads share one checkout (`<repo>`) and one managed runner source:
  - Commit only your own files.
  - Pick the next free patch number right after a fetch. Two threads have collided on 104
    and on 119.

## 4. Building

- Full build: `Build-Omega.ps1` at the repo root, or the launcher's **Update**. Both run
  `scripts/Build-OmegaRunner.ps1`.
- That script:
  - prepares the managed source `%LOCALAPPDATA%\Omega\darner-source-9b288a70` (base commit
    `1fe1f6a`), applying all patches to a git tree and checking out only changed files;
  - builds the release with fat LTO into `%LOCALAPPDATA%\Omega\darner-target`;
  - copies `release\omega.exe` to `%LOCALAPPDATA%\Omega\runner\omega.exe`.
  - `-ThinLto` is about 2× faster to build, costs about 1.3 FPS and builds into
    `darner-target-thin`.
  - `-BuildOnly` builds without installing.
- Diag build, for benches with timers. Run it inside the managed source:
  `cargo build --locked --offline --profile diag -p darner --features diagnostics --target-dir target`
  The output is `target\diag\omega.exe`.
- Check that the series applies without building. In bash:
  ```
  S=$LOCALAPPDATA/Omega/darner-source-9b288a70; cd $S
  export GIT_INDEX_FILE=$S/.git/omega-test-index; git read-tree 1fe1f6a
  for p in $(ls <repo>/scripts/runner-*.patch | sort -t- -k2,2n); do git apply --cached "$p" || echo FAIL $p; done
  unset GIT_INDEX_FILE; rm $S/.git/omega-test-index
  ```
- Compile check only: `cargo check -p darner-gpu`, run in a git worktree of the managed source
  with its own `CARGO_TARGET_DIR`. Use this only when the game is closed.
- The launcher: `tools/omega-launcher`. Program.cs puts the runner at `runner\omega.exe`
  (marker `omega-runner-v1`).

## 5. Logs, settings and benches

- Play logs: `%LOCALAPPDATA%\Omega\darner\logs\omega-play-YYYYMMDD-HHMMSS-PID.log`.
  - Once a second they print a submit line, the frame split, VRAM and residency.
  - A freeze writes `-freeze-N.dmp` next to the log (patch 106).
  - The flicker watch writes strips.
- Settings: `%LOCALAPPDATA%\Omega\darner\darner-settings.txt`. It holds the owner's choices; don't
  change them without asking. Backups `darner-settings.txt.before-*` sit beside it. Key flags:
  - `DARNER_MENU_CONSOLE=series-x`, `DARNER_OUTPUT=1920x1080`, `DARNER_RENDER_SCALE=1.0`,
    `DARNER_MENU_DLSS=dlaa`, `DARNER_DLSS_RR=1`, `DARNER_RT_HW=1`, `DARNER_MENU_RT=hardware`.
  - `DARNER_MENU_FRAMEGEN=6` (DLSS frame generation), `DARNER_REFLEX=boost`.
  - `DARNER_THIN_THREADS=7`: list-translating threads. 6 or 7 give much better 1 % lows than 8.
  - `DARNER_WATER_LIGHT=1`, `DARNER_OMEGA_WATER_WAVE64=1`, `DARNER_AMBIENT=0.8`,
    `DARNER_AMBIENT_AIR=1`, `DARNER_AMBIENT_SPECULAR=1`.
  - `DARNER_FLICKER_DETECT=1`, `DARNER_PANEL=1` (the F1 bars), `DARNER_FPS_LINE=1`,
    `DARNER_SKIP_BINK=1`, `DARNER_TEXTURES_IN_PC=1`, `DARNER_LEVELS_ON_DEMAND=0`.
- Bench: `bench.ps1` in the managed source loads the bench save and records FPS. Tools from the
  speed thread's scratchpad (`C:\Users\<user>\AppData\Local\Temp\claude\s\699739035412\scratchpad`,
  may be wiped):
  - `abq.sh` / `bench-main.sh` queue the runs. `SECS` sets the length; `FLICKER=1` adds `-Flicker`.
  - `rep.sh` reports frames over 100 ms, BLAS, ledger churn, VRAM, world-after time and heap feed.
  - `gamecheck.sh` + `procs.ps1` answer whether the running game is the owner's, yours or none.
  - `guard.ps1` stops a bench when the owner starts the game.
  - `closewatch.ps1` logs window closes to `<locks>\window-closes.txt`.
  - `fixbench.py` adds the bench.ps1 Classify try/catch; reapply it after each build.
  - `p98.sh` is the queued batch (section 8).
- Timeline traces: `DARNER_TIMELINE` in a diag build. Earlier results: `<locks>\tl87-5.*`.

## 6. What "submit" is (the speed thread's current work)

The F1 panel's submit bar comes from `crates/darner-gpu/src/host.rs` (`SPLIT[16]`) and
`host/panel.rs` (STAGES). One **submitting thread** takes each frame's translated command
lists, records the steps they need first (refreshes of title memory the card reads, copies,
uploads), sends them to the card and goes back for more. Its parts:

| Bar | Meaning |
| --- | --- |
| STP (`SPLIT[2]`) | The lists' steps: refreshes ahead of writes, forwards, hoisted uploads, deferred steps, preludes, batch fill and flush |
| CPY (`SPLIT[4]`) | Copies in card memory |
| WW (`SPLIT[0]`) | Write watch |
| PLN (`SPLIT[12]`) | Planning |
| TB (`SPLIT[1]`) | |
| SND (`SPLIT[5]`) | The send |
| LCK (`SPLIT[11]`) | Wait for the submission lock: `wait_sent`, `heap_order::take_into`, upscale bookkeeping |
| FLW (`SPLIT[13]`) | |
| HEP (`SPLIT[14,15]`) | Heap |
| SNP (`SPLIT[3]`) | |
| OUT | Frame time minus submit time: the thread sat **idle** waiting for the title or the list threads |

Findings from the V430 log (`omega-play-20261206-225746-23596.log`):

- **The 19 FPS ceiling is OUT.** At a steady 19 FPS a frame takes about 51 ms with about
  1,900 draws, but preparing takes only 13–18 ms. Frames are limited before submit runs.
- **The 10 FPS stalls are STP.** In the stall at 23:00:44–53, STP took 27–53 ms while refreshes
  took only 6–10 ms and copies 2 ms. Patch 120 splits STP into six parts so the next log shows
  which part it is.
- **LCK spikes of about 60 ms** happen right after load. `heap_order` waits were 0.
- Earlier timeline (P95):
  - `execute_indirect` takes 15.9 ms in 87 calls a frame (about 8,500 indirect executions, none
    mergeable); `dispatch_mesh` takes 3.2 ms in 10 calls.
  - The card sits idle 12 ms a frame, 8 ms of it "woken, not running yet".
  - The title's frame wait is a tick sleeper (`frame.rs`). The 26 ms frame wait in that trace
    was likely a bench artifact, because the menu file overrides FPS.
- Bench results (details in `docs/performance.md`):
  - P95-2, 8 min: 19.4 FPS median, 1 % low 11, p99 90.7 ms, VRAM 10.5→10.65 GB.
  - THIN_THREADS 6 or 7: same median as 8, with 1 % low 7–7.6 against 2.7.
  - SWEEP_AHEAD=1 is worse (8.8 FPS, VRAM growing), so patch 93 stays reverted.

**Next for submit:**
1. Read the `the lists' steps per frame, by part:` line in the owner's next log after Update, and
   fix the biggest part.
2. Run one short `DARNER_TIMELINE` diag run with the owner's settings, once the owner okays a bench, to see
   what fills OUT. Suspects: the title waiting on list translation, list-thread handoff
   serialisation, wake latency.
3. Fix it, then bench short.

## 7. Pushed to Main but not yet played or benched

| Patch | What it does |
| --- | --- |
| 115 | Bounds submission waits to heap passes seen by the list |
| 116 | With `DARNER_CRITICAL_HIGHEST=1`, the landing and prelude pools run at highest priority |
| 117 | The heap buffer view pass can skip past slots being made (`DARNER_HEAP_PASS_DEFER_BUSY=1`, opt-in) |
| 118 | With `DARNER_CRITICAL_HIGHEST=1`, the heap pass thread and views pool run at highest priority |
| 119 | Prompts: masks hide the unused button picture set, so a pressed glyph no longer shows both controller and keyboard pictures. Not built yet |
| 120 | Splits STP into six parts in the submit log line. No behaviour change |
| 121 | `7ec9cebd`: textures may use the card room that frame generation cannot need (removes the frame-generation VRAM hold). FG-off benches now show **higher VRAM** than older baselines, so compare only within a batch |

V430 (`99c3691a`) was the last build checked: release `omega.exe` 22.1 MB, diag 27.5 MB.

## 8. Queued bench batch (needs the owner's okay)

`p98.sh`: four runs of 240 s each, run only once local Main is current and no locks are held.

| Run | Settings |
| --- | --- |
| B1 | Base, the owner's settings |
| HF | `FLICKER=1`, `DARNER_OMEGA_HEAP_FEED=1` |
| CH0 | `DARNER_CRITICAL_HIGHEST=0` |
| WG | `DARNER_WINDOW_GROW=1` + `DARNER_WINDOW_BUFFER_END=1`. This is the RAM thread's WINDOW_GROW A/B |

Report median FPS, 1 % low, p99, VRAM at minute 1 and at the end, and frames over 100 ms.

## 9. Other open work (details in `docs/current-issues.md`)

- **RAM and VRAM** (RAM thread):
  - Bench RAM stays flat; the growth the owner sees is VRAM spilling into shared memory.
  - Patch 121 removed the frame-generation VRAM hold; the video memory cap fix is on Main.
  - The WINDOW_GROW A/B is still owed (section 8).
  - The owner wants usage optimised, not capped.
- **Button prompts:**
  - Patches 95, 99, 102 and 119 handle Auto controls (keyboard plus pad).
  - 119 fixes glyphs showing both sets. It needs a build and the owner's in-game check.
- **Underwater seabed dark rim:**
  - Cause unknown.
  - Waiting on the owner to test with RT off, then with Water light (`DARNER_WATER_LIGHT`) off.
- **Flicker:**
  - Patch 107 (flash watch) names gray 1024×1024 targets that the runner never copies.
  - The owner's 23:01 run also had two real whole-screen dark flashes. Investigate those.
- **NVIDIA 0x887A0005 (device removed):**
  - The driver's shader cache is a 512 MiB heap.
  - The launcher has an option to raise the NVIDIA shader cache to 2 GB.
  - Freezes are reported by patch 106 (stall report plus dump).
- **larp:**
  - larp v1.1.6 compiles shaders faster than v1.1.8 and later.
  - A fresh larp reinstall means hours of compiling; its old cache is in the Recycle Bin.
  - The larp heap feed port is behind `DARNER_OMEGA_HEAP_FEED=1`.
- **Startup time:** patches 100 and 101. An A/B of `DARNER_START_THIRTIETH` is owed.
- **Codex:**
  - Codex runs were used for larp, prompts and startup work. Their folders are
    `codex-larp`, `codex-prompts`, `codex-startup*` (beside the checkout).
  - All Codex runs were stopped on 6 December.
  - Credit Codex in a commit only when it contributed to that commit.

## 10. Next steps, in priority order

1. After the owner's next Update (patches 115–121), read the newest play log:
   - the STP part split;
   - LCK after load;
   - VRAM with patch 121;
   - whether the prompts are fixed (119).
2. With the owner's okay, run the p98 batch (section 8) plus one timeline run. Find what fills OUT
   and fix it: that is the 19 → 30 FPS path.
3. Fix whichever STP part causes the 10 FPS stalls.
4. RAM and VRAM: optimise usage, not caps; act on the WINDOW_GROW result.
5. Flicker: the whole-screen dark flashes, and the gray targets.
6. The seabed rim, once the owner has tested.
7. Keep `docs/current-issues.md` and `docs/performance.md` current with every result.
