# Omega VI current issues

v4.2.0 (1 January) carries the runner of V1388: compiled, tests passed and played. Entries below that say "not compiled"
and are part of it are out of date on that point only; whether each fix works is still open. Its translator changed, so
`shaderCacheRevision` is 5 and the shader manifest no longer covers the sources ("verified table" is gone) until it is
regenerated.

## NVIDIA hand-written compute (2 January)

On NVIDIA, 25 compute programs Omega did not already replace use hand-written versions. AMD and other cards keep the title shader. `LARP_NVIDIA_COMPUTE=0` leaves them to the title. Overlapping hashes keep Omega's own replacements. Off-by-default and picture-changing forms were not taken. Not compiled on this Linux check, and not played. Next: a Windows runner build, then an NVIDIA play log that those programs are replaced, and an AMD log that they stay translated.

## NVIDIA fog replacements (2 January)

On NVIDIA the fog programs `8bbcbda6008eaa37` and `915ed81ea580a276` use hand-written replacements. AMD and other cards keep the title shader. `LARP_FOG_REPLACEMENTS=0` leaves them to the title on NVIDIA too. Named views use Omega's promoted table space. `shaderCacheRevision` is 5. Not compiled on this Linux check, and not played. Next: a Windows runner build, then an NVIDIA play log that those two programs are replaced, and an AMD log that they stay translated.

## AMD title shaders (2 January)

On an AMD card the NVIDIA-shaped replacements for sun shadows, particle lighting and the ray-tile sort stay unused, so the title's translation runs. `LARP_AMD_REPLACE_EXCLUDE=0` keeps the replacements. NVIDIA is unchanged. Not compiled on this Linux check, and not played. Next: a Windows runner build, then an AMD play log that the three programs are translated, and that `LARP_AMD_REPLACE_EXCLUDE=0` still replaces them.

## F1 frame generation (1 January)

The launcher coverage test failed because F1 lacked `OMEGA_MFG_UNLOCK`. Added the
toggle under Frame generation, off by default. Rerun `omega_every_launcher_setting_is_in_the_menu` to verify.

## Wide screens and the stats card (1 January)

Auto left black bars because it sent no output size. **Fill wide screens** now picks a listed
21:9 or 32:9 size for the game display. Turn it off or pick 16:9 to keep the usual picture.
Custom and A/B benchmarks still inherit the picker unchanged. PortWatch sets its own size.

Stats covered the picture because the bars belong to the backdrop window outside the game buffer.
**F1 → Stats panel → Stats in left black bar** uses that window when the card fits. Off keeps the
selected corner. Neither change has been compiled. Run the launcher and overlay tests, then check
Auto, explicit 16:9, windowed mode and F3 on a real wide screen with frame generation off and on.

## Custom benchmark spots (31 December)

**Benchmark → My spots** installs the optional Kerosene add-on. The switch starts off.
The API layout was checked against Kerosene's ABI 1.3 header and the shot maths against
`New-AbTrack.ps1`. No builds or game runs during measurements. Next, run the plugin and
launcher tests, then check Ctrl+Shift+B from a free camera, clipboard text, Story/Sandbox
switching and a replay with current settings and with a preset.

## Graphics test scenes (1 January)

`runner/test-scenes` places props in front of a fixed camera (glass, foliage, chrome, light strips, wet
floor, fine lines, sun shadows), for A/B tests (`bench/README.md`) and by hand from the Benchmark page.
VIrage's direct boot runs no game script. ViceHook reports “still no script tick”, so the plugin never
starts there. `--test-scene` and scene A/B tests now use a throwaway Sandbox and the plugin's camera
(`OMEGA_TEST_SCENE_BENCH=0`). The launcher watches `scene.txt` and reads base FPS and frame time from
`game-stderr.log` after placement. On 1 January all four scenes reported `ready` with no missing
props, but the pictures showed the balcony on Starfish Island. Check the camera next. The game
may be ignoring the scene camera or placing it elsewhere.
Two parts come with the next runner update: saving the pictures an A/B test scores (`OMEGA_SHOTS_FILE`),
without which a test gives FPS only, and the switches some tests compare (`OMEGA_REFLECTION_DOTS`,
`OMEGA_RAW_GAME_FILTER`, `OMEGA_RR_LIGHT_LINES`, `OMEGA_SUN_LOW_UP`, `OMEGA_SUN_ROOMS`, `OMEGA_WATER_STEADY`), which do nothing until then.
Left to check:

1. `cargo test` in `runner/test-scenes`, the launcher tests, a runner build.
2. Start `--test-scene glass --out <folder>`. Check the Player picker, `state = ready`, camera and keys.
3. Run `scene-glass.json`. Check both bursts, play-log averages, automatic close and scoring.
4. Check rain in `scene-wet-floor.json` and move any obscured props using the sizes in `scene.txt`.

## Single sounds cut out (30 December)

Different sounds stop for a moment while the rest play on. First reported on V1321, still there on V1374, whose
`single sounds over 30 s` line (31 December) shows the decoders working: no refused, failed or late packet. But
sound files wait in the shared storage queue behind models and textures, up to 1.8 s, and every half minute of play
outside menus with 90 or more dry Opus streams (`gaps`) had a sound read waiting over 500 ms. Sounds-first (V1374) only helped a sound
at the front of its queue, and the helpers new in V1374 could hold eight reads each while standing still on a busy
processor. Now what stands before a sound in its queue goes first with it, no handful is taken while a sound waits, and
deep helpers take one read at a time (`OMEGA_SOUND_FIRST=0`: off). Built 31 December: in one city drive
the longest wait per 30 s was 5 to 37 ms, before 64 to 690; textures came as fast.

What began it is likely, not proven: a8b84e0e (detailed models from twice as far, on by default) first ran in V1321.
Waits over 500 ms: none in 18 windows of V1291, about 3 % of 466 in V1321. Left: play, then read `told_late`,
`told_longest_ms` and `stood_before` in the `sound reads` line. If sounds still come late, compare
`OMEGA_CONSOLE_STREAM_SIZE=0` on the same drive.

## Photo mode photos not in Pictures (31 December)

With native keys on, photo mode's Save photo wrote PNGs to `mod-data\native-binds\photos` (three on 31 December,
FPS line included) and nothing to `Pictures\Omega VI`, where the launcher's gallery looks. The native keys module took the
title's screenshot call before the runner's own export saw it; phone photos do not use that call. It now asks the
runner first and copies the screen only when the runner refuses, into the same exports folder. Built 31 December. Left:
save a photo with native keys on: a `Photo Studio` PNG in Pictures without the FPS line, and
`Photo Studio screenshot saved` in the log.

## Flickering sun shadows (30 December)

Built and installed for a test on 31 December, not looked at in the game yet. PS5 Pro mode writes `rt_directional_shadows = low`, the
console's level, and a file that names Low keeps it (Omega's Medium default is only for a file that
leaves it out). At Low the sun's ray-traced shadows take fewer rays and no leaf shapes: grainy edges
that flicker as the camera or leaves move. v4.1.0 traced Low at Medium; that is now off by default
(live switch `sun_shadows_medium`, `OMEGA_SUN_LOW_UP=1`): Low is the console's level and must look
right as it is, and Medium cost 9 % FPS and was no steadier while moving (A/B 31 December). At Low,
Raw, Ray Reconstruction, DLSS and FSR showed no flicker in the sunny palm scene; cause open until a
place is known.
Raw and Ray Reconstruction leave the shadow filters alone: only the reflections' filters and
histories are patched (`larp-game/src/lib.rs`). Indoors, `sun_rooms_whole` (off) traces every pixel
in place of a checkerboard.

## Menu sounds (30 December)

The title plays them itself with its sound set script calls; Omega reads and ships no audio, only
hashes (`DEFAULTS` in `larp-hle/src/menu_sounds.rs`, still empty). Used by the start menu and the F1
menu (buttons and keys; not mouse clicks or held repeat). `menu-sounds.txt` in `%LOCALAPPDATA%\Omega`:
`record` logs the title's plays during normal play (no calls are made), four hashes play them;
`OMEGA_MENU_SOUNDS=0` turns all off. Needs the pad-emulation keyboard layer (it owns the hook).
Branch `menu-sounds` is not compiled. Unknown: which sounds are menu ones, and whether the calls
work behind the start menu. Left: build, tests, policy check, record run, set `DEFAULTS`, listen.

## Crashes after hours of play, and on focus changes with frame generation (30 December)

**Game heap full.** The two crashes after 5 h 10 min (29 December) and 6 h 13 min (30 December), both mid-mission, are the
title's own break (`0x4fac3c0` gets no memory, `0x2219620` stops on int3), not the driver or PC memory: its crash
report says "Game Virtual" 1,225.7 of 1,228.9 MB, against 922 to 1,067 MB in eleven crashes within the first hour.
The heap is fixed at start from a table (`0x6186250`, rows of 0x50 bytes, Series S then Series X; entry 0 is the game
heap, 1,162 and 1,172 MiB). The runner now adds 512 MiB to both rows before the title runs
(`LARP_GAME_HEAP_EXTRA_MB`, 0 keeps the console's size). The runner now logs its use
once a minute ("title memory: how full the game heap is"). In 2 h 33 min of play on 31 December it stayed between about
1,036 and 1,117 MB, so it does not fill steadily: something particular filled it in the two long sessions, and how much
longer the extra room lasts is unknown. The two-hour benchmark shows no leak either: it flew seven areas one after the
other, ten times each, and the commit rose from 21.5 to 25.3 GB when the area changed, not while one was repeated. Left:
the line's jumps in a session that ends full.

**Driver access violation with frame generation.** `nvwgf2umx.dll+0xb1722c` on Streamline's pacing thread while
presenting (24, 26, 27 and 29 December; flip metering was already off). On 29 December it came 3 s after six focus
changes in 90 s, each of which turned DLSS-G off and on again without the settling that the ordinary off path does.
Focus regained now keeps DLSS-G running and only restarts its history (`LARP_DLSSG_FOCUS_REARM=1` restores the
re-arm), and every re-arm settles first. That was not the whole cause: on 31 December it came again with both changes
in, 10 s after a save had loaded, frame generation 4x, no focus change, game heap at 1,014 of 1,683 MB. The present on
the pacing thread runs the driver's housekeeping (`+0xb17100`), which throws old entries out of a cache; one entry's
owner was null. The driver code that puts a recompiled shader in its older form's place writes the same cache, so its
background compiler is the first suspect. Not proven: the dump is written 8 s later, so the other threads' stacks do not show it.
Seen only on that thread so far, so frame generation off should avoid it. Built into the 31 December build, unproven: while DLSS
generates frames the driver is told every 10 s that it has measured enough (`driverwork.rs`, from mandy; live switch
`driver_work`, on, `OMEGA_DRIVER_WORK=0`); there it cost no frame rate, but the driver works more for a while. Left:
count crashes with and without it over repeated loads of a save with frame generation 4x.

**Fail-fast in `SetPipelineState`** (`nvwgf2umx.dll+0xfd8ab9`, 30 December 13:18 after 8.5 min; 8 to 24 December
before). Every layer bind already takes one lock, so the binds left that can meet a title-list bind in the driver are
the ones NVIDIA's DLSS, Ray Reconstruction and frame warp record into our lists. Their evaluate calls now run under
the same lock (`LARP_PSO_FIRST_BIND_LOCK=0` turns all of it off). Not proven: the 30 December dump was gone, pushed
out of the PC's ten-dump crash folder by another program's crashes. Binds inside Streamline's frame generation present
are still not covered. Left to check: no recurrence over several sessions, and the frame time with the wider lock.

## Thin light strips broken into dashes (30 December)

Lit tubes in a club showed as jagged, broken lines (built and installed for a test on 31 December, off by default). At 1280x720 such a line
is one or two pixels wide. With raw reflections Ray Reconstruction gets no current colour bias mask at all (play log:
`rr=true raw=true source=None`): the luminance fallback is left out so that lone bright reflection specks keep
their history, and the title's own mask is not found. Without Raw the fallback marks such lines, and on the console
the title's temporal upscaler has its own reactive mask, so both should show them whole; neither is checked in game.
Fix: live switch `rr_light_lines` (F1 > Advanced, `OMEGA_RR_LIGHT_LINES=1`, off by default) gives Ray
Reconstruction, with Raw on, a mask of thin bright lines only: bright along one direction and dark across it. Lone
specks stay out. Cost: one 3x3 read in the guide pass that already runs, well under 0.1 ms. Risk: a line that is
broken in the 720p frame itself keeps its gaps where the current frame is trusted. Left to check: the club
with the switch both ways, and Raw off for comparison.

## Raw reflections with the title's own ray filter (31 December)

Extra choice beside Raw, off by default: live switch `raw_game_filter` (`OMEGA_RAW_GAME_FILTER=1`, or "Test:
raw_game_filter" in F1), `rrraw/reuse.rs`. Built 31 December: tests
pass and rays were shared in 1801 of 1802 frames of a short check; its look and its cost at 720p are open. Raw itself, the defaults and the presets are as before. Between a solid surface's rays and
the picture the title runs (read from its shaders):

| Step | What it corrects | With Raw |
|---|---|---|
| Prepass, cull, screen-space hits | which pixels trace a ray, and where to | every pixel traces |
| `SpatialFilter` | one random ray a pixel: a pixel takes the neighbours' rays that fit its own mirror lobe, bright ones counting less | left out; **back with this switch**, 8 neighbours within 9 pixels at 720 lines |
| `TemporalResolve1/2` | noise over time: the frame before, held to what is around the pixel | left out, stays out: Ray Reconstruction keeps its own history, two would smear |
| `VarianceFilter`, `BilateralBlur`, `UpdateHistory` | noise where that history is short | left out, stays out: a plain blur, tied to that history |
| `UpscaleOpaque` | the half-size grid of a console | not needed at the full size |
| Material masks | the edge between rays and light probes | runs, with the title's soft edge (`soft_reflection_edge`) |

Water has a filter over time only at the full size: `water_calm` is that one. Glass has its own ray alone.
The switch takes over the first of the two times the energy pass weighs bright rays down. It needs the distance and
likelihood of this frame's rays; if the trace is not stamped with this frame, each pixel keeps its own ray.
In a small simulation without the denoiser (made-up floor and room, 8 neighbours) the noise fell by 36 % at
roughness 0.1, 55 % at 0.2 and 57 % at 0.3; edges in the mirror image lost 5 to 7 % of their steepness (15 % at 0.38), and
below 0.05 nothing changed. Light rose by 1 to 9 %, as weighed for the screen.
It replaces none of the other fixes: on a bumpy polished floor lone bright pixels stayed (4.3 to 4.2 %), because each
bump really mirrors something else, so `reflection_dots` stays on with it; it does not touch water (`water_calm`,
`water_steady`); and `rr_light_lines` is about lamps seen directly. Cost, estimated and not measured: 0.3 to 0.6 ms at
1280x720, 0.7 to 1.4 ms at 1920x1080. Left to check: `rrraw_shared` and `rrraw_a_mirror` tests, `rrraw_time_of_shared_rays`
(`--ignored`), then in game `rays shared so far` in the play log (frames close to `of`; 0 means the trace is drawn too
late and the switch does nothing), rough floors and wet roads with the switch both ways, blotches that crawl.

## Small lamps and bright windows on rough floors (1 January)

A lone ray flashes, and spreading it over 9x9 for one frame makes a moving patch. With
`reflection_dots`, live `reflection_glow` (off by default until it holds up in the game) averages the mean and lone-light share over time
(up to 16 frames of weight). `OMEGA_REFLECTION_GLOW=0` restores dots alone, also the fallback
without depth or trace motion. Check the still and turning floor tests, GPU time, night lamps
and a sunny doorway. Frames with no hits reduce the share and may still let spikes through.

In the daytime house comparison, glow left steady white patches on the lower-left floorboards
where own rays, dots and the game filter showed dim yellow window light. The plain 9x9 mean
gave bright rays too much weight. Glow now shares the dots weighting and second-stage recovery
before storing history. Recheck the same window after the floor tests.

## Sparkling dots in glossy floors (31 December)

In a car park by day the dark floor was full of small white and yellow dots where it mirrors the bright openings
(raw reflections on, 1280x720 to 1920x1080). In a recording 85 % of the dots were still in place half a second later
with the camera still, and they moved with the floor while walking, so they are not new noise in each frame. Likely
cause, not proven in game: the floor's bumps send the rays of a few pixels to the opening and those beside them to the
dark. The title spreads the rays over their neighbours after this pass; raw mode leaves that out, and Ray
Reconstruction keeps the lone pixels. 16x anisotropic filtering may add to it, as it keeps the bumps sharper on a
slanted floor. The water filter does not cover floors, and keeping more of the frame before would keep these dots too.
Fix: live switch `reflection_dots` (`OMEGA_REFLECTION_DOTS=0`, or "Test: reflection_dots" in F1) in the opaque pass
(`rrraw/energy.rs`). Where much of the light around a pixel is in lone pixels, the pixel takes 85 % of its light from
its surroundings; the total light stays. Mirrors, edges, lines and lamps keep their own rays. Built 31 December,
tests pass, 0.26 to 0.29 ms more a frame at 720p, look not judged. In a small simulation
without the denoiser the unevenness of scattered dots fell by about 80 % and the light changed by at most 3 %. Left to check: the car park with the switch both
ways, wet roads at night, and that polished floors do not look flat. It does nothing with `OMEGA_RAW_ROUGH_MEAN=1`, and
`OMEGA_RAW_FAST_ENERGY=1` has no effect while it is on.

Seen in a second place in a recording of 31 December, 113 s in: sparse warm specks on the wooden floor of the bedroom with
the blue light strips, building up while the camera is nearly still. They are thinner than in the car park, so they test
whether `reflection_dots` also finds few dots. In the same day's four recordings (Raw on) the glass looked clean: sliding
doors, display cases, balcony railing, windscreen, headlights and the cover over a car's engine; so did leaves seen
through glass and moving cars. No fix was written for those: nothing in the recordings shows noise there.

## Volumetric fog (30 December)

Club haze looked flat and soft, with no light shafts (branch `volumetric-fog`, uncompiled). Cause found in the
owner's settings, not in the shaders: `volumetrics_quality = high` (2), where the title uses 4 (max) on Series X.
An earlier launcher's PS5 Pro preset wrote it, and choosing PS5 Pro again while it is chosen kept it. The other two
rows are at or above the console (`volumetrics_lighting_quality` medium as on Series X, the unclamped ray march on,
which the console has off). The fog volumes follow the render size: 1280x720 under DLSS Quality at a 1080 output.
The runner replaces the local-light march (`6697dff15287e544`, `6f225b641c5b0708`) and the fog proxy
(`c3f65a5eb6b8cbb3`) with upstream ports; nothing in them lowers the quality. Fix: the launcher puts the rows PS5 Pro
used to lower back to the title's value at its start, and the live switch `console_volumetrics` (F1 > Advanced,
`OMEGA_CONSOLE_VOLUMETRICS=1`) forces max for a run to compare. Cost not measured: the title's own passes were each
under ~1.8 ms, so expect well under 1 ms. The thin bright LED strips that look broken are a separate matter (thin
emissive lines at 720p through Ray Reconstruction), not touched here. Left to check: build, the club side by side.

## Test build for 40 raw FPS and a console-level picture (29 December)

On local branch `combined`. Its second version (V1291) was played for 90 minutes without a crash.
What came after it has **not been seen in game**. Most parts have a switch.

| Part | What it does | Known so far | Switch |
| --- | --- | --- | --- |
| Raw reflections, solid surfaces | Every frame keeps its own ray words. Before, the cull of water or glass could take those of the opaque pass, and about 2 % of frames showed the frame before (the flicker) | 0 such frames in 90 minutes, 2,904 the evening before. Water is separate, see below | `LARP_RR_RAW_SUMMARY` lines count them |
| Water and glass that miss their ray | Take only what a visible neighbour has | Not judged on its own | `OMEGA_RAW_VISIBLE_WATER_TAPS=0`, `OMEGA_RAW_VISIBLE_GLASS_TAPS=0` |
| Late people, models and textures | The title loads detail by the size of its picture, so at 1280x720 it loads from half the console's distance and draws from the full one. Both now go by the console's 1440 lines | The first try did nothing under DLSS (its mip bias already filled the value). The corrected one is unplayed: watch card memory and FPS | `OMEGA_CONSOLE_STREAM_SIZE=0` |
| Petrol trails | Visible to 200 m. The title hides them from 48 m on and wholly at 60 m, on the console too, and deletes a trail nobody sees | Unplayed. Fire along a long trail is not tested | `OMEGA_LONG_FUEL_TRAILS=0`, or 60 to 400 metres |
| PS5 Pro preset | No longer lowers volumetrics and water quality below the title's own value | Pick another preset and then PS5 Pro again to get the new values | Rows in the menu |
| Frame generation and VSync | Fewer generated frames when VSync would otherwise hold the raw rate down | Runs. No raw FPS gain measured on its own | `OMEGA_FG_REFRESH=0` |
| Present on its own queue | The card can work on the next frame while frame generation holds the present | 0.9 ± 0.3 ms a frame less after four rounds, not settled. Off unless a play test runs it | `OMEGA_PRESENT_QUEUE=0`, `OMEGA_PRESENT_OVERLAP=1` |
| Automatic resolution | Lowers the upscaler's render size a step at a time while the card cannot hold a raw FPS target, only at camera cuts, maps, menus and loading screens | Not seen in game. Off by default | Automatic resolution in F1 and the launcher |
| The title's resolve of solid reflections | Left out while Raw writes over all of it | Not seen in game. A guess of 0.1 to 0.2 ms a frame | `OMEGA_RAW_SKIP_RESOLVE=0`, "Test: raw_skip_resolve" |
| The title's own compute queue | On the console eleven kinds of passes run beside the drawing. The runner turns that off as soon as it adds a recording thread, so here all of it waits in one queue. With "Recording threads: Title default (5)" it is on, but for the reflections, which Raw needs on the graphics queue | Not seen in game with Raw, and no gain in a light view on 21 December. A guess of 1 to 3 ms in heavy streets | `LARP_SUBRENDER_WORKERS=5`; `OMEGA_ASYNC_PASSES`, the passes in hexadecimal |
| Gyro aiming | Turning a pad with motion sensors turns the view while aiming | Unit tests only, no real pad tried. Off by default. That the phone in hand is recognised is a guess | `OMEGA_GYRO=0`, `OMEGA_GYRO_PHONE=0` |

**Play tests.** A switch can be measured while the game is simply played: `larp_gpu::playtest`
turns it off, on, on and off within about 20 seconds, so both sides see the same place, and logs a
`play test: round` line with the difference so far and its error. A difference is called one after
eight rounds, once it is 2.5 times its error. The launcher keeps the last 12 play logs and shows
the result on Home. A build made with `OMEGA_PLAY_TEST_DEFAULT` set measures by itself, others need
`OMEGA_PLAY_TEST=1`.

**Live switches (unit tests pass, not tested in game).** Switches and settings can be changed while the
game runs, without a new build: F1 > Advanced lists them as "Test: name", and the runner looks twice a
second at `%LOCALAPPDATA%\Omega\live-switches.txt` (`larp_hle::live`). `switch.water_albedo = off`
holds a switch, `setting.sharpening = 0.6` gives a setting that F1 changes at once another value for
this run. A line taken out gives it back, settings.ini is not changed, and what the file holds at the
start is left alone. The log has a `live switch: set` or `live setting: set` line for each change. A
switch must be a `playtest::Trial` (`live`, or `by_hand` if it changes the picture) and shows once the
code has asked for it. So far: `direct_writes`, `present_queue`, `reflex-sleep`, `water_albedo` and
`copy_waits`. New code still needs a build and a restart. `OMEGA_LIVE_SWITCHES=0` turns it off.

Still open:

- **Textures wait in the layer's own read queue.** In bursts (a fast drive, a turn into a new
  street) a texture waits 0.1 s in the middle and up to 0.4 s, while its read and unpacking take
  almost nothing. `texture arrival` lines show it.
- **Water flickers and looks fuzzy with raw reflections: likely cause found, not judged in game.** The
  title traces one ray a pixel of water in a random direction, so a small lamp is met by a few rays,
  others in every frame. Its own filter (`CS_TemporalResolveWater`) makes up for that: bright rays count
  less, and half of what is shown is the frame before. Raw cuts that past and showed the one ray at full
  light. `rrraw/calm.rs` now does the title's filter for water alone, with a past of its own
  (`OMEGA_WATER_CALM=0`, or "Test: water_calm" in F1). The play log counts it: `water evened out so far`.
  Keeping the rays in a mirror picture (`OMEGA_WATER_MIRROR`) lost in the offline harbour test and is gone.
  Still different from Raw off: Ray Reconstruction gets no motion of what is mirrored.
- **Lamps on night water still fall apart into spots that change every frame (31 December).** Seen in a
  recording from a balcony over the water with `water_calm` on: clearest while the camera moves, in the
  middle distance. Likely cause: the title's numbers hold the frame before to the nine rays around a
  pixel, and a small lamp is met by one ray in dozens, so what was known of it is mostly thrown away.
  `water_steady` looks three pixels around instead of one and keeps 0.8 of the frame before instead of
  0.5 (`OMEGA_WATER_STEADY=0` or "Test: water_steady" in F1 restores the title's filter with `water_calm`).
  In a small simulation without the denoiser, change from frame to frame fell by 60 % standing and
  walking and 30 % turning. The pass costs a little more.
- **Water flicker away from lamps (1 January).** In two places, keeping more ripple detail
  sharpened the picture 3 to 6 % but raised flicker 7 to 17 %. `water_ripples` now defaults off.
  With `water_steady`, `OMEGA_WATER_RIPPLES=1` restores the narrower filter away from lamps.
  Check lamp flicker and trails behind boats.
- **Shadows appearing late in flight** are not explained. All four cascades were drawn in every
  frame, to 159 m (`shadow watch` lines). Ray traced instances whose structure is not built yet are
  left out without a count (`hide_unbuilt` in `rt.rs`), which is the next thing to look at.
- **Hitches.** 117 frames of 60 ms or more in 84 minutes, 95 of them mostly `thin_wait_ms`.

## Anisotropic levels and texture filtering (29 December)

On branch `texture-filtering`. Compiled and unit tested on 30 December (runner tests of `larp-game`,
`larp-gpu`, `larp-hle` and `larp`, launcher tests, policy check). **Not run in the game yet**, so neither
the picture nor the cost has been seen.

What was there already: a switch between 16x and the title's own level (2x to 8x), on by default and
working (the play logs show `16x anisotropic filtering ... on=true` and its four extra samplers).
Only samplers the title already makes anisotropic were raised. **Texture sharpness**
(`texture_sharpness`) moves the level of detail and is unchanged.

- **Anisotropic filtering** (`anisotropic_filtering`, `LARP_ANISO_16`): Off, 2x, 4x, 8x, 16x
  (default) or the game's own. A saved `on` is 16x and a saved `off` still means the game's own;
  the new real off is saved as `none`.
- **Texture filtering** (`texture_filtering`, `OMEGA_TEXTURE_FILTERING`): High also makes the title's
  bilinear and trilinear material samplers anisotropic, at the level above. Off by default. How many
  there are is not known: the log says `a material sampler without anisotropy gets it` if there is one.
- Both apply at the next start. At 16x and at the game's own level the stored pipelines keep their
  identity. Another level makes the pipelines with one of the title's four anisotropic static
  samplers again (45 of 6859 when 16x came in). No translated shader changes.

Expected cost next to 16x on the owner's card. **Estimates, not measured:** 8x and 4x save under
0.3 ms a frame, 2x and Off perhaps 0.3 to 0.8 ms and look clearly blurrier on roads, High costs 0 to
0.5 ms. Measure with the same save and camera, frame generation off.
## Story and Sandbox switches for single mods have not been used in the game yet (30 December)

Each custom mod (`mod-data/custom` and loose files in `mods`) and each VISE plugin, script and
VISE `mods` file has a Story and a Sandbox switch (`ModModes.cs`, `Web/Backend.CustomMods.cs`).
Off renames the file to `<name>.off` before that mode starts. The real launcher was run on
isolated storage with a stand-in for the runner: in Story and after the change to Sandbox, only
the files switched on for that mode were there to load. **No game was started.** To check:

- A mod off for Sandbox is missing there and back in Story, for a custom mod and a VISE plugin.
- `ViceHook.dll` now stays on in a mode where a loaded custom mod is linked against it, also with
  Kerosene off. Such a mod could not load without it.
- ReVIvedMP loads the custom folder with Story's switches.
- VISE's one-folder packages (`packages/<id>`) are not listed: Omega does not put that folder
  beside the runner, so none load.

## Benchmark page (VIrage) has not flown in the game yet (28 December)

The page was tested with a stand-in for the runner on isolated storage: the real
VIrage 1.0.0 package installed from GitHub, a run with made-up frames passed
VIrage's own verifier and was listed, and a refused start, **Stop** and an edited
result each gave their message. The player's saves and settings kept their bytes.
**No game was started.** To check with the owner's go:

- **City flight**, one run. VIrage patches the title in memory as it starts and
  compares every place byte by byte first. No constant in the runner's source
  points at a place it writes, but only a real start proves it. Exit code 22 means
  it refused; the run's `VIrage.log` names the place.
- That the game closes by itself and the story saves are unchanged.
- The full reference, whose 220 km/h part some runners cannot stream in time.

## Speed changes from the maintained fork (28 December)

The speed changes from `fps-vc` were merged (`1c55afaf`). **Not seen in game, no frame rate
measured.** 83 of the fork's speed commits since 22 December, each naming its origin. They are mostly
processor and memory work, so little change in average FPS is expected on a card-bound PC. Two
change behaviour and have switches: `LARP_TRIM_EMPTY_PAGES=0` (empty title memory left in RAM) and
`LARP_RESIDENCY_TITLE_HEAP=0` (title heap at the default priority). The rest have none; going back
means the earlier installed slot.

Left out: 11 that conflict here, and the shader cache warm-start change.

## Launcher: save backups, session reports, bug reports, shared presets (27 December)

Built, and the launcher suite passes (351 checks, synthetic data). On isolated storage with
made-up saves, the real window made a backup, restored it byte for byte and kept a **Before
restore** copy. The session card, comparison and bug report dialog were looked at. **Not yet
checked with a real game run.** To check:

- **Save backups** (`SaveBackups.cs`, `Web/Backend.SaveBackups.cs`): start Story and Sandbox once
  each. A backup appears on the Saves page and the start is not noticeably slower. Restore an older Story
  backup and load it, then restore the **Before restore** one and load that.
- **Last 5 autosaves** (`KeepNewAutosaves` and `RestoreAutosave` in `SaveBackups.cs`): the launcher
  looks for a new autosave every 3 seconds and copies it to `autosaves`. Play past two autosaves and
  check that both are listed, then restore the older one and load it from Load game. The slot is
  written the way the runner writes a new version; the game loading it is **unverified**. Nothing is
  copied while the launcher is closed.
- **Session FPS reports** (`Web/SessionReport.cs`): the card appears after a run and agrees with
  the play log. The parser read a real 3.5 hour log correctly offline. Intervals under 1,500 draws
  a frame are left out to skip menus, which also drops light scenes, so the average leans to busy
  ones. Closing the launcher before the game records nothing for that run.
- **Create bug report** (`Web/BugReport.cs`, `Web/LogRedactor.cs`): a ZIP made offline from real
  logs held no user name, PC name, e-mail or network address. Not tried: the folder picker and the
  Explorer reveal. Known gaps: a name or path wrapped across two lines, other people's names with no label,
  server names without a port, and secrets with no key word or known format.
- **Sharing quality presets** (`Web/PresetFile.cs`): the file checks are tested. Not tried: the
  Export and Import dialogs, and that an imported preset is only added, not applied.

## Fixes by way of Suspect Native 3.2.0 (30 December)

On local branch `suspect-fixes`, over `live-switches`. 3,670 runner tests and the policy check passed
on 30 December. **Not seen in game.** No shader of the title's is
translated again; the replaced ones are made once at the next start.

| Part | What it does | Switch |
| --- | --- | --- |
| Reflections on worn metal | Raw reflections had a hard bound between a ray and the light probes. It goes by roughness and view angle, so the edge slides as the camera moves. The title's own soft change stays now. Fits the torn edge on gold lift doors, not proven | live `soft_reflection_edge`, `OMEGA_SOFT_REFLECTION_EDGE=0` |
| Leaves at night | Leaves lost their light history nearly every frame and flickered under a few lamps. They keep it for eight frames. Fits trees that pulse dark at night, not proven | none yet: the shader is replaced |
| Wet or worn ground without raw reflections | A grain that stood still on the screen moves now, and evens out | none |
| Lamp shadows | Three programs read what other lanes had not finished writing | none |
| Decals | Two programs could read a neighbour's texture. The compiled code shows the lost mark before and not after | none |
| Brightness jumps | The exposure's sums wait for the dispatch that clears them | live `exposure_wait`, `OMEGA_EXPOSURE_WAIT=0` |
| Sun shadows in rooms | Every pixel in place of one in two. Off until compared | live `sun_rooms_whole`, `OMEGA_SUN_ROOMS=1` |

Looked at and not taken:

- **Reflections that break off along a line at 3840x2160**: a rounding fault above 5.6 million rendered
  pixels, so only near native 4K. It needs a change in the shader translator (31 programs made again).
- **Bright squares on rough ground, frayed power cables**: also in the translator, and the first is
  in a filter that raw reflections skip. Worth taking together with the next change there.
- **Lamp shadows read as the square root**: a spot that sees 5 % of a lamp is lit as at 22 %. Seven
  replaced programs and two translated ones have to change together.
- **Trees that vanish before their flat picture, light cache after an option changes**: small changes of the
  title's data. The first is only for the two highest tree qualities.
- **Leaf shapes in ray traced sun shadows**: 20 programs, used only above Low.
- **Breaking glass on RTX 50**: Suspect leaves out pixel program `aad44729dfb5ab59` on two testers' word,
  and windscreens can look odd. `LARP_SKIP_PIPELINES=aad44729dfb5ab59` does the same here if such a crash shows up.
- **Texture cache in the PC's memory**: brings back what a full card dropped. On 16 GB the wait is for the disk
  queue, not for room (see the streaming work).
- **Seven shorter programs for costly passes**: these passes add up to about half a millisecond on an
  RTX 5060 Ti, so the gain would be small. Unmeasured there too.

## Survey of other projects (27 December)

Ported, built and tested offline (4,851 runner tests passed), **not seen in game**: the maintained fork 1.1.3's guards for the frame
pool wait, the frame-stall breakpoint and a missing script list, its title screen kind lookup guard
(`LARP_KIND_LOOKUP_GUARD=0`), and larp's fix that makes a copy wait behind barriers which name no
access (`OMEGA_COPY_WAITS=0`).

Worth taking next, each needing its own port and a look in game: larp `6213241` (a view past a
texture's last level reads black), `9b44792`, `3433829` and `b397d1a` (video memory kept after it was
freed), `ef8cd85`, `528f363`, `93de064`, `65c09fb`, `29ac843` and `47007aa` (lamp and sun shadows,
night lighting), and Fidelity's local light shadow fix (black squares). All GPL-3.0-or-later.
None applies cleanly to this tree.

## Fixes ported from the maintained fork (27 December)

Targeted fixes from the maintained fork (credited in the README), up to 1.1.2 (GPL-3.0-or-later), each commit
naming its origin. Built and tested offline on 27 December (runner 4,844 and
native input 1,974 tests passed). **Not checked in game.**

| Area | Ported | To check in game |
| --- | --- | --- |
| Raw reflections | Ray words survive a present between prepass and cull; Ray Reconstruction stays on across a lone upscaler frame; resolves run in parts at native 4K | flicker and dark frames with raw on |
| Reflection specks and noise | Jitter phases rounded up, NaN guards and a 3x3 firefly guard (`LARP_DLSS_JITTER_32=0` for the old jitter) | specks on polished floors, picture softness |
| Missing or black data | 12-byte buffer views near the start of a copy; hair width table snapshot; 3D mesh dispatch sizes | hair, props |
| Stability and memory | Stale ray tracing scratch returns, idle command list buffers, readback unmapping, submit-ahead lock order, particle dispatch cap | long sessions |
| Frame generation | Paused while minimised, settled before pausing, ordered after async compute | alt-tab with frame generation on |

Not taken: the pipeline first-bind locks (every bind already takes one lock
here), the bright-sample change (water already holds bright samples at its own
limit), the lamp shadow grid fix (the filter it changes is not here) and the
fork's performance series (unmeasured here).

## Crash reporting (27 December)

Exit messages now retain the hexadecimal code and recognized DXGI device
removal reason. A compiler location match is qualified by driver version.
Synthetic logs cover unrelated sites, debug noise and the later reporter
breakpoint. This improves diagnosis only. Neither driver crash is closed.

## Launcher recovery (27 December)

An interrupted move back to default storage could lose its source path
when the player chose to continue. The launcher now retains both paths,
blocks normal startup until completion and verifies the destination.
Checkout updates stop on tracked changes even after fetch. The launcher
suite and offline checkout guard test passed on synthetic data. No owner
storage was moved and no updater was run against a real checkout.

## Repository guard verification (27 December)

The native input tree lacks the runner's nested source marker. Its portable
directory and cache tests accepted paths inside this checkout. Both runtime
guards now also recognize the enclosing `.omega-root`, including for missing
descendants and sibling folders. The full native workspace suite passed
after the change. Keep both markers supported for standalone source copies.

## Reflection specks and motion (27 December)

The previous layer counters sampled water and alpha only. The opt-in
`OMEGA_RAW_PROFILE=1` also measures opaque samples before weighting every
120 calls. Match its serial and bounds to the floor. A smooth sample above
the threshold with at least four much dimmer comparable neighbours can
also represent a real light. No floor capture was available to distinguish
the two. Successful raw stamps now use debug logging. Mismatches and
fallbacks remain visible at info level.

The raw surface chain supplies no explicit reflected motion. The normal
motion path requires hit guides disabled in raw mode, and raw bypasses
both the history ramp and mirror bias. Those switches cannot isolate the
reported raw chrome smear. Check guide reprojection with moving geometry
before changing temporal weights.

## Late detail at driving speed (27 December)

The motion rule can demote an upgrade from resident band 2 to band 0 on
small objects. The optional `LARP_STREAM_SPEED_RULE=step` keeps at least
the current band and grants at least one upward step under zero pressure
with the oldest queued read at most 25 ms old. It preserves larger grants.
Unset restores the title rule. `LARP_STREAM_SCORE=1` separates motion holds,
demotions, pressure and backlog. These count decisions including retries.
Unit checks cover all rising bands and the queue threshold. Compare late
and held seconds per km, demand, bytes, residency and visible arrival on
a fixed drive. The log alone cannot tie a decision to a visible object.

## Raw layer hit repair (27 December)

Synthetic D3D tests reproduced two faults. Missing water and glass hits
could borrow a ray hidden by foreground depth. Glass also stepped one
full-resolution pixel per ray on a half-resolution grid. The optional
`OMEGA_RAW_VISIBLE_WATER_TAPS=1` and `OMEGA_RAW_VISIBLE_GLASS_TAPS=1`
apply the centre visibility test to neighbours and correct the glass stride.
Both default off. The fixtures do not establish the cause of night shimmer
away from edges. Compare the same dock edge and moving panes in base frames.

## Static BLAS experiment (27 December)

`OMEGA_RT_STATIC_BLAS=1` builds non-refittable bottom levels for tracing
in host slabs. Unset it to restore normal placement. `LARP_RT_FAST_TRACE=0`
also vetoes the experiment. Copies keep private storage and a following
top level takes its address snapshot after the bottom levels are published.
Unit checks cover flags, placement and batch order. Compare RT shadow holes,
missing instances, frame time, slab usage, transient memory and budget
headroom before adopting it. No performance result yet.

## Rough raw reflections (27 December)

The optional `OMEGA_RAW_ROUGH_MEAN=1` host pass averages valid, compatible
neighbours on rough surfaces. It fades in from roughness 0.35 to 0.60.
The default uses the original single sample. Synthetic tests cover dark
rays, polished surfaces and material boundaries. Check ground detail and
motion on a matched route before enabling it more widely. This pass does
not address polished floor specks or the separate water layer.

This is the active list for agents working on the runner and launcher. Follow [AGENTS.md](../AGENTS.md) for build, Git, and asset rules. Use [the performance notes](performance.md) for historical results.

## NVIDIA driver crash during a frame generation present

24 Dec 18:44 and 26 Dec 00:01: access violation at `nvwgf2umx.dll+0xb1722b`
(driver 621.47) on the `nv.sl.dlss_g.thread.pacer` thread, inside a present,
with DLSS frame generation at 4x. The `larp-image+0x22106e0` breakpoint that
Windows reports is the game's crash reporter running afterwards.

Mitigation, not shown to stop it: the runner answers "no such function" for
`NvAPI_D3D12_SetFlipConfig`, so Streamline spaces generated frames itself
instead of the driver. `LARP_FLIP_METERING=1` restores the driver's metering.
If it crashes again, try frame generation at 2x.

## Native keys updated to JF 1.5.2 (27 December 2026)

Ported from upstream JF 1.4.1 to 1.5.2: the speed limiter and burnout fixes and its minimum brake,
movement keys no longer zooming scopes, the scope zoom prompt showing its own keys, the mouse fixes
in the pause menu and on the map, the pause menu crash while a save loads, and key pictures in the
key list of the mod's menu (Omega's Kenney art). Left out: support for other launchers (their
native versions and larp-more-better), upstream's own prompt art and its single-picture wheel
prompt, so that pair prompts still follow the device in use. All unit tests pass;
**not yet tried in game**.

## Omega native keys, a fork of JF PC Native Controls (24 December 2026)

`runner/native-input` is JF 1.4.0, updated to 1.5.2 (below) (GPL-3.0-or-later, see its LICENSE) with Kenney glyphs and the
Scroll fix, its own wheel keys (F equips, A / D step through items) and no menu guessing, which
locked input after F1. The runner loads it when Settings > Controls > Omega native keys is on,
which is the default from 4.0.0; see [keyboard and mouse](native-keyboard-mouse.md). The older
keyboard modes are being phased out.
Keys are kept in the mod folder `native-binds`; keys changed in the old JF card are not carried
over. Built and first used in game on 24 December. Since then: left mouse
equips in the wheel by default, ten actions that shared a controller button have keys of their
own, and the wait for held keys after a menu closes is 250 ms instead of 2 s. Those changes are
built and unit tested, **not yet tried in game**.

## Compact FPS line and water guides (24 December 2026)

**FPS at the top** is Off, Compact or Card, and F3 cycles Off, Compact, Simple and Full. The
compact line is built and installed; **no in-game result is recorded**.

**Closed by the owner on 25 December: dark water around the sun with raw reflections on.** It came with raw
reflections (0.9.1, 23 December) and is in upstream 0.9.2 too. The notes below are kept as the record;
it is not listed as a known issue of 4.0.0.

Play logs of a Raw run the owner was happy with (23 December) and one with the dark area (24
December) show the same arming, shaders and refusals.

24 December, on the owner's request: Raw reflections are upstream 0.9.2's again, and Omega's
changes on top of them no longer apply while they are on. The reflection tuning (history ramp, 3x
trace distance) is not started, the polished-metal bias is ignored, and scoped barriers are off
unless `OMEGA_SCOPED_BARRIERS=1`, as upstream has them (FPS cost not measured). Kept: the lock on
pipeline binds against the driver crash. 0.9.2's own Raw changes only act under Wine, so on Windows
the difference is the removed Omega parts. **Not verified in game**: check the porch water by day.

The dark area stayed on that build (its log shows the reflection tuning left out). In every
screenshot it is a disc around the sun's reflection. **Likely cause found:** the water and glass layer pass
(`rrraw/layers.rs`, the same upstream) painted every reflection sample above 48 black, and the sky
around the sun is brighter than that. Such samples are now held at 48 in their own colour. Tested
on the card with synthetic samples; **not yet verified in game**. Check the sun over water by day
and at sunset, and bright lamps on water at night (they are no longer dropped, so watch for specks).

**25 December, on that build:** the owner reports it partly worked, with parts of the sun's
reflection missing. That confirms the cut-off as the cause of the dark area. The likely rest: held at
48, the sky next to the sun is still far darker than it should be. Water is now held at 1024 instead
(`OMEGA_RAW_WATER_LIMIT` sets another limit, 48 is the build before); glass stays at 48. The number
is an estimate, so a profiler writes one `raw reflections profiler` line per layer every 120 frames
to the play log: how many samples are above 48, where they are, the brightest one, and how many were
black before the pass (`OMEGA_RAW_PROFILE=1` now turns it on). Black ones there would be a second cause
ahead of this pass. **Not yet verified in game**.

The two water changes are back at the owner's request, for the far water fuzz and the night specks:
with raw reflections on, Ray Reconstruction is told that water has no colour of its own
(`OMEGA_WATER_ALBEDO=0` turns it off) and gets no brightness bias mask
(`LARP_DLSS_BIAS_MASK=fallback` brings it back). The dark area was there without them.
**Not yet verified in game**.

## Trees dimming and pulsing dark at night (27 December 2026)

Reported on a build with the narrower GPU waits kept on with raw reflections (26 December). That
change is taken back: raw reflections run with the wider waits again, as in 4.0.0, and
`OMEGA_SCOPED_BARRIERS=1` still forces the narrow ones. **The cause is not proven and the fix is not
verified in game.**

Second suspect, older than that build: the log shows about 1.5 to 2 percent of raw frames refused
with "the culled ray words are not the ones of the prepass", and such a frame is drawn without the
raw path. If trees still pulse, look there next.

## Parts of upstream 0.9.2 (23 December 2026)

The new frame limiter, the DualSense features with calls on its speaker, keyboard and mouse
fixes, a keyboard gas ramp and several graphics fixes are in ([port notes](upstream-092-port.md),
with the plan for the rest). All runner test suites pass; **not yet run in game**, and nothing
tried on a DualSense.

## Neural Rendering off for a whole run (23 December 2026)

`nr-session.lock` is written when the model starts and was removed only on a
clean exit or when Neural Rendering was turned off. Any crash or killed
process left it behind, and the next launch ran without the model ("Previous
NR session was interrupted" in the play log) while the menu still showed it
on. Restarting the game brought it back.

The runner now removes the marker once the model has been running for two
minutes, so only an early death blocks the next launch.
`OMEGA_NR_KEEP_GUARD=1` restores the old behaviour. Unit tested; not yet
verified in game: play past two minutes, end the process, and check that the
next launch still has Neural Rendering.

## Upstream 0.9.1 base and the native preview on Main (23 December 2026)

Runner NG is on upstream 0.9.1 ([port notes](upstream-091-port.md)). Native keys are on by
default from 4.0.0; the 23 December preview was off by default. v4.2.0 carries a played runner.
The 23 December line that this base had not been run in game is out of date. Remaining play
checks stay in the later native-keys entries.

## Mouse reaches the game behind F1 with JF controls on (23 December 2026)

The mod reads the keyboard and mouse itself, so the camera, clicks and keys reached the game
behind the start menu and F1. While a menu or the loading gate has the input, its
`GetForegroundWindow`, `GetAsyncKeyState` and `GetRawInputData` imports answer as for a background
window with no key down and no mouse motion
(`larp-hle/src/mod_input.rs`). A key that closes a menu is unread until released. The
mouse wheel is not covered and may reach the game behind a menu.

23 December: the window answer was removed for a while, as a suspected cause of the slow return
after F1. Without it a click on the start menu reached the game again and was taken as Play
(reported 24 December): the mod takes clicks from window messages and only the window answer stops
it feeding them. It is back.

24 December: control still took 3 to 5 seconds after F1, also with the block ending at the close.
Cause, from the mod's 1.3.3 source (`modules/gameinput/launcher.rs`, `Held`): the mod knows the
runner's menu by F10, or by a held key that is missing from the runner's own keyboard reading for
4 polls. It then locks its keys and mouse until a later key shows up in that reading. The runner
hid every key for up to 2 s after F1 closed while anything was held (`SWALLOW_MAX`), which set that
off. A replay of the mod's logic against that grace locks for 2 to 4 s and not at all without it.
**Not fixed.** The planned change skips the grace while the mod is loaded, leaving only the keys that
close a menu waiting for release. It is written but not built, and goes to the work that forks the
mod: there the fork can be told directly when a menu opens and closes.

## JF Native Controls mod card (23 December 2026)

The Mods page installs JF PC Native Controls 1.3.3 (pinned SHA-256) and puts it beside the runner
for Story starts. The mod switches the runner's own keyboard and mouse path off itself, so
Omega's bindings and the native preview do not apply while it is loaded. The switch is off by
default. Fixed the same day: preparing it failed with `Could not link ...mods/native-input` (mklink
took the `/` for a switch), and the switch was greyed out (no `jf` entry in the page's enabled
map). The loader test now covers a nested player folder. The launcher builds and
the installer ran; **not yet started in game**: watch for a refused hook in
`mods/native-input`, and for F1 still opening Omega's menu.

## Native keyboard and mouse preview (23 December 2026)

An optional second input mode with its own actions and keys per situation. On 23 December it
was off by default. Native keys are now the default from 4.0.0
([native-keyboard-mouse.md](native-keyboard-mouse.md)). Built and covered by synthetic
tests. Later native-keys changes still need play checks; see the entries above.

## Chrome reflections streak while driving (23 December 2026)

Reflections of static scenery in a chrome car door smear into streaks while the
car moves and are sharp when it stands. The stage that smears is not identified:
the game's reflection history or Ray Reconstruction. Two switches were added for
the comparison, both off by default and **not yet compiled or seen in game**:

- `OMEGA_RT_DENOISE_RAMP` (1 to 8): the game's history ramp while the reflection
  tuning is on. Launcher: Reflection history length.
- `LARP_RR_MIRROR_BIAS` (0 to 1): adds a current-color bias on smooth, highly
  reflective pixels for Ray Reconstruction. Launcher: Sharper moving chrome.
  Whether model F follows the bias on these pixels is unknown.

Compare a side-on drive past the same scenery, one switch at a time.

## Legacy runner removed (22 December 2026)

The Darner-based runner, its patches, build and launch scripts, CI job and launcher rows are gone.
`Omega Legacy Launcher.exe` gets a copy of the current launcher at the next launcher build, so old
shortcuts start Runner NG. Saves and settings are kept. Files an install of the old runner left
under `%LOCALAPPDATA%\Omega` (`runner`, `darner-source-*`, `darner-target`) are not deleted by
anything; remove them by hand if wanted. Older sections of this file that name its patches are
history. Not yet verified by a launcher update from an older install.

## Current state · 22 December 2026

Omega Runner NG is the default. The photo export and glyph fixes landed.
The grille dots and the sandy mirror reflections are explained: the first is
fixed, the second needs Ray Reconstruction on. Still open are the TV glass
and the elevator panels, dusk sun glare on water, and FPS. Real play on the
RTX 5060 Ti rig is about 23 to 26 base FPS, against the 30 FPS goal of that day.
The current goal is 40 base FPS.

## Game settings gameplay checks

The Game tab uses the runner's locale, camera, and weather settings. Verify
one non-default subtitle language and System default in game. Check first
person, the FOV slider, and the rain override reset on a runner that exposes
the rain catalog entry. No game was launched during the launcher tests.
Also verify each owned-content choice in game with the corresponding purchased
edition or pack; the launcher forwards the upstream store IDs but does not check ownership.
The Game tab now labels those switches DLC 1 and DLC 2, hides a
pack the game files do not carry, and keeps both labels when the DLC search
cannot tell. The Windows launcher was not run on this Linux check.

## Launcher could not check Main (22 December 2026)

GitHub allows 60 anonymous API requests an hour from one address. Once they
were used up, the Nightly update check showed "Could not check Main for new
commits." Stable already fell back to the release pages. The launcher now reads
the Main commit from git's ref list, which has no such limit, and reads Nightly
downloads from the release page when the API refuses. Verified against GitHub
while the limit was used up.

Nightly and CI `runner-build` failed after Main moved to a new runner base,
because the published runner has an older shader cache revision. That is now a
warning, so Nightlies ship the v1.7.0 runner with the launcher built from the
commit until a newer runner is released.

## GitHub builds and the single Nightly (23 December 2026)

The runner's base repository refuses downloads. With the runner's source now in
`runner/source`, the Nightly and **Draft release** workflows compile it
themselves, so neither needs the upstream. Before this change Nightlies shipped
the runner pinned in `runner/published.json` and missed newer runner fixes.
There is one Nightly release that moves to each build ([release](release.md)).
The older per-commit Nightly releases are still there until the owner decides.

CI `runner-build` failed from bd69f416 because a heading here named the
upstream; the heading is reworded.

## VISE on the Mods page (22 December 2026)

The Mods page installs letilav0/VISE and puts it beside the runner only for a
single player start (`tools/omega-launcher/ProxyLoader.cs`). Launcher tests and
a page screenshot passed. Not yet checked: a real download and install, and a
game start with VISE (Insert menu, its controller combo, running with Kerosene).
## Runner NG on upstream 0.9.0 (history)

The base moved from upstream 0.7.3 to 0.9.0 on 22 December, then to 0.9.1.
v4.2.0 carries a played 0.9.1 runner. [The port notes](upstream-090-port.md) list what
changed, what was dropped and what to check in the game. In notes below, patch
numbers under 300 mean the earlier patch set.


## Launcher and Nightly verification still pending

- Verify source fallback once on a real clean Windows PC with missing tools.
  The order of the installs, a declined permission prompt, a pending restart,
  a full drive and a retry pass in `scripts/tests/Test-ManagedSource.ps1`
  with stand-in installers. Microsoft's real installers and the Windows
  permission prompt have not run there yet.
  [Launcher verification notes](HANDOFF-launcher.md#verification-and-open-checks)
- Have the owner verify Chapter 1 Sandbox wording and Kerosene loading in
  Sandbox versus Story. The runner compiled and its graphics catalog ran,
  and launcher tests covered profile defaults. Gameplay remains unchecked.
- The Legacy runner was removed on 22 December 2026
  ([Legacy runner removed](#legacy-runner-removed-22-december-2026)).

## Mod installs in the standalone launcher

Installs and mod updates needed a source checkout, so a downloaded launcher
greyed them out. The scripts now travel inside the launcher. A built EXE
outside any checkout, with empty storage and no Rust or Git on its path,
installed Kerosene 0.14.5-alpha, Meritline 1.7.0, VI-MP 0.3.6 and ReVIvedMP
0.1.169, removed all but Meritline, and updated a VI-MP install marked v0.3.0.
No game was started.

Still open: the Trailer Editor PR Test cannot be installed with Kerosene
0.14.5-alpha, with or without a checkout. One hunk of PR 254 has no match in
`src/vehshop.cpp` (line 806). The card says so and the official Kerosene
stays. Refresh `scripts/kerosene-patches/254-trailer-management.patch` when
the pull request is updated.

## Antivirus blocked a mod update · 22 December 2026

Microsoft Defender quarantined the download of Meritline 1.8.0 (a third-party
mod) as `Trojan:Win32/Wacatac.C!ml`, a machine-learning detection. The
installed 1.7.0 was untouched. The install log reported a checksum mismatch
because the blocked file could not be read, and the automatic mod update
fetched it again every five minutes. The automatic update now tries a failed
release once (`mod-updates-failed.txt` in Omega's storage folder); **Update**
still retries. Compiles; not yet seen against a blocked download. Whether the
1.8.0 file is safe is not verified.

## Unfocused launcher went blank during gameplay

The host's background timer hid the WebView whenever a runner was active
and the launcher was unfocused. That stopped continuous presents but left a
visible WinForms frame with no content. The fix keeps the WebView visible
and pauses only looping page animations. Recheck the visible launcher
during Alt+Tab and with the game window beside it.

## TrueKeys demo startup and title crash reports

The demo recorded a missing resource lookup at title offset `0x3e42541` before
the breakpoint at `0x22106e0`. The roughly 289 MiB allocation failure was in
the crash reporter while it was assembling its upload. Older Story crashes
also reached the reporter after different primary exceptions. Use the first
exception in the title's `crashes.log` to diagnose the run.

The original demo was missing `data/ttdb`. The repaired demo stages all 46
streamed archives alongside `pack` and the package metadata. The owner reached
Story with native controls after that change.

Opening the map in the repaired demo triggered an NVIDIA driver access
violation on the DLSS Frame Generation path. The shader heap setting was
active. The launcher demo starts with Frame Generation off for this reason.
The demo also releases TrueKeys cursor confinement so the runner can receive
mouse movement in F1. Recheck the map, F1 hover and click, and keyboard
navigation on an isolated Story launch.
A WebView2 dry run verified the Mods action, embedded setup script, separate
profile save path and launch environment. The dry run did not start the game.

The F1 pointer and keyboard-focus patch built and passed the runner graphics
catalog check locally. Before publishing the runner patch, open Story in the
isolated demo and verify map open and close, first-key navigation, pointer
hover and click. The interactive native binding editor remains planned.

## NVIDIA driver crash while binding an indirect-draw pipeline

A Story run with NVIDIA driver 621.47 logged exception `0xc0000409`,
fail-fast parameter 7. The matching runner symbols put the failing worker
under `State::bind` at the driver call to `SetPipelineState`, reached from
`execute_indirect`. The startup log says the application's NVIDIA shader
heap setting could not be written without administrator permission.

The built-in `omega.exe nvprofile` command was applied with administrator
permission. A subsequent non-elevated check confirmed the setting on the
active runner. The separate Story crash still needs a long gameplay check.
If it recurs, compare the same workload with `LARP_DEFER_LISTS=0` to isolate
the deferred worker path, and preserve the new dump and corresponding log.

It recurred on 23 December 2026 on the v3.0.0 runner (the same driver offset
was also logged on 20 December on 0.7.3). The dump shows two deferred list
threads inside the driver's `SetPipelineState` at once, one failing fast, and
neither under the per-PSO first-bind lock, so the lock that held only first
binds did not cover it. Every title-list bind now takes one lock.
`LARP_PSO_FIRST_BIND_LOCK=first` restores the first-bind-only lock and `0`
turns it off. Whether the two threads bound the same PSO cannot be read from
the dump. The crash is too rare to reproduce on demand, so this is **not
verified in game**; if it recurs, keep the dump and compare with
`LARP_DEFER_LISTS=0`. The frame-time cost of the wider lock is not measured.

The layer's own passes (indirect-draw checks, ray tracing, copies, filters)
still bound their pipelines without that lock. They now take it too.
The owner also reports a driver crash on the map with Frame Generation on. No
dump or game crash log of one was on the PC on 23 December, so its cause is
**not confirmed**. Binds made inside NVIDIA's own Frame Generation code cannot
be covered by this lock.

## TV and elevator reflection noise

**Reproduced at a bathroom mirror in Omega FPS, and Ray Reconstruction removes
it (22 December).** While a reflection moves across the hazy part of the
glass, that part breaks into sand. Omega Quality shows the same moment clean,
and so does Omega FPS with only Ray Reconstruction turned on. Higher
`reflection_quality` and Omega's reflection tuning do not help, and neither do
the upstream reflection fixes (patches 202 to 204). Ray Reconstruction costs
about 15 % of the frame rate in Omega FPS, so its default there is the owner's
choice. The TV glass and the elevator panels themselves are not tested yet.
[Measurement](performance.md#bathroom-mirror-and-ray-reconstruction--22-december-2026)

A parked car outdoors does not show the fault: while the camera is still, it
changes no more from frame to frame than the open sky does. Patch 158's
camera match is not judged, because the character hid the fender in that run.

The dot pattern in the same car's grille was a separate fault, made by the
extra texture sharpness of patch 149, which is now opt-in.
[Measurement](performance.md#parked-car-before-and-after--21-december-2026)

The owner reported flicker on still TV glass and matte elevator panels,
with visible noise around moving reflections. See the
[reflection stability plan](reflection-stability-plan.md) for stationary,
moving subject, camera-pan and shallow-angle checks. The screenshots
identify test scenes. The latest code audit found that the default RR map
lacks a specular-motion slot, camera and hit guides can have different ages,
and the reduced-resolution hit guide uses nearest-neighbor lookup. A
previous RR run also selected the brightness-based bias mask. These are
separate leads. Check them against the title-only resolve, which is the path
Omega FPS uses with RR off. Run the stationary, motion and grazing-angle
checks before changing either preset.

The console reference establishes the moving highlight and sharp panel
edges on a pickup at a fuel pump as the target. The four Omega Quality
trials loaded the same initial save but did not keep the same angle and
traffic through movement. Title-only bias found no usable title mask.
Keep the current defaults and repeat on a stationary reflective vehicle
or the indoor glass from a matching save. Gate camera input on the
actual playable state and verify the entire pan and its endpoint from
the recorded sequence. [Trial results](performance.md#omega-quality-recording-threads-and-bias-mask--21-december-2026)

A copied Sandbox session now has a Bison Chrome pickup and a Carbonizzare
Red Gloss saved as Kerosene presets. The settled shots and pan show
reflected detail spreading across the chrome while the truck's panel edges
stay clearer. The gloss car supplies a second finish under the same
lighting. Ray Reconstruction logged one brief fallback during setup and
no further denoiser switches through the captured pan. Keep the issue
open. Compare Ray Reconstruction with the title denoiser at the parked
vehicles, using the same route and settled endpoints. Measure recording
threads separately with capture disabled.
[Sandbox baseline](performance.md#sandbox-reflection-baseline--21-december-2026)

The Sandbox RR off/on/off run kept the chrome pickup parked and used a
purple car and red van as the gloss references. Motion softness remained
in both modes. The closest stationary off/on pair did not show a repeatable
improvement in reflected structure. The installed runner keeps the
title spatial filters and history enabled by default in both modes, and
the reflection tuning wrote its values at startup. Test the existing
longer-history switch next with RR held fixed. Interpret it as a combined
history and roughness-floor experiment. Preserve the current defaults.
[Live comparison results](performance.md#live-ray-reconstruction-comparison--21-december-2026)

The history change is now isolated in a scratch runner patch. It can
compare ramp 3 and ramp 5 without raising the roughness floor or changing
ray distance. A separate range override can compare stock and extended
rays after the history decision. The diagnostics build, five targeted tests,
and the 117-row graphics catalog smoke check passed. Before publishing the
runner patch, verify it on the parked-car benchmark and at the TV or elevator.

Ramp 5 reached the parked Bison. The approval service interrupted the
transition, and the later ramp-3 run stayed at the copied player picker
until it timed out. Both settings logged the intended values. Resume at
the ramp-3 side hold and cinematic views, then time a matched pair with
capture off if the reflection comparison shows an improvement.
[Trial notes](performance.md#reflection-history-trial--21-december-2026)

## Omega FPS preset and CPU recording threads

The old Omega FPS preset correctly stored the reflection-tuning switches as
off. It left Ray Reconstruction and Neural Rendering active, and the saved
settings used the default-on RR model and explicitly enabled NR. Omega FPS
now explicitly disables both models and restores title reflection settings.
Switching back to Omega Quality restores the previous model choices. This
preset changes the denoiser and post-processing. Resolution, ray tracing
mode, and frame generation are kept. Launcher fixture verification is in
[the launcher handoff](HANDOFF-launcher.md#settings-categories-and-quality-presets).
The reported difference between Omega FPS and Omega Quality is about
10 FPS. The presets change the model settings and several reflection and
lighting options together. See the
[reflection cost plan](reflection-stability-plan.md#reflection-cost-plan)
for the matched comparisons and the order of work. The per-option cost
remains unmeasured.
The active profile still had the earlier FPS selection with NR on and RR
automatic. Upgrading an older FPS preset is now part of the launch path.

The installed play log also showed eight title recording threads. Both
launcher paths forced that count even though the runner already sizes it
to the effective CPU pool. The launcher now uses that automatic default
(six on the 12-thread test CPU), with a manual override under Advanced.
Compare Auto against 8 using the same scene, graphics options and frame
generation off. Check median base frame time, deferred-list submission
time, and 1% lows before attributing an FPS gain.

Adding recording threads also forces the title's async-compute switch off
because its second recording context would exceed the available track
slots. The title startup enables async compute with the stock five threads,
and the installed title's Series X defaults report it on. **Title default
(5)** in the recording-thread selector leaves that path available. Compare
5 with async compute on against Auto on the same warm route. Verify compute
queue activity, matching draw and dispatch work, shadows and 1% lows.
The two settings change the CPU/GPU workload split, so the stock mode stays
optional. Three runs each in a fixed, light Story view on 21 December showed
no gain (38.4 to 38.8 against 38.2 to 38.5 base FPS). A heavy scene is still
to be compared.
[Results](performance.md#submit-ahead-and-five-recording-threads--21-december-2026)

## GPU dependency snapshot candidate

The GPU submission planner, late blocker check and card-copy planner make
independent copies of the same two in-flight write-range vectors. The
isolated snapshot patch in the sibling `verify-flight-snapshot-202` worktree
shares an immutable view of both vectors per flight generation. Its release
and diagnostics builds passed. `OMEGA_FLIGHT_WRITE_SNAPSHOTS=1` enables the
experiment in that build. The switch defaults to off.

[The two gameplay checks](performance.md#in-flight-write-snapshot-test--21-december-2026)
recorded different camera directions, startup cache states and draw counts.
They established zero ordering violations and zero dropped pipeline work.
They could not establish an FPS gain, so the patch remains in the isolated
worktree. Improve the harness by sending menu confirmation only until the
first gameplay frame and starting the stationary and pan phases relative to
that frame. Use the same warmed manifest for both runs, save a reference
image for each phase and verify repeatability before enabling the option.

## Upstream 0.7 experimental renderer review

[Hotfix 2](https://github.com/larp-more-better/larp-more-better/releases/tag/v0.7.0-hotfix2)
is the newest published prerelease. The upstream report says both hotfixes
reuse the experimental 0.7 shader cache. Omega's pinned runner and its cache
have their own compatibility rules.

- **Test Ray Reconstruction guide lifetime first.** Hotfix 1 reports repeated
  RR-to-SR fallback on 16 GiB cards when guide surfaces share the alias pool.
  Check for that fallback in Omega before porting the targeted lifetime fix.
  Compare the same stationary and panning scenes with RR on, recording guide
  allocations, local VRAM, fallback count and base frame time.
  [Hotfix 1 notes](https://github.com/larp-more-better/larp-more-better/releases/tag/v0.7.0-hotfix1)
- **Compare CPU PGO separately.** The experimental release reports lower CPU
  frame preparation using a warmed profile. Omega already builds a universal
  x86-64-v3 binary with fat LTO. Use the existing PGO handoff for a matched
  benchmark before considering a CPU-specific binary. Its RTX 5090 results
  do not establish a gain for Omega's target profile.
  [Experimental release measurements](https://github.com/larp-more-better/larp-more-better/releases/tag/v0.7.0-experimental)
- **Keep memory and renderer paths independent.** Omega's current generated
  source has neither that fork's direct slab packing switch nor its lighting
  split switch. Its fixes for disabling those paths cannot be applied as
  settings alone. Review a local trim cooldown only if Omega logs confirm
  repeated empty trim work. The older native ray-tile corrections are a
  rendering candidate for RTX 20–40 after checking Omega's existing
  translator output per affected shader. Leave the current runner in place
  until that comparison and a warmed visual test.
  [Stable v0.6.3 release notes](https://github.com/larp-more-better/larp-more-better/releases/tag/v0.6.3)

No renderer changes or gameplay measurements were made in this review.

## Upstream 0.8 performance and reflections review

On 19 December, source review against Main `18e90e36` found two candidates
from the 0.8.0 release. The submit-list vector in `host.rs` clears its
length, then reserves the desired capacity minus the retained capacity. Rust
reserves relative to length, so the estimate may not be fully reserved; the
[upstream fix](https://github.com/skuza-oss/vodka/pull/4159) reserves the
full estimate. This can prevent extra allocations; no FPS gain is established.

The shader translator defaulted `LARP_PINGPONG_EXCHANGE` on. The
[upstream reflection fix](https://github.com/skuza-oss/vodka/pull/2835)
defaults it off after reports of NVIDIA Wave32 reflection trails and an
irradiance-cache slowdown. Omega now defaults it off too (patch 202).
Omega's own runs at a parked car on a Wave32 NVIDIA card showed no visible
difference between on and off. `LARP_PINGPONG_EXCHANGE=1` brings the
shortcut back.

Other candidates from the [0.8.0 release](https://github.com/skuza-oss/vodka/releases/tag/v0.8.0)
include bounded sharded texture-layout caching, recycled command-list resets,
per-block descriptor locks and parallel subrender passes. Compare code and
lifetime/synchronization assumptions before porting each one. The 0.8.1
release is a launcher hotfix with no runner runtime changes. Upstream numbers
are not Omega measurements. Next: port and validate one candidate at a time;
use a warmed, matched native 1080p Series X RT gameplay comparison with frame
generation off, and check visual parity, memory, frame times and dropped work.
No new gameplay or benchmark has been run for this review.
## CPU resource-setup candidates

Patches 172 and 173 adapt two resource-setup changes for an isolated comparison.
Patch 172 reserves the full submission-list estimate after clearing the vector;
`OMEGA_SUBMIT_FULL_RESERVE=0` restores the previous reservation. Patch 173
caches at most four texture layouts in each of 1,024 shards and preserves the
existing mip calculation; `OMEGA_TEXTURE_LAYOUT_CACHE=0` restores the uncached
path. The cache trades a bounded number of RAM entries for potentially less CPU
work; it is not a VRAM reduction. The isolated release runner built and its graphics-catalog check passed; the cache eviction and layout-equivalence unit test passed. Both are unmeasured in gameplay. Compare each
switch independently on the same warmed Series X native 1080p RT save and pan,
with frame generation off, and report FPS, frame time, memory, drops and image
parity. Do not claim a gain until the comparison is repeatable.
## Shadow range bookkeeping candidate

Patch 174 changes the CPU hash used for layer-owned pending and in-flight
buffer ranges; it retains their existing order and synchronization and does
not change render settings. `OMEGA_SHADOW_FAST_HASH=0` restores the original
randomized hash. The latest ordinary-play log contains an occasional 25.6 ms
thin-list wait, but used 4× frame generation and does not attribute that wait
to shadow bookkeeping; see the performance notes. The isolated release build and graphics-catalog check passed, and a unit test matched pending order and in-flight counts across both hash modes. Compare matched gameplay with frame generation off.
This candidate has no measured FPS gain or in-game visual verification.
## Landing-gear glyph

The owner reports the landing-gear prompt shows C although the configured
gear key is G. The effective aircraft gear key sends left-stick click, while the generic
click glyph uses the on-foot C binding. Patch `171-aircraft-gear-prompt.patch`
routes the aircraft click glyph to the effective gear binding only while
piloting; the isolated release build and a default/rebind route unit test passed, but it must be checked in game, including a rebind and the map,
before it is considered fixed.

## Pipelines compile for a long time after Warm-up · 22 December 2026

Warm-up translated the shaders, but the game made its pipelines itself and
held the loading screen until all of them were made: up to 94,000 listed by
earlier runs, of which about 6,000 were ever drawn in play on one PC.

- **Patch 211, start:** the start waits for the needed pipelines only: every
  compute one (2,682), those drawn in earlier runs and those named by a list
  in the runner (`pipeline/make/known_pipelines.txt`, 8-digit key prefixes).
  One worker makes the rest behind the game and pauses below 4 GiB of free
  RAM. `OMEGA_PIPELINE_EARLY_START=0` waits for everything again.
- **Patch 211, Warm-up:** it also makes the game's own compute pipelines and,
  once a run has written its list, the needed graphics ones.
  `OMEGA_PREPARE_PIPELINES=0` turns that off.
- **Patch 210, links:** Warm-up read the screen effects from the title's own
  settings file, the game from the launcher's (`OMEGA_GRAPHICS_FILE`). With
  one of them off, the game did not find those programs. The shader cache
  names also followed the line endings of the runner's sources, so a local
  build did not find a downloaded build's shaders. The output resolution no
  longer discards the list of pipelines already on disk.

The names of the shader cache change once with patch 210, so
`shaderCacheRevision` went from 1 to 2: the installed runner found none of
the new runner's shaders in a shared folder, the new one all of them.

**Tested on 22 December** with an empty cache folder and a copied save
([numbers](performance.md#pipelines-the-start-waits-for-patches-210-and-211--22-december-2026)):
the game found every prewarmed shader and went into the world with 75,981
pipelines still to make. A few draws were dropped for one in the first half
minute.

**Open:** on a PC that never ran the game, Warm-up cannot make the graphics
pipelines yet, because their description comes from the first run. That first
start still compiles about 6,000 of them, and with little free RAM only one or
two threads do it. In the test that took over ten minutes. Running Warm-up a
second time after that start finishes them. Hitches show in the first minute
in the world when a pipeline is needed that was not known.

## Maintain this file

- Add newly discovered issues here with the affected build, profile, symptom, and best known way to reproduce them. Update the existing entry when new captures or logs change the diagnosis.
- Keep an issue open until its verification step passes on the affected profile. Leave the build, test result, and relevant summary metrics in the project notes, then remove the fixed entry from this file in the same change.
- Treat screenshots, captures and logs as evidence. Keep their raw files, game files and saves outside Git. Never assume a successful compile proves that gameplay is fixed.
- Use existing logs and offline tests. The owner performs gameplay checks. Leave a running game alone, preserve saved settings and make visual changes easy to turn off for comparison.

## Optional runner changes need gameplay checks

In offline play, check the simulation option at low frame rates with the switch on and off.

[Unlock DE](https://github.com/kentos-1/Unlock-DE) targets specific runners,
can replace their executable and DLLs, and has redistribution restrictions
on its binary components. Omega Runner NG is outside its support list.
Compatibility with the current modified runner remains unverified.

## Work vehicle arms return to rest

The bucket truck's boom moves briefly, then returns to rest. Similar behavior
was reported on other work vehicles. The keyboard path drops the driver's
Shift/Ctrl lean whenever it recognizes scripted right-stick input. Patch 164
keeps the explicit lean input through that transition. Set
`OMEGA_SCRIPTED_VEHICLE_LEAN=0` to use the original routing. Verify by holding
Shift, then Ctrl, through a full boom movement and checking a second work
vehicle. A physical pad comparison is still needed if the boom resets.

## Update recovery · 18 December 2026

The runner update stopped before compilation because patches 155 and 156
had incorrect line counts and referenced lines that earlier patches had
changed. The [build notes](runner.md#runner-ng-update-recovery) cover the repair.

If a checkout reports “Not possible to fast-forward” after the December 18
credit correction, check `git status -sb`. On a clean `Main` with no local
commits, run `git pull --rebase origin Main` once, then choose **Rebuild**.
Keep any local work separate before updating. Packaged installs are unaffected.

## Update recovery · 15 December 2026

Two PCs stopped at Build the runner on `bd7e1aa0`. Git rejected a blank
line at the end of `start.rs` added by the final hunk of NG patch 91.
The corrected stack `2587eb608205e62d` passed the strict build. See the
[build notes](runner.md#runner-ng-update-recovery). From a failed update,
choose **Retry** to pull the fix. Existing runner slots and caches can stay.

## Discord presence shows the mode and the session · 17 December 2026

The presence now says what is being played (`Story mode`, `Sandbox mode`,
`Multiplayer · VI-MP`, `Multiplayer · ReVIved MP`) and,
for VI-MP and ReVIved, how many players are in; VI-MP also shows the server's
announced name. See [Discord presence](runner.md#discord-presence)
(`patch 127`, launcher environment `OMEGA_PRESENCE_MODE` and
`OMEGA_PRESENCE_LOG_DIR`). Unit tests cover the mode choice, the text, the
address and path filter for server names, both log parsers (on lines from real
sessions) and the log follower. Not yet checked in a live session: the count
against a real VI-MP or ReVIved room, and that Discord shows the new lines.
VI-MP's count is inferred from named players in its log (it has no join line),
so a room where the log lags can be off by one for a few seconds.
Off switches:
`discord_presence`, `OMEGA_DISCORD=0`, `show_server = 0` and
`show_players = 0` in `discord.ini`.

## Resetting ray tracing is buggy · 15 December 2026

The owner reported (15 December, in the project thread): "when resetting
raytracing" there is a bug. No capture or log came with it, so the symptom is
not yet pinned down. Ask for: which control (F1 row, launcher Picture or Home
row, or the frame reset after a Picture change), what was on screen, and
`game-stderr.log`.

What "resetting RT" does in the code (read, not played):

- The hardware RT backend is chosen once. `LARP_RT=off` is read into a
  `OnceLock` in `crates/larp-gpu/src/rt.rs` (`off()`), and the TLAS/BLAS
  state (`READY`, also a `OnceLock`) is made at the first ask. A change of the
  launcher's Ray tracing row writes the setting for the next launch only
  ("Applies on the next launch", `app.js` `preview_rt`). Nothing tears the RT
  state down or rebuilds it while the game runs, so a live toggle of RT cannot
  be expected to reach it.
- RT-related game settings that change in game (`rt_directional_shadows`,
  `rt_local_shadows`, `bvh_quality`, `rt_lod_light_shadows`,
  `rt_dynamic_shadows`) are `When::Now` or `When::Reset`. A `Reset` change
  asks the title for a frame reset: at the next frame boundary the render
  thread commits the settings, gives the alias pool back, re-runs 48
  callbacks that make targets, pools and passes, and builds the pool anew
  (`crates/larp-game/src/settings.rs`, `When`). Acceleration structures kept
  from before the reset (BLAS compaction patches 210/260, kept-BLAS patch 71,
  TLAS caches 47/48/57) are the likeliest place for stale state, so a reset
  while RT is on is the first suspect for missing shadows or flicker
  afterwards.
- `bvh_quality` and `reflection_quality` are listed in the settings table with
  a warning: a crash was reported after changing reflections during play.

Leads, cheapest first: (1) log the RT row of F3 (`Off`, `Hardware requested`,
`Hardware (DXR)`) before and after the reset; (2) repeat with
`DARNER_OMEGA_RT_FAST_TRACE=0` and with ray reconstruction off to split RT from
RR; (3) check `game-stderr.log` for `host ray tracing` lines and BLAS
build/refit counts across the reset. Not fixed: there is no small, obvious
fix with an off switch yet, and the symptom is unconfirmed. See also
[the debug settings map](debug-settings-map.md).

## Older reports, not confirmed fixed

Full notes: [issues up to 15 December](archive/issues-2026-12-08-to-15.md). Search that file for
the words in bold here; do not read it whole. No status was changed by the move.

- **Controls remain broken in the owner's current gameplay**
- **Heavy scenes miss the 30 base-FPS target**
- **ReVivedMP had no Mods-page load switch**
- **Runner NG warm-ups showed "Summary unavailable"**
- **Mod Load switches showed a default**
- **ReVIvedMP ignored the selected keyboard bindings**
- **ReVIvedMP's Host and Join started another layer**
- **Start-menu tiles**
- **Single Player page (patch 82, not yet seen in game)**
- **DLSS Neural Rendering compatibility return — port plan**
- **Runner NG start screen and input**
- **Runner NG keyboard layout**
- **Prompt glyphs in general (Runner NG on upstream 0.7.3, patch 73, not played)**
- **X in a carjack fight (patch 76, from the 15 December 07:36 play log)**
- **Glyphs from the bind in force, and the fist-fight block (patch 78, not played)**
- **Game HUD shortcut**
- **Fixed-wing throttle**
- **Repeated title setup in Kerosene MP**
- **Multiplayer play time**
- **Brief black screen**
- **Runner NG display freeze**
- **First-person exit plays a water sound**
- **D-pad Right prompts advertised G for unrelated actions**
- **T as a second D-pad Right key**
- **Phone photo exports and Photo Studio**
- **Legacy Kerosene Multiplayer**
- **Omega Runner NG follow-up**
- **VI-MP first installation**
- **upstream runner migration**
- **V557 moving vehicle reflections, light flicker and fast travel**
- **Rare red or white flashes and palm loss on V552 (12 December)**
- **Delayed reflected and streamed detail**
- **Freeze after the trainer's "Give the largest weapon collection" (V473, 11 December 10:55**
- **Foliage that vanishes for about a second while Windows cuts the card's budget (same run)**
- **Black squares around characters' heads (same run, not diagnosed)**
- **City (VC) lag that grows over a session, CPU side (V483, 9 December 23:07, 2.5 h**
- **City (VC) lag that grows over a session, GPU and memory side (same V483 run)**
- **Thin lists cause the foliage flash**
- **BLAS compaction could read sizes the card never wrote (11 December, patch 260)**
- **Button prompt search read all memory at every start (11 December, patch 261)**
- **Hard outlines and a dark "mirage" patch on the road with neural rendering (10 December)**
- **Flicker, 11 December status**
- **Trees still flicker on V464 (8 December, 21:26 session)**
- **Slow opening cinematic and lag that lasts until the map (8 December)**
- **Preload never saves its pipeline library (fixed by patch 140)**
- **Foliage buffer refresh**
- **First release install outside a checkout**
