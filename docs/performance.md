# NVIDIA Series S performance

## Resolution reporting

Report every FPS result with both the internal render resolution and the output
resolution/target (for example, `1280×720 render → 1920×1080 output`). State
whether the FPS is base or frame-generated/presented. If the logs do not record
one of the resolutions, write **not recorded**; do not infer it from the console
profile or DLSS mode. Historical results below retain that distinction.
For older entries without a per-run resolution note, the source notes did not
preserve the render and/or output resolution; treat those values as
**resolution not recorded**, not as results at an assumed default.

**RTX 5060 Ti 16 GB:** Older story gameplay on this card was reported as **15–25 base FPS** at 1920×1080 output, with internal render resolution not recorded. Later tables on this page, including the 29 December sessions, sit above that range. Compare only like with like. The current goal is 40 base FPS.

## Two play sessions on the test builds · 29 December 2026

1280×720 render → 1920×1080 output, DLSS Quality, Ray Reconstruction and raw reflections on,
Neural Rendering off, frame generation 4×. Raw FPS, from the five-second windows with at least
1,500 draws a frame.

| Build | Played | p10 | Median | p90 | Windows at 40 or more |
| --- | ---: | ---: | ---: | ---: | ---: |
| V1263 (speed changes from the fork), card timing on | 78 min | 25.9 | 31.8 | 37.2 | 5 % |
| V1291 (`combined`, second version), card timing off | 84 min | 31.5 | 35.6 | 43.6 | 19 % |

The scenes differ and card timing costs time itself, so the 3.8 FPS between them is not a
measurement of the build. V1291 by load: 43.6 at 2,500 to 3,499 draws, 40.8 at 3,500 to 4,999, 35.6
at 5,000 to 6,999, 33.9 at 7,000 to 8,999 and 33.2 above.

The timed session says where a 32 ms frame goes: the card had work for about 24 ms and stood
had nothing of the title's for 7.7. Of those, 3.2 ms were behind the present, mostly frame
generation's own work, since with frame generation off the same gap was under 1 ms. About 2.5 ms
waited for work not sent yet, up to 1 ms for the 55 to 70 MB a frame that go up to the card, and
0.9 ms fell between some 190 lists. Ray Reconstruction took 3.0 ms and no pass of the title more
than 0.62 ms. So the way to 40 is many small things, not one expensive effect.

The driver's own figure was 95 to 97 % busy in a heavy view at 27 FPS, at 100 of 180 W. That
suggests that much of the card waits between small passes. It has not been measured further.

## Play log on the 0.9.x base · 26 December 2026

1920×1080 output, DLSS Quality (1280×720 render), raw reflections and Ray
Reconstruction on, Neural Rendering off, frame generation 4×, runner
`V1110+c061b37`, two hours of play. Gameplay windows: median 28.6 base FPS
(p10 24.6, p90 35.1), 806 hitches at 8 a minute, 598 of them mostly
`thin_wait_ms`. Details in [the 40 FPS handoff](HANDOFF-fps40.md).

## Omega FPS play-log baseline · 20 December 2026

The owner confirmed this session used **Omega FPS**. The log recorded
1920×1080 render → 1920×1080 output, DLSS preset K, hardware RT and DLSS
Frame Generation at 4×. Ray Reconstruction and Neural Rendering were off.
The table uses the base FPS counter. It excludes title and low-draw windows.
Draw count is a workload proxy.

| Draws/frame | Five-second windows | Median base FPS | Median frame time | Median CPU preparation | Median CPU copy |
| --- | ---: | ---: | ---: | ---: | ---: |
| 2,000–3,999 | 1,148 | 28.0 | 35.7 ms | 4.8 ms | 0.1 ms, 0.8 MB/frame |

The matching windows reported zero pipeline-related drops or pending
pipelines. Median GPU time was not available from this run. At the median,
the 33.3 ms target is 2.4 ms away. This is a starting point for this scene
range. It cannot establish performance in heavier scenes or with frame
generation off.

## In-flight write snapshot test · 21 December 2026

Series X at 1920×1080 render → 1920×1080 output, hardware RT, DLSS preset K,
Omega FPS, frame generation off and mods off. Both runs used one diagnostics
binary and copies of the same Story save. The first run took 171 seconds to
reach gameplay and started without a warm pipeline manifest. The second took
61 seconds and loaded 105,187 manifest entries. Screenshots showed different
camera directions and traffic despite the same timed input. The table is
exploratory, and 1% lows approximate the median window's 99th-percentile
present interval.

| Phase | Snapshot | Windows | Base FPS | Frame ms | CPU prep ms | Estimated 1% low | Draws/frame | VRAM MiB |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Stationary | Off | 8 | 31.15 | 32.10 | 15.80 | 23.42 | 4,133 | 9,175 |
| Stationary | On | 8 | 30.65 | 32.60 | 14.60 | 22.30 | 4,586 | 9,388 |
| Camera pans | Off | 4 | 26.10 | 38.25 | 16.15 | 17.51 | 5,225 | 9,235 |
| Camera pans | On | 4 | 27.25 | 36.75 | 15.10 | 19.53 | 5,875 | 9,451 |

Across all settled gameplay windows, the arithmetic average was 28.89 FPS
with the snapshot off and 29.51 FPS with it on. The pan averages were 26.08
and 27.25 FPS. Filtering to the overlapping workload band of 4,500–5,500
draws per frame gave 27.22 FPS off (6 windows) and 29.61 FPS on (23 windows).
This post-run filter suggests where to retest. Draw count does not control
camera direction, traffic, scene age or cache history.

No sampled window reported dropped pipeline work or backlog. Submission
ordering violations and sends with unsent dependencies were zero. The
workload differences prevent attributing the CPU preparation or FPS changes
to the candidate. It stays disabled in the isolated build.

## Omega Quality recording threads and bias mask · 21 December 2026

Four diagnostics runs used the previous copied Story save, Series X,
1920×1080 render → 1920×1080 output, hardware RT, Omega Quality, RR preset F,
Neural Rendering on, and frame generation off. Each measured run loaded
the same warm pipeline manifest with 105,187 entries. Internal frame
capture was enabled. Samples below start 10 seconds after the first
upscaler evaluation and exclude windows below 2,000 draws.

| Title recording threads | RR bias policy and logged source | Windows | Avg. base FPS | Median frame ms | CPU prep ms | Estimated 1% low | Draws/frame | Avg. VRAM MiB |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 6 | Auto, luminance | 12 | 24.63 | 40.60 | 12.55 | 12.45 | 4,126 | 10,150 |
| 5 | Auto, luminance | 12 | 22.77 | 43.85 | 12.90 | 11.32 | 3,355 | 9,969 |
| 6 | Title only, none available | 11 | 20.10 | 51.40 | 13.10 | 10.03 | 3,428 | 10,305 |
| 5 | Title only, none available | 20 | 24.02 | 40.70 | 13.70 | 11.96 | 4,168 | 10,186 |

The first logged camera positions agreed to within 0.03 title-coordinate
units and the forward vectors were nearly identical. The captures then
diverged. Two runs stayed in the opening view while the others moved into
roadside traffic. Two scheduled confirmation presses and time-based pan
commands could land in different phases as startup took 50–96 seconds.
Reject these runs as a matched comparison. Neither five threads nor
changing the bias mask demonstrated a repeatable improvement.

No counted window reported pipeline drops. Six threads with the title-only
mask reached two pending pipelines. CPU copies were about 0.1 ms and
0.8–0.9 MB per frame at the medians. Submission ordering violations and
sends with unsent dependencies were zero. The FPS estimates use the
median of each window's 99th-percentile present time. The GPU-time field
does not represent complete workload time, so use the logged GPU busy
samples or a separate instrumentation pass for attribution.

## Sandbox reflection baseline · 21 December 2026

The copied Sandbox save used Series X, Omega Quality, 1920×1080 render
→ 1920×1080 output, six recording threads, RR preset F, Neural Rendering on
and frame generation off. With Kerosene loaded, the owner parked a fully
chromed Bison and a red gloss Carbonizzare together and captured a side
hold, continuous camera movement and a shallow front-angle hold. Both
vehicles were saved as presets in the scratch profile.

| Gameplay phase | Five-second windows | Median base FPS | Median frame time | Median draws/frame |
| --- | ---: | ---: | ---: | ---: |
| Mostly stationary side view | 19 | 19.4 | 51.6 ms | 8,921 |
| Moving side view | 13 | 18.5 | 54.1 ms | 9,351 |

There were no pipeline or indirect-execution drops in those windows. The
runner recorded a PNG every 48 frames. The different camera workloads and
capture overhead make this a visual baseline. Use an uncaptured run for
the FPS comparison and a denser frame sequence for temporal grain.

## Live Ray Reconstruction comparison · 21 December 2026

A copied Sandbox reopened by the bicycle shop with Series X, Omega
Quality, 1920×1080 render → 1920×1080 output, six recording threads and
frame generation off. Neural Rendering was turned off before the measured
phases. DLSS used preset K with RR off and preset F with RR on. The Bison
Chrome stayed parked. The purple car and red van served as the painted
references because spawning the red gloss preset would despawn the pickup.
The logs confirm the live off/on/off switches. The closest stationary
pair spans six seconds, with the two views on either side of the final
switch. The title spatial filters and history remained enabled in both
modes under the runner's default policy.

| Gameplay phase | RR | Windows | Median base FPS | Median frame ms | Present p95 ms | Draws/frame |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Side hold | Off | 6 | 19.6 | 51.00 | 66.85 | 9,332 |
| Side hold | On | 6 | 20.8 | 48.05 | 71.50 | 8,995 |
| Moving pan | Off | 5 | 19.8 | 50.40 | 64.60 | 9,712 |
| Moving pan | On | 5 | 20.0 | 50.10 | 71.30 | 8,744 |

Present p95 is the median of the five-second windows' 95th-percentile
intervals. CPU copies were 0.4 ms and 1.4–1.5 MB per frame at the medians.
The sampled windows logged zero pending pipelines and no pipeline or
indirect-execution drops. The camera paths, traffic and sunset changed
between passes. Capture was active every 12 frames, so the table cannot
establish a performance gain or a regression.

The reversal showed similar stationary reflection structure with RR on
and off. Moving chrome remained soft in both passes, and the gloss
references did not establish a visual winner. Retain both presets as
shipped. The next experiment is the existing longer-history switch with
a fixed denoiser, fixed time of day and the same parked cars. Follow any
visual gain with capture-disabled timing.

## Parked car before and after · 21 December 2026

Two builds from the same source, differing only by patches 149 and 202 to
207, on the RTX 5060 Ti and Ryzen 5 9600X. Series X, Omega Quality, 1920×1080
render → 1920×1080 output, DLAA, hardware ray tracing, Ray Reconstruction and
Neural Rendering on, frame generation off, driver 621.47. A copied Sandbox
save, the same scripted walk to a parked purple car, order before, after,
after, before. A speck is a pixel whose brightness differs by more than 10 of
255 from the median of its 3×3 neighbourhood, counted inside the car's
grille in one still frame.

| Run | Specks in the grille | Mean difference |
| --- | ---: | ---: |
| Before 1 | 26.2 % | 8.5 |
| Before 2 | 26.8 % | 8.0 |
| After 1 | 12.1 % | 4.4 |
| After 2 | 9.3 % | 3.9 |

Two more runs of the after build with only `LARP_PINGPONG_EXCHANGE=1` kept the
clean grille, so the exchange shortcut is not its cause. The hood and fender
reflections look the same in all six runs.

The walk ends at a slightly different spot each time, and the speck share
also depends on the viewing angle (3 to 16 % in clean runs). The opening
camera after loading is identical between runs until the first button press.
Specks in the grille in that view:

| Extra texture sharpness (patch 149) | Specks | Notes |
| --- | --- | --- |
| On | 24.7 %, 22.6 %, 24.8 % | After build |
| Off | 12.4 % | Before build |
| Off | 14.9 % | After build |
| Off | 9.8 % | After build, `LARP_DLSS_BIAS_MASK=off` |
| Off | 5.1 % | After build, Neural Rendering off |

The sharpness makes the dot pattern, on both builds.

The grille's own bars and badge count as specks too, so zero is not the
target. The parked traffic and the walk's end point vary between runs, so
frame rates from this scene are not compared.

Frame rate was measured in the opening view of a copied Story save, capture
off, same hardware, resolution and tuning as above, frame generation off. The
median covers the last 30 seconds of each run. A slow start misses the last
scripted presses and stays on a closer camera that costs more, so compare
only within one camera.

| Preset | Camera | Before, base FPS | After, base FPS | Draws/frame, before and after |
| --- | --- | ---: | ---: | ---: |
| Omega Quality | Close | 23.5 | 23.4 | 3,324 and 3,296 |
| Omega Quality | Normal | 26.8 | 26.7 | 3,092 and 3,067 |
| Omega FPS | Close | 32.0 | 31.8 | 3,312 and 3,288 |
| Omega FPS | Normal | 37.3 | 38.0 | 3,123 and 3,070 |

One run per cell. GPU 92 to 98 % busy, CPU preparation 4.5 to 5.4 ms, no
pipeline drops. The patches cost no measurable frame rate, and the
two CPU patches (205 and 206) gain none in this GPU-limited view.

## Bathroom mirror and Ray Reconstruction · 22 December 2026

One build (the after build above) on the same hardware, Series X, 1920×1080
render → 1920×1080 output, DLAA, hardware ray tracing, frame generation off,
Neural Rendering off unless stated. A copied Story save that starts next to a
bathroom mirror, the same scripted stick input, one capture every second to
fourth frame.

With the camera still, the mirror is as steady as the wall beside it in both
presets. The fault shows while a reflection moves across the hazy part of the
glass:

| Settings | Moving reflection in the haze |
| --- | --- |
| Omega FPS | Breaks into sand, seen in two runs |
| Omega FPS, `reflection_quality = ultra` | Same sand |
| Omega FPS with Omega's reflection tuning on | Same sand, one run (two more missed the mirror) |
| Omega FPS with only Ray Reconstruction on | Clean, same camera and moment |
| Omega Quality, half-size and full-size reflections | Clean, two runs each |

Ray Reconstruction is what removes it. Its cost in the normal opening view of
the copied Story save, capture off, median of the last 30 seconds:

| Omega FPS | Base FPS, each run | Draws/frame | GPU busy |
| --- | --- | --- | --- |
| As it is | 38.0, 38.0 | 3,042 and 3,081 | 97 to 98 % |
| Ray Reconstruction on | 32.3, 32.4, 32.2 | 2,998 to 3,030 | 98 % |

That is 4.6 ms per frame, or 15 % of the frame rate.

The runner's two other Ray Reconstruction models cost the same or slightly
more: D 32.1 and 31.7, E 31.8 and 31.8 base FPS. The default, F, stays.

## Half-size and full-size reflections · 22 December 2026

Patch 156 (18 December) makes Medium global illumination the default of the
Omega tuning, and Medium traces reflections at half the render size, 960×540
here. `OMEGA_GI_MEDIUM=0` goes back to Ultra, which traces them at full size.
Same build, hardware and Omega Quality settings as in the section above.

| Reflections | Specks in the parked car's grille | Base FPS, parked car, last 20 s, capture on | Base FPS, Story opening view, capture off |
| --- | --- | --- | --- |
| Half size (default) | 13.5 to 20.0 %, mean 16.7 % | 26.4, 25.5 | 26.6, 27.5, 27.8 |
| Full size | 11.2 to 16.8 %, mean 13.8 % | 26.0, 24.7, 24.5 | 26.8, 27.0, 26.9 |

Three still frames from each parked-car run, two runs at half and three at
full size. With full size the headlight surround, the grille bars and the chrome bumper
look smoother, but the ranges overlap and the passing traffic differs between
runs. A patch of dots on the hood beside the scoop stays at both sizes when a
bright vehicle is behind the car. Full size costs about 0.4 to 0.9 FPS in
these views. The default stays at half size.

## Reflex wait without generated frames · 21 December 2026

Six runs of one build in the close opening view of the copied Story save,
Omega FPS, 1920×1080 render → 1920×1080 output, `frame_generation = 4x`, Reflex
On + boost, order keep, skip, skip, keep, keep, skip. The runner logged one
presented frame per base frame throughout: Windows holds DLSS frame
generation while the game window is not in front. The runs therefore compare
the Reflex wait alone and say nothing about generated frames or input delay.

| Reflex wait (test patch, not shipped) | Base FPS | Draws/frame | GPU busy |
| --- | --- | --- | --- |
| Kept | 30.7, 30.6, 30.9 | 3,366, 3,330, 3,326 | 96 to 98 % |
| Skipped | 31.3, 31.2, 31.2 | 3,288, 3,301, 3,288 | 98 % |

A valid test needs a person at the PC with the game in front, watching the
Reflex row of the stats panel for latency. Until then the wait stays, and
the patch that can skip it, adapted from upstream 0.7.8, is not in the runner.

## Submit ahead and five recording threads · 21 December 2026

Nine runs of one build in the normal opening view of the copied Story save,
Omega FPS, 1920×1080 render → 1920×1080 output, hardware ray tracing, frame
generation off, capture off. Button presses go on until 130 seconds, so slow
and fast starts end on the same camera. Median of the last 30 seconds.

| Setting | Base FPS, runs 1 to 3 | Draws/frame | CPU preparation |
| --- | --- | --- | ---: |
| Default (six threads, async compute off) | 38.2, 38.5, 38.2 | 3,009 to 3,042 | 4.8 to 5.1 ms |
| `LARP_SUBMIT_AHEAD=1` | 38.5, 38.3, 38.5 | 3,012 to 3,056 | 4.9 to 5.3 ms |
| `LARP_SUBRENDER_WORKERS=5` | 38.5, 38.8, 38.4 | 3,080 to 3,102 | 5.5 to 5.8 ms |

GPU 96 to 98 % busy, no pipeline drops. Neither setting gains more than the
spread between runs, so both defaults stay. The view is light and
GPU-limited. A heavy scene with long waits for the CPU could still differ.

## Reflection history trial · 21 December 2026

The scratch runner isolated ramp 5 from ramp 3. It used the copied
Sandbox save, Series X, native 1920×1080 render and output, hardware RT,
six recording threads and Frame Generation, Ray Reconstruction and
Neural Rendering off. Logs verified the title roughness floor and
extended trace range in both configurations. After startup drained
its pipeline queue, ramp 5 captured the parked chrome Bison.

| Ramp 5 gameplay phase | Five-second windows | Median base FPS | Median frame ms | Present p95 ms | Draws/frame |
| --- | ---: | ---: | ---: | ---: | ---: |
| Side hold | 15 | 22.4 | 44.7 | 60.7 | 8,862 |
| Cinematic views | 17 | 23.6 | 42.3 | 59.8 | 6,688 |

Present p95 is the median of each window's 95th-percentile interval.
Both phases used internal frame captures. The sampled intervals
reported zero pipeline drops, pending pipelines and indirect drops.
The ramp-3 run passed shader preparation but timed out at the local
player picker. Only ramp 5 reached the truck, so keep the shipped
ramp and repeat with the same parked scene before selecting a winner.

## Latest play-log observations · 19 December 2026

The 17:30–18:45 ordinary play log from runner slot
`v063-80f21666e1a66d49-38adfa5e` recorded 1920×1080 render → 1920×1080
output at DLSS initialization, Ray Reconstruction preset F and a Neural
Rendering evaluation. Frame generation was set to 4× and briefly paused in
some stretches. The table uses the runner's base FPS counters after
initialization and groups five-second windows by draw count. Windows below
2,000 draws were excluded to reduce contamination from menus and transitions.
Draw counts are a workload proxy and do not identify exact scenes.

| Draws/frame | Windows | Median base FPS | Median frame ms | 95th-percentile window ms | Median preparation ms | Time to cut for 30 FPS at the median |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 2,000–3,999 | 77 | 24.3 | 41.1 | 48.0 | 4.6 | 7.8 ms |
| 4,000–5,999 | 91 | 21.8 | 45.8 | 51.1 | 5.8 | 12.5 ms |
| 6,000–7,999 | 129 | 20.5 | 48.8 | 54.5 | 6.6 | 15.5 ms |
| 8,000–9,999 | 88 | 19.2 | 52.1 | 58.0 | 8.3 | 18.8 ms |
| 10,000+ | 62 | 17.9 | 55.7 | 64.7 | 9.9 | 22.4 ms |

The 95th percentile describes window averages. The log's per-frame GPU
field had a median of zero in every group and cannot locate the bottleneck.
There were no pipeline-related dropped draws in those windows and one
sample with a pipeline being made. Late local memory was about 10.9 of
14.3 GB (as reported in the log), with at least 2.9 GB of headroom and zero
over-budget samples in the last three memory summaries. Median CPU copy
time was 0.1–0.2 ms. At 8,000 or more draws the goal needs 36–40% less
median frame time, and more to reach the 33.3 ms budget on slow frames.
This ordinary session does not isolate frame generation or Neural Rendering.

### Saved native 1080p GPU timing captures

Both captures used 1920×1080 render → 1920×1080 output, DLAA, Ray
Reconstruction preset F, and frame generation off. These are different
workloads from each other and from the latest play session. GPU pass costs
are weighted by the number of frames in the recorded graphics timing windows.

| Capture | Base FPS | 1% low | Draws/frame | GPU busy | Ray Reconstruction | Graphics queue gaps | Waiting for CPU send |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 15 Dec, 12 timed windows | 29.1 | 18.5 | ~5,625 | 96.5% | 6.14 ms | 3.16 ms | 1.19 ms |
| 17 Dec, 60 timed windows | 38.4 | 25.9 | ~2,261 | 99% | 5.81 ms | 2.41 ms | 0.97 ms |

The CPU-send column is included in the graphics queue gaps. Waiting behind
the copy queue accounted for 0.90 ms and 0.61 ms of those gaps, respectively.
The older CPU sampling capture also spent most submit and command-list samples
in waits (63% on the submit thread and at least 77% across list workers).
It is useful for identifying functions such as descriptor table setup and
write tracking, but its sampled percentages do not predict frame savings
on the current runner.

The measured queue gaps put a low ceiling on CPU submission changes in
these captures. Keep resolution, RT, RR and the selected quality settings
fixed. On the current build, profile a warm interior and a repeatable
heavy city or foliage view and camera pan at native 1080p, with frame
generation off. Preserve the selected NR setting in the temporary bench
settings. The old harness explicitly turned NR off. Use `LARP_CARD_TIMES=1`
for RR, queue gaps and title work. With NR active,
`LARP_LOG=info,larp_gpu::dlss::nr=debug` enables its existing timer. Capture
`gpu_eval_us` and `gpu_pass_us` from `DLSS neural rendering: GPU timing`.
Keep this instrumentation separate from uninstrumented FPS runs. Follow the heavy
capture to candidate changes that preserve output, such as redundant GPU
copies or repeated work, and validate the frame-time tail and image
stability on the same route. The saved captures do not establish a
quality-preserving path to a stable 30 FPS in heavy scenes.

## Reflection preset comparison pending

The player reported roughly 10 FPS between Omega FPS and Omega Quality.
The runs did not record comparable render and output resolutions or model
states. Earlier GPU timings put Ray Reconstruction at 5.8–6.7 ms across
different scenes. Neural Rendering took a median of 4.85 ms in its
separately timed heavy-scene samples. Those values do not measure the
reflection patch cost. Record frame milliseconds, effective model and
reflection settings, and the exact output and internal resolutions
using the [reflection cost plan](reflection-stability-plan.md#reflection-cost-plan).

## Short late gameplay log · 19 December 2026

Runner slot `v063-241fa08021bb9147-12d3f732` reported 1920×1080 render
→ 1920×1080 output, DLSS native with Ray Reconstruction F, Neural
Rendering active, and Reflex Boost through Streamline. The dense part of
the session ran 4× frame generation. These are base FPS counters. Omit
windows under 2,000 draws. The prior menu period is excluded.

| Minimum draws per frame | Five-second windows | Median base FPS | Median frame time | Median CPU preparation | Median copy time |
| --- | ---: | ---: | ---: | ---: | ---: |
| 2,000 | 8 | 19.6 | 51.0 ms | 8.0 ms | 0.1 ms |
| 8,000 | 6 | 19.55 | 51.1 ms | 8.65 ms | 0.1 ms |
| 10,000 | 3 | 19.2 | 52.1 ms | 10.2 ms | 0.1 ms |

No qualifying window reported a pipeline-related drop or a pipeline being
made. GPU time read zero at the median and cannot attribute the 17.8 ms
between the 8,000+ draw median and the 33.3 ms target. This session provides
neither a matched baseline nor a frame-generation-off result.

At 8,000+ draws there were 36 logged hitches. Median hitch interval was
71.7 ms, deferred-list submission time 16.75 ms, Reflex sleep 35.15 ms,
and host present time 1.0 ms. The latter counters accumulate across
threads between presents and can overlap. The deferred-list number
includes inline translation and worker waits. The large Reflex number
does not identify how much time can be recovered. The local Reflex-ahead
helper bypasses itself while frame generation is requested or running.
Streamline can promote Reflex Off to On while DLSS frame generation is
enabled, so a valid Reflex comparison first disables frame generation.

The log has two missing-guide warnings for Ray Reconstruction and reports
one transition to SR, followed by a return to RR. It shows no repeated
RR↔SR switching throughout the slow period. The finer send path already
issued roughly 12–13 groups per frame in the final five windows. Readbacks
vetoed about 0.6–1.0 split calls per frame, with no dependency-order errors.
The early-send lead of roughly 5 ms does not measure FPS saved.

## Native 1080p heavy-save capture · 19 December 2026

Diagnostics runner from `61588ca1` on RTX 5060 Ti and Ryzen 5 9600X. Series X,
1920×1080 render → 1920×1080 output, DLAA, hardware ray tracing, Ray
Reconstruction F and Neural Rendering on, frame generation off. Used copied
save and graphics settings, the existing shader cache, and mods off. The
runner confirmed both DLSS resolution and the signed Neural Rendering
evaluation. Loaded warm manifest with 105,161 entries. These timings include
diagnostic instrumentation and measure one save. The title-screen frames
are excluded.

| Gameplay phase | Windows | Base FPS | Median frame ms | Approx. 1% low | Draws/frame | CPU prep ms | GPU busy |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Stationary | 4 | 15.75 | 63.55 | 10.66 | 10,110 | 19.30 | 89% |
| Camera pans | 9 | 15.8 | 63.1 | 10.55 | 9,777 | 19.2 | 84% |
| All sampled gameplay | 20 | 15.8 | 63.2 | 10.54 | 9,944 | 19.35 | 85% |

The 1% low is derived from the median per-window 99th-percentile present
interval. There were zero pipeline-related draw drops and zero pending
pipelines in these windows. Median submission-copy CPU time was 0.1 ms for
1.85 MB per frame. Median runner working set was 12.3 GB and GPU memory
usage reported by nvidia-smi was 11.5 GB. The late runner budget summary
reported 5.6 GB of minimum local headroom and zero over-budget samples.

The weighted graphics queue time was 45.16 ms and queue gaps totaled
17.75 ms, including 10.34 ms waiting for CPU submissions and 2.45 ms behind
copy-queue waits. The marked Ray Reconstruction pass took 6.70 ms. In five
Neural Rendering timer samples, its median evaluation was 4.75 ms and its
median full pass was 4.85 ms. The timer samples occur independently of the
queue aggregates, so do not add these measurements to infer total frame
time. The distance to 30 base FPS was about 29.9 ms at the median. Recovering
all CPU submission waits alone would still leave this capture above 33.3 ms.
This workload had larger CPU-to-GPU gaps than the saved 15 and 17 December
captures. Confirm the size without per-pass timing before treating it as an
installed-runner regression.

An exploratory run with `LARP_SUBMIT_AHEAD=1` used the same source, save,
script, warm cache and graphics settings. Its stationary interval reached
20.5 base FPS at about 7,107 draws per frame, versus 15.75 at about 10,110
draws in the baseline. Near 6,600–7,300 draws, the early baseline yielded
19.4–20.4 base FPS and the trial yielded 20.2–20.9. Frame build workloads
diverged and the trial provided no data near 10,000 draws. Its stationary
queue gaps still totaled 17.16 ms, including 9.87 ms waiting for CPU
submissions. Leave the option off by default. A fixed high-draw view with
the same drawing workload, frame-time tail and visual checks is required
before adopting it.

Two setup issues were corrected before the usable capture. The first run
timed out at shader startup and its warm manifest was reused. A subsequent
setup rejected redirected model search paths. For future diagnostics, place
the signed DLSS and Streamline runtime directories on direct local paths.
Verify that the log records an NR evaluation before using the sample.

### Queue attribution and title draws

Over 1,636 timed frames in the same analysis window, graphics queue work was
45.16 ms. The 17.75 ms between marked lists was made up of 10.34 ms before
the next submission had been sent, 6.66 ms after it had been sent, and
0.75 ms between lists of one submission. Copy-queue waits accounted for
2.45 ms of the after-send category. About 5.66 ms of the after-send gaps
followed copy-back lists, whose marked copy work was 0.33 ms. These
classifications overlap. The gaps can also contain unmarked work, and
timestamp readbacks measured by this capture cost an estimated 0.73 ms
per frame. The diagnostics build additionally ran readback verification
that performs comparison copies. See the
[code audit](fps-revamp-plan.md#heavy-scene-code-audit--19-december-2026)
for the release-build comparison and candidate changes.

## GPU submission range storage · 18 December 2026

Patch 157 reuses the allocated buffer when merging CPU-side ranges for GPU
copies and descriptor tracking. The comparison used the same diagnostics
binary with `OMEGA_REUSE_GPU_RANGES` set to 0 or 1. Both settings used Series X,
1920×1080 render → 1920×1080 output, DLSS native, hardware ray tracing, ray
reconstruction and neural rendering. Frame generation was off in all four
logs. Menu and load frames were excluded. Each run used the same copied
story save, the same timed walk and pan script, and 96 seconds of gameplay
after warm-up. The angle and workload still diverged between runs.

| Run | Base FPS median | Frame ms | Prep ms | P99 frame ms | Draws/frame | Copy MB/frame | End VRAM MB | End working set MB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Off A | 22.0 | 45.5 | 15.6 | 64.7 | 4,146 | 0.70 | 11,547 | 12,383 |
| On A | 14.3 | 70.0 | 20.8 | 99.0 | 11,173 | 2.20 | 11,734 | 12,158 |
| On B | 23.6 | 42.3 | 15.6 | 60.8 | 2,362 | 0.40 | 11,448 | 12,036 |
| Off B | 22.2 | 45.0 | 16.3 | 65.2 | 3,508 | 0.55 | 11,613 | 11,917 |

All timed windows reported zero dropped draws and zero pending pipelines.
The GPU time field read zero at the median in all four runs and did not
provide a useful GPU timing comparison. The B runs entered gameplay at
69 seconds and started timing at 130 seconds. In their 2,000–2,999
draws-per-frame samples, the median was 24.5 base FPS with the patch on
and 24.6 off (ten windows each). No repeatable FPS improvement was shown.
Patch 157 remains experimental. A matched stationary capture before a
timed pan would address the workload difference. Visual parity was not
checked frame by frame.

## GPU time by pass, Runner NG, 15 December 2026 (LARP_CARD_TIMES)

One unattended run on slot `2587eb608205e62d`: Series X, 3840×2160 output with
DLSS Quality (2560×1440 render), Ray Reconstruction on, neural rendering off,
frame generation off, mods off. 18.0 base FPS, 1% low 14.8, about 9,600 draws,
GPU 95 % busy by `nvidia-smi`, 13.7 GB of video memory. Averages over the last
45 five-second lines (about 4 minutes):

| Where the graphics queue's 51.4 ms a frame went | ms a frame | Share |
| --- | ---: | ---: |
| DLSS Ray Reconstruction (one call) | 12.2 | 24 % |
| Gaps between command lists (queue idle) | 4.6 | 9 % |
| — of which a submission not yet sent by the CPU side | 2.6 | |
| — of which sent but not begun (1.05 ms behind a copy-queue wait) | 1.3 | |
| — of which between lists of one submission | 0.7 | |
| Timestamp read-backs and list starts (mostly measurement overhead) | 1.2 | 2 % |
| Layer work: depth twins, texture uploads, RT builds, RCAS | ~2.3 | 4 % |
| The title's draws and dispatches (1,487 kinds) | ~31 | 61 % |
| — the three costliest mesh + pixel draws together | 4.1 | |

The sub-rows of the gaps are parts of the 4.6 ms ("sent but not begun" includes
the copy-queue wait). The compute queue recorded no work. No single title shader costs more than
about 1.8 ms, so replacing shaders gains a little per shader. The largest
single item is Ray Reconstruction at 4K output; the gaps between lists are
the largest item that can be cut with no change on screen.

## Series X, 1080p output, DLSS Quality, start-area walk on a bench build, 17 December 2026

Three unattended runs of 4 minutes on the RTX 5060 Ti rig (Series X, hardware ray tracing, frame
generation off, neural rendering off, the owner's other settings, same story save and walk/pan
route as the 15 December baseline, current Runner NG build). DLSS Quality at 1920×1080 output
renders at 1280×720.

| Run | Base FPS | 1% low | GPU busy |
| --- | ---: | ---: | ---: |
| 1 | 46.3 | 31.8 | 80 % |
| 2 | 39.3 | 25.7 | 74 % |
| 3 | 40.5 | 27.7 | 80 % |

The median is 40.5 base FPS (1% low 27.7). The runs spread by more than the 1 % seen on the
15 December runs, so read it as roughly 39–46. It is a light scripted walk (about 3,100 draws a frame) on a bench build, not real gameplay: the owner sees 23–26 FPS playing, so this is not on the README card. The
RTX 5080 rig has not been measured at this setting either.

## Omega Runner NG matched baseline, 15 December 2026

RTX 5060 Ti 16 GB, Ryzen 5 9600X, 32 GB. Series X, hardware RT, DLSS
(DLAA for native), Ray Reconstruction on, frame generation off, mods off,
the owner's other graphics settings. Each run: a pinned runner copy, a fresh
copy of the owner's story save (Dawson Farms), scripted pad input that walks
back and forth and pans the camera, 240 s measured after a 60 s warm-up.
Base FPS is the median of 5-second frame lines; the 1% low is 1000 divided by
the median 99th-percentile time between presents.

Build before the 0.7.3 rebase (slot `7e7c8ca910651086`), 4 runs each,
interleaved, run-to-run spread under 1 %:

| Output → render | Base FPS | 1% low | p99 frame | Worst frame | CPU prep | Draws | GPU busy | VRAM |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1920×1080 → 1920×1080 (DLAA) | 28.0 | 26.3 | 38 ms | 41–54 ms | 4.0 ms | ~2,830 | 99 % | 9.9 GB |
| 3840×2160 → 2560×1440 (Quality) | 19.1 | 18.3 | 54.5 ms | 57 ms | 4.2 ms | ~2,810 | 99 % | 12.2 GB |

No draws were dropped. The card is the limit at both sizes; CPU preparation
is far below the 33.3 ms budget.

upstream 0.7.3 build (slot `e089360c4716bf9f`): one 1920×1080 native run gave
31.9 base FPS, 1% low 28.2, worst frame 77 ms, GPU 98 % busy, but at ~3,970
draws, because it reached the world only at 358 s, after the walk had
started; it is not matched. The two runs before it stayed on the start
screen past the 600 s boot timeout while the new build's shaders were
prepared. Repeat matched runs with a warm cache before attributing a gain.

Later on 15 December, on the 0.7.3 build with prompt routes (slot
`092bf9f8ea0b639f`), the same save and walk saw very different scenes: 1080p
native 29.0 base FPS (1% low 25.4) at ~4,200 draws and 21.9 (1% low 18.0) at
~10,700 draws; 4K Quality 16.6 (1% low 15.0) at ~3,800 draws with 15.3 GB of
video memory in use. The GPU stayed 93–96 % busy. Walk-based runs do not
repeat the scene closely enough to compare builds; see the
[FPS revamp plan](fps-revamp-plan.md).

## upstream v0.6.3 comparison, 12 December 2026

The owner reported about 21 FPS at native resolution and 30 FPS on
Balanced in the upstream runner. Neither render nor output resolution was
recorded. Frame generation and camera conditions were not controlled. Two
existing upstream warm-up summaries each
reported 25,753 prepared shaders and pipelines out of 25,985 containers,
with 232 skipped. These are reference values only. No gameplay benchmark
has been run on the Omega preview. The latest offline run was stopped
at 23,232 of 25,985 to allow the installation to proceed. At the
last classification, 198 inputs lacked a supported shader stage and
29 lacked DXIL. The preloader logged 72 replacement applications
and no pipeline rejections in the processed subset. Completed
translations remain cached.

## Series X on the RTX 5080, V473, 11 December 2026 (log only)

City driving at 2560×1440 output with DLSS Quality (internal render resolution
not recorded), hardware RT, 2x frame generation: 25–31 base FPS, about
4,400 draws a frame, the card 92-97 % busy (card-bound). At 10:54:22 Windows cut the card's
budget from 15,209 MB to about 13,100 MB; within 13 seconds the texture queue had no room and
new textures waited, with none let go (slot eviction is off while RT runs). The game's working
set reached 38 GB. See the foliage entry in [current issues](current-issues.md).

## Series S at 1080p with ray tracing off, 7 December 2026

V444 with 1920×1080 output, DLSS Quality (internal render resolution not
recorded), and 6x Frame Generation. The player reported
25–31 base FPS in lighter areas. The recorded gameplay segment at
21:34–21:36 ranged from approximately 14.7 to 26.9 base FPS. The slower
sample at 21:35:10 took 68.0 ms with 8,484 draws and zero unexpected draw
drops. It spent about 38 ms preparing submissions, including 16.5 ms preparing
copies covering 77.3 MB. Refreshes ahead of writes took 14.2 ms
in the overlapping submission breakdown. Copy-back took 12.3 ms.
The empty-queue breakdown attributed 137 of 143 ms in that logging
interval to active submission work. The RT passes left out by the
profile were classified separately.

Patch 132 reuses the refresh planner's scratch storage across submissions.
It records only refresh and shader-write events, preserves the stop points
for title-memory writes, and moves buffer references into the due list
without cloning them again. No FPS result has been measured for this patch.

## Older results

In [the archive](archive/performance-before-2026-12-11.md); search it by heading:

- Earlier diagnostics runs
- Handoff: the classic NVIDIA runner, as of 3 December 2026 evening
- The runner write-watch asking without the reset, 4 December 2026
- Flicker after V269; write-watch and cold-pool changes made opt-in, 4 December 2026
- The runner leaves out dead ray-tracing passes when RT is off, 4 December 2026
- Series X native 1080p toward 30 base FPS, 4 December 2026
- Thin-list threads and larp's switches, Series X RT, 5 December 2026 evening
- Shader warm-up on threads of one process, 6 December 2026
- Eight opt-in switches, Series X RT, 6 December 2026 morning
- larp at 5b171e5 and larp-amd at a02f916 (6 December 2026)
- Hardware RT BLAS path: less work per build (patch 94, 6 December 2026)
- larp-amd v2026.12.06-amd-4.3-test1 against the runner, for NVIDIA (6 December 2026 afternoon)
- Hardware RT on V448: where the cost is, and fast-trace structures (patch 135, 8 December 2026)
- larpcity/larp for FPS, and sampling the slow stretches (8 December 2026)
- The submitting thread in a live profile, patches 176-177 (8 December 2026)
- Patch 210: BLAS compaction (10 December, V483 base + patches 200 and 210, diag build)
- Patch 211: smaller parked texture blocks (10 December, diag build with patches 200, 210, 211)
- Tried and dropped: page buffer heaps in PC memory (10 December)
- Patch 200 and the sampling profiler, bench of 10 December 2026 morning

## Pipelines the start waits for, patches 210 and 211 · 22 December 2026

One PC (12 threads, RTX 5060 Ti, 30.9 GB RAM), an empty cache folder, a copied
save, 1920x1080, no mods. Another game was open the whole time and left
4 to 6 GB of RAM, so these are times for a PC short of memory.

| Step | Result |
| --- | --- |
| Warm-up, everything empty | 24 min: 25,754 shaders translated, 2,589 compute pipelines kept |
| First start | stopped at 10 min, still compiling with 2 workers; about 3,750 graphics pipelines made in 8 min, 77,020 left in the queue |
| Second Warm-up | 89 s: 209 pipelines made, 4,651 already on disk |
| Second start, 1 to 3 workers | known pipelines ready 51 s after the queue opened, world after 82 s, 75,981 left for later |

In the second start 8,191 shaders came from the cache and none was translated.
In two minutes of play, two of the 5 second reports counted draws dropped for
a missing pipeline: 10 a frame right after the world appeared, 1 a frame half
a minute later. 26 frames took over 66 ms, 12 of them while waiting for a
pipeline; the longest, 1.5 s, came as the world appeared. The last minute had
6, none for a pipeline.
The frame rate of this run says nothing, as the other game used the GPU too.

At the first start's speed the former wait for all 81,000 pipelines would have
taken close to three hours (calculated, not run).

Windows keeps a shader cache of its own for each program folder
(`D3DSCache`), and only one thread at a time can write to it. In an offline
run with an empty one it held the workers up for about 1 % of the time, so it
was left alone. One start of an earlier test build stood still for 30 s with
seven of eight workers waiting for it; the cause is not known.
