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
