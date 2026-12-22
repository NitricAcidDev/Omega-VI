# Package a Windows release

## From GitHub (the usual way)

The runner's base source cannot be downloaded any more, so GitHub builds and
releases ship the published runner that `runner/published.json` pins, with a
launcher built from the commit. Nightlies do this on every push to Main.

1. Set `VersionPrefix` (see [AGENTS.md](../AGENTS.md)) and push to Main.
2. On GitHub, open **Actions → Draft release → Run workflow**.
3. Check the draft's files and notes, then publish it.

Keep the release named in `runner/published.json` published: later releases
link to it for the runner's source.

## A new runner

Runner changes can only be built on a PC that has the base source, or a local
source tree ([Runner build](runner-build.md)). GitHub does not apply or compile
them, and it warns when the patches or the shader cache revision are newer than
the published runner, which is what ships until a new one is released. After
releasing a new runner from the PC, point `runner/published.json` at that
release (tag, sha256 and build of its `Omega-Runner-NG.zip`).

Build Omega Runner NG from the release commit first. Run this from the
same clean checkout and point it at the installed runner slot and the
local upstream checkout used to build it.

Follow the release bump rules in [AGENTS.md](../AGENTS.md) and set
`VersionPrefix` in `tools/omega-launcher/OmegaLauncher.csproj` before cutting
the release. The runner reads its version from the same file. Packaging checks
that both executable versions match. Tag that commit `vMajor.Minor.Hotfix`. The commit count remains
a separate build number for support and checkout updates.

```powershell
.\scripts\Pack-OmegaRelease.ps1 -OutputDirectory 'C:\Release\Omega-VI' -RunnerDirectory '<runner slot>' -UpstreamCheckout '<upstream checkout>'
```

Attach **Omega.Launcher.exe** and **Omega-Runner-NG.zip** to every Stable
release. Attach **Launcher+Runner.zip** (the Windows bundle) and
**Omega-VI-Source.zip** with them. The runner's licence (GPL-3.0) requires its
source to be offered with the binary, so the source ZIP also holds the pinned
upstream runner source under `upstream/`. Tag the commit used for the build. The bundle includes the standalone
launcher, the runner package and a short guide. GitHub supplies asset
digests that the standalone updater verifies before installation.
WebView2 is a separate Windows runtime, and the launcher offers its
installer when missing.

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
