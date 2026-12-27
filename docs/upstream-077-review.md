# upstream 0.7.7 review (17 December 2026)

**27 December follow-up.** The rankings below cover the retired patch
stack. The current source includes the shared water transmission shader
in both full-grid and tile passes, prebuilt compaction in `rt.rs`, reusable
slabs in `ownedslab.rs`, `StagedMemo` in `draw.rs`, the persistent storage
index and swapped mouse button detection. Presence alone does not establish
identical performance or solve the water artifacts. Check both grids at
the same shore and compare peak residency and missed compaction queries.

The [migration notes](upstream-090-port.md) retire the patch switches in
the table below. The current sampler setting is **Texture sharpness**
(`LARP_SECONDARY_MIP_BIAS`). Keep the original sharpness for comparisons.

Base at review was upstream v0.7.3 plus our patch stack. 0.7.7 is 50 commits on 0.7.6 (264 files,
+174k/-7k lines), almost all of it CPU/VRAM hot-path work in `host.rs`, `draw.rs`, `descriptor*`,
`rt.rs`, `ownedslab.rs`, `dstorage*`. Nothing here was built into the game, run or benchmarked
(only `cargo check -p larp-gpu` and the formats tests in a scratch checkout).

## Ported (self-contained, switch to turn off)

| Patch | Upstream | What | Off switch |
|---|---|---|---|
| 149 | #1099 | add the console's secondary sampler LOD bias to the primary one (sharper signs and some decals). Opt-in since 21 December, as upstream made it (#3849): it adds moire and grain to fine repeating textures | on only with `OMEGA_SECONDARY_MIP_BIAS=1` |
| 150 | #1020 | XMA quantisation-step extension: read up to the last 5 bits, count the final group once (rare audio glitches) | `OMEGA_XMA_QUANT_FIX=0` |
| 152 | #2830 | when Windows maps the game near the top of the address space, look for the HUD-scale and page-pool stub memory below the image as well as above it | `OMEGA_HIGH_ASLR_STUBS=0` |

## Also checked across 0.7.4 to 0.7.6 (not ported)

- DLSS SR release under Ray Reconstruction on small cards: we already have `OMEGA_SR_STANDBY_SQUEEZE`.
- Promoted-stage descriptor cache poisoning fix and descriptor slot fixes: about 1,000 changed lines in `draw.rs`/`descriptor*`, entangled.
- Alt+Enter exclusive-fullscreen recovery, View+Menu overlay chord, camera-hook crash log: small but sit in `host.rs`/`gameinput.rs`; low value for us.
- Settings.ini persist retry, launcher features, HDR sliders, Perf Alerts, Frame Warp, rain fix toggle: launcher/UI or off by default.

## Ranked, not ported

| Rank | Change | Why not now | Risk |
|---|---|---|---|
| 1 | Water transmission replacement (#2585, `water_transmission.hlsli`, tiled local lights shader `6f225b64…`) | new 2692-line shader plus a new compute path the host must dispatch; clean open-water transmission is the reflection-quality item to want, but needs the 0.7.4+ host code | high |
| 2 | RT: wait-free BLAS compaction, RT memory ledger, 4 MiB RT slabs, stale RT table retirement (#2892) | depends on 0.7.4-0.7.7 `rt.rs`/`host.rs`/`ownedslab.rs` rewrites; helps VRAM spill (-338 MB RT, -917 MB card in their gate) | high |
| 3 | 4 MiB reusable copy slabs, sparse/pager changes, DXCache warm-map (we have 110/111 from 0.7.6) | large `host.rs`/`cardmem` overlap with our 93/102 | high |
| 4 | CPU waves 1-3 (StagedMemo, descriptor batching, async close, DS persistent store, AVX2 audio) | we are GPU-bound; 0.7.6 conclusion unchanged | high, little gain |
| 5 | Per-stick sensitivity and curves (#2812), swapped mouse buttons (#1994) | controls thread owns `gameinput` | medium |
| 6 | Photo Mode PNG export (#1756) | feature, not FPS/quality | medium |
| 7 | Pixel discard dedup (#2512), per-stage root overflow (#2810) | translator output changes, forces a shader cache rebuild | medium |
| - | Lighting / Phase 11 split opt-in (#2751) | the splits do not exist in our v0.7.3 base, nothing to mitigate | none |
| - | Native 1440p crash (#2451), Wave32/AMD glass/join-edges | not our configuration (NVIDIA, 1080p/4K upscaled) | none |

A real pin move to 0.7.7 stays out of scope: the 0.7.6 trial already needed ~50 conflict hunks.
