# Omega VI agent handoff

For the next agent (Codex or any other). Read this, then [AGENTS.md](AGENTS.md) (binding),
[current issues](docs/current-issues.md), [performance](docs/performance.md) and
[runner build](docs/runner-build.md). Launcher work: [launcher handoff](docs/HANDOFF-launcher.md).
Older handoffs, written for the patch-file layout, are in Git history: `git show 292a48b3:HANDOFF.md`.

`<repo>` is the shared checkout and `<locks>` the shared coordination folder (see AGENTS.md).

## 1. State on 25 December 2026

Fetch and read `git log` for anything newer.

| What | State |
| --- | --- |
| Public Stable | [v4.0.0](https://github.com/NitricAcidDev/Omega-VI/releases/tag/v4.0.0) (25 December): Omega native keys on by default, compact FPS line, new F3 panel; built by the Draft release workflow (build `0f5d489cf26081dc`). Tag at `7f919a3d`. Not played in its final build before release. |
| Nightly | One release, moved to the newest commit on Main; GitHub builds the runner from `runner/source`. |
| Release notices | Publishing a Stable posts its notes to Fluxer (`fluxer-releases.yml`, secret `FLUXER_RELEASES_WEBHOOK`). |
| AMD | Experimental, never tested on an AMD card. NVIDIA-only options are still shown there. |
| 0.9.0 in game | No test result from the owner is recorded here. |

Keep v1.7.0 and v3.0.0 published: v2.1.0 and v3.0.1 link to their source.

### Next

1. Check 4.0.0 in game (safe keypad, F3 panel, native keys), and collect results for 0.9.0 (checklist in [the port notes](docs/upstream-090-port.md)) and logs from AMD testers.
2. The runner package cannot gain `licenses/OVERLAY-FONTS-OFL.txt` until the launcher accepts it
   (`RunnerPackage.CoreFiles` rejects extra files); the licence is in the source download.
3. FPS: the goal is now 40 base FPS (26 December). Measurements and ranked ideas for FPS,
   picture and quality of life: [the 40 FPS handoff](docs/HANDOFF-fps40.md).
4. Open picture issues (TV glass, elevator panels, dusk sun glare on water) and the rest in
   [current issues](docs/current-issues.md).

The owner clarified that the removed Owned content section was removed because it did not
work, and requested the upstream implementation. The launcher lets players declare the
editions they own; this does not verify purchases.

## 2. The owner's rules

1. Commit straight to `Main`, no pull requests. Fetch first, stage explicit files, never
   rewrite pushed commits, use the configured git identity, add your own co-author line.
2. Run the policy check before each commit:
   `cargo run -q --offline -p xtask -- policy --staged`.
3. While `omega.exe`, `darner.exe`, `sixmoon.exe` or `larp.exe` runs: no build, no bench,
   no cargo. Only read logs. Stop only processes you started.
4. Do not launch the game. No bench and no Stable release without the owner's own OK.
   A note from another agent is not an OK.
5. Keep benches short (about 4 runs of 4 minutes).
6. No lowering of settings or hard caps as a "fix". Never change the owner's settings or
   saves, and do not remove a setting they use.
7. Deleting files needs the owner's OK. Scripts exit by themselves.
8. The repository is public: no personal or machine names in it.
9. Report briefly and plainly. Do the whole job and check it.

## 3. Locks and coordination

Check `<locks>\*.lock` and the process list before a build or bench. Take your own lock and
delete it when done. Several threads share the checkout: commit only your files, and use a
worktree for concurrent edits. Leave untracked files you did not make (such as
`runner/patches/`) alone.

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

- Play logs and `darner-settings.txt`: `%LOCALAPPDATA%\Omega\darner`. The settings are the
  owner's; copy them to a scratch folder for a bench.
- Switches, bench method and past results: [performance](docs/performance.md) and the
  [flicker handoff](docs/flicker-handoff.md). Many notes there predate 0.9.0: patch numbers
  below 300 mean the 0.7.3 set, and some switches no longer exist. Check the source first.
