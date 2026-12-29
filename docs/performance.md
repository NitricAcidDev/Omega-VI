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

**RTX 5060 Ti 16 GB:** The latest reported story gameplay range is **15–25 base FPS**, depending on the scene, at 1920×1080 output; internal render resolution was not recorded. The logged measurements below come from earlier runs.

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

## Earlier diagnostics runs

Measured 27 November 2026 on a GeForce RTX 5060 Ti with 16 GB VRAM and driver 621.24. These are 1920×1080 output runs of the diagnostics build; internal render resolution was not recorded. The lighting trace separately saw the Series S diffuse resolve at 1280×720; that trace value is not a recorded full-frame render resolution.

The table shows medians of logged intervals with at least 4,000 draws per frame. The runs include different camera positions and load states. Use the figures to identify bottlenecks and use a matched save and camera for comparisons between builds.

| Run | Intervals | Median FPS | Median frame | Median CPU submission prep | Median CPU → GPU buffer upload/frame | Median GPU → CPU copy back/frame |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Story, ray tracing on | 19 | 7.1 | 141.1 ms | 75.0 ms | 125.5 MB | 33.5 MB |
| Story, ray tracing off | 28 | 11.4 | 87.2 ms | 63.6 ms | 100.0 MB | 29.6 MB |
| House and porch trace, ray tracing off | 18 | 8.2 | 122.7 ms | 68.7 ms | 101.9 MB | 32.3 MB |

The house trace ranged from 1.5 to 12 base FPS in the selected gameplay intervals. Menus were about 30 FPS. These are from the 1920×1080 output run above; internal render resolution was not recorded. Gameplay remains above the 33.3 ms frame budget for stable 30 FPS.

The house trace had no pending pipeline builds in the sampled gameplay intervals, and it reported exhaustion of the shader-visible descriptor slots followed by dropped draws. It recorded the radiance, diffuse resolve, and volumetric lighting corrections. CPU buffer refresh and copy-back were recurring costs, and submission prep alone exceeded the 30 FPS budget. The timing counters cover overlapping work, so their values cannot be added to reconstruct frame time.

### NVIDIA log review, 27 November 2026

An earlier play log contained 9 light intervals (up to 15 draws per frame)
and 139 gameplay intervals (at least 4,000 draws per frame). These are
medians of the recorded intervals, without a matched before-and-after run.
The output resolution was 1920×1080; internal render resolution was not
recorded.

| Interval | Base FPS | Frame time | Submission prep | Texture prep | Copy-back | Draws dropped | Pending pipelines |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Light | 30.0 | 33.3 ms | 0.7 ms | 0.3 ms | 0.0 ms | 0 | 437 |
| Gameplay | 13.7 | 72.9 ms | 43.1 ms | 1.2 ms | 17.7 ms | 188 | 0 |

The gameplay sample puts submission prep over the full 33.3 ms budget.
Pipeline warming can help the opening backlog. Profile submission prep and
buffer copy-back first in a warmed scene.

The later preload reported 25,760 cached shaders and 225 translation failures.
Of those errors, 198 reported containers with no supported shader stage,
22 reported missing wave64-to-wave32 lowering, and five reported descriptors
read as data. The supplied output ends while building the 83,583 recorded
pipelines. It gives no evidence that a specific failed shader caused the
shoreline or vehicle artifact.

A separate audio trace recorded 440,979 XMA voice shutdowns. In 440,903
records the decoder produced nonzero PCM, 440,703 recorded samples taken by
the game, and 200 recorded decoded samples with none taken. No shutdown
record reported a frame decode error. The trace lacks markers for the TV
and phone interactions. Correlate those interactions with voice creation,
PCM produced, and samples consumed before deciding whether the loss is in
XMA or later audio routing.

### Series S gameplay check, 28 November 2026

The RTX 5060 Ti run used Series S, DLSS Quality, 2× Frame Generation, ray
tracing off, and Unified tuning. Render and output resolutions were not
recorded in this section's run notes. The 96 logged gameplay intervals with at
least 4,000 draws per frame had a median **13.7 base FPS (73.2 ms)**. At the
95th percentile, the interval average was **101.5 ms**. The slowest logged
interval averaged **240.0 ms**. These are interval averages and do not
measure individual frame spikes. The light intervals averaged about 30 FPS.

Gameplay medians were 43.0 ms for submission prep, 19.9 ms for buffer copy
prep, and 8.5 ms for copy-back. The latest memory-residency counter reported
a longest wait of 1.22 seconds since start. This shows where to investigate
allocation stalls, but the log does not identify the frame that saw that wait.
The run also logged about 1.29 million audio debug lines. Compare with audio
tracing off before attributing any timing difference to a renderer change.

The triangle-clipping heap relocation shader translated and built a host pipeline with
**Decals Only** selected. The black sign lettering was still observed. For a
matched check, return to the same sign, wait for textures to settle, and
compare a fixed view with a slow approach. Test **Run Both** independently of
texture streaming switches. The inland water with splashes needs its own
comparison with Water Light off and Wave64 on.

### Series S clean preload and shader coverage, 28 November 2026

The clean NVIDIA preload on an RTX 5060 Ti cached 25,762 of 25,985
containers in 190 seconds. The 223 failures were 195 geometry shaders
with export stages, three unpacked debug-text shaders, 20 compute programs
needing a Wave64-to-Wave32 lowering, and five ray-traced shadow programs
that read a descriptor as an address.

With ray tracing and frame generation off, the first warmed Series S run
used DLSS Quality to reach gameplay after DLAA exited during startup.
Its last five logged gameplay intervals were 23.6–25.0 base FPS
(40.0–42.3 ms), with no pipelines still compiling. Preparation took
30.8–33.2 ms per frame, including 15.4–16.4 ms of buffer copy preparation.
Two to four thousand textures were still waiting in several earlier
intervals. This run was a smoke test at 1920×1080 output with a 1280×720
scene resolution as recorded in the notes; the notes do not confirm that value
as the renderer's internal render target. The camera moved during the run.

The NVIDIA build now reads the three unpacked debug-text shaders. Each
passed DXIL validation and D3D12 pipeline creation. An opt-in through
`play.ps1 -More @{DARNER_OMEGA_EXTRA_WAVE64='1'}` recovers 18 more
translations on a 32-lane adapter. The set covers seven particle emitters,
two hair shadow masks and nine projected decal trails. All 18 passed the same standalone
checks. The opt-in has its own cache fingerprint. Gameplay dispatch and
visual checks are still pending.

The existing Main renderer's translator passed standalone pipeline
checks for all 195 geometry shaders and five ray-traced shadow shaders.
The NVIDIA runner still needs the corresponding pipeline and descriptor
support. Both triangle collection variants hit the 32 KiB groupshared
memory limit when paired-wave lowering adds cross-wave exchange storage.

### Reflection fallback

The reflection fallback now samples four nearby radiance cells, weighted
by depth. Reflection rays that hit screen geometry sample its local
radiance. When a ray misses, it falls back to the surface's local radiance
and only adds the wide estimate when the ray samples visible sky.

Each reflection layer previously gathered 64 × 36 lighting cells at
160 × 90 probe points, about 33 million cell contributions per dispatch.
An RTX 5060 Ti run regularly applied the pass to both opaque and alpha
layers. Those reflection layers no longer run the full gather. The
diffuse resolve still uses the directional lighting grid. The shader
compiled with DXC. The effect on gameplay frame times and floor
reflections still needs a matched scene comparison.

The 28 November Series S capture shows the floor and tank changing from
ordinary highlights around 22:20:00 to strong blue-white glare around
22:21:50 after a camera move. The ten-second summaries around those
screenshots reported 310 and 298 reflection-estimate dispatches over 153
and 148 frames, respectively. Both included opaque and alpha surfaces,
with zero skips for missing lighting history. The counters confirm the
estimate ran at both angles, but do not identify the source of the
glare in the resolve. The shirt's faceted shading was visible in the
less reflective view as well.

### NVIDIA texture queue

In the 28 November RTX 5060 Ti log, a busy five-second interval spent up to
177 ms collecting and ordering texture slots. Some of the slowest logged
gameplay intervals averaged 90–107 ms per frame, with 27–46 ms of buffer
copy preparation in several of those intervals. Audio tracing was active,
and the camera and settings were not controlled for a benchmark.

The NVIDIA build now sorts only the queued slots it can return to the
caller. A synthetic queue of 24,000 slots with a 4,096-slot limit took
about 168 ms across 500 passes, down from 265 ms. The order and metadata
matched the previous implementation. These timings cover queue selection
only. Gameplay frame times and texture artifacts still need a matched check.

### VIctoryUnified comparison

VIctoryUnified reports 22–24 base FPS in its RTX 4060 / i7-14700F prison-cell
test at 960×540 internal resolution, and 18–21 FPS walking at two-thirds
scale. Output/target resolution is not recorded for either result. The scene
and internal resolution differ from Omega's samples.
[VIctoryUnified benchmark notes](https://github.com/Keel62155/VIctoryUnified/blob/e423a308c711fd50d6fd70d2b0d33ae6a097b563/PROGRESS.md)

For a matched test on Omega, alternate runs with **Unified tuning** off
and on at the same checkpoint, using Series S, ray tracing off, a warmed
cache, and the same DLSS mode. Disable frame generation and select
**Unlimited** so the base rate is visible. The preset asks for a 1 GiB GPU
upload budget via Resizable BAR and six recording workers. The runner
keeps its existing allocation fallback and VRAM-scaled buffer limits.
Use `-More @{DARNER_WINDOWS_BAR_MB='0'}` or
`-More @{DARNER_THIN_THREADS='8'}` with `play.ps1 -Nvidia -UnifiedTuning`
to isolate either setting. Results on Omega are pending.

The follow-up Series S run with audio tracing active recorded 8.9–11.9 FPS across nine late gameplay intervals. Submission preparation took 41–51 ms per frame and buffer copies uploaded 67–82 MB per frame. The pipeline backlog was clear during those intervals. In the same stretch, the mesh dispatch diagnostics recorded zero records rejected by the per-list work budget. The camera moved during the follow-up, so these ranges describe the bottleneck and do not measure the effect of the renderer changes.

For a repeat, launch `scripts/play.ps1` with `-Console series-s -Build diag -PerformanceLog`, then save timings for the same fixed camera view and pan after the pipeline queue clears. Record the selected graphics profile, driver, save checkpoint, and cache state with the result.

### Foxhound v0.8 comparison

Omega's NVIDIA base already runs Foxhound's screen-probe ray activation
and its Series X resolution patch matches v0.8. The three Series X modes
are available in Omega's NVIDIA tab. The 28 November port adds the
finite-value checks to the diffuse probe resolve and tries a complete
read of single-plane textures before waiting on the remapping lock.
The probe and reflection shaders compiled with the Windows SDK. The
green-material investigation also fixed a descriptor reuse race, which
passed a targeted regression test. Matched gameplay checks of the
green vehicles, cloth, reflections and frame-time changes are pending.

Foxhound reported 27.9 base FPS in its 1280×720-internal Series S test and
about 56 presented FPS with Frame Generation. Output/target resolution is
not recorded. Its v0.8 report still
shows dips below 30 FPS in heavy scenes.
[Foxhound release measurements](https://github.com/readmet3xt-lab/foxhound/releases)

### Series S streaming baseline, 29 November 2026

The final ten five-second gameplay samples in the 00:28 run ranged from
17.6 to 20.3 base FPS (49.2–56.9 ms per frame) at Series S DLSS Balanced.
Render and output resolutions were not recorded. Frame Generation was active.
The 30 FPS title screen is excluded. Submission
preparation took 32.5–41.4 ms per frame, including 17.8–24.6 ms and
53–59 MB for buffer copies. Texture preparation took 0.7–1.5 ms and
copy-back 3.6–6.0 ms. No new pipelines were pending in those intervals,
but three Wave64 compute programs failed translation earlier in the run.
There were approximately 1,090 direct and 330–354 indirect drops per
frame, including roughly 330–355 deliberately omitted ray-tracing passes.
The texture queue had 716 slots waiting in the final sample and its
budget check showed headroom. The log also records streamed texture
contents changing without a write notification. These counters alone
cannot tie a specific draw or texture to a screenshot.

Foxhound v0.8's material bake ordering change now runs known bake draws
after previously queued translation work. This prevents the bake from
using a texture whose upload was claimed by a later command list. Its
ordering regression test passed. Use the new bake wait counters for a
matched run and check the building approach, road flashes, and character
materials. The indoor reflection pass also uses the scene stencil when
the matching depth-stencil texture is available. Check the floor, glass
and player by the wall at Jason's house in a fixed view and during a pan.
Indoor smoke needs its own day and night comparison. Reflection and
volumetric lighting are separate passes, and the smoke's source is still
unconfirmed.

### Follow-up on texture residency and indoor reflections

In the last eight gameplay intervals of the 01:59 Series S DLSS Balanced
run with Frame Generation off, the prior build measured 15.6–18.5 base FPS
(54.2–64.0 ms). Buffer copy preparation used 22.1–27.4 ms and 52–58 MB per
frame. Copy-back used 8.9–11.8 ms. The log showed 117–209 direct drops per
frame with no pipelines pending. One Wave64 triangle-clip compute shader
was reported as failing translation. Offline shader coverage remains
incomplete. The log does not identify the individual head, boat, or map
draws shown in the reports.

The indoor path never logged a compatible stencil in that run. The new
binding checks the frame table's scene depth and stencil views for the
same allocation and matching dimensions before using them together. It
logs whether it finds a usable input and allows an A/B test through
DARNER_ROOM_REFLECTIONS=0. Native screen-space hits are still resolved by
the title. Geometry outside the view requires scene geometry from a
separate reflection path.

The texture streaming port from Foxhound v0.8 tries GPU-visible system
memory for new shader textures once the VRAM budget is reached, subject
to the shared-memory and system commit budgets. When VRAM has headroom,
it can retire idle system-memory copies so subsequent loads can use VRAM.
Windows manages paging. The buffer refresh planner now coalesces repeated
adjacent requests for the same range and avoids allocating a vector for
two timing counters. Green objects and frame-time gains still need a
matched gameplay check.

### Indoor radiance and late driving, Series S

The 02:46 run logged a successful bind of the 32-bit scene depth-stencil
for the reflection estimate. Later screenshots still show a bright bed,
door, floor, and dust-like particles. The reflection estimate previously
filtered room membership when reading cell centers but could reuse cell
averages that included visible outdoor light. The new shader accumulates
indoor samples separately when the radiance pass can bind the matching
scene stencil. It logs when that capture path runs. The shader change
does not identify the particle draw or affect the native SSR resolve.

The same session used DLSS Performance and 6× Frame Generation. The last
18 timed gameplay samples ranged from 7.2 to 14.3 base FPS. At 02:55:30 a
sample averaged 2,496 direct drops and 926 indirect drops per frame with
zero pipelines pending. The ray-tracing-off path accounted for 927
deliberate skips across those counters. The direct counter also includes
failures to bind some already-built pipelines. The green car was still
visible in the owner's report, and the log reached the local texture
budget without reporting a successful system-memory fallback allocation.
These runs used different scenes or settings and do not measure regression.

Large submission refresh batches now assign up to eight buffer ranges
per job to reduce contended scheduling and counter updates. They still
process all ranges and keep texture uploads as individual jobs. Compare
base FPS and submit timings with Frame Generation off at the same
checkpoint to measure the effect.

### VRAM-limit crash and late driving

Three recent sessions ended with `0x80070057` while recording a host GPU
prelude. The two latest stopped immediately after the VRAM budget warning.
The prelude was applying the pooled VRAM aliasing barrier to committed
system-memory textures on their first upload. The NVIDIA overlay now
excludes those textures from that barrier, as in Foxhound v0.8. The RAM
fallback is opt-in while the new path awaits a long gameplay run at the
VRAM limit. The optimized runner and launcher built, and the GPU library
suite passed 454 tests with 36 ignored.

In six late gameplay intervals in the 03:43 Series S run, base FPS ranged
from 6.2 to 16.5 and buffer copy preparation took 15.2–39.8 ms per frame.
Some intervals with no pipelines pending recorded 2,194–2,620 direct draw
drops per frame. This session also logged dynamic descriptor exhaustion.
Use a warmed 1080p Series S run with ray tracing and Frame Generation off
for the next comparison. Measure descriptor allocation failures separately
from intentional skips, and separate buffer change detection from bytes
actually copied. Use the same driving route for the green trees and cars,
and the same beach and puddle views for the sand and water artifacts.


The NVIDIA release runner now times front-of-submission buffer refreshes
per batch and adds copy bytes to the shared counter once per worker job.
Diagnostics still record individual range timings. The release runner
built and the diagnostics GPU suite passed 507 tests with 36 ignored.
A matched gameplay run is pending to measure the frame-time effect.


### Indoor reflection samples and water repros

The 04:50 Series S session logged a 640×360 radiance image and a compatible
scene stencil for the reflection pass. It recorded no successful stencil
bind during radiance capture. The room reflection shader could then use
the unmasked radiance average from a mixed indoor and outdoor cell.

The NVIDIA correction stores the radiance samples and classifies them
with the stencil available at the reflection pass. It uses room samples
for indoor estimates and preserves the game's input where the estimate
has no usable room samples. Run with DARNER_ROOM_REFLECTIONS=0 to compare
against the existing unmasked mode. The release build and 507 diagnostics
GPU tests passed, including compilation of the reflection pipelines.
The extra mask dispatch and sample traffic still need gameplay timings.

Check the bed, door and floor at a fixed view and during a pan, then
compare the sheltered puddle under the house at 17:00 and an exposed
puddle. Hold Water Light constant for that comparison. The same prior
session had both water light passes and Water Wave64 enabled. For the
sharp-edged water rectangles, compare both water passes against
Transmission Only with the same camera and light. Retest the open and
closed car door at the waterfront and the boats near the fish statue
at dusk. The log does not tie the rectangles to a particular pass.


### Water tiles and texture transitions

Five water tile shaders translated, validated, and created NVIDIA D3D12
pipelines offline. The generator's output changed when wave-loop handling
was disabled. The two lighting shaders' outputs changed when first-thread
shared-memory initialization was disabled. The standard translation
therefore includes both existing corrections. The screenshots still need
a matched comparison of Transmission Only and Both Passes at the car
door, fish statue, and puddles. Transmission Only retains base water
lighting and omits the tiled local-light pass. It is the NVIDIA launcher
recommendation while this is being checked.

That test profile enabled the original triangle-clipping relocation pass with
heat haze off. Its shader validated and created a D3D12 pipeline offline.
Earlier reports reproduced black lettering with this setting, so measure
sign colors both at a distance and on approach. The partially mapped
texture path now refreshes on a tracked write while preserving the
30-frame interval for blind probes. The NVIDIA runner and launcher built
and 507 diagnostics GPU tests passed. Check road texture changes, dark
buildings, persistent green vehicles, distance-dependent green objects,
and foliage and map flashes on the same driving route. The existing log
does not identify the individual draws from these reports.

### Original heat haze and triangle-clipping effects

Run Both enables the heat-haze and in-scattering compute shader and
the triangle-clipping heap relocation compute shader. The menu's
Decals Only label refers to the latter. The NVIDIA translation now
lets the second 32-lane wave skip polling after it completes a wave
pair's atomic rendezvous. Both waves still execute the memory fence.

The release runner built and the shader suite passed 294 tests with five
ignored. The hardware regression for independent
wave pairs matched its console model. Both original passes emitted
valid DXIL and created NVIDIA D3D12 pipelines offline. The related
triangle-collection compute shader still fails Wave32 lowering. It
already uses the GPU's 32 KiB of group shared memory before the
translation adds synchronization storage. In-game heat-haze smearing,
relocation timing, and black sign lettering still need visual checks.


### Water runner mismatch and texture upload ordering

The two Series X launches around 15:03 and 15:05 used the older
game-folder the old runner runner. The latter dropped the base transmission
and volume-portal water programs even with Water Wave64 enabled. All
three non-tiled transmission programs validated and created pipelines
on the current NVIDIA build. Its normal shader-cache path also warmed
all three successfully with automatic wave-size detection. The old
game-folder runner was backed up and replaced with the updated executable.

The 15:08 Series S launch used the managed runner and recorded dynamic
descriptor exhaustion and a pending texture upload as old as 389
frames. Blind checks of completed textures previously ran ahead of all
new uploads. The indexed texture queue now serves first uploads ahead
of those checks, keeping a share of the budget for resident rechecks.
Incomplete upload retries retain their priority. The release build
and 508 diagnostics GPU tests passed, including the queue regression.

Recheck the squares beside vehicles, the boats and puddles, and green
materials in the same gameplay scenes with the updated runner. No log
entry ties the descriptor warning or the upload backlog to a specific
vehicle or water tile.

### System-memory textures at the VRAM limit, 29 November 2026

RTX 5080, Series S, the NVIDIA runner from `f8ddeae`, DLSS Quality and
3x Frame Generation, Water Light, the same save at Jason's house and the
same scripted route (diagnostics build for the matched pair, release for
the long run). Windows gave the process about 7.8-8.4 GB of the card in
these runs, so the texture budget was reached within the first minute.

With `DARNER_TEXTURES_IN_PC` off, textures picked by index stopped at
1,410 MB uploaded with 11,900 waiting. From about 100 s on, the siding of
Jason's house showed another texture (dark green-black with pale
blotches) and kept it for the rest of the run: the slot went on showing
another texture of the same kind while its own waited. The house's own
teal paint never appeared.

With `DARNER_TEXTURES_IN_PC=1` in the same pair, 3,133 MB were uploaded
with 3,200 waiting, the siding stayed teal in every capture, and the median
frame time was 49.4 ms against 50.1 ms. An eight-minute release run with
it at the budget line (the condition left by the prelude fix above):
146,776 uploads (6,503 MB), 4,616 waiting, 15-21 base FPS, the house right
in all twelve captures from noon to sunset, no `0x80070057`, no device
removal and no panic.

The launcher's "Use system RAM when VRAM is full" is on by default again.
Green vehicles and black buildings on the driving route, black sign
lettering and the dark boats share this cause where their textures wait;
recheck them there before checking off the flickering item.

### Refresh helpers wait for items, not for every woken thread

Three CPU-side changes measured on the cool_fox speed branch (RTX 5080,
Ryzen 9 9900X) were ported to the NVIDIA runner and A/B'd in one run each
(diagnostics build, `DARNER_AB=8`, Series S, DLSS Quality, Frame
Generation off, Jason's house, the same scripted walk, `DARNER_TEXTURES_IN_PC=1`):

| Switch | Cycles faster on | Median frame | p90 | Kept |
|---|---:|---|---|---|
| `DARNER_EACH_ITEMS` (`wide_each` returns when every item is done) | 12 of 17 | 57.2 -> 54.0 ms | 71.1 -> 68.9 ms | yes, on by default |
| `DARNER_GUARD_SPIN=200` (spin before sleeping on the guards' lock) | 10 of 18 | 56.0 -> 56.9 ms | 70.9 -> 70.8 ms | no |
| `DARNER_LANE_CORE=1` (the submitting thread alone on one core) | 6 of 15 | 67.4 -> 70.4 ms | 119.7 -> 118.4 ms | no |

`wide_each` queued a job per helper that asked for numbers until none
were left, and the caller waited for all the jobs: a helper woken while
every core was busy ran its job when the work was done and found nothing,
and the submitting thread waited for it anyway. Now the numbers done are
counted and the caller returns when the last one is done
(`scripts/nvidia-wide-each-items.patch`, `DARNER_EACH_ITEMS=0` for the old
way). No crash in either run (69 and 32 phases). The guard spin and the
dedicated core were left out: neither helped here, and on the cool_fox
build the dedicated core never applied outside an A/B run on processors
whose cores are all alike, such as the 9900X.

### NaN scrub in the NVIDIA runner

`play.ps1` has always set `DARNER_NAN_SCRUB=1`, but the pinned NVIDIA
source never read it: no translation scrubbed NaN or infinite colours, so
one bad value could spread through the title's blur, bloom and temporal
passes into the black squares seen on water, around open car doors and on
dark boats. `scripts/nvidia-nan-scrub.patch` ports the scrub from the
cool_fox speed branch: a colour a pixel shader writes, and an f32 image
store, is 0 where it is NaN and +/-64,000 where it is infinite (finite in
every target format; an infinity made 0 turned the sun's reflection black
there). The switch is part of the shader cache key, so the first start after
this build prepares shaders again (a full NVIDIA preload took 31 minutes on
the RTX 5080). The darner-shader suite passed with the switch on (294
tests). A six-minute moving run at night around Jason's house showed no
change in the lit house, deck and windows, and no crash; the water squares
still need a daytime check at the dock and in puddles.

### Placed copies and the waits behind them

The submitting thread waited 21-23 ms a frame for flights in one run,
nearly all of it for fill steps refused with "a copy at its place in a list
writes what it reads", 0.3-0.45 submissions a frame. Both existing switches
for that case were measured in one run (`DARNER_AB=8`, 69 phases, 0.11
refused submissions a frame in that run): `DARNER_PLACED_READS` faster in
7 of 18 cycles (53.1 -> 54.6 ms, worse) and `DARNER_PLACED_ORDER` faster in
11 of 17 (55.0 -> 53.6 ms, p90 65.6 -> 62.7). Neither is turned on: the
first is slower, and the second's gain is within the noise while its own
notes say the case it handles was never seen in a run. The remaining waits
are the title's blocking fence waits (0.5 a frame, 5-6 ms).

### Dynamic descriptor slots and the bright rail at night

Every run logged "no free dynamic descriptor slots: a table is not made"
once. With `darner_gpu::copystat` logged (a steered session at Jason's
house, about two minutes): 14,000-16,000 tables a frame were asked for and
none refused in play; the one window with refusals (83 tables) was the
world's first load. The slots are not behind the occasional flicker in play.

The top of the deck rail at Jason's house is much brighter than its
surroundings at night. Flipping `DARNER_AMBIENT_SPECULAR` (the reflection
estimate) every 6 s on a fixed view (a diagnostics-only A/B hook, not kept)
left it unchanged, so the estimate is not its cause; it follows the porch
lamp directly above it.

### Refresh helpers wait awake, and placed copies again

With the item-based wait in, the submitting thread's largest share in the
house scene was its refreshes (12.8 ms a frame in 63 flushes, most of them
copying nothing), each flush waking the helper threads. `DARNER_WIDE_SPIN`
keeps a helper awake up to that many microseconds before it sleeps. In-run
A/B on the NVIDIA runner (diagnostics build with a temporary hook, 100 us,
Frame Generation off, 69 phases, no crash): faster in 23 of 34 cycles,
median 57.95 -> 56.30 ms, p90 72.7 -> 70.8 ms. `play.ps1` sets
`DARNER_WIDE_SPIN=100`.

A second run of `DARNER_PLACED_ORDER` alone (35 cycles) was faster in 18
and 0.4 ms slower on the median; the case it handles came up 0.01 times a
frame. It stays off.

### Photo mode saves locally

Photo mode said "Couldn't save": the NVIDIA runner answered the title's
`XAppCaptureTakeScreenshot` (capture interface, method 0x28) with "not
supported". `scripts/nvidia-photo-capture.patch` has our window draw its client
area into a bitmap (`PrintWindow`, client only, full content; on a thread
of its own, given up after 3 s so a busy window never holds the title),
saves it as `Omega VI <UTC date and time>.png` in
`%USERPROFILE%\Pictures\Omega VI` (or `DARNER_PHOTOS`), and returns
success with that name as the capture's id and the SDR flag. Nothing is
sent anywhere. Tested: PNG structure, result layout and file names
(darner-hle tests), and in game on 30 Nov (pause menu, Photo Studio, A):
the PNG holds the game's picture with a browser over the window. The first
version copied the screen and saved the browser instead. Photo mode shows
"Currently unavailable" for a few seconds after it opens; A works after that. The phone camera's black pictures
are a separate path (the title's own render and copy-back) and are not
changed by this.

### Copy-back skip: what it saves, and the phone camera

`DARNER_WC_NO_BACK` (the launcher's "Skip big copy-backs", on, from 1 MB)
leaves shader writes into write-combined title memory on the card. In-run
A/B on the NVIDIA runner (temporary diagnostics hook, 1 MB threshold,
Frame Generation off, 69 phases, no crash): on, 29 of 34 cycles faster,
median 51.36 -> 47.24 ms, p90 63.4 -> 57.3 ms. Its own notes say what the
title's CPU reads of such ranges is then stale.

In game on 30 Nov (deck at Jason's house, Series S, DLSS Quality, Frame
Generation off), with the 1 MB threshold the cooler on the deck was black in
every capture; with the skip off, and with a 64 MB threshold, it had its
colours. Frame time with 1 MB 46.3 ms, with 64 MB 46.8 ms, with the new
defaults 45.0 ms (single captures; within the noise). This fits the props
testers report going black (boats, floaties in trunks, objects).
`scripts/nvidia-runner-defaults.patch` makes 64 MB the runner's default.

The phone camera's black photos are not this: with the skip off the photo
in the phone's gallery was black too (1 of 32, black thumbnail; the camera's
viewfinder itself is right). The photo the game stores (`storage/GA411_*`, 318,580
bytes; `GA811_*`, 213,724) is nearly all zeros (about 7,000 bytes that are not),
so the title encoded a black picture: its CPU read pixels nothing had written.
No texture-to-buffer copy was logged around the photo, so the title reads the
picture's own memory. `DARNER_TEXTURE_BACK` (texback) copies back only
textures compute shaders write; with 60 square kinds of photo sizes added it
never started (no "textures of these kinds" line), so the picture is a drawn
render target. Next step: let texback also copy drawn targets of a wanted kind
(one line in `draw.rs` where targets enter `RENDER_TARGET`), find the photo's
kind, and copy only that one: a broad list cost about 20 ms a frame.

The same patch sets `DARNER_WIDE_SPIN=100` in the runner. `play.ps1` had it
in its base settings since 6910393, but its NVIDIA path never passes those
to the runner (only `-More` and the launch options are), so it had no effect
there; the log's switch line now lists it.

### The launcher's update window

The update runs as numbered steps, each with a bar and a percentage
(Write-Progress while it runs, a finished bar after); what git, cargo and
dotnet print goes to `%LOCALAPPDATA%\Omega Launcher\update.log`, and a
failed step shows its last 20 lines. The window sets its console to UTF-8
first: `Build-OmegaNvidia.ps1` compares source files with `git show` output,
and decoded with the console's code page 437 the one non-ASCII character in
`gameinput.rs` (µ) made it refuse with "Preserving local modifications".
Running `Build-OmegaNvidia.ps1` by hand in a code-page-437 console after it
has already patched `gameinput.rs` can hit the same refusal.

### Loops closed by each host wave in every compute program

The dark tiles on water came from lanes that left a loop early running on
as a wave of their own on NVIDIA, so a ballot or exchange after the loop saw
part of the wave (the runner's notes on `DARNER_LOOPS_WAVE`, seen in
`CS_TransmissionVolumetrics_GenerateTiles`). The runner applies its fix to
console wave64 compute programs only. The blocky squares testers still see
(water under boats, and at hair and arm edges in an indoor scene) look like
the same class of fault in other tiled programs. `DARNER_LOOPS_WAVE=2`
extends the fix to every compute program: over the 1.0.2.1 shader archive,
1,304 programs take the form and 28 keep their old one (offline translate,
host wave 32). A full NVIDIA preload with it took 31.4 minutes. On the deck
at Jason's house (Series S, DLSS Quality, Frame Generation off) it showed
the same frame time as without it (about 47 ms) and no visible regression;
no square was in view in either run, so whether it removes them is not yet
confirmed. It is the launcher's "Loop fix for all compute shaders", off by
default, for testers who see the squares.

### Textures picked by index: looked at for the whole run

The most common warning in play logs is "a texture picked by index changed
after its upload with nothing to tell of it: uploaded again". The runner
finds such changes only by looking at the texture's memory again, at 4, 12,
40, 120 and 400 frames after an upload (about 576 frames in all), and then
never again: a texture the title fills or repaints after that is shown as it
was for the rest of the run. That fits signs that stay black or invisible
and props that keep a wrong look. In play logs changes were still found at
the fourth look (173 frames after the upload).

`scripts/nvidia-texture-recheck-every.patch` keeps looking every 400 frames
after the list (`DARNER_HEAP_RECHECK_EVERY`, 0: as before). In an
eight-minute run at Jason's house (RTX 5080, Series S, DLSS Quality, Frame
Generation off) six changes were found at the new looks, 976 and 1,376
frames after their upload (the log names only the first 200 changes); each
would have been shown stale before. The looks cost about 10 ms of
fingerprints every 5 seconds (about 0.1 ms a frame); frame times were as
before (41-50 ms). In the owner's 15-minute city drive with the patch (30 Nov 13:00,
Frame Generation 3x) all fingerprints together (uploads, the first looks and
the new ones) took a median of 33 ms and at most 72 ms per 5 seconds, about
0.35 ms a frame at 18 fps. Not yet checked on the signs themselves, which needs a
drive through the city.

The V247 electronic road sign capture came from a gameplay interval at
22.2 base FPS (45.1 ms), with zero direct draw drops or pipelines being
built. The same run logged aliased textures changing on the final regular
check. It does not identify the texture or draw that supplies this sign's
LED message. The runner now keeps a 240-frame recheck for textures up to 1 MiB
with memory still mapped through another view. It uses the existing queue
and only uploads when the fingerprint changes. Set
`DARNER_OMEGA_LATE_PAINT_FRAMES=0` for the old schedule. Confirm at a sign
known to display an active message before closing the road sign item.

### Flicker: not seen at Jason's house

A burst tool (scratchpad `burst.ps1`: PrintWindow captures every 50-100 ms,
frame-to-frame difference of 96x54 thumbnails, spikes over 3x the median)
found no flicker at Jason's house with the current runner: 300 shots in
44 s and 1,200 in 120 s standing (median difference 0.6-0.9, largest 4.5),
and 800 in 82 s walking, where the only isolated spikes were the title's
own camera cuts. The reported flicker (world or foliage for a second, poles,
trees, rocks) needs a drive through the city to reproduce.

### Phone camera: copy-back of drawn targets and a kind probe

`scripts/nvidia-texture-back-drawn.patch` lets texback (`DARNER_TEXTURE_BACK`)
also copy back textures the title draws into, not only those compute shaders
write, with `DARNER_TEXTURE_BACK_DRAWN=1`, and adds
`DARNER_TEXTURE_BACK_PROBE=1`, which logs each kind of written or drawn
texture the first time it is written ("texture back probe: first write of
this kind", with the frame). Both are off by default; without them the
runner behaves as before. Use: one run with the probe on, one phone photo,
then the kinds first logged at that moment go into `DARNER_TEXTURE_BACK`
with `DARNER_TEXTURE_BACK_DRAWN=1`; a photo that comes out right confirms
the kind, which then becomes a default. Not yet run in game (no game
launches since 1 Dec).

The first version logged a kind only the first time it was ever written.
The viewfinder draws its target every frame from the moment the camera
opens, so the photo's kind would already have been logged then and nothing
new would show at the shutter. The probe now keys on the texture (kind and
title address), logs it again when it is written after 30 or more frames
without a write, and logs once each written kind that can never be copied
back (more than one sample, or more than one plane, which `texture_kind`
and `title_texture` refuse). At most 4,000 lines. Type-checked against this
repository's `darner-gpu` (Windows target); not yet run in game.

Two ways the title could read the photo are not covered by this probe and
need the runner's `list.rs`: a GPU memory copy (`CopyMemoryToMemoryX`,
`copy_memory`) from the target's address, which copies title memory as it is
(stale), and a texture-to-texture copy into a staging texture the CPU reads,
whose destination is only marked `host_written` and never copied back. If the
probe shows nothing new at the shutter, these are next.

### Shared card memory (resizable BAR): measured, not usable as it is

The owner's idea: the console's CPU and GPU share memory, so share it here
too. `DARNER_WC_BAR=1` keeps write-combined title buffers in card memory
the CPU maps. With a 64 MB minimum (so small results the title reads back
keep their copy-back) a run on 1 Dec mapped no buffer at all: the copy
traffic is spread over about 3,700 host copies averaging half a megabyte
(2 GB in all); per frame 41-70 MB went up in 14,000-25,000 ranges and
32-46 MB came back. Benchmark-Nvidia.ps1, owner moving: 42.7 ms normal,
41.7 ms with the switch (noise, nothing mapped). Without a minimum it would
take the small buffers too, whose shader writes then never come back: the
black props of the 1 MB copy-back line. What would work: map only buffers
no shader writes, and give one two sides when a shader first writes it.
The minimum and the launcher switch were left out.

### Indoor reflections: no sky left indoors

The 17:04 and 19:05 Series S runs on 1 December had the reflection estimate
on (`DARNER_AMBIENT_SPECULAR=1`, from the saved settings) and bound the
scene stencil (`format=19`). The estimate followed 240–350 `CS_RayMiss`
dispatches every 10 s into a 640×360 reflection image. Floors, the bed,
the door, the aquarium and the TV still showed white, noisy sky, and the
floor changed with the camera angle.

`CS_RayMiss` writes sky light of 10 to 30 for every ray, against 0.01 to 0.1
for a room. The room estimate returned early and kept that value for indoor
pixels whose nearby cells held no indoor samples (by windows, doorways and
dark corners). Which pixels those were changed with the view.

`nvidia-indoor-reflection-fallback.patch` replaces that early return with
the room's mean light, kept over a few frames. It limits indoor reflections to six times the
room's light and scales them by `DARNER_ROOM_REFLECTION_LEVEL` (0.6). The
fog cap uses the room's mean light, not the whole screen's, when most of
the screen is indoors. Without room flags that frame, the room share is 0
and the fog cap works as before. `DARNER_ROOM_DEBUG=1` shows the room
flags in place of the reflection estimate so that the stencil bit can be
checked. The cost is one single-thread dispatch per `CS_RayMiss`
dispatch. Shader compilation, the build, and gameplay checks at Jason's
house, the bar and the bathroom mirror are pending.

### Dropped draws named by reason

The frame line's "dropped N without a host pipeline" counted every draw
and dispatch that did not run, whatever the reason: the logs of
29-30 November show 117-2,496 a frame with no pipeline pending, and
nothing said why. Each refusal now notes its reason, and a second line
every five seconds lists them per frame, in release builds too: "dropped
per frame by reason: no host pipeline, pipeline of another kind, no free
descriptor table slots, memory by address without a view heap, root SRV
not bound, root UAV not bound, no host copy of the index buffer,
rectangles not drawn, mesh dispatch not run, ray-tracing builder stage".
The same line counts vertex streams that ran without their data: bound
empty because no host copy holds them (the vertices read zeros: the mesh
collapses or shades black) and cut short by a copy that ends before the
title's view (partial meshes). Neither is a drop, and both can look like
flicker. The pop watch (`DARNER_POP_WATCH`, diagnostics) now lists,
for each frame with blips, the indirect records run empty for want of
their list's budget, the drops and the empty or short streams of the two
frames before it. Built for Windows with both feature sets; not yet run
in game. This is the base runner; the NVIDIA runner needs the same change
as a patch against its pinned source.

### Quick clean refreshes (2026-12-01)

`scripts/nvidia-quick-clean.patch` ports ReVIctory 54671d1 (zeex64, GPL-3.0): of the ~8,000
refresh ranges a frame, 84% copy nothing, and each walked its copy's 64 KiB pages and the
journal's notes under the copy's lock. `watch::NEWEST` keeps, per 256 KiB of addresses, a
number at or above the newest note there; a range taken whole at asking R whose buckets say
nothing newer than R is answered "nothing new" at once. The walk gives the same answer, so
the picture cannot change. `DARNER_QUICK_CLEAN=0` walks every range as before. The frame
line gains "refreshes found to copy nothing per frame: N said at once, M walked".

### Drop reasons on the NVIDIA frame line (2026-12-01)

`scripts/nvidia-drop-reasons.patch` adds "draws and dispatches dropped per frame by why" to
The runner's frame line in release builds: no host pipeline, pipeline of another kind,
descriptor table full, title memory without a view heap, root view table, root unordered
view, no index buffer copy, rectangles left incomplete, structure builder off, other.

### Water copy-backs and the tiled water passes, 1 December 2026

The owner's two latest NVIDIA play logs (30 Nov 01:45 and 1 Dec 19:05,
Series S, RTX 5060 Ti) contain no "texture readback landed" line. Each
contains "a texture copied back could not be tiled e=Unsupported". That
warning was logged once per run, so every water copy-back failed. The
copy-back only picks single-sampled 2D textures. In `darner_formats`,
`Unsupported` then means a pipe/bank XOR swizzle mode (16 and up), which
`Layout::tile` does not address. The ocean height and displacement maps
(`DARNER_TEXTURE_BACK`) therefore never reach title memory. The title's
CPU keeps reading what was there before, the data boats float on and,
likely, what decides where the player splashes.
`scripts/nvidia-texture-back-modes.patch` logs each refused layout once
(size, element bytes, swizzle mode, mips) plus a running count. The
runner library built with it (`cargo check -p darner-gpu`, Windows
target). Addressing the XOR modes needs the console GPU's pipe
configuration. The next play log names the exact mode to implement.

Water Light **Transmission Only** (`DARNER_WATER_LIGHT=base`) still runs
`CS_TransmissionVolumetrics_Tiled` (`5dc3b25986622949`). It leaves out only
`_Tiled_LocalLights` (`6f225b641c5b0708`). The black squares therefore
remain in that mode, fainter than with Both Passes. **Off** leaves out both.
**Water Wave64** puts the three non-tiled water programs, which build the
tile lists that both tiled passes read, in the wave-wide form. Retest at the
dock in daylight with the same camera, one restart per row, and take a
screenshot of each:

| Water Light | Water Wave64 | Loop fix for all compute shaders |
| --- | --- | --- |
| Both Passes | On | Off |
| Transmission Only | On | Off |
| Off | On | Off |
| Transmission Only | Off | Off |
| Transmission Only | On | On |

`scripts/nvidia-xor-tiling.patch` addresses the 64 KiB XOR modes (`Z_X`,
`S_X`, `D_X`, `R_X`) of single-sampled 2D textures, so the copy-backs land.
The 30 Nov to 1 Dec 23:12 Series S logs refuse one layout only: 256x256,
4 bytes, swizzle 27 (`64KB_R_X`), one mip. The patterns are addrlib's RB+
tables (`gfx10SwizzlePattern.h`, generated into `texture_xor.rs`). Each
address bit is the parity of some x, y and slice bits. Unit tests check
that every mode, configuration and element size fills each block once, and
check addresses taken from Mesa's pattern text. The pipe configuration is a
guess: `DARNER_GPU_PIPES=8x4` (pipes x packers) by default, for 128-bit
memory with one shader engine of two arrays. Nothing the title hands over
names it. With a wrong guess the copy lands scrambled inside each block,
and boats bob on noise. Set the key in `darner-settings.txt`, where the
log's switches line shows it, and try `8x8` and then `16x8`.
`DARNER_XOR_TILING=0` restores the old refusal. Once the copy-backs land,
the log shows "texture readback landed" and no "could not be tiled".
Uploads of title textures in XOR modes are still skipped
(`crate::texture`), as before.

### Copy-back of smaller write-combined copies nothing shares (2026-12-01)

With `DARNER_WC_NO_BACK_MIN_KB=65536` (the default since the cooler on Jason's deck went
black at 1 MB), the 1 Dec 19:05 run left 0 MB a frame on the card: every write-combined copy
is smaller than 64 MB, so the skip does nothing. Copy-back rose from 1.2 MB and 7 ms a frame
(1 MB minimum, 30 Nov and 1 Dec 17:04) to 9 MB and 14 ms. `scripts/nvidia-wc-alone.patch`
adds `DARNER_WC_NO_BACK_ALONE_KB`: copies from that size whose title memory no other copy,
window or placed texture (starting inside it) shares also stay on the card, looked at once a
frame. The guess is that the black props were another copy of the same bytes that never saw
the shaders' writes. If the title's CPU itself reads them, this will not help. Off by default;
the launcher's "Skip unshared copy-backs (test)" sets 1024. The card-passes line shows MB left
this way and the declarations in shared copies that were still copied back.

The 22:52–23:01 Series S runs used the patch, and the estimate ran about
twice a frame. In daylight, bluish-white sky speckle remained on the bed,
door and wooden floor. At night these surfaces looked correct. The bathroom
mirror still glowed white. The 23:08 run turned off the reflection, light
and fog estimates and enabled `DARNER_ROOM_DEBUG=1`. Without the reflection
estimate, the room flags view drew nothing. That run shows that the raw
`CS_RayMiss` output turns the floor pure white, so the estimate reduces the
artifact but does not remove it. Next, keep the default estimates on, enable
only `DARNER_ROOM_DEBUG=1`, and capture the floor and bed in daylight. Any
white or blue that remains comes from another path. Candidates are the
denoiser history after `CS_UpdateHistory_e877ef6e`, which the NVIDIA runner
does not limit as Main's `hold_reflections` does, or an incorrect stencil
indoor bit (`g & 8`). About one `CS_RayMiss` dispatch per frame has a layer
other than 0 or 1. The runner skips it as water, so it keeps the title's sky.
Its root constant value should be logged.

**Other miss layers indoors (`nvidia-room-other-layers.patch`).** The
22:52–23:12 logs show the pattern on every frame. Two `CS_RayMiss`
dispatches (the opaque and alpha layers) get the estimate. One more, of
another layer, is left as "water" (91 left against 180 followed in 10 s).
The 23:04 screenshots fit what that layer would leave behind. The bluish
speckle covers the whole wooden floor, not only the part near the window.
The mirror is an even white panel, while the estimate itself is never
brighter than six times the room's light. Neither looks like a weak
estimate. Both look like sky that no pass replaced. With the patch, a miss
dispatch of any other layer runs the estimate again, indoors only
(`ROOMS_ONLY`: texels whose stencil indoor bit is clear return at once).
Water outdoors therefore keeps the title's sky, as before. Without room
flags that frame, the layer is left alone. `DARNER_ROOM_OTHER_LAYERS=0`
restores the old skip. The 10 s line now lists the first root constants
seen and the last whole frame's miss dispatches in order (for example
"0 estimate, 1 estimate, 2 estimate indoors"). The next run therefore names
the layer, and shows whether it came after the opaque one. If speckle
remains while that line shows the layer handled, the next suspect is the
denoiser history (`CS_UpdateHistory_e877ef6e`, which Main bounds and this
runner does not). After that comes the indoor bit itself
(`DARNER_ROOM_DEBUG=1` now tints these texels too). Shaders compiled with
fxc (cs_5_1, all four variants).

Today's runs (2 December, runner with the patch) name the layer as 2. It
was left with the sky far more often than handled: 1,000–2,200 left
against 0–6 handled per run. The layer's tables do not name the scene's
depth-stencil target, so it found no room flags. In some frames it ran
after the opaque layer ("0 estimate, 2 left, 1 estimate"), which wrote sky
back over the estimate. The patch now keeps the target that the opaque and
alpha layers found, and reuses it for layer 2. It is taken again only if
it is still a live texture of the same format and size, from this frame or
the two before. A noon run at the strip mall saw only layers 0 and 1. A
daylight check at Jason's house is still pending.

### The runner indoor reflection fallback, 4 December 2026

The V243 Series S bedroom capture used 1920×1080 output with DLSS Quality
and ray tracing off. The closest ten-second reflection sample followed
236 alpha-layer misses and left another 236 misses with the game's sky.
The gameplay interval at the capture was 24.4 base FPS (40.9 ms), with no
direct draw drops and no pipelines compiling. Copy preparation took
6.6 ms and copy-back took 8.7 ms per frame. The capture shows bright
reflections on the bedding and door, but does not identify individual rays.

`runner-17-indoor-reflection-occlusion.patch` ports the classic runner's
indoor stencil filter to the runner. It binds matching depth and stencil planes
from the scene and builds the indoor estimate only from stencil-marked
radiance samples. Layer 2 keeps the game's fallback outside and uses room
light inside, with a validated same-frame mask available when that layer
omits the scene views. Screen-space hits still resolve after the fallback.
Set `DARNER_OMEGA_ROOM_REFLECTIONS=0` to restore the runner's earlier behavior.

The ambient shader and pipeline tests passed offline with the room path
enabled. The daylight check still needs the bedroom through the doorway,
the closed blinds and door panels during a pan, and a view across outdoor
water from the same save. The reflection log counts the passes with a valid
stencil and those limited to the indoor pixels.

The V244 follow-up used the same Series S profile. The alpha pass found
the room stencil, but layer 2 left 218–244 misses untouched per ten seconds
while only 22–35 received the indoor estimate in the same late-house samples.
V245 binds fresh descriptors using the validated scene target if a later
pass switches heaps. It can also recover the preceding frame's non-aliased
target after checking resource identity and dimensions. The indoor estimate
also bounds excessive brightness in the reflection-denoiser output.
Outdoor pixels and dim reflections stay as the game resolved them.

The V247 gameplay log at the follow-up capture showed 22.9 base FPS
(43.7 ms), 7.2 ms preparing copies, 9.3 ms copying them back, no dropped
direct draws, and no pipelines being built. Both miss layers used the mask
around the capture and the history pass had bound it. The door panels looked
correct, but the trim and bedding still showed blue-white glare.

The depth-aware receiver patch extends the stencil to pixels supported by nearby indoor surfaces at
similar depth. Only marked pixels contribute room radiance. This keeps the
window's exterior view out of the estimate, even when some interior trim or
bedding pixels have no room bit. The history pass permits up to twice the
local estimate above its minimum brightness floor and logs how often it ran
with a valid mask. `DARNER_OMEGA_ROOM_RECEIVERS=0` restores the exact stencil
and previous history limit. In a synthetic D3D12 test the shader bounded
tagged and untagged indoor pixels at the same depth and preserved deeper
outdoor pixels. Check the same hallway view and a pan across the door glass
before closing the item.

### The runner indoor fog, 4 December 2026

The blue hallway capture came from the V247 Series S session at 1080p
output with the fog estimate at 1.5. The closest gameplay sample was
25.5 base FPS (39.3 ms), with no dropped direct draws or pending pipelines.
Buffer copy preparation took 6.2 ms and copy-back took 7.7 ms. The existing
fog pass used radiance from the whole screen, including exterior light.

The room fog correction uses the validated scene stencil and room-only
radiance for interior fog columns. It bounds bright scatter and limits sky
colour unsupported by the room. Fog density, transmittance, and outdoor
columns keep the existing behavior. The basic fog pass remains available
when scene depth and stencil are unavailable or when
`DARNER_OMEGA_INDOOR_FOG=0` is set. Recheck the same corridor while panning
toward an opening and compare it with outdoor fog under the same weather.

### The runner dust and particle highlights

Omega enables the runner's existing highlight curve for the identified dust
shader at a linear knee of 0.25. The shader dims very small bright motes
and adjusts their matching transmission so they do not leave dark dots on
windows. The curve fades to the original material for larger sprites.
`DARNER_PARTICLE_KNEE=0` restores the original dust material. Warm-up and
gameplay use the same shader cache setting.

Test the motes near and away from windows. General smoke uses other
materials and still needs a scene trace to identify where it receives
bright sky light. The existing local-wave translation for the sprite and
trail light atlases stays enabled, as it avoids the documented cost of
running those loops folded.

### The runner frame generation after severe stalls

In the V247 Series S session with 1080p output, ray tracing off and DLSS
Frame Generation set to 6x, the reported gasoline-fire slowdown reached
0.7 base FPS (1,344 ms per frame) with 17 ms spent preparing submissions.
Nearby samples reached 3.1 base FPS (321 ms) and spent 275 ms waiting for
queued GPU work. No direct draws were dropped or waiting for pipelines.
The slowdown eased when the game lost focus. Streamline repeatedly
reset its frame timer and logged duplicate option calls during recovery.
These samples did not measure the cost of the individual fire passes.

On V253, isolated foreground stalls repeatedly disabled 6x generation
for 5–23 seconds, and once for more than a minute. The fallback now first
tries 2x. A further stall at 2x can suspend generation. It steps back up
after 30 consecutive eligible foreground intervals under 100 ms. The
separate DLSS watchdog ignores background frames and leaves generation
off for one full present before re-enabling it. Set
`DARNER_OMEGA_FG_STALL_GUARD=0` to disable the slow-frame fallback.
In-game validation of the fire scene and focus changes is pending.

### The runner buffer preparation and idle memory, 4 December 2026

During the V253 Series S session the runner reported roughly 25,000 MiB
committed, 11,900 MiB local out of a 14,900 MiB GPU budget, and 2,400–2,700
MiB of shared GPU memory. Gameplay samples of 12.6–24.3 base FPS reported
20–38 ms preparing submissions, including 7–10 ms preparing buffer
copies. The heap preparation pass reached 7.7 ms in one interval.
One sweep found 264 MiB of spare submission memory alongside 112 MiB
needed at once in that sweep.

The indexed heap scan enumerates only the slots in the current partition
and returns the same slots in the same order. Set
`DARNER_OMEGA_INDEXED_HEAP=0` to restore the full scan. Idle submission
buffers are now trimmed outside memory pressure while retaining recent
peak demand. Set `DARNER_OMEGA_TRIM_IDLE_SEND=0` for pressure-only
trimming. The empty texture-heap budget now scales with available video
memory while keeping the existing reserve for new texture uploads.
`DARNER_SPARE_SCALE=0` restores the old empty-heap policy. The changes
need a matched gameplay check before claiming memory or FPS gains.

### Hardware ray-tracing stalls and phone photo readback

The V253 Series S hardware RT session logged 1,055 ms across three frame
intervals during one spike. On average the GPU queue was idle for 318 ms
per frame across that window, with no CPU wait for the GPU. Submission
preparation took 120 ms per frame, including 72 ms for Windows write
tracking. Hardware RT now uses the runner's tested batching for neighbouring
page-protection changes. It still marks the same pages dirty and falls
back to individual calls when needed. Set `DARNER_GUARD_MERGE=0` to compare
the previous behavior. Recheck base frame time with Frame Generation off.

The old phone-camera report found that photo files contained mostly zero
image data. The runner already supports copying selected render targets back
to title memory. The launcher’s Phone photo probe now reports draw,
copy, resolve and unordered-write destinations in the runner. After the
photo destination is identified, `DARNER_OMEGA_TEXTURE_BACK_EXTRA` adds
its width, height and format to the readback list without replacing
the existing water readbacks. Photo Studio screenshots use a separate
capture path. Phone photos need a shutter-correlated trace to confirm
which texture to read back.

### Phone photo capture and foliage flicker, 4 December 2026

The V262 phone viewfinder showed the car correctly. The saved 960×536
photo and 536×536 thumbnail both decoded to black. At 20:45:25 the
probe recorded a single-sample 960×536 RGBA8 draw target in title
memory, about a second before the files were written. The runner now queues
that target for copy-back through its existing texture readback path.
Set `DARNER_OMEGA_PHONE_PHOTO_READBACK=0` to restore the earlier behavior.
In the V264 Series X run at 21:07:37, the newly saved 960×536 photo and
536×536 thumbnail both decoded with scene colours, and the in-game phone
gallery displayed the saved shot. The probe was on for this check. The
readback is gated separately, so the probe only determines whether
diagnostic lines are written.

The same Series X run recorded recurring foliage flicker with zero
dropped direct draws in the nearby log intervals. The launcher now
offers **Flicker capture** with the runner. It logs suspicious changes in
three successive base frames and saves small greyscale strips in
`%LOCALAPPDATA%\darner\logs\flicker`. The option is off by default and
applies on launch. A clean strip can help narrow the search when a flash
is seen with frame generation on, but this tool samples base frames and
can miss small or colour-only changes.

### Series X hardware RT and foliage, 5 December 2026

The 01:17 V278 capture at frame 15474 shows branches disappearing while the
billboard stays visible. The matching log reports 18 draws across four
pipelines still being built. The 01:34 V284 frame 18880 logged a 4.9-second
mesh pipeline wait and another nine drops. The V264 stairs event occurred
with zero dropped direct draws. Compare warmed gameplay against the same
view before attributing the two symptoms to one cause.

On the hardware ray tracing path, two workers can record two generations
of a top-level acceleration structure for the same console address. A
deferred upload used to look that address up again while submitting, which
could attach the bottom-level geometry references to a newer structure.
It now pins those references to the buffer the upload serves. The runner's
upstream fresh-TLAS experiment remains opt-in with
`DARNER_HW_RT_TLAS_FRESH=1`. The available comparison sessions spent too
much time loading to judge its effect on house-corner shadows.

Repeated DXR size queries for the same TLAS build inputs now reuse the
driver's answer on that device. The cache uses flags, instance count and
whether the instance address is null, and logs hits and misses.
`DARNER_OMEGA_TLAS_PREBUILD_CACHE=0` selects the direct driver query.
The cache leaves the actual build inputs and output sizes intact.

**Flicker draw counts** adds a text report beside each strip when both
capture options are enabled. It compares the actual three frames in the
strip and marks any missing counts. Indirect counts record submitted work
requests. The arguments calculated by the GPU still need separate tracing.

### Captured foliage flicker and submission memory, 4 December 2026

In the V264 Series X 1080p session, captures at base frames 36073 and
36134 show a one-frame change in the outdoor area beside the stairs.
The character and interior wall remain stable. The capture reads before
frame generation. Around those frames the log reports no dropped direct
draws and no indirect mesh records rejected for their list budget. The
third capture, at frame 38084, shows a smaller street change. None
provides a readable electronic road-sign message.

The heavier street interval ran at 12.0 base FPS (83.2 ms). The process
had about 28,700 MiB committed, 12,900 MiB in local GPU memory and
3,450 MiB shared. One preceding sample spent 38.8 ms in write tracking.
The write-watch reservation cache now removes invalid entries in one
ordered traversal without allocating a temporary key list. Submission
refresh timing also avoids a two-element heap allocation per flush.
`DARNER_OMEGA_WATCH_RANGE_DRAIN=0` restores the old cache path.

The idle sweep releases unborrowed scratch and upload chunks above a
warm floor outside memory pressure. Empty local texture blocks trim
after the pool settles, leaving its prewarmed allowance or one block
when prewarming is disabled. Live resources, in-flight references and
texture detail are outside this policy. Set
`DARNER_OMEGA_TRIM_COLD_POOLS=0` to restore earlier trimming.
The FPS and memory difference still needs a matched gameplay check.

### Series X output, RT reflections and frame generation, 4 December 2026

V259 recorded `DARNER_MENU_RES=1440` although the launcher had saved
Series X at 1080p. The runner now accepts the 1080p resolution in the launcher
and F1. It uses a 1920×1080 output, the matching UI pool and the existing
legacy 4K frontend projection. Series S keeps its own display setup.
Gameplay and shader warm-up resolve the same saved picture setting.

The Series X log showed the opaque reflection miss pass being skipped
while Hardware RT was active. The skip now only applies without working
ray-tracing structures. The same session showed severe stalls sending
DLSS Frame Generation from 6x to 2x and then off. The fallback now keeps
2x enabled by default and still returns to the requested multiplier
when base frames recover. `DARNER_OMEGA_FG_ALLOW_SUSPEND=1` restores the
option to suspend during a repeated stall. Streamline can still withhold
generated frames during a slow present. The hood reflections and
frame-generation behavior need a matched gameplay check.

### Stand-ins for waiting textures: limited, grey not black, served first

Green cars (one panel at a time), green trees and dark facades fit slots that
went on showing another texture while their own waited: a slot rewritten with
a texture of the same size and format kept the old one (`DARNER_KEEP_SHOWN`,
1) until the new upload ran, and once the card was full that took minutes. In
the owner's screenshots the green cars keep correct shadows and highlights, so
the shading is right and only the colour source is wrong. A slot rewritten with
a texture no stand-in may stand for read zeros meanwhile: black props, and sign
lettering that went black as the title changed the sign's texture on approach.

`scripts/nvidia-texture-stand-in.patch` (descriptor/host.rs only):

- `DARNER_STAND_IN_FRAMES` (60; 0: as before): after that many frames a
  stand-in shows the neutral grey texture instead.
- `DARNER_STAND_IN_GREY` (on; 0: zeros as before): a slot that showed a
  texture and waits for one of another kind shows grey, not black.
- `DARNER_STAND_IN_FIRST` (on; 0: queue order as before): those slots are
  served by the texture pass ahead of first uploads, up to half a pass.
- A log line ("slots that showed another texture while theirs waited") counts
  stand-ins begun, turned grey, grey instead of black, and served ahead.

Not yet measured in game. Retest on the same city route: green cars, trees and
foliage, dark buildings on approach, the boats, trunk floaties and the signs
from a distance and on approach, then each switch at 0 for an A/B.

### Frame-prep speedups and A/B results (2 December 2026)

RTX 5060 Ti, Ryzen 5 9600X, Series S, DLSS Quality with ray reconstruction, 6x frame
generation, water light base, `Benchmark-Nvidia.ps1` (110 s settle, 70 s measured).
Runs of the same settings differ by up to 2 FPS because the save's scene and time of
day change between launches; compare only within one round.

- Frame generation off, 2x and 6x gave the same 16-18 FPS on 1 December, when the
  submitting thread took 48 ms a frame. On 2 December 6x cost about 1 FPS against 2x
  or off (17.9 against 18.9).
- `nvidia-perf-batch1.patch`: quick-clean buckets of one 64 KiB page (refreshes said
  at once 3,600 -> 8,900 of 10,000 a frame), an index of what flights write for the
  card steps' holders, a submission's sends copied in one set of jobs
  (`DARNER_SEND_TOGETHER=0`: as before). The submitting thread went from 48 to 37 ms.
- `nvidia-perf-batch2.patch`: card-step fill destinations with one lock per list; by
  default only the decal heap's defrag (`CS_DefragHeap_ComputeRelocations`,
  02384a60fda6f2d0) is left out: 6.7 ms of the card a frame in a timing run (a wave64
  program on 32-lane waves). 18 -> 20 FPS in the morning save; F1 and the launcher
  have "Heat haze only (faster)".
- `nvidia-perf-batch3.patch`: `DARNER_JOIN_PARTS=16` by default. Two rounds: 3-6 %
  shorter frames than 8 and a slowest tenth of 62-67 ms against 70-79.
- No gain, left as they were: `DARNER_GUARD_HOT` 50 (same) and 200 (12.5 FPS),
  `DARNER_THIN_THREADS` 4-5 with `DARNER_UNDER_THREADS` 4, `DARNER_HELPER_PRIORITY=0`,
  `DARNER_JOIN_LISTS=96`, `DARNER_CARD_BUFFERS_MIN_KB=1024` (about 14 FPS: worse).
- `DARNER_WC_NO_BACK_ALONE_KB=65536` looked about 7 % faster in one pair whose two
  runs loaded different scenes; not adopted (the 1 MB copy-back minimum once made props
  black).
- A steady-state timeline (diagnostics runner, `DARNER_TIMELINE=200+230,3,<file>`)
  showed frames bound by the card in one scene (40 ms running submissions, 9.5 ms idle
  between them, 6 ms in the host's Present) and by the submitting thread in another
  (the card idle 14.5 ms a frame behind it). In a timing run the title's own commands
  took about 46 ms of the card a frame; the largest after the defrag were compute
  1f1fbd86759b3da2 (3.6 ms) and mesh fd08d25a8c755b78 (3.3 ms, 72 draws).
- Pop watch (`DARNER_POP_WATCH`) does not run with frame generation on (composed
  presents), and needs `DARNER_LOG` to include `darner_gpu::popwatch=info`.
- `DARNER_GPU_TIMING` needs `darner_gpu::copystat=info` in `DARNER_LOG` for the
  per-command lines.
- Screenshots taken with PrintWindow during a run cost frames (17-19 -> 12-14 FPS
  while they are taken); read the frame rate from the lines before the first shot.
- About one launch in five stays at the account picker (the key presses are missed);
  `Benchmark-Nvidia.ps1` then reports no lines for that variant.
- `DARNER_WC_NO_BACK_ALONE_KB=65536` against 1024 in two alternating pairs at the same
  scene (7,600 draws a frame): 17.0-17.3 FPS against 17.3-17.6. No gain; left at 1024.
- `DARNER_INDIRECT_BATCH=1` (58.0 ms) and `DARNER_SEND_TOGETHER=0` (57.9 ms) against
  the defaults (58.8 and 61.2 ms around them) in one round: within the noise; defaults kept.

### Lock waits, mandy, and the read-only rule (2 December 2026, evening)

- A diagnostics run's lock counters (`darner_gpu::copystat=info`): about 500 waits a frame
  for the guards' lock, 95-100 ms a frame summed over all threads; the title's write faults
  (about 545 a frame) waited 44-49 ms of it. `DARNER_FAULT_UNLOCKED=1` (faults without that
  lock) and `DARNER_GUARD_HOT=50` gave no clear change in two rounds (one before and one
  after the read-only rule; launches that stuck at the account picker or locked at 14.0 FPS
  left the second round noisy).
- `nvidia-gpu-read-only.patch` (ProjectLeonida/mandy's `LEONIDA_GPU_READ_ONLY_NO_BACK`):
  53.1-53.5 ms against 60.0 ms in the same save. Pieces compared on the card 13,000 -> 2,300
  a frame, sent up 61 -> 30 MB; the card is then about half busy and mostly waits for the
  title's own submissions.
- mimalloc as the runner's allocator: 64.0 and 66.9 ms against 58.5 and 56.9 (alternating
  launches with two builds); not taken.
- ProjectLeonida/mandy built and run as-is in the same save (Series S, DLSS Quality, 6x
  frame generation): 11-15 FPS once most pipelines were built (66-95 ms), its submitting
  thread 32-37 ms; it also showed the 14.0 FPS (71.4 ms) lock. Its first start translated
  25,000 shaders in 11 minutes and then hung in the warm-up; `-NoPrecompile` and `-Exe`
  pointing at the executable (not the folder) start it.
- The 14.0 FPS lock (71.4 ms flat, 84 frames shown with 6x generation) comes and goes between
  launches of either runtime; seen with 6x frame generation. Cause not found yet.

### Buffer uploads, heap sweeps, and readbacks (3 December 2026)

The previous Series S gameplay log ended with two 67–69 ms intervals.
CPU submission preparation took 52–55 ms per frame, including 29–30 ms
for buffer copies. The upload staging counter was about 5.5 ms in those
intervals. The buffer heap pass took 5.7–13.0 ms per frame. These are
pre-change timings and may include work that overlaps on other threads.

- The upload planner counts short word pairs and lays out aligned byte
  ranges in one scan. Pair order, alignment, and the upload contents
  are preserved. Use `DARNER_SEND_PLAN_SINGLE_PASS=0` for the previous
  planning path.
- The buffer heap sweep masks each word to the requested part before
  enumerating slot indices. The usual 16-part sweep only enumerates set
  bits in the current part. Use `DARNER_BUFFER_SLOT_MASK=0` for the
  previous scan.
- Relay readback planning keeps only flagged or suspected pieces. Each
  overlapping range still sees the same sorted union of flagged pieces.
  Use `DARNER_RELAY_FETCH_INDEX=0` for the previous scan.

- The texture queue indexes slots by due frame. It visits the due entries
  when they are sparse, retains the old selection order, and uses the
  previous scan for dense backlogs. Use `DARNER_TEXTURE_DUE_INDEX=0` to
  disable maintenance and use of the index.
- Large command list submissions index each detached list by identity.
  Recycling uses sequential membership or a mask to locate completed
  lists. Use `DARNER_LIST_INDEX=0` for linear membership checks.

The offline checks compare the upload layout, slot selections, and
readback piece selections with their previous paths. Gameplay frame
times for this build are pending.

### The submitting thread in two stages (3 December 2026)

`nvidia-send-stage.patch` (`DARNER_SEND_STAGE`, on unless `0`; F1 "SEND STAGE (TWO
THREADS)"). The thread that prepares submissions spent 56-61 ms of a frame in them, and
the host's Present (6-18 ms a frame with 6x frame generation) ran on it too, while sending
the lists took about 1.7 ms. Now it only prepares, in order as before, and a thread of its
own (`omega-send`, `host/stage.rs`) makes every call to the host's queue in the order
they were asked for: the submissions' `ExecuteCommandLists` and fence signals, the card
copies' send-ups, the relay's fetches on the drawing queue, the card clock's signals, and
the swap chain's Present with frame generation's end of frame. The card sees the same order;
only the CPU's moment of each call is later.

- Stays on the preparing thread: the copy into the back buffer, frame generation's tags and
  constants (they carry the states the submissions before the present leave), the F1 menu,
  the panel and the frame meter (now just before the Present rather than after it).
- The next present begins only after the Present before it was made, so the back buffer
  index and frame generation's frame are never used by two threads at once.
- `Host::queue()` (the levels' tiles, the copy check) and making or resizing the swap chain
  wait until the line is empty first.
- Preparing two submissions at once was not done: host copies' snapshots, the card copies'
  changed ranges and the ranges flights write are kept per host copy, not per submission.
- Off in diagnostics builds. The frame line gets "the second stage per frame" (calls made,
  time in them and in the Present, and what the preparing thread waited for it).
- Gameplay frame times: not measured unattended; for playing and comparing with F1 OFF.

### Ideas from the runner (3 December 2026)

The runner (git.gtahub.st/TrustNo1/the runner, GPL-3.0) is the old NVIDIA runner continued under a new name by
the same author; our runner is pinned to its 27 November commit `8fc22547`. Its 2026.12.02.01
release measured 14.1 -> 16.5 fps on an RTX 5070 (native 1440p DLAA city route) from the graphics
heap kept as watched memory with a card twin (`DARNER_HEAP_TWIN`), 256-byte constant buffers
(`DARNER_CBV_ALIGN=1`), watched write sites, write-watch asks joined by their measured cost
(`DARNER_ASK_JOIN_COST`), page buffers mode 3, split sending, the present queue, free title affinity
and no copy-back of non-coherent memory. Those build on code that came after our pinned commit
(the runner's 1 December snapshot differs from it in about 355 files), so they cannot be ported one at
a time; taking them means moving the runner's base.

Ported to our base:

- The title's thread priorities capped at normal, time critical (audio) kept
  (`scripts/nvidia-title-priority-cap.patch`, after `DARNER_TITLE_PRIORITY_MAX`). Ten of the
  title's job threads ask for "highest" and spin while they wait, above the submitting thread and
  its helpers (above normal). The runner measured 44.7 -> 40.8 ms a frame in the heavy part and p99
  55.6 -> 50.5 ms on a Ryzen 5 7500X3D + RTX 5070, with textures shown in time more often. On by
  default; `DARNER_TITLE_PRIORITY_CAP=0`: as before, `=1`: capped at above normal. Not measured on
  Omega yet.

The classic base uses a different texture decoder and lacks the runner's read-only alias pre-check.
The runner's hardware ray tracing breadcrumbs are also separate from the classic diagnostics build.

#### Follow-up changes on the runner

- [BC6H and BC7 history reuse](https://git.gtahub.st/TrustNo1/the runner/commit/bfc8c50dde8240b8533b94a991ddca2a712f916f)
  keeps one history buffer per decoder thread. `DARNER_BCPACK_REUSE_HISTORY=0` restores a fresh
  buffer per request. The reference-decoder tests compare output across formats and strip boundaries.
- [Buffer range indexing](https://git.gtahub.st/TrustNo1/the runner/commit/1f84fae53f29265b1cee1979e20860f5f93c19d8)
  replaces repeated buffer scans in draw preparation. `DARNER_FIND_INDEX=0` restores the scan.
  The index equivalence test exercises overlapping ranges and buffer replacement and removal.

The [SandBar memory model](https://github.com/SandBar-developer/the old runner-SandBar/blob/c58c1cf2368e4af6efaf0c11ca5d029d9484b176/docs/memory.md)
maps the write-combined part of a title allocation into a GPU upload heap through Resizable BAR.
It keeps CPU-read descriptors in RAM and uses a separate mirror for the cached part. The runner's
graphics heap twin uses its own synchronization and address model, so adopting SandBar's pool
would change allocation and lifetime behavior across the renderer. SandBar's 28.9 FPS result was
measured at native 720p while stationary on an RTX 3080. Omega gameplay FPS is pending.

## Handoff: the classic NVIDIA runner, as of 3 December 2026 evening

For whoever takes over (Codex or another session). The runner is being moved onto the runner's code
(scripts/Build-OmegaRunner.ps1, scripts/runner-*.patch, owned by the runner work); the classic
runner below stays the fallback.

### How it is built
- Source: `%LOCALAPPDATA%\Omega\nvidia-source-8fc22547` (pinned commit 8fc22547 plus Omega's
  branding and patches). `scripts/Build-OmegaNvidia.ps1` undoes every patch in one list, refreshes
  the branded files (`Update-NvidiaSource` blocks, with `-PreviousHash` lists), then applies every
  patch in the second list, in order; new patches go last in the apply list and first in the undo
  list. `-OverwriteSourceChanges` resets the source to the pinned commit when a patch cannot be
  undone (a backup patch goes to the source's `.git`). The build stages `omega.next`, which the
  launcher or `scripts/play.ps1` puts in place at the next start.
- Run every build hidden and non-interactive, no `-NoExit` (The owner had 20 windows open on 3 Dec):
  `powershell -NoProfile -NonInteractive -WindowStyle Hidden -Command "& '<repo>\scripts\Build-OmegaNvidia.ps1' -OverwriteSourceChanges"`.
- A diagnostics runner (timelines, pop watch, lock counters, GPU timing) builds into
  `<source>\target-diag` with `cargo build --release -p darner --features diagnostics`; see the
  measuring notes above for the log filters each needs.

### Patches of the FPS work, and their state
- `nvidia-perf-batch1` (quick-clean buckets per 64 KiB page, indexed card-step holders, sends in one
  job set, `DARNER_SEND_TOGETHER`): on. Submitting thread 48 -> 37 ms.
- `nvidia-perf-batch2` (fill lookups one lock per list; runner default
  `DARNER_LEAVE_OUT=02384a60fda6f2d0`, the decal heap defrag left out, 6.7 ms of the card): on.
- `nvidia-perf-batch3` (`DARNER_JOIN_PARTS=16`, F1 value): on.
- `nvidia-gpu-read-only` (ProjectLeonida/mandy port): built, measured 53 vs 60 ms, but OFF by
  default since the flicker hunt (`DARNER_GPU_READ_ONLY_NO_BACK=1` turns it on). Probably innocent.
- `nvidia-waterfall-exec-phi` (darner-shader structure pass; decal classification shader 148 -> 40
  barriers): OFF (`DARNER_WATERFALL_EXEC_PHI=1`), unmeasured.
- `nvidia-state-cache` (mandy rootcache port): OFF (`DARNER_STATE_CACHE=1`); a flicker suspect.
- `nvidia-send-stage` (two-stage submitting thread): OFF (`DARNER_SEND_STAGE=1`).
- `nvidia-restart-warning`: on (warm-up restart countdown on screen and in F1; a staged
  `omega.next` is said for 20 s).
- `nvidia-warmup-always`: warm-up restart after a new build also with frame generation off.
- `nvidia-title-priority-cap` (the runner): on (`DARNER_TITLE_PRIORITY_CAP=0` off).
- `nvidia-safe-defaults`: the runner's default settings (play.rs `SETTINGS`) that hold all the
  "off" switches above, plus the nine overnight changes below. This is where defaults live.
- Codex batches 5-10 (holder tree, card-step lists/slots, heap-record rounds, ahead index,
  under-writes bulk runs, recycle thread) were tested without a clear gain and kept out of the build;
  copies are in a `codex-batches` folder beside the checkout (not in git).

### The 3 December flicker (black walls, limbs, road patches)
Nine runner commits pushed on 3 Dec between 00:01 and 00:28, all on by default, are now OFF in
`nvidia-safe-defaults` (each `=1` turns it on): `DARNER_TEXTURE_IDENTITY_ONLY` (974c1400, first
suspect: a neutral view while a texture's replacement waits), `DARNER_AHEAD_INDEX`,
`DARNER_ROOM_BOUND_DEPTH`, `DARNER_RECYCLE_WORKER`, `DARNER_SEND_PLAN_SINGLE_PASS`,
`DARNER_BUFFER_SLOT_MASK`, `DARNER_RELAY_FETCH_INDEX`, `DARNER_TEXTURE_DUE_INDEX`,
`DARNER_LIST_INDEX`. With them off the owner reported the flicker mostly gone (3 Dec 18:48). Bring
any back one at a time, only with the owner's OK, so the owner can say which one breaks the picture.

### Open issues
- Some trees lose their foliage; a rare one-frame flash over the whole screen (3 Dec, not traced).
- The 14.0 FPS lock (71.4 ms flat, 84 shown with 6x frame generation) seen on some launches of
  this runner and of mandy; after the warm-up restart on 3 Dec 20:33 the rate was 14-15 FPS but
  varying (the scene's own rate, not the lock). The owner's monitor refresh, G-Sync and whether the owner
  streams were asked and not answered; Windows lists only a virtual display on that PC.
- The launcher started the warm-up's first run with `DARNER_MENU_FPS=30` (a 30 cap) and the
  restart with 1000.
- The Series X 1440p start crash of 3 Dec 00:10 left nothing in crashes.log (the 1080p one was the
  screen buffer pool, fixed in 42f4561).

### What limits the frame rate (Series S, RTX 5060 Ti, Ryzen 5 9600X)
CPU near full (about 8 of 12 hardware threads busy), the serial submitting thread (36-50 ms a
frame), and the card (about 47 ms busy before the read-only rule, about half busy after it, then
waiting for the title's own submissions). ProjectLeonida/mandy hits the same wall (11-15 FPS in the
same save). The owner's rules: no unattended benchmarks; make a change, build it into the installed
runner with an off switch, give the owner a one-line change list; the owner judges by playing.

## The runner write-watch asking without the reset, 4 December 2026

`scripts/runner-38-ask-write-watch-without-reset.patch` adds `DARNER_ASK_FAST=1` to the runner's
play defaults. The submitting thread then asks `GetWriteWatch` without
`WRITE_WATCH_FLAG_RESET`, and the runner's `darner-ask-reset` helper resets the found ranges behind
it. The runner's `askfast.rs` documents why no write is missed and offers `DARNER_ASK_FAST=check` to
compare both methods. Each resetting call interrupts every core to flush address translations. On
the Ryzen 5 9600X the title keeps the cores busy, so those calls are costly.

Baseline from the V253 Series S DLSS Quality log of 4 December, RT off: the submitting thread
spent 31–39 ms per frame on submissions, of which 5.7–11.2 ms went to the write-watch asking.
The card was a median 52% busy. `DARNER_ASK_FAST=0` (`play.ps1 -More @{DARNER_ASK_FAST='0'}`)
restores the resetting asking. Not yet measured in game: compare "asking the write watch" in the
"preparing per frame" line and the base frame time for the same warmed save and view.

Model corruption lead, not yet changed: the runner's play defaults set `DARNER_KEEP_SHOWN=2`. With
that setting, a slot rewritten with another texture of the same dimension keeps showing the old
texture until the new upload runs. The V253–V264 logs show 21,000–27,600 textures waiting
throughout play. This fits the green cars and dark facades described above.
`DARNER_KEEP_SHOWN=3` keeps the same behavior but hurries that slot's upload before the next draw
that reads the heap. Test it separately with `play.ps1 -More @{DARNER_KEEP_SHOWN='3'}` after the
asking change has been judged.

A read-only Codex review of mode 3 (descriptor/host.rs `Hurry`, `hurry_pass`; draw.rs) found that it
runs up to four extra texture passes per heap per frame on the recording thread
(`DARNER_HURRY_PASSES`, `0` disables them), sharing the 8 ms texture loop budget. It canrefore
add frame time. The triggering draw may still see the stand-in, because deferred flips wait for GPU
completion. The review found no new device-removal, wrong-texture or deadlock path. The cap
check runs before the lock, so concurrent callers can exceed it. Unit tests cover `meanwhile` and
`hurry_due`, but no end-to-end mode 3 path. If mode 3 helps the models but costs frames, try
`DARNER_HURRY_PASSES=1`.

## Flicker after V269; write-watch and cold-pool changes made opt-in, 4 December 2026

The runner flicker detector counted 62 one-frame events in the 21:40 V269 Series X run
(368 seconds) and 8 in the 21:48 run (103 seconds). The 21:05 V264 run with the same profile
counted 3 in 179 seconds. The events were small, 3–9 tiles each, across the whole session.
V269 added patches 36, 37 and 38 over V264. Patch 36 changes only how a cache range is drained
and how timings are counted. The asking time did not clearly fall with patch 38: medians of
nonzero samples were 5.0 ms (V264) against 3.9 and 6.2 ms (V269), and these runs were GPU-bound
with hardware RT on.

The detector's strips from the V269 run show camera motion indoors and outdoors and a TV screen changing for one frame, not foliage. The counts therefore depend on what was played and do not show that patch 37 or 38 caused flicker. Following the 3 December rule for flicker suspects, patch 38 is removed (`DARNER_ASK_FAST` is
off again; `play.ps1 -More @{DARNER_ASK_FAST='1'}` still turns it on), and
`scripts/runner-39-cold-pool-trim-opt-in.patch` makes patch 37's `DARNER_OMEGA_TRIM_COLD_POOLS`
opt-in (`=1`). Compare the flicker counts on the same profile. Then bring each change back
separately with the owner's agreement.

The same runs had hardware RT on although the launcher showed it off: the runner's
`DARNER_MENU_RT=hardware` in darner-settings.txt overrode the launcher's `DARNER_BVH_BUILDER=`.
The launcher now writes `DARNER_MENU_RT` with its toggle and at every the runner start.

## The runner leaves out dead ray-tracing passes when RT is off, 4 December 2026

`scripts/runner-40-skip-dead-rt-passes.patch` adds `DARNER_RT_SKIP_DEAD=1` to the runner's play
defaults. With ray tracing off (no `DARNER_BVH_BUILDER`, no hardware RT), the runner leaves out the
compute passes that only feed or trace ray-tracing structures. It finds them by shader name:
`CSComputeSkinning`, `CSGenerateHairVB`, BVH `CS_ScreenProbes_TraceRays` and `CS_RaytraceVBuffer`,
excluding the voxel and fallback variants (`pipeline/make.rs`, `dead_rt_kind`). Every ray misses
without structures. The policy is ignored with ray tracing on. `DARNER_RT_SKIP_GATHER_COPY` stays
off. `DARNER_RT_SKIP_DEAD=0` runs the passes again.

The runner lists the gain as unmeasured. Check base FPS and card time on Series S and Series X with RT
off. Also check characters (skinning), hair and indoor lighting from the screen probes against
`=0`, at the same view.

## Series X native 1080p toward 30 base FPS, 4 December 2026

Goal: a steady 30 base FPS (rendered frames, frame generation not counted) on Series X native
1080p with ray tracing off, with the owner's own settings kept (DLAA with ray reconstruction, 6×
frame generation, water lighting, the rest of the owner's `darner-settings.txt`). RTX 5060 Ti 16 GB,
239 Hz 1080p display. Each run is the runner's `scripts/bench.ps1` on its diagnostics build: the same
save (Jason standing beside a car at night, outside the motel), 30 s warm-up, 150 s window, the
game keyboard switches so the start screen passes. Numbers are medians of the per-second frame
lines; traffic makes the draw count vary between runs, so compare within the same draw band.

| Build and switch | Base FPS | ms/frame | p99 | Card busy | Flicker/min |
| --- | --- | --- | --- | --- | --- |
| Diag before patch 40 | 19.4 | 51.7 | 76.9 ms | 93 % | 0.8 |
| … `DARNER_LOOPS_WAVE=1` (the owner's file has 2) | 19.1 | 52.4 | 75.8 ms | 94 % | 0.4 |
| V278 (patches 40–42) | 21.1 | 47.4 | 62.6 ms | 89 % | 1.6 |
| … `DARNER_INDIRECT_BATCH=3` | 21.6 | 46.4 | 54.9 ms | 92 % | 0 |
| … `DARNER_NARROW_BARRIERS=1` | 21.1 | 47.5 | 62.2 ms | 93 % | 0.8 |
| … `DARNER_ALIAS_SHARE=1` | **23.1** | **43.4** | **51.3 ms** | 89 % | 1.6 |
| … `DARNER_BARRIER_TEST=both` (timing only) | 22.0 | 45.6 | 57.3 ms | 89 % | 3.2 |
| … `DARNER_ASYNC_QUEUE=plan` (plan only) | 20.3 | 49.2 | 60.5 ms | 91 % | 0 |

What the runs show:

- Patch 40 (dead ray-tracing passes left out with RT off) is worth about 4 ms a frame here.
- `DARNER_ALIAS_SHARE=1` is worth another 4 ms: the title's HDR light textures share one
  castable host copy instead of 85 alias copies a frame (2.3 ms of card time in the timing run).
  Captures at the same view match the base run. Upstream keeps it opt-in because Windows 11 23H2
  removed the device; the runner itself holds it off below build 26100, and this PC (26300) reached
  the world without trouble. `scripts/runner-43-alias-share-default.patch` makes it an Omega
  default; `DARNER_ALIAS_SHARE=0` turns it off.
- The loop fix level, batch level 3 and narrow barriers are within noise. Narrow barriers did
  narrow 963 barrier groups a frame (2 stayed global) without a gain: on this card a narrowed
  wait drains like a global one.
- Barriers are not where the frame goes. Dropping every wait for the title's 884 barrier groups
  a frame and around the 188–217 clamp passes (`DARNER_BARRIER_TEST=both`, which may show wrong
  pictures and is only for timing) gained about 2 ms and doubled flicker.
- The card is busy but half loaded: in gameplay nvidia-smi shows 86–99 % utilization at the full
  2.8 GHz clock and only about 90 W of its 180 W limit. About 5,500 indirect executions a frame
  each follow a change of binding by the title, so none can be joined
  (`indirect::merge`'s counters: 0 of 5,535). The cost is spread over ~1,200 kinds of command,
  the largest 2.3 ms. The remaining gains are in how efficiently translated shaders run
  (occupancy and latency), not in single passes.
- The title's compute queues send 10 submissions a frame (27 lists). All 10 could move to a host
  compute queue beside the direct one, with about 13 waits between the queues a frame; only 1.5
  would need none. The runner has only the plan (`host/two_queues.rs`), not the queue.

Second set, on a diagnostics build of V278 with patch 43 and upstream's `DARNER_SCRATCH_CARD`
(ed995bd, list scratch in resizable-BAR card memory) ported as patch 44:

| Switch | Base FPS | ms/frame | p99 | Card busy | Flicker/min |
| --- | --- | --- | --- | --- | --- |
| Scratch in card memory (default with patch 44) | 22.5 | 44.5 | 52.2 ms | 90 % | 0.4 |
| `DARNER_SCRATCH_CARD=0` | 21.7 | 46.2 | 55.4 ms | 89 % | 1.2 |
| `DARNER_SCREEN_EARLY=1` | 21.2 | 47.1 | 64.4 ms | 89 % | 1.6 |
| Frame generation off (measurement only) | 26.1 | 38.3 | 68.2 ms | 93 % | 1.6 |

- Scratch in card memory is worth about 1.7 ms here and is kept (patch 44, upstream credit in
  the patch header). `DARNER_SCREEN_EARLY=1` gained nothing in the same draw band (20.6 against
  22.5 FPS at 4,500–7,000 draws) and stays off.
- 6× frame generation takes about 6 ms of each base frame on this card (38.3 against 44.5 ms
  at the same draws). With it on, 30 base FPS means about 27 ms for everything else.
- Where the 33.3 ms target stands after patches 40, 43 and 44: about 44 ms with frame
  generation, 38 ms without. The levers left are translated shader efficiency (the card at
  full clock and half power) and a host compute queue for the title's compute work.

Foliage flicker remains open. The bench detector's strips are 192×108 thumbnails and showed
camera and character motion, not leaves. The owner saw foliage flicker in these runs, more in
cutscenes. None of upstream's foliage suspects is on (submit split, present queue,
`DARNER_SAMPLED_EVICT`, `DARNER_LEVELS_ON_DEMAND`, `DARNER_POOL_SMALL`). The owner's
`darner-settings.txt` leaves out only `02384a60fda6f2d0` (the heap defrag), so the heat-haze and
in-scattering pass `731a39171b568298` runs; the runner's default leaves out both, and its notes
say that pass read the wrong distance behind hair and glass. Patch 40 also leaves out
`CSComputeSkinning` and `CSGenerateHairVB` with RT off. Test the same cutscene with
`-More @{DARNER_LEAVE_OUT='02384a60fda6f2d0,731a39171b568298'}` and then with
`-More @{DARNER_RT_SKIP_DEAD='0'}`.

### Where the RAM goes, Series X RT, 5 December 2026

The V294 stationary RT run (`darner-play-20261205-045547`) reached about
27 GB private and 54 GB committed on the 32 GB PC. The runner's memory map near
the end of the run, committed (in RAM):

| Region | Committed | In RAM |
| --- | --- | --- |
| Write-combined buffers shared with the card | 14,764 MB | 5,548 MB |
| Files and other mappings at host addresses | 10,029 MB | 5,652 MB |
| The title's heaps (private, console addresses) | 5,006 MB | 2,156 MB |
| Views of the title's pages | 4,856 MB | 2,799 MB |
| The title's page pool | 6,236 MB | 0 MB |
| Other private allocations of 1 MB and more | 3,745 MB | 3,121 MB |
| Process heap segments | 3,572 MB | 3,544 MB |

The write-combined groups are 80 of 64 MB (5,107 MB, 734 MB in RAM), 124 of
32 MB (3,874 MB, 1,143 MB), and 518 of 6 MB (3,060 MB, 2,890 MB). The
6 MB group is almost all resident. It appears at once during loading (5 blocks
at 04:55:58, 518 at 04:56:03) and stays constant while live host lists grow
from 688 to 1,400, so it is not the lists. No 6 MB size appears in
`darner-gpu`. The group is the same with RT off (538 blocks, 3,129 MB). It is
not the texture park, which held 92 textures in 16 MB. The card reported
about 2.4 GB of the PC's memory shared with it while its own memory stood at
13.1 GB of a 15 GB budget, so the driver probably keeps these resources in
system memory. Lowering video memory use would then also lower RAM.

`DARNER_WINDOW_TAKE=1` does not reduce the duplication on this route: two
stationary RT runs kept 5.0 GB of windows over 3.6 GB of title memory, 26.7 GB
private and about 3.3 GB in the 6 MB group, at the same 20.8-20.9 FPS, and
flagged 56 and 34 flicker events against 18 and 16 without it. It stays off. Under 2 GB free, the memory guard runs
one pipeline compile at a time, so RAM pressure turns a cold cache into
seconds-long frames and dropped draws (see patch 50).

### What limits the Series X RT frame, 5 December 2026

In the stationary V294 RT run (`darner-play-20261205-045138`, 20.2-21.0 FPS,
48-49 ms) the card was about 94 % busy. The title's lists took 35-37 ms of
card time per frame. The presenting thread spent 25.6 ms inside DLSS Frame
Generation's present call. Our submitting thread was busy 47 ms, but the
relay thread waited 30.8 ms of that for the card. The write watch cost only
3.1 ms on the submitting thread. This profile is GPU-bound, unlike the
CPU-bound Series S profile.

The costliest passes by card time per frame:

| Pass | Card time |
| --- | --- |
| `meshlet_culling:CS_BatchCullMeshlets` and `CS_BatchCullInitArgs` (three lists) | 7.9 ms |
| `indirect_light_probes:CS_IrradianceCache_IntegrateIrradianceSH` | 3.3 ms |
| a vertex/pixel list (`1d7b30217b395cd8`) | 2.1 ms |
| `indirect_light_probes:CS_Primary_RegisterAllocationRequests` | 2.0 ms |
| `sr_tracing:CS_RayBudgeting_Cull_RayBinning` | 1.8 ms |
| `indirect_diffuse_lighting:CS_FinalGather` and `CS_ScreenProbes_TemporalResolve` | 1.7 ms |

`CS_BatchCullMeshlets` translates on the first try without wave lowering
(`DARNER_WAVE_WHY=1` prints nothing for it), so its cost is the translated
code itself.

Its host DXIL (translated offline with `translate --warm` into an empty cache,
disassembled with `dxc -dumpbin`) shows no translation overhead worth a
patch. It runs 64 threads per group with no wave operations and no group
shared memory, so the 32-lane host runs it as written. Its 7,090 lines hold
four unrolled copies of the same body, one per item a thread handles. Each
copy reads 52 uniform descriptor words, issues about 16 depth-pyramid
`TextureLoad`s for occlusion, and does the frustum and cone math (402 binary,
333 multiply-add). There are 183 single-word buffer loads and 3 four-word
loads, 17 `GetDimensions` and three atomics. The only additions from the
translator are the index clamps (`UMin` against the heap size), which cost
little. The 7.9 ms is the title's own culling work over three lists, so a
gain here would need an NVIDIA GPU profiler (Nsight is not installed) or a
change to how often the title culls, not a translator fix.

Frame generation costs about 9 ms per base frame whatever the multiplier.
Same stationary RT view, V294, warm cache:

| Frame generation | Base FPS | Frame time | Flicker events |
| --- | --- | --- | --- |
| off | 25.7 | 38.9 ms | 7 |
| 3x | 20.9 | 47.8 ms | 26 |
| 6x (The owner's) | 20.2-20.7 | 48.4-49.4 ms | 16-25 |

Walking with frame generation off gave 23.5 and 24.3 base FPS. The flicker
strips still show the foliage flash, so it is not caused by frame generation
(see the current issues). Even with frame generation off the RT profile is
5.6 ms over the 33.3 ms budget; the meshlet culling kernels above are the
largest single target.

## Thin-list threads and larp's switches, Series X RT, 5 December 2026 evening

V320 on the RTX 5060 Ti and Ryzen 5 9600X: Series X native 1080p, DLAA with ray reconstruction,
hardware RT, frame generation off, 150 s from the same save (The owner's 17:46 autosave, which starts
in the water; frozen copy `%LOCALAPPDATA%\Omega\bench-seed-1205`), stationary bench
(`scripts/bench.ps1 -RayTracing on -FrameGen off`, flicker detector on).

| Run | Switch | Median FPS | ms/frame | 1 % low | Card busy | Private RAM |
| --- | --- | --- | --- | --- | --- | --- |
| v320-base5 | (3 thin threads, patch 51 then) | 14.1 | 70.9 | 9.4 | 70.8 % | 26.4 GB |
| v320-thr5 | `DARNER_THIN_THREADS=5` | 21.1 | 47.5 | 12.7 | 85.7 % | 24.9 GB |
| v320-thr8 | `DARNER_THIN_THREADS=8` | 22.6 | 44.3 | 14.0 | 87.5 % | 24.3 GB |
| v320-hooks | `DARNER_HEAP_HOOKS=1` | 18.0 | 55.9 | 10.9 | 74 % | 24.3 GB |
| v320-gpuowned | `DARNER_GPU_OWNED=1` | crashed at start (title breakpoint, exit -2147483645) | | | | |
| v326-thr-default | (V326: patch 51 default, 8 threads on 12 logical processors) | 23.4 | 42.7 | 15.0 | 73.7 % | 24.3 GB |

The card meter put 38 ms of card work in a 63 ms frame with 3 threads; the thin-list line put
translation at 190 ms of CPU a frame (61,000 calls, about 3 µs each). Patch 51 now defaults to
all but four logical processors, 2 to 8 threads. `DARNER_PAINTED_EVERY=2` with
`DARNER_OMEGA_LATE_PAINT_FRAMES=60` cost 10 ms of preparing a frame and fixed no flicker on the
same save (59 events against 1). Flicker counts from this save include Jason's motion in the
water, so judge flicker by the strips.

larp (github.com/gamingwithhomie/larp at 0f03265, GPL-3, D3D12, the old runner lineage) reported 22.4 FPS
with RT and 11 GB RAM on PortsWatch. Its main difference is the graphics-heap feed
(`heapfeed.rs`, hooks in `apps/larp/src/heap_events.rs`): the title's announced writes go to one
card buffer over the copy queue, with no page guards, comparing or copy-back. The runner spends about
13 ms a frame on card copies, 5 ms on the write watch and 11 ms on copy-back (another thread),
and keeps about 5 GB of host copies. Porting the feed is the next large step.

V326 (patch 51 with the new default, rebuilt diagnostics build, frozen save, same profile):
`threads=8` in the log, 23.4 FPS median, 1 % low 15.0, processor 80.8 % of all cores, 12 flicker
events against 49 for the stale 3-thread build in the run before. A Codex build may have shared
the processor for part of the run, so this is the lower bound.

## Shader warm-up on threads of one process, 6 December 2026

Baseline: the launcher's Prepare shaders on V317 (5 December 16:40, Series X profile with
hardware RT, RTX 5060 Ti, Ryzen 5 9600X with 12 logical processors) had 75,015 pipelines to make
and made about 9 a second, about 2 h 20 min for the build step. The runner made them in
`warm --these` processes of 40 pipelines each (`AT_ONCE`), 8 at a time (two thirds of the
logical processors), at idle priority; each process started the driver and the host device,
read the whole pipeline book, and loaded the translations of its shaders again.

larp (gamingwithhomie/larp `a8ad2c1`, `pipeline/make.rs`) makes its listed pipelines on
three quarters of the logical processors in one process at below-normal priority; its notes
give 83,579 pipelines in 253 s on 32 threads (about 330 a second) on an empty cache, its own
translation included. Its v1.1.1 "faster prewarm" also stopped making a quad-mask variant of
every pipeline that draws to a target set some variant used (6a288ae); the runner already makes
only the masked variants an earlier run drew with (`DARNER_MASKED_EARLY`).

Patch 69 (`runner-69-warm-on-threads.patch`) makes the build step larp's way: one process,
9 threads on the 9600X (`DARNER_PRELOAD_JOBS` sets another count), the book read once and
each shader's translation loaded once; patch 67 already reads and hashes a shared shader once
per walk. The set made is unchanged. Only a Windows `cargo check` and `clippy` of `darner` and
`darner-gpu` with their tests could be run in the cloud session (both clean); the tests in
`apps/darner/src/warm/threads.rs` need a Windows run:
`cargo test -p darner warm::threads`. Measure: pipelines a second in the `N of M, T s` lines of
`darner\logs\warm-up.json.log` on a cold cache, against the 9 a second above.

Patch 74 (`runner-74-warm-up-larp-steps.patch`, same day, after the owner reported the warm-up still
slow) changes the other steps: no reading of every title file to translate every shader first
when a pipeline book exists (larp translates on its pipeline threads; here naming and making
do it on three quarters of the logical processors), stamps for files a precompile finished,
the library step on three quarters of the processors with slow pipelines first, and the done
mark by translator, card and driver instead of omega.exe's bytes, so a new build does not run
the whole preload again at its first start. Not measured yet: compare the time from Prepare
shaders to "done" and each step's time in `warm-up.json.log` with the 5 December run.


## Eight opt-in switches, Series X RT, 6 December 2026 morning

Build e1d51ba1 (patches 01-83 and 90, diagnostics), the owner's RTX 5060 Ti, save `bench-seed-1205`
standing, Series X native 1080p, DLAA, hardware RT, frame generation off, 8 minutes a run. Median
FPS / median ms / p99 ms (1 % low) / private MB at minutes 1 and 8 / VRAM MB / shared GPU MB:

| Run | Result |
| --- | --- |
| A1 baseline | 8.1 / 123.7 / 263 (3.8) / 23,526 → 24,263 / 10,599 / 1,469 (slow mode) |
| A2 baseline | 23.8 / 42.1 / 69.6 (14.4) / 23,902 → 23,806 / 9,855 / 1,709 |
| B1, B2 `DARNER_OMEGA_WATCH_BATCH=1` | 22.8 and 23.3 FPS, 1 % low 13.3 and 13.8 |
| C1, C2 `DARNER_OMEGA_WINDOW_REUSE=1` | 12.2 (slow mode) and 23.7 FPS |
| D1, D2 `DARNER_OMEGA_RECLAIM_IDLE_COMMANDS`, `_COMPACT_LIST_UPLOADS`, `_TRIM_CLEAN_STAGING` | 23.3 and 15.8 (slow mode) FPS |
| E1 `DARNER_THIN_THREADS=9` | 23.5 FPS, 1 % low 13.8 |
| F1 `DARNER_PAGE_BUFFERS=0` | 23.8 FPS, 1 % low 13.8, private 23,645 → 23,658 |
| G1 `DARNER_REFRESH_ADD_SIFT=1` | 12.0 (slow mode) |
| H1 `DARNER_PLACED_REUSE=1` | 24.4 / 41.1 / 72 (13.9) / 23,500 → 23,589 / 9,723 / 1,718; scratch pool 36,762 taken, 2,588 not found (others 2,300-2,800 and 33,000-35,000); 4,097 buffers made in 10.6 s (others 35,000-36,600 in 107-137 s) |

In normal runs every switch but H is within noise of the baseline, and none changes private memory
on this standing view. Patch 86 makes `DARNER_PLACED_REUSE` the default. A slow mode (about 12 FPS,
82 ms, the card 11-13 % busy, "preparing" only 23-35 ms) hit 4 of 13 runs whatever the switch,
one of them a baseline: logs `omega-play-20261206-050549-17864` (slow) and `-052450-13908`
(normal). Normal runs show 18.3 ms a frame waiting for the submission lock.

### Slow mode is a lock convoy in the buffer-view pass (6 December 2026)

A timeline of one slow run (about 12 FPS) showed 8 of the 10 longest list calls each waiting
61.8-69.1 ms on one lock in `HostHeap::mirror_inner < QueueFlusher::mirror_for_pass <
heap_buffer_pass`, on six list threads, and the darner-aside job "beside: the heap's views" waiting
on the same; 46 waits, 1,829 ms in three frames (normal runs: that job 41.8 ms in all). The pass
looks at every sixteenth slot (`DARNER_HEAP_SPREAD`), and slots took their lock by number modulo
512, so all its threads shared 32 locks and any slot whose making waited stopped them all.
Patch 87 picks the lock by a Fibonacci hash: a 256-slot chunk of the pass meets 256 locks, and
neighbours still never share one. Results to come from the PC.

PC bench with patch 87 (7 runs, Series X 1080p DLAA, RT on): medians 23.6, 22.1, 24.3, 23.3, 10.7
(slow), 23.6 and 23.2 FPS; RAM 23.5-24.2 GB at minute 1, 24.2-24.8 GB at minute 8. The slow run's
timeline (tl87-5): 53 waits, 1,937 ms, on one slot lock, from table binds (23), the buffer-view
pass (21), title CopyDescriptorsSimple (6) and others; runner threads held it about 0.02 ms each,
title job threads 16-209 ms with gaps where the woken thread was not yet running. Patch 88 raises
a holder to a waiter's priority (`DARNER_MADE_BOOST`).


## larp at 5b171e5 and larp-amd at a02f916 (6 December 2026)

Since `a8ad2c1`, larp (gamingwithhomie/larp, GPL-3) has 44 new commits and larp-amd
(iceboerg00/larp-amd) a handful of AMD-only ones. Most of larp's new GPU fixes are ports from
Darner that the runner already has: the placed-view padding clearing (larp `a3e5531`, `d569e10`;
here `normal_placed`, which also keeps a Texture1DArray view's `ResourceMinLODClamp`), the
ownerless placed-view cap (`97bf394`; here `DARNER_OWNERLESS_VIEWS`), the instruction-cache
flushes for generated thunks (`d4b1417`, `3112ac5`), and the water mosaic fix. Ported:

- Patch 91 (larp `c048b3a`, issue #335): six one-time LUT passes (environment BRDF, area light,
  hair phase) are made at creation with the other scene inputs. A dropped draw of one leaves its
  table zeroed for the run: black skin, crushed dark interiors.
- Patch 92 (larp `eab4d21`): a null unordered buffer view is raw where the title's view is raw
  or structured, not always typed (`DARNER_OMEGA_RAW_NULLS=0` for the old way).
- Patch 93 (as larp `5b29228`): `DARNER_SWEEP_AHEAD` on by default. With the relay on, the
  sweep settled every flight every 1.5 s while the card's memory was near its budget; upstream's
  notes measured those frames at 107-110 ms against about 42. **Removed the same day:** the first
  PC bench with 91-94 averaged 13,974 MB of VRAM (peak 14,353) over a budget Windows cut to
  13,784 MB, against 11.2 GB with patch 87, ran in slow mode (median 14 FPS) and the title quit
  by itself after about 210 s (exit 0). From the source the sweep ahead should only delay frees by
  the bury lag (`retire` drops once the submissions that may name an object finish), and 91, 92
  and 94 allocate nothing of note, but 93 is the one change of the set that touches when card
  memory is let go, so it is back to upstream's default (off). `DARNER_SWEEP_AHEAD=1` in
  `darner-settings.txt` still turns it on, for an A/B: VRAM at minutes 1 and 8 and frames over
  100 ms, with and without it, same build.

Checked and not ported: larp's descriptor locking is no better than the runner's. Its slot
makes take one of 64 mutexes by `index & 63` and hold it through the make, where the runner has
512 spread by a hash (patch 87), a lock-free quick path for unchanged slots, and patch 88's
priority boost. Its `f63a6f5` (sleep 1 ms after 32 spins) bounds a seqlock reader of its own
records, which the runner does not have. larp's targeted RT UAV barriers apply to its own BLAS
code. `LARP_MEMORY_ORPHANS` (opt-in, `4778214`), the adapter choice for hybrid laptops, the XMA
audio lock split and the display fixes do not touch the owner's setup or have no runner equivalent
to graft onto. larp-amd's changes (heap indices read as one value, live-quad test, mesh counts)
are for RDNA cards.

**To check (PC, game closed):** build, then the usual bench save: FPS, 1 % low and the number of
frames over 100 ms against the last patch-88 runs. Look for dark skin or very dark interiors right after loading;
with patch 91 the six LUT pipelines should be ready before their one frame. The windows tests are
`cargo test -p darner-gpu -- head_blend_shape_map_is_made a_null_unordered_buffer_view` (only a Windows `cargo check`
and `clippy` ran in the cloud; both clean).

## Hardware RT BLAS path: less work per build (patch 94, 6 December 2026)

Patch 94 (`runner-94-rt-blas-less-work.patch`) trims the per-build work of the hardware RT BLAS
path with no change to what is built or drawn. BLAS size queries are cached by their CPU-side
inputs, the same way patch 48 caches TLAS sizes (`DARNER_OMEGA_BLAS_PREBUILD_CACHE=0` asks the
driver every time). The log line "hardware RT: BLAS size cache" gives hits and misses. A wave's
size answers now end with one barrier call instead of one per answer
(`DARNER_OMEGA_RT_SIZE_BARRIERS=0` for the old way). The wave hazard test uses hash sets instead
of walking the wave for every request. Only a Windows `cargo check`, `check --tests` and `clippy`
ran in the cloud, all clean.

**To check (PC, game closed):** the bench save with Series X and RT on: FPS, 1 % low, and the
"BLAS prep" ms in the hardware RT report line, against the last runs. Test:
`cargo test -p darner-gpu -- blas_size_keys_ignore_addresses_only`.

### Time from launch to the world, 6 December 2026

Warm runs P95-1 and the 13:27 run (RTX 5060 Ti, Ryzen 5 9600X, Series X, RT on): 7-10 s to the
first frame (about 2 s starting the runner, 2.1 s with the title window held while NVIDIA's
libraries load, 2.3 s more to the pipeline library and the first present), then about 40 s of
start screens and loading screens, world after 40-57 s (`world after` in bench summaries).

- Shader cache hits: 5,507 hits, no misses, still logged 118 s of CPU in `shader translated`
  (median 12 ms). Each hit decoded the console programs again for a few answers.
  `runner-101-shader-cache-hits-keep-program-info.patch` keeps those answers in a side entry of
  the cache; the translated shaders' own entries and keys are unchanged (nothing is translated
  again). A line every 1,000 hits (`shader cache hits: ...`) splits the remaining hit time.
- Loading screens ran at 600-900 frames a second with the unlimited frame rate, at normal
  priority, while the CPU was about 70% busy loading. `DARNER_START_THIRTIETH=1`
  (`runner-100-start-ticks-at-thirty-until-world.patch`, off by default) ticks everything before
  the world's first frame at the title's own 30 a second; the world is not touched. Needs an A/B
  of `world after` before it is turned on.

### List threads and the line's priority (6 December 2026)

Timeline tl95-2 (normal mode, 19.4 FPS): the card ran 23.2 ms a frame in 12 submissions and stood
12.0 ms, 8.1 of them for threads woken but not yet running. The eight list threads ran 26-32 ms of
each ~35 ms frame, the submitting thread 32 ms, and it waited 10 ms a frame for the preludes'
thread (which ran 2.2 ms), all at the same raised priority. Four-minute runs by list threads:
8 18.4 FPS (1 % low 2.7, p99 366 ms), 7 19.1 (7.6, 132 ms), 6 18.9 (7.0, 143 ms). Patch 104 makes
seven the default on a 12-thread processor; patch 105 puts the submitting, preludes' and relay
threads at highest priority (`DARNER_CRITICAL_HIGHEST`). Benches to come.


## larp-amd v2026.12.06-amd-4.3-test1 against the runner, for NVIDIA (6 December 2026 afternoon)

iceboerg00/larp-amd (GPL-3, on gamingwithhomie/larp v1.0.10, the old runner lineage, same title
build b99f876b) was read for vendor-neutral CPU, submission and stability wins. Nothing was ported:
what is small is already in the runner, and what differs is a different memory design.

**Its device-removed fixes.** The latest release's crash fixes are mostly for RDNA 2 shaders
(`heap_first_lane`, `NonUniformResourceIndex`, the live-quad test). Its two vendor-neutral ones
are already in the runner: `22dd01b` keeps a second descriptor heap's stride table alive until the
list has run (here `State::heap_buffers` keys its `list.keep` by the table's GPU address, so each
heap's table is kept), and `e670613` runs unfilled indirect records (all ones) empty and caps
DispatchMesh at 65,535 groups (here `indirect.rs` `MOST_DRAW = 1 << 23` and `direct_mesh_grid`).
For NVIDIA, larp's and Darner's own notes name the driver's shader heap (driver setting
`0x001ABC0F`, 512 MiB by default) as the cause of `0x887A0005` with no page fault and empty
breadcrumbs once ray tracing has made about 2,100-2,700 pipelines; a 1-2 GiB profile stopped it
on five PCs. The runner already has the tool (`darner nv-profile`, `--mb 2048` as administrator,
`apps/darner/src/nvprofile.rs`); the launcher does not offer it.

**Small commits.** larp PR 27 (an index of storage destinations) has no counterpart to graft onto:
the runner's DirectStorage has no pager asking about in-flight destinations. PRs 28 and 29, the
debug memory lines (`550d0bd`) and `c048b3a` are ported or covered (patches 79, 91 and the
earlier larp pass above). larp's `LARP_PIPELINE_WAIT_MS` matches the runner's pipeline wait.

**Where larp really differs: title-aware memory.** larp detours the title's own buffer and
streaming code and so never copies most title memory to the card through the write watch:

- `pager.rs`: replaces the title's streaming pager (two windows, page mapping on a copy queue)
  with one write-watched arena; nothing is mapped or unmapped.
- `pieces.rs` (+ `apps/larp/src/pieces.rs`): replaces `gbuf_create_resource`; a streamed
  buffer's GPU address (+0x38) becomes a piece of a large card buffer, and thirteen title loads
  of +0x18 are rewritten to read +0x38. Streamed geometry lives on the card, no host copy.
- `finals.rs` with `streamed.rs` and `wcheap.rs`: ranges the title's calls say are final
  (streamed chunks from placement to release; write-combined heap buffers from `tex_unlock` to
  the next `gbuf_ring_lock_write`/`tex_lock`, creation with data, or `gbuf_release_parts`) are
  copied once per generation and never asked about or copied again.

The runner has only the graphics-heap part of this (`heap_events`/`heapfeed`, `DARNER_HEAP_HOOKS`,
18.0 against 21.1 FPS on 5 December). larp reported 22.4 FPS with RT at 11 GB RAM; the runner
is at 19-24 FPS with 23-25 GB private, so the gain to expect is RAM (about 5 GB of host
copies) and the card-copy and write-watch time (13 + 5 ms a frame on the submitting thread),
not the list translation that limits FPS now (thin lists, 26-32 ms per list thread). A port is
several days of work across darner-game (hook tables), apps/darner (detours) and darner-gpu
(shadow refresh and watch), and needs the A/B on the PC at every step.

larp translates list calls inside the title's calls (its `list.rs`); the runner's thin lists
(patch 51, 104) already do better there. Its host queues are the same two-queue design.

### Series X 1080p DXR follow-up (6 December)

The late gameplay windows in the V403-era captured run with DLAA, ray
reconstruction and frame generation off took 46–56 ms per base frame
(about 18–22 FPS), with p95 at 54–89 ms. The card meter put the GPU at
88–97% busy during those windows. Submission preparation took 26–30 ms,
including about 6 ms in list refreshes and 4–6 ms in write tracking.
Patch 111 stops handing another reference to the unchanged BLAS remap snapshot
to the retirement queue each time a reused TLAS holds that same snapshot.
The GPU still receives the same remap table and geometry. Runtime impact
needs a matched Series X gameplay comparison.

### Launcher and runner build verification (6 December)

V419 built the Windows release as `omega.exe`, and `omega --version` reported
the installed revision. The release timings were 16.6 s for HLE, 42.7 s for
the GPU crate and 201.3 s for the final executable compilation and link.
The build took 4m04s overall. The launcher and runner were both installed.
A repeat runner check validated the installed SHA-256 and current revision
with Cargo off PATH. A synthetic launcher-only update also skipped the runner.
Force update, an old receipt, a changed binary and a local runner patch all
reached the build path. Changing just the label and F1 footer in a warm
Cargo check reused both the GPU and HLE crates.

### Runner checkout restoration (14 December)

`Build-OmegaRunner.ps1 -BuildOnly` failed after applying the patch stack because
its cleanup restored an unset `GIT_INDEX_FILE` as an empty environment variable.
Git treats that value as an invalid alternate index path. Cleanup now removes
Git variables that were originally absent. A fresh workspace scratch build
applied patches 1–333 and finished the Windows x64 release build (`Omega V650`,
revision `4fe0d79`). The installed runner and the running game were left alone.
This confirms the managed checkout and compile path; it is not a gameplay or
performance comparison.

### SmoothLarp comparison (6 December)

SmoothLarp's v1.0.11 release fixes a swap chain that was sized to a 4K HUD
even in a 1080p window and changes generated-frame scheduling for its own
presenter. V419 already created a 1920×1080 swap chain in the reported
Series X session. Omega's NVIDIA path uses Streamline's swap-chain proxy,
so its presentation path needs a separate comparison with the same base
and displayed frame rates recorded.
[SmoothLarp release](https://github.com/a76374915-coder/smoothlarp/releases/tag/v1.0.11-zyanth)

Patch 113 adapts vanya890's mip-layout optimization by moving the layout
that Omega owns into staging and borrowing the layout in the texture census.
Both paths keep the same mip levels, footprints, offsets and pixel formats.
[SmoothLarp source change](https://github.com/a76374915-coder/smoothlarp/commit/8c3374745e1507872bf98b97a6d6781cca19cd34)

### V430 Series X heap waits and whole-frame flashes

The Series X 1080p DXR play log from 22:57 on 6 December records a
five-second interval with 689 ms of heap waits across 39 submissions
and a longest wait of 32 ms. It averaged 18.5 base FPS (54.0 ms per
frame), with 15.8 ms of preparation, 5.5 ms of copy-back and zero
dropped draws. Other intervals were slower. These are gameplay
readings with 6× frame generation, reported at base frame rate.

Patch 122 skips wait dependencies on unrelated heaps. It still waits for
each producing heap pass and gives the ready refreshes to the next
submission before processing its command lists. The Windows runner
compile check and all ten scheduling unit tests passed offline. The
change in gameplay and the effect on flicker are pending a matched run.

The two whole-frame dips in the same log preserve the silhouettes,
painted ground lines and shadows. For stable pixels with normal-frame
luma above 64, the affected frame's median is about 39% of normal
across most brightness bands. No gray-target warning appeared around
either dip, and neither strip has a pipeline-count report.

Patch 123 reuses the heap pass's temporary range table. The V430 log
records about 4,200 merged ranges per pass in the above interval.
The table is emptied each time so it retains storage without extending
the lifetime of GPU buffers. The Windows test targets compile with the
change. A matched play log is needed to measure whether it saves time.

### V436 loading cutscene, 7 December

Two runs that opened the existing save used Series X native 1080p, DLAA,
Ray Reconstruction, hardware RT and the user's 6× frame-generation
setting. Before the gameplay view, the cutscene sustained roughly
2–2.6 base FPS with about 5,500–7,100 draws per frame and no pending
pipelines in the sampled intervals. The diagnostic run at 00:59:01
averaged 410.5 ms, with 38.9 ms of reported GPU activity and 0.9 ms in
the present call. The thin-list workers spent 1,073 ms combined across
200 lists per frame. This is wall time across overlapping threads,
including time they waited.

The same run recorded 740 ms waiting for heap refresh passes in five
seconds, with a 133 ms longest wait. Patch 124 releases the registry lock
before each scan. The final release of the heap still waits for anyone
scanning it, so the title cannot recycle placed descriptor memory during
the scan. Other heaps can be registered and released in parallel. A Windows
unit test verified that a final release waits for the scan and invalidates an
older snapshot. The log also shows gaps with an empty submission queue and a
mix of queue blockers, so a further matched run
is necessary to attribute any frame-rate change. Foliage and cutscene
visibility need the same check.

Gameplay in the first V436 run included 9.7–10.9 base FPS during the
first heavy stretch, 16–19.6 in a lighter stretch and about 15 at around
8,000 draws. The earlier 23–25 base FPS results in these notes include
different routes or tests with frame generation disabled. Compare the
same save and route with the user's normal settings before drawing a
build-to-build conclusion.

### V443 first launch and the OUT meter, 7 December 2026

The V440 evening run restarted during a 2.1 FPS cutscene. V443 completed
the first-run check at 2.0 FPS, wrote the warmed marker and continued to
gameplay without restarting. The cinematic still averaged 1.9–2.2 base
FPS. Early gameplay averaged 3.3–3.4 FPS in two samples, with zero dropped
draws. These samples do not show a gameplay speedup.

## Hardware RT on V448: where the cost is, and fast-trace structures (patch 135, 8 December 2026)

The owner's V448 play logs, gameplay intervals only (over 1,500 draws a frame), quartiles:

| Run | FPS (25/50/75 %) | Card busy at the median | Submitting thread | Thin lists (all threads) |
| --- | --- | ---: | ---: | ---: |
| Series X, hardware RT, DLSS Quality + RR (`omega-play-20261208-083331`) | 11.8 / 18.4 / 20.0 | 92 % | 32.4 ms | 201 ms |
| Series X, RT off, DLSS Quality (`omega-play-20261207-234822`) | 18.1 / 22.5 / 26.9 | 94 % | 30.3 ms | 162 ms |

The card is 89-95 % busy with ray tracing on and off, so the roughly 10 ms that RT adds to a
frame (54 against 44 ms at the medians) is card work: the traced passes (5.4 lifted ray-query
dispatches a frame) and the structure builds. The CPU side of RT is small by comparison: BLAS
preparation 24 ms a second and TLAS preparation 13 ms a second over all threads (about 1.3 and
0.7 ms a frame), and 0.25 ms to make each BLAS buffer. Per frame the card builds about 3 TLASes
of about 5,100 instances, 3 BLASes, 17 BLAS refits and 0.4 rehydrates.

larpcity/larp's ray tracing is a different design (it hooks `XboxBvhBuilder.dll` and makes the
title's own structure memory host buffers, so the title's allocator, budget and frees decide;
larp reports 144-229 MB of structures where the runner keeps about 1.4 GB). Its recent RT
commits (sorted instance-table cursor `d30dae3`, RwLock map reads `da4376e`, live holds without
clones `33d3e0e`) change code the runner does not have. `3782be1` fixes VIctory's approximate
wave32 translation of nine compute programs; the runner folds those programs exactly on NVIDIA.
`7e0a7f0` (`RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES` in every translated ray query) changes the
translation of the ray-traced shaders and needs the runner never to build procedural geometry;
patch 135 counts procedural geometries first.

Patch 135 (`runner-135-rt-fast-trace-structures.patch`, `DARNER_OMEGA_RT_FAST_TRACE`, on unless
`0`): the runner always builds a TLAS anew, but it passed the title's flags, ALLOW_UPDATE (a
layout for updates it never asks for) and PREFER_FAST_BUILD where the title asked for it. Now a
TLAS is built with PREFER_FAST_TRACE only, and a BLAS that is never refitted (no ALLOW_UPDATE,
no PERFORM_UPDATE) takes PREFER_FAST_TRACE in place of PREFER_FAST_BUILD. Refittable BLASes keep
the title's flags, since a refit needs its source's flags. The instances, triangles and their
flags are unchanged, so the picture is too; only the driver's layout changes, and sizes come
from the host's own prebuild of the flags it builds with. A new 5-second line, "hardware RT
build flags since the start", says what the title asked for and how many builds were changed.

**To check (The owner):** Series X, hardware RT, your usual settings, the same place as a recent
run: base FPS against the V448 table row (18.5 median). Read the "hardware RT build flags" line:
if "builds given fast trace instead" stays 0, the title already asked for fast tracing and the
patch changes nothing. For an A/B, `DARNER_OMEGA_RT_FAST_TRACE=0` in `darner-settings.txt`.

## larpcity/larp for FPS, and sampling the slow stretches (8 December 2026)

larpcity/larp (GPL-3, the old runner lineage) was read at `9b3d8db` for speedups to port.
Most of its 7-8 December performance commits change its own structures, which the runner
does not share (`slotfree.rs`, `finals.rs`, its present path), or are already in the
runner (mimalloc as the global allocator, `copystat.rs`/`lib.rs`). Not ported, with the
reason:

- `54bf91a` (skip repeated viewport, scissor, blend, stencil and depth-bounds calls): the
  runner's own passes (`mesh_rest`, `pagebuf`, `indirect`, the HUD and frame-generation
  helpers) set viewports and topology on title lists directly, so a remembered value can be
  stale and a skipped call would draw with the wrong viewport. Each call is well under a
  microsecond; the saving does not justify the risk to the picture.
- `d964563` (leave empty title lists out of `ExecuteCommandLists`) and `0402057` (signal
  the copy fence earlier): sending all lists costs 2.1 ms a frame in the owner's V448 log, and
  the earlier signal changes no card timing in the runner's queue order.
- `dc8fb7b` (faster shader translation): translation is done ahead in the preload, so it
  shortens the preload, not the frame. The runner's translator is a different program.

**Patch 146** (`runner-146-residency-priority-on.patch`) is larp `6308c71`'s idea with the
runner's own code: `DARNER_RESIDENCY_PRIORITY` (render targets, depth and memory shaders
write get a high residency priority, so Windows moves plain textures to the PC's memory
first) is on unless `=0`. Upstream measured 3.4 against 14.9 FPS on an 8 GB card past its
budget and kept it opt-in only for 16 GB-RAM laptops. In the owner's V448 logs Windows cuts the
card's budget from 15,282 to about 14,400 MB in the slow stretches and 1.5-4.8 GB of the
card's memory is in the PC's. It changes no picture, only what is paged first.

**Patch 147** (`runner-147-sampler-in-release.patch`): the slow mode (thin-list calls at
10-35 µs instead of 3, current-issues.md) needs stacks of the played build. Upstream's
sampling profiler (`darner-loader/src/sampler.rs`, `DARNER_PROFILE=1`) was diagnostics-only;
it now starts in release builds too when asked, and the build puts `omega.pdb` beside the
installed `omega.exe` so it names our functions. Off by default: nothing runs without the
switch. With `DARNER_PROFILE=1` (optionally `DARNER_PROFILE_HZ=250`) in
`darner-settings.txt`, it writes `profile-top.txt` and `profile-<group>.folded` for
`darner-submit`, `darner-list` and `darner-relay` beside the play log every 20 s and at exit.

## The submitting thread in a live profile, patches 176-177 (8 December 2026)

The owner's first sampled play (V464, `DARNER_PROFILE=1`, 21:11, Series X 1080p, RT on, DLSS-FG 6x)
gave the submitting thread's samples as: about 31 % inside NVIDIA's frame-generation present
(Streamline's `sl.dlss_g`, which we cannot change), 20 % in the heap twin's sync
(`heap_twin::sync`: 13 % in `GetWriteWatch` over the twinned heap, 7 % waiting for the ahead
thread's lock), 13 % waiting for the heaps' records, 12 % our own kernel submits, waits and
signals, and about 3 % the panel (GDI text) and present bookkeeping. The seven list threads
were 97 % idle. Steady play in the 16:26 V456 log: 60 ms a frame at the median, 32 of them
preparing (copies 9, textures 8, copying back 9); the card 87 % busy by our count.

**Patch 176** (`runner-176-twin-sync-not-for-own-present.patch`, `DARNER_OMEGA_TWIN_OWN_SKIP`,
on unless `=0`): every present's own submission (`Host::execute_own`, the present's copy and
our panel) has a twin stamp of 0, so it was never covered and asked the write watch over the
whole 178 MB heap, after waiting for the ahead thread. That list reads none of the title's
buffers placed in the twin (it copies finished planes, which are textures), so the sync is left
out for it; the next submission of title lists syncs as before (`OURS` is left set). The twin
line counts the syncs left out this way. Risk if wrong: a wrong picture in our own overlay,
not in the game's lists.

**Patch 177** (`runner-177-panel-text-widths-kept.patch`, `DARNER_OMEGA_TEXT_WIDTHS`, on unless
`=0`): `Canvas::text_width` made, picked and deleted a GDI font for every measure, and the
panel measures each row on every present. Widths are kept by face and text (at most 4096,
then cleared). A width depends only on the face and the text, so nothing drawn changes.

larp ideas from the coordinator's list, checked again: 54bf91a, d964563, 0402057 and dc8fb7b
were already rejected (section above). 81f6c0e (indirect clamp atomics): our clamp shader
already reduces in group memory and does one atomic a group, and the log shows 0 indirect mesh
dispatches a frame, so nothing to win. 45ea36c (small GPU-owned host copies in shared heaps):
not seen in the profile's hot frames; left for a profile that shows `CreateCommittedResource`
on the title's threads.

## Patch 210: BLAS compaction (10 December, V483 base + patches 200 and 210, diag build)

Bench on the owner's saves, Series X 1080p, hardware RT, DLSS Quality, frame generation 6x, 4 minutes
after a 30 s warm-up each, `DARNER_OMEGA_BLAS_COMPACT=0` against on:

| Run | Median fps | 1 % low | p99 ms | Pauses/min | Hitches/min | BLAS live | Shared (ours) | VRAM mean |
|---|---|---|---|---|---|---|---|---|
| off | 18.8 | 8.7 | 115.5 | 3.8 | 20.5 | 672 MB (5,000) | 2,043 MB | 12,240 MB |
| on | 19.9 | 9.4 | 106.5 | 0.8 | 21.8 | 607 MB (6,532) | 943 MB | 12,639 MB |

With it on, 1,044 BLASes were compacted from 876 MB to 343 MB (322 gave too little back, 108 were built
into again first). A-B-A flicker 0.5 against 2.5 a minute, inside the 0-8 range of earlier runs. No device
removal. The card held more textures (tex-block-used 2,117 -> 2,154 MB) and fewer went to the PC's memory.

## Patch 211: smaller parked texture blocks (10 December, diag build with patches 200, 210, 211)

A 4-minute bench never fills the card, so the card's texture target was forced to 7 GB
(`DARNER_TEX_PARK_CARD_MB=7000`) to make textures park; `DARNER_OMEGA_PARK_SMALL_BLOCKS=0` against on:

| Run | Median fps | 1 % low | p99 ms | Parked textures | Parked blocks | Free in them |
|---|---|---|---|---|---|---|
| 64 MiB blocks | 19.2 | 9.9 | 101.0 | 9,461 (390 MB) | 9 (576 MB) | 182 MB |
| 16 MiB blocks | 20.7 | 10.5 | 94.8 | 7,422 (170 MB) | 11 (176 MB) | 4-8 MB |

No device removal. A-B-A flicker 3.8 and 12 a minute; an earlier pair of the same build with
nothing parked gave 17 and 3, so flicker counts in 4-minute runs vary too much to read from.
Base runs of the same diag build (patch 210 on, nothing forced): 20.3 and 20.6 fps.


## Tried and dropped: page buffer heaps in PC memory (10 December)

Page buffers mode 3 holds title windows in 64 MiB heaps in PC memory. In 4-minute drives downtown the heaps
end at 960-1472 MB while the tiles in use are 330-570 MB. Two ideas were benched (diag build, patches through 211,
two runs each way) and neither went in:

| Idea | Switch tried | Result |
|---|---|---|
| 16 MiB heaps instead of 64 MiB | `DARNER_OMEGA_PAGE_HEAP_SMALL` | Heaps 992 / 1264 MB against 1216 / 1280 MB. No real change: the heaps keep the peak reached while the city loads (up to 916 MB of tiles), and the tiles that stay are spread over all of them, so smaller heaps do not drain either. |
| Give back tiles the title freed and left untouched for 10 s | `DARNER_OMEGA_PAGE_FREED_RELEASE` | Only 20-60 MB is ever held this way: the title writes freed memory again within seconds (0.7-2.4 GB of freed tiles were written again first). 61-91 MB let go per run, heaps unchanged. |

FPS, 1% lows and pauses were the same within noise. Getting the load peak back would need tiles moved between
heaps (copy, remap, retire), which is worth about 430 MB late in a 2.5-hour session where the tiles fill the heaps
to about 90 %. Not done: too little for the risk. The freed-tile code is kept on the local branch
`try-freed-release` of the `gpu-work` worktree.

## Patch 200 and the sampling profiler, bench of 10 December 2026 morning

Diagnostics build of Main at patch 200, the owner's save and settings (Series X, hardware RT,
DLSS Quality, 6x frame generation), standing, 240 s after 30 s of warm-up, one run each:

| Run | Median FPS | p99 ms (1 % low) | Hitches a minute |
| --- | ---: | ---: | ---: |
| base1 (patch 200 on) | 20.2 | 96.1 (10.4) | 10.8 |
| `DARNER_OMEGA_BLAS_TABLE_BASE=0` | 20.6 | 102.6 (9.7) | 20.5 |
| base2 (patch 200 on) | 20.6 | 100.0 (10.0) | 17.8 |
| `DARNER_PROFILE=0` | 21.8 | 96.2 (10.4) | 26.5 |

Patch 200 makes no difference in a 4-minute run: the evicted BLAS set it keeps apart is small
early on and grows with play time (135,000 after 2.5 h in the owner's 9 December session). The
sampling profiler, which the owner's settings had on, costs about 6 % (21.8 against 20.6 FPS).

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
