# Tree and shadow flicker: handoff (11 December 2026)

## Current check, 27 December

Separate a missing palm silhouette, a change in lighting over the whole
frame and night-time dimming with raw reflections. The earlier strips
predate the current runner. Its source has no readers for the old
`DARNER_OMEGA_EARLY_UPLOAD_GUARD` and `DARNER_OMEGA_URGENT_UPLOAD_ORDER`
switches. The paths and bench steps below are historical.

For the recent report, `fa1e6c70` restored wider waits and `9c5f5b65`
keeps distinct ray inputs for overlapping prepasses. Neither change has
visual confirmation. Align the affected base frames with raw fallback
verdicts and the cull refusal reason. A matched stamp can still have
`raw=false`. A sampled refusal counter cannot locate every affected frame.
Compare a stationary canopy and the same slow pan with unchanged daylight,
cache, view and render size. Keep whole-frame events separate.

## Original report

Palms and canopies vanish for one frame, shadows flicker, and rarely a whole frame flashes.

## Facts

- Owner's PC: RTX 5060 Ti 16 GB, driver 621.47, Windows build 26300, HAGS on,
  resizable BAR on, 32 GB RAM, Ryzen 5 9600X. Base FPS about 14-19. Other users
  on an RTX 5080 and larp users reportedly do not see it. Timing bug is the
  current theory (the card is handed data the previous frame still uses); it
  is not proven.
- The title writes about 7,500 draws every frame, and every draw reaches the
  card (patch 187 counts). So the draws are not skipped: a draw reads stale or
  placeholder data.
- A bench capture (m-base, 11 Dec) shows a palm gone for one frame in the
  strip, plus one full-screen black flash. A separate one-frame loss of
  sunlight and sun shadows (dim, red-purple frame) was caught by the flash
  thread; whether it shares a cause is untested.
- In the owner's play log, texture stand-ins run: 36,000 zero copies (alpha 0
  would make alpha-tested foliage vanish) for slots whose texture is not made
  yet, mostly because the memory is unmapped (24k), another dimension (7.6k)
  or too big (4.5k). Lead, not proven.

## The noise problem

The bench (`<scratchpad>/py/bench184.sh`, scripts in the scratchpad `py/`
folder, flicker events counted per minute from base-frame strips) is NOT able
to separate settings. The same build gave 17.7 and 8.8 events a minute
(m-base, m-base2). Do not claim a win from one run. Need at least 3 runs per
setting, or a fixed repeatable camera route, or count events from the pass
reports instead.

## Tested 11 Dec (events per minute, 3000-4000 frames each)

| Run | Setting | Events/min |
| --- | --- | --- |
| m-base | owner's defaults | 17.7 |
| m-base2 | same | 8.8 |
| m-thin0 | DARNER_THIN=0 | 12.5 (and 3 FPS slower) |
| m-neutral0 | DARNER_NO_NEUTRAL=0 | 33.5 (worse; stand-ins help) |
| m-listframe0 | DARNER_OMEGA_LIST_FRAME_PASS=0 | 7.5 (noise) |
| m-refresh0 | DARNER_REFRESH_AHEAD=0 | 8.2 (noise) |
| m-alias0 | DARNER_ALIAS_SHARE=0 | 7.3 (noise) |
| m-leaveout | DARNER_LEAVE_OUT=0 | 16.1 (noise) |
| m-scratchcard0 | DARNER_SCRATCH_CARD=0 | 19.0 (noise) |

Ruled out earlier: cut-down frames (patch 187/188 showed that was a counting
error), gray-to-zero colour targets (patch 189, dropped), thin lists as the
only cause (still flickers with them off), the squares around Jason (patch
194 folds the tiled shadow programs: lightAtlas stays unfolded only).

## How to run a bench

1. Check `<locks>\*.lock` and that omega.exe, darner.exe, cargo and
   rustc are not running. Never bench while the owner plays.
2. Make your own lock (`bench-<name>.lock`) and delete it afterwards.
3. Use `DARNER_OMEGA_START_MENU=0;DARNER_CONTROLS=auto`, or the bench sticks
   on the account picker.
4. After each build, re-apply the process guard on bench.ps1 line 1276 (only
   count processes whose path matches `*target\diag\*`).
5. Saves: scripts/bench.ps1 copies the game's data folder (`%LOCALAPPDATA%\Omega\darner\data`) into the run's own `data` folder; the real folder is never written. Benches therefore show an older checkpoint, not the owner's latest progress.
6. Summary lands in `%LOCALAPPDATA%\Omega\darner\bench\<stamp>-<label>\summary.md`;
   strips in the `flicker` folder (`.ppm`), pass reports in `.passes.txt` when
   `DARNER_FLICKER_PASSES=1`.

## Next steps

1. Read `.passes.txt` beside a flicker strip from a run with
   `DARNER_FLICKER_PASSES=1` (run m-passes, 11 Dec): which texture slots and
   buffers did the vanishing palm's draw read, and were they stand-ins?
2. If it is stand-ins (Later-site zero copies): make the texture before the
   draw, or use a stand-in with alpha 1 for alpha-tested slots.
3. If it is stale buffers: look at heap refresh order against the draw (patches
   70, 71, 136, 137-139) with `DARNER_REFRESH_AHEAD`, `DARNER_THIN_HEAP_ORDER`.
4. Compare the foliage path with larp (gamingwithhomie/larp) and upstream
   Darner, which show no flicker: what do they do at the first draw of a
   texture that is not resident?
5. Check the sunlight dropout frame (flash thread) for a shared cause.

## Pass reports, run m-passes (11 Dec, 30 events, 7.3 a minute)

In 13 of 30 event frames the same 12 compute pipelines (a25ed0e3d4d521ba,
5ee34f7a7bdae85b, 3e828912260f63e1, 5b7af3b2c2cfe892, 7d165f4398252728,
00167d58cc5a78d7, fa0c0819dc86ca60, 627936a28dc0045d, 5bb23d336331db1d,
2fa2f94f560faf39, cc7b23cc0b6a8eba, 433cc979eb566e2f) dispatch fewer groups
(often 0 of 4096, or half) than the frame before and after. Draw counts stay
steady. Often the same frame shows "textures: unchanged, nothing uploaded" in
the hundreds and slots "shown late". NOT yet known: how often these computes
drop on frames WITHOUT an event (if they alternate every other frame in
normal play this means nothing). Next check: count dispatches of those 12
across all frames, not just event frames; then find what the shader is
(translated names in `%LOCALAPPDATA%\Omega\darner\shader-names.txt`; the
earlier notes call these the wind/foliage animation passes).

**Correction (same day):** docs/current-issues.md (lines ~436-452, 9 Dec) already
analysed these 12 pipelines: they are the wind simulation (it steps at a fixed
rate, so fewer steps mean a shorter frame time), missing as often as extra in
tree flicker strips (521 against 486). They are a sign of frame timing, NOT the
cause. Do not chase them again. The tree flicker cause is still unknown.

## Patch 310 (11 Dec evening): tiny copy from a partly mapped texture (opt-in)

Written by an analysis agent, `scripts/runner-310-tiny-copy-from-partial-mapping.patch`,
switch `DARNER_OMEGA_TINY_PARTIAL=1` (off unless set). Lead: the tiny-copy path
checks a contiguous range from the texture base, so a partly mapped texture is
refused (reason "unmapped") and the slot gets zeros. A zero opacity mask would
discard foliage and its shadow caster. In the last play log: 73,143 zero copies,
28,613 unmapped, 22,470 too big, 22,060 dimension. The patch retries through the
existing bounded gather for the needed mip only. New per-present counters:
"tiny copies: partial source mappings", "... views made from partial mappings",
"slots: zero copies after unmapped reads". Not proven to be the palm's cause: no
capture records the draw-to-slot mapping.

Test plan: bench with and without the switch, 2 runs each (labels t-tp0a, t-tp1a,
t-tp0b, t-tp1b). Judge by the zero-copy counts and the counters above, then by
flicker events (which are noisy, see above). Benches run at below-normal priority
with 4 build jobs so the owner can watch a video; that adds noise.

## Patch 320 and the flash lead (11 Dec evening)

The one-frame sun and shadow dropout (item 5 above) is reviewed in current-issues.md
(patch 320, exposure readback ordering, opt-in). It is not shown to share a cause with the
tree flicker: the m-passes strips (30 events) hold no whole-picture dip report.

## Separate issue: whole-screen grain that comes and goes (reported 11 Dec)

Not the tree bug. Two screenshots of the same balcony scene (character leaning
in sunlight, stucco wall, brown jacket): one crisp; one grainy, with a
speckled beard, noisy stucco wall and shirt, and a less detailed window. The
owner calls it "flickering of detail on the whole screen". Screenshots are in
the project's library (the owner's message of 11 Dec ~20:48).

Likely family: temporal or denoising. Things to check, in order:
1. Which upscaler and frame-generation mode, and whether Ray Reconstruction
   (patch 250, F1 toggle, off by default) or neural rendering was on. The NR
   edge guard (patch 201, `DARNER_NEURAL_EDGES`) and the RR timing fixes in
   patch 321 (guide images, depth plane order) touch this.
2. Jitter, mip bias and history reset: a frame where the upscaler gets no
   history (after a camera cut or a late guide image) looks grainy for a
   frame or more. Check whether the grain follows camera cuts or menus.
3. Hair strand stipple (beard) next to a clean wall points at the strand
   passes' stochastic transparency not being resolved that frame.
4. Capture with `DARNER_FLICKER_DETECT=1` plus a strip while it happens, and
   record the upscaler settings from the play log's first lines.

**Update (11 Dec, owner):** the whole-screen grain only happens with Ray
Reconstruction on (F1 toggle, patch 250). It is a Ray Reconstruction bug, owned
by the ray-reconstruction thread; see patch 321 (guide image timing, depth
plane order, error fallback) and `docs/current-issues.md`. Tree and flash work
stays here.

**Fixed (11 Dec evening, patch 322):** the grain was Ray Reconstruction flipping to plain DLSS about
every few frames when no guide set matched the frame exactly (658 flips in 5 minutes in the 20:45 log).
Patch 322 keeps RR on with the newest guide set of the last 2 frames. Owner to confirm in the balcony scene.

## Patch 310 follow-up from saved gameplay frames

In the enabled t-tp1a run, the last new partial texture view was counted at
21:16:08 UTC (11 recovered views). From 21:16:09 to 21:20:09 the detector
counted 62 A-B-A events. Visual inspection confirms the palm row disappears
in the middle image at frames 29627 and 30000, while the balcony and character
remain visible. Frame 31369 includes a camera change and should be excluded
from a stationary foliage comparison. Patch 310 remains opt-in.

Use m-passes frames 27992, 28520 and 28927 as visually confirmed examples
with pass reports. All three retain thousands of indirect calls. The middle
frames have 252, 335 and zero unchanged-texture decisions respectively, and
zero, ten and sixteen late slots. A spike in either count is therefore not
required. The captures do not record the resolved GPU indirect argument
contents or the actual resources sampled by those leaf draws. Compare those
inputs across the three frames before changing texture fallback defaults.

## Patch 323, worker ordering (11 December)

A worker could publish the heap pass, then a second worker could skip it
and close a list before the first worker opened the texture upload guard.
The second list's upload sequence number then excluded work it could need.
The producer now holds an upload guard from before publication until the
texture scan returns when thin heap ordering and upload ordering are both
active. The normal bounded wait still applies. Set
`DARNER_OMEGA_EARLY_UPLOAD_GUARD=0` to compare the earlier order.

An isolated two-thread test using the patched FramePass and Hoist code
with thin ordering enabled and integer payloads reproduced the missing
guard with the switch off. With it on, a zero-timeout check at list close
found pending work. After the scan, the queued payload was available.
The test uses no GPU. Check the same balcony view and slow pan for palm
and shadow losses, plus upload wait timeouts and frame time. A timeout
or a draw reading incorrect indirect arguments remains possible.

## Urgent texture uploads and streaming, 12 December

V552 still had rare one-frame palm losses according to the owner. Its
00:15:43 log sample showed 15.2 base FPS, zero dropped draws, and 36
texture passes stopping on time in five seconds. A preceding interval
had 215 ms of combined upload waits, up to 29.6 ms with zero timeouts.
The timing counters do not identify a missing palm.

Patch 327 registers urgent passes for both indexed draws and ray queries
before clearing their pending count. A consumer can otherwise see zero and
close its list before the upload enters the sequence. This reuses a single
guard through each scan, including the main pass added by 323. Empty queues
release it early. Compare DARNER_OMEGA_URGENT_UPLOAD_ORDER=0 at the same
balcony and during a slow pan. Check base-frame strips, upload wait times,
timeouts and pass counts. Inspect any bright or dark whole-frame event
separately with patch 324's explicit readback ordering on and off.
