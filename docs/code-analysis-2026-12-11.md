# Code analysis, 11 December 2026

Read-only review of the repository at `19b7cf6c` (runner patches up to 250), the launcher,
the scripts, CI, and the logs and settings already on the PC. Nothing was built, benched or
launched, so no finding here has been reproduced in the game.

Line numbers for runner code are in the source **after all 166 patches are applied**, since
that is what was built on 11 December. The patch that holds the code is named beside each one.
The current runner is edited in `runner/source`; those line numbers and patch names are history.

## Follow-up on 27 December

Sections 2 and 3 were addressed by patches 260 and 261. Sections 9 and 10
have recovery tests on the combined branch. Storage retries keep both
paths and checkout updates stop on tracked changes. Earlier patch numbers
describe the old runner. Use the current issue list for live checks.

- **Profiling and logs (1, 8, 11).** The removed runner read
  `DARNER_PROFILE` and `DARNER_FRAME_CHAIN`. Neither occurs in the current
  runner source. The old advice to edit the player's settings is obsolete.
- **CI (4).** The launcher already builds and runs its checks in
  `ci.yml`. The workspace matrix now compiles the runner and native input
  test binaries separately and runs the repository and cache guards.
  Nightly and Draft release still own the release build. Neither a compile
  nor a synthetic test verifies rendering.
- **Descriptor limit (5).** `descriptor/host.rs` counts device writes
  under diagnostics and reports a new high index that failed to mirror.
  These are writes. Establish that a shader reads the affected slot before
  changing the heap split. The 27 December log has no past-end warning.
- **Reconstruction and neural rendering (6, 7).** The current
  `rr::prepared_texture` pins its resource and calls `list.keep` on the
  recording list. `dlss.rs` releases an idle reconstruction feature when
  falling back with reconstruction off. The earlier code locations no
  longer apply. Measure held memory across resolution and model changes
  before closing the live resource-lifetime question.

## Original findings, 11 December

### 1. The sampling profiler is still on (FPS, no code change)

- Where (11 December, retired runner): `%LOCALAPPDATA%\Omega\darner\darner-settings.txt`, `DARNER_PROFILE=1`. The current graphics file is `settings.ini`.
- Why: `docs/current-issues.md` measures it at 22 % of one core, and it suspends each
  sampled thread about 22 ms every second. The game is limited by the CPU in the city, so
  this is paid in frames.
- Fix: turn off **Profiling** in the launcher. No visual change.

### 2. BLAS compaction can read sizes the GPU never wrote (possible device removed)

- Where: `crates/darner-gpu/src/hwrt.rs:2264` (`Drop for BlasCompaction`) and `:4932`
  (`compact_waiting`), patch `runner-210-blas-compaction.patch`.
- What: when a command list is reset, `drop` reads the compacted sizes from a readback
  buffer. It does not check that the list was ever submitted, and `HostList::reset`
  (`host.rs:13756`) says a list can be closed and never submitted. The readback buffers
  are reused (the same pool serves TLAS feedback), so an unsubmitted list leaves someone
  else's old numbers there.
- Why it matters: `compacted_buffer` accepts any value up to 7/8 of the original size.
  `compact_waiting` then checks generation and size but not that the source structure was
  ever built, so it can copy into a buffer that is too small, or from an unbuilt
  structure. Either can remove the device (a crash). It should be rare.
- Fix: set a flag from `list.at_submit(...)` when the list really goes to the queue, drop
  the items in `drop` when it is not set, and also require `old.built` in
  `compact_waiting`.

### 3. Every launch reads about 24 GB of memory to find the button prompt slot

- Where: `crates/darner-game/src/prompts/live.rs:783` (`regions`) and `:662` (`follow`),
  patches 99 and 182.
- What: the search walks every committed read/write region of the process with
  `ReadProcessMemory`. Recent logs: 22,336 to 24,625 MiB read, taking 6.4 to 10.4 s. It
  starts again if the slot disappears.
- Why it matters: it competes with loading, and reading pages that were paged out pulls
  them back into RAM. (Before patch 182 a repeat search took 32 s and 51 s in play.)
- Fix: remember which allocation held the slot and search only allocations of that kind
  first, and skip pages that are not resident (`QueryWorkingSetEx`) on the first pass.

### 4. CI coverage at the time of the review

- Where: `.github/workflows/ci.yml` and the root `Cargo.toml`
  (`members = ["xtask"]`, `exclude = ["third_party/runner"]`).
- Why: CI is green even if a patch no longer applies, the runner does not compile, or its
  unit tests fail. The C# launcher is not built either. That is where almost all the code
  is.
- Fix: one job that applies `scripts/runner-*.patch` in numeric order to a copy of
  `third_party/runner` and runs `cargo test`, and one that runs `dotnet build` on
  `tools/omega-launcher`.

## Worth checking

### 5. Title descriptor slots above 606,783 read null (lead, not confirmed)

- Where: `crates/darner-gpu/src/descriptor/host.rs:3554` (`PORTABLE_DYNAMIC_DEFAULT`) and
  `:3691` (the warning). Upstream code.
- What: every run warns that the view heap is capped at 1,000,000 (606,783 title slots
  plus 393,216 dynamic). Runs with default settings saw title slots up to 606,778, five
  short of the cap, and a run with `DARNER_DYNAMIC_SLOTS=262144` saw 724,855. So the title
  does create views above the default cap. The two comments in the code disagree about the
  highest slot ever used (475,711 and about 720,000).
- Why it might matter: tables that reach past the cap are remade in dynamic slots, but a
  shader that indexes the heap directly past it would read nothing. That could show as
  missing or wrong textures, for example on characters.
- Next step: count shader reads past the cap before changing the split. Lowering the
  dynamic share brings back "no free dynamic descriptor slots" and dropped draws.

### 6. Ray Reconstruction (patch 250, not yet seen in game)

- The upscaling pass uses the guide textures from `rr::latest` (`rr.rs:254`,
  `streamline.rs:2869`) but never calls `list.keep` on them. Only the list that wrote them
  keeps them (`rr.rs:228`). If the render resolution changes between the two, they can be
  released while the GPU still needs them. Fix: `keep` all three on the upscaling list.
- `upscaler_destroyed` (`streamline.rs`) frees DLSS resources but not the Ray
  Reconstruction ones, and switching it off does not free them either (VRAM).
- It is on in the current settings (`DARNER_RAY_RECONSTRUCTION=1`) together with neural
  rendering. If a new crash or artifact appears, turn it off first.

### 7. Neural rendering

- Its textures and model stay allocated after it is switched off (`neural.rs`, from
  `:570`), so VRAM is not returned until restart. The card is already short of VRAM.
- The settings use `DARNER_NEURAL_LIMIT=4` (any brightness), which earlier work tied to
  contour outlines and the dark patch on the road. Patch 201's edge guard is meant to fix
  that and is still untested.
- Bench builds log that neural rendering is off because `omega_nvngx.dll` is not beside
  the program, so benches do not measure the setup actually played.

### 8. Problems visible in recent logs

| Log message | Seen | Meaning |
| --- | --- | --- |
| a texture picked by index changed after its upload with nothing to tell of it | 200 in 4 minutes of play | stale or wrong textures; patch 240 shortens it, does not remove it |
| flash watch: targets read before they were rendered showed the gray stand-in | 13 to 22 per run | a likely source of one-frame flashes |
| E_OUTOFMEMORY making compute pipeline `c1eee35dbc50a9ef` | at start, then a dispatch is dropped | the same program appears in an older crash note |
| no frame shown | one 5.9 s stall | frame generation dropped from 6x to 2x and recovered |
| prelude upload left out: the host wrote the texture after the list that samples it was recorded | 1 in play, 9 in a bench | one frame samples old texture data |
| host memory pressure | 1,823 MiB physical free | the PC was close to paging |

## Smaller issues

### 9. A failed storage move can leave the files split

- Where: `tools/omega-launcher/StorageLocation.cs:122-131`.
- What: if the move to another drive stops part way and the answer is **No**, what was
  already moved stays in the new folder. When moving back to the default location, the old
  folder still exists, so nothing joins the two. Saves could appear to be missing.
- Fix: on **No**, move the files back, or say plainly which folders hold what and offer
  only "try again".

### 10. Update with "overwrite" stashes the shared checkout

- Where: `tools/omega-launcher/Updater.cs:193`.
- What: it runs `git stash push` on the checkout that agents also work in. Uncommitted
  work from a running task would vanish into the stash. The dialog does say so, and
  nothing is lost, but a task would not notice.

### 11. Leftovers

- `DARNER_DLSS_RR=1` in the settings file is read by nothing. `HANDOFF.md:135` still lists
  it. The real switch is `DARNER_RAY_RECONSTRUCTION`.
- `start_menu.rs:1` and `scripts/play.ps1:21` say runner-220; the patch is 231.
- `HANDOFF.md` sections 5 to 9 are out of date (the file says so).
- Diagnostics builds write a "frame chain" line every frame (`chain.rs:376`): 322 MB of
  one bench log. `DARNER_FRAME_CHAIN=0` turns it off.
- Still in `%LOCALAPPDATA%\Omega` after today's cleanup: `darner-target-startmenu` (about
  7 GB), `rr-diag-root`, `nr-work`, `tex-work`, `sq-capture`, old `victory-settings.*`
  files, and `omega.exe.before-250` beside the runner. Delete only with the owner's OK.

## Open at the time of the review

These are tracked in `docs/current-issues.md`; the review found nothing new on them.

- One-frame dark flashes (no sun or shadows).
- Tree and foliage flicker with thin command lists. `DARNER_THIN=0` steadies it at about
  3 FPS; the race between the translating threads has not been found.
- Blotches on the road at night with ray tracing (`DARNER_HWRT_MIN_T=1` is the test), and
  noisy reflections.
- VRAM spilling into PC memory, and city lag that grows over a session (patches 200, 210
  and 211 are in, not tested over a long session).
- An NVIDIA driver crash in `execute_indirect`.
- The rim on the seabed underwater, and orange road signs.

## Looked at, nothing found

Shader pack loading (hash and bounds checked), the locking in patch 124's heap scan, the
state restored after the Ray Reconstruction guide pass, patch 240's texture rechecks,
patch 202's thread priority, patch 134's present grace, the play time counter, the start
menu, the mod installers (all pin a version or check a hash) and `play.ps1`.

This was not a line-by-line audit of all 166 patches. Unsafe lifetime handling in the
buffer view reuse (patch 70) in particular was only skimmed.
