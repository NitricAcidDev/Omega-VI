# Runner NG on upstream 0.9.1 (23 December 2026)

Runner NG's base moved from upstream v0.9.0 to v0.9.1 (`b97d1a94`, licence still
GPL-3.0). The whole release was merged into `runner/source`, with Omega's changes
kept. The upstream's own list is in `runner/source/CHANGELOG.md`. All test suites
pass. FPS and picture figures there are upstream's, not measured here.

## New for players

- **Raw reflections**: sharper, fuller reflections, mostly on night water.
  Needs Ray Reconstruction and an NVIDIA RTX card. Costs some FPS and video
  memory. Restart after changing it. The runner's own default stays off; a new
  installation on an RTX card starts with Raw reflections on because the
  launcher writes that choice.
- **Steadier sound** (off): for audio dropouts.
- **PS5 Pro preset**: the upstream's upgraded reflections, volumetrics, streaming
  and texture limits.
- **GPU crash details**: after a graphics failure the launcher turns on light GPU
  diagnostics until three clean exits.
- Faster texture loading while driving, road headlight ring and shadow tile
  fixes, two story-mission crash guards, better Ray Reconstruction on water.

## Shader cache

Keep it. The upstream reported no changed translations on NVIDIA, so
`shaderCacheRevision` stayed 3 at that port. The current revision is 4.

## Still to check in the game

1. A start with the existing cache.
2. Night water and wet roads, with Raw reflections off and on.
3. FPS downtown and on the highway against 0.9.0.
4. Controls on foot and in cars, F1, F3 and the JF controls.
