# Package a Windows release

Build Omega Runner NG from the release commit first. Run this from the
same clean checkout and point it at the installed runner slot and the
local upstream checkout used to build it.

Follow the release bump rules in [AGENTS.md](../AGENTS.md) and set
`VersionPrefix` in `tools/omega-launcher/OmegaLauncher.csproj` before cutting
the release. Tag that commit `vMajor.Minor.Hotfix`. The commit count remains
a separate build number for support and checkout updates.

```powershell
.\scripts\Pack-OmegaRelease.ps1 -OutputDirectory 'C:\Release\Omega-VI' -RunnerDirectory '<runner slot>' -UpstreamCheckout '<upstream checkout>'
```

Attach **Omega-VI-Windows-x64.zip**, **Omega-Runner-NG.zip**, both source
archives and **SHA256SUMS.txt** to the same GitHub release. Tag the commit
that was used to build the launcher. The Windows bundle includes a
self-contained .NET launcher, the runner package and a short guide.
WebView2 is a separate Windows runtime, and the launcher offers its
installer when missing.

**Setup & Updates** installs or repairs the runner without a source
checkout, Git, Rust, or the .NET SDK. Setup fetches its pinned graphics and
input runtimes from the publishers and verifies them before it activates
the new runner slot. Game files, mods, saved games, caches, and local
shader replacements are excluded from the archives.

**Setup & Updates** defaults to **Stable**, which checks only the latest
published, non-prerelease GitHub release when the launcher opens and every
five minutes. **Get the latest release** opens that release to download.
Opt into **Nightly** to check every new commit on Main. A source checkout can
update and rebuild from Main. The standalone launcher shows Nightly status
and links to the source setup instructions. **Repair** rebuilds the current
checkout and keeps its revision. Switching channels never rolls back a build.

Every push to Main is announced in the #repo-commits Fluxer channel by .github/workflows/fluxer-commits.yml (needs the FLUXER_COMMITS_WEBHOOK secret).
The notice uses the GitHub profile display name followed by the login in
parentheses. If the profile has no name or the lookup fails, it uses the Git
author name. Set the Actions repository variable `OMEGA_FLUXER_DISPLAY_NAMES`
to `0` to use the Git author name for all commits.
