# Runner build

Omega Runner NG is not a fork of one repository. It is a pinned upstream source plus
Omega's patches, put together by one script from one file: [`runner/manifest.json`](../runner/manifest.json).
Anything in it can be turned on or off, and a feature from another repository is added with
a few lines there.

```powershell
.\scripts\Build-OmegaRunnerNG.ps1 -ShowPlan   # what would be built, nothing touched
.\scripts\Build-OmegaRunnerNG.ps1 -IfChanged  # build and install when something changed
```

`Build-Omega.ps1` runs the second one. Close the game first: nothing builds or installs while
`omega.exe` runs. Scripts exit by themselves.

## Building from a local source tree

If the base repository cannot be fetched, or you would rather edit code than write patches, make a
local tree once from the copy the build already cached (or pass `-Upstream <clone>`):

```powershell
.\scripts\Build-OmegaRunnerNG.ps1 -MakeLocalSource <folder outside the checkout>
```

It commits the base source plus the committed patches there and records the folder in
`runner/local.json` (git-ignored). Later builds on this machine compile that tree as it stands,
uncommitted edits included. A patch that arrives in `runner/patches` afterwards is put into the tree
by the next build. The tree exists only on this machine: back it up, do not add it to this
repository, and note that GitHub builds and release packaging do not see edits made in it.
Remove `source` from `runner/local.json` to go back to patching.

A launcher update keeps a selected runner that was built from a local tree and updates only the
launcher. **Setup → Install** still puts the release's runner back.

A tree on another base than `runner/manifest.json` pins has its own `omega-manifest.json` at its
top, which is then used instead. To change between two trees, change `source` in
`runner/local.json` and build. Patches committed to `runner/patches` are not put into a tree whose
manifest lists no patch sets: make such a change in each tree. Release packaging refuses a build
with another shader cache revision than the repository's manifest.

## Layout

| Path | What it is |
|---|---|
| `runner/manifest.json` | Sources (repository, tag, pinned commit), patch sets, packaging, build settings |
| `runner/patches/NNN-name.patch` | Omega's own patch set, applied in number order |
| `runner/local.json` | Optional, git-ignored: turns sources and sets on or off on this PC |
| `scripts/Build-OmegaRunnerNG.ps1` | The builder (reads the manifest, compiles, installs a slot) |
| `scripts/lib/RunnerBuild.ps1` | The manifest, plan and source-tree functions the builder, the packer and the tests share |
| `scripts/tests/Test-RunnerBuild.ps1` | Offline tests of all of the above |
| `target/omega-runner/` | Clones, patched sources, Cargo cache (untracked) |

An installed build is a *slot*, `%LOCALAPPDATA%\Omega\Omega-RunnerNG\v063-<hash>-<id>`, and
`current.txt` names the selected one. The hash is the manifest's fingerprint: the base commit,
any extra sources, and every patch file's hash, so the same inputs always give the same slot
name and `-IfChanged` can tell nothing changed. The `v063` prefix stays because the launcher and
the release packer match it. The runner’s Windows version comes from
VersionPrefix in the launcher project. Changing that version also changes the
build receipt, so the next build refreshes the executable version before packaging.

## Adding a patch

1. Find the next free number: `ls runner/patches | select -Last 3`.
2. Save the diff as `runner/patches/NNN-lower-case-words.patch` (three digits, no `index` lines,
   no header text: the build joins all patches into one stack, so a later patch may edit what an
   earlier one added).
3. Numbers are unique within a set and sort as numbers (`099` before `100`). The tests refuse a
   duplicate number or a badly formed name.

## Adding a feature from another repository

There are two ways, and both end as ordinary patches in the same stack, so the fingerprint, the
checks and the idempotence rules do not change.

**A patch set.** The feature already exists as patches (yours or someone's): put them in a folder
and declare the set.

```json
"patchSets": [
  { "id": "omega", "source": "base", "enabled": true, "directory": "runner/patches" },
  { "id": "my-feature", "source": "base", "enabled": true, "directory": "runner/features/my-feature" }
]
```

Sets apply in the order listed, each by its patch numbers. A set can be switched off without
deleting anything (`"enabled": false`).

**An overlay source.** The feature lives in another repository. Declare it, pinned to a commit,
and say what to take from it:

```json
"sources": [
  { "id": "base", "kind": "base", "enabled": true, "repository": "https://github.com/…", "ref": "v0.9.0", "commit": "<40 hex>", "cache": "upstream-090" },
  {
    "id": "other-project",
    "kind": "overlay",
    "enabled": true,
    "repository": "https://github.com/…/other-project.git",
    "ref": "v1.2.3",
    "commit": "<40 hex>",
    "copy": [ { "from": "crates/new-crate", "to": "crates/new-crate" } ],
    "cherryPick": [ "<40 hex commit of that repository>" ]
  }
]
```

The builder clones it, copies the listed files and cherry-picks the listed commits onto a scratch
copy of the base, and keeps the difference as a generated patch that goes in the stack before the
patch sets. Then wire it in with a patch (a set of yours) that edits the base to call it. Text files
only. Every source needs a pinned 40-character commit and a tag or branch that contains it; a build
never follows a moving branch.

Turn things on or off without editing the manifest:

```powershell
.\scripts\Build-OmegaRunnerNG.ps1 -Enable my-feature -Disable other-project
```

or keep the choice in `runner/local.json`: `{ "enable": ["my-feature"], "disable": ["other-project"] }`.

For a release, the source of every enabled source must be published with the binary (GPL), and
each patch header should say where a ported change came from.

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

## Tests

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\tests\Test-RunnerBuild.ps1
```

They build throw-away git repositories (no network, no compiler) and check: the real manifest and
patch numbering, the fingerprint against the earlier builder's formula, sets and sources turning
on and off, a patched tree built from a base plus an overlay (copy and cherry-pick) and left
untouched by a rerun, the build-folder and slot handling, the old script path and old switch
names, the settings and cache-folder renames, and that file names and text carry no upstream
name outside the places listed in the test. CI runs them in the `runner-build` job.
