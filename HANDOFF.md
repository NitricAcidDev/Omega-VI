# Omega VI agent handoff

Release state, building, logs and benches. The rules and what to read are in
[AGENTS.md](AGENTS.md); where code lives is in [the code map](docs/code-map.md).
Older handoffs, written for the patch-file layout, are in Git history: `git show 292a48b3:HANDOFF.md`.

`<repo>` is the shared checkout and `<locks>` the shared coordination folder (see AGENTS.md).

## 1. State on 2 January 2027

Fetch and read `git log` for anything newer.

| What | State |
| --- | --- |
| Public Stable | [v4.2.0](https://github.com/NitricAcidDev/Omega-VI/releases/tag/v4.2.0) (1 January): the played runner of V1388 with Main's launcher; built by the Draft release workflow (build `0b532f9a529b8014`). Tag at `0030859f`. `VersionPrefix` is 4.2.0. Main is ahead of that tag. |
| Nightly | One release, moved to the newest commit on Main; GitHub builds the runner from `runner/source`. |
| Release notices | Publishing a Stable posts its notes to Fluxer (`fluxer-releases.yml`, secret `FLUXER_RELEASES_WEBHOOK`). |
| AMD | Experimental, never tested on an AMD card. NVIDIA-only options are still shown there. |
| Runner | One runner, Omega Runner NG, source in `runner/source` (Vodka 0.9.1, `b97d1a94`). `patchSets` is empty. `shaderCacheRevision` is 4. Install `%LOCALAPPDATA%\Omega\Omega-RunnerNG`. |

Keep v1.7.0 and v3.0.0 published: v2.1.0 and v3.0.1 link to their source.

### Next

1. Play-check the open items in [current issues](docs/current-issues.md), including picture, sound, and launcher work that v4.2.0 shipped without a recorded in-game result. Collect logs from AMD testers.
2. The runner slot holds `licenses/OVERLAY-FONTS-OFL.txt`. The published ZIP still uses the older exact file list: `Pack-OmegaRelease.ps1` combines that notice into `LICENSE`, and `RunnerPackage.CoreFiles` still names the six older files.
3. FPS: the goal is 40 base FPS. Measurements and ranked ideas for FPS,
   picture and quality of life: [the 40 FPS handoff](docs/HANDOFF-fps40.md).
4. Open picture issues (TV glass, elevator panels, dusk sun glare on water) and the rest in
   [current issues](docs/current-issues.md).

The owner clarified that the removed Owned content section was removed because it did not
work, and requested the upstream implementation. The launcher lets players declare the
editions they own; this does not verify purchases. A new install turns DLC 1
and DLC 2 on; a saved off value stays off. The Game tab shows each pack's display name from the DLC files it finds, or
from a local `dlc-names.txt`, and falls back to DLC 1 and DLC 2 when that
name cannot be read. Pack display names are not stored in the launcher.

## 2 and 3. Rules, locks and coordination

In [AGENTS.md](AGENTS.md). Leave untracked files you did not make alone.

## 4. Building

- Runner: `.\scripts\Build-OmegaRunnerNG.ps1 -ShowPlan`, then `-IfChanged` to build and
  install. It installs a slot in `%LOCALAPPDATA%\Omega\Omega-RunnerNG`; `current.txt` names
  the selected one. A build that differs from the published runner is marked so that a
  launcher update does not replace it.
- `runner/local.json` can point the build at a source tree elsewhere. Keep it `{}`.
- After changing the manifest, builder or renamed settings, run
  `scripts\tests\Test-RunnerBuild.ps1`.
- Raise `shaderCacheRevision` in `runner/manifest.json` for a change that invalidates shader
  caches. Do not patch `crates/larp-shader` without a strong reason ([why](docs/upstream-090-port.md#shader-cache)).
- Launcher: `tools\omega-launcher\build.ps1` (`-OutputDirectory` for a test copy). Tests are
  in `tools/omega-launcher-tests`.
- `Build-Omega.ps1` does both and updates the shortcut.

## 5. Logs, settings and benches

- Play logs: `%LOCALAPPDATA%\Omega\launcher-ng` (`game-stderr.log`) and the runner logs in
  `%LOCALAPPDATA%\Omega\darner\logs`. Graphics settings are `settings.ini` at the profile root
  (`%LOCALAPPDATA%\Omega` for profile 1); launcher keys shared with F1 are `runner-preferences.txt`
  in `launcher-ng`. The settings are the owner's; copy them to a scratch folder for a bench.
- Switches, bench method and past results: [performance](docs/performance.md) and the
  [flicker handoff](docs/flicker-handoff.md). Many notes there predate 0.9.0: patch numbers
  below 300 mean the 0.7.3 set, and some switches no longer exist. Check the source first.
