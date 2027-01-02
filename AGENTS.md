# Working on Omega VI

These rules bind every agent (Claude, Codex or another tool). `<repo>` is the shared checkout and `<locks>` the shared coordination folder: `E:\Omega\repo` and `E:\Omega\logs-share` in the reference setup.

## Project vault

Project facts and shared memory live in the Obsidian vault at `/cursor/stores/self/docs/obsidian-vault/`. Every agent reads `Home.md` there first, then the matching note for the task. When project state changes, update that matching note. Keep the vault out of this repository. Do not copy game files, saves, logs, or closed binaries into it.

## Read little

The notes and sources are large. Open what the task needs, not everything:

1. The vault `Home.md` at `/cursor/stores/self/docs/obsidian-vault/Home.md`, then the matching vault note.
2. [Code map](docs/code-map.md): where a change belongs, which files are huge, which test covers it.
3. For a bug, search [current issues](docs/current-issues.md) for its words (`git grep -n "^## " -- docs/current-issues.md` lists the entries) and read only that section. Do the same in [performance results](docs/performance.md) before a performance change.
4. [HANDOFF.md](HANDOFF.md) for release state, logs and benches; [runner build](docs/runner-build.md) for building; [launcher handoff](docs/HANDOFF-launcher.md) for the launcher, by section; [flicker handoff](docs/flicker-handoff.md) for tree, shadow or whole-frame flicker; [renderer checklists](docs/renderer-checklist.md) for the open renderer goals and how each is verified.
5. `docs/archive/` holds old notes: search it, never read a file whole.

Search with a path (`runner/source/crates/larp-gpu`, not the repository), then read the lines around the match. Never print a file over 100 KB. Send build and test output to a file and show only errors and the summary.

## Goal

More FPS and less RAM and VRAM with no loss of visual quality: the Series X profile at native 1080p with hardware ray tracing at 40 base FPS, frame generation off for the measurement ([the 40 FPS handoff](docs/HANDOFF-fps40.md)). Fix real usage; do not hide a problem with a hard cap or by lowering settings. Prefer fixing shader translation, bindings or resource lifetime when those explain an artifact, and keep the original graphics option available when adding a visual correction.

## The owner's PC

- All work is local, in the shared checkout. No cloud threads unless the owner asks. Codex CLI is allowed; credit it in a commit only when it contributed to that commit. Resume after a usage limit resets.
- The owner plays and tests in game. Never change their `settings.ini`, `runner-preferences.txt` or saves (copy the settings to a scratch folder for a bench), and never remove a setting they use.
- **While the game runs (`omega.exe`, `darner.exe`, `sixmoon.exe` or `larp.exe`), no cargo, rustc, build script or bench:** only read logs. If the owner starts it while a build or bench of yours runs, stop yours. Stop only processes you started, by id. Do not launch the game.
- **Locks.** Before a build or bench check `<locks>\*.lock` and the process list, and wait for any lock. Create your own (`bench-<topic>.lock`), hold it only while you need the PC, and delete it when you finish, also after a failure.
- Scripts exit by themselves: hidden, non-interactive, with a timeout; no `-NoExit`, `Read-Host` or `pause`. Delete your own temporary files and dumps. Deleting anything else needs the owner's OK.
- Scratch folders, private build copies and raw bench output live beside the checkout, never in it.

## Builds and benches

- Install the pinned Rust toolchain via rustup, Visual Studio C++ Build Tools with a Windows SDK, and the .NET 10 SDK. `.\Build-Omega.ps1` builds and installs the runner and the launcher and creates `Omega VI Launcher.lnk` (`-ShortcutDirectory` for an existing install root).
- Run builds and tests in the foreground with a 10 minute timeout. Reuse `<repo>/target/omega-runner/cargo` as `CARGO_TARGET_DIR` for release builds. No `cargo test --release` (fat LTO); test with the default profile. Do not change LTO or codegen settings to save time.
- Bench only with the owner's okay (their own message, or one the coordinator cites) or when the task is explicitly a benchmark: about 4 runs of 4 minutes, same save, camera route, resolution and cache state, `OMEGA_START_MENU=0`. Noise is about 15 %: use at least three runs per setting, a fixed route, or counters that do not depend on timing.
- Report gameplay FPS separately from menu FPS and frame-generation output. Record frame time, draw drops, pipeline backlog, memory and transfer costs when available. Compare a stationary interior view and a camera pan for lighting, reflections or streaming. For rendering work start with Series S at 1080p, ray tracing off, unless the task asks for another profile. Verify the console and effective settings in the play log first.

## Commits

- Commit to `Main` with no pull requests; use a separate branch or worktree for concurrent edits. Fetch before you start and before you push, and check `git status` and `git worktree list`. If the remote moved, review and integrate it. Never rewrite pushed commits.
- Tag every commit subject `type(scope): summary`, with type `feat`, `fix`, `perf`, `docs`, `test`, `build` or `chore` and a short area as scope (`gpu`, `launcher`, `runner`, `site`, ...). The website sorts commits by these tags; see [the design notes](design.md#commit-tags).
- One coherent change per commit. Stage explicit paths: several agents share the checkout, so never `git commit -a` or a bare `git stash`. Author the commit as `NitricAcidDev <73795881+NitricAcidDev@users.noreply.github.com>` and end the message with the agent's own `Co-authored-by` line, so the owner is first and the agent is second.
- Codex always ends a commit it makes with `Co-authored-by: Codex <codex@users.noreply.github.com>`, and so does any agent that commits work Codex wrote. `.githooks/commit-msg` adds it in a Codex shell; install it with `cargo xtask install-hooks`, or copy that one file into `.git/hooks/`.
- Run `cargo run -q --offline -p xtask -- policy --staged` before each commit. CI runs it too, and its allowlist rejects new file types.
- Do not push a runner change that has not been built and at least run in a short test. Give every experimental behaviour an off switch.
- Edit the runner in `runner/source/`; there are no patch files. Run `scripts/tests/Test-RunnerBuild.ps1` after changing the manifest, the builder or the launcher's renamed settings. Keep the upstream project's name out of new file, script, setting and UI names; credits go in the README. A ported change names its origin in the commit message.
- Follow [the asset policy](docs/asset-policy.md): game files, extracted shaders, saves, captures and raw logs stay outside the repository. Summary metrics and synthetic tests belong in it.
- No Stable release without the owner's own OK.

## Notes

- Record each diagnosis or verification in `docs/current-issues.md` and each measurement in `docs/performance.md`, in the same change. Keep an entry short: symptom, cause, switch, what is left to check. Remove an issue once verified and leave the evidence with the test notes. When you stop, write where and how to resume in the same push.
- When project state changes, update the matching note in the Obsidian vault at `/cursor/stores/self/docs/obsidian-vault/`.
- The repository is public: no personal or machine names. Say "the owner" or "the user", and `<repo>` or `<locks>` for paths.
- Report briefly and plainly. Do the whole job and check it.

## Storage

Omega keeps its files in `%LOCALAPPDATA%\Omega`: the runner in `Omega-RunnerNG`, saves in `data`, graphics settings in `settings.ini` at the profile root, launcher state in `launcher-ng`, and runner logs in `darner` (an older runner's name). The launcher moves older folders there on its first start, as `scripts\Move-OmegaStorage.ps1` does; an old folder is renamed `*.moved-to-Omega-<time>` when the new place was in use. Settings → Folders → **Storage location** moves everything elsewhere and leaves a junction, so paths stay the same.

If an old install still keeps a `data` folder under its install root, tell the user it needs to migrate. Close the game normally before copying saves, run `.\scripts\Migrate-OldStorage.ps1 -LegacyRoot '<old install root>'` (it preserves existing files), verify the new location before launching, and keep the old folder as a backup.

## Release versions

The launcher displays `Major.Minor.Hotfix` alongside the Git commit count,
for example `v4.2.0 (build 868)`. Set the release version once in
`tools/omega-launcher/OmegaLauncher.csproj` (`VersionPrefix`). At release
cut, bump **Major** for breaking product changes, **Minor** for new features
or backward-compatible improvements, or **Hotfix** for a fixes-only release.
Reset the lower components to zero after a Major or Minor bump. Leave it
alone for routine commits within a release. Git supplies the build number
and SHA. Use `vMajor.Minor.Hotfix` for new GitHub release tags and keep
existing tags intact. See [the release guide](docs/release.md).

Increase `shaderCacheRevision` in `runner/manifest.json` with any shipped
runner change that invalidates existing shader caches at the default settings.
Verify that the old cache misses under the new runner. Keep this revision
for compatible changes, launcher-only changes, and optional shader switches
that the update leaves off. The installer uses it to offer Warm-up after an
incompatible update.
