# Omega VI agent handoff

For the next agent (Codex or any other). Read this, then [AGENTS.md](AGENTS.md) (binding),
[current issues](docs/current-issues.md), [performance](docs/performance.md) and
[runner build](docs/runner-build.md). Launcher work: [launcher handoff](docs/HANDOFF-launcher.md).
Older handoffs, written for the patch-file layout, are in Git history: `git show 292a48b3:HANDOFF.md`.

`<repo>` is the shared checkout and `<locks>` the shared coordination folder (see AGENTS.md).

## 1. State on 22 December 2026, 22:00 UTC

Main was at `292a48b3` before this handoff. Fetch and read `git log` for anything newer.

| What | State |
| --- | --- |
| Public Stable | [v2.1.0](https://github.com/NitricAcidDev/Omega-VI/releases/tag/v2.1.0): newer launcher with the **v1.7.0 runner** (0.7.3 base). It has no source zip and links to v1.7.0's, so keep [v1.7.0](https://github.com/NitricAcidDev/Omega-VI/releases/tag/v1.7.0) published. |
| Nightly | Every push to Main ships the published runner pinned in `runner/published.json` (v1.7.0) with a launcher built from the commit. |
| Runner source | [`runner/source`](runner/source): Vodka 0.9.0 with Omega's changes, edited directly. No patch files. |
| Runner installed on the owner's PC | A local 0.9.0 build made before the source moved into the repo. **No build from `runner/source` has been verified yet.** |
| 0.9.0 in game | The owner's game test is still owed. |
| Version display | Stable shows only the release number, Nightly only build and commit. The launcher does this on Main; the runner side is on the unpushed branch below. |

### Work in progress (other agent threads, check before touching)

- **In-game overlays and F1 menu** restyled to match the FPS card and the launcher.
  Local branch `overlay-uncompiled` (worktree `worktrees/source-in-repo`, beside the
  checkout), not on Main yet. It was being built and installed at the time of writing.
  Do not build the runner while that runs. If the branch is still unpushed: build it with
  `scripts\Build-OmegaRunnerNG.ps1`, fix errors under `runner/source`, then push to Main.
  The owner then tests in game.
- **Launcher restyle** (top tabs, bottom Play bar, themes, new tile icon) is pushed in
  `5df70ac8` and `292a48b3`. The installed launcher was being rebuilt by the thread above;
  check its version before assuming the owner sees the new one.

### Next

1. Finish and verify the first build from `runner/source`, with the overlay commits.
2. Have the owner test 0.9.0 in game (checklist in [the port notes](docs/upstream-090-port.md)).
3. Release the 0.9.0 runner, only with the owner's OK. Build it on the owner's PC from the
   release commit, offer its source (that commit's `runner/source`, plus a link to the
   upstream at https://git.vodka.build/skuza/vodka), then point `runner/published.json` at
   the new release. See [the release guide](docs/release.md). The runner's original base
   repository was taken down after a DMCA notice; the owner knows this repo could be next.
4. FPS: the goal is 30 base FPS at Series X 1080p with no visual loss. Real play was about
   23 to 26. No figure for 0.9.0 has been measured here.
5. Open picture issues (TV glass, elevator panels, dusk sun glare on water) and the rest in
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
