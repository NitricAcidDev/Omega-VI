# Package a Windows release

## From GitHub (the usual way)

GitHub compiles the runner from `runner/source` and the launcher from the same
commit, so nothing is downloaded from the runner's upstream.

1. Set `VersionPrefix` (see [AGENTS.md](../AGENTS.md)) and push to Main.
2. On GitHub, open **Actions → Draft release → Run workflow**.
3. Check the draft's files and notes, then publish it.

Run it only when the owner asks for a Stable release.

## Nightly

There is one Nightly release. Every push to Main builds that commit and moves
the release to it: a new tag (`nightly-<commit>`), title and files. Its notes
carry `<!-- omega-nightly -->`, which is how the workflow finds it again, so
keep that line. Older Nightlies cannot be downloaded from it. When several
commits arrive during a build, only the newest is built next.

## From a PC

Build Omega Runner NG from the release commit first. Run this from the
same clean checkout and point it at the installed runner slot.

Follow the release bump rules in [AGENTS.md](../AGENTS.md) and set
`VersionPrefix` in `tools/omega-launcher/OmegaLauncher.csproj` before cutting
the release. The runner reads its version from the same file. Packaging checks
that both executable versions match. Tag that commit `vMajor.Minor.Hotfix`. The commit count remains
a separate build number for support and checkout updates.

```powershell
.\scripts\Pack-OmegaRelease.ps1 -OutputDirectory 'C:\Release\Omega-VI' -RunnerDirectory '<runner slot>'
```

Attach **Omega.Launcher.exe** and **Omega-Runner-NG.zip** to every Stable
release. Attach **Omega-Launcher+Runner.zip** (the Windows bundle) and
**Omega-VI-Source.zip** with them. The runner's licence (GPL-3.0) requires its
source to be offered with the binary; the source ZIP holds it under
`omega-vi/runner/source`. Tag the commit used for the build. The bundle includes the standalone
launcher, the runner package and a short guide. GitHub supplies asset
digests that the standalone updater verifies before installation.
WebView2 is a separate Windows runtime, and the launcher offers its
installer when missing.

Releases carry the native keys file (`omega_input.dll`) inside the launcher, which puts it beside
an installed runner that lacks it, so older launchers still accept the runner package. After an
install the launcher deletes older runners; on Nightly it keeps the last Stable one too.

**Setup & Updates** installs or repairs the runner without a source
checkout, Git, Rust, or the .NET SDK. Setup fetches its pinned graphics and
input runtimes from the publishers and verifies them before it activates
the new runner slot. Game files, mods, saved games, caches, and local
shader replacements are excluded from the archives.

**Setup & Updates** defaults to **Stable**, which checks only the latest
published, non-prerelease GitHub release when the launcher opens and every
five minutes. **Update now** downloads the matching runner and standalone
launcher and reopens the upgraded EXE. Launchers after v1.7.0 do this by
themselves when they open and find a higher version, so a published Stable
reaches players at their next start. Opt into **Nightly** to install the
prerelease matching the latest Main commit. If one is unavailable, Setup
offers a local source build and shows the space to allow for build files and tools.
A local build manages its own checkout and provisions missing
build tools through Windows Package Manager. Source builds on Stable use the
release tag. Windows may ask for administrator approval for build tools.
**Repair** first verifies the installed runner and offers to reinstall when needed.

Every push to Main is announced in the #repo-commits Fluxer channel by .github/workflows/fluxer-commits.yml (needs the FLUXER_COMMITS_WEBHOOK secret).
The notice uses the GitHub profile display name followed by the login in
parentheses. If the profile has no name or the lookup fails, it uses the Git
author name. Set the Actions repository variable `OMEGA_FLUXER_DISPLAY_NAMES`
to `0` to use the Git author name for all commits.

Publishing a Stable release posts its notes to Fluxer through
.github/workflows/fluxer-releases.yml (needs the FLUXER_RELEASES_WEBHOOK secret). Nightlies are not
posted. If a notice was missed, run that workflow by hand with the tag.
