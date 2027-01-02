# Runner build

Omega Runner NG's source is in [`runner/source`](../runner/source): Vodka 0.9.1 with Omega's
changes, edited directly. There are no patch files; `git log runner/source` shows each change.
[`runner/manifest.json`](../runner/manifest.json) says where the source is, which upstream commit
it started from, and how the result is packaged.

```powershell
.\scripts\Build-OmegaRunnerNG.ps1 -ShowPlan   # what would be built, nothing touched
.\scripts\Build-OmegaRunnerNG.ps1 -IfChanged  # build and install when something changed
```

`Build-Omega.ps1` runs the second one. Close the game first: nothing builds or installs while
`omega.exe` runs. Scripts exit by themselves.

## Changing the runner

Edit the files under `runner/source`, build with `.\scripts\Build-OmegaRunnerNG.ps1 -IfChanged`,
and commit them like any other code. The build's fingerprint is the folder's content, uncommitted
edits included. A published release's source is its tag: `runner/source` and the build scripts are
in the same commit.

To build from a tree elsewhere on this PC, name it in `runner/local.json` as
`{ "source": "<folder>" }`. Such a tree is not published, so bring its changes into
`runner/source` before releasing.

A change from upstream Vodka is brought in as a commit too: apply its diff under `runner/source`
(`git apply --3way --directory=runner/source`) and name the upstream commit in the message.

## Layout

| Path | What it is |
|---|---|
| `runner/manifest.json` | Where the source is, the upstream commit it started from, packaging, build settings |
| `runner/source/` | The runner's source, edited directly |
| `runner/local.json` | Optional, git-ignored: turns sources and sets on or off on this PC |
| `scripts/Build-OmegaRunnerNG.ps1` | The builder (reads the manifest, compiles, installs a slot) |
| `scripts/lib/RunnerBuild.ps1` | The manifest, plan and source-tree functions the builder, the packer and the tests share |
| `scripts/tests/Test-RunnerBuild.ps1` | Offline tests of all of the above |
| `target/omega-runner/` | Clones, patched sources, Cargo cache (untracked) |

An installed build is a *slot*, a folder in `%LOCALAPPDATA%\Omega\Omega-RunnerNG`, and
`current.txt` names the selected one. A build made here, or installed on Nightly, is
`Omega-RunnerNG-V<commit count>+<commit>`; a release installed on Stable is
`Omega-RunnerNG-V<release>`; a taken name gets `-2`, `-3` and so on. Releases up to 3.1.0 keep
the older `v063-<hash>-<id>` names, which their launchers expect. The hash is the source tree's
fingerprint (`runner/source`, uncommitted edits included). It is recorded in
the slot's `installed.json`, so `-IfChanged` can tell nothing changed. The runner’s Windows version comes from
VersionPrefix in the launcher project. Changing that version also changes the
build receipt, so the next build refreshes the executable version before packaging.

## Patch sets and overlays

The builder can still put patch sets or another repository's files onto a base that is downloaded
(a base without `directory`). The runner does not use that now: a feature from another project is
ported into `runner/source`, with its origin and licence credited in the commit message.

## Other build steps

The manifest also holds what used to be hard-coded:

- `generate`: scripts run after the source is patched (the mouse-prompt art, for example), with
  `{build}`, `{source}`, `{repo}`, `{hash}` and `{localappdata}` filled in.
- `package`: files copied into the slot, the runtime files fetched or reused, and the pinned
  hash and signer of NVIDIA's Neural Rendering model.
- `build`: the Cargo package and target, flags, and the Windows file identity.

## Updating from an older checkout

Players update in place. These keep working:

| Before | Now | How |
|---|---|---|
| `scripts/Build-OmegaVodka.ps1` | `scripts/Build-OmegaRunnerNG.ps1` | The old path stays as a one-line forwarder, because a launcher installed before the change runs that path after pulling. Remove it once no such launcher is left. |
| `-VodkaPreview` on `Build-Omega.ps1` and the mod installers | `-PreviewRunner` | The old name is an alias. |
| `target/omega-vodka` | `target/omega-runner` | Renamed on the first build with its Cargo cache; used where it is if something holds it open. |
| Launcher setting `OMEGA_VODKA_MNK` (the "Mouse and keyboard" row) | `OMEGA_MOUSE_KEYBOARD` | The launcher renames the line in its settings file at start; a value already saved under the new name wins. |
| Rows `OMEGA_ENV_VODKA_SCOPED_BARRIERS` and `OMEGA_ENV_VODKA_BATCH_DETILE` | `OMEGA_ENV_OMEGA_SCOPED_BARRIERS` and `OMEGA_ENV_OMEGA_BATCH_DETILE` | Same rename. The runner reads `OMEGA_SCOPED_BARRIERS=0` and `OMEGA_BATCH_DETILE=0`, and still `VODKA_SCOPED_BARRIERS=0` and `VODKA_BATCH_DETILE=0` for anyone who set those by hand. |
| `<cache folder>\omega-vodka-cache` | `omega-runner-cache` | Renamed on first use (hours of shader work are kept); used where it is if it cannot be renamed. |
| `vodka\data`, `Omega Vodka Preview.exe`, `Omega\vodka-runner`, old process names | unchanged | Still looked for by the launcher and the builder (`LegacyNames.cs`, `runner.slot.legacyRuntimeRoots`). |
| Installed folder `%LOCALAPPDATA%\Omega\Omega-RunnerNG`, saves, `OMEGA_*` environment names, `launcher.toml` | unchanged | Nothing was renamed. |
| Release asset `Vodka-v0.6.3-Source.zip`, later `Runner-Upstream-Source.zip` | `upstream/` inside `Omega-VI-Source.zip` | Not read by the launcher. |

## On GitHub

`.github/workflows/build-package.yml` builds every Nightly and Stable package. The runner and the
native keys compile at the same time on two machines (`-CompileOnly Runner`, `-CompileOnly
NativeKeys`), and a third puts the slot together (`-UsePrebuilt`) and packages it. Release
optimisation (one codegen unit, full link-time optimisation) is the same as on a PC.

What is reused, and when:

| Kept | Until |
|---|---|
| The compiled runner, the compiled native keys | Its own source or build settings change |
| Each runner crate (sccache) | The crate, its flags or a dependency change |
| Compiled replacement shaders | `runner/source/shaders` or the Windows SDK compiler changes |
| Runtime files | Their list changes; each file's hash is still checked |

A kept file records the source it was made from, and the builder compiles it again if that does not
match. In `ci.yml`, a runner workspace that already passed with exactly the same files is not
compiled again. To build everything afresh, delete the caches under **Actions → Caches**.

## Tests

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\tests\Test-RunnerBuild.ps1
```

They build throw-away git repositories (no network, no compiler) and check: the real manifest and
that the plan builds `runner/source` with no patches, leftover patch-set numbering used only by
the tests, the fingerprint against the earlier builder's formula, sets and sources turning
on and off, a patched tree built from a base plus an overlay (copy and cherry-pick) and left
untouched by a rerun, the build-folder and slot handling, the old script path and old switch
names, the settings and cache-folder renames, and that file names and text carry no upstream
name outside the places listed in the test. CI runs them in the `runner-build` job.
