# Omega VI current issues

This is the active list for agents working on the runner and launcher. Follow [AGENTS.md](../AGENTS.md) for build, Git, and asset rules. Use [the performance notes](performance.md) for historical results.

## Maintain this file

- Add newly discovered issues here with the affected build, profile, symptom, and best known way to reproduce them. Update the existing entry when new captures or logs change the diagnosis.
- Keep an issue open until its verification step passes on the affected profile. Leave the build, test result, and relevant summary metrics in the project notes, then remove the fixed entry from this file in the same change.
- Treat screenshots, captures and logs as evidence. Keep their raw files, game files and saves outside Git. Never assume a successful compile proves that gameplay is fixed.
- Use existing logs and offline tests. Tommy performs gameplay checks. Leave a running game alone, preserve saved settings and make visual changes easy to turn off for comparison.

## High priority

The 5 December Series X RT investigation separates flashes during shader
compilation from foliage disappearing in warmed gameplay. V278 frame 15474
lost foliage while 18 draws across four pipelines were still waiting. V284
frame 18880 had a similar backlog and a 4.9-second pipeline wait. The earlier
V264 flashes had no dropped direct draws, so both cases still need checking.
Enable **Flicker capture** and **Flicker draw counts** together to record the
pipeline counts beside each base-frame strip.

The walking benches of V284 ran from a cold pipeline library. The cache was
recreated at 01:09, and the run at 01:16 made 1,378 pipelines at 1.26 s each
and loaded 49. With 28 GB private and under 2 GB free, the memory guard ran
one compile at a time and D3D returned `E_OUTOFMEMORY` for others. Draws
waited and were dropped, up to 47,520 in a run, and frames took seconds. A
cold run saved the library every 10 minutes under memory pressure, so a crash
or a stopped benchmark kept nothing. Patch 50 saves such a run on the short
interval and its busy saves every 30 s (`DARNER_OMEGA_LIBRARY_COLD_SAVE=0`
restores the old intervals). Verified on V294 with patch 50: three consecutive walking runs saved every
30 s while cold (338 to 381 MB), dropped 3, 0 and 0 draws, and ran at 18, 19.2
and 18.3 base FPS (the cold V284 runs ran at 0.5 to 1.1 FPS). The second run
loaded 4,773 pipelines and made 358.

Flicker events still rose (3, 9 and 22) without dropped draws, so the foliage
flash has a second cause. In every **Flicker draw counts** report from these
runs the flash frame holds almost none of the scene's work (23 draws against
about 600) and a neighbouring frame holds twice its share. The submitting
thread presented two frames back to back, so the flash falls on a catch-up
present. Check whether such a present can show an image before its frame's
late passes have run.
The five `CS_Tree_BatchCull` kernels translate in the exact folded form (two
console lanes per host lane, `WAVE64-RETRY folded` with `DARNER_WAVE_WHY=1`),
not the LDS write-only fallback, so their translation is not a lead.
Two warm walking A/Bs on V294 changed neither the flashes nor what the strips
show (trees in front of lit buildings missing for one frame). `DARNER_RELAY=1`
gave 4 and 4 events against 11 and 3 at the default stage 2, at 2-3 FPS less.
`DARNER_INDIRECT_BATCH=1` gave 18 and 3 events against 7 and 5 with Tommy's
stage 2, at about 6 FPS less. The event counts vary from 3 to 22 between
identical runs, so judge a fix by the strips, not by a single count.
Two RT-off walking runs on the same route (9 and 11 events, 16.8 and 17.9
FPS) show the same flash: the hedge in front of a lit building is missing
for one frame while the building and the character stay. The foliage flash
does not depend on ray tracing.
The gray stand-in texture (alpha 0x80) is not the cause either. A warm run
showed it to 57,486 draws in four minutes. With `DARNER_NO_NEUTRAL=1` and `=2`
the counter reads CLEAN, yet the stage 1 strips still show a bush in front of
the camera missing for one frame. Stage 2 also cost 5 to 8 FPS. Remaining
leads: the title's GPU-driven foliage path (instance culling, LOD and
streaming swaps of foliage batches) and resource lifetime of its instance and
indirect buffers across frames.
Frame generation is not the cause. With it off (`-FrameGen off`, V294, RT on),
two warm walking runs gave 2 and 35 events at 23.5 and 24.3 base FPS, and all
eight strips still show the lit bush beside the porch replaced by bare branches
for one frame, with the porch lighting changed in the same frame.
**Thin lists cause the foliage flash.** Stationary RT view, frame generation
off, V294: Tommy's settings gave 14, 16 and 12 flicker events, and the strips
show the palm and the bushes in front of the lit building missing in the
middle frame. With `DARNER_THIN=0` four runs gave 0 events each (two with
`DARNER_ASYNC_SUBMIT=0` as well, two with it on). `DARNER_ASYNC_SUBMIT=0`
alone, with thin lists on, gave 12. Without thin lists the view runs at 21.8 to
22.3 base FPS against 25.4 to 26.4, so turning them off costs about 4 FPS.
The flash frame's **Flicker draw counts** (406 of about 1,380 pipelines, the
rest in the next frame) are counted where our threads translate, so with thin
lists they lag the presents and do not show the frame's real work. Suspects
in the thin path: a texture upload claimed by a list translated earlier but
submitted later (the race `DARNER_THIN_BAKE` fixes for bake draws only), and
per-frame caches keyed by `frame::current()`, such as the shared descriptor
tables, read by lists translated after the title began next frame.
The flash follows the number of threads that translate the lists
(`DARNER_THIN_THREADS`, default half the logical processors, 6 here), so it
is a race between lists translated at the same time. Same stationary view,
frame generation off, base FPS in brackets: 6 threads 14, 16 and 12 events
(25.4-26.4); 4 threads 8 (25.4); 3 threads 1, 1 and 2 (24.4-25.7); 2 threads 0
(20.3); 1 thread 0 and 0 (10.9-11.4). The strip left at 3 threads still shows
the bush missing for one frame. None of these changed it, with 6 threads:
`DARNER_TEX_PARK=0` (11), `DARNER_TEXTURE_NO_WAIT=0` (10),
`DARNER_SHOW_AFTER=0` with `DARNER_SHOW_NEW_LATER=0` (10),
`DARNER_KEEP_SHOWN=0` (10), `DARNER_SUBMIT_FRAMES=0` (9). Nor did `DARNER_TABLED_REREAD=0` (19) or `DARNER_TABLE_SAME=0` (7).
Patch 51 (`runner-51-fewer-list-threads.patch`) makes 3 the most translating
threads by default (`DARNER_THIN_THREADS` still sets any count). Verified on
V308 with no override: the log reads `threads=3`, and two stationary runs gave
6 and 1 events at 24.7 base FPS. That is a mitigation, not a fix: keep this
item open until the race between translating threads is found.
**Likely cause found (6 December, from the source; not yet checked in game).**
When the title writes a new buffer view over a buffer view in a shader-visible
heap, upstream makes the host slot null at once (on the title's thread) and
makes the new view only when a draw reads the slot through a table or the
texture pass gets to it. A shader that picks the slot by index meanwhile
reads nothing. Upstream's own note on the switch that keeps the old view
(`DARNER_KEEP_BUFFERS=1`, off upstream) describes this flash: groups of plants
and their shadows gone for one picture, 2 to 3 times in three minutes, and not
once in 17 minutes with the old view kept. With thin lists the draw that makes
the new view is translated later by one of our threads, often after an
earlier-submitted list has run and picked the slot, so the null window grows
with the translating threads, as the flash counts did. Patch 70
(`runner-70-keep-buffer-views.patch`) turns the old view on by default
(`DARNER_KEEP_BUFFERS=0`: null meanwhile, as before). Verify at the same
stationary porch view with Tommy's settings (8 threads): flicker events and
strips against V308's 6 and 1, then a pan and a cutscene.

| Issue | Evidence and what to check |
| --- | --- |
| Foliage and world flicker | V264 base-frame strips at `f36073` and `f36134` show a one-frame change outdoors beside a steady wall and character. These frames were sampled before frame generation. Around the captures there were no dropped direct draws or rejected indirect mesh records. Identify the affected depth, lighting, material or streaming pass. Check the same porch view stationary and while panning, then repeat on Series S and during a city drive. V269 counted 62 small one-frame events in 368 seconds, against 3 in 179 seconds for V264 on the same Series X RT profile. Its strips show camera motion and a TV screen, so the counts depend on what was played. Patch 38 (`DARNER_ASK_FAST`) is removed and patch 37's cold-pool trim is opt-in from V270. Compare the flicker counts before bringing either back. On 5 December Tommy saw foliage flicker during the V278 benches, more often in cutscenes. Leads: the heat-haze pass `731a39171b568298`, which his settings run and the runner's default leaves out, and patch 40's skipped skinning and hair passes. The test commands are in the performance notes. On 5 December evening (V320, Series X 1080p DLAA, hardware RT, frame generation off) Tommy saw foliage RT shadows vanish for one frame in daylight; the strips show palm and canopy shadows and the canopies’ lighting gone for one frame while trunks, the car and buildings keep theirs. Patch 58 adds per-frame counters (texture slots shown late or given the neutral texture, flips, re-uploads, BLAS builds, refits and evictions, TLAS misses, dropped draws) beside each event in `<strip>.passes.txt`; read them on the next capture. `DARNER_PAINTED_EVERY=2` with `DARNER_OMEGA_LATE_PAINT_FRAMES=60` is no fix: 59 events against 1 on the same save and 10 ms more preparing a frame. The bench save (Tommy’s 17:46 autosave) starts in the water, so its flicker counts include motion. Patches 70 and 71 (6 December) target the two causes found in the source: bindless buffer slots made null until a later-translated draw makes them again (plants and their shadows), and the remap table masking every BLAS whose rebuild waits for a later frame's budget (canopy shadows and light while trunks keep theirs). Check both on the next capture: the `waiting ones kept on their earlier build` count on the hardware RT budget line shows patch 71 at work. |
| Base FPS, RAM and VRAM | Late V264 Series X gameplay reached 12 FPS at 83 ms per frame. The log reported 28,700–29,000 MiB committed, about 12,900 MiB of local GPU memory, and 3,400 MiB shared. Write tracking and buffer refresh were recurring CPU costs. The 4 December V262 and V264 Series X runs used hardware RT, DLAA with ray reconstruction, and 6× frame generation on the RTX 5060 Ti. Their log reports a median of 80–92% "card about busy", so those runs were GPU-bound. The submitting thread took about 33 ms. The V253 Series S DLSS Quality run without RT reports a median of 52% busy and a submitting thread of about 32 ms per frame. That profile is limited by the CPU: write watch about 7.4 ms, list refreshes 7–10 ms and copies in card memory about 3.8 ms. Measure CPU submission work on Series S with RT off. Measure GPU cost on Series X with RT, DLAA and the frame-generation multiplier recorded. Focus on submission and idle-pool costs without reducing visible texture detail. Compare matched warmed gameplay separately from menu FPS and frame-generation output. On 4 December, V278 on Series X native 1080p, RT off, DLAA with ray reconstruction and 6× frame generation reached 21.1 base FPS (47.4 ms), and 23.1 FPS (43.4 ms) with `DARNER_ALIAS_SHARE=1`, which patch 43 makes the default. The card was at full clock and 86–99 % utilization but only about 90 W of 180 W, and removing every barrier wait gained only about 2 ms. The rest of the 33.3 ms target lies in how translated shaders run and in the title's compute queues sharing one host queue (see the performance notes). On 5 December evening (V320, same profile with hardware RT, frame generation off) the card meter counted 38 ms of card work in a 63 ms frame: the card waited for thin-list translation, 190 ms of CPU a frame on patch 51’s 3 threads. Patch 51 now uses all but four logical processors (8 on the 9600X): 22.6 FPS and 14.0 FPS 1 % low against 14.1 and 9.4, card 87.5 % busy. RAM: 24–28 GB private, about 5 GB of it host copies of title memory; larp (gamingwithhomie/larp) avoids those with a graphics-heap feed, the next large port. `DARNER_GPU_OWNED=1` crashed at start (title breakpoint); `DARNER_HEAP_HOOKS=1` gained nothing. |
| Orange electronic road signs | The last readable evidence shows a dark LED board. The runner retries late-painted small texture updates, but the active sign message has yet to be seen in a current build. Check a board known to display a message at the same position in daylight and at night. If blank, trace the label texture or emissive draw and check whether it is populated before upload. |

## Renderer follow-ups

Shadow flicker with hardware RT remains open. The runner now attaches each BLAS
snapshot to the host TLAS that actually uses it. The optional fresh-TLAS test
also gives each build a separate buffer. Verify the same house corner in
warmed Series X with RT on, stationary and during a slow camera pan. The two
overnight comparisons stalled during loading and cannot establish a result.
On V294 four warm stationary RT runs at the bench checkpoint gave 18 and 16
events without `DARNER_HW_RT_TLAS_FRESH=1` and 21 and 25 with it, at the same
20.2-20.7 FPS and memory. The events repeat the same few tiles on a lit
building every few hundred frames, which looks periodic rather than like the
house-corner shadow. The fresh-TLAS test stays off. Judge the shadow at
Tommy's house corner itself.
Patch 71 (`runner-71-rt-keep-shown-blas.patch`, `DARNER_HW_RT_KEEP_SHOWN`, on
unless `0`; 6 December, not yet checked in game): upstream gives every BLAS
whose build waits for a later frame's budget host address 0 in the remap
table, so its instances are masked and the object drops out of rays until the
build runs, even when an earlier build of it exists. The patch keeps that
earlier build (the structure `shown` names, built in lists already submitted)
until the new one is shown. Evicted BLASes and first builds still wait masked.
Verify the balcony corner and the palms in daylight, stationary and panning,
and read the budget line's `waiting ones kept on their earlier build`.

| Issue | Evidence and what to check |
| --- | --- |
| larp parity for RAM and FPS | Compared on 6 December with larp (gamingwithhomie/larp, `a8ad2c1`), whose FAQ credits four things for its lower RAM. The runner already has its own form of three of them, so they were not copied over: **tiled/reserved buffers** (larp `sparse.rs`: RT structures, position pools, streamed geometry): the runner places BLASes in shared heaps (`DARNER_HW_RT_BLAS_HEAPS`, on), backs aliased targets with reserved resources (`alias_rt`, patch 43) and can hold title-buffer copies tile by tile (`pagebuf`, `DARNER_PAGE_BUFFERS=1`-`4`, off: mode 2 cost 93 ms against 37 ms of card time downtown on an RTX 5070, mode 3 keeps only the PC-memory windows tiled). **Pooled placed textures** (larp `texheap.rs`, D3D12MA heaps): the runner's texture pool (`pool.rs`, on; `DARNER_TEXTURE_POOL=0` turns it off) cuts title textures from blocks made once and places small ones at 4 KiB (`DARNER_POOL_SMALL`, auto). **Disk-backed PSO release** (larp compiles about 95,000 pipelines in the game process and lets each go): the runner makes them outside the game (the warm-up; on threads of one process since patch 69) and the game loads only the ones it draws from the pipeline library, so they never fill the game's RAM. The fourth, larp's graphics-heap feed, is the separate large port (the host copies of title memory, about 5 GB). Ported: patch 67 (larp PR 29: each pipeline-list walk reads and hashes a shared shader once, for warm-up, library names and the early list) and patch 68 (larp PR 28's idea: draw and dispatch counters on a cache line per recording thread instead of one shared line). larp PR 27 indexes its DirectStorage destinations for its own pager, which the runner does not have, so there was nothing to port. Both patches pass a Windows `cargo check`/`clippy` of `darner-gpu` with their tests; the tests themselves need a Windows run (`cargo test -p darner-gpu known::tests::a_shared_container_is_read_once_per_walk striped`). **To check (Tommy):** a warm-up (Prepare shaders) should take less time in its naming and making phases than the 5 December one, with the same pipeline counts; gameplay FPS and 1 % low on the bench save should be unchanged or slightly better, and the log's frame line should still report draws and dispatches. For a RAM test, `DARNER_PAGE_BUFFERS=3` in `darner-settings.txt` tiles the PC-memory windows (compare private bytes, shared GPU memory and FPS against a run without it, then remove the line). |
| Shader warm-up speed | The 5 December Series X warm-up (launcher's Prepare shaders, V317) made 75,015 pipelines at about 9 a second: `omega.exe preload --all` handed them to 8 to 10 `warm --these` processes of 40 pipelines each, at idle priority, and every one of those processes started the driver and the host device again, read the whole pipeline book and loaded the translations of its shaders again. larp makes the same set on threads of one process (three quarters of the logical processors; 83,579 pipelines in 253 s on 32 threads in its notes). Patch 69 (`runner-69-warm-on-threads`) does that: the book is read once, 9 threads on the 9600X take the next pipeline from one queue, each shader and its translation is loaded once, and patch 67 already reads and hashes each shared shader once. Crash safety stays: each thread notes the pipeline it begins and finishes in `pipelines\warm-in-flight.txt`; after a crash the next warm makes the few it had begun in processes of their own (which name the bad one in `warm-bad.txt`), and a pipeline over 180 s is named there and ends the warm. The warm-up starts the preload again by itself after a bad end, 3 starts at most. The set of pipelines is unchanged (every known one, as before); only how they are made changed. `DARNER_OMEGA_WARM_THREADS=0` goes back to processes. larp's shader-cache line-endings fix (its `.gitattributes`, `eol=lf` for the translator's sources, so a CRLF checkout does not change the cache key) is already covered twice here: the repository's `.gitattributes` checks out everything but `.cmd`/`.ps1` with LF, and the runner's `crates/darner-gpu/build.rs` strips `\r` before it hashes the translator. Nothing to port. **To check (Tommy):** with the game closed, Update the launcher (builds V-next) and run Prepare shaders. In `%LOCALAPPDATA%\Omega\darner\logs\warm-up.json.log` look for `making N pipelines on 9 threads of this process`, then the `N of M, T s` lines (pipelines a second = N / T) and the final `made in ... s ... ms each` line; the Warm-up page shows the rate too. A warm-up after this update only makes pipelines not made before, so the full gain shows after the next driver or translator change. For a like-for-like A/B now (nothing deleted), in PowerShell with the game closed: `$env:DARNER_OMEGA_WARM_THREADS='0'; & "$env:LOCALAPPDATA\Omega\runner\omega.exe" warm --again --limit 3000` (old way), then `Remove-Item Env:DARNER_OMEGA_WARM_THREADS` and the same command again (new way); run each twice and compare the second runs' `made in ... s` lines. Then play once and check that nothing compiles at the menu that did not before and that the log has no `warm-bad` lines. If the warm-up stops with a driver crash, it restarts by itself; send the log if it fails three times. Record the rate in docs/performance.md. |
| Runner build takes too long in the launcher | Tommy, 6 December: Update spent most of its time building the runner, even when only the launcher changed. Three causes in `scripts/Build-OmegaRunner.ps1`: (1) every build reset the managed source to the release and applied all patches again, rewriting every patched file and the locales; `darner-core`'s build script watches `locales`, and every crate depends on `darner-core`, so each build compiled all ten runner crates again. (2) The build name changed at every commit and is compiled into `darner-gpu` (`DARNER_BUILD_NAME`, `OMEGA_MENU_FOOTER`), so a docs or launcher commit recompiled `darner-gpu`, `darner-hle` and the app. (3) The checkout wrote `.git/logs/HEAD`, which `darner-gpu`'s build script watches. Changed (not yet checked on Windows): the patches and the icon are applied to a git tree and the folder is checked out at it only when it differs, so only changed files are written; the build name is the version of the last commit that changed the runner (docs/runner.md). Still the same: the release profile's fat LTO with one codegen unit (upstream's choice) re-optimises the whole program whenever any runner crate changes. **To check (Tommy):** with the game closed, Update once (the first build after this change compiles everything one last time, since the folder moves to the new layout). Then Update again with no new commits, or after a commit that only touches the launcher or docs: the runner step should print `Runner source unchanged`, cargo should print no `Compiling` lines and finish in seconds. After a commit that changes one runner patch, only the crates that patch touches (usually `darner-gpu`, `darner-hle`, `darner`) should compile. F3 and the F1 footer show the runner's version, which can be lower than the launcher's. |
| Objects in wrong colours until they fix themselves (green signs, purple cars, leaves as white shards) | V320, 5 December 17:37-17:38 (Tommy, Series X 1080p RT, warmed cache, 131 pipelines still compiling, 27.1 GB RAM): over 200 `a texture picked by index changed after its upload with nothing to tell of it` warnings (only the first 200 are logged), `blocks_shown_elsewhere=4`, `looks=254` (the late-paint schedule) and up to 2016 frames after the upload. Textures the title repaints through another view of their pages are looked at every 240 frames once the early looks end (`DARNER_OMEGA_LATE_PAINT_FRAMES`), and `DARNER_PAINTED_EVERY` is off. Bench next: `DARNER_PAINTED_EVERY=2` with `DARNER_OMEGA_LATE_PAINT_FRAMES=60` for its cost, then make it the default if cheap. Pipelines still compile in new places after a warm-up (it builds only those earlier runs made). |
| Interior reflections, fog and particles | Jason’s bed, door trim, blinds, glass and mirrors have shown exterior sky highlights. Indoor fog, dust and smoke can get overbright. Current fixes use scene depth and room flags. Check a daylight and night pan past the bed and door, with the window visible and off-screen. Keep legitimate outdoor reflections and room lighting. |
| Outdoor dark reflection patches | V259 showed dark patches on a van and roads that shrank or faded on approach. V262 restored the opaque reflection miss pass while RT is active. Repeat the same approach and hold still to distinguish camera motion from temporal decay. Tommy reported on 5 December, on V309, the same darkness that shrinks and goes away, plus dark horizontal stair-step stripes in sunlight on a concrete driveway, blotchy dark noise in a car headlight pool on the road, and the upper-wall shadow at a house balcony corner toggling between frames. Patch 46 (`DARNER_HW_RT_TLAS_FRESH`) and upstream PR #294 did not fix the balcony. Suspects: geometry left out of the TLAS while not resident or while a thin list translates on another thread, the shadow ray bias, and stale guides handed to ray reconstruction. |
| Particles drawn as squares | Tommy reported on 5 December, on V309, that smoke and other particles sometimes render as plain light squares, such as engine smoke beside a car's front wheel. It comes and goes while RAM and VRAM are full, so check what a particle draw reads when its texture, depth or transmission buffer is not ready yet, and whether that stand-in is opaque. |
| Water, puddles and shoreline | Black squares have appeared under boats, near docks and in puddles. Some beaches have turned dark or reflective while the character stands on dry sand. Verify water lighting, shoreline masking and puddle reflections together at the original locations. |
| Texture and character corruption | Green vehicles and foliage, black signs and buildings, brief road texture swaps, and disappearing heads or limbs have recurred. Check a long drive that reaches the local memory budget and a crowded scene. Inspect resource lifetime and mip/view identity before altering the materials. The runner's play default `DARNER_KEEP_SHOWN=2` keeps showing a slot's old texture of the same dimension while 21,000–27,600 textures wait to upload, as the V253–V264 logs show. Test `play.ps1 -More @{DARNER_KEEP_SHOWN='3'}`, which hurries those uploads, on the same route. |
| Ray-tracing and frame-generation stalls | V262 retains 2× frame generation when severe stalls recur. Streamline can still pause generated frames. Verify sustained Series X output and distinguish actual hardware RT from the selected setting using the log. Record base frame times and look for stalls in residency, write tracking or GPU work. Tommy reported on 5 December that 2× sometimes stayed with 6× chosen until the F1 menu or a change of focus; his log showed 2× for 3.5 s and 15.5 s. The driver's lowered maximum was kept until the wanted count changed, and the stall guard needed 30 frames in a row under 100 ms to recover. A fix that asks again every 5 s while clamped and recovers after 2 s and 10 frames without a stall is written; it lands as patch 53 after its unit tests and an in-game check. |
| First run of a new runner build stuck at one frame rate | Tommy reported on 5 December that after a new build the game sometimes never goes above a fixed rate, usually 14 FPS. The runner's notes describe the same on an RTX 5070: every new omega.exe's first run held a flat 14 FPS (Present about 40 ms) and every later run was normal; likely the driver's cache of the program. The classic runner's warm-up restart was never wired up for the runner: the runner's restart passes its `--set` switches on, so arming it would have restarted for ever. From V281, `play.ps1` arms `DARNER_WARMUP_RESTART=10` with a mark per omega.exe hash under `%LOCALAPPDATA%\darner\warmed`, and patch 45 skips the restart once the mark exists. On 5 December the V282 logs showed the restart working once (a 56-second first run, then a normal one), but the mark was named `omega-release` for every build: the hash went into `$build`, which PowerShell reads as the `-Build` parameter, and its ValidateSet refused it. Fixed in `play.ps1` (V284 and later): marks are `omega-<hash>` again, so the next build restarts once more. Check the first start after a build (one restart after about 10 s in the world, then normal FPS) and a second start (no restart). |
| Game window minimised or invisible | Tommy reported on 5 December that the game sometimes minimised itself and was invisible, with no taskbar button. The runner only caught the title's own `ShowWindow` minimise, and only while borderless. Patch 52 (`DARNER_OMEGA_KEEP_SHOWN`, on by default) keeps the window shown when anything hides it and restores a minimise the player did not ask for while the game is in front; each case is logged with the foreground window's process and class. Verified on V309 by hiding and minimising the window from another process: it stayed visible and in front, the log named all three attempts, and the player's own `SC_MINIMIZE` still minimised it. Some of the reported cases may have been benchmark runs closing the game on Tommy's screen. If it happens in play, read the log for the line "the game's window was" to see what was in front. |
| Mouse capture does not hold the cursor | Tommy reported on 4 December that **Mouse capture** hides the cursor but lets it leave the window. The runner only clipped the cursor when mouse input drives the game, so with a pad the cursor was hidden and free. Patch 41 (`DARNER_OMEGA_PAD_MOUSE_LOCK`, on by default) clips it to the window whenever capture is on, without making the mouse steer the game. Check alt-tab, the F1 menu and a second monitor in borderless fullscreen and in a window. On 5 December Tommy found mouse look stopping at the window’s edge: the runner measured the cursor’s movement and the clipped cursor stopped there. Patch 60 reads Raw Input for mouse look instead (as larp does); mouse look needs Controls on Auto or Mouse and keyboard (patch 63 makes Controls the only switch; Mouse and keyboard, Mouse capture and Game keyboard are gone from F1 and the launcher). Verify a full turn in both directions and the F1 menu. Patch 61 adds larp's keyboard extras to the runner's bindings file: larp's `controls.ini` names and comments, left and right modifiers, F keys, the number pad and `InvertY = 1` (or `DARNER_MOUSE_INVERT_Y=1`). |
| Button prompts stay controller pictures while using the keyboard | Tommy reported on 5 December (V345, Controls on Auto) that the prompts switch to keys only on a mouse click, never on a key press, and then stay controller pictures once a controller was used; the map always shows controller prompts. Patch 62 tracks the last device (`note_key` on `WM_KEYDOWN`, mouse clicks and motion, pad readings) but draws key caps into the title's icon movie only when the title loads it, which it rarely does; and with mouse and keyboard the keys reach the title as pad input, so the title believes a pad is in use. Codex is on it in `E:Omegadex-prompts` (`CODEX_TASK.md`): find why key presses are not counted, and make the prompts follow the device live everywhere, preferably by letting the title see keyboard and mouse readings so its own prompts switch. Check keys and pad alternately on foot, in a car, on the map and in the phone. |
| No Omega icon in the title bar | Tommy reported on 5 December (V345) a purple title bar reading "Omega" with no icon, while the taskbar preview shows the icon. The bar is the windowed state after F11 or Alt+Enter: style `0x14CF0000` (caption and `WS_SYSMENU`), ex `0x100`, valid window and class icons, yet the caption text started at its left edge. The icons reached the default window procedure while the window was borderless (the runner makes it borderless before the icon worker is done). Patch `runner-65-caption-icon-after-f11` hands both icons to the default procedure again after any style change that adds a caption, then changes and redraws the frame. Verify: press F11 in game; the bar should show the Omega icon left of "Omega", and the play log should have `title bar: icons handed over again for the caption` with `kept=true`. If `kept=true` and still no icon, compare with a plain window next. |
| Shader and pipeline coverage | Patch 72 (6 December) lowers the last compute program that stopped at "a lane mask holding lanes elsewhere read as data" (`dbdbf362`): a mask set in every lane outside an EXEC of its writing block is read as the ballot of its bit ORed with the complement of that EXEC's ballot, where one host wave is the whole console wave (folded programs on NVIDIA). A synthetic program of that shape failed with exactly that error before and lowers now; its card check is `a_mask_with_lanes_outside_exec_is_read_as_the_consoles_number_inside_a_branch` in `folded_tests.rs` (Windows, runs on the card). Confirm `dbdbf362` translates in the next warm-up log; if it still stops, its form is the two-host-wave exchange, which this does not cover. The current Series X log still reports a Wave64 translation failure. Record the affected pass and validate its host pipeline before calling coverage complete. Check that first-launch preparation and manual warm-up use the same settings as gameplay and handle cancellation. |

## Launcher follow-ups

| Issue | Evidence and what to check |
| --- | --- |
| Cold shader cache after the runner release change | V317 (upstream v2026.12.04.01) found none of the v2026.12.02.02 translations: the first stationary RT bench (5 December, 15:50) logged `hits=0`, an 18.4-second stall and a median of 0.3 FPS, and wrote its translations beside the old ones in `darner\cache\shaders`. A full warm-up with the Series X profile started at 16:00 was cancelled for the move to `%LOCALAPPDATA%\Omega`; the launcher's warm-up started again at 16:40 (75,015 pipelines to build, about 9 a second). The F1 restart after the first warm-up passes `--res '1440'`, but the saved `DARNER_MENU_RES=1080` wins, and the next run used native 1920x1080. The update should prepare shaders before the first launch (the First-launch shader preparation item in AGENTS.md). Recheck the stationary bench against the V312 result (6 and 1 flash events) once the warm-up ends. |
| The runner F1 settings in the web launcher | At `30c74366`, the web launcher reads the classic settings file and can reset the runner's hardware RT at launch. The fix reads the runner's picked home and uses the old settings as the starting point if the F1 move is still pending. A temporary-file check covered default and moved homes, RT preservation and a locked settings file. Verify in the launcher with a live F1 frame-cap save and a hardware RT start after moving the runner home. |

## Local evidence

- The runner install is under `%LOCALAPPDATA%\victory\runner`. Build with `scripts\Build-OmegaRunner.ps1`. Runner changes are numbered patches under `scripts`.
- Play logs are under `%LOCALAPPDATA%\Omega\darner\logs` (`omega-play-*.log` from 6 December 2026, `darner-play-*.log` before). The launcher’s **Flicker capture** saves greyscale strips under its `flicker` subfolder. Each strip shows the base frame before, during and after an event. Thin or colour-only flicker can be missed.
- The launcher source is under `tools\omega-launcher`. The runner is the launcher's only runner from V277; `Build-Omega.ps1` builds and installs it. The classic NVIDIA runner remains reachable only through `play.ps1 -Runner classic`.
