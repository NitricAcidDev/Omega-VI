# Omega VI current issues

## Crashes after hours of play, and on focus changes with frame generation (30 December)

**Game heap full.** The two crashes after 5 h 10 min (29 December) and 6 h 13 min (30 December), both mid-mission, are the
title's own break (`0x4fac3c0` gets no memory, `0x2219620` stops on int3), not the driver or PC memory: its crash
report says "Game Virtual" 1,225.7 of 1,228.9 MB, against 922 to 1,067 MB in eleven crashes within the first hour.
The heap is fixed at start from a table (`0x6186250`, rows of 0x50 bytes, Series S then Series X; entry 0 is the game
heap, 1,162 and 1,172 MiB). The runner now adds 512 MiB to both rows before the title runs
(`LARP_GAME_HEAP_EXTRA_MB`, 0 keeps the console's size). Left to check: whether the heap grows steadily (a leak that
only takes longer to fill) or levels off; a per-minute log of its use would tell.

**Driver access violation with frame generation.** `nvwgf2umx.dll+0xb1722c` on Streamline's pacing thread while
presenting (24, 26, 27 and 29 December; flip metering was already off). On 29 December it came 3 s after six focus
changes in 90 s, each of which turned DLSS-G off and on again without the settling that the ordinary off path does.
Focus regained now keeps DLSS-G running and only restarts its history (`LARP_DLSSG_FOCUS_REARM=1` restores the
re-arm), and every re-arm settles first. Left to check: no crash while another window takes focus during play.

**Fail-fast in `SetPipelineState`** (`nvwgf2umx.dll+0xfd8ab9`, 30 December 13:18 after 8.5 min; 8 to 24 December
before). Every layer bind already takes one lock, so the binds left that can meet a title-list bind in the driver are
the ones NVIDIA's DLSS, Ray Reconstruction and frame warp record into our lists. Their evaluate calls now run under
the same lock (`LARP_PSO_FIRST_BIND_LOCK=0` turns all of it off). Not proven: the 30 December dump was gone, pushed
out of the PC's ten-dump crash folder by another program's crashes. Binds inside Streamline's frame generation present
are still not covered. Left to check: no recurrence over several sessions, and the frame time with the wider lock.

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
- **Water still flickers and looks fuzzy with raw reflections.** Raw turns off the title's own
  filter. Ray Reconstruction was also told the sky's distance for every water ray; that is right now
  (`OMEGA_WATER_HIT=0` for the old way), but it made no visible difference in the offline harbour test.
  Keeping the rays in a mirror picture over frames (`OMEGA_WATER_MIRROR=1`, off) lost there: blurrier than
  the single rays, 8 % less flashing with a still camera and 23 % more with a moving one. The test,
  `rrraw_the_harbour_through_ray_reconstruction`, does not show the flicker of the game, so the cause is
  still open. Next: compare the guides the title gives (its water normals have a random part).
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

On branch `fps-vc`, installed for a test, **not seen in game, no frame rate measured, not on
Main**. 83 of the fork's speed commits since 22 December, each naming its origin. They are mostly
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

Runner NG is on upstream 0.9.1 ([port notes](upstream-091-port.md)), with the native keyboard
and mouse preview merged (off by default). All test suites pass and the runner builds; **not yet
run in game**. Check the list in the port notes first. Going back: build the commit before
the merge.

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

An optional second input mode with its own actions and keys per situation. It is off by
default; turn it on in F1, Controls, Keyboard and mouse mode. Built and covered by synthetic
tests, **not yet tried in game**: no context is verified by play. Detail, the action
comparison, known gaps and rollback are in [native-keyboard-mouse.md](native-keyboard-mouse.md).
Next: the owner tries movement, camera and menus, then on foot, phone, wheel and driving.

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
RTX 5060 Ti rig is about 23 to 26 base FPS, against the 30 FPS goal.

## Game settings gameplay checks

The Game tab uses the runner's locale, camera, and weather settings. Verify
one non-default subtitle language and System default in game. Check first
person, the FOV slider, and the rain override reset on a runner that exposes
the rain catalog entry. No game was launched during the launcher tests.
Also verify each owned-content choice in game with the corresponding purchased
edition or pack; the launcher forwards the upstream store IDs but does not check ownership.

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
## Runner NG on upstream 0.9.0, not played yet

The base moved from upstream 0.7.3 to 0.9.0. Every test suite passes, but it
has not been checked in the game. [The port notes](upstream-090-port.md) list what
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
- Clarify whether unifying runners means the pinned and standalone update
  paths, which now share the Stable installer, or removing the separate
  Legacy runner. Keep Legacy changes outside scope pending that decision.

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
## Safe Exit stopped appearing · 23 December 2026

The owner reports that the in-game safe quit no longer works. Two causes, both
from the 21 December change that switched optional mods off by default:
SafeExit's default went from on to off (a setting never touched reads as off),
and with Kerosene off in Story the launcher renames `ViceHook.dll` off, which
SafeExit needs for its prompt and save. The latest play log loaded neither.
The default stays off; the launcher now keeps an installed ViceHook on while
SafeExit is on. Not built or tested in game yet.

## Landing-gear glyph and Safe Exit on the map

The owner reports the landing-gear prompt shows C although the configured
gear key is G, and that Safe Exit can be heard but is hidden behind the pause
map. The effective aircraft gear key sends left-stick click, while the generic
click glyph uses the on-foot C binding. Patch `171-aircraft-gear-prompt.patch`
routes the aircraft click glyph to the effective gear binding only while
piloting; the isolated release build and a default/rebind route unit test passed, but it must be checked in game, including a rebind and the map,
before it is considered fixed.

Safe Exit v1.0.1 uses ViceHook's `drawImage` overlay API, not an Omega-drawn
menu. The mod submits its menu from a ViceHook script loop. ViceHook source says the pause menu holds scripts, a likely explanation for the sound without a visible menu; this still needs in-game confirmation. Do not
alter saving or close the map automatically as a speculative fix. Inspect the
ViceHook drawing/composition path, then check confirmation and Save & Exit from
both gameplay and the pause map. No in-game validation has been performed.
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

In offline play, check SafeExit's close
prompt and save flow with ViceHook available, and check the simulation
option at low frame rates with the switch on and off.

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

## High priority

**Controls remain broken in the owner's current gameplay.** After the latest
runner input changes, the owner confirmed “all changes don't work” and then
that keyboard sprint and jump still do not work. No in-game verification has
closed this. Reproduce and inspect the native-action routing before changing
glyphs alone. Open reports: Shift sprint and Space jump; Enter confirm and
Space/Enter to select or equip in the phone and weapon wheel; Ctrl/C crouch;
radio station up/down on scroll wheel; correct R/Q prompt during menu close;
vehicle X sending native X and Space sending A; contextual Break Open; and
correct native glyphs. Preserve M for map, Tab for weapon wheel, Q for cover,
Shift for sprint, Space for jump and Enter for confirm. Check menu, phone,
wheel, dialogue, on-foot and driving paths separately. The v658 launcher
release changed no runner patches, so it cannot resolve these reports. Keep
this issue open until the owner verifies each affected action in game.

15 December diagnosis (Runner NG, read from source and the last play log, not
played). The 14 December driving and radio-wheel fixes were `runner-332` and
`runner-333`, which patch the Legacy (Darner) runner only; the Runner NG build
applies `runner/patches/*.patch` alone, so neither reached the default runner. In Runner
NG, Space jump, Shift sprint and Ctrl/C crouch go through native actions
(`INPUT_JUMP`, `INPUT_SPRINT`, `INPUT_DUCK`), and patch 64 skips all three, plus
the Space handbrake in cars, whenever the title's patched
`INPUT_GAME_MENU_ACCEPT` mapping reports active. The play log shows that mapping
active at bind time together with `INPUT_JUMP`, so it can be active in ordinary
play, which would leave exactly the reported keys dead. Patch 67 stops that
mapping from blocking the on-foot keys and the handbrake
(`OMEGA_FOOT_KEYS_UNGATED=0` restores the old gate), sends X as pad X while
driving when no binding claims the X key (`OMEGA_DRIVE_X=0` turns it off), and
logs `native actions: menu accept context changed`, `first key press sent` per
action, and the first 30 `mouse wheel notch` lines with the UI mode, radial and
stick context, for the radio-wheel report. Trade-off: while the phone is open,
Space now jumps instead of selecting; Enter still selects. To check: on foot
press Space, hold Shift while moving, press Ctrl and C; in a car press Space and
X; open the radio wheel and scroll both ways, then send `game-stderr.log`.

Patch 70 (15 December, the owner asked for native input where possible with
a fallback for minigames). Space also feeds the native `INPUT_GAME_MENU_ACCEPT`
action, as Enter does, so it confirms wherever the title has that action
active (phone, menus, wheels) and still jumps on foot; the title picks which
action applies (`OMEGA_SPACE_CONFIRM=0` keeps Space to the weapon and item
wheels). In minigames and locked-camera vehicle scenes, where native actions
may not be read, Space, Shift, Ctrl/C and Enter press the emulated pad (X, A,
LS, A) instead (`OMEGA_MINIGAME_PAD_FALLBACK=0` turns this off); the log
records `minigame pad fallback changed`. Not yet played. To check: Space and
Enter select in the phone and pause menu, Space still jumps on foot without
opening anything, and keys still work in a minigame such as lockpicking.

**Heavy scenes miss the 30 base-FPS target.** The owner wants a
locked 30 base FPS everywhere at native 1080p (Series X, hardware RT, DLAA,
frame generation off), heavy scenes included, with 1% lows near 30 as a
pass/fail measure; second target 28–32 at 3840×2160 output with DLSS Quality
(2560×1440 render). The 15 December matched baseline (see
`docs/performance.md`) on the build before the upstream 0.7.3 rebase measured
28.0 base FPS, 1% low 26.3 at 1920×1080 native and 19.1, 1% low 18.3 at
3840×2160 Quality, with the GPU 99 % busy and about 4 ms of CPU preparation a
frame. A single unmatched run on the 0.7.3 build gave 31.9 base FPS, 1% low
28.2; its first two runs sat on the start screen past a 10-minute boot
timeout, so warm the 0.7.3 shader cache and repeat matched runs before
claiming a gain. Heaviest known scenes (city driving at 7,000–9,700 draws,
the opening cinematic, the beach, dense foliage) are not covered by the
unattended walk. Do not lower quality or add a cap to mask a bottleneck.

The 19 December full session on the current runner had median base FPS of
19.2 at 8,000–9,999 draws (52.1 ms) and 17.9 at 10,000+ draws (55.7 ms).
DLSS initialized at 1920×1080 render → 1920×1080 output with Ray Reconstruction
and Neural Rendering evaluated. Frame generation was set to 4×. The sampled
pipeline backlog and VRAM counters do not explain the slowdown. Two saved
native 1080p traces with frame generation off show 96.5–99% GPU utilization,
about 6 ms for Ray Reconstruction, and only 2.4–3.2 ms of total graphics
queue gaps. The next check is a current-build GPU timing capture of the heavy
scene with frame generation off and matched quality settings. Use the
[performance notes](performance.md#saved-native-1080p-gpu-timing-captures)
for the frame-time breakdown and repeatable comparison conditions.

The 19 December diagnostics capture used a 9,944-draw median workload
at 1920×1080 render → 1920×1080 output with DLAA, hardware RT, RR, NR and
frame generation off. It measured 15.8 base FPS and a 10.5 FPS 1% low.
The warmed pipeline queue was clear. Ray Reconstruction took 6.70 ms and
Neural Rendering 4.85 ms. The graphics queue waited around 10.3 ms for
CPU submissions, and the configured ordered submission worker could not
be verified at the same draw load. Leave it off by default. Compare the
same heavy view without per-pass diagnostics, then investigate why the
title's command-list submissions reach the GPU late. See the
[heavy-save capture](performance.md#native-1080p-heavy-save-capture--19-december-2026)
for methods and test results.

The [heavy-scene code audit](fps-revamp-plan.md#heavy-scene-code-audit--19-december-2026)
found that the title's submission call waits for all thin-list translations
before either early native sends or the optional submission worker can start.
The late trace also shows one texture readback blocking a candidate split per
frame. The guard preserves exposure read timing. Next, measure first-ready
and last-ready native lists with the same release-build workload, with and
without detail timing. Prototype earlier sends only for a dependency-closed
prefix once the trace confirms a useful overlap. Keep readback publication
at the whole-call tail. Recheck matching frames, flicker and fences before
shipping. This supersedes the earlier assumption that the GPU is the limit
in every heavy scene.

The [late gameplay log](performance.md#short-late-gameplay-log--19-december-2026)
on the installed release shows about 19.6 base FPS in dense gameplay at
native 1080p. In logged hitches, command-list translation/wait time and
Reflex sleep were the largest CPU-side counters. These counters overlap.
Frame generation was active, and pipeline drops remained zero. First
isolate pacing in a matched, warm release-build run with frame generation
off. Change only Reflex Boost versus Off and compare input latency too.
If recovery is small or the GPU remains starved, run the submission
trace with `LARP_THIN_TRACE_MS=2`. It already reports inline translation
time, wait time and the last-to-finish recording. Add first-ready
timestamps only if that trace cannot establish whether a ready prefix
waited for the tail. Keep hardware RT, render and output resolution, DLAA,
RR and NR fixed. No new benchmark or renderer change was made here.

**ReVivedMP had no Mods-page load switch.** It now has a persistent `Load ReVivedMP`
toggle like VI-MP and the other mods. Off leaves its installation and data in
place and blocks Host or Join. Verify the toggle state and disabled launch
button in the installed launcher after restart.

**Runner NG warm-ups showed "Summary unavailable".** Runs that finished
(for example 25,758 of 25,985 shaders prepared, 227 skipped) were recorded
without counts. The runner's `prepared` line parsed fine; the launcher read
`shader-stdout.log` while its own writer still held it open, and
`File.ReadLines` failed with a sharing violation. It now reads with write
sharing, and a Runner NG summary says "skipped" instead of "could not
translate". Runs saved before this fix keep their old text. Cancelled is
still decided by the launcher's cancel or the runner's `cancelled` state.
Verify the next finished warm-up shows its counts in Recent runs.

**Mod Load switches showed a default.** The owner reported (15 December) that
the Mods page's Load VI-MP row had the reset-to-default arrow and the changed
dot, as if a mod switch had a default to go back to. Every mod Load switch
(ScriptHook VI trainer, Kerosene, VI-MP, ReVIvedMP, Meritline) is now marked
`noDefault` in `ui/app.js`, so it shows neither. The saved value and the
first-run state are unchanged. Launcher compiled; verify on the Mods page that
no Load row shows the arrow or the dot in either position.

**ReVIvedMP ignored the selected keyboard bindings.** The launcher supplied
`LARP_MNK_BINDINGS`, but Omega Runner NG reads `DARNER_MNK_BINDINGS`. Both the
normal Runner NG launch path and ReVIvedMP now pass the runner's setting and
the active profile's `bindings.ini`. Verify in a ReVIvedMP Host or Join session
that the configured keys and their prompts match the standard Omega controls;
compile success alone is not verification.

**ReVIvedMP's Host and Join started another layer.** ReVIvedMP keeps its Layer
folder in its own `launcher.toml` (`larp_root`, plus an optional `layer_exe`),
so a folder chosen or found in its Settings > Game (another emulator in the
reported case) won over Omega's `revived-mp\data\runtime\CNF-Larp` adapter and
the game started without Omega Runner NG or its settings. On every open from
Omega (Mods card or the start-menu tile) the launcher now writes `larp_root`
to the adapter folder and the console to match Omega's, and removes
`layer_exe`, `saves_data` and `shaders_dir`, so Host and Join go through the
adapter's `series-s.cmd`/`series-x.cmd` with Omega's environment. All other
ReVIvedMP settings are kept. Off switch: `OMEGA_REVIVED_LAYER=0` in the runner
settings file. The rewrite was unit-tested on a copy of a real `launcher.toml`
and the launcher compiled; verify in ReVIvedMP's Settings > Game that the
Layer folder shows the CNF-Larp adapter and that Host or Join starts Runner NG.

**Start-menu tiles.** Local tile artwork was removed from the launcher on
22 December 2026, so every PC draws the built-in tiles. The default
start menu (patch 69) now draws
every home tile like the GitHub tile: purple Continue with a play mark, the
Fluxer symbol, an orange multiplayer tile with two people, and a blue Settings
tile with a wrench (`OMEGA_START_ICONS=0` brings back the sun and skyline).
Patch 75 adds a green REVIVED tile (two people) beside VI-MP. The launcher
passes `OMEGA_REVIVED_MP` as `1` (installed and on), `off` or `0`; when ready,
choosing the tile closes the game with a `revived-mp` request and the
launcher then opens ReVIvedMP's Host or Join. Off or missing, the tile says
so and cannot be chosen. It replaces the "no multiplayer mods" tile. Rendered and unit-tested
offline. Verify the built-in tiles in game after the removal.

**Single Player page (patch 82, not yet seen in game).** The big home tile is
now SINGLE PLAYER (one-person mark) and
opens a page with STORY (book mark) and SANDBOX (cube mark). The launcher
passes `OMEGA_SINGLE_MODE` (`story` or `sandbox`) and `OMEGA_SOLO_SANDBOX=1`
when Sandbox can start. Choosing the mode the run already plays continues it
(as Continue did); the other one closes the game with a `single-story` or
`single-sandbox` request and the launcher starts it again in that mode.
Sandbox keeps its own saves in `%LOCALAPPDATA%\Omega\sandbox-single\<title>\saves`
(only `OMEGA_COOP_SAVE_DIR` changes; title storage, settings and mods stay the
story's). The first Sandbox start copies the chapter one save from
`kerosene-mp-chapter1` (or the story's matching checkpoint) there. Delete that
folder to start Sandbox over. The launcher's Play always starts Story.
Rendered and unit-tested offline.

**DLSS Neural Rendering compatibility return — port plan.** Omega's current
runner and launcher accept a user-supplied NVIDIA-signed `nvngx_dlssnr.dll`.
That path cannot use the additional openNR compatibility runtime described by
upstream v0.7.3 (`8ae22b0`). Before implementing, compare only its NR runtime,
component installer and settings wiring against Omega's current runner; do not
merge the whole upstream release. Keep the native NVIDIA-signed path for RTX
50 separate from the RTX 20/30/40 compatibility path. The latter must use the
upstream SHA-256-pinned file in its own runtime directory, require native
Windows and the documented 610.88+ driver, and never weaken system-wide
Authenticode checks or use an OptiScaler proxy. Do not put runtime DLLs in
the repository. Keep NR off by default and report a distinct reason when a
runtime is missing, its hash/signature fails, the GPU/driver is unsupported,
or NGX does not offer `DLSSNR.Available`. Add the optional download to Get
Runtimes only after reviewing its source and checksum, extracting only the
verified DLL, and installing it with rollback. Preserve the existing F1
strength setting and verify that NR off leaves normal upscaling, Ray
Reconstruction and frame generation unchanged. upstream calls this path
experimental; its v0.7.3 reports include both a compatibility-loader
verification failure on an RTX 3080 Ti and a white/gray veil report on an
RTX 4090. Recheck those upstream issues and do not treat the port as ready
until the owner verifies supported hardware. See the [v0.7.3 release](https://github.com/skuza-oss/vodka/releases/tag/v0.7.3), [verification issue](https://github.com/skuza-oss/vodka/issues/2339), and [image-quality issue](https://github.com/skuza-oss/vodka/issues/2323).

**Runner NG start screen and input.** The owner reported the sun continuing
below the horizon and delayed hover on start-screen buttons. The waterfront
now clips the sun at the shoreline. The focus outline is composed separately
from the cached scene where supported. Check hover during shader preparation
and the Continue crossfade, and check the F1 tab outline and mouse sounds. F1
now queues the wheel sound only when the first visible row changes. Check
short pages, both ends of a long page, and scrolling within a long page. A headless test covered no-op wheel
input at both ends and genuine scrolling. The F1 footer buttons now fill
with their accent color on hover. Check the four buttons and their click
targets in the installed runner.

**Runner NG keyboard layout.** Shift and Enter were grouped under
controller A. The new defaults give sprint its own Shift binding and
use Enter for confirmation, with IJKL for right-stick fallback. Verify
story sprint, menu confirmation, and minigame input in the next build.
Kerosene MP's old start-screen modes are now retired from Runner NG while
its installed files and save folders are preserved. Verify the old tile is
absent, legacy launch requests are blocked, and the existing story menu is
unchanged. ReVIvedMP is the replacement path described under Launcher
follow-ups; Host/Join gameplay and save isolation still need owner verification.
The F1 menu now opens with keyboard focus on its tabs and anchors the
mouse at its current position. A stationary cursor cannot select a row.
The tab outline and row highlight follow keyboard focus. Verify the first
arrow press after opening F1 with the pointer over a row. Incorrect in-game
glyphs in other contexts remain open. The weapon-wheel keyboard prompts
now follow the movement keys used to cycle weapons. The runner routes
Space and Shift to the named Jump and Sprint actions where available and
supports the active dialogue buttons while focusing on someone. E is a
rebindable vehicle horn and Q retains the RB gesture. Verify these inputs
in gameplay with both controller layouts. The owner reported Ctrl crouch,
wheel confirmation, and the RMB text prompt again. The next runner can route
Ctrl and C to a discovered native crouch control with a stick-click fallback.
R switches Weapons and Items. The owner reports that Enter and Space also
fail on phone and other game menu actions. Runner NG separates Shift from Enter, but it suppressed
Enter's virtual A in the world and suppressed Space's virtual X while native
Jump was bound. The title's input reference assigns item equip to
`INPUT_GAME_MENU_ACCEPT`. Patch 64 routes Enter directly to this action
while its patched mapping is active. In that context Space can send its
mapped secondary button, or Accept in the equipment wheel. Verify phone
Select and Reminders, equip with both keys while holding Tab, and Space
jumping after release and another press. Check sprint independently.
The owner also reports that mouse-wheel up/down does not change radio
stations. The window handler only routed wheel input to the radial selector
while camera capture was active, although opening that selector can release
capture. Patch 333 routes wheel events whenever the radial selector is open
and accepts those notches without requiring capture. The patch applies after
the driving-controls patch; verify station changes in the live radio wheel
with wheel up and down, then confirm ordinary menu scrolling is unchanged.
The full Runner NG patch stack applies to upstream v0.6.3 and passes a
Windows x64 Cargo release build. Patch 332's fallback initially referenced
`driving` before its declaration and used a stale hunk offset after earlier
patches. It now checks the driver seat directly and applies at the correct
stack location. On 14 December, the installed runner was V647 (`ef37ed7`),
before the driver fallback and radio-wheel commits; its latest play log was
V560 from 13 December. Current Main was built and installed as V651
(`c1e4a99`); the build's frame-generation startup probe exited successfully.
The game was not opened. Verify driver Space → A and X → X, radio-wheel up and
down, prompt glyphs, and the other input mappings in gameplay before closing
these checks.
Mouse prompts now import the CC0 Kenney PNGs supplied by the v0.8.11
controller-icons mod. Single directions use the corresponding arrow from
the pair. Build 86338797a7de7cee passed 67 prompt tests. The generated masks
match all 17 variants at upstream's GFx alpha cutoff. Verify click, scroll,
and movement art in gameplay, including
the middle-click Inspect prompt. Dialogue caps display R for Greet and
Pet, F for Antagonize and Scold, and E for Rob. When Greet and Pet are both
offered, tapping R greets and holding R pets. The old glyphs briefly
flashed when right-click was released. The source switches prompt styles as
soon as focus ends, which can expose the old caps during the fade. Patch 64
keeps the dialogue caps for up to 300 ms after release. Verify the shown
keys and all three actions in game, then release right-click and check that
the old caps stay out of the fade.
The Kerosene MP Break Open prompt showed Space and did not act on it. The local ScriptHook input database identifies a contextual X control
separate from Jump. Pressing X sends the native contextual X action while
its mapping is active, and the prompt shows X. The contextual action takes
priority over the X shortcut for switching shoulders. Check that X opens
the Staff Only door, Space jumps, and F still enters vehicles. On the first
native dispatch the log records `X sent to INPUT_CONTEXT_X`.
15 December, patch 68 (read from source, not played). On foot, Space only
reaches the native `INPUT_JUMP` source: while Jump is bound the virtual pad
never presses X, and the X key reached `INPUT_CONTEXT_X` alone. Any other
prompt the title puts on the pad's X button got no input from either key, and
nothing confirms that Break Open is `INPUT_CONTEXT_X`. The 14 December log also
shows the `INPUT_CONTEXT_X` mapping active on the start screen, so the X key
cap could replace Space on Jump prompts too. Patch 68 finds the pad button
`INPUT_JUMP` reads, binds every other control on that button to the X key on
foot (Space still jumps only), and shows the X key cap only while one of those
mappings is offered: a mapping active since the first scan does not count.
`OMEGA_CONTEXT_X_ALL=0` returns to the patch 57 behaviour. Log lines:
`contextual X follows the pad button INPUT_JUMP reads`, `contextual X control
found on the pad's X button` (control hash) and `contextual X prompt changed`
(the hash of the prompt's control). Check X on the Break Open door, Space jump
beside it, and that a Jump prompt shows Space; if Break Open still fails, the
hashes in `game-stderr.log` name its control.

**Prompt glyphs in general (Runner NG on upstream 0.7.3, patch 73, not played).**
The owner asked for prompts that follow what the game offers and the last
device used, never random or stale caps. Two general causes, read from
source. First, a key cap came from the bindings' pad line, not from the key
Omega's input path actually presses that button with: on foot A showed Enter
although Enter never presses A there (Shift sprints), and the routes added for
focused dialogue (R, F, E), contextual X (X), the weapon wheel (A/D for
LT/RT, R for RB) and X while driving never reached a prompt. The 0.7.3 port
also dropped the earlier Omega wheel, dialogue and context X looks. Patch 73
adds seven route caps to the icon movie and, each poll, picks per button the
route the input path takes, beside upstream's on-foot and driving layouts.
Second, the device switch re-noted a held pad trigger or a resting stick past
the threshold on every poll while mouse motion noted the keyboard, so prompts
could swap looks frame by frame, and a held key kept the keyboard look. Now
only a new press of a button, direction or key switches the look.
`OMEGA_PROMPT_ROUTES=0` restores both. Each gameplay icon now holds 25 looks
instead of 18. Check on foot (A shows Shift, X shows Space, X on Break Open),
holding focus on a person (R, F, E), the open weapon wheel (A, D, R), driving
(X), and that resting a pad while using the mouse no longer flickers prompts.

**X in a carjack fight (patch 76, from the 15 December 07:36 play log).**
Patch 68 took "the pad's X" from the first mapping of `INPUT_JUMP`, which was
an inactive one on A (`source=0x3006`). The X key then pressed 28 A-button
controls, `INPUT_CONTEXT_A` among them, and none on X, so X could not fight
back while stealing an occupied car, and the prompt routes' contextual X cap
followed the wrong button. Patch 76 reads the button from the active mapping of
`INPUT_CONTEXT_X`, else of `INPUT_JUMP`, and waits for one to be active.
`OMEGA_CONTEXT_X_SOURCE=0` restores the old pick. The log line `contextual X
follows the pad button INPUT_JUMP reads` should now show `source=0x3007`.
Check X in a carjack fight and on Break Open, and that Space still jumps.

**Glyphs from the bind in force, and the fist-fight block (patch 78, not played).**
Every key cap is drawn once, from the keys bound at start. An F1 rebind or a
saved `bindings.ini` changes the keys while playing, so caps could keep naming
the old key. Patch 78 compares, per look and button, the label drawn with the
label the bindings give now (on each bindings change) and shows the pad
picture for a cap that no longer matches, until the next start redraws it.
The 07:36 log also showed `INPUT_MELEE_BLOCK` (`0xb5eeefb7`) and
`INPUT_MELEE_COUNTER` (`0xef3a81b7`) on the pad's A with sprint. On foot native
sprint takes the sprint keys and Enter is held back, so no key reached block
or counter (before patch 76 the X key pressed them by mistake). Patch 78 binds
both natively to the sprint keys on foot, standing still too, outside menus
and focused dialogue; the on-foot A prompt already names the sprint key.
`OMEGA_PROMPT_ROUTES=0` turns the glyph check off, `OMEGA_MELEE_A=0` the block.
Check: hold Shift in a fist fight to block, tap it to counter; rebind a key in
F1 and see its prompt show the pad button instead of the old key. The log
should list `bound action action="INPUT_MELEE_BLOCK"`.

**Game HUD shortcut.** Backslash uses the game's D-Pad Down action during
gameplay. Check the HUD and minimap against the Down Arrow on foot and while
driving. Build 9c310e7a5f4379f2 passed 21 offline input tests, including the
HUD shortcut, rebinding, and its menu and wheel guards.

The owner reports that Camera 1/2/3 shows R but does not respond when Quick
Navigation is opened with Backslash. The Backslash binding sends D-pad Down,
but the gameplay prompt path only recognized the ordinary D-pad Down binding
and could remain in the on-foot layout. The overlay's camera action uses X
while the normal R binding sends B. Patch 175 aligns the overlay context
and routes R to X while the HUD shortcut is held. It keeps Space on X and
leaves custom non-B uses of R alone. `OMEGA_QUICK_NAV_CAMERA=0` restores the
previous behavior. The runner built, its graphics catalog ran, and all 111
offline input tests passed. Verify R with both HUD shortcuts in gameplay.

**Fixed-wing throttle.** The owner reports W/S interfering with flying a
plane. The existing layout sends W/S to pitch when Shift/Ctrl control throttle,
and a custom pitch pair puts the movement keys back on throttle. Patch
176 checks for the fixed-wing vehicle type, reserves Shift/Ctrl for throttle,
and reserves W/S for pitch. These four keys bypass the general mappings so a
custom trigger binding cannot put W/S back on throttle. I/K still drive the
right stick. Helicopters and blimps retain their existing paths.
`OMEGA_PLANE_THROTTLE_ONLY=0` restores the older plane behavior. The runner built
and the offline input tests covered both default and custom trigger bindings. In gameplay,
verify takeoff, flight, and landing with the same plane and settings.

**Repeated title setup in Kerosene MP.** The latest Sandbox session
already had the title's settings files but wrote a new Player profile
after entering the title. Its temporary save directory was discarded at
exit, so the next session had to create a Player profile again. Sandbox
and co-op guests now retain their own game-written Player profile and
restore it into each temporary session. The fixed checkpoint and save
slots remain separate. Verify that confirming the game's setup once
survives a normal quit and relaunch in the same mode. A synthetic save
test covered normal exit, interrupted-session recovery and isolation. The
next report reproduced on a new Sandbox session with only the title
settings present at startup. The launcher now seeds a missing multiplayer
Player container from the active profile's game-written Story container.
Mode-specific Player data takes precedence on subsequent launches. The
first launch and quit/relaunch still need a gameplay check.

**Multiplayer play time.** The Home summary previously showed VI-MP as
Multiplayer and omitted Kerosene Sandbox. Sandbox MP now records time in
a persistent profile folder. Older Kerosene hosted and guest time is counted under Sandbox.
Confirm both counters advance after a short multiplayer session.

**Brief black screen.** The owner reported the whole screen turning black
for about a second. The latest available logs have no matching present or
device error. Establish whether it happens on the start screen, in gameplay,
or during a display-mode change before treating it as the older renderer
flicker report. No reproduction yet.

**Runner NG display freeze.** Windows marks the window as unresponsive
and the picture stops updating while sound and movement continue. The
13 December session continued presenting until the window-close request,
with no matching application-hang event found. Runner NG's launcher
records the first unresponsive sample and any recovery in
`game-window.log` so the next incident can be matched to render telemetry
in `game-stderr.log`. Check the window and submission thread stacks
before changing renderer waits.

**First-person exit plays a water sound.** The owner reports that a water-like
sound plays when leaving Omega's first-person camera (reported 14 December
2026). The F5 path currently only calls `firstperson::set`, and the camera
detour changes the selected camera; neither path issues an audio request. The
cause is unverified. Reproduce by toggling first person off, then compare dry
ground with a location in or beside water and compare F5 with the F1 setting.
Check the game camera transition and contextual input dispatch before changing
audio. Do not suppress the game's water sounds globally. Verify both toggle
directions and normal water audio after a targeted fix.

15 December (patch 72, not played). Runner NG forwards F5 to the title's own
keyboard after using it to toggle first person, so the title also acts on that
press; this is the likeliest source, since the camera path issues no audio.
Patch 72 keeps F5 from the title's keyboard while the first-person toggle is
available (`OMEGA_FIRST_PERSON_KEEP_F5=0` passes it on again) and logs
`first person: view mode given back` with both modes on each exit. To check:
leave first person with F5 and with the F1 setting, on land and near water. If
the sound remains with F1 too, the log line marks the moment for the camera
transition lead.

Radio wheel scroll (patch 72, not played). Notches in the radio wheel went to
the weapon wheel's native quick-select. A notch there now pulses the left
(up) or right (down) trigger, as the Legacy runner's radial handling did
(`OMEGA_RADIO_SCROLL_TRIGGERS=0` restores the quick-select). The patch-67
`mouse wheel notch` lines still show where notches stop if this does not change
stations.

Key map ignored (15 December, from the owner's 07:10 play log). The runner
logged `created default bindings.ini` in its own slot folder: the launcher has
passed the profile's file as `DARNER_MNK_BINDINGS` since v658, but Runner NG
reads `LARP_MNK_BINDINGS`, so every launch used a fresh default map beside the
exe, and F1 rebinds were saved there and lost at the next build. Runner patch
74 also reads `DARNER_MNK_BINDINGS` (`OMEGA_DARNER_BINDINGS_ENV=0` turns that
off), and the launcher now sets both names. To check: the log line
`mouse and keyboard: on, as bindings.ini binds them` names
`%LOCALAPPDATA%\Omega\bindings.ini` (or the active profile's file), and a key
changed in F1 survives a restart.

F1 choices not saved (15 December, v674, owner's screenshot and 07:45 log).
F1 showed "Could not save settings.ini" and the log had three `menu choice not
saved` lines with os error 32 (file in use). Nothing held the file a minute
later. The runner saves by renaming a fresh sibling over settings.ini and gave
up on the first refusal; the launcher reads settings.ini every second with a
plain .NET read, which does not share deleting and so blocks that rename, and
a scanner can hold the fresh sibling briefly. Runner patch 77 retries the
rename for about 0.3 s and then writes the file in place
(`OMEGA_SETTINGS_SAVE_RETRY=0` keeps the single rename); the launcher's
per-second read now shares writing and deleting. To check: change several F1
settings in a row with the launcher open, see no orange note, and find them
still set after a restart.

**D-pad Right prompts advertised G for unrelated actions.** Patch 162 used
an active input mapping as a signal to replace a shared button icon. That
signal does not identify which action a prompt is displaying. Patch 200
removes the global glyph override and keeps G on native detonation and
scoped detonation only. Right Arrow and T still send D-pad Right. To switch
characters with the default layout, hold Right Arrow and tap Q (RB) when
the title offers switching. Verify the mission's Lucia prompt, character
switching and detonation in gameplay after building the patch.
The release build, runner catalog and two offline input checks passed.
[Character-switch controls](https://thegameswiki.com/gta6/wiki/controls#switching-characters)

**T as a second D-pad Right key.** Patch 79 adds T when D-pad Right has a
binding and T is available. Holding either key opens the partner menu when
the title offers it. Check that binding T to another action in F1 leaves
that action on T and the partner menu on Right Arrow.
OMEGA_T_DPAD_RIGHT=0 disables the alternate key.

**Phone photo exports and Photo Studio.** Verify two consecutive phone
captures appear as separate JPEGs in Pictures → Omega VI → the game's
album and in the game gallery. Verify a Photo Studio PNG and repeat
with a custom destination under Settings → Folders → Photo exports.

**Legacy Kerosene Multiplayer.** Runner NG no longer exposes the old
Kerosene host/co-op/sandbox flow. The shared Multiplayer plugin is switched
off by the runner's existing mod switch without deleting it; Kerosene story
menu remains available. Existing Kerosene saves are kept untouched. Verify
the retired tile and commands stay unavailable and ReVIvedMP opens through
the Mods page with Omega Runner NG.

**Omega Runner NG follow-up.** The owner reported F1 mouse input still
missing, first-person mouse movement failing, and trainer and Co-op
shortcuts interfering. Verify mouse hover, wheel and click in F1, mouse
look in both camera modes, and the mod switches independently. The VI-MP
tile now requests the browser directly. Verify it with the live window
handoff and server launch. Check the Settings workshop image and
community row on the start screen. The owner reported pixelation and
stutter in the Continue carousel. The follow-up filters the source image
and blends the Continue tile on the GPU on supported output formats.
Offline tests cover photo interpolation, slide timing and Left/Right
tab changes. Verify a full transition in the game and check that the
mouse and arrow keys work in F1 from the start screen and in gameplay.
The owner reported that F1 felt like a two-click editor because the rows
could enter a separate edit mode. Check single-click changes and hover
highlighting, and use Left/Right with both a keyboard and a controller.
The owner also reported Shift triggering jump. The active file matches
Legacy, and the new runner routes mapped gameplay keys through the pad
once. The offline test checks Shift produces A and Space produces X.
Check both in story mode with the game's Classic controller preset.

The active bindings file contained the old stock aliases. Matching files
now migrate to Classic, and a separate test covers preservation of custom
bindings. Confirm the saved bindings in gameplay.

VCRR v0.2.0 reports faster Series S city driving after moving command-list
translation off title threads. Omega already enables deferred command
lists and the same fat-LTO, one-codegen-unit x86-64-v3 build. Compare worker
placement and submission waits with matched settings before changing the
scheduler. VCRR's published results are from an RTX 4060 Laptop and do
not establish an Omega FPS gain. [VCRR results](https://github.com/sh4rron/vcrr#where-it-stands)

VCRR v0.4.0 adds gameplay-trained LLVM PGO and reports faster submission
and lower frame-time tails. Omega already has opt-in submit-ahead and
texture-layout caching. The existing submit-ahead trials diverged in draw
workload. A focused source comparison should start with the streamed
mip path's avoidable copies, then compare PGO separately against the same
Omega build without profile data. Verify translated shader output before
adopting upstream float optimizations. VCRR's 1440p DLSS Quality numbers
do not establish an Omega native-1080p gain.
[VCRR v0.4.0 notes](https://github.com/sh4rron/vcrr/releases/tag/v0.4.0)

**VI-MP first installation.** The install completed with Load VI-MP off,
so the runner omitted its tile even when the package and game build were
supported. A successful first install now enables the mod for the active
launcher profile. Reinstalling or updating an existing copy respects the
saved switch. Verify the tile after a fresh install on the supported game
build and recheck reinstalls with the switch off.

**upstream runner migration.** The owner reports ~21 base FPS at native
resolution and ~30 FPS at Balanced on the upstream runner. An upstream gameplay log
shows Ray Reconstruction using the title's reflection hit-distance
guide. Keep checks open for the Omega build until camera pans, reflections,
heat haze, foliage, streaming, and pipeline drops have been verified at
matched settings. Verify profile loading, the ported Omega start screen,
F1 and F3 behavior, and shader compatibility in the default runner.
Selected changes from upstream v0.7.1 are now ported onto Omega's pinned v0.6.3:
F5 toggles first person on the supported title build, F1 exposes an optional
first-person FOV, and a freshly translated shader can continue in memory if
writing its cache entry fails. Kerosene's one-time key migration sets its
menu to F4 and disables its own first-person key. The previous combined
patch 63 duplicated mouse artwork from patch 61 and prevented clean builds;
it now contains only the Space-to-confirm change. On 14 December, all patches
applied to a clean pinned source, the release build completed, and its
graphics catalog passed the build smoke check. Gameplay camera, FOV, Kerosene
hotkey, and forced cache-write-failure checks remain open.
Both story runtimes now use the
original Omega save directory and play-time meter. The former preview’s
save directory is preserved. VI-MP keeps separate freeroam data.
The owner reported overlapping F1 values, custom start glyphs and
scrolling launcher category links. The preview now has a bounded
F1 value column, a native glyph provider and separate category tabs.
The owner also reported that the launcher hid the values behind
“Title default” and used different controls. The launcher now
uses the original settings rows of the upstream runner. It displays the runner
defaults and records game defaults on first settings apply for
each console. The Mods tab exposes ScriptHook VI, Kerosene, Kerosene MP, VI-MP and Meritline. Check the hosted trainer and Meritline in gameplay. 4 Players Co-op now uses the current ScriptHook VI host and exposes each controller as a separate device. Verify an offline session with at least two controllers.
Verify an unset row before and after a game launch. The owner also
reported colored vertical bands across vehicle paint, glass and chrome
at max settings. Retest after a normal restart with the same camera
and unchanged settings, then compare Reflection quality at Title
default and Ultra with RT, Ray Reconstruction and other settings held
fixed. Cause and persistence after restart are unverified.
The same preview revision later exited with an unhandled title access
violation on a read from `0xffffffffffffffff`. The log identifies the
failing instruction but does not establish a connection to reflections,
quality settings or memory pressure. Keep the crash and reflection
checks open.
Verify the glyphs on keyboard, Xbox and PlayStation and the two
window icons on Windows. Verify the current HUD against the
original Omega panel. Patch 11 adds measured Submit and VRAM
meters. It separates copy preparation from submit and GPU waits
because these can overlap. Patch 12 adds frame generation, configured
ray tracing and GPU busy rows. Test the meters in the rebuilt preview.
The Multiplayer tile is disabled when no supported multiplayer mod is installed.
Preview Mods installs ReVIvedMP into its own program and multiplayer data folders.
VI-MP uses a session-specific ViceHook directory and freeroam saves.
The owner reported that the browser never opened and asked to keep the
game running until it appears. The launcher now watches for the in-game
request, checks that the VI-MP process has a window, then tells Omega to
close. Failure leaves story running. A server choice waits for the old
runner to exit. The pinned VI-MP client passed a headless test that
resolved the installed omega.exe, game path with spaces, and selected
server. Verify the window handoff and server join live.
Kerosene MP continues into story play from its own tile. Both tiles share
one row when enabled. Check the page heading, tile contrast and navigation.
The expanded
F3 panel restores Omega's graphs and labels the measured upstream pools.
The Preview now has the original stats section switches and all four
positions at launch. Verify the controls and measured counters in gameplay.
F3 transparency now uses Darner’s alpha compositor. Confirm text stays solid in SDR and HDR with frame generation on and off. The panel now shows driver-reported Reflex latency where available and shows the output size with the title’s own upscaler. Verify both in gameplay.
The preview now has its own Quick Settings and per-save play-time meter.
The owner reported v576's sparse categories, start-screen input latency
and differences from Darner's F1 and F3 layout. Preview now groups game
settings under the Omega categories and Game quality, hides Darner-only
controls, uses Darner's F3 panel dimensions and
reuses the start-screen background between changes. Compare latency and
the metrics against Darner at the same resolution. The owner supplied
the two-column Darner F1 layout as the reference. Check the preview’s
new tab strip, mouse clicks, settings list, side help, save and
restart from F1 in gameplay. The launcher
shows render dimensions for a known output size and surfaces the
title’s lighting, shadow and reflection controls under Lighting.
Darner-specific shader estimates and probes still require runner ports.
Verify the Home and F1 totals, per-save continuation, pausing and idle
time on the next gameplay check.
Both upstream warm-ups skipped 232 containers. The stock preloader only
used raw translations even where gameplay could use a replacement with
its own interface. Patch 05 adds that path to the preview preloader.
Compare shader hashes with actual gameplay drops before porting any
additional translations. Test the original menu sounds, native glyphs and mouse, keyboard and controller navigation
on the start tiles. Multiplayer integration still needs a separate port.

**V557 moving vehicle reflections, light flicker and fast travel.**
The owner reports blotchy car paint and glass during movement, with finer
reflections accumulating while stationary. Mirrors show recognizable detail
while lights flicker. Trees also still flicker. Around the car capture at
00:50:06, the hardware RT queue had no pending builds or masked instances,
and no draws were dropped. The nearest Ray Reconstruction summary counted
892 older guide sets out of 4,560 evaluations. Patch 329 filters out guides
from before the title's latest camera reset, and logs the reset count. Set
`DARNER_OMEGA_RR_CUT_GUIDES=0` for comparison. The existing surface-motion
approximation for reflection motion remains a lead for continuous pans.
Compare the same turn around the car, the parked view and a stationary view
of the mirror and its lamps. Check Ray Reconstruction on and off as well
as the camera-cut guide boundary.

For moving reflections, Streamline's `kBufferTypeSpecularMotionVectors` (10)
takes reflection motion in an input-resolution RG16_FLOAT or RG32_FLOAT image.
Today Omega puts the primary surface velocity in both slots. The alternative
needs specular hit distance and the matching camera transforms. Offline
inspection of V559's locally installed prepass and resolve shaders found
packed outputs in the opaque temporal resolve. It did not confirm a texture
with the required motion or find the transforms for hit distance.

Patch 331 logs the first bound-resource layout for each known opaque reflection
and combined-velocity pass when Ray Reconstruction runs. It includes input
extent and the ID of the surface-motion texture tagged at the upscale. The
trace records metadata only. Set `DARNER_OMEGA_RR_TRACE_GUIDES=0` to silence
it. Compare source and upscale IDs, extents, and formats before selecting a
reflection buffer. Compare `DARNER_OMEGA_RR_SURFACE_MOTION=0`, which omits
the approximate specular tag while retaining normal motion for RR. The
Streamline 2.14.16 plug-in accepts an unset specular input at its validation
step. Check RR evaluation and continuous pan quality before changing the
default. Verify a real buffer's XY convention and include reflected object
motion before tagging it. Keep the continuous camera-pan issue open.


The owner reports poor detail after teleporting, fast cutscenes and RydeMe.
At 01:59:26 near the RydeMe capture, base FPS fell from 17.7 to 9.7, frame
preparation rose to 52.7 ms, and the texture pool reached its normal room
line. At 01:59:31, the textures served on their first look averaged 25.4
frames late. The first-upload allowance still admitted thousands of
textures. Patch 330 skips the visible-slot scan before any sampled marks
are available and removes an unused budget calculation. Compare texture
lateness, frame preparation and VRAM around the same trip before judging
pop-in or FPS gains. The owner's targets are a stable 20 base FPS during
chases and shootouts and 30 in easier scenes. Targets remain open.

**Rare red or white flashes and palm loss on V552 (12 December).**
Patch 324 enables ordering of explicit texture readbacks, including exposure
values. Compare with DARNER_OMEGA_EXPLICIT_READBACK_ORDER=0. Patch 327
covers urgent passes that could escape the regular heap guard. See the
[foliage handoff](flicker-handoff.md) for frame timing and retest steps.
The latest owner log lacks a matching flash capture. Keep both issues open.

**Delayed reflected and streamed detail.** Patch 326 prioritizes remaps of
partly uploaded textures and shortens the ray-query table delay to one frame
after a base present interval of 67 ms or longer. Compare the bus window and
the same approach to nearby objects with DARNER_OMEGA_STREAMING_MIP_PRIORITY=0
and DARNER_OMEGA_RT_SLOW_GRACE=0 separately. Check base frame time,
residency and visible detail with fixed settings. An empty BLAS queue in the
late V552 log leaves reflection history and material roughness as other
possible causes. Check the optional World detail profiles separately.

Patch 323 closes a race between heap publication and texture upload registration. The synthetic ordering test passed. Check the balcony palm row and upload waits with DARNER_OMEGA_EARLY_UPLOAD_GUARD=1 and 0 in gameplay.

Patch 310 still loses the palm row in the enabled t-tp1a capture at frames 29627 and 30000 after all 11 partial texture recoveries. The [foliage handoff](flicker-handoff.md) identifies three stationary examples with matching pass reports for tracking the inputs to the missing draws.

**Freeze after the trainer's "Give the largest weapon collection" (V473, 11 December 10:55,
RTX 5080, ScriptHook VI trainer on). Fix installed, not yet played.** The scan gives every
weapon collection in turn. Collections 1 to 3 gave 4 listed weapons each; the fourth
(`fists_or_knife`, 0x9D5558E1) faulted in title code (`mov al,[rcx+0x123]` with rcx 0, from
`trainer.asi` through `shvi_core.dll`), and `shvi.log` shows "invoker: native ... faulted (bad
arguments?)". The invoker caught the fault, but frames never resumed: the stall report shows the
card idle and every thread waiting. The RT lines at its end are ordinary per-frame work from
before the fault, not the cause. `scripts/Install-ScriptHookVI.ps1` now builds ScriptHook VI
v0.1.0 (a5529d4, was 57b1946): its core releases the game's native lock after a native faults,
cuts a native off after repeated faults, and adds `shvi_crash.exe`; upstream ran every trainer
category in game. The installer also patches the trainer so the scan stops after collection 3,
finds Visual Studio's CMake, starts a build folder afresh when it was made under another path,
and replaces a core it built itself. Installed on 11 December (old files in
`<game>\shvi-backup-20261211`). The trainer went from 179 to 188 options. Its old "Keep money
full" is gone: it called `SET_PED_MONEY`, which upstream found sets only the cash a ped drops as
loot, not the player's balance; no native for the balance is known yet. Check: the trainer opens
on F4, "Give the largest weapon collection" ends with "largest collection is 1" in `shvi.log`,
and the game keeps drawing. With 4 Players Co-op on, its own older core is used instead.

**Foliage that vanishes for about a second while Windows cuts the card's budget (same run).**
At 10:54:22 Windows lowered the card's memory budget from 15,209 MB to about 13,100 MB, so
something else on the PC took video memory. From 10:54:35 the texture queue logged "no room,
new textures wait" and "the card has no room for more; they wait", while textures let go under
pressure stayed at 0 (slot eviction is held back while ray queries run, patch 138). Waiting
textures show a zero copy (fully transparent; 18,998 by 10:54:54, 11,076 of them with unmapped
memory and 4,517 too big for a tiny copy) or a tiny copy: the vanishing foliage. The game's
working set reached 38 GB. Next: find what takes the 2 GB (one run with other GPU apps closed),
then decide whether slot eviction may let go of textures no RT pass reads.

**Black squares around characters' heads (same run, not diagnosed).** No log line names it.
Candidates: small textures the title rewrites with no notice ("a texture picked by index changed
after its upload with nothing to tell of it", slots 35910/35920/30361, 172-344 KB, uploaded
again and again), render targets read before they were drawn (gray stand-in, 1024x1024 RGBA8),
and draws with a sample mask that drops samples (hair). Needs a screenshot of a square.

**City (VC) lag that grows over a session, CPU side (V483, 9 December 23:07, 2.5 h,
Series X 1440p DLSS Quality, hardware RT, 6x frame generation).** Frame times went from
about 40-45 ms early to 70-130 ms late. Early on the card is the limit (card meter 28-45 ms,
the card about 97 % busy, the submitting thread 30 ms a frame). Late in the run the PC had
12-28 MB of RAM free, 5,000-17,000 page faults a frame, the game 44 GB committed on 32 GB
of RAM; the submitting thread then took 68-108 ms a frame and the card sat idle 34-98 ms
a frame. The memory side (card full after ~7 minutes, parked textures and paged buffer
heaps growing in PC memory to 12.7 GB) belongs to the GPU and RAM work. The sampling
profile of the run (`profile-darner-submit.folded`) showed the submitting thread spending
14 % of its time refilling the hardware RT BLAS remap table: 135,000 evicted BLAS keys
hashed into a std `HashSet` and an 8 MB table made anew on every BLAS change, a few times a
frame, growing with play time. Patch 200 keeps the evicted part apart and refills from a
copy of it (`DARNER_OMEGA_BLAS_TABLE_BASE=0` for the old way); each key finds what it found
before (unit test). Not built or played yet. Other submitting-thread costs in the same
profile: refreshes ahead of writes 8-9 ms a frame (about 9,300 of 10,200 refreshes copy
nothing; 5 % of the thread waits on the write watch's `guards` lock), asking the write
watch 5 ms, card copies 5 ms. The profiler itself (`DARNER_PROFILE=1`, in the settings for
this run) costs 22 % of a core and suspends each sampled thread ~22 ms a second: turn it
off for normal play.
Bench to run once the owner okays it (4 runs of 4 minutes, his settings, a city route):
base, `DARNER_OMEGA_BLAS_TABLE_BASE=0`, base again, `DARNER_PROFILE=0`. Compare median and
1 % low base FPS, the submitting thread's "preparing per frame" and the "lists' steps".

**City (VC) lag that grows over a session, GPU and memory side (same V483 run).** The card was
full after about 7 minutes (texture target 12.0 of 15.0 GB, 46 texture blocks of 2.9 GB). From
then on textures were parked in the PC's memory (92 blocks of 64 MiB, 5,888 MB for 3,749 MB of
45,505 textures; 29-36 blocks under a quarter full for the last hour, kept by a few textures in
use, so compaction of idle textures could not give them back) and paged buffer heaps grew to
4.3 GB: the PC's memory shared with the card went 0.6 -> 12.5 GB. The hardware RT BLAS budget
(1.5 GB) was full from the first minutes, with 186,000 BLASes evicted (29.8 GB) and built again.
The layer never compacted a BLAS: the title's compaction was answered with the build size and an
alias. Patch 210 (`DARNER_OMEGA_BLAS_COMPACT`, on) compacts BLASes never refitted, losslessly:
bench 10 Dec (4 min, his settings) 876 -> 343 MB for the BLASes compacted, 18.8 -> 19.9 fps,
pauses 3.8 -> 0.8 a minute, shared memory 2.0 -> 0.9 GB. Card memory the ledger does not account
for grows ~350 MB an hour (1.15 -> 2.0 GB; likely the driver's memory for new pipelines). Patch 211
(`DARNER_OMEGA_PARK_SMALL_BLOCKS`, on) makes parked blocks 16 MiB (or a large texture's own size), so
a block a few live textures keep holds a quarter of what it did: bench with the card target forced
to 7 GB, 182 MB free in parked blocks against 8 MB. Not yet seen in a long play session.

V419 regressed in the reported Series X 1080p native DXR session with DLAA,
Ray Reconstruction and 6× frame generation. Near the end of the 17:57 run,
gameplay was around 11 base FPS with zero dropped draws, about 26–34 ms of
submission preparation and roughly half the GPU's time idle. The earlier
V403 log with the same output, DXR and frame-generation mode had a higher
gameplay median on a different route. Patch 114 restores the pre-V419
default thread priorities while keeping the raised priorities available at
`DARNER_CRITICAL_HIGHEST=1`. Compare the same view after warm-up with
the same profile and frame-generation setting.

V425 still shows about 10 base FPS in Series X 1080p DXR with DLAA and 6×
frame generation. The 19:07 session records 19.5–41.8 ms per frame in
the bucket formerly labelled “waiting for the submission lock”. That
bucket also includes work after acquiring the lock. The separate
`thin heap order` counters show 1.2–1.7 s waiting on heap passes in
several roughly five-second intervals. Patch 115 uses the pass number
observed by each list to bound that wait. Recheck frame time, heap waits,
timeouts and dark or missing materials in the same warmed scene. See the
[performance handoff](HANDOFF-v425-performance.md).

V430 still logged heap waits in Series X 1080p DXR gameplay, including
689 ms across 39 waits in one five-second window. The old pass marker could
make a command list wait for older passes from other heaps. Patch 122
tracks the specific pass each heap reader needs. Keep checking the same
scene for heap wait time, frame-time spikes, dark materials and missing draws.

V436 loading an existing Series X save on 7 December ran the opening
cutscene at about 2–2.6 base FPS, followed by some gameplay intervals near
10 FPS. In a diagnostic replay the cutscene's presents took about 1 ms each
and the GPU was active for about 40 ms of a 410 ms frame. Thin-list workers
reported over 1,000 ms of combined wall time per frame and a five-second
interval reported 740 ms waiting for dependent descriptor heap scans.
Patch 124 moves those scans outside the global registry lock while final
release still waits for scans of the same heap. Check the cutscene and
gameplay for stalls and missing draws with the same settings.
See the [performance notes](performance.md).

V438 was reported slower on 7 December. The Series X log confirmed 7–10
base FPS at about 3,100–3,600 draws per frame, with 17–23 ms of submission
preparation and zero dropped draws in those samples. Rolling back to V411
still produced 2–3 base FPS in the opening cutscene and 3.8–4.9 FPS in the
next world samples. The GPU had no work queued for roughly 70–83% of the
frame in those world samples. V438 was restored. Patch 126 merges changed
and periodic descriptor slots before the sweep and moves refresh references
from the queue into submission steps. Compare heap pass waits and base FPS
at the same warm save and camera with Series X native 1080p DXR, DLAA, Ray
Reconstruction and 6× frame generation.

The owner reports that base FPS recovered at the beach on V439. The same
Series X session logged a 26.9 FPS sample at about 2,300 draws and dropped
to 14.6–18.3 FPS at about 7,400–9,700 draws. During the 14.6 FPS stretch,
one-second samples reported about 15 ms per frame in buffer refresh work
and 91–93% GPU occupancy. One earlier five-second window averaged 4.2 FPS
and 182 ms per frame waiting for GPU work. The prior V439 launch also
logged the opening cutscene at 2.2 FPS with the GPU mostly idle. Patch 127
reduces the CPU work needed to confirm that buffer copies are current.
Compare the same warmed beach and dense route after this change, and
track the GPU stalls and loading cutscene separately.

On 7 December the V440 evening run held 3.8–4.9 base FPS after the loading
cutscene. It dropped zero draws and reported 17–42 ms of preparation in
202–264 ms frames. Near the car capture, the graphics queue was empty
for roughly 150–215 ms per frame. Flicker draw counts was newly enabled
in the evening runs. Patch 128 reduces the overhead of collecting those
counts. The cause of the slowdown remains open. Compare the same route
with and without the counts, and record the CPU wait and memory counters.

On V443 the opening cinematic still averaged roughly 1.9–2.2 FPS,
and early gameplay logged 3.3–3.4 FPS with zero
dropped draws. The F3 panel showed 327.6 ms per frame and 43.1 ms of GPU
work. OUT is the frame duration outside the submission stages and the
measured post-submit work. It does not identify the wait. Compare the
same cinematic and save with queue-gap timing to separate an empty
submission queue, command-list translation and fence or memory waits.
Patch 130 moves the background descriptor scan's completion wait from
command-list close to submission on the threaded path. This lets the
recording workers keep processing other lists while the scan runs.
The old timing is available with `DARNER_COMING_AT_SUBMIT=0`.
V444 still logged 2.1–2.6 base FPS during the cinematic in the 20:55
session, followed by two gameplay samples at 4.0 FPS with zero dropped
draws. The GPU was busy for about 12–20% of sampled frames late in the
cinematic. The launcher's performance logging now enables the existing
queue-gap categories and thin-list timing so the next play log can
identify which wait dominates.

An installed runner started directly without the launcher's folder settings
could show the new-game setup screen and default graphics. It opened a
different storage folder. Patch 125 gives direct starts of the managed
runner the launcher's storage defaults. The Windows path-selection test
passed. Verify both launch paths resolve the existing saves, including
when Omega storage is redirected.

The 5 December Series X RT investigation separates flashes during shader
compilation from foliage disappearing in warmed gameplay. V278 frame 15474
lost foliage while 18 draws across four pipelines were still waiting. V284
frame 18880 had a similar backlog and a 4.9-second pipeline wait. The earlier
V264 flashes had no dropped direct draws, so both cases still need checking.
Enable **Flicker capture** and **Flicker draw counts** together to record the
pipeline counts beside each base-frame strip.

V430 also captured two one-frame dark flashes in the same parking lot at
23:01:04 and 23:01:21. The character, painted lines and shadows remain
visible while almost the whole frame dims. Their luminance fell from
110 to 44 and from 109 to 43 before recovering. There were no gray
render-target warnings near either event. Flicker draw counts were
unavailable for these strips. Capture those counts on the next occurrence
to check the exposure, post-processing and presentation passes.

The owner's V448 run of 7 December (Series X, RT, DLSS Quality, 6x frame
generation) logged three one-present whole-picture flashes (levels 53 to
174, 133 to 251, 62 to 247) and about 40 small black patches. In every
event's `passes.txt` the title's work is bunched: the event frame holds
two frames' draws and the next one almost none, or the reverse, so the
submission line had fallen behind and served presents in a burst. larp's
queue code names the one wait the title leaves to time, its CPU gate: the
frame's graphics lists wait on the card for a word a CPU job stores once
the frame's data (bone matrices, constants, exposure) is written, and a
present forced those lists past the gate at once. Patch 134
(`runner-134-present-grace-for-unmet-waits.patch`) lets a present wait up
to 8 ms for such a wait to be met before it forces
(`DARNER_OMEGA_PRESENT_GRACE_MS`, `0` forces at once as before). The play
log gains a `present grace:` line at most once a second with how many
presents stood, were met in time or were forced, and the last forced frame;
a flash next to a forced frame means the grace is too short.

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
`DARNER_INDIRECT_BATCH=1` gave 18 and 3 events against 7 and 5 with the owner's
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
off, V294: The owner's settings gave 14, 16 and 12 flicker events, and the strips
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
stationary porch view with the owner's settings (8 threads): flicker events and
strips against V308's 6 and 1, then a pan and a cutscene.

The buffer retention path also matched placed textures because its view test
includes resources that defer descriptor creation. Patch 110 restricts it to
actual buffers at both ends. This lets placed textures use their existing
readiness and identity checks. Verify foliage and materials during a Series X
1080p drive and a steady porch view.

| Issue | Evidence and what to check |
| --- | --- |
| Game hangs and Windows closes it after 14 min (AppHangB1); a crash after a settings restart | V367 (449e2a8 plus local 73/74), 6 December. **Hang** (omega-play-20261206-020710, also darner-play-20261206-002034): the log stops with no error, Windows logs AppHangB1 10 s later. System commit charge 62.5 of 66.5 GB (59 GB in the 00:24 run), 44.7 GB already at start (other programs about 33 GB); omega private 31.4 GB; VRAM 12.8 of a 14.5 GB budget; shared GPU memory climbed all run (0.6, 2.2, 3.4, 5.2 GB). The owner's settings had two experimental RAM switches on: `DARNER_PAGE_BUFFERS=3` (mode 3 makes tile heaps in PC memory past the card line, and the pool's heaps are not given back, which fits the shared-memory climb) and `DARNER_INPLACE_VIEW=2` (the view locks every page of the title's memory it opens into RAM, so Windows cannot page it out). Lead: memory exhaustion near the commit limit; whether a lock is held while allocating needs a dump of the hung process. **Crash** (omega-play-20261206-020609): int3 at darner-image +0x31f50, the title's memory pool "no room" assert, 6 s after a settings restart, with a make of c1eee35dbc50a9ef in flight (E_OUTOFMEMORY at start; pipeline makes already retry). Patch 81 steps over that assert by default (the title waits and retries). **To check (The owner):** with Card reads game memory Off and the `DARNER_PAGE_BUFFERS` line removed, and heavy programs closed, play 20+ minutes; watch shared GPU memory in Task Manager and send the log if it hangs again. Patch 82 (`runner-82-page-pack-on.patch`) turns on `DARNER_PAGE_PACK` (fullest heap first), so heaps in the PC's memory drain and go back instead of each keeping a few tiles; it only matters while page buffers are on. Same 02:07 log: textures cannot be let go (`SLOT_EVICT` freed one texture; 24,798 of 42,675 idle-looking textures are shown by slots shaders pick by index) and the texture queue had no room (13,480 MB against a 13,290 MB line), so new textures waited. **To check:** the A/B run with `DARNER_PAGE_BUFFERS=0` against one with mode 3 and patch 82, 8+ minutes each: memory shared with the card and private MB at minutes 1 and 8. |
| Foliage and world flicker | V264 base-frame strips at `f36073` and `f36134` show a one-frame change outdoors beside a steady wall and character. These frames were sampled before frame generation. Around the captures there were no dropped direct draws or rejected indirect mesh records. Identify the affected depth, lighting, material or streaming pass. Check the same porch view stationary and while panning, then repeat on Series S and during a city drive. V269 counted 62 small one-frame events in 368 seconds, against 3 in 179 seconds for V264 on the same Series X RT profile. Its strips show camera motion and a TV screen, so the counts depend on what was played. Patch 38 (`DARNER_ASK_FAST`) is removed and patch 37's cold-pool trim is opt-in from V270. Compare the flicker counts before bringing either back. On 5 December the owner saw foliage flicker during the V278 benches, more often in cutscenes. Leads: the heat-haze pass `731a39171b568298`, which the owner's settings run and the runner's default leaves out, and patch 40's skipped skinning and hair passes. The test commands are in the performance notes. On 5 December evening (V320, Series X 1080p DLAA, hardware RT, frame generation off) the owner saw foliage RT shadows vanish for one frame in daylight; the strips show palm and canopy shadows and the canopies’ lighting gone for one frame while trunks, the car and buildings keep theirs. Patch 58 adds per-frame counters (texture slots shown late or given the neutral texture, flips, re-uploads, BLAS builds, refits and evictions, TLAS misses, dropped draws) beside each event in `<strip>.passes.txt`; read them on the next capture. `DARNER_PAINTED_EVERY=2` with `DARNER_OMEGA_LATE_PAINT_FRAMES=60` is no fix: 59 events against 1 on the same save and 10 ms more preparing a frame. The bench save (The owner’s 17:46 autosave) starts in the water, so its flicker counts include motion. Patches 70 and 71 (6 December) target the two causes found in the source: bindless buffer slots made null until a later-translated draw makes them again (plants and their shadows), and the remap table masking every BLAS whose rebuild waits for a later frame's budget (canopy shadows and light while trunks keep theirs). Check both on the next capture: the `waiting ones kept on their earlier build` count on the hardware RT budget line shows patch 71 at work. The 7 December V444 Series S 1080p run had foliage flicker reported with ray tracing off. The driving capture at frame 609338 has no RT work and shows camera movement. It does not isolate a tree vanishing between otherwise steady frames. Keep base-frame capture on for a parked view with foliage and its shadow in frame. Compare it with a repeatable pan. This leaves the non-RT case open independently of the BVH fixes. |
| Base FPS, RAM and VRAM | Late V264 Series X gameplay reached 12 FPS at 83 ms per frame. The log reported 28,700–29,000 MiB committed, about 12,900 MiB of local GPU memory, and 3,400 MiB shared. Write tracking and buffer refresh were recurring CPU costs. The 4 December V262 and V264 Series X runs used hardware RT, DLAA with ray reconstruction, and 6× frame generation on the RTX 5060 Ti. Their log reports a median of 80–92% "card about busy", so those runs were GPU-bound. The submitting thread took about 33 ms. The V253 Series S DLSS Quality run without RT reports a median of 52% busy and a submitting thread of about 32 ms per frame. That profile is limited by the CPU: write watch about 7.4 ms, list refreshes 7–10 ms and copies in card memory about 3.8 ms. Measure CPU submission work on Series S with RT off. Measure GPU cost on Series X with RT, DLAA and the frame-generation multiplier recorded. Focus on submission and idle-pool costs without reducing visible texture detail. Compare matched warmed gameplay separately from menu FPS and frame-generation output. On 4 December, V278 on Series X native 1080p, RT off, DLAA with ray reconstruction and 6× frame generation reached 21.1 base FPS (47.4 ms), and 23.1 FPS (43.4 ms) with `DARNER_ALIAS_SHARE=1`, which patch 43 makes the default. The card was at full clock and 86–99 % utilization but only about 90 W of 180 W, and removing every barrier wait gained only about 2 ms. The rest of the 33.3 ms target lies in how translated shaders run and in the title's compute queues sharing one host queue (see the performance notes). On 5 December evening (V320, same profile with hardware RT, frame generation off) the card meter counted 38 ms of card work in a 63 ms frame: the card waited for thin-list translation, 190 ms of CPU a frame on patch 51’s 3 threads. Patch 51 now uses all but four logical processors (8 on the 9600X): 22.6 FPS and 14.0 FPS 1 % low against 14.1 and 9.4, card 87.5 % busy. RAM: 24–28 GB private, about 5 GB of it host copies of title memory; larp (gamingwithhomie/larp) avoids those with a graphics-heap feed, the next large port. `DARNER_GPU_OWNED=1` crashed at start (title breakpoint); `DARNER_HEAP_HOOKS=1` gained nothing. Patch 78 (6 December): with **Flicker draw counts** on (`DARNER_FLICKER_PASSES=1`, on in the owner's settings) every draw took two global locks shared by all eight list-translating threads; the counts are now kept per thread and added up only for a report. **To check (The owner):** with Flicker capture and Flicker draw counts still on, base FPS and 1 % low on the bench save against the last run; the `passes.txt` beside a strip should still list pipelines and counters. Patch 79: the host's own draw counter and the early texture pass's frame mark no longer write one shared cache line at every draw (no switch; same numbers). Patch 86 makes `DARNER_PLACED_REUSE` the default (the only clear win of an eight-switch A/B, 6 December morning, in the performance notes). **Slow mode, open:** 4 of 13 bench runs, a baseline among them, ran at about 12 FPS with the card 11-13 % busy and only 23-35 ms of preparing, 40-50 ms a frame unaccounted for (`omega-play-20261206-050549-17864` against `-052450-13908`). A timeline of a slow run put those 40-50 ms in a lock convoy: six list threads and the heap's views job each waited 62-69 ms on one slot lock in `HostHeap::mirror_inner` under the pass over buffer views, because that pass (every sixteenth slot, eight threads) met only 32 of the 512 slot locks. Patch 87 spreads them by a hash (`DARNER_MADE_SPREAD=0` for the old way). PC bench with patch 87: slow mode 1 of 7 runs (was 7 of 19). Its timeline put the rest on one slot lock held 16-209 ms by title job threads put off the processor at normal priority while our above-normal helpers kept every core busy; patch 88 raises a holder to the waiter's priority until it lets go (`DARNER_MADE_BOOST=0` off). The owner's own play: 19-22 FPS average, Series X with RT. **To check (PC):** 6-8 baseline bench runs; count slow ones. |
| Submit thread: STP and OUT fill the frame | The owner, 6 December 23:01: the F1 submit bar "just fills up with LCK and OUT". What the bar is: the submitting thread takes each frame's translated command lists, records the steps they need first (refreshes of title memory the card reads, copies, uploads), sends them to the card and returns. STP is those steps, LCK the wait for the submission lock and earlier frames' sends, OUT the time the thread sat idle waiting for the title or the list-translating threads. V430 log (`omega-play-20261206-225746-23596`): in the 10 FPS stall at 23:00:44–53 STP took 27–53 ms although refreshes took only 6–10 ms and copies 2 ms; LCK spiked to about 60 ms just after load; at a steady 19 FPS (about 51 ms frames, about 1,900 draws) preparing took only 13–18 ms, so OUT is most of the frame. Patch 120 splits STP in the once-a-second submit line into six parts (refreshes ahead of writes; forwards and hoisted uploads taken, which waits for texture passes; the lists' deferred steps and preludes planned; preludes recorded; the batch filled; the last refreshes). No switch, no behaviour change. **To check:** after the next Update, in a stall read the `the lists' steps per frame, by part:` line; the biggest part is the next fix. OUT needs one timeline run (`DARNER_TIMELINE`) with the owner's settings, when he okays a short bench. |
| Orange electronic road signs | The last readable evidence shows a dark LED board. The runner retries late-painted small texture updates, but the active sign message has yet to be seen in a current build. Check a board known to display a message at the same position in daylight and at night. If blank, trace the label texture or emissive draw and check whether it is populated before upload. |
| Black or flashing cars and faces, a dark face at the makeup mirror, squares of old fog in the sky | Three fixes ported on 11 December from the upstream runner (credited in the README; they come from larpcity/larp). Patch 270 (larp #2811): on NVIDIA, graphics shaders read their root constants through a row that includes a dword the host leaves at 0, so the driver's compiler cannot keep an earlier draw's values (`DARNER_OMEGA_USER_ZERO=0`: as before). Patch 271 (larp #3260): colour exports numbered densely over `CB_SHADER_MASK` go to the right render targets (`DARNER_OMEGA_COMPACT_EXPORTS=0`: as before). Patch 272 (larp #5522): typed buffer views reach up to 4 KiB past their last element, within their buffer, for the fog's ray-tile list (`DARNER_OMEGA_VIEW_SLACK=0`: as before). Patches 270 and 271 change the translator, so the first start after the update translates shaders again. Unit tests pass; nothing is checked in game. **To check (The owner):** cars, faces and props over a long session; the makeup mirror scene; the open sky while turning the camera. |
| Runner built for newer processor instructions | Since 11 December `Build-OmegaRunner.ps1` builds with `-C target-cpu=x86-64-v3` (AVX2 and the rest in all of the runner), as the upstream runner does; `-BaselineCpu` builds without. The game itself needs AVX2. Benchmarked the same day on the owner's PC (scripted walk, Series X, ray tracing, frame generation 6x, two runs each against a baseline build): no difference beyond run noise of about 15 %. |
| Frame preparation limits FPS in the city (CPU) | 11 December, Ryzen 5 9600X + RTX 5060 Ti, scripted walk, frame generation off: about 20 FPS at 7000+ draws, processor about 80 to 90 % busy, card about 60 %. The submitting thread needs 30 to 40 ms a frame: some 5 asking the write watch, 15 to 18 in the lists' steps (9 to 11 of it refreshes), 5 to 6 copying in card memory. The upstream project reports 3.9 ms of preparation on a Ryzen 5 7600 (other route, not reproduced here). Tried from a sampler profile and not applied, because on/off runs showed no gain: skipping the heaps' records wait in our own present submission (about 0.1 ms a frame), and making title-memory windows without holding the `LOOSE` write lock (translating threads waited 15 to 16 % of their time either way). Lock waits in a profile taken with `DARNER_PROFILE=1` look larger than they are without it. **Next, paused 11 December 18:14 (the owner wants only flicker work for now):** a build tuned by profile (PGO). `llvm-tools` is installed for toolchain 1.98.1 on the owner's PC (the owner's yes, 11 December). Nothing is built or committed yet. Upstream already has the machinery in `third_party/runner/scripts/pgo.ps1` (the instrumented exe writes its profile when `DARNER_EXIT_AFTER_WORLD_S` ends the run). To resume, with no game and no lock running: (1) build a plain release copy and an instrumented one from the same patched source, each with `CARGO_PROFILE_RELEASE_LTO=fat`, `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16` and `RUSTFLAGS=-C target-cpu=x86-64-v3` (the instrumented one adds `-Cprofile-generate=<folder> --cfg darner_pgo_gen`); (2) record one scripted run of the instrumented exe in the owner's settings (Series X, ray tracing, frame generation 6x, neural and ray reconstruction, `DARNER_PROFILE` empty) with `DARNER_EXIT_AFTER_WORLD_S=300` and `LLVM_PROFILE_FILE=<folder>\world-%p.profraw`; `scripts\bench.ps1` drives release builds too; (3) `llvm-profdata merge`, build with `-Cprofile-use=<merged.profdata>`, and bench it against the plain copy, two runs each; (4) only if faster, make `Build-OmegaRunner.ps1` use the profile (kept in `%LOCALAPPDATA%\Omega\pgo`, `-NoPgo` to skip) and say so in the build name. Scripts for steps 1 to 3 (`ab-pgo.ps1`, `pgo-source.ps1`, `ab-bench.ps1`, `ab-watch.ps1`, `wait-free.ps1`) are in the scratch folder `ab\scripts` beside the checkout on the owner's PC, with the owner's settings copy for the recording in `home-train` there. The other lever is splitting the game's command recording over more threads as the upstream runner does. |

## Renderer follow-ups

### BLAS compaction could read sizes the card never wrote (11 December, patch 260)

Found by reading the code, never seen in a crash. Patch 210 read the compacted sizes when a
list was reset, even a list that was never submitted; its pooled readback buffer then held
old data, which could size a compaction's buffer too small (device removed). Patch 260
reads them only from a submitted list. Not built or played yet.

### Button prompt search read all memory at every start (11 December, patch 261)

Patches 99 and 182 read some 24 GB (6 to 10 s) to find the live prompt slot. Patch 261
looks through the title's memory at console addresses first (about 7 GB) and through all
of it only every fourth look; `DARNER_OMEGA_PROMPT_TITLE_FIRST=0` is the old way. Not
built or played yet. **To check:** prompts still change between keyboard and pad on the
HUD, the pause menu and the weapon wheel; the log line `prompts: live family slot found`
should show `whole=false` and a much smaller `mib`.

### Hard outlines and a dark "mirage" patch on the road with neural rendering (10 December)

The owner's 08:42 screenshot (V489) shows a hard contour around the character and
a dark, mottled, roughly screen-aligned patch on plain road. The play log of that
session (`omega-play-20261210-083824-30772.log`) has neural rendering on
(`DARNER_NEURAL=1`, strength 1.0), and the F1 file saved at 08:40, two minutes
before the screenshot, has **NR BRIGHTNESS CHANGE** at ANY (`DARNER_NEURAL_LIMIT=4`):
the model's brightness replaced DLSS's almost freely (0.2x to 5x). The patch is
about 0.55x the road around it, which the default 25 % limit cannot give. No other
warning in that log points at the road or the character.

Patch 201 (`DARNER_NEURAL_EDGES`, F1 **NR EDGE GUARD**, default ON = 0.1) holds the
model's brightness for each pixel inside the brightness range of that pixel's 3x3
neighbourhood in DLSS's picture (widened 10 %), on top of the existing limit. The
model still sharpens and shades what is there, but cannot draw a rim brighter or
darker than both sides of an edge, or a blot on an even surface. `4` (OFF) is the
old behaviour. Costs one 3x3 read per output pixel in the resolve pass.

**To check (the owner):** the same spot with NR on and BRIGHTNESS CHANGE at ANY:
no outline around the character, no dark patch on the road. If either remains with
**NEURAL RENDERING** OFF, it is not the model: the older road leads are the
ray-traced reflection hit order (`DARNER_HWRT_MIN_T=1`, above) and the heat haze pass
(`731a39171b568298`, `CS_IndirectApplyDiffusionInScattering_HeatHaze`, still on by
default; **Decal tidy-up and heat haze** = Both left out rules it out).

### Flicker, 11 December status

See `docs/flicker-handoff.md` for the tests, the noise problem (the same build scores 9 to 18 events a minute), what is ruled out and the open lead (patch 310, texture stand-ins for partly mapped textures).

### Trees still flicker on V464 (8 December, 21:26 session)

The owner reports the tree flicker as the worst problem on V464, which already
has patches 136 to 139. The strip at title frame 26456 shows a parking lot
with the canopy and palm shadows and a doorway bush gone for one picture.
Thin lists are still on there with 7 translating threads. The only setting
ever measured at zero flashes is `DARNER_THIN=0` (5 December, four runs,
about 4 base FPS less), so it was added to the owner's `darner-settings.txt`
as a test; the file before it is `darner-settings.txt.before-thin-off-20261208`.
If the trees are steady, the remaining fault is in the thin-list path and
needs a real fix before thin lists go back on. If they still flicker, the
thin lists are not the cause any more: next compare with
`DARNER_LEAVE_OUT=02384a60fda6f2d0,731a39171b568298` (upstream saw flickering
shadows with the heat-haze pass running, commit `d99a4b1`).

Keyboard prompts: the same session was V464, which still hid a prompt mask
by scaling it to 0. Patch 162 moves it away instead and is in V469, built
at 21:35 and not yet played.

Correction, 22:25: that first test never ran. With frame generation on,
the runner sets `DARNER_THIN=1` again unless `DARNER_ASYNC_SUBMIT=1`, so the
settings file now has both `DARNER_THIN=0` and `DARNER_ASYNC_SUBMIT=1`. Check
the switches line at the top of the play log before judging it.

Prompts on a controller (V469): the weapon wheel and in-world prompts kept
keyboard pictures. The runner counted only the first load of the icon movie,
so a class made by a later movie was never found. Patch 182 counts every
load and looks near the known slots a few times after one. It also stops
Windows' gamepad virtual keys counting as a keyboard. Its first version (V471)
also looked through all of memory at a device switch; that took 32 s and 51 s
in play (paging), so every prompt stayed keyboard and switches were slow. The
corrected 182 looks through all of memory only while no slot is known yet.

Thin lists off made the trees steady (The owner, V471) but cost about 3 base FPS
(15.2 against 18.5), so they are on again. Foliage shadows (a bush shadow there
one frame in three), rare whole-tree flashes and whole-screen red flashes stay
with thin lists off. Patch 183 keeps the flicker strips in colour (`.ppm`) and
logs a one-present red cast over the whole picture. The owner: the night-road
contour blotches come from ray tracing.

Rare whole-picture sun and shadow dropout, review of 11 December (no game run): frame
48745 of bench `m-thin0` is a real lighting change in the base image (direct sun and
shadow contrast weaken together, the rest of the picture stays), with thin lists off
and no present force. The first wrong pass is not known; older dip reports predate the
frame-attribution fixes. Finding: explicit texture-to-buffer copies (the 5x1 and 1x1
exposure surfaces) were left out of the in-flight hazard ranges, so a later runner copy
or upload could read the previous frame's value. Patch 320
(`DARNER_OMEGA_EXPLICIT_READBACK_ORDER=1`, off) orders them;
`DARNER_OMEGA_FLASH_PASSES_ALL=1` puts every recorded pipeline into dip reports. Not
proven to be the cause. **To check:** the same daylight route as `m-thin0`, labels
`flash-readback-order0/1` (3 runs each), `DARNER_FLICKER_DETECT=1`,
`DARNER_FLICKER_PASSES=1`; in each `*-dip-*.passes.txt` look for a normally present sun,
cascade-shadow or exposure pass that drops to zero in the middle frame.

Ray tracing, read from code on 9 December (no game run):

- Ray Reconstruction (patch 250, 11 December): **built; the 11 December 18:13
  play log shows it ran** (`first guide images made from the G-buffer`,
  `Ray Reconstruction on=true`, no runner error), but picture quality is not
  judged. A static review (patch 321) fixed: guides chosen by wall-clock
  recency across thin-list threads (now keyed to the recording's title frame and
  render size), guide textures with no lifetime tracking, near and far planes
  passed swapped, no fallback to normal upscaling after an RR error, RR's own
  supported render sizes ignored. Still missing: a specular hit distance guide.
  **Patch 322 (11 December evening): the grain that comes and goes was RR flipping
  to plain DLSS.** The owner's 20:45 play log (a build with 321) logged
  `Ray Reconstruction on=` 1,317 times in 5 minutes (658 `on=false`): whenever no guide set
  had exactly the upscale's title frame, 321 fell back to DLSS Super Resolution for
  that frame, and the two features keep separate histories, so detail (beard, stucco)
  went grainy and back every few frames. The owner confirmed the grain only happens with RR
  on. 322 takes the newest guide set of an earlier frame (at most 2 back) instead; a
  test run (20:58, credits and first world seconds) flipped once, 1,016 upscales exact, 424
  one or two frames old, 2 none of 1,442. Why about 3 in 10 upscales find no guide set of their
  own frame is not found (frame numbers of thin lists vs the G-buffer list): older guides
  are slightly misaligned on fast pans. Not checked in the balcony scene.
  **To check patch 321:** bench labels `rr-night-off` and `rr-night-on` (same warmed
  save, frame generation and neural rendering off), then the log line
  `Ray Reconstruction evaluations recorded` rising and no
  `all guide slots are still in use`. `DARNER_RAY_RECONSTRUCTION=1`, F1 > Picture > RAY RECONSTRUCTION, off
  by default (the old `DARNER_DLSS_RR` line is still read by nothing). DLSS-D
  takes DLSS SR's place; `crate::rr` makes its guides right after
  `CS_GenerateMaterialMasks` (`f0c91b4d2578f5bf`) from the G-buffer, decoded from
  the title's own shaders: target 0 base colour and material id in alpha; target 1
  smoothness in red, octahedral 12+12-bit normal in gba; target 2 F0 stored as x
  with F0 = x²(2 - x²). Approximations: specular albedo assumes N·V 0.8, surface
  motion stands in for reflection motion, metalness is estimated from F0, and the
  title's own denoisers still run before it. Needs `sl.dlss_d.dll` and
  `nvngx_dlssd.dll` beside the other DLSS files (copied on the owner's PC; the DLSS
  download now includes them). **To check:** the log says
  `first guide images made from the G-buffer` and `Ray Reconstruction on=true`;
  picture and base FPS with it on and off, RT on.
- Lead for the night-road contour blotches and frame-to-frame reflection noise:
  DXR presents non-opaque candidates in its own order, including ones behind the
  hit the ray finally stops at, while the console's walk prunes them. Upstream's
  `DARNER_HWRT_MIN_T=1` (off, under test) keeps a running minimum of hit
  distances order-independent; other kinds of accumulators in a lifted ray loop
  are not covered. It is in the shader cache key, so turning it on translates
  every shader again. **To check (the owner's OK needed):** bench copy at night under
  headlights with and without it.
- Shader cache start cost: by the 6,000th hit, bench V473 runs had spent 19-58 s
  reading translations and 12-39 s reading their metadata, one small file each.
  Patch 190 (shader pack) reads them from one mapped file from the second start on.

Read from logs on 9 December (V471-V473, no game run):

- The red flash the owner saw (V473 17:20, the colour strip `t01300.337-f59129-red.ppm`)
  is a club scene's own red light before a cut to black: not a runner fault.
- Whole-picture flashes (V473 17:08, 17:10, 17:33): one frame with no sunlight
  and no sun shadows (dark), or overexposed with the trees gone (bright). In 19
  of 30 such flashes a fixed set of compute pipelines did not run in that frame
  (`7d165f4398252728`, `3e828912260f63e1`, `5b7af3b2c2cfe892`, `5ee34f7a7bdae85b`,
  `00167d58cc5a78d7`, `2c21eabe9e9c0bd4`, `9e096a1111c6faaa`, 4096 groups each;
  `a25ed0e3d4d521ba` at half). Only 6 of 30 show the opposite. The tree flicker
  strips show no such lean (265 against 238), so that is a different cause. Next:
  find what makes the title skip those dispatches (a value it reads back that is
  not ready yet?).
- Shader names (9 December): a run with `DARNER_SHADER_SAVE=<dir>` saves each title shader as
  `<hash>.<stage>.cdxil`; the name is the string before `_<8 hex>_Wrapped`. The table for this
  title is `%LOCALAPPDATA%\Omega\darner\shader-names.txt` (13,156 shaders; not in Git). The
  passes missing in the dark flashes are the wind simulation (`CS_MarkBoundaries(Late)`,
  `CS_CopyLatestWindFieldForRenderingWithSmooth`, `CS_AdvectFromParentStep`,
  `CS_PreProjectionChild`, `CS_ProjectionIteration` at half): it steps at a fixed rate, so
  fewer steps mean the title saw a shorter frame time. In all flicker strips the wind passes
  are as often missing as extra (521 against 486), so they are a sign of frame timing, not the
  cause. In tree flicker strips the title leaves out `VS_HairStrandGeometry` +
  `PS_HairStrandVBuffer` and its `PS_SmhCascadeShadow` draws (208 against 55). Also leaning:
  `CS_LUT3DBakeColorGradingAdjustments` (287 against 22), `CS_Primary_ResetVirtualTable`,
  `CS_2GBufFixupAndClearTemp`, `CS_HairTileClassify`, `CS_ProjDecalClassify` (about 220
  against 60): frames where whole passes moved to the next frame.
  Caution: the strand rows mostly read 8 / 16 / 0 draws (a frame's draws counted in the next
  one, since thin lists record after the present), so they are bookkeeping, not proof that
  the title left the hair or foliage out. The pass counts cannot settle these flickers.
- **Correction, 10 December:** the cut-down frames below are not real. Patch 187 counts what
  the title writes down at its calls: about 7,500 draws every frame, also at the events. The
  report's frames began at our present, which the line's thread runs by a varying lag, so a
  frame's work was split across two (1,244 then 12,264 written). Patch 188 counts frames from
  the title's Present call. `DARNER_ASYNC_SUBMIT=0` is not taken with thin lists on (the log
  still says `=1`). The flicker itself (foliage, skin, car marks) is real and still open.
- Cut-down frames (9 December, patch 186, V483 diag bench `20261209-212542-f-base`): the
  strips caught the foliage vanishing (t00124, f41098) and the hand's skin black (t00261,
  f44406). In those frames the report shows about a quarter of a frame's draws, no grass or
  hair strand passes (`VS_HairStrandGeometry` + `PS_HairStrandVBuffer`, 67,000-183,000
  instances; `PS_SmhCascadeShadow`, `PS_SmhLocalShadow`), and much of the frame's compute
  missing. With `DARNER_THIN=0` (and `DARNER_ASYNC_SUBMIT=1`) a 240 s run had 0.5 events a
  minute and no cut-down frames, at 16.4 base FPS against 23-25 with thin lists (2.5 and 19.5
  events a minute). 3 of the 6 cut-down frames came within 3 frames after the title's present
  stood over 10 ms at the line's gate (1% of frames otherwise). The frame interval was 1 ms, so
  origin polls do not time out. Untested lead: the title skips passes whose earlier results
  (read back behind a fence) are not ready, and thin lists signal those fences later. Next:
  rerun `DARNER_ASYNC_SUBMIT=0` with thin lists on (stopped early on 9 December).
- Copy-backs on (`DARNER_WC_NO_BACK=0`, `DARNER_NONCOHERENT_NO_BACK=0`) do not cut the flicker: A-B-A
  events 3.7 and 11.6 a minute against 10.7 and 11 with them off, and 2-3 fps slower. Ruled out.
- Patch 184 found no texture written through another view in a bench run. 13
  textures were still found changed late, most with pages shown elsewhere and
  looks 200-254 (painted textures): probably written by the card, not the CPU.
- Memory (bench 9 December 16:05): windows onto title memory take 5.2 GB of the
  card. 192 sized windows hold 1266 MB of which 17% is in use; 658 unsized ones
  hold 3948 MB. The owner's play reached 7 GB of card memory spilled to the PC. The
  A/B of `DARNER_WINDOW_GROW=1` + `DARNER_WINDOW_BUFFER_END=1` is still owed.
- The sampling profiler (`DARNER_PROFILE=1`, on in the owner's settings) costs 22% of
  one core and suspends threads 658 times a second: turn it off when not profiling.

Crash at 22:37 (V469): `omega.exe` aborted inside `nvwgf2umx.dll` (NVIDIA
621.47, `c0000409` parameter 7) on `darner-list-5`, under
`list::execute_indirect`. One occurrence; the page file was far from full.
The other Windows entries since 5 December are hangs, not crashes. With thin
lists off no `darner-list` thread records. The dump is
`%LOCALAPPDATA%\CrashDumps\omega.exe.31080.dmp`.

### Slow opening cinematic and lag that lasts until the map (8 December)

Read from the owner's V444-V448 play logs (no game run). In the slow stretches the
card is idle about 88 % of the frame, no pipelines are being made, and the
submitting thread prepares in 25-30 ms. The time goes to the thin-list
threads: the `list calls translated by threads of ours` line costs 2.8-3 µs
a call in normal gameplay and 10-35 µs a call in the slow mode (V448 08:36:48
cinematic: about 52,000 calls in 1,200-1,500 ms of thread time a frame). The
mode switches on and off abruptly and lasts minutes: V448 23:51:13 to
00:03:33 (about 11 µs a call at 10-12 FPS, against 24 FPS before), 21:36-21:42
in the Series S log. Counters that rise with it: texture queue slots due
(about 190 to 1,600, served 22 frames late), `placed texture views` rewrites
about 4×, the texture queue lock taken about 4×. Host memory pressure was on
in both fast and slow stretches (3 GB free of 31.6 GB RAM, commit charge about
52 GB), so it is not the switch by itself. The OS also lowered the VRAM budget
(15,282 to about 14,700 MB) repeatedly in the slow stretches. Next: sample the
thin threads' stacks while it is slow (an in-process sampler that unwinds with
`RtlVirtualUnwind` and writes module RVAs, symbolised offline with dbghelp
and the build's `omega.pdb`), then fix what it shows. A preload screen alone
cannot fix this.

Later reading (preload thread, 8 December): a menu or the map switches the mode
both ways. V448 23:51:02 (a 104 FPS menu frame) then slow until 00:03:49 (a 67
FPS menu frame), again 01:48-01:57; the 08:36 cinematic stayed slow until the
map at 08:39:22 (82 FPS, 715 draws), then 3-4 µs a call. Draw counts are the
same in both modes, no pipelines are waiting, and slot eviction
(`DARNER_SLOT_EVICT`) only shows in one of the two runs. Patch 142 adds a line
beside the thin line: the threads' own user and kernel time against the wall
time, page faults and free RAM. Read it in the next slow stretch: if the
threads' own time grows with the wall time, it is work (or page faults, in
kernel time); if not, they wait (a lock, or not scheduled).

Cause found (8 December, V456 log `omega-play-20261208-162641-16408`): the
2.5-3 FPS stretch was the first ~40 s in the world. Entering the world took
free RAM from 8 GB to under 1 GB, the process took 12,000-90,000 page faults a
frame, the heap buffer pass took 27-31 ms instead of about 1 ms (waits for it
100-150 ms), and the list threads ran only 10-15 % of their wall time (patch
142 line), so they waited on memory, not work. Upstream's own note on
`DARNER_KEEP_RAM_GB` describes the same mode (Windows cut the working set from
15 GB to 2 GB, half speed for minutes). Patch 172 turns that minimum on by
default: 45 % of RAM, at most 16 GB (13 GB on a 32 GB PC), halved if Windows
refuses; `DARNER_OMEGA_KEEP_RAM=0` turns it off, `DARNER_KEEP_RAM_GB` still
sets a size. Patch 173 adds the working set to the patch 142 line, so a log
shows whether a slow stretch is a trim. To check: the first cinematic's FPS and
the 142 line's page faults and working set.

### Preload never saves its pipeline library (fixed by patch 140)

Cause: `darner preload` runs warm's step 2 on threads of its own process
(runner-65). Their first pipeline opened the host library (`library()`, a
`OnceLock`) before step 3 named its folder (`use_library`), so the process kept
an empty library with no folder; step 3 stored ~7,000 pipelines in it and the
save had no folder to write to. Patch 140 opens no library until its folder is
known (`DARNER_OMEGA_LIBRARY_WAITS_FOR_FOLDER=0`: as before). The first preload
after it writes the library once; later ones should store almost nothing.

Every `omega-preload-*.log` since 7 December ended with
`saving the preloaded host pipeline library` / `7,0xx host pipeline library
entries remain unsaved` (`library.rs` `check_preload_save`). No library warning
is printed, so `save_inner` or `save_library` returned `Ok(0)` with `added`
still set; candidates are `COMPACTED`, `library.cache` being `None`, or an
early return in `save_inner`. Each launch then rebuilds about 7,000 pipelines
(about 23 s), and the launcher cannot mark the preload complete. The game's own
save at exit works (the adapter library was written at 08:50 on 8 December).


### Foliage buffer refresh

A recent table stamp also covers slots that merely appeared in a table.
The buffer heap sweep used that stamp to discard the cached refresh range
for an already tracked buffer, even if a shader could still index it.
A raw descriptor rewrite on the same path could update the address but
never mark the buffer to be swept, including when the address stayed the
same and only the view's range or stride changed. Patch 133 keeps tracked
buffers eligible for the sweep and marks these rewrites for the next pass.
Set `DARNER_OMEGA_REFRESH_TABLED_BUFFERS=0` to compare the prior behavior.

In V448's overnight Series X capture, frame 210104 has a brief dark change
in the vegetation and ground to the right of the car. The camera is
moving and the middle frame has fewer recorded passes and texture
updates, so the capture does not attribute the change to a slot.
Verify patch 133 on warmed Series S 1080p with RT and Frame Generation off.
Compare a stationary foliage view and the same slow pan, including
draw drops and heap sweep time. Foliage flicker and the separate RT
shadow issue remain open until gameplay confirms the result.

Patch 136 (8 December) closes a gap the thin lists left in the heap
buffer pass, which brings the buffers shaders pick by index up to date
once a frame. The pass went by the frame the game was in when one of our
threads translated a list. Translation lags the game, so a list left over
from frame N, translated after the game began frame N+1, ran N+1's pass
before the game had written N+1's buffers. The next submission (frame N's
last) claimed its copies, and N+1's own lists skipped the pass. Buffers
picked by index, plant instances among them, then showed what an earlier
frame left in their copies: trees and bushes gone or bare for one picture,
more often with more translating threads, as the 5 December thread-count
runs showed. The owner's V448 log of 8 December rules out the other two
suspects: no indirect record ran empty for the 2^27 list budget and no
draw was dropped in the whole run. larpcity/larp has no thin lists, so it
has no such fix to port. With patch 136 the pass goes by the frame of the
list that runs it, and a late list leaves it to the game's current frame.
`DARNER_OMEGA_LIST_FRAME_PASS=0` restores the old behaviour. Every five
seconds the log line `heap buffer pass by the list's frame` counts the
late lists and how many would have run a pass too early.


Ray tracing speed (8 December): with RT on and off the card is 89-95 % busy in the owner's V448 logs, so RT's roughly 10 ms a frame is card work. Patch 135 (`DARNER_OMEGA_RT_FAST_TRACE`, on unless `0`) builds the TLAS, which is always built anew, and BLASes that are never refitted for fast tracing instead of with the title's update and fast-build flags; same structures and picture. Details and the check are in the performance notes.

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
The owner's house corner itself.
Patch 71 (`runner-71-rt-keep-shown-blas.patch`, `DARNER_HW_RT_KEEP_SHOWN`, on
unless `0`; 6 December, not yet checked in game): upstream gives every BLAS
whose build waits for a later frame's budget host address 0 in the remap
table, so its instances are masked and the object drops out of rays until the
build runs, even when an earlier build of it exists. The patch keeps that
earlier build (the structure `shown` names, built in lists already submitted)
until the new one is shown. Evicted BLASes and first builds still wait masked.
Verify the balcony corner and the palms in daylight, stationary and panning,
and read the budget line's `waiting ones kept on their earlier build`.
Patch 111 retains an unchanged BLAS snapshot when the TLAS uses the same remap
table. This avoids sending another reference to the same snapshot through the
retirement queue. Measure submission cost in warmed Series X 1080p DXR play.

On V440, the owner reported dark noise that cleared as he moved toward an RV
and continued to see foliage flicker. Around the 08:43:51 RV capture the
Series X log had no dropped draws, no increase in missing host TLAS lookups
and no RT build backlog. The single-frame detector recorded no events in
that interval. Check the same RV by approaching, stopping while the patch
is visible and backing away. That separates a distance-linked detail
transition from an effect that settles while the camera is still. Keep
the approach on the same save with hardware RT and Ray Reconstruction
recorded.

The 20:24 V440 screenshot also shows a dark patch on the purple car's
roof. The nearest saved strips (frames 13004 and 13085) show a menu
transition and camera movement. Their pass reports cannot isolate the
paint artifact. Keep the paint in view while approaching and while
stationary for the follow-up.

At 20:44 V443 also showed a dark mottled patch across a road in the opening
cinematic. The wider two screenshots are byte-identical. The tighter
view shows a less pronounced patch, but its framing differs. These
images cannot establish whether the artifact clears with a stationary
camera or shares the car paint's cause.

The V444 cinematic screenshot near 21:01 shows black speckling on the
lower road and discrete dark marks farther up the street. The nearby
five-second sample logged 2.5 base FPS and zero dropped draws. Compare
the same cinematic view with the earlier broad shading patch. The
speckling could come from a different pass.

The same session detected twelve local flicker candidates around 08:43:05–09
and twelve more around 08:44:41–48. The strips are sampled before frame
generation. Two inspected strips include camera movement, so the event
counts cannot identify the foliage pass on their own. Draw counts were
absent from these strips. Capture a slow foliage pan and a stationary
view with **Flicker capture** and **Flicker draw counts** together to get
the per-event RT, texture and draw counters.

| Issue | Evidence and what to check |
| --- | --- |
| larp parity for RAM and FPS | Compared on 6 December with larp (gamingwithhomie/larp, `a8ad2c1`), whose FAQ credits four things for its lower RAM. The runner already has its own form of three of them, so they were not copied over: **tiled/reserved buffers** (larp `sparse.rs`: RT structures, position pools, streamed geometry): the runner places BLASes in shared heaps (`DARNER_HW_RT_BLAS_HEAPS`, on), backs aliased targets with reserved resources (`alias_rt`, patch 43) and can hold title-buffer copies tile by tile (`pagebuf`, `DARNER_PAGE_BUFFERS=1`-`4`, off: mode 2 cost 93 ms against 37 ms of card time downtown on an RTX 5070, mode 3 keeps only the PC-memory windows tiled). **Pooled placed textures** (larp `texheap.rs`, D3D12MA heaps): the runner's texture pool (`pool.rs`, on; `DARNER_TEXTURE_POOL=0` turns it off) cuts title textures from blocks made once and places small ones at 4 KiB (`DARNER_POOL_SMALL`, auto). **Disk-backed PSO release** (larp compiles about 95,000 pipelines in the game process and lets each go): the runner makes them outside the game (the warm-up; on threads of one process since patch 69) and the game loads only the ones it draws from the pipeline library, so they never fill the game's RAM. The fourth, larp's graphics-heap feed, is the separate large port (the host copies of title memory, about 5 GB). Ported: patch 67 (larp PR 29: each pipeline-list walk reads and hashes a shared shader once, for warm-up, library names and the early list) and patch 68 (larp PR 28's idea: draw and dispatch counters on a cache line per recording thread instead of one shared line). Patch 90 (`runner-90-heap-feed.patch`): larp's graphics-heap feed, ported by Codex and rebased onto 01-83 on 6 December. Off unless `DARNER_OMEGA_HEAP_FEED=1` (`DARNER_OMEGA_HEAP_FEED_CHECK=1` adds checks), known build `b99f876b` only, refused with `DARNER_PORT_CONSTANTS=1`. Seventeen verified title entry detours announce heap writes, and the host feeds one device-local copy of the title's 174 MiB graphics heap through the relay COPY queue instead of watching and copying its pages. It builds and its darner-gpu, darner-game and darner-loader tests pass; not benched yet. **To check:** `DARNER_OMEGA_HEAP_FEED=1` on the bench save against a run without it (FPS, 1 % low, private RAM) and the `heap feed` lines in the play log. Second pass on 6 December (larp `5b171e5`, larp-amd `a02f916`): patches 91 (one-time LUT passes made at creation, larp `c048b3a`), 92 (raw nulls for raw and structured unordered buffer views, larp `eab4d21`) and 93 (`DARNER_SWEEP_AHEAD` on, as larp `5b29228`; removed again after a bench with VRAM over budget, opt-in with `DARNER_SWEEP_AHEAD=1`); what was checked and left is in the performance notes. **To check:** the bench save for FPS, 1 % low and long frames against patch 88's runs. larp PR 27 indexes its DirectStorage destinations for its own pager, which the runner does not have, so there was nothing to port. Both patches pass a Windows `cargo check`/`clippy` of `darner-gpu` with their tests; the tests themselves need a Windows run (`cargo test -p darner-gpu known::tests::a_shared_container_is_read_once_per_walk striped`). **To check (The owner):** a warm-up (Prepare shaders) should take less time in its naming and making phases than the 5 December one, with the same pipeline counts; gameplay FPS and 1 % low on the bench save should be unchanged or slightly better, and the log's frame line should still report draws and dispatches. For a RAM test, `DARNER_PAGE_BUFFERS=3` in `darner-settings.txt` tiles the PC-memory windows (compare private bytes, shared GPU memory and FPS against a run without it, then remove the line). |
| Shader warm-up speed | The 5 December Series X warm-up (launcher's Prepare shaders, V317) made 75,015 pipelines at about 9 a second: `omega.exe preload --all` handed them to 8 to 10 `warm --these` processes of 40 pipelines each, at idle priority, and every one of those processes started the driver and the host device again, read the whole pipeline book and loaded the translations of its shaders again. larp makes the same set on threads of one process (three quarters of the logical processors; 83,579 pipelines in 253 s on 32 threads in its notes). Patch 69 (`runner-69-warm-on-threads`) does that: the book is read once, 9 threads on the 9600X take the next pipeline from one queue, each shader and its translation is loaded once, and patch 67 already reads and hashes each shared shader once. Crash safety stays: each thread notes the pipeline it begins and finishes in `pipelines\warm-in-flight.txt`; after a crash the next warm makes the few it had begun in processes of their own (which name the bad one in `warm-bad.txt`), and a pipeline over 180 s is named there and ends the warm. The warm-up starts the preload again by itself after a bad end, 3 starts at most. The set of pipelines is unchanged (every known one, as before); only how they are made changed. `DARNER_OMEGA_WARM_THREADS=0` goes back to processes. larp's shader-cache line-endings fix (its `.gitattributes`, `eol=lf` for the translator's sources, so a CRLF checkout does not change the cache key) is already covered twice here: the repository's `.gitattributes` checks out everything but `.cmd`/`.ps1` with LF, and the runner's `crates/darner-gpu/build.rs` strips `\r` before it hashes the translator. Nothing to port. The owner reported on 6 December (after patch 69) that the warm-up was still slow, not as fast as larp (no log read yet). Patch 74 (`runner-74-warm-up-larp-steps`) does the other steps larp's way: with a pipeline book, the preload no longer reads every title file to translate every shader first (larp translates on the pipeline threads; here naming and the pipeline threads translate what the cache lacks, with an `N of M pipelines named` line every 2 s), a precompile that does run skips finished files (`DARNER_PRECOMPILE_SKIP_DONE=1`), the library step uses three quarters of the processors with slow pipelines first (`DARNER_PRELOAD_SCHEDULE=1`), and a finished preload is marked by translator, card and driver (`DARNER_WARM_SHARED=1`), so a new omega.exe no longer opens the full preload window at its first start after every update. `DARNER_OMEGA_PRECOMPILE=1` and `DARNER_WARM_SHARED=0` restore the old behaviour. **To check (The owner):** after updating, the first start should not open the preload window once a warm-up has finished on this build or a later one with the same translator; a warm-up should go from `Shaders: translated as the pipelines that use them are made` straight to `N of M pipelines named`. Then: with the game closed, Update the launcher (builds V-next) and run Prepare shaders. In `%LOCALAPPDATA%\Omega\darner\logs\warm-up.json.log` look for `making N pipelines on 9 threads of this process`, then the `N of M, T s` lines (pipelines a second = N / T) and the final `made in ... s ... ms each` line; the Warm-up page shows the rate too. A warm-up after this update only makes pipelines not made before, so the full gain shows after the next driver or translator change. For a like-for-like A/B now (nothing deleted), in PowerShell with the game closed: `$env:DARNER_OMEGA_WARM_THREADS='0'; & "$env:LOCALAPPDATA\Omega\runner\omega.exe" warm --again --limit 3000` (old way), then `Remove-Item Env:DARNER_OMEGA_WARM_THREADS` and the same command again (new way); run each twice and compare the second runs' `made in ... s` lines. Then play once and check that nothing compiles at the menu that did not before and that the log has no `warm-bad` lines. If the warm-up stops with a driver crash, it restarts by itself; send the log if it fails three times. Record the rate in docs/performance.md. |
| Runner build takes too long in the launcher | The owner, 6 December: Update spent most of its time building the runner, even when only the launcher changed. Three causes in `scripts/Build-OmegaRunner.ps1`: (1) every build reset the managed source to the release and applied all patches again, rewriting every patched file and the locales; `darner-core`'s build script watches `locales`, and every crate depends on `darner-core`, so each build compiled all ten runner crates again. (2) The build name changed at every commit and is compiled into `darner-gpu` (`DARNER_BUILD_NAME`, `OMEGA_MENU_FOOTER`), so a docs or launcher commit recompiled `darner-gpu`, `darner-hle` and the app. (3) The checkout wrote `.git/logs/HEAD`, which `darner-gpu`'s build script watches. Changed (not yet checked on Windows): the patches and the icon are applied to a git tree and the folder is checked out at it only when it differs, so only changed files are written; the build name is the version of the last commit that changed the runner (docs/runner.md). Fat LTO still re-optimises the whole program whenever any runner crate changes; since the next commit the crates before it compile in 16 codegen units (`-OptimizedBuild` keeps 1). Bench the save once after that build: gameplay FPS and 1 % low should match V-before. **To check (The owner):** with the game closed, Update once (the first build after this change compiles everything one last time, since the folder moves to the new layout). Then Update again with no new commits, or after a commit that only touches the launcher or docs: the runner step should print `Runner source unchanged`, cargo should print no `Compiling` lines and finish in seconds. After a commit that changes one runner patch, only the crates that patch touches (usually `darner-gpu`, `darner-hle`, `darner`) should compile. F3 and the F1 footer show the runner's version, which can be lower than the launcher's. The owner noted a manual build used to be quicker than the launcher's: the builds the owner remembers were probably the old Victory runner's, whose profile had no LTO; the launcher and `Build-Omega.ps1` run the same script and cargo command. One launcher-only difference fixed: when cargo was not on its PATH, Update used a toolchain kept beside the checkout (`omega-tools`, with rust-lld) before rustup's, and a build from the other side then recompiled every crate in the shared cache; rustup's comes first now. **Where the time goes (6 December, cross-build of the Windows target with fat LTO and 16 units on a 4-core cloud machine, from scratch, 6 min 10 s):** the final step (the `darner` program: fat LTO, one module optimised and compiled on one thread) took 257 s, `darner-gpu` 71 s, `darner-hle` 23 s, `darner-shader` 21 s. `-Ztime-passes` puts 262 s of the final step in LLVM's fat LTO, spread over 17,851 functions (the largest, `Host::submit`, 3 s), so there is no one function or module to split: `darner-hle` itself is not slow, the last step is, and any change to a runner crate runs it again. With thin LTO the final step took 89 s and the whole build 3 min 26 s. `Build-OmegaRunner.ps1 -ThinLto` builds that way, in its own cache (`darner-target-thin`), with "thin LTO" in the build name. **To check (The owner, or a local thread with the game closed):** build once with `-ThinLto`, bench the save as usual, then build again without it and bench again; if gameplay FPS and 1 % low match, thin LTO becomes the default. **Benched 6 December on the owner's PC (Main `0e0a273a`, 8-minute release runs, medians):** `-BuildOnly` took 109 s with thin LTO (fresh cache) against 216 s with fat (incremental); fat 15.7 (a slow-mode run) / 23.5 / 25.8, thin 23.3 / 23.3 / 23.5; normal-mode means fat 24.7 (n=2), thin 23.4 (n=3); private RAM about the same. Thin costs about 1.3 FPS, so fat stays the default for Update and `-ThinLto` stays an opt-in for quick development builds. Excluding `%LOCALAPPDATA%\Omega\darner-target` from Windows Defender's real-time scan also speeds up every build (your call; it needs an administrator). |
| Objects in wrong colours until they fix themselves (green signs, purple cars, leaves as white shards) | V320, 5 December 17:37-17:38 (The owner, Series X 1080p RT, warmed cache, 131 pipelines still compiling, 27.1 GB RAM): over 200 `a texture picked by index changed after its upload with nothing to tell of it` warnings (only the first 200 are logged), `blocks_shown_elsewhere=4`, `looks=254` (the late-paint schedule) and up to 2016 frames after the upload. Textures the title repaints through another view of their pages are looked at every 240 frames once the early looks end (`DARNER_OMEGA_LATE_PAINT_FRAMES`), and `DARNER_PAINTED_EVERY` is off. Bench next: `DARNER_PAINTED_EVERY=2` with `DARNER_OMEGA_LATE_PAINT_FRAMES=60` for its cost, then make it the default if cheap. Pipelines still compile in new places after a warm-up (it builds only those earlier runs made). **Second cause found in the source (6 December):** the play defaults set `DARNER_KEEP_SHOWN=2`, so a slot the streamer reuses for a different texture of the same dimension (another decal, another car's map, a mask) kept showing the old texture until the new upload ran: decals, road markings and props in the wrong colours for a moment. Upstream's own default, `checked`, keeps only the same texture (another view, more or fewer levels, or moved with the same bytes). Patch 77 makes `checked` the default, and with `DARNER_NO_NEUTRAL=1` the other slots show a tiny copy of the right texture instead of another texture or gray. **To check (The owner):** drive the same route past signs and road markings with RAM full; green signs, purple cars and decals in odd colours should no longer appear. Separately, the decal heap tidy-up (`CS_DefragHeap_ComputeRelocations`, patch 76) is left out, which upstream also does; if decals or road markings still change colour, play one session with **Decal tidy-up and heat haze** on RUN BOTH to rule it out. `DARNER_KEEP_SHOWN=2` restores the old behaviour. **Third cause (6 December, the owner's 02:07 log):** 200 of those warnings, 127 in the last minute under memory pressure, each with 4 to 6 blocks shown elsewhere and found about 16 frames after the upload (the second look, 4 + 12 frames): the title paints these through another view of their pages, so only a look finds the change, and the old picture stood for up to 12 frames. Patch 83 (`runner-83-look-at-aliased-textures-early.patch`, `DARNER_OMEGA_ALIAS_EARLY=0` to turn off) looks at small textures with pages shown twice 1 to 8 frames apart until about 46 frames after the upload. **To check (The owner):** the warnings' `frames_after_upload` should drop to 5-6 or so, and texture-pass time in the frame line should not rise noticeably. The same log also hit `NO ROOM, NEW TEXTURES WAIT` (13,480 MB wanted against a 13,290 MB line) with eviction blocked for 24,798 index-picked textures, so new textures waited while VRAM was full; the RAM/VRAM work covers that side. At 21:46:28 UTC on 7 December, V444 Series S 1080p with RT off showed a very green fish underwater. The surrounding log reported no flicker and no dropped direct draws, and the texture pass counters cover the whole scene. They cannot identify the fish's texture or establish a fault. Compare the same fish near the surface or against a known-good capture before grouping it with wrong-coloured vehicles. |
| Interior reflections, fog and particles | Jason’s bed, door trim, blinds, glass and mirrors have shown exterior sky highlights. Indoor fog, dust and smoke can get overbright. Current fixes use scene depth and room flags. Check a daylight and night pan past the bed and door, with the window visible and off-screen. Keep legitimate outdoor reflections and room lighting. |
| Outdoor dark reflection patches | V259 showed dark patches on a van and roads that shrank or faded on approach. V262 restored the opaque reflection miss pass while RT is active. Repeat the same approach and hold still to distinguish camera motion from temporal decay. The owner reported on 5 December, on V309, the same darkness that shrinks and goes away, plus dark horizontal stair-step stripes in sunlight on a concrete driveway, blotchy dark noise in a car headlight pool on the road, and the upper-wall shadow at a house balcony corner toggling between frames. Patch 46 (`DARNER_HW_RT_TLAS_FRESH`) and upstream PR #294 did not fix the balcony. Suspects: geometry left out of the TLAS while not resident or while a thin list translates on another thread, the shadow ray bias, and stale guides handed to ray reconstruction. |
| Whole screen flickers dark (once red); objects flash white | The owner, 6 December, from the owner's last run before patch 70 (build V345 or earlier): the picture went dark for a moment, once maybe red, hard to see. Not yet read from a log. Leads from the source: (1) a bindless buffer slot made null until a later-translated draw made it again (fixed by patch 70, `DARNER_KEEP_BUFFERS`, which that run did not have): a tone-mapping or exposure buffer read as zeros darkens the whole frame; (2) a frame whose draws were dropped because their pipelines were still being made (upstream's note on `DARNER_HOLD_DROPPED`: such frames came out black on a library that lacks the pipelines; V320 still had 131 pipelines compiling in a warmed run). `DARNER_HOLD_DROPPED=1` shows the last whole frame instead, but holds frames up to 2 s while any draw is dropped, so it is not a default. (3) A target read before it is rendered: patch 77 keeps those on the gray stand-in rather than zeros. **To check (The owner):** with **Flicker capture** on, BLACK events in the `flicker:` lines of the play log and their strips; each strip's `passes.txt` shows dropped draws and slot counters beside the event. Send the latest `omega-play-*.log` if it happens again. **Cause found in the source (6 December, patch 97):** with patch 77 on, a target whose view could not be made, in a slot that already showed that very target, was still given the gray stand-in (0.5 in every channel), because Omega's keep-targets-gray check came before the one that keeps the same texture. As an exposure or grading target that darkens or tints the whole frame; as a lighting, reflection or bloom target it reads far brighter than the scene, which fits the owner's second report the same day (bench on Main c394030: some objects flash white for a second). Patch 97 (`runner-97-targets-keep-last-picture.patch`) keeps the slot on the very target, as the console's memory would hold last frame's picture (`DARNER_OMEGA_TARGET_KEEP=0`: gray, as before); targets with nothing of their own shown before stay gray. A `flash watch: targets read before they were rendered showed the gray stand-in` warning (at most once a second, with the frame) says when gray is still used, and the strips' `passes.txt` counters gain `targets: read before rendered, gray stand-in` and `... kept their last picture`. Patch 98 (`runner-98-flicker-whole-picture-dips.patch`): Flicker capture's BLACK and FLICKER tests missed a whole screen that goes dim, not black, for more than one present; the worker now logs `flicker: the whole picture went darker (or brighter) and came back` for 2/3 of the tiles changing by over 16 levels and 30 % for 1 to 8 presents, with the title frames, and writes `<t>-f<frame>-dip-<how>.passes.txt` with Flicker draw counts on. **To check (The owner):** after the next Update, play with Flicker capture on; if a dark or white flash still happens, send the play log and search it for `flash watch` and `the whole picture went`. If white objects remain while no `flash watch` line is near, the next lead is slots that keep another texture of the same dimension while the right one uploads (`DARNER_KEEP_SHOWN=2` with `DARNER_NO_NEUTRAL=1`); `DARNER_NO_NEUTRAL=2` shows the right texture's tiny copy there instead, at some cost to bench. |
| Particles drawn as squares | The owner reported on 5 December, on V309, that smoke and other particles sometimes render as plain light squares, such as engine smoke beside a car's front wheel. It comes and goes while RAM and VRAM are full. **Cause found in the source (6 December):** while a texture's upload waits, its slot showed the gray stand-in, R8G8B8A8 0x80: half alpha over the whole quad, so a particle draws as a light square and a decal as a gray patch. Patch 77 (`runner-77-right-texture-while-waiting.patch`) turns on upstream's `DARNER_NO_NEUTRAL=1`: the slot shows a tiny copy of the very texture (its smallest level), else what it showed, else zeros (transparent). Its cost on V294 came from reading every waiting slot's tiny copy again at each look; tiny copies are now read again every 8 frames (`DARNER_OMEGA_TINY_RECHECK`). Targets not rendered yet keep the gray stand-in (`DARNER_OMEGA_ZERO_TARGETS=1`: zeros). **To check (The owner):** the same smoke beside the wheels and sparks while RAM is full; the log's `textures meanwhile` line every 600 frames should open with `CLEAN` or a small count; base FPS and 1 % low on the bench save against the build before. `DARNER_NO_NEUTRAL=0` in `darner-settings.txt` restores the gray stand-in. |
| Water, puddles and shoreline | Black squares have appeared under boats, near docks and in puddles. Some beaches have turned dark or reflective while the character stands on dry sand. Verify water lighting, shoreline masking and puddle reflections together at the original locations. |
| Texture and character corruption | Green vehicles and foliage, black signs and buildings, brief road texture swaps, and disappearing heads or limbs have recurred. Check a long drive that reaches the local memory budget and a crowded scene. Inspect resource lifetime and mip/view identity before altering the materials. The runner's play default `DARNER_KEEP_SHOWN=2` keeps showing a slot's old texture of the same dimension while 21,000–27,600 textures wait to upload, as the V253–V264 logs show. Test `play.ps1 -More @{DARNER_KEEP_SHOWN='3'}`, which hurries those uploads, on the same route. |
| Ray-tracing and frame-generation stalls | V262 retains 2× frame generation when severe stalls recur. Streamline can still pause generated frames. Verify sustained Series X output and distinguish actual hardware RT from the selected setting using the log. Record base frame times and look for stalls in residency, write tracking or GPU work. The owner reported on 5 December that 2× sometimes stayed with 6× chosen until the F1 menu or a change of focus; the owner's log showed 2× for 3.5 s and 15.5 s. The driver's lowered maximum was kept until the wanted count changed, and the stall guard needed 30 frames in a row under 100 ms to recover. A fix that asks again every 5 s while clamped and recovers after 2 s and 10 frames without a stall is written; it lands as patch 53 after its unit tests and an in-game check. |
| First run of a new runner build stuck at one frame rate | The owner reported on 5 December that after a new build the game sometimes never goes above a fixed rate, usually 14 FPS. The runner's notes describe the same on an RTX 5070: every new omega.exe's first run held a flat 14 FPS (Present about 40 ms) and every later run was normal; likely the driver's cache of the program. The classic runner's warm-up restart was never wired up for the runner: the runner's restart passes its `--set` switches on, so arming it would have restarted for ever. From V281, `play.ps1` arms `DARNER_WARMUP_RESTART=10` with a mark per omega.exe hash under `%LOCALAPPDATA%\darner\warmed`, and patch 45 skips the restart once the mark exists. On 5 December the V282 logs showed the restart working once (a 56-second first run, then a normal one), but the mark was named `omega-release` for every build: the hash went into `$build`, which PowerShell reads as the `-Build` parameter, and its ValidateSet refused it. Fixed in `play.ps1` (V284 and later): marks are `omega-<hash>` again, so the next build restarts once more. Check the first start after a build (one restart after about 10 s in the world, then normal FPS) and a second start (no restart). 6 December: the restart is no longer made at every new build. Patch 80 (`runner-80-warm-up-restart-only-when-held`) counts the base frames presented in the first 10 s of scenes and restarts only under 17 fps (`DARNER_OMEGA_WARMUP_STUCK_FPS`; 1000 always restarts, 0 never); a normal first run marks the build and goes on. Upstream's notes tie the held rate to the program's first run with DLSS frame generation (a copy of an exe already run was fast at once, a run without frame generation never held), so `Build-OmegaRunner.ps1` now runs the new omega.exe once with frame generation for about three seconds after installing it (`upscaler-check --device --present`, a small window; left out while the game runs or without the DLSS files; output in `darner\logs\omega-first-run.log`). If that removes the cause, no first start restarts at all. **To check (The owner):** after the next Update, the first start should not restart; the play log line `first start of this build:` gives the measured fps and whether it restarted. If it says it restarted, send that log and `omega-first-run.log`. |
| Game window minimised or invisible | The owner reported on 5 December that the game sometimes minimised itself and was invisible, with no taskbar button. The runner only caught the title's own `ShowWindow` minimise, and only while borderless. Patch 52 (`DARNER_OMEGA_KEEP_SHOWN`, on by default) keeps the window shown when anything hides it and restores a minimise the player did not ask for while the game is in front; each case is logged with the foreground window's process and class. Verified on V309 by hiding and minimising the window from another process: it stayed visible and in front, the log named all three attempts, and the player's own `SC_MINIMIZE` still minimised it. Some of the reported cases may have been benchmark runs closing the game on the owner's screen. If it happens in play, read the log for the line "the game's window was" to see what was in front. |
| Mouse capture does not hold the cursor | The owner reported on 4 December that **Mouse capture** hides the cursor but lets it leave the window. The runner only clipped the cursor when mouse input drives the game, so with a pad the cursor was hidden and free. Patch 41 (`DARNER_OMEGA_PAD_MOUSE_LOCK`, on by default) clips it to the window whenever capture is on, without making the mouse steer the game. Check alt-tab, the F1 menu and a second monitor in borderless fullscreen and in a window. On 5 December the owner found mouse look stopping at the window’s edge: the runner measured the cursor’s movement and the clipped cursor stopped there. Patch 60 reads Raw Input for mouse look instead (as larp does); mouse look needs Controls on Auto or Mouse and keyboard (patch 63 makes Controls the only switch; Mouse and keyboard, Mouse capture and Game keyboard are gone from F1 and the launcher). Verify a full turn in both directions and the F1 menu. Patch 61 adds larp's keyboard extras to the runner's bindings file: larp's `controls.ini` names and comments, left and right modifiers, F keys, the number pad and `InvertY = 1` (or `DARNER_MOUSE_INVERT_Y=1`). |
| Button prompts stay controller pictures while using the keyboard | Patch 95 counts key presses (the 13:52 log on 6 December shows `activity=KeyboardPoll`, `Pad` and `Mouse` switches), but the title loads its icon movie once at start, so prompts already made, the HUD's included, kept their pictures. Patch 99 serves a live icon movie in AUTO: each icon sprite holds an invisible bounds rectangle, the key caps, then the pad pieces (the first named `p`), and the ActionScript block gets the earlier live prompt code (`lnShow`/`lnInit`/`lnTick`/`lnAdded` on `Main`, called from each `Main_Button_<N>` constructor; checked byte for byte against the old Python tool on the real movie). A runner thread, `omega-prompts-live`, looks through committed read-write memory for `lnLo, lnFamily, lnHi` (sentinels `OMEGAPL1`/`OMEGAPL2`) 2 s to 10 min after the serve and writes 2.0 (keys) or 0.0 (pad) on each switch. Log lines: `live icon movie built`, `the title loads the live icon movie`, `live family slot found after N s`, `live family written`, and `live code counters ... made=, switched=` every minute. If `made` stays 0 the constructor hook does not run; `made` rising but `switched` not on a switch means the writes miss. Patch 102 (6 December, after the owner saw both pictures drawn over each other in V403): every piece now carries a colour transform, alpha 0 or 1, written at serve time for the device in use, so only one set shows even if the code never runs. `lnShow` now finds the pieces by position (the first pad piece at (children + 1) / 2) instead of by the name `p`, and switches them by `alpha` instead of `visible`; checked with the old Python tool's verifier and interpreter, not yet built. **To check (The owner):** one picture per prompt in menus and the HUD; then whether it switches live (the `switched` count). Patch 119 (6 December, after V430): unpressed prompts showed one set, but a prompt shown pressed (LT held for LOCALS, DEFUSE) drew both, as the title's press effect recolours the pieces and undid the alpha. Each set now sits under its own mask layer (a large square scaled 1 or 0), written at serve time; colour and alpha cannot bring a masked set back. `lnShow` flips the two masks' scale (children: bounds, key cap mask, key caps, pad mask, pad pieces). Checked with mandy's verifier and interpreter, not built. **To check (The owner):** hold LT on a LOCALS prompt and press A/X prompts: one picture each. Note the play log keeps only `darner_gpu` lines, so the prompt log lines are not in it. On 7 December V444 showed a square Y shelf prompt beside circular RB and X glyphs on the shop HUD. The existing play log does not include the prompt tracker or movie counters, so the screenshot does not establish which UI owns each glyph. Patch 131 serves immutable keyboard-first and pad-first movies and synchronizes all discovered classes to the current family. It looks again when another stored icon movie is first served or the last known slot disappears. This corrects two ways different UI loads could keep different families, including when the player stayed on the same device. The offline prompt tests cover stale and matching family slots. Verify the shelf and held-item prompts both ways in Auto, then in fixed modes. On 8 December the owner saw menu and map prompts always as pad pictures and world interaction prompts as key caps. Every play log since V440 has `the live icon movie was not built`: the masks' veil square (patch 119) had 65536-twip sides, one more than a shape edge holds, so the shape and with it the whole live movie were refused, and patches 99, 102, 119 and 131 never ran in the game. Each movie kept the pictures of the device in use when it loaded (menus at start: pad; world prompts later: keys). Patch 160 makes the square 65534 twips; the reference test on the real movie (`OMEGA_ICON_MOVIE`) builds the live movie now. `DARNER_OMEGA_LIVE_PROMPTS=0` (patch 161) leaves the live movie out. The diagnostics play log (`-PerformanceLog`) now keeps `darner_game::prompts` and the prompt tracker's lines. **To check (The owner):** menus, map and world prompts all show the same set, and all switch when changing between keyboard/mouse and pad; prompts held pressed show one set. V460 (8 December) built the live movie and switched it (`live family written`, `switched=26` in a minute), and the pad pictures came and went, but with the keyboard the account picker bar showed no picture at all. The key cap mask is placed at scale 0, and the title's player seems to change a scale relative to the one it has, so it never opens again. Patch 162 hides a mask by moving it 5000 pixels away (matrix translation at serve, `x`/`y` in `lnShow`) instead; `DARNER_OMEGA_PROMPT_MASKS_MOVE=0` goes back to scaling. |
| Map cursor stays where the mouse was left while using the pad | With MOUSE AND KEYBOARD on, the runner's map hook pinned the title's map cursor to the mouse's last position from the first mouse move until the map closed, so pad users saw it stuck off centre. Patch 103 (6 December): a pad push hands the map cursor back to the title (centred, cursor mode off, as on console) until the mouse really moves or clicks; a move message at the same position (Windows sends those when the cursor is freed) no longer takes it. Not built yet. **To check (The owner):** open the map, move the mouse, then push a stick: the cursor should go to the centre and follow the pad; moving the mouse again should take it back. |
| Game window shows a grey square on the taskbar before the Omega icon | The owner, 6 December. The icon worker posted the decoded `omega-icon.png` to the window, and the title pumps that message only after it has loaded. Patch 96 sets the Omega icon built into omega.exe on the window and its class inside the creation hook, so the taskbar has it from the start; the worker's decoded icon (the same picture) replaces it later. Not built yet (the game was running): check after the next Update that the taskbar shows the Omega icon at once and the play log has `icon: the Omega icon built into the runner, at window creation`. |
| Runner NG window icon blank for a second after launch | The owner, 17 December: the runner's window and taskbar button showed a blank icon for about a second, and the window should be fully ready (icon, title, taskbar button) when it appears. Patch 96 only sent `WM_SETICON`, which the shell asks for with a message the title answers when it pumps, and it does not while it loads; the shell then falls back on the window class's icon, which was empty. Patch 142 puts the Omega icon (resource 1, at the big and small sizes) on the class and the window of every top-level window the title makes, named or not (`OMEGA_EARLY_WINDOW_ICON=0` off); the window the runner makes itself registers both sizes on its class, black behind the picture, and is shown only after its icon and title are set; and the process claims the taskbar identity `OmegaVI.Runner` before any window (`OMEGA_RUNNER_APPID=0` off). Compile-checked only (the game was not started): check after the next Update that the taskbar button has the Omega icon at once. |
| Shader and pipeline coverage | Patch 72 (6 December) lowers the last compute program that stopped at "a lane mask holding lanes elsewhere read as data" (`dbdbf362`): a mask set in every lane outside an EXEC of its writing block is read as the ballot of its bit ORed with the complement of that EXEC's ballot, where one host wave is the whole console wave (folded programs on NVIDIA). A synthetic program of that shape failed with exactly that error before and lowers now; its card check is `a_mask_with_lanes_outside_exec_is_read_as_the_consoles_number_inside_a_branch` in `folded_tests.rs` (Windows, runs on the card). Confirm `dbdbf362` translates in the next warm-up log; if it still stops, its form is the two-host-wave exchange, which this does not cover. The current Series X log still reports a Wave64 translation failure. Record the affected pass and validate its host pipeline before calling coverage complete. Check that first-launch preparation and manual warm-up use the same settings as gameplay and handle cancellation. |

## Launcher follow-ups

**First release install outside a checkout.** The old launcher was a single
file that still needed the .NET Desktop Runtime. Its update controls also
depended on Git and a source checkout. The release bundle now includes the
.NET runtime and links to WebView2 setup if needed. Setup & Updates installs
the runner from a package, verifies downloads before switching the active
slot, and offers repair. Verify first run on Windows x64 without Git, Rust
or the .NET Desktop Runtime. Check install failure leaves the old runner
active, a second package updates it, and Home shows Update only when
the installed launcher trails the published Main branch.

Removing the 1080p buttons left an undefined reference in the graphics
catalog loader. A headless test reproduced that failure and verified
that the corrected loader renders Home output controls, Quick settings,
and Game Quality with a fixture catalog.

Omega now follows compatible developer releases for the managed mods.
The 4 Players Co-op 1.1.0 and Meritline 1.2.0 installers were verified
locally with co-op settings, the standalone core and achievement progress
unchanged. Verify both mods in gameplay. When Co-op supplies the active
ScriptHook core, Omega preserves that core and keeps the matching trainer
path. Standalone ScriptHook updates still apply Omega’s trainer fixes.

Kerosene Multiplayer 1.1.1 superseded 1.1.0, which previously appeared
current in Omega. The launcher now checks installed mods on startup
and periodically while idle. It installs known compatible versions and
verifies compatible Kerosene Multiplayer 1.x releases using GitHub’s
digest for the official Windows archive. An isolated update test fetched
1.1.1 using that metadata and preserved the disabled plugin and settings.
The local upgrade preserved co-op saves. Verify in-game co-op.

The VI-MP updater compared against Omega’s old v0.2.7 pin even though
upstream had released v0.2.8. The installer now pins the verified
v0.2.8 Windows archive using the matching GitHub asset digest. The
release notes list an older archive hash. The v0.2.8 source retains
Omega’s custom runtime configuration. Check a server join through Omega.

The Mods update card was hidden by the Runner NG stylesheet because it
lacked the marker used to show cards in that mode. The card now carries
that marker. Check the installed launcher’s Mods page and verify that
updates continue to use Omega’s pins. The updater now shows installed,
pinned and upstream versions together. Kerosene 0.11.1-alpha was pinned
using the author’s checksums. Check the new ViceHook with Kerosene MP
in a separate session before treating compatibility as verified.

The ScriptHook VI update logged an installer rejection when 4 Players
Co-op was present. The trainer updater now stages its own core in the
backup location used by the Co-op installer and preserves the active
Co-op core and a disabled trainer’s filename. The local pinned install
succeeded with the Co-op core hash unchanged and the trainer still
disabled. A later update stopped because the standby core no longer
matched a cached build. The updater now backs up that standby file
before replacing it. The Mods card offers the same install, reinstall,
enable, and remove controls as other mods. Removal archives the trainer
and keeps the shared runtime. The local update succeeded and preserved
the previous standby core, active co-op core, and disabled trainer.
A fixture test verified removal leaves the shared core alone. In-game
compatibility remains to be checked.

Four named launcher profiles now separate settings and save storage.
Verify launches from two named profiles and confirm the original settings
and saves are available in Profile 1.

The Kerosene multiplayer setup is retired in Omega Runner NG and replaced
with ReVIvedMP. The Mods card installs the official Windows launcher bundle
from a SHA-256-verified GitHub release, checks newer compatible tags, and
opens ReVIved's Host/Join UI. The launcher creates an isolated Larp adapter
in Omega storage; both Host and Join scripts route to Omega Runner NG with
Omega's graphics, DLSS preset, output resolution, bindings, cache and custom
mods. ReVIved's app data and multiplayer saves use separate folders under
`Omega\revived-mp\data`; legacy Kerosene files and saves are retained.
The runner build and actual host/join gameplay are not yet verified. Check
that the ReVIved UI auto-detects the adapter, both join and host open the
configured Omega runner, settings are carried across, and personal story
saves and old Kerosene save data remain unchanged.

V419's play log identifies the executable as `Omega\runner\omega.exe`.
The older Darner name was still present in the F1 footer and warm-up text,
and the executable lacked Windows product and file descriptions. Patch 112
sets its Windows identity. Check the tooltip after closing the old game
window and opening the new build.

| Issue | Evidence and what to check |
| --- | --- |
| NVIDIA shader heap and 0x887A0005 | The driver keeps compiled pipelines in a 512 MiB heap by default; with ray tracing the game fills it at about 2,100-2,700 pipelines and the device is lost with 0x887A0005, no page fault and empty breadcrumbs (Darner issues #4 and #100; 1-2 GiB fixed it on five PCs). The owner's driver had no profile on 6 December (`omega.exe nv-profile --status`: "in no profile, shader heap not set"), and the owner's preload library holds 8,288 pipelines. System now has an **NVIDIA shader heap** line (read with `nv-profile --status`, no administrator) and a **Raise to 2 GB** button that asks first in the launcher, then runs `omega.exe nv-profile --mb 2048` through a UAC prompt; `nv-profile --remove` as administrator undoes it. Compiled, not run yet. **To check:** after the next Update, System shows the line as a warning on the owner's PC, the button's dialog and UAC prompt appear, and the line turns OK afterwards. |
| Freezes leave no trace in the log | 6 December 14:34 (V403, RT off): frames stopped, the process lived (the 10 s reserve line at 14:34:57), Windows logged AppHangB1 when the owner closed the not-responding window at 14:35:04; no TDR, no device removal, no crash record. The stall report waited 15 s + 3 s. Patch 106 reports at 4 s + 1 s, adds an `at the stall:` line (device removed or not, the submitting thread's phase, submissions on the card, the trail) and writes `<playlog>-freeze-N.dmp` (thread stacks; after 90 s of frames, 2 a run, newest 4 kept; `DARNER_STALL_DUMP=0` off). A present returning 0x887A0005/6/7 writes the removal report at once. **To check:** on the next freeze, read those lines and open the dump with `darner-target
elease` symbols of the same build. |
| Cold shader cache after the runner release change | V317 (upstream v2026.12.04.01) found none of the v2026.12.02.02 translations: the first stationary RT bench (5 December, 15:50) logged `hits=0`, an 18.4-second stall and a median of 0.3 FPS, and wrote its translations beside the old ones in `darner\cache\shaders`. A full warm-up with the Series X profile started at 16:00 was cancelled for the move to `%LOCALAPPDATA%\Omega`; the launcher's warm-up started again at 16:40 (75,015 pipelines to build, about 9 a second). The F1 restart after the first warm-up passes `--res '1440'`, but the saved `DARNER_MENU_RES=1080` wins, and the next run used native 1920x1080. The update should prepare shaders before the first launch (the First-launch shader preparation item in AGENTS.md). Recheck the stationary bench against the V312 result (6 and 1 flash events) once the warm-up ends. |
| The runner F1 settings in the web launcher | At `30c74366`, the web launcher reads the classic settings file and can reset the runner's hardware RT at launch. The fix reads the runner's picked home and uses the old settings as the starting point if the F1 move is still pending. A temporary-file check covered default and moved homes, RT preservation and a locked settings file. Verify in the launcher with a live F1 frame-cap save and a hardware RT start after moving the runner home. |

## Local evidence

- The runner install is under `%LOCALAPPDATA%\victory\runner`. Build with `scripts\Build-OmegaRunner.ps1`. Runner changes are numbered patches under `scripts`.
- Play logs are under `%LOCALAPPDATA%\Omega\darner\logs` (`omega-play-*.log` from 6 December 2026, `darner-play-*.log` before). The launcher’s **Flicker capture** saves greyscale strips under its `flicker` subfolder. Each strip shows the base frame before, during and after an event. Thin or colour-only flicker can be missed.
- The launcher source is under `tools\omega-launcher`. The runner is the launcher's only runner from V277; `Build-Omega.ps1` builds and installs it. The classic NVIDIA runner remains reachable only through `play.ps1 -Runner classic`.
