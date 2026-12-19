# FPS revamp plan for Omega Runner NG (15 December 2026)

Goal: a locked 30 base FPS at native 1920×1080 (Series X, hardware RT, DLAA +
Ray Reconstruction, frame generation off) with 1% lows near 30, then 28–32 at
3840×2160 output with DLSS Quality. This plan comes from reading the Runner NG
source (upstream 0.7.3 plus `runner/patches/*.patch`) and from the 15 December
runs in [performance.md](performance.md).

## What the runs say

- The RTX 5060 Ti is the limit: 93–99 % busy in every run, at 2,800 and at
  10,700 draws a frame. CPU preparation is 4–8 ms a frame, far under the
  33.3 ms budget. The native-resolution captures show only 2.4–3.2 ms of total queue gaps,
  which limits what CPU submission changes alone can recover.
- 1080p native: 28.0 base FPS (1% low 26.3) in a light scene, about 22 in a
  busy one. The gap to a locked 30 is about 2 ms a frame in light scenes and
  about 12 ms in busy ones.
- 4K Quality: 16.6–19.1 base FPS, and video memory reached 15.3 GB of 16 GB.

## Step 0: find where the GPU time goes (one short run)

The [native 1080p captures](performance.md#saved-native-1080p-gpu-timing-captures)
show about 6 ms per frame for Ray Reconstruction and roughly 1 ms waiting
for CPU submissions. At 8,000 or more draws per frame the 19 December play
log needs 19–22 ms less frame time at the median. Frame generation was set
to 4× in that session. Profile the current runner on the same heavy scene
with frame generation off before choosing a change. Preserve the graphics
settings and capture both a fixed view and a controlled pan.
`LARP_CARD_TIMES=1` records title shader and queue costs. The performance
notes also show how to enable the existing Neural Rendering timer.

## Revamps, largest first

1. **Hand-written replacements for the costliest shaders.** The runner ships
   109 replacement shaders (`shader-replace/`, 94 compute). upstream's own
   0.7.2 gains came from this route: direct root bindings, paired lanes in
   shadow shaders, early depth recovery. Translated console shaders carry
   emulation overhead (console wave-64 programs run as paired 32-lane waves on
   NVIDIA, scalar registers become loads, branches stay generic). Rewriting the
   top 10–20 shaders from step 0 for NVIDIA, output-identical, is the biggest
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

## Not worth it on this card

- Submission and threading work, and a PGO build: the CPU already has 25+ ms
  to spare a frame.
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
