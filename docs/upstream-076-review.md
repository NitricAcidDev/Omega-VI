# upstream 0.7.6 review (16 December 2026)

**27 December follow-up.** The [0.9.0 migration](upstream-090-port.md)
and [0.9.1 base](upstream-091-port.md) supersede the patch plan below.
The current `drivercache.rs` implements startup warm mapping and
`modules/dstorage.rs` covers error 1450 retries. The 27 December play log
confirms the warm map ran. For late detail, check the motion decisions in
`hooks/stream_speed.rs` against queue backlog and actual transfer time.
Do not reapply the old patches or infer a streaming fix from a warm map.

Base at review: upstream v0.7.3 (`8ae22b02`) plus `patches 01 to 108`. Upstream releases since:
v0.7.4 (`18b1fcf3`), v0.7.5 (`926b76cb`, launcher-only), v0.7.6 (`0f331e08`, 4 days of
changes in 165 files, +32k/-4k lines). Nothing here was built, run or benchmarked.

## Result of a trial port (no game, no build)

- The whole stack (100 patches) applied to a clean v0.7.6 checkout with `git apply --reject`:
  **29 hunks in 14 files are rejected**; earlier failures cascade into later patches
  (patch by patch, ~50 patches touch a failing file). A real 3-way merge of v0.7.6 into
  "0.7.3 + our stack" gives **12 conflicted files, 50 conflict hunks**:

  | File | Hunks | Why |
  |---|---|---|
  | `larp-gpu/src/host.rs` | 7 | upstream rewrote copy-batch coalescing / deferred close; overlaps our 93 (finer early submission) and 102 (copy-queue gaps) |
  | `larp-gpu/src/overlay.rs`, `overlay/perf.rs` | 7 + 4 | upstream F10 now has Picture and HDR & FX tabs, Perf Alerts (F11), `Limiter:` row, `overlay/advisor.rs`; overlaps our panels (01-30, 59, 71) |
  | `larp-hle/src/settings.rs`, `settings/menu.rs`, `larp-game/src/settings.rs` | 8 + 7 + 4 | upstream added HDR sliders, Series S Quality default, **its own `vsync` setting** (overlaps our 80) |
  | `larp-hle/src/modules/gameinput.rs`, `gameinput/mnk.rs` | 4 + 3 | MnK fixes (#1380 safe drilling, V = Map/View). **Controls code: owned by the controls thread, not touched.** |
  | `larp-gpu/src/list/thin.rs` | 2 | upstream translator priority work; overlaps our 103 |
  | `dlss.rs`, `detile_gpu.rs`, `host/sendprep.rs` | 2 + 1 + 1 | our 92/93/100 defaults vs upstream edits next to them |

- Pin change is therefore **not done**: the series does not apply to 0.7.6, resolving it means
  hand-editing about 25 of our patches including controls patches the controls thread is
  editing now (uncommitted `patch 105` on disk), and the result cannot be unit-tested while
  `omega.exe` runs and the controls/FPS threads build. `Build-OmegaRunnerNG.ps1` still pins v0.7.3.

## What 0.7.6 (and 0.7.4) would give us

Our bottleneck is the GPU (4K, RT), so the big CPU-prep work (async logger, bulk heap staging,
PIX-driven frame pacing, promoted descriptor cache) is worth little FPS here. Worth having:

| Upstream change | Why it matters to us |
|---|---|
| NVIDIA DXCache warm-map + bounded in-world PSO waits (`a40d8cf`) | removes 4–12 s in-world freezes on first uncached pipeline; matches the freeze reports |
| Driving texture streaming stalls #1896, DirectStorage urgent reader + error 1450 retry | fast-driving hitches / late texture pop-in in the city |
| Promoted-stage descriptor cache poisoning fix (`b3fd722`) | stale/placeholder textures (green/black, wall grime leads) |
| Split-lighting `Past46` default, Phase 11 RT flag leak, producer ordering (#2784) | striping/banding over lit surfaces; **may touch the noisy shadows / flicker leads** |
| Sun-tile compute guard on all vendors (#2571) | NVIDIA unchanged, no gain for us |
| DLSS SR released under RR on ≤10 GiB budgets (`90aeb8f`) | VRAM spill with RR; only acts on small cards |
| ASLR `alloc_near` below image (#2830) | rare HUD-scaling loss at high addresses |
| Scoped barriers in card copies, rain MappedCache | rain streaks, small CPU |
| HDR sliders, F10 Picture / HDR & FX split, Perf Alerts + Limiter | UI only; our overlay patches conflict |
| Reflex 2 Frame Warp lazy NGX init | stays off, no gain |

## Overlap with our patches

- **Upstream now covers (drop or shrink when porting):** 92 Series-S-only Quality default is
  upstream, but ours is for both consoles (keep, fix context); `OMEGA_BATCH_DETILE` is still
  opt-in upstream, our 92 default-on stays; 93/102 copy-queue and early-submission work
  overlaps upstream's coalesced copy batches (re-measure before keeping both); 103 thin boost
  overlaps upstream translator priority inheritance; 80 (VSync) overlaps upstream `vsync`.
- **Ours only (no upstream counterpart, port as is):** Discord presence, first-person view
  switch (upstream has `first_person_fov` only), start menu / tiles / single-player page,
  play time, Kerosene/ReVIvedMP handoffs, prompt route glyphs, Ray Reconstruction F1 toggle.
- **Does not conflict:** the RT, memory and Darner/runner patches under `scripts/runner-*`
  belong to the other runner; nothing in them depends on this pin.

## Historical port plan

1. Wait for `omega.exe` closed and no controls/FPS build; take the controls thread's commit of
   `patch 105` first.
2. Branch from v0.7.3 + stack, `git merge v0.7.6`, resolve the 50 hunks (host.rs and overlay
   are the long ones; gameinput/mnk are mechanical context but belong to the controls thread).
3. Regenerate the series against v0.7.6 patch by patch (sequential `git apply --reject`,
   one commit per patch) so numbering stays; update `Build-OmegaRunnerNG.ps1` revision, tag,
   FileVersion, slot name check and the DLSS 5 hash note together with the patches.
4. `cargo test -p larp-hle -p larp-game -p larp-gpu` and the Omega unit tests in the slot
   build. The owner then checks noisy shadows and flicker (split-lighting change), startup freeze,
   fast driving, controls, F1/F10 menus, VSync, RR toggle.
5. Alternative with less risk: back-port only the self-contained fixes (DXCache warm-map,
   descriptor cache poisoning, DirectStorage 1450 retry) as new `patch 109+` patches on 0.7.3;
   they depend on 0.7.4 changes, so each needs a hand check first.

Ray Reconstruction defaults and all keybinds are unchanged by this review.

## Back-ported on 0.7.3 (16 December, pushed, not built into the runner)

Both patches apply on top of the series (checked with `git apply --check` on v0.7.3 plus all
committed patches) and their unit tests pass in a scratch target (`larp-gpu` lib: 71 pipeline
and driver-cache tests; `larp-hle`: 53 dstorage tests). No game run, no runner slot built.

- **patch 110** (upstream `a40d8cf`): warm-maps NVIDIA's DXCache at startup so the first uncached
  in-world pipeline no longer freezes 4 to 12 s while the driver maps its cache, and bounds
  in-world waits for uncached non-cull pipelines (4 s, 10 s for bakes; culling and startup waits
  stay unbounded). Off switches: `LARP_DRIVER_CACHE_TRIM=0` (warm-map and trimmer, upstream's own)
  and `OMEGA_PSO_WAIT_LIMIT=0` (unbounded waits as before). Dropped the 0.7.4 thread-priority
  donation call (`boost_pipeline_owner`) the upstream code also made. A pipeline whose wait
  expires drops its draws until ready, so hair or lighting can be wrong for a moment.
- **patch 111** (upstream `19c68e6`, Elijah-J PR #2619, DirectStorage part only): an archive read
  that fails with Windows error 1450 releases the decoded cache once and resumes at the unread
  byte instead of failing the request. Off switch: `OMEGA_READ_PRESSURE_RETRY=0`.

Not separable on 0.7.3 (needs the 0.7.4 translator/priority rework or conflicts in `draw.rs`):
the rest of the driving stall commit (`thin.rs`, mips, cardmem) and the promoted-stage
descriptor cache fix (`b3fd722`, 7 conflicts in `draw.rs`). The ASLR fix (`8080459`) applies
but only matters when Windows maps the game near the top of the address space, so it is left.

Play-test: startup and first minutes in the world for freezes (log lines
`driver shader cache`, `pipeline: world wait expired`), and heavy streaming while driving.
