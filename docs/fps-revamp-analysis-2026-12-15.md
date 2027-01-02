# FPS revamp analysis, Runner NG (upstream 0.7.3), 15 December 2026

Read-only code review of Omega Runner NG: upstream 0.7.3 (`8ae22b02`) plus
the patch files then in the tree, read in a scratch port clone
(branch `omega-063`). No game runs, benchmarks or builds were made for it.
Line numbers are from that clone. The current runner is `runner/source`;
the current FPS goal is 40 base FPS.

Targets then: locked 30 base FPS at 1920×1080 native (DLAA), and 28–32 base FPS
at 3840×2160 output with DLSS Quality (2560×1440 render). Series X profile,
hardware RT, Ray Reconstruction on, frame generation off, visuals unchanged.

## 1. Where the frame goes today

From the matched baseline (`docs/performance.md`, 15 December, pre-0.7.3 slot):

| Output → render | Base FPS | Frame | CPU prep | GPU busy | VRAM |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1920×1080 → 1920×1080 | 28.0 | 35.7 ms | 4.0 ms | 99 % | 9.9 GB |
| 3840×2160 → 2560×1440 | 19.1 | 52.4 ms | 4.2 ms | 99 % | 12.2 GB |

- **The card is the limit at both sizes.** CPU preparation is 4–8 ms of a
  33.3 ms budget even at 10,700 draws (0.7.3 run `n073c`: 7.95 ms prep, GPU
  94 %). In GPU-bound frames the title's update thread spends 44–46 ms asleep
  in Reflex (`reflex_ms` in the `q073c` hitch lines), waiting for the card.
- **What the targets ask of the card:** 1080p native needs −2.4 ms (−7 %).
  4K Quality needs −16.7 ms (−32 %) for 28 FPS and −19 ms (−36 %) for 30.
- **4K costs +16.7 ms over 1080p native** for 1.78× the render pixels and 4×
  the output pixels. Which of the two drives it is not known. Everything the
  title does after its upscaler dispatch (the FidelityFX slot DLSS takes, see
  `crates/larp-gpu/src/dlss.rs:1-40`) runs at 4K: Ray Reconstruction's output,
  the RCAS sharpen, Neural Rendering when on, and the title's final post pass
  (replacement `shaders/replace/7c649c422f6208e4.pixel.hlsl`: tonemap, bloom
  composite, dither).

**Bench caveat.** The 0.7.3 bench runs copy the owner's `settings.ini`, which has
`neural_rendering = on`. The `q073c` log shows DLSS 5 Neural Rendering made at
3840×2160 with the model at full size (stderr 16:33:36), and VRAM reached
15.3 GB of 16 GB. The 0.6.3 baseline had no Neural Rendering. So 16.6 FPS
(0.7.3) against 19.1 (0.6.3) at 4K Quality is not like for like; draws also
differ (3,800 vs 2,800).

## 2. What is already in the runner (so not a revamp to do)

The usual "big CPU revamps" are in upstream upstream already:

- **Multi-threaded list recording:** deferred "thin" lists
  (`crates/larp-gpu/src/list/thin.rs:1-40`); the title's list calls are
  written down and translated on our threads.
- **Early submission:** send-as-prepared (`host/sendprep`), 0.3–0.8 ms gained
  a frame in the `q073c` log.
- **Async compute on a true compute queue,** on by default
  (`crates/larp-gpu/src/queues.rs:84-101`).
- **Pipeline/shader caching and warm-up:** shader cache plus Omega's
  `patch 5-warm-gameplay-shaders.patch`.
- **Asynchronous residency** of new read-only textures
  (`crates/larp-gpu/src/residency.rs:1-13`).
- **Translator optimizations:** the 57 shader switches in
  `crates/larp-shader/src/lib.rs:130-187` are on unless set to 0
  (`emit/lower.rs:502-512`).
- **116 hand-written replacement shaders** (`shaders/replace/`), mostly the
  RT shadow traces, reflections' V-buffer, screen-probe GI, volumetrics, the
  G-buffer pixel shaders and the final post pass.

Because the card is 93–99 % busy, more CPU threading will not raise average
FPS. CPU work only matters for 1% lows (item 6).

## 3. Ranked revamps

Gains are estimates from the code and the numbers above, not measurements.
"Visual" means the change keeps the picture the same.

| # | Revamp | Expected gain | Risk | Effort | Visual |
| --- | --- | --- | --- | --- | --- |
| 0 | Per-pass GPU profile (prerequisite) | none by itself; picks the targets | none | S | same |
| 1 | Omega replacement shaders for the costliest passes | 5–15 % of frame | medium | M–L | same (checked) |
| 2 | Offline GPU replay for any pass | enabler; fewer game runs | low | L | same |
| 3 | Cut 4K output-size work and VRAM | 4K only, likely 2–8 ms | low–med | S–M | same or near |
| 4 | Fast-trace BLAS in layer-owned memory | 1–3 ms if RT is 20–30 % | med–high | L | same |
| 5 | Keep both queues overlapping | 0–5 % | medium | L | same |
| 6 | Frame pacing for 1% lows | lows, not average | low | S | same |
| 7 | More CPU-side work (PGO, submit) | ~0 while GPU-bound | low | M | same |
| 8 | Fork the shader translator | unknown | high | XL | same |

### 0. Per-pass GPU profile first

`LARP_CARD_TIMES=1` (`crates/larp-gpu/src/cardzones.rs:56-77`, `:115-120`)
already sums the card's time by program and prints the heaviest forty with
each frame line, plus the time a queue stood idle or waited for the other
queue ("behind"). It has never been run on the owner's card.

Proposed, when the owner allows a short session: three runs of about 5 minutes,
Neural Rendering off, same save and pad script:

1. 1920×1080 native (DLAA),
2. 3840×2160 Quality (1440p render),
3. 3840×2160 Performance (1080p render).

Run 3 minus run 1 is the cost of 4K output alone (same render size), which
splits the +16.7 ms into render-size and output-size parts. Adding
`clocks.sm,power.draw` to the bench's nvidia-smi sampling tells whether the
card is latency-bound (full clock, low power, as Darner was on 4 Dec) or
throughput-bound. Every item below is ranked by guess until this exists.

### 1. Replacement shaders for the costliest remaining passes

The mechanism is built (`crates/larp-gpu/src/shader_replace.rs:1-40`,
`shaders/replace/README.md`): HLSL by program hash, same interface as the
translation, swapped at bind. Upstream's 116 replacements cover RT traces and
some G-buffer shaders. The card-times list from item 0 names the top programs;
any in the top ten that has no file in `shaders/replace/` is a candidate.
Typical win per translated-shape program is 20–50 % of that program's time
(the RT trace replacements upstream were made for that reason). With the top
five non-replaced programs at 1.5–5 ms together, that is 5–15 % of the frame.

- Risk: a replacement that differs from the console's output shows as
  flicker or wrong colour. The exact-output checks of item 2 and
  `docs/visual-regression.md` in the upstream tree guard it.
- Upstream friction: low. Replacements are separate files, so rebases on new
  upstream versions do not conflict. Offer good ones upstream.

### 2. Offline GPU replay for any pass

`docs/gpu-replay.md` (upstream tree) captures one pass's inputs during play and
replays it with the game closed, with timing and an exact pixel compare. Today
it supports one workload: the RCAS sharpen. Extending the capture to "the
Nth dispatch or draw of program `<hash>`" (inputs, root data, bound views)
would let every replacement in item 1 be timed and checked with the game
closed. This matches "occasional testing only": one capture session gives
material for weeks of shader work. It is a `--features replay` build, so
normal builds are unchanged.

### 3. Output-size work and VRAM at 4K

Everything here runs at 3840×2160 every frame:

- **Neural Rendering** (`crates/larp-gpu/src/dlss/nr.rs:18-40`): a proxy
  pass, the model, and a second pass, on the graphics queue behind every
  compute flight. Its working size is the `neural_rendering_scale` setting
  (whole, 3/4, 1/2; `larp-game/src/settings.rs:547`). The bench ran it at
  full 4K. Off is the owner's toggle; 3/4 is a small visual change.
- **Ray Reconstruction** evaluates to the output size, after three G-buffer
  conversion passes (`crates/larp-gpu/src/rr.rs:1-7`). With RR on the title's
  own reflection and shadow denoisers still run
  (`apps/larp/src/run.rs:503-520`); turning those off gave artifacts and
  16–34 % slower reflective scenes upstream, so leave them.
- **SR kept in standby beside RR** (`LARP_DLSS_KEEP_SR`, `dlss.rs:1503-1510`)
  holds a second 4K DLSS feature in VRAM to avoid freezes when RR falls back.
- **RCAS sharpen** at 4K, and the title's final post pass at 4K.

Changes that keep the picture: free the standby SR feature when card memory
is above about 90 % of budget; fuse the RCAS pass into the pass that follows
it; run NR off in FPS benches. The 5060 Ti has a PCIe 5.0 x8 link, so any
spill past 16 GB costs far more than on an x16 card; at 15.3 GB the 4K run
with NR is at that edge. Gain is 4K-only and depends on item 0's run 3.

### 4. Fast-trace bottom-level structures in layer-owned memory

`crates/larp-gpu/src/rt.rs:3800-3829`: only top-level structures get
`PREFER_FAST_TRACE`. Static bottom levels keep the title's build flags,
because fast-trace builds are about 1.47× larger on NVIDIA and no longer fit
the title's fixed pool slots, which once left holes in RT shadows (upstream
issue #66). Prebuilt structures already live in layer-owned slabs
(`rt.rs:44-52`, `Slab`, `Lease`). The revamp: give every static bottom level
host storage of the layer's own (the title keeps its addresses as names, as
it does for prebuilt ones), then build with fast trace and compact it.

- Gain: faster traversal in every RT trace (shadows, reflections, GI probes).
  If RT traces are 20–30 % of the frame, 5–15 % faster traversal is 1–3 ms.
- Cost: more card memory before compaction, and the title's RT budget maths
  no longer equals what the card holds.
- Risk: medium-high; the same area had shadow holes and NVIDIA hangs on
  compaction during updates (`rt.rs:3851-3854`).

### 5. Keep both queues overlapping

Async compute only helps while the queues run side by side. The layer puts a
queue behind every flight of the other when it cannot tell what a pass reads
(`WHY_UNTOLD`, `crates/larp-gpu/src/queues.rs:166-175`: views picked from a
heap by computed index are not tracked), and Neural Rendering waits behind
every compute flight (`nr.rs:24-28`). Card times (item 0) report this as
"behind". If it is large, track heap-index reads by heap range so only real
conflicts wait. Gain 0–5 %; a wrong dependency shows as flicker, so it needs
its own review.

### 6. Frame pacing for 1% lows

The 4K hitch lines show `thin_wait_ms` up to 17 ms: the submit waited for
deferred list translation. More or higher-priority thin threads
(`LARP_THIN_THREADS`, `LARP_THIN_PRIORITY`) or pinning them off the cores
the title's workers use would trim those spikes. It raises 1% lows, not the
median.

### 7. More CPU-side work

PGO (planned 11 Dec, paused), more submit threading and more caching all cut
CPU time that is already far under budget. Worth doing only after the GPU
work moves the bottleneck, or for the heaviest city scenes.

### 8. Forking the translator

`larp-shader` is about 85,000 lines and changes with every upstream release.
Omega changes there would conflict at each rebase. Leave codegen to upstream
and take new upstream releases instead.

## 4. Honest outlook

- **1080p native, 30 locked:** −2.4 ms is reachable with items 1 and 4, or
  with item 1 alone if the top programs are poorly translated.
- **4K Quality, 28–32:** the official 4K benchmark uses DLSS Quality
  (2560×1440 render) with the owner's game options, so a lower render scale
  or lighter options are not on the table. That leaves −17 to −19 ms (a third
  of the card's frame) to come from the runner. Items 1, 3 and 4 together
  might give 15–25 %, which is short of it on today's numbers. Closing the
  rest means going deeper on the same items: replacements for every program
  in the top twenty of the 4K card-times list, not the top five, and every
  pass after the upscaler made as cheap as it can be at 4K. Item 0's run 3
  (4K Performance) decides how much of the gap is output-size work, and so
  how far item 3 can go. Neural Rendering, when on, adds to the gap; FPS
  claims for the official run should state whether it was on.

## 5. Suggested order

1. Item 0: one short profiling session, with the owner's OK, NR off.
2. Item 3's picture-neutral parts (standby SR, RCAS fusion) if run 3 shows
   output-size work is large.
3. Item 2, then item 1 on the top programs, checked offline.
4. Item 4 if RT traces are near the top of the list.
5. Items 5 and 6 from what card times show.

## 6. Measured per-pass card times, 15 December evening

`LARP_CARD_TIMES=1` runs on the owner's card (RTX 5060 Ti), Series X,
hardware RT, frame generation off, Neural Rendering off, the owner's other
settings. Two 4K Quality runs from earlier that evening, then three short runs
(one minute measured after a 10 s settle; scenes differ between runs, so
compare the per-pass rows, not the FPS). Card time is ms a frame on the
graphics queue; the compute queue ran nothing (0.00 ms) in every run.

| Run | Output → render | Upscaler | FPS | Card time | DLSS pass | Card idle | of it: work not yet sent |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| 4K Q (2 runs) | 3840×2160 → 2560×1440 | RR | 18.0–18.8 | 48–53 ms | **11.4–13.1 ms** | 3.5–6.0 ms | 1.9–3.6 ms |
| 1080p native | 1920×1080 → 1920×1080 | RR (DLAA) | 29.1 | 31–32 ms | 6.1–6.2 ms | 3.3–4.9 ms | 0.9–2.7 ms |
| 4K Q, RR off | 3840×2160 → 2560×1440 | SR | 28.0 | 27–33 ms | 3.0–3.2 ms | 3.3–3.7 ms | 1.1–1.4 ms |
| 4K Q, Reflex off | 3840×2160 → 2560×1440 | SR (RR not made) | 23.1 | 44–46 ms | 2.9–3.1 ms | 1.7–2.1 ms | ~0 |

What this changes in the ranking:

1. **Ray Reconstruction is the largest single cost at 4K: 11.5–13 ms, a
   quarter of the frame.** DLSS Super Resolution at the same sizes takes
   3.0 ms, so RR costs about **8.5 ms more** at 4K (and the title's own
   denoisers still run under RR, `apps/larp/src/run.rs:503-520`). In the
   19.1 FPS baseline scene that is roughly 52 → 44 ms, about 23 FPS. RR's
   cost follows the output size (6.2 ms at 1080p, 11.5 at 4K). Options:
   RR off at 4K (a picture change: the owner's call); a cheaper RR model
   preset (`LARP_RR_PRESET`, default F, `crates/larp-gpu/src/rr.rs:107-126`),
   to be timed and compared by eye; nothing in the runner can make NGX's
   own evaluation cheaper.
2. **Reflex costs about 1.5 ms of card time a frame** when the card is the
   limit: with it on, the title starts recording 28 ms after a present and the
   card waits 1–3.6 ms for work not yet sent; with it off that wait is gone
   and idle falls from 3.3–3.7 to 1.7–2.1 ms. No picture change, more input
   latency. A middle way: keep Reflex but let one frame's work queue ahead
   when the card was idle last frame.
3. The title's own work has no single big pass: the heaviest pixel programs
   are 1.5–2.2 ms each (`19acd330dacc8f32`, `3b8e20bfbc47af72`,
   `2af15279e972b948` at 4K Q), then a long tail over about 1,600 kinds.
   Replacement shaders (item 1) still apply, but each wins under 1 ms.
4. Small fixed items: the present's copy 0.55 ms plus 0.47 ms idle behind it,
   depth texture twins 0.54 ms, RT structure builds 0.5 ms, RCAS 0.27–0.33 ms,
   waits for the copy queue 0.7–1.2 ms.

The Reflex-off run's RR feature was never made in its short window, so it ran
SR; its FPS is not a Reflex-only result. Repeat with RR running before
quoting a Reflex gain in FPS.
