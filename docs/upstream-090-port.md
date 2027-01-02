# Runner NG on upstream 0.9.0 (22 December 2026)

This page records the 22 December move. The current base is 0.9.1, edited in
`runner/source` ([0.9.1 notes](upstream-091-port.md)). There are no patch files.

Runner NG's base moved from upstream v0.7.3 to v0.9.0 (`e71f45ab`, 642 commits,
licence still GPL-3.0). Back-porting single fixes stopped making sense: the
memory, submission and ray tracing work of 0.7.4 to 0.9.0 builds on itself.
All test suites pass. Until the owner has played it, FPS and picture claims
below are upstream's, not measured here.

## The patch set

The 168 patches for 0.7.3 became seven, one per topic, made from the merged
source. Each file of the upstream is changed by one patch only, so they do not
depend on each other's order. Numbers start at 300: a number below that in an
older note means the 0.7.3 set, which is in the Git history before this change.

| Patch | What it holds |
| --- | --- |
| 300 start menu and panels | Start screen, F1 menu, F3 stats, notices, sounds |
| 310 controls and prompts | Default keys, contextual actions, prompt pictures, Meritline key |
| 320 settings | Omega's options and defaults, saving while a file is busy |
| 330 start with the known pipelines | Earlier 210 and 211: Warm-up makes the game's own pipelines, the start waits for the needed ones only |
| 340 graphics defaults and window | GPU defaults, VSync option, window name and icon, frame generation limits |
| 350 saves, photos, presence, first person | Photo Studio, Discord, play time, first-person camera, Sandbox saves |
| 360 runner program | Mods, launch options, Sandbox achievements, reflection tuning |

On 22 December the base was downloaded from the upstream's own server. The
current tree keeps the source in `runner/source` and GitHub builds from that
tree ([release](release.md)).

A new fix then went in a patch of its own with the next free number (361 on).
A new fix now is an edit under `runner/source`.

## Dropped, because the upstream now has it

| Earlier patch | Now |
| --- | --- |
| 101 Reflex queue ahead | Upstream reworked Reflex: it skips the sleep while the processor is the limit |
| 102 copy queue gaps, 103's list priority | Upstream reworked copy batches and list priority |
| 110 driver cache warm-up, 111 archive read retry | Upstream (`OMEGA_READ_PRESSURE_RETRY` is gone) |
| 140 pixel wave skip | Off by default and never measured. It changed the shader translator (see below) |
| 149 extra mip bias | The option **Texture sharpness** |
| 150, 152, 172 to 174, 202 to 206 | Upstream has the same change |
| 92's standby memory switch | Upstream frees the idle model under memory pressure |

Their switches do nothing now and their launcher rows are gone.

## Shader cache

Omega no longer changes the shader translator. The upstream ships a checked
table of what each shader translates to, and the cache uses it for names. An
update that leaves a shader's result alone keeps it cached, where before every
change to the translator meant translating all of them again. This only works
while `crates/larp-shader` stays as the upstream has it, so do not patch it
without a strong reason. This update itself needs one Warm-up
(`shaderCacheRevision` 3).

## New for players

All of these are in F1 and in the launcher.

- **Full-detail reflections** (on, the upstream has it off): traces reflections
  at full size at every level of global illumination. Costs some FPS. Before,
  this needed Ultra.
- **Texture sharpness**: Soft by default. Sharp is the upstream default, but
  that bias made dot patterns on car grilles at native 1080p.
- **Anisotropic filtering** (16x) and **Rain fix** (on).
- **Smooth frame pacing** (on): evens out short and long frames when the
  processor is the limit. It rests while frame generation runs.
- More Neural Rendering, HDR and stick options, a 120 FPS cap, NIS sharpening.
- **Perf Alerts**: off by default in Omega. Its dismiss key is F11, which is
  also the window switch.
- View + Menu on a controller opens F1.

Without a setting: water gives Ray Reconstruction its own surface
(`LARP_RR_WATER=0` turns it off), night glass and windows no longer flicker,
ray tracing memory is compacted, texture streaming waits per texture, and
unpacked zlib data is no longer written to disk during play.

The horn key now also works in scripted vehicle cameras. All other default
controls are as in [default controls](default-controls.md); its tests pass.

## Reflections, reviewed on 22 December

Read in the code, not yet seen in the game. What makes the upstream's
reflections better, all of it in Omega too:

- Reflections on the full grid instead of the half grid, without Ultra's denser
  light probes.
- Ultra's three range values, which the game ships as zero, are repaired.
- The two reflection tile lists stay separate after Ultra, so reflections no
  longer break into squares when the level is lowered.
- Light probe buffers are sized for the current level.
- Ray Reconstruction decodes specular colour the way the game does, and gets
  the water's own surface and depth.

Omega's defaults (Medium global illumination, two screen-space samples) equal
the Series X profile, so they do not lower this. Two things still can: the
Omega FPS preset turns Ray Reconstruction off, which leaves moving reflections
grainy, and the reflection tuning (`OMEGA_RT_DENOISE`, off by default) changes
the game's own filter and has not been tried together with the full grid.

## Not used from the upstream

Its launcher, its F9 and F10 panels (Omega's F1 and F3 stay, the options reach
them), and its panel position, size and opacity options. `panel_key` is read
but the F3 key comes from `StatsOverlay` in bindings.ini.

## Still to check in the game

1. Start with a cold and a warm cache, and the wait at the start menu.
2. FPS and frame times against v1.7.0: same save, route and settings.
3. Mirrors, glossy cars and night water, with Ray Reconstruction on and off,
   then with Full-detail reflections.
4. Controls on foot, in cars and aircraft, in menus, the wheel and the phone.
5. F1 with mouse, keyboard and controller, F3, first person, Photo Studio.
6. The mods, Kerosene first, and one multiplayer mode.
