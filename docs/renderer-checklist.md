# Renderer checklists

## Series S renderer checklist

Start with the shader cache reset. Work through one unchecked item at a time and keep related changes in separate commits. Check an item off only after it meets the verification condition on the Series S NVIDIA profile. Record the build and test result in docs/performance.md. Keep the item open if the fix is partial, uses a workaround, or has only passed shader compilation.

- [x] **Clean shader preload.** Clear the old runner's generated caches and run the NVIDIA preloader from empty storage. Check the final shader counts, classify every failure and check the first warmed gameplay run.
- [ ] **Wave32 translation.** Classify shader containers by stage and count all unique programs the Series S profile can dispatch. Verify every required shader translates, creates a host pipeline and runs without unexpected drops on NVIDIA.
- [ ] **Stable Wave64 on NVIDIA.** Validate the 64-lane programs translated for NVIDIA 32-lane hardware, including shared-memory initialization, cross-wave synchronization and repeated scene transitions. Check waves, spray and underwater rendering.
- [ ] **Water and shoreline.** Eliminate tiled squares and sudden color changes near boats, docks, open water and puddles with water lighting enabled. Check the same beach inland and along the shore for sand turning black, disappearing or triggering water and splash effects.
- [ ] **Flickering and corruption.** Test camera pans and stationary views at the porch, around foliage and during low-altitude flight. Eliminate flashing colors, bottom-of-screen corruption and intermittent green or black materials on vehicles and props. Drive the
  same route toward the black buildings and check roads and facades across
  changes in detail and texture residency. Recheck Jason's head, legs and
  full body, dark boats, green props and vehicles, and flashes across the
  map in a long session that reaches the local memory budget.
- [ ] **Road signs.** Match the original colors and markings at a fixed view and during an approach, including transitions between mip levels or levels of detail. Verify the same signs in daylight and at night.
- [ ] **Reflections and indoor lighting.** Verify the game's reflection path accounts for building geometry, including walls and ceilings. Render reflections at the scene's full resolution and verify that floors, glass, bottles and the aquarium stay stable and free of visible noise during a pan. Check that daylight through windows and indoor lamps illuminate the room correctly without blowing out glass or making it look like it emits light. Compare the same materials outdoors and test day and night. At Jason's house
  check the player's shading at wall edges and compare indoor smoke under
  daytime and nighttime lighting.
- [ ] **Stable 40 base FPS.** Measure frame times with frame generation off. Run the same warmed Series S 1080p scenes after each optimization, including the interior, the dock, the beach and flight. Meet the 25 ms frame budget in gameplay and report spikes, GPU time, submission preparation, transfers, residency and pipeline drops. Log menu FPS separately.

## Foxhound integration checklist

Keep the Omega VI Launcher and retain the existing implementation where a
matched visual or performance check shows it works better. Record the
upstream revision and credit the authors of each port. Compare the same
checkpoint, camera, graphics settings and warm cache with Frame Generation
off for base frame-rate measurements.

- [ ] Compare and port the indirect-light and reflection fixes, including
  screen-probe activation, finite-value handling and indoor glass. Also
  compare indirect GPU submission separately. Test the house from both
  reported angles and retest the magenta streaks on wings and roofs.
- [ ] Compare the Foxhound texture, material-bake, Wave32 water, residency
  and submission changes. Retest green vehicles over time, cloth shading,
  long sessions and cutscene spikes.
- [ ] Verify Foxhound's Series X profiles at 1440p native, 1080p to 1440p
  and stock 4K. Check game HUD, map reticle, screen edges and actual scene
  dimensions.
- [x] Add Foxhound-style launcher controls for FPS, cache and SDK folders,
  VRAM budget, texture detail and recommended settings.
- [ ] **First-launch shader preparation.** After a valid game install is
  selected, prepare shaders on the first launch for each runner version,
  game build, and set of shader-affecting options. Reuse the runner's
  pretranslator, pipeline compiler, and cache validation. Reuse the manual
  Prepare shaders action for the selected profile. Show a Getting ready dialog with progress
  and Cancel, reuse valid caches, and allow retry after failure or cancellation.
  Verify cold and warm launches, cache invalidation, and cancellation before
  checking off this item. Schedule after the current renderer fixes.
- [x] **Player profiles.** Home has four slots. Profile 1 keeps the existing
  settings and saves; the other profiles have their own graphics settings,
  bindings, story and multiplayer saves, and achievement progress.
