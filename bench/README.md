# A/B tests

Any agent can compare two or more ways of running the game on one fixed scene without the owner
judging each try. A JSON file names a VIrage track or a [Sandbox test scene](#test-scenes).
One command runs every variant, and the scorer turns the result into a short table. It also writes one
picture per shot, so you open only the pictures that settle the question.

```powershell
.\bench\Run-AbTest.ps1 bench\tests\water-night.json            # all variants, then the table
.\bench\Run-AbTest.ps1 bench\tests\water-night.json -Variants raw-on,calm
.\bench\Score-AbTest.ps1 -Folder <result folder>               # the table again, reading only
```

## Your own spots

Install Kerosene on the Mods page, then turn on **Benchmark → My spots → Add Bench spots to Kerosene**.
In a mode with Kerosene enabled, aim the camera (free camera and noclip work) and press
**Ctrl+Shift+B**. You can rebind it in Kerosene's hotkey settings. **Addons → Bench spots**
also lets you name the next spot, choose sunny, overcast or fog, save and copy again.

Saving copies the camera, angles, game hour, weather and player position to the clipboard.
`%LOCALAPPDATA%\Omega\benchmarks\spots\<name>\` holds the same `spot.txt`, a VIrage track
and an A/B test. In **My spots**, choose **Start benchmark** to fly the track with the
settings selected above. It holds for 12 seconds and slides right for 20 seconds.
An agent can compare raw reflections off and on with

```powershell
.\bench\Run-AbTest.ps1 "$env:LOCALAPPDATA\Omega\benchmarks\spots\<name>\<name>.json"
```

## Rules

- **Never while the owner plays.** The script refuses while `omega.exe`, `darner.exe`, `sixmoon.exe` or
  `larp.exe` runs, or while any `<locks>\*.lock` exists. It holds `<locks>\bench-ab.lock` while it runs.
  Only one test runs at a time.
- Each start gets fresh data and its own copy of the owner's graphics file with the test's changes.
  A prop scene also gets a throwaway copy of the Sandbox.
- Each start closes by itself after the route. The launcher closes after the last one. The script
  stops the launcher after a timeout worked out from the test (`-Minutes` to set it).
- VIrage's timed runs are capture-free. With shots in the test, each start gets one more measured run in which
  the frames are saved, and the scorer leaves that run out of the FPS.
- Results go to `%LOCALAPPDATA%\Omega\benchmarks\ab-<time>-<name>\`, outside the repository: they show
  the title. Put summary numbers in `docs/performance.md` or `docs/current-issues.md`, never pictures.

## A test file

```json
{
  "name": "water-night",
  "about": "What the test shows and why.",
  "track": "water-night.toml",
  "routeSeconds": 32,
  "runs": 2,
  "starts": 1,
  "warmUp": true,
  "settings": { "frame_generation": "off" },
  "env": {},
  "variants": [
    { "name": "raw-off", "settings": { "raw_reflections": "off" } },
    { "name": "calm", "settings": { "raw_reflections": "on" }, "env": { "OMEGA_WATER_CALM": "1" } },
    { "name": "new-build", "runner": "<folder of a built runner>" }
  ],
  "shots": [ { "name": "still", "at": 6, "count": 16 } ],
  "score": { "region": [0.0, 0.5, 1.0, 1.0] }
}
```

| Field | Meaning |
|---|---|
| `track` | A VIrage track beside the test, or `virage:<path>` for one of VIrage's own (`virage:tracks/zones/fast-drive.toml`). |
| `scene` | A prop scene from `runner/test-scenes`. The plugin moves the camera and the launcher ignores `track`. |
| `routeSeconds` | Seconds from scene readiness to closing the game (2 to 3600, default 32). For VIrage this only sets the script's timeout. |
| `runs` | Timed runs per VIrage start (0 to 10, 0 only with shots). `warmUp` adds VIrage's untimed prewarm. A scene always has one pass per start. |
| `starts` | Game starts per variant. The order of the variants reverses each round, so the second start of each is in the other order. |
| `settings` | F1 settings by their `settings.ini` names and choices (`runner/source/crates/larp-game/src/settings.rs`), for every variant; a variant's own win. A wrong name or choice stops the test before anything starts. |
| `env` | Variables for the runner. Every `playtest::Trial` switch has one (`OMEGA_WATER_CALM`, `OMEGA_COPY_WAITS` ...). An empty value removes the variable. |
| `runner` | A runner folder (or its exe) other than the installed one: how to compare two builds. |
| `shots` | Bursts of 3 to 48 frames, `at` seconds from scene readiness or from the end of VIrage's warm-up on a one-pass track. |
| `score.region` | The part of the picture the scores read: left, top, right, bottom as fractions. |

Frame generation must stay off in a test with shots: frames are read where the title's own frame is
presented. The burst is saved by the runner (`larp-gpu/src/capture/shots.rs`, `OMEGA_SHOTS_FILE`).
A runner without that file, as in v4.1.0, saves none: such a test then gives FPS only.

## The numbers

| Row | From | Better |
|---|---|---|
| `avg_fps`, `low_1pct_avg_fps`, `p99_ms`, `hitches_50ms` | VIrage, timed runs averaged | higher FPS, lower ms and hitches |
| `avg_fps`, `avg_ms`, `samples` | Scene play log, averages of the runner's base FPS and ms per frame, plus the report count | higher FPS, lower ms |
| `vram_peak_mb`, `process_ram_peak_mb`, `commit_mb_by_run` | VIrage | lower; growth from run to run is a leak |
| `<shot>_flash` | x1000: RMS of each frame against the mean of the frames before and after, over the region | lower is steadier |
| `<shot>_spikes` | per mille of the region's pixels brighter than both neighbours by 0.15: single-frame flashes | lower |
| `<shot>_sharp` | x1000: mean brightness step between neighbouring pixels | higher is sharper; a blur lowers flash too, so read both |
| `<shot>_gaps` | frames the presenter skipped in the burst | 0, else the burst is not consecutive |

A moving shot always flashes some (the picture moves between frames). Compare variants with each
other, never with zero. VIrage's FPS varies about 15 % between starts: trust a difference only when
`starts` is 2 or more and both rounds agree. `city-drive.json` as written is an A/A test: its spread is
the noise to beat.

## Places and the map

`bench/places.json` lists places with coordinates (x east, y north, z up, in metres; yaw 0 looks north
and 90 west) and what each is good for. To see the whole map, run the survey once and lay it out:

```powershell
.\bench\Run-AbTest.ps1 bench\tests\map-survey.json
.\bench\Build-Map.ps1                     # map.png and map.json beside the survey's results
```

`map.png` is one tile per 1250 m cell, north up, each labelled with its centre. Pick a spot there,
then write a track for it:

```powershell
.\bench\New-AbTrack.ps1 -Kind Shot -Out bench\tests\my-test.toml -At x,y,z -Yaw 0 -Pitch -8 -Hour 22
```

A shot track holds the camera still for `-Still` seconds, then slides sideways at `-Speed` m/s for
`-Slide` seconds, looking the same way. With `-Turn` it turns that many
degrees over those seconds instead (left is positive). `-Kind Glide` travels the corners in `-Path`
(`x,y,x,y...`) at `-Speed`, looking one way: see `water-river`. Add the place to `places.json` once a test proves it.

## Tests here

| Test | For | Variants |
|---|---|---|
| `water-night` | lamps flashing in water with Raw reflections | Raw off (reference), Raw on, Raw on with water_calm |
| `water-balcony` | At 22:00, hold low over open water for 12 s, then pan from downtown towers to marina lights for 20 s | Raw off, Raw on without filters, calm alone, calm with steady |
| `water-river` | At 22:00, cross 78 m west and 52 m north toward the lit marina in 26 s, looking just south of west | Raw off, Raw on without filters, calm alone, calm with steady |
| `trees-night` | tree, leaf and shadow flicker under lamps | Raw off, Raw on |
| `city-drive` | FPS and texture loading downtown, noon and night | A/A until given a change |
| `scene-glass`, `scene-foliage` | glass; leaves in the wind (test scenes, below) | Raw off, Raw on |
| `scene-wet-floor`, `scene-chrome` | sparkle on wet ground; sharp reflections that must stay so | Raw without `reflection_dots`, with it, with `raw_game_filter` too |
| `scene-lights`, `scene-fine-lines` | thin lights at night; wire by day, as a check that nothing changes | `rr_light_lines` off, on |
| `scene-shadows` | sun shadows of leaves, wire and a moving ball | Low, Low traced at Medium |
| `shadows-indoors` | sun shadows in a house by day | Low, Low with `sun_rooms_whole` |
| `heap-long` | memory growth over a long session (the title heap crash) | one; add a fix as a second |
| `map-survey` | the map picture | one |

Both water comparisons need a runner with `water_steady` for the last variant.

`water-night` and `trees-night` start at provisional places taken from VIrage's zones; move them once
the map shows a better spot.

On the launcher's My spots card a spot can be renamed. A launcher inside a checkout also has **Add to
repo**, which copies its three files to `bench/custom/<id>/`, ready to commit.

## Custom scenes

The Benchmark page's **Scene** list ends with the folders of [`custom`](custom/README.md), shipped with
the launcher, and the spots saved on this PC.

## Test scenes

Prop scenes do not work inside VIrage benchmarks. Its direct boot runs no game script, so ViceHook
never gets a script tick. Install Kerosene for ViceHook (Kerosene can stay off) and use a runner
with `test-scenes`. The launcher starts a normal Sandbox copy. The plugin controls the camera,
props, hour, weather and wind in both modes (`OMEGA_TEST_SCENE_BENCH=0`).

With the game closed and the PC free, open Glass for inspection or run the comparison.

```powershell
& '.\target\omega-launcher\Omega Launcher.exe' --test-scene glass --out "$env:TEMP\omega-glass"
.\bench\Run-AbTest.ps1 bench\tests\scene-glass.json
```

Leave the game in front. Both commands use temporary default key bindings and press Enter at the
Player picker. They start the runner directly so the launcher's CPU and RAM limits do not apply.
The first leaves the game open until you close it. Check `scene.txt` in the output folder for `state = ready`, prop
sizes and missing models. Without `--out`, look under `%LOCALAPPDATA%\Omega\benchmarks\scene-<time>`.
The Benchmark page also has **Test scenes** for manual use.

In an A/B test, `"scene": "glass"` starts one pass per variant per round. The first `ready`
starts both the shot clock and `routeSeconds`. The game closes at the end. Use `starts` to repeat.
**Scene FPS is rougher than VIrage's.** The launcher averages roughly one report per second from
`game-stderr.log` during the pass, including capture costs. `scene-metrics.json` has the averages.
There are no per-frame percentiles. A new scene needs a [scene file](../runner/test-scenes/README.md)
and a test like `scene-glass.json`. It needs no camera track.

## Pieces

- `Run-AbTest.ps1`: checks, lock, timeout, then the launcher and the scorer.
- The launcher's `--ab-test <test.json> [--variants a,b] [--out <folder>]`
  (`tools/omega-launcher/Web/Backend.AbTest.cs`) runs each variant, writes `ab.json` in the result
  and `benchmarks\ab-last.json`, and closes.
- `Score-AbTest.ps1`: the table, `score.json` and `compare-<shot>.png`. Reads only.
- `New-AbTrack.ps1`, `Build-Map.ps1`: tracks and the map.
