# Recommended settings, Omega Runner NG (16 December 2026)

For the owner's PC: Ryzen 5 9600X, RTX 5060 Ti 16 GB (PCIe 5.0 x8), 32 GB DDR5.
Goal: the console picture (hardware ray tracing on, Ray Reconstruction on, no
visual cuts) at the best frame rate that allows. Written from existing notes only:
[performance.md](performance.md), [fps-revamp-analysis-2026-12-15.md](fps-revamp-analysis-2026-12-15.md),
[debug-settings-map.md](debug-settings-map.md), the launcher catalog
(`tools/omega-launcher/ui/catalog.js`) and upstream 0.7.3's settings table
(`crates/larp-game/src/settings.rs`). **No game, benchmark or build was run for
this page.** Anything that would need a measurement is under "Proposed tests".

## Short answer

- **Parity at 4K DLSS Quality runs at about 18–19 base FPS on this card. That
  is measured** (18.0–18.8, 15 December, RR on, Neural Rendering off).
  No setting that keeps the picture identical moves that far; the picture-neutral
  levers add about 0.5–1 FPS together (estimated).
- **Ray Reconstruction is the cost.** It takes 11.4–13.1 ms of the ~51 ms frame
  at 4K, against 3.0 ms for plain DLSS Super Resolution (measured). RR's cost
  follows the *output* size (6.2 ms at 1080p, 11.5 ms at 4K).
- So the real choice is the output size, not a hidden setting. Parity profiles,
  best first for frame rate:

| Profile | Render → output | Parity | Base FPS | How sure |
| --- | --- | --- | ---: | --- |
| **1080p DLAA** | 1920×1080 → 1920×1080 | full | 28–29 | measured (28.0 baseline, 29.1 on 15 Dec) |
| **1440p Quality** | 960p → 2560×1440 | full (DLSS Quality) | about 30 (range 27–33) | estimated from the two measured sizes; scene dependent |
| **4K Quality** (the official bench) | 1440p → 3840×2160 | full | 18–19 | measured |
| 4K Performance (not parity: lower render size) | 1080p → 3840×2160 | minor cut | about 25 | estimated |

The 1440p row and the 4K Performance row are interpolations, not runs (see
"How the estimates were made").

## The profile at 4K Quality (the official bench setting)

Everything not listed stays `default`. "FPS" is the change against the profile
above it; **M** = measured, **E** = estimated from measured numbers, **?** = no
data.

| Setting (F1 / settings.ini key) | Recommended | Picture | FPS effect |
| --- | --- | --- | --- |
| Console (Series X), Resolution 4K | Series X, 3840×2160 | the reference | (baseline 18.0–18.8 M) |
| Upscaler (`upscaler`) | DLSS | none | the only way to get RR |
| Upscaler mode (`upscaler_mode`) | **Quality** (1440p render) | none against the bench; the console look | baseline |
| Ray tracing | Hardware (always, unless `LARP_RT=off`) | the parity item | off would add a lot, but breaks parity |
| Ray Reconstruction (`ray_reconstruction`) | **On** | the parity item (cleaner RT reflections and shadows) | costs about 8.5 ms (23 % of the frame) over SR: 18 → about 23 FPS if off (E; see note 1) |
| Neural Rendering (`neural_rendering`) | **Off** | adds a DLSS 5 look the console does not have | costs FPS and VRAM: 15.3 GB used with it on at 4K (M), at the card's edge |
| Neural Rendering resolution | 100 % (irrelevant while off) | none | n/a |
| Frame generation | **Off** | frames are generated, input stays at 18 | would show about 2× at an input rate of 18: poor feel (E, not measured) |
| NVIDIA Reflex (`reflex`) | **On** (default) for feel; **Off** for the last ~1.5 ms | none | off: about +0.5 FPS here, more input lag (M for the 1.5 ms; the FPS is E; see note 2) |
| Frame-rate cap (`frame_rate`) | 60 (as now) | none | none at 18; leave it |
| Window mode, Sync interval, VSync | default (borderless, no VSync) | none | none |
| Upscaler sharpening, sharpener | default (RCAS) | minor if changed | RCAS costs 0.27–0.33 ms (M); off saves under 0.3 ms (E) and softens: leave |
| DLSS model | default (K for Super Resolution, F for RR) | model change is visible | ?: `LARP_DLSS_PRESET`, `LARP_RR_PRESET` are test items |
| HDR10 | on only if Windows HDR is on and you like it | different look, not a cut | no cost found in the notes (?) |
| First person, FOV | default | none | none |
| Texture detail (`texture_detail`) | **Full / default** | visible if lowered (blurrier close up) | VRAM only: 12.2–13.7 GB used with NR off (M), no spill. Lower only if VRAM nears 15 GB |
| Draw distance scale, crowd density, traffic density | default (100 %) | visible pop-in or empty streets | none: they cut CPU draws and the CPU is not the limit (CPU prep 4–8 ms, GPU 93–99 % busy, M) |
| Vignette, dark edges, aim vignette, heat haze, depth of field | default (on) | each one is visible | the vignette is "a little slower" per the settings text, under 0.5 ms (E); not worth the cut |
| Motion blur, limit, scale, gamma, TAA | default | visible | small; the title's own look, leave |
| Game quality tab: shadows, GI, reflections, water, volumetrics, trees, hair, decals, etc. | **all default** | any step down is visible | ?: not measured; the notes say none of the title's passes costs more than ~1.8 ms alone, so each step gains well under 1 ms (E) |
| `rt_lod_light_shadows`, `shadow_long_shadows` | on (as in the owner's file) | on is the fuller picture | ? |
| Async compute, transfer queues (title's) | default | none | ?: the compute queue ran 0.00 ms in every run (M), so nothing to gain |
| Mods | off for any measurement | none | n/a |

**Notes**

1. The 28.0 FPS RR-off run in the fps-revamp analysis is a different scene
   (27–33 ms card time). The like-for-like figure is the 8.5 ms RR-over-SR
   difference, which is the "about 23 FPS" above (52 → 44 ms).
2. Reflex-on makes the title start recording 28 ms after a present, and the card
   waits 1–3.6 ms for work not yet sent. The Reflex-off run never made RR, so
   its 23.1 FPS is not a Reflex-only result. 1.5 ms of 51 ms is about +0.5 FPS.

## Fallback profile: 2560×1440 output (960p render, DLSS Quality)

Parity kept. In the launcher this is the **960p → 1440p** preset ("Balanced").

| Setting | Recommended | Picture | FPS effect |
| --- | --- | --- | --- |
| Output / mode | 2560×1440, DLSS Quality | none | about 30 base FPS (E, 27–33) |
| Ray tracing, Ray Reconstruction | Hardware, **On** | parity | RR about 7–8 ms at this size (E) |
| Neural Rendering | Off | | would cost more than at 1080p, less than at 4K |
| Reflex | On | none | about 1.5 ms |
| Frame generation | optional **2×** only if the base is ≥ 40 | minor artefacts, higher latency | up to 2× shown (E, not measured here) |
| Everything else | as the 4K profile | | |

This is the best parity profile for this card if 30 matters more than 4K output.

## Fallback profile: 1920×1080 output

| Setting | Recommended | Picture | FPS effect |
| --- | --- | --- | --- |
| **Parity**: 1080p DLAA (the **1080p native** preset) | Series X, 1080p, DLAA | the sharpest, parity | 28–29 base (M); the 30 lock needs about −2.4 ms |
| 1080p DLSS Quality (the **720p → 1080p** preset, Series X) | 720p render | minor cut against DLAA (softer, but DLSS Quality at 1080p is still cleaner than the console's TAAU) | about 38–42 (E, wide) |
| Ray tracing, Ray Reconstruction | Hardware, **On** | parity | RR 6.2 ms at 1080p (M) |
| Everything else | as the 4K profile | | |

Use DLAA if 28–29 is acceptable; use Quality only to get a stable 30 and
headroom.

## Which items break parity

Anything on this list is a change to the picture. Leave them out of the parity
profiles:

- Ray tracing **off** (`LARP_RT=off`) or the Ray tracing row set to Off.
- Ray Reconstruction **off**: the only large lever left (about +5 FPS at 4K, E).
  It is also arguably *closer* to the literal console picture (the console has
  no RR; the title's own denoisers then run alone), so it is the owner's call.
- Any DLSS mode below Quality at the chosen output (Performance, Ultra
  performance), or Balanced.
- Any Game quality step below `default`, any texture detail below Full, any
  draw distance, crowd or traffic scale below 100 %, "Small object cull size"
  above default.
- Vignette, dark edges, aim vignette, heat haze, depth of field, motion blur
  off or changed.
- Neural Rendering **on** (adds a look; not parity).
- Frame generation on, if "parity" means the base frames only.
- Changing `manual_mip_bias`, DLSS or RR model presets, or sharpening strength
  (visible, and not measured).

## Free: no picture change, no or tiny FPS

Leave or set as follows; none changes the picture:

- Stats panel (F3), FPS line, advisor (F2): on while testing; **off** for play
  (the panel costs a little; `OMEGA_PANEL_COST=1` measures it).
- `OMEGA_PROFILE` (Profiling): **off** (costs a little FPS; one 10 December bench
  put it at about 6 % on the old runner).
- Audio tracing: **off**.
- CPU limit, RAM limit: **off** (both can only hurt).
- Mods off; ReVIvedMP layer, Discord presence (`OMEGA_DISCORD=0` if you want
  nothing in the background), play time counting: negligible.
- Shader cache on a fast drive (the cache folder); a warm cache matters more
  than any setting: a cold cache stalls the start for hours (see the larp
  shader cache note).
- Patches 92 and 93 (scoped barriers, batched detile, standby SR squeeze, finer
  early submission) are already on by default. **Unproven**: no matched run has
  shown a gain. Their off switches are `OMEGA_SCOPED_BARRIERS=0`,
  `OMEGA_BATCH_DETILE=0`, `OMEGA_SR_STANDBY_SQUEEZE=0` and `OMEGA_SEND_FINE=0`.
  Do not add to this list; do not touch them until the A/B below.

## Launcher rows that do not apply to NG

The launcher catalog's **Lighting**, **Memory**, **Advanced (for tests)** pages and
the legacy picture rows (Profile, Light estimate, World detail, Texture LOD bias,
OMEGA_SHARPEN, OMEGA_THIN and so on) are read by the legacy Darner runner; none
of their keys appears in the NG patches (`runner/patches/*.patch`). Leave them
alone for NG. The NG picture lives in the F1 menu and `settings.ini`, which the
launcher shares.

## How the estimates were made

- 4K Quality at parity: measured, 18.0–18.8 FPS, card time 48–53 ms, DLSS pass
  11.4–13.1 ms.
- 1080p native: measured, 29.1 FPS, card time 31–32 ms, DLSS pass 6.1–6.2 ms.
- Title's own work, linear in render pixels, fitted to those two rows:
  about 5.8 ms fixed plus 9.3 ms per megapixel rendered. RR cost interpolated
  by output pixels (6.2 ms at 1080p, 11.5 ms at 4K).
- 1440p output at 960p render: about 21 ms of title work + 7–8 ms RR + about
  3.5 ms card idle ≈ 32 ms ≈ 30 FPS.
- 4K Performance (1080p render): about 31.5 ms (the 1080p native frame) − 6.2 +
  11.5 = about 37 ms, plus the 4K post passes ≈ 25 FPS.
- 1080p Quality: about 14 ms + 6.2 + 3.5 ≈ 24 ms ≈ 41 FPS.

These ignore scene differences (the owner's runs used walks that did not repeat
closely, as performance.md says), so quote them as ranges and not as results.

## Proposed tests (not run; waiting for NitricAcidDev's go)

Each is a short unattended run with the stats panel and `LARP_CARD_TIMES=1`,
same save and pad script as the 15 December baseline, NR off.

1. **1440p Quality (960p → 2560×1440), RR on.** Replaces the estimated 30 FPS
   with a measured number. 3 runs of 4 minutes.
2. **4K Performance (1080p → 4K), RR on.** Splits the 4K frame into render size
   and output size (the "run 3" the FPS revamp analysis already asks for).
3. **4K Quality, Reflex on vs off, RR on in both.** A real Reflex number
   (the earlier run lost RR).
4. **4K Quality, RR model presets** (`LARP_RR_PRESET` F vs others, including M/L
   if the build offers them), compared by eye and card time. A cheaper preset
   may remove part of the 8.5 ms with no change in the picture.
5. **Patch 92/93 A/B**: all on (default) against the four off switches above.
6. **Frame generation 2× at 1440p**: latency and artefacts, only worth doing if
   test 1 shows a base of 30 or more.
7. **Texture detail 1 level down at 4K with NR on**, only if Neural Rendering
   is wanted later (VRAM is 15.3 GB there).

## Presets in the launcher

What exists now: **Resolution preset** (13 entries, e.g. 1440p → 4K, 960p →
1440p, 1080p native) and `RecommendedPicture` in `Web/Backend.cs`, which picks
a preset from the monitor and VRAM. It sets only console, resolution and
DLSS mode.

What would be needed for a full "Parity" or "Performance" profile in NG:
a `Profile` row (or two buttons) that writes a fixed set of `settings.ini`
lines (`upscaler`, `upscaler_mode`, `ray_reconstruction`, `neural_rendering`,
`frame_generation`, `reflex`, plus the resolution preset), leaves the Game quality
tab untouched, and shows **Custom** when the file differs. About 60–80 lines in
`Backend.cs` (next to `ApplyPreset`) and one catalog row. Not built here: it is
not a trivial change and the numbers above still carry estimates; build it after
tests 1–3.
