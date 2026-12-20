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
