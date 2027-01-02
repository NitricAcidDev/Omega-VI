# FPS revamp plan for Omega Runner NG (15 December 2026)

This is the 15 December plan. The current goal is 40 base FPS
([the 40 FPS handoff](HANDOFF-fps40.md)). The 30 FPS target below is that day's
goal, kept as history.

Goal then: a locked 30 base FPS at native 1920×1080 (Series X, hardware RT, DLAA +
Ray Reconstruction, frame generation off) with 1% lows near 30, then 28–32 at
3840×2160 output with DLSS Quality. This plan comes from reading the Runner NG
source of that day (upstream 0.7.3 plus the patch files then in the tree) and
from the 15 December runs in [performance.md](performance.md).

## Heavy-scene code audit · 19 December 2026

Source reviewed: Runner NG build `bfd5ad2dbacae9ee`, with the patches
through `61588ca1`. This audit uses the existing heavy-save traces and
changes no rendering defaults. The target is 1920×1080 render and output,
Series X, hardware RT, DLAA, Ray Reconstruction and Neural Rendering
retained for a matched comparison, with frame generation off.

### 1. Get the head of a submission to the GPU while the tail is translating

`larp-gpu/src/queue.rs` calls `list::thin_submitted` from `execute` before
`submit_cut`. In `list/thin.rs`, `submitted` closes the whole batch,
promotes its jobs, translates work inline, then waits for every incomplete
recording before it returns the host lists. Sending work as it is prepared
(`host/sendprep.rs`) and the optional ordered submission worker both start
after that wait. Moving the sending thread or preallocating another vector
leaves the batch-wide translation barrier in place. The ordered-worker
trial did not match the heavy baseline's draw count.

First isolate three intervals per title call: translating until the first
safe prefix is ready, translating the remaining lists, and preparing the
first native send. Use a single submission identifier through
`thin::submitted`, `host::submit`, and `cardzones::sending`. Use coarse CPU
timings plus the existing `LARP_THIN_TRACE_MS` and `sendprep` counters to
distinguish waiting on a worker from descriptor and host-submit work.
Use the installed release build with normal counters for the baseline.
Detailed marks and the diagnostics build are useful to locate delays
but can add work.

If the first interval confirms a ready prefix waiting on a slow tail,
prototype early preparation and sending of a **dependency-closed prefix
in original list order**, with the remaining translations running in
parallel. Keep the existing send-preparation dependency checks. Lists with
unknown accesses, repeated list pointers, GPU memory waits or writes, or
a possible change to subresource layout, descriptor data or CPU readback
visibility use the existing full-batch path until there is a proof of
safety. Hold each detached list's descriptors, resources and uploads
until its native fence. Preserve the title's signal order and the point at
which cross-queue writes become visible. If recording-time metadata is
too weak to prove an early cut, optimize the slow list instead. Profile
its descriptor materialization, synchronous resource work and lock
waits before changing worker counts or priorities.

The trace's 10.34 ms before sends is the envelope for this whole class of
delays, including time the title spent before entering the call. Recovering
all 10.34 ms from the instrumented 63.2 ms median would still be about
19 FPS. A repeatable single-digit-millisecond reduction on the heavy
route would justify continuing this work. It would be one part of the
30-FPS fix.

### 2. Preserve the original copy-back point while removing the blanket veto

`host/sendprep.rs` already sends around 8–10 groups per heavy frame in late
windows. Its `ms_gained_per_frame` is the sum of how early groups were sent
relative to the last group of their call. Treat it as send lead time.
It does not measure end-to-end FPS savings. The planner vetoed about
**one candidate split per frame** due to a texture readback. The veto is
intentional. Some exposure targets are read by the title without a fence.
Moving a copy to an earlier group can expose the current write instead
of the previous one.

Separate the guard counters for a buffered texture written by the call
and a first copy owed from registration. For calls where the GPU resource
dependencies permit it, keep the exact ordered readback set and its
original tail publication point, then benchmark whether the earlier
part can be prepared and sent. Preserve the generation of each resource
and the fences at which exposure grids, water queries and readback
objects become visible. Fall back when state changes or pending first
copies make that impossible. Use the existing small-copy and texture
readback tracking in `copyback.rs`, `copyback/buffers.rs` and
`copyback/readbacks.rs`. Test that neither repeated writes to the same
target nor concurrent registration causes an early, stale or extra copy.

The trace shows 0.33 ms of measured copy-back work and 5.66 ms of time
following it before a previously sent list starts. That 5.66 ms is an
attribution within the queue-gap totals, alongside copy-queue waits and
time after sends. It can include unmarked work. It is neither the copy's
cost nor an additional saving. Full diagnostics also verify some readback
objects by hashing data and scheduling comparison copies. Recheck branch
coverage, read age and queue timing on release before changing lifetime
or synchronization. Compare `OMEGA_SEND_FINE=0` as a separate existing
switch. It restores the baseline split policy for the 12-thread CPU and
can show whether too many small native sends are consuming the benefit.

### 3. Reduce repeated world GPU work through equivalent translation

Rank draw costs across pipeline variants by last-stage program. In the
heavy capture the two largest mesh/pixel families each occupied about
2.07 and 1.56 ms per frame, and another pixel family occupied at least
1.22 ms across two mesh variants. Both programs in the 1.56 ms
pair (mesh `adc5c689b0552cc2`, pixel `64ea0f3428db6a24`) are listed in
`retired_shaders.rs`. Earlier replacements caused foliage geometry
corruption and wrong constant data on NVIDIA. Keep that denylist in
place. Start from the currently correct translation and check whether
its hot paths share an expensive translation pattern across families,
such as repeated descriptor calculations or paired-wave work. Profile
the patterns and change the translator with small synthetic inputs
before touching a title-specific program. Preserve resource view
interpretation, wave semantics, primitive coverage, depth, alpha,
shadow and motion-vector outputs. Check foliage during a pan and
stationary head movement as well as in a still image.

RT structure builds occupied about 1.08 ms and their position copies
about 0.30 ms. These are smaller but measurable. `rt.rs` already
supports oversized BLAS slabs and uses the fast-trace flag on TLAS.
If hardware traversal is heavy in the grouped shader profile, evaluate
static fast-trace BLAS placement, including compacted copies and every
alias/relocation path, before making any policy change. The previous
global fast-trace switch overflowed some fixed title allocations and
left shadow holes. Check both build and traversal costs as well as VRAM
and matching shadows. A depth-twin optimization targets about 0.34 ms
in this capture and ranks below the larger paths.

### 4. Treat Neural Rendering and Ray Reconstruction costs separately

Neural Rendering's timed model evaluation was 4.75 ms of its 4.85 ms full
pass. The passes around the model therefore account for only about
0.1 ms in these sparse samples. There is no evidence that refactoring
its two conversion dispatches offers a large gain. Both NR and RR stay
enabled in the fixed-quality test. Changes to model preset, model
resolution, GI, reflection sampling or upscaler mode belong to separate
visual trade-off comparisons rather than the fixed-quality pass.

### Test order

1. Establish a comparable production baseline from a copied save, fixed
   camera, warm cache and fixed settings. Use the same story state and
   inputs between runs, stop scripted menu presses as soon as gameplay
   begins, and reject runs if draw, dispatch, and render-phase counts
   diverge. Repeat an interior and one dense street or foliage scene.
   Measure medians and slow frames with per-pipeline timing off.
2. Repeat once with coarse GPU and submission timing to correlate the
   first-ready-list boundary, time to first send, wait fences and GPU
   execution. Compare the same release build with timing on and off.
   Only use the diagnostics build for checks that need it.
3. Verify each experimental change independently with a default-off
   switch, equal emitted work and matching visuals. Report frame time,
   1% low, missed pipeline counts, memory and copy costs. For submission
   changes also compare readback age, flashes, expired resource use and
   dependency-order counters. Use at least three runs per variant for a
   shipping performance claim. Keep all raw traces and images outside
   the repository.

## Reflection preset cost

Omega FPS and Omega Quality (Experimental) are different workloads. Compare
their effective settings before changing any runner code. Follow the
[reflection cost plan](reflection-stability-plan.md#reflection-cost-plan)
to isolate model cost, traversal, probe/resolve work and water. The plan
requires matching reflection stability and detail before shipping an
optimization.

## Follow-up candidates · 21 December 2026

The Omega FPS camera-pan baseline took 38.25 ms at native 1080p with frame
generation off. That phase needs about 4.9 ms per frame to reach 30 FPS.
The off/on snapshot runs differed in their view and manifest state.
The overlapping draw band was promising and needs a retest before enabling
it. [Snapshot measurements](performance.md#in-flight-write-snapshot-test--21-december-2026)

1. **Compare title async compute and recording.** On the 12-thread host,
   Auto chose six recording threads and disabled the title's async compute.
   A host compute queue can still exist in that configuration. Compare the
   existing Title default (5) selector against Auto on a warmed dense street
   and foliage pan. Capture actual work on both queues, graphics wait gaps,
   deferred-list time and GPU busy time. Use matching draws and dispatches
   and check foliage, lighting and reflection edges for parity.
2. **Time reflection guide conversion separately from the model.** The RR
   wrapper marks the model after the guide conversion has recorded its
   commands, so the old model row does not establish the guide pass cost.
   The isolated candidate in the sibling `reflection-guide-audit-203`
   directory adds the guide timing mark and uses a direct or shifted lookup
   for exact full-size or half-size hit guides with
   `OMEGA_RR_FAST_HIT_GUIDE=1`. FXC compiled both versions. The coordinate
   test passed for native 1080p through 4K and odd/noninteger fallback
   ratios. In the candidate bytecode only the general path queries the
   texture size and divides its coordinates. The candidate has no GPU time
   measurement. It helps only when RR and the relevant hit guide are active.
3. **Skip guide work only when its consumer cannot use it.** `rr::gather`
   receives color and can build a luminance-bias UAV even when
   `for_dispatch` will select the title's mask or no mask. Move the policy
   decision before guide creation for those cases and preserve the current
   selection semantics. The recorded RR capture used the luminance fallback,
   so this change would not save its mask work. Check the mask source during
   TV motion and use the separate guide timestamp above.
4. **Check live reflective coverage before increasing ray work.** At shallow
   angles, distinguish stock traversal misses from unstable history using
   an isolated range comparison. For any resolve or trace optimization,
   reuse an existing list of reflective tiles when available and skip only
   tiles with no consumers, maintaining the original empty output and
   history invalidation. If tests show trace range dominates, retain the
   current hit coverage in the first prototype and check traversal cost
   before changing the range default.
   [AMD reflection denoiser tile classification](https://gpuopen.com/manuals/fidelityfx_sdk/techniques/denoiser/#amd-fidelityfx-reflection-denoiser)

## Earlier test results

- The RTX 5060 Ti was 93–99% busy in the older runs, at 2,800 and at
  10,700 draws a frame. CPU preparation is 4–8 ms a frame, far under the
  33.3 ms budget. The native-resolution captures show only 2.4–3.2 ms of total queue gaps,
  which limits what CPU submission changes alone can recover.
- 1080p native: 28.0 base FPS (1% low 26.3) in a light scene, about 22 in a
  busy one. The gap to a locked 30 is about 2 ms a frame in light scenes and
  about 12 ms in busy ones.
- 4K Quality: 16.6–19.1 base FPS, and video memory reached 15.3 GB of 16 GB.

## Earlier profiling notes

The [native 1080p captures](performance.md#saved-native-1080p-gpu-timing-captures)
show about 6 ms per frame for Ray Reconstruction and roughly 1 ms waiting
for CPU submissions. At 8,000 or more draws per frame the 19 December play
log needs 19–22 ms less frame time at the median. Frame generation was set
to 4× in that session. Profile the current runner on the same heavy scene
with frame generation off before choosing a change. Preserve the graphics
settings and capture both a fixed view and a controlled pan.
`LARP_CARD_TIMES=1` records title shader and queue costs. The performance
notes also show how to enable the existing Neural Rendering timer.

## Earlier optimization candidates

1. **Hand-written replacements for the costliest shaders.** The runner ships
   109 replacement shaders (`shader-replace/`, 94 compute). upstream's own
   0.7.2 gains came from this route: direct root bindings, paired lanes in
   shadow shaders, early depth recovery. Translated console shaders carry
   emulation overhead (console wave-64 programs run as paired 32-lane waves on
   NVIDIA, scalar registers become loads, branches stay generic). Rewriting the
   top 10–20 shaders from profiling for NVIDIA, output-identical, is the biggest
   lever without visual loss. Each replacement is tested against the
   translation by capture comparison.
2. **Faster ray tracing structures.** Only the top-level structure is built
   for fast tracing (`fast_trace_flags` in `crates/larp-gpu/src/rt.rs`).
   Static bottom-level structures are not, because fast-trace builds are about
   1.47× larger and no longer fit the title's fixed pool slots (holes in RT
   shadows, issue 66 upstream). Giving host structures their own storage,
   apart from the title's slot sizes, would let static geometry use fast-trace
   builds, which usually trace noticeably faster on NVIDIA. Needs a VRAM check,
   since the 4K target already sits near 16 GB.
3. **Translator improvements for the passes that stay translated.** Once
   step 0 names the hot shaders, look at what their translations spend on
   (lane-pair emulation, scalar-to-vector moves, resource loads that could
   be root constants) and fix those patterns in `crates/larp-shader`, so every
   shader that uses them gets faster, not only the hand-replaced ones.
4. **Opt-in switches already in the code, to A/B once:**
   `OMEGA_SCOPED_BARRIERS=1` (narrower barrier waits),
   `OMEGA_BATCH_DETILE=1` (batched texture detiling) and
   `LARP_PIXEL_WAVE_SKIP=1` (skips idle pixel-shader wave work). They are off
   upstream until matched checks are done; each costs a short run and a visual
   check, no code.
5. **Memory for the 4K target.** At 15.3 GB of 16 GB the 4K runs are close to
   spilling into PC memory, which costs frames and 1% lows. Trim spare heaps
   and parked textures before the 4K work, without lowering texture detail.

## Lower-priority approaches

- General thread-count tuning and PGO without a hot-path profile. The heavy
  capture supports investigating the specific command-list submission barrier.
- Frame generation, lower upscaler modes or lower settings: these do not
  meet the goal as set.
- DLSS 5 Neural Rendering (in 0.7.3): it adds GPU work, so it lowers base FPS.
  Keep it as an off-by-default choice.

## Testing

Matched runs need the same scene. The 15 December 0.7.3 runs started from the
same save but saw 3,800 to 10,700 draws a frame, so those walks cannot establish
a before-and-after. Timed shader work can still change with draw count,
geometry and coverage. Match the fixed view first and use a repeatable pan
to check visual stability and slow frames.

## Overnight code-only change, 16-17 December

- `patch 140`: `LARP_PIXEL_WAVE_SKIP=1` (off by default) now lets pixel shaders with no
  derivative, implicit-LOD sample, quad or wave op, discard or unknown call use the
  wave skip (`guarded.rs`). Before, the switch only enabled uniform gating, so the
  earlier "no result" run was a full shader recompile, not a hang. Unit tests only.
  To test: set the switch to 1, let the first launch compile shaders, then compare
  card times and look for lighting flicker. Scoped barriers and batch detile are already
  on by default since patch 92, so no A/B of those is left.

## Card times in the world, 17 December (1080p native, DLAA, RR on, NR off)

One `LARP_CARD_TIMES=1` run (pinned 09:13 slot, 300 s, world in 68 s, about 2,260 draws a
frame, 38 base FPS median, 1% low 25.9, GPU 99 %). Card time was 23.4–27.0 ms a frame
over 1,370–1,500 kinds. No single pass dominates:

| Item | ms a frame |
| --- | ---: |
| DLSS Ray Reconstruction | 5.8 |
| Gaps between lists (not yet sent 1.0, sent and not begun 0.8, the timestamp read-backs this log adds 0.6–0.75, lists of one submission 0.5–0.8) | 2.2–2.5 |
| Waits behind the title's barriers | 0.5–0.6 |
| Depth textures and their twins (7–18 copies) | 0.4–0.7 |
| RT structure builds | 0.5 |
| Heaviest title program (compute 2dc364df5d3278b8) | 0.46–0.58 |
| Next programs (34fb51b8a0312e82, pixel 48e74d16cbfa45e3, 5cf00dc39042edaf) | 0.35–0.48 each |
| Uploads into texture objects, copies back, present's copy | 0.25–0.34 each |

So the title's work is a flat tail of 1,400 programs at 0.5 ms or less each. Replacing
single shaders cannot add up to a gain here; RR is the one large block (22 % at 1080p,
about 11.5 ms at 4K). The cheapest picture-neutral wins left are small (depth twins,
barriers, RT builds, about 0.3–0.5 ms each); the large one is RR's model preset
(`LARP_RR_PRESET`, default F), which is a visual choice for the owner.
