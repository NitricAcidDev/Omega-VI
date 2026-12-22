# Stabilizing matte and glossy reflections

## Reproduction scenes

The reported TV has fine grain across its front glass. The elevator's dark
panels show grain around the reflected character and along the door seam.
Use both scenes. The TV's displayed picture may move even with a still camera,
so use the elevator as the primary stationary reference. Preserve the soft
reflected silhouette and the material's roughness.

## Isolate the artifact

1. Start with the warmed NVIDIA Series S 1080p profile with ray tracing off
   for the screen-space baseline. Repeat on the reported graphics profile
   with ray tracing and Ray Reconstruction settings recorded. Keep the exact
   save, exposure, camera path, render and output resolutions and cache state
   matched within each comparison. Keep frame generation off so each captured
   frame was rendered by the game.
2. Capture short base-frame sequences with the elevator camera and character
   still, then with only the character moving, then with a slow pan across
   the seam and a return to the same view. Repeat at a shallow viewing angle.
   Capture the TV from the same two angles and compare stationary regions of
   the glass with the changing picture.
3. Compare the title reflection resolve with and without Ray Reconstruction
   while keeping each reflection option fixed. Compare the existing
   `OMEGA_RT_DENOISE_HISTORY` modes in a separate run. Log when reflection
   guides are produced, consumed and rejected, which reconstruction mode ran,
   when history reset, and whether a draw or dispatch was dropped. Use the
   pre-reconstruction reflection output to locate the first noisy stage.
   Compare pre-composite TV content with its reflection when that capture
   is available.

## Fix the first failing stage

- **Stationary grain:** verify stable per-frame roughness, specular color,
  normal decoding, depth and resource dimensions in the reflection pass.
  Check that the same valid history is reused on steady frames. A repeating
  reset or invalid guide is a fix to guide selection or resource lifetime.
  Tune history weights only if inputs and history are valid and the raw
  resolve still flickers. Keep tuning limited to the affected reflection
  path and preserve the original option.
- **Camera movement and grazing angles:** check that the matrices, motion
  vectors, projection scale and jitter describe the same rendered frame.
  Review the local patch 158 candidate before duplicating it. It checks the
  lens and camera frame for Ray Reconstruction. The current guide setup can
  supply a specular-motion texture when its resource is mapped. Check whether
  that guide is populated in each scene and whether it contains reflection
  motion. Verify the effective inputs at dispatch,
  including the matching reset after a cut. Check reflected-object motion
  separately from motion of the surface receiving the reflection.
- **Disocclusion and moving reflected objects:** if a wall seam or character
  edge smears, inspect history rejection using depth, surface normals and
  available reflection hit information. Reject invalid history at the
  revealed pixels. Keep the history of stable pixels on the same panel.
  Avoid a blanket increase in history length, which can trade grain for
  longer trails.

## Moving and shallow-angle reflections · 21 December 2026

The report still applies during a pan and at shallow angles. The title's
reflection resolve and Ray Reconstruction need separate checks. Omega FPS
normally uses the title's resolve with DLSS SR, so an RR guide fix would
affect only the RR comparison.

| Lead | What the runner does today | Next experiment |
| --- | --- | --- |
| Reflected motion and guide age | The built-in map in `rr.rs` supplies no `specmv` slot. G-buffer, camera and hit distance can each be recent by up to four presents without coming from the same producer frame. Patch 158 is local and changes projection axes only. | Record producer and consumer frame IDs, resolution, jitter, selected motion guide and the reset reason. First verify the camera and hit data belong to the same frame and view before using them together. Try a verified reflected-motion texture if the title provides one. Keep a known-good surface-motion path for rough lobes and use the existing fallback when mandatory guides are invalid. |
| Hit-distance edges | `rr/convert.rs` expands the reduced-resolution guide with nearest-neighbor lookup. A coarse sample can be shared by pixels on opposite sides of the elevator seam or a moving silhouette. | Verify depth, normal and hit-distance correspondence first. In the existing pass, try choosing the nearest valid sample from the same surface using depth and normal agreement. Avoid averaging foreground and background hits. Compare raw guidance at four edges before changing the default. |
| Bright TV content | The historical RR capture used the luminance mask. The mask derives history bias from the composite's brightness, so bright content can trigger it even when the reflecting surface is stationary. | Compare `LARP_DLSS_BIAS_MASK=title` and `fallback` separately with RR and sharpening fixed. Verify the logged source. Inspect raw reflection, resolved output and the image before sharpening to find the stage that introduces grain. Keep the existing mask if switching increases trails or worsens the TV picture. |
| History across movement | The current history switch also changes the roughness floor. Both history variants extend tracing to 3× the stock range. | Isolate the range, history ramp and roughness floor. Within the reflection resolve, reject history per pixel at newly visible edges or where motion, depth or reflected-hit data disagree. Preserve history on stable matte areas. With the same sample budget, spend more of the existing work on low-confidence reflective pixels if the shader provides their classification. |

For a control, record an elevator panel with a fixed viewer and moving
subject, then the same panel with a fixed subject and moving viewer. Use the
same seam in a front-on and shallow view. Compare residual grain after
aligning the panel, the width of trails at the seam and the time to settle
after the pan. Keep material roughness and edge detail. Repeat on a clear
mirror and on the TV with its picture moving. Once that isolates the first
bad stage, change one thing in that stage before stacking another filter.

Reflection reprojection can use the apparent motion of a reflected hit and
fall back to motion on the reflective surface where appropriate. A
surface-aware neighborhood can also recover valid samples at disocclusion
edges. These are reference techniques. Their applicability depends on which
motion and hit data Omega can verify.
[AMD reflection reprojection](https://gpuopen.com/manuals/fidelityfx_sdk/techniques/denoiser/#reprojection-pass)
[NVIDIA specular input guidance](https://github.com/NVIDIA-RTX/NRD/blob/master/README.md#non-noisy-inputs)

## Sandbox material comparison

Reload the Bison Chrome and Carbonizzare Red Gloss presets in a copied
Sandbox profile with Kerosene. Park the cars together by the bicycle
shop. Start broadside and end at the shallow front angle. Hold at both
endpoints. The first set of captures shows finer mirror detail at rest
on the chrome and broader reflected edges during the pan. Preserve the
softer red clearcoat response as a control for excessive sharpening.
Any frame with whole-scene motion blur is unsuitable for judging
reflection-specific blur in isolation.

Keep Omega Quality, native 1080p and frame generation off. With the
same parked cars, do a Ray Reconstruction on/off comparison first to
locate the problem relative to the title denoiser. Record more frequent
frames for the visual check and keep capture disabled for FPS runs.
Verify the active denoiser in the logs. A change to RR guide age or
history is a separate test.

The live RR off/on/off check used the Bison Chrome, a purple car and a red
van. It found similar stationary structure across the six-second reversal
and motion softness in both pans. The title's spatial filters and history
are active by default regardless of RR. Keep RR fixed for the next test.
Compare `OMEGA_RT_DENOISE_HISTORY=0` and `=1` with `OMEGA_RT_DENOISE=1` on
both sides (both are off by default since 22 December). This
switch also changes the roughness floor, so isolate history from roughness
before attributing an improvement to either. Use a daytime scene with
time held fixed and capture the same pan at the same speed.
[Live comparison](performance.md#live-ray-reconstruction-comparison--21-december-2026)

## Console motion reference

The owner's 8.8-second console reference shows a black pickup beside fuel
pumps. Around 1–2 seconds, the highlight travels across the hood and
windshield as the viewpoint shifts. The hood and windshield boundaries
remain defined. Around 6–8 seconds, the roof and bed remain stable as the
view rotates farther around the truck. The separate red-truck still
identifies the narrow curved chrome strip as another test surface.
Preserve the finish and the fine reflected detail while removing temporal
blur, trails and grain.

The latest runner checks used a roadside checkpoint and did not reproduce
the fuel-pump composition. Title-only bias reported no usable mask in that
checkpoint. It provided no evidence that removing the luminance fallback
improves a matched moving reflection. Use a copied save beside a stationary
reflective vehicle or the indoor glass and capture both a shallow pan and
a stationary hold. Compare the reflected feature after aligning the
vehicle outline, and independently measure edge contrast and residual
grain. To approach the console output, compare the title's own resolve and
upscaler as a separate reference while keeping the Omega Quality benchmark
and its model settings fixed.

## History and traversal experiments

The scratch patch separates three values that previously changed together.
With overrides unset, Omega Quality still uses ramp 5, the title's
roughness floor and 3× trace distance. The older short-history option
still selects ramp 3 and raises the roughness floor.

| Control | First test |
| --- | --- |
| `OMEGA_RT_DENOISE_RAMP` | Compare 5 and 3. Value 8 leaves the title's ramp in place. |
| `OMEGA_RT_DENOISE_ROUGHNESS` | Set 0 on both sides to keep the title's floor. |
| `OMEGA_RT_DENOISE_TRACE_RANGE` | Set 1 on both sides for the history test. In a separate run, value 0 keeps stock ray distance. |

Hold the in-game time and traffic state, car placements, camera path,
denoiser, and native 1080p output fixed. Keep Frame Generation and Neural
Rendering off. Compare the edge of a reflected pole or sign on the chrome
during the pan and during the following hold. Check settled grain in the
painted surfaces and the elevator before choosing a history value. For the
distance test, check large objects and the skyline in the same reflective
surface to catch a change from a geometry hit to sky fallback. Use footage
for the visual check and repeat timings with capture off.

The opaque and alpha temporal resolves fill 192 cached texels per group
after the full-resolution compatibility fix. The original half-resolution
path needs 64 when it uses the 4 × 4 footprint with a two-texel border.
Check that the live cache footprint is indeed 8 × 8 in both passes before
specializing the fill. Keep the widened path for full-resolution
reflections and verify that the smaller fill preserves every color and
position lookup. Measure the GPU cost of those two dispatches separately.

## Acceptance

Compare temporal variance in the same stationary panel regions, reflection
trail length during a repeatable pan and settling after the pan. Confirm
that the elevator's panel edges and the TV picture retain their detail and
brightness. Recheck clear mirrors, indoor glass, outdoor cars, water and
a cutscene transition. Record base FPS, median and tail frame times, GPU
time and VRAM in [the performance notes](performance.md) when measured.
Keep raw captures outside the repository. Build and test each correction
independently with an `OMEGA_*=0` switch. The screenshots identify where
to look. A frame sequence is needed to measure the flicker and attribute it
to a rendering stage.

## Reflection cost plan

The reported 10 FPS gap is between presets. Omega FPS disables both
reconstruction models and Omega's reflection tuning. Omega Quality
(Experimental) enables the tuning and can restore the model choices.
Ten FPS represents 16.7 ms going from 30 to 20 FPS and 26.7 ms going from
25 to 15 FPS. Measure milliseconds against a fixed baseline.

1. **Measure the presets and isolate the models.** Use the same Series X
   save, native 1920×1080 render and output, hardware RT, DLAA, warm cache
   and frame generation off. Record three runs per variant. Verify the
   actual model states in the logs, then make a separate comparison with
   the same RR preset and NR state in both configurations. Measure the TV
   and elevator, a dense street, and the dock. Use a stationary capture
   and the same camera pan at each location.
2. **Separate trace distance from denoising.** The live RT tuning combines
   a longer history, a roughness-floor change and a 3× trace range.
   Add independent experimental switches for history/roughness and
   range before an A/B. Hold the guides and model fixed. Count
   reflection rays and misses, record traversal and resolve time, and
   check missing geometry and sky fallback at shallow angles. If distant
   traversal is expensive, try a conservative continuation pass for
   unresolved rays. Preserve the full-range hits and reject it if the
   pass adds work in the camera pan or changes the reflection.
3. **Measure the effective GI and water settings.** Medium GI takes
   precedence over the Ultra fallback. The thin-probe tweak only edits
   Ultra and is gated by RT tuning. Compare matching GI rows first.
   Measure full-resolution reflection bandwidth before touching the
   probe spacing. Time the 2048×1024 water target by itself, and measure
   sun-shadow overrides separately. Two SSR samples can already reduce
   work, so record the actual sample count on both sides.
4. **Reduce redundant work before changing image quality.** Check timings
   for repeated guide copies, format conversions and shadow/texture
   transitions around the resolve. Reuse matching views and same-frame
   guides when their writer, resource lifetime and fence prove they're
   valid. Preserve history invalidation on cuts and disocclusions. If
   zero ray coverage can be proven from the same depth/roughness inputs,
   skip empty tiles while keeping the same output and valid history.

Use `LARP_CARD_TIMES=1` and the [existing NR timer](performance.md#saved-native-1080p-gpu-timing-captures)
for pass attribution. Run the final frame-time comparisons with timing
instrumentation off. Report median and 99th-percentile base frame times,
draws and dispatches, GPU time, pipeline drops and VRAM. Keep a change
only if the gain repeats and the TV glass, elevator, dock and moving
reflections match or improve in the same views. The original options
stay available while the improvements are evaluated.
