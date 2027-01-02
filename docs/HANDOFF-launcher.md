# Omega VI Launcher handoff

**December 2026: the second (Darner-based) runner and its launcher mode were removed.** There is
one launcher and one runner (Runner NG). `scripts/play.ps1` only marks a checkout for older
launchers, and `scripts/Build-OmegaRunner.ps1` only forwards to `Build-OmegaRunnerNG.ps1`. Parts
below that describe the Legacy launcher, `play.ps1` arguments, the runner patches or a preview
beside another runner are history.

## Background launcher rendering

The host keeps the WebView visible when the launcher loses focus. The page
pauses looping animations on blur or when hidden and resumes them on focus.
This replaces hiding and suspending the whole control during gameplay.
Verify that the page remains visible beside the game, with its current
settings and update status intact. Check WebView2's present rate separately
before attributing any gameplay FPS impact.

## Game settings

Owned content follows the upstream launcher: the two switches pass their
specific store IDs to the runner. A new install turns both on. The launcher searches the selected game folder, including packs beside or
under it, and shows each pack's display name from `MicrosoftGame.config`
(`ShellVisuals DefaultDisplayName`) or the package manifest (`DisplayName`).
If those files have no name, it reads `dlc-names.txt` in the selected folder
or in the launcher state folder (`DLC 1=` and `DLC 2=` lines). Pack display
names are not stored in the launcher.
The saved switches are `OWN_DLC_1` and `OWN_DLC_2`; an older
`OWN_ULTIMATE_EDITION` or `OWN_VICE_CITY_PACK` value is still read.
A new install turns both switches on. A saved off value stays off.
A pack the files do not carry is hidden. If the name cannot be read, that
switch falls back to **DLC 1** or **DLC 2**. If the search cannot tell which
pack is present, both of those fallback labels stay. The launcher does not
verify purchases.
Gameplay verification remains open.

**Settings → Game** uses the active profile. The language dropdown forwards
the selected game locale through the runner’s launch environment. System
default clears the override. Skip intro and dynamic weather use the same
saved settings as their previous rows. First person and field of view use
the runner’s existing settings catalog and configuration file. The slider
is available when first person is enabled. Graphics presets keep the
camera and rain settings as they are.

On runners that advertise rain support, the launcher supplies the default
for the rain fix. A saved in-game override appears below it, with an option
to follow the launcher. This follows the upstream game-settings arrangement
at b588207e.

## Developer launcher

A launcher inside a Git checkout is the developer launcher
(`DeveloperLauncher.cs`): a folder above the EXE holds `scripts/Build-OmegaRunnerNG.ps1` and
`.git`. Its title says **Omega VI Developer Launcher** and About shows the
Developer tools card without any unlock. The rule reads the EXE's place, not
the build, because an update puts the published EXE there. Downloaded
launchers and an unpacked source ZIP stay the normal launcher.

Local menu art, its ZIP import and the five-click Debug settings card were
removed on 22 December 2026. The runner's `OMEGA_MENU_ART_DIR` stays unset, so
the start menu draws its built-in tiles. Files already in
`%LOCALAPPDATA%\Omega\menu-art` are left alone.

## Runner folder

**Change folder** on Setup's Omega Runner NG card (`Backend.AskRunnerFolder`,
`RunnerFolder.cs`) installs the runner in a folder the player chooses. The
usual path, `%LOCALAPPDATA%\Omega\Omega-RunnerNG`, becomes a junction to it
(`FolderLink.cs`, shared with Storage location), so setup, updates, repair,
launch, the build scripts and older launchers keep using the usual path.
Don't resolve or store the chosen folder anywhere else.

A move copies the files, compares their hashes, switches the junction and
then deletes only the files it copied. A failed switch is undone. It refuses
to run beside the game, a warm-up or another install. A chosen folder that is
not empty gets an `Omega-RunnerNG` folder inside it. If the folder is gone,
the card says so; setup makes it again or asks for its drive. Storage location
carries the junction to another drive and leaves the runner where it is.
`tools/omega-launcher-tests` covers the moves.

## Benchmark page

[VIrage](https://github.com/VIrage-bench/VIrage) (GPL-3.0-or-later) flies a fixed
route in the game and measures it. `scripts/Install-VIrage.ps1` installs the
newest stable release's headless package into `mod-data\virage\package`, checked
against the release's `SHA256SUMS`. Neither it nor the launcher's lookup uses
GitHub's API, which allows 60 requests an hour for a whole connection. It takes 1.x from 1.1.2
(`VirageRun.MinimumVersion`) and keeps the installed one if a release does not fit.
The Benchmark page offers **Update VIrage** when a newer tag exists (asked when
the page opens, kept six hours). The timer's mod checks are kept six hours too,
and Omega's own update check reads release pages and asks the API once per release. Each result shows the
VIrage version, preset and resolution it recorded, because versions differ.

`Web/Backend.Benchmark.cs` prepares the normal single player start and
`Web/VirageRun.cs` changes it for the run, following VIrage's `docs/launcher.md`:

- VIrage is the only mod (`LARP_MODS_DIR_ONLY=1`, `OMEGA_EXCLUSIVE_MODS=1`), from
  a fixed folder, because the runner's pipeline list depends on the path.
- The run has its own data folder, emptied each time, with a copy of the game's
  own settings, and its own copy of `settings.ini`. The player's files are only read.
- **Settings** is **Current settings** (the player's own, copied) or **PortWatch Series X**
  or **Series S**: PortWatch's presets as VIrage 1.1.2 has them (its `docs/portwatch.md`):
  the console profile, output, Quality upscaling, motion blur off and Low ray-traced
  shadows. The other quality settings are the console's defaults, the game starts without
  the player's `settings.xml`, and NVIDIA cards run DLSS with Ray Reconstruction and raw
  reflections, which VIrage's seal does not read. `OMEGA_SUN_SHADOWS`, `OMEGA_SUN_LOW_UP`
  and `OMEGA_LIVE_SWITCHES` are 0. The pins are in `VirageRun.PortWatchChanges` and
  `ApplyPortWatch`; check the rule again before changing them.
- **Scene** lists the built-in routes, the installed package's other zones and routes, and
  custom scenes (`bench/custom`, embedded, plus `benchmarks\spots`; the local one wins).
  With a preset, **PortWatch run** (`VIRAGE_PRESET`, Full or Short) is the only one that
  counts for PortWatch; Short is VIrage's `portwatch-short-…` preset. **Results ZIP** packs
  the finished passes; **Report page** opens PortWatch's. Nothing is uploaded.
- Frame generation is always off. **Remove frame limits** also turns VSync, frame
  pacing and the frame-rate cap off.
- VIrage closes the game. Only a result its verifier accepts, from the chosen
  track, gets numbers in the list.

Each run is a folder in `%LOCALAPPDATA%\Omega\benchmarks` with `omega-run.json`,
VIrage's documents and report, and the runner's logs.

## Mod installs

The Mods page runs `scripts/Install-*.ps1` from copies inside the launcher
(`Web/ModScripts.cs`, `Web/Backend.ModInstaller.cs`). Each install unpacks
them into a temporary folder and deletes it afterwards. Until 22 December
2026 the launcher ran them from the checkout it sits in, so in a standalone
launcher the Install buttons were greyed out and installed mods
were never updated.

A new script, or a file a script loads from its own folder, must be embedded
as `mod-scripts/...` in `OmegaLauncher.csproj` and in the test project.
`tools/omega-launcher-tests` fails when one is missing. A failed install shows
the script's own reason on the card and the full output in the mod's log.

On Runner NG, Meritline is the newest published `Achievements.dll`, checked
against GitHub's digest. It no longer needs Rust. The logs of an owner
session on 20 December show that exact v1.7.0 file loaded by Runner NG, its
hooks in place on `larp-image-b99f876b74d4a77f.dll` and 14 achievement
reports read. The older note that it "only works under larp" was about the
legacy runner, which names the image differently. A first install used to
build v1.1.0 and stopped on a missing function. The list and icons of the
Achievements page still come from the v1.1.0 source, checked file by file. The
Trailer Editor test needs Git and the Visual Studio C++ tools and says so when
they are missing.

## Update channels

Stable is the default. Standalone setup downloads the published runner ZIP
and installs its runtimes. Stable updates download and verify the launcher
and runner before activating either. The launcher reopens from its original
path. The adjacent bundle ZIP remains available for first setup.

Stable releases install by themselves (`Web/Backend.AutoUpdate.cs`), with the
same installer as **Update now**. Only the check made as the launcher opens
starts one, after any mod updates and only while no game, warm-up or install
runs. A release found later waits for the next start. Only a higher version
counts: the published build of the same version stays a choice, and a release
without its files never starts a source build. Each release is tried once a
day (`auto-update-try.txt`), so a failed or stopped update cannot repeat at
every start. A failure leaves the old launcher and runner selected. The
switch is stored in `auto-updates.json` beside the channel. Screenshot runs
and dry runs never update by themselves.
`OMEGA_AUTO_UPDATE=0` turns it off for a script, and `1` allows it in a
screenshot run.

Up to 777892b3 a launcher inside a checkout only offered **View release** on
Stable. b9275d6f fixed that for v1.7.0.

Nightly compares the installed launcher commit to Main and fetches the
prerelease tagged for that exact commit. There is one Nightly release, which
the workflow moves to each new build (see [release](release.md)); only the
newest commit of a push is built. The release title carries the short commit
and the UTC date and time it was published. The launcher matches the tag and
commit and does not read the title. GitHub can require Contents and Workflows
write access to create tags on commits with different workflow files. The
publisher accepts the repository's OMEGA_NIGHTLY_RELEASE_TOKEN for that case
and verifies the tag's SHA after publishing. Nightly caches the built runner
slot by its inputs. A launcher-only commit can reuse that slot, and the build
verifies its receipt before packaging. Stable uses the
latest full release. Both pinned Runner NG and standalone launchers use
that installer. If GitHub rate-limits the API, Stable uses the official
release page to find the tag and each asset's SHA-256 digest. The channel is shared by profiles and persists in
nightly-updates.json.

If no current prerelease is available, Setup or Update offers a local build
and an estimate for the space used by build files and missing toolchains.
Source fallback uses the managed checkout under %LOCALAPPDATA%\Omega\launcher-source
and pins the selected revision. It requests the MSVC x64/x86 component
and a Windows SDK when needed. Runner-only setup skips the .NET SDK.
Windows PowerShell must read hidden Git metadata when validating the checkout.

The original v1.5.0 launcher caps package manifests at 16 KiB. The shipped
runner manifests include the generated shaders and are larger. Install v1.6.0
by opening its standalone EXE once, then run Setup. v1.6.0 uses a manifest
limit derived from the maximum ZIP entry count and keeps validating each file.

Developer checkout updates still fast-forward the selected checkout.
Setup shows the installed runner's executable version and short build ID.
New runner builds use the same release version as the launcher. A Stable
check also offers the published build when a Nightly shares its version.
The runner card holds first-time setup, standalone repair, and the setup
log. System uses the same version label.
## Verification and open checks

**27 December.** The runner slot contains `licenses/OVERLAY-FONTS-OFL.txt`.
For new source builds, `Pack-OmegaRelease.ps1` combines that notice and the
runner licence in the existing ZIP entry `LICENSE`. Both source files must
match the slot receipt. The package manifest covers the combined bytes.
This keeps older launchers' exact file list. The published-runner option
passes the old package through unchanged. The offline compatibility check
is `scripts/tests/Test-RunnerLicense.ps1`.

For a failed storage move, keep both directories intact. The pending
request retains the source and destination and the next start retries
the move before opening storage. Checkout updates stop on tracked edits
and recheck after fetch. For a clean-machine setup, the stand-in installer
tests still need a real first-start check with missing build tools.

| Change | Evidence |
| --- | --- |
| Stable v1.6.0 standalone setup | Downloaded and verified both published assets. Installed the runner and its runtimes in isolated storage. v1.5.0 rejected the released ZIP's 27 KB manifest because its limit was 16 KiB. The fix verified every entry in that ZIP. |
| Managed checkout | Reproduced the hidden Git directory error in Windows PowerShell. The fixed helper validated a hidden directory and fetched the exact requested commit in an isolated checkout. |
| Pinned Stable rate-limit fallback | Repeated the query through GitHub's public release URL and verified the runner download against the digest on the asset page. |
| Automatic Stable updates | A launcher marked 1.6.0 inside a stand-in checkout updated itself and its runner to the public v1.7.0 in 33 seconds with no click, and reopened. With the launcher file locked, the update failed at its last step, the old launcher and runner slot stayed selected, and the next start did not try again. Nothing was installed with the switch off or when the version already matched Stable. |
| Nightly publication and CI | GitHub produced and published the 777892b3 prerelease. The 8c34ecb8 prerelease used a locally verified runner and launcher packaged from the exact commit. The runner-build job passed both its 32 tests and patch application. |
| Sandbox, version, and mods | The Nightly runner build returned 117 graphics catalog rows. Its Windows product version and the launcher's release version are both 1.6.0. The launcher passed 102 checks, including explicit settings and mod defaults. |

### Stable v2.1.0

Released 22 December 2026 from 88234b17: the launcher built on the owner's PC
and the runner file of v1.7.0, unchanged. The release has no source zip; its
notes link the runner source on the v1.7.0 release, which therefore has to
stay up. GitHub cannot build the runner because the upstream repository returns
403. Checked: 153 launcher tests, off-screen screenshots, and a v1.7.0
launcher updating to v2.1.0 in a scratch profile. v1.7.1 was never published.

### Stable v1.7.0

Released on 22 December 2026 from a596456f. The launcher, runner and source
ZIP are the files GitHub built for that commit's Nightly, and
`Launcher+Runner.zip` was put together from the same files. Checked in
isolated storage with the shipped files:

- Published digests, matching launcher and runner versions, shader cache
  revision 2, and 168 patches plus the upstream source in the source ZIP.
- A fresh setup from the bundle, a move of the runner folder followed by
  Repair, and the update of a v1.6.0 launcher from the public release.
- Installs of Kerosene 0.14.5-alpha, Meritline 1.7.0, VI-MP 0.3.6 and
  ReVIvedMP 0.1.169.
- Two starts on a copied Story save with a prepared shader cache: in the
  world after 96 s without mods and 106 s with Kerosene and Meritline loaded,
  no shader misses, no crash. With reflection tuning off the log has no
  "RT denoise" line.

Not checked: the multiplayer mods in a session, Omega
Quality in the game, and the first start on another PC. An offline Warm-up
stopped at its 7-minute limit while it was still making pipelines.
Update checks on Nightly have no fallback when GitHub's request limit is
reached; Stable has one from v1.7.0 on.

New profiles load Kerosene only in Sandbox when it is installed. Other
optional mods start off. Use Mods to turn on custom mods and multiplayer.
The offline simulation adjustment is opt-in in launcher Settings. Explicit stored settings take precedence.

The owner still needs to verify the menu caption and mode-specific loading
in gameplay. The clean-machine source fallback still needs one run on a
real clean PC. GitHub rejected an early attempt to tag
a commit whose workflow files differed from Main. Exact tags were created
for the affected builds. For future restricted commits, check for an
existing matching tag before asking for a scoped release credential.

### Nightly cache · 21 December 2026

| Commit | Runner inputs | Whole Nightly run | Result |
| --- | --- | ---: | --- |
| `8c34ecb8` | built | 13 min | published |
| `eb7e42e4` | same as an earlier build | 2 min | published |

The `eb7e42e4` build job took 1:13 against 7:53 to 12:13 for jobs that
built the runner, so the Rust build was skipped. That is read from the job
times. The tag points at the exact commit, both downloads match GitHub's
digests, and Stable's latest release stayed v1.6.0. The two failed
publishes of the day (`9e1e77b0`, `10a0f3ea`) failed after a complete build.
`10a0f3ea` was published afterwards. `9e1e77b0` has its tag and no release,
and can stay that way because newer builds replaced it.

### Source fallback with missing build tools

`scripts/Prepare-OmegaManagedSource.ps1` installs Git, the .NET 10 SDK, the
MSVC tools with a Windows SDK, and Rust. Two faults were found by reading it
against Microsoft's documentation and fixed:

- With Build Tools installed but without the C++ component, it started
  Microsoft's installer with `--passive` and the launcher's own rights.
  Microsoft does not offer that to standard users (exit code 740). The
  installer now asks for administrator approval itself.
- A declined prompt, a pending restart, a full drive or another running
  installation ended as "Get ready failed (exit code ...)". Each now says what
  to do. After a restart, Retry continues with the next missing tool.

`scripts/tests/Test-ManagedSource.ps1` checks 12 cases with stand-in
installers and changes nothing on the PC. The free-space estimate is shown
before the local build is confirmed, so nothing is installed before it.

- [Stable v1.7.0](https://github.com/NitricAcidDev/Omega-VI/releases/tag/v1.7.0)
- [Stable v1.6.0](https://github.com/NitricAcidDev/Omega-VI/releases/tag/v1.6.0)
- [Verified Nightly at 8c34ecb8](https://github.com/NitricAcidDev/Omega-VI/releases/tag/nightly-8c34ecb871d865446205c2518317b6f2b0ee5fd9)
- [Passing runner-build CI](https://github.com/NitricAcidDev/Omega-VI/actions/runs/50889033435/job/157080164935)

## Shader cache notice

Home links to **Warm-up** when the installed Runner NG was updated to a
higher `shaderCacheRevision`. Opening the page leaves the Start warm-up
button in the player's control. **Do it later** dismisses this revision and
keeps future revisions eligible. Completing a successful warm-up also clears
the notice. Fresh installs and cache-compatible updates leave Home alone.
The notice neither deletes caches nor changes their keys. Set
`OMEGA_SHADER_WARMUP_NOTICE=0` to hide it. Use a scratch local app-data root
and an `installed.json` with a newer revision to exercise the notice without
a game launch.

## Settings categories and quality presets

Settings uses two levels of navigation. Quality contains Picture, Lighting,
Reflections, Screen effects, Frame generation and Game quality. Its preset
picker and save controls are available throughout those tabs. Controls & HUD,
System and Advanced group the remaining sections.

Home and Settings → Quality each show one dropdown containing the
built-in and saved presets. Selecting an entry applies it and synchronizes
both dropdowns. The last entry, Add preset…, opens the save form under
Settings → Quality. Presets are list entries only, with no button rows. The applied preset is restored on launcher restart while its
settings match. A changed saved preset shows Current settings. Settings
search sits below the tabs.

The built-in presets are Max FPS, Performance, Balanced and Quality. Omega FPS
and Omega Quality (Experimental) were removed in 3.0.1; a player who had one
selected keeps those settings and sees Current settings. A new installation
with a compatible runner gets the title's automatic reflection settings and
Neural Rendering off, recorded as `default`; on an RTX card also Raw
reflections, Ray Reconstruction and Omega's tuning on, elsewhere those off.
Existing
choices and saved presets are kept. Applying a preset requires the game to be
closed.

After selecting a built-in tier, **Restore custom settings** uses
`quality-custom.json` to recover the previous mix. It keeps settings
edited independently after the preset and skips absent catalog rows.
Check both Home and Settings across a restart.

Since 30 December (`Web/PicturePresets.cs`), on RTX cards Performance, Balanced
and Quality set Raw reflections, Ray Reconstruction and Omega's tuning on, and
Max FPS sets them off. PS5 Pro sets Raw reflections on too. The tuning is two groups:

- the filter tuning: reflection tuning, longer history, history length 2 and
  chrome bias 0.6. The runner leaves it out while Raw reflections run, so it
  acts only when they are off;
- Omega graphics defaults: water reflections at 2048x1024, Medium sun shadows,
  Medium global illumination and two screen-space samples, each only where the
  player's own row is on Default.

The runner's own default for `raw_reflections` stays off: the launcher writes
the choice into the settings file F1 reads. Nothing is migrated: someone on an
older Balanced sees Current settings until they choose it again. Other cards
keep the earlier behaviour, where only Quality sets the filter tuning and Ray
Reconstruction and the next built-in preset puts them back to off. The frame
rate of the new presets has not been measured.

The launcher follows the runner's CPU-based recording-thread default unless
the player selects a fixed count in Advanced. Select 8 to reproduce the old
launcher behavior or **Title default (5)** to keep the game's own asynchronous
compute path available. This applies to story, shader preparation and ReVIvedMP.

A saved FPS preset from an older launcher upgrades at the next runner launch
when its old reflection settings still match. That upgrade captures the
existing model values, so Quality can restore them. A launcher dry run
verified this migration, the five-thread selection, and that a later manual
model edit was kept on the next launch.

A standalone WebView2 launcher fixture with the installed graphics catalog
verified reapplying the older FPS preset, applying it twice, then restoring
RR and NR after restarting and selecting Quality. The test verified that
native output, hardware RT and frame generation remained selected.

Saving a named preset captures the available graphics catalog values, output
resolution, hardware ray tracing selection and the launcher reflection
switches for the active player. Presets live in `quality-presets.json` in
that player's launcher state folder. The launcher restores supported graphics
values and clears overrides when the saved choice was the title default.

An isolated WebView2 test applied both built-in presets, saved and restored a
custom preset, confirmed that it survived reopening the launcher, applied it
from Home and removed it through the confirmation dialog. The preset restored
native scaling, output resolution, ray tracing and reflection tuning.
A follow-up WebView2 check verified one active option across both dropdowns,
that manually editing a saved preset clears the displayed selection, and
that search sits below the subtabs. No game was launched.

## PS5 Pro, Neural Rendering and the weather fix (22 December 2026)

PS5 Pro is a third choice beside Series X and Series S on Home, not a quality
preset. `Web/Backend.ProMode.cs` writes its list of graphics settings on top
of Series X, plus Ray Reconstruction and Reflex Boost on NVIDIA cards and Raw
reflections on RTX ones. The
player's earlier values are kept in `ps5-pro-restore.json` beside the profile's
settings; leaving PS5 Pro puts back each row that still holds the PS5 Pro
value. The confirmation names the extra video memory (about 1.1 GB, an upstream
estimate) and warns below 12 GB. Its frame-rate cost has not been measured.

Settings has a **Neural Rendering** tab. Rows come from the installed runner's
`graphics.tsv`: the 0.7.3 base has the switch and the resolution, the 0.9.0
base adds eight more. They are greyed out while the switch is off.

**Weather fix** (Settings, Screen effects) sets `LARP_WEATHER_FIX=1`. It is off
by default and has not been tried in game.

Settings are one list with headings, a single control column and larger,
brighter text. New runner rows are placed by `PREVIEW_SECTIONS` and grouped by
`PREVIEW_GROUPS` in `ui/app.js`.

Still open: a game test of these settings, measured costs, and a video memory
estimate built on those measurements. Upstream's switches that declare paid
editions as owned are deliberately not offered.

## Reflection and performance controls

Settings → Reflections shows ray-traced reflection tuning and history, reflection
and mirror quality, screen-space samples, water reflection width and height, and
water screen-space reflections. Each has one location in Settings. Lighting has
global illumination, sun shadows and the probe option. Picture has Ray
Reconstruction. Advanced has Wave32 shader exchange and the runner's graphics
default switches. Explicit quality values take precedence over those defaults.
Moving the controls preserves their saved keys and choices.

Ray-traced reflection tuning and Longer reflection history are off by default
since 22 December 2026, in the launcher and in the runner. Omega Quality
(Experimental) was removed in 3.0.1. The launcher now saves each choice
as `0` or `1`. An empty saved value comes from an older launcher, where it
meant on, and `Web/ReflectionTuning.cs` keeps it on. This also covers saved
custom presets.

The launcher build and an isolated WebView2 check passed. The Reflections tab
showed eight controls, and each of the 18 checked Settings controls appeared
once in its expected tab. No game was launched.

Settings → Advanced includes the three CPU resource-setup switches. Launch-time
switches apply to story, shader preparation and ReVIvedMP. Setting
an explicit runner default clears an inherited override for that setting only.
No reflection or FPS improvement is implied by exposing a switch.

## Current pickup — 14 December 2026

[The v658 launcher release](https://github.com/NitricAcidDev/Omega-VI/releases/tag/v658)
was built from `670eaec7` and contains the self-contained launcher executable
only; later Main commits update handoffs without changing that release. It adds a
persistent **Load ReVivedMP** switch to the Mods card; when off, the launcher
keeps the install and data but blocks **Host or join**. It also passes
`DARNER_MNK_BINDINGS` to the runner in ReVivedMP launches and labels shader
preparation **Omega Runner NG**. The launcher compiled successfully; no runner
was rebuilt or gameplay-verified for this release.

The owner says input still behaves the same in game. Avoid treating the UI
switch or a successful compile as a controls fix. See `docs/current-issues.md`
for the live verification requests. The launcher-side binding handoff changed
in `Web/Backend.RevivedMp.cs`; key routing is diagnosed in `runner/source`.

For FPS work, the launcher has no new measurements in
v658; use `docs/performance.md` and `AGENTS.md`'s Series X target and benchmark
rules. Read `HANDOFF.md` for the full continuation plan.

The launcher layout below describes the architecture and remains useful, but
the old dated “upstream preview” notes may not reflect the latest release state.

State on 5 December 2026 (after the launcher rebrand). This is written for a
session picking up the launcher with no other context. The runner side is in
[runner.md](runner.md).

## Runner NG preview, 12 December (history)

The optional preview lived in `Web/Backend.Runner.cs`. See
[the runner](runner.md) for build and storage. The notes below are the
12 December preview layout, not the current single-runner launcher. The standard launcher's
Home button opens a separate copy called the former preview launcher copy.
The filename determines runner selection, updates, and the launcher
settings directory. The preview has independent controller, prompt,
and cache settings. An overridden cache folder is shared between
Warm-up and gameplay inside its own `omega-runner-cache` subdirectory.
The preview shares Omega’s Windows job-based CPU and memory caps.
These apply only to gameplay and default to Off. The preview also has its own Streamline folder override. Clearing it uses the SDK installed in the active preview slot. The preview uses a one-time
save import and separate progress thereafter. Verify the first start
against the existing checkpoint before changing the default. The F1 and
launcher rows come from the same native catalog. Check a live change in
F1, close normally, and reopen the graphics section in Settings to
verify the round trip. Choose a resolution in F1, verify the launcher
shows it after exit, then check the effective dimensions at the next
start. The launcher passes that value in `LARP_RESOLUTION`. Test
`Title default` too, which should remove the override. The preview
and Standard have separate console selection, upscaling, RT and output settings. Every category in Settings is a
tab. The search field filters the active category. The two upstream
tabs are available whenever the preview is installed. Advanced quality
sets only the rows that expose all four named tiers. Title default
clears the overrides for those same rows. Their rows
use the standard launcher control. The runner catalog includes
known defaults. After the game applies its settings for the
first time on a run, the runner saves the title values F1 read.
The launcher keeps these readings separate by game executable
and console. An unseen title default is labeled “read in game.”

## Ground rules from the owner

- Push straight to `Main` (capital M). No pull requests. Fetch and rebase
  first, because several sessions push.
- Author commits with the checkout's configured git identity.
  Never rewrite pushed commits.
- `<repo>` is a checkout other sessions share. Stage explicit paths
  only. Never `git commit -a` and never a bare `git stash`. Use your own
  worktree for edits (this work was done in a worktree `<new-launcher>`, branch
  `new-launcher`, pushed with `git push origin HEAD:Main`).
- Every script or command must exit on its own: hidden, non-interactive,
  with a timeout. No `-NoExit`, no `Read-Host`, no `pause`. The owner once had 20
  terminals left open and does not want that again.
- Don't launch the game while the owner plays. Don't run the runner build or any
  third-party release exe without the owner's OK.
- The look (the owner asked for it on 22 December 2026): a top bar with upright
  section names (no italics or all-capital headings: the owner had them removed), a launch bar along the bottom of every page, and
  themes picked by the swatches in Settings (`data-theme` in `ui/app.css`,
  remembered in the page's local storage; `classic` is the earlier purple and
  teal). Colours come from the theme variables. Don't restyle again unasked.

## What the launcher is

`tools/omega-launcher` is a .NET 10 WinForms exe, `Omega Launcher.exe`. It
starts Omega's only runner, from a slot in `%LOCALAPPDATA%\Omega\Omega-RunnerNG`
(built from Vodka, GPL-3.0); there is no runner choice. It has two front ends:

- **The web launcher (default):** a WebView2 page in a WinForms window. Its
  files, `ui/index.html`, `app.css`, `app.js` and `catalog.js`, are embedded
  as resources and served at `https://omega.local/` by
  `Web/WebLauncher.cs` (`ServePage`). The page talks to C# through a JSON
  bridge: the page calls `run(cmd, args)`, and C# replies or pushes events
  such as `state`, `values`, `toast` and `confirm`.
- **The simple window:** a small WinForms window (`Program.cs`) shown only
  when the WebView2 runtime is missing or fails to start. It offers Install
  WebView2, Try again and Open logs. The old classic window, with its own
  settings and runner choice, is gone.

### Files

| File | What it holds |
|---|---|
| `Program.cs` | `Launcher` class: paths (`StateDir`, `StateFile`, `RunnerDir`, `RunnerExe`, `RunnerMark`, `RunnerHome`), `RunnerProcessNames`, the `Settings` record, `FrameLimits`/`DlssModes`/`FrameMultipliers`, the simple window |
| `Runner.cs` | `NewRunnerNotice` (first start of a new runner build) |
| `SystemCheck.cs` | The System check's checks (`CollectChecks`) |
| `Updater.cs` | `UpdateScript`: the PowerShell update and repair script, plus `BuiltVersion` and `BuiltCommit` |
| `Web/WebLauncher.cs` | WebView2 host, resource serving, the bridge (`Receive`, `Post`, `OnUi`), test switches |
| `Web/Backend.cs` | Commands (`Handle`), settings read and write (the runner's settings file), Launch, shader preparation, Open, the runner mirror |
| `Web/Backend.System.cs` | System checks and fixes, versions and updates (`CheckForUpdates`, `StartUpdate`, `ForceUpdate`, `VerifyFiles`, `DropBrokenRemoteHeads`), get-dlss |
| `Web/Backend.Warmup.cs` | Warm-up page state: speed, time left, free RAM, recent runs, the runner `warm-up.json` progress and cancel |
| `ui/catalog.js` | Every setting: sections, keys, choices, defaults, help, tooltips (`TIPS`, `NEEDS_TEXT`), `PRESETS`, `HIDDEN_ITEMS` |
| `ui/app.js` | Rendering: pages, rows, drop-downs, the Game settings card, tooltips, dialog, Warm-up page, updates |
| `build.ps1` | Draws the icon (`obj/launcher.png`, `obj/omega.ico`), bakes `OmegaVersion` (commit count) and `OmegaCommit`, then publishes to `target/omega-launcher` |

## Where things are stored

- `%LOCALAPPDATA%\Omega\launcher-ng\settings.json` (profile 1): the `Settings` record
  (game folder, DLSS, frame generation, frame limit, cache and Streamline
  folders, ShowPowerShell and so on). Fields of older launchers (`Nvidia`,
  `DarnerRunner`, `LowMemory`, `UnifiedTuning` and the like) are ignored on
  read. Logs go in the same folder:
  `game-stdout.log`, `game-stderr.log`, `shader-stdout.log`,
  `shader-stderr.log`, `warmup-runs.json`, `updated.txt` and `dry-run.txt`.
- `%LOCALAPPDATA%\Omega\settings.ini` (profile 1): the runner's graphics
  settings, shared with F1. Other profiles keep their own copy under
  `profiles\<n>`.
- `%LOCALAPPDATA%\Omega\launcher-ng\runner-preferences.txt`: launcher keys
  shared with F1. The page calls a line `OMEGA_X` and the file holds it as
  `DARNER_X`; `DirectRunnerKey` keys (`DARNER_MENU_RT`, `DARNER_MNK`,
  `DARNER_MOUSE_SENS`, `DARNER_MOUSE_INVERT_Y`) keep their file names on
  the page. The launcher keeps comments and line order and reads F1's
  changes back, so both stay in step. `F1_` rows live in folders.txt and
  `BIND_` rows in bindings.ini (`Backend.F1.cs`). The runner's home for logs
  is still `%LOCALAPPDATA%\Omega\darner`.

## Pages (web launcher)

- **Home:** status card (system check summary), game folder, the Game
  settings card, Quick settings, and the Launch bar.
  - The Game settings card has Profile, a Series X/S switch, a Resolution
    preset and Ray tracing. Profile is the same control as Settings →
    Picture → Profile: F1's presets (`OMEGA_MENU_PRESET`, `F1_PRESETS` in
    app.js, menu.rs `PRESETS`), which set the console, resolution, DLSS,
    ray tracing, light estimates and texture quality. A hand change to one
    of those rows writes `custom`, as F1 does. A Resolution preset sets
    console, `MENU_RES` and DLSS (`PRESETS` in catalog.js and
    `ApplyPreset` in C#). Recommended settings pick a preset from the
    primary monitor and the card's memory.
  - DLSS sits beside Profile on Home and in Quick settings, and Output
    resolution in Quick settings: the same virtual items (`__dlss`,
    `__output`) as Settings → Picture. DLSS lists each mode with the size
    it really renders at for the console and output (app.js `takenMode`,
    after run.rs, streamline plan.rs and native_1440p.rs); on Series S it
    also writes F1's Series S resolution, and Series X's 1080-line scene at
    1440p is its "Off" choice (`off-1080`, MENU_RES=1080to1440).
- **Settings:** every catalog section, with search, section chips, a
  reset button per row, tooltips and folder pickers (data, shader cache,
  pipeline, Streamline).
  - A row is greyed out when its `needs` (a flag of `state.enabled`) is
    not met.
- **Mods:** install, update and switch each mod.
- **Warm-up:** shader preparation.
  - Start/Cancel button, a segmented progress bar showing done/total and
    percent, speed, time left, free RAM, Show log, and the last 20 runs.
  - While a run is going, its percent shows under the tab and in a small
    card in the top bar.
  - The launcher runs `play.ps1 -PrepareShadersOnly` hidden and polls
    `%LOCALAPPDATA%\Omega\darner\logs\warm-up.json` each second (format 1:
    state, step/steps, stepName, done, total, perSecond, secondsLeft). It
    ignores a file older than run. Cancel creates `warm-up.json.cancel`
    (a stale one is deleted at start), and the process is killed if it
    still runs 6 s later. Show log opens `warm-up.json.log`.
- **System:** an Updates card at the top (Check for updates, Repair, Force
  update, Update now/Rebuild), then the PC checks with one-click fixes.
- **About:** the same Updates card, both icons (launcher and runner), and
  credits. The README holds the full list: the runner is built from Vodka
  (GPL-3.0); the earlier Darner-based runner is history.

The version number (top right) is a button. It opens System and
checks for updates, and it shows a dot when an update is waiting.

## Launching

The page commands `launch` and `shaders` call `LaunchPreview` in
`Web/Backend.Runner.cs`. Despite the historical method name, this is the
single runner path. It resolves the selected slot and prepares a process
in its directory. The play command uses `run` with the selected console.
Warm-up uses `prepare-shaders` with `--pipelines`. Launch options are
set on the child process, including cache, Streamline and resolution.
Optional process limits wrap gameplay in a launcher worker.

For startup failures check the selected slot, the Streamline DLLs,
the launcher's game logs and the effective launch environment.
`scripts/play.ps1` is a legacy checkout marker. Its former switches no
longer describe what the launcher sends.

## Updates, Repair, Force update

- **Checking:** at start and every 5 minutes while the launcher is open,
  quietly (`updateTimer`, `CheckForUpdates(quiet: true)`). It runs
  `git fetch` and then `rev-list --count HEAD..@{u}`, both hidden with
  timeouts. The Home pill and the rail dot update live.
- **Update now:** `StartUpdate` calls `UpdateWindow.Start`
  (`Web/UpdateWindow.cs`). It copies the launcher exe to
  `%TEMP%\omega-update-<id>\` and starts that copy with `--update`, then
  closes the launcher. Because the copy runs outside
  `target\omega-launcher`, the launcher there can be rebuilt and replaced
  while the update window is open. The window (`ui/update.html`,
  `update.css`, `update.js`, in the launcher's look) runs `UpdateScript`
  with `-Ui`, hidden (no console window), and reads its `@@` lines:
  `step`, `progress`, `finish`, `log`, `ok` and `fail`. It shows the
  overall bar (each step weighted, the runner build is 80 %), the
  current step and its detail (the cargo crate count), the step list,
  the time taken and a folded live log. The script:
  - waits for the launcher to close and checks that the game is closed
  - stops if tracked work changed, checking again after fetch
  - pulls
  - builds and installs the runner (`scripts\Build-OmegaRunner.ps1`)
  - builds the launcher (`Build-Omega.ps1 -LauncherOnly`)

  On success the window opens the new launcher after 5 s, or at once from
  its button. On failure it opens the log and offers Retry, Open the
  launcher and Open log file. Closing the window, after it asks, stops
  the build and opens the launcher. Each launcher start deletes earlier
  copies from `%TEMP%`. Without WebView2 the script runs in its own
  console window as before, reopens the launcher, and closes by itself
  (after 4 s on success, after 60 s on failure). To check the look
  without building, run
  `"Omega Launcher.exe" --update --demo running|ok|failed`, optionally with
  `--screenshot <png>`.
- **Force update:** asks first, then rebuilds a clean checkout
  even when it is up to date.
- **Repair:** `VerifyFiles`.
  - It first removes a remote's broken HEAD pointer
    (`DropBrokenRemoteHeads`; `refs/remotes/upstream/HEAD` pointing at a
    missing branch made every check fail).
  - Then it runs `git fsck --connectivity-only` and `git status`.
  - It checks that the runner (`omega.exe` and its install mark) and the
    launcher exist, and counts waiting commits.
  - Finally it offers Repair, which also requires a clean checkout.

## Build, install, test

Run these from the worktree:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\tools\omega-launcher\build.ps1
```

That builds to the worktree's own `target\omega-launcher`. Use
`-OutputDirectory` for a scratch copy. Follow the owner's install
instructions separately and keep the active launcher and its backups
intact during checks.

For launcher tests use separate state and runner settings folders:

- Environment variables:
  - `OMEGA_LAUNCHER_STATE` (folder for settings.json and logs)
  - `OMEGA_LAUNCHER_DARNER_FILE` (stands in for the profile's settings folder)
  - `OMEGA_LAUNCHER_DRY_RUN=1` (writes the prepared command to
    dry-run.txt instead of launching)
- Arguments: `--screenshot <folder> home,settings,warmup,system,about
  --size 1280x800 --eval "<js>"`. Pages are comma-separated, and `x`
  means "don't navigate". The window is off-screen, saves the PNGs and
  exits. `--devtools` is also available.

CI checks file types through `xtask/src/policy.rs`, which already allows
html, css and js. A new file type needs adding there.

## Private copies, paths and uncommitted work

Read `git worktree list` and `git status` before editing. Other sessions
may be working in the shared checkout. Use a separate worktree and leave
their branches and files alone. The launcher resolves the folder from
`%LOCALAPPDATA%\Omega\Omega-RunnerNG\current.txt` and checks the slot
name before opening `omega.exe`. Installer receipts are `installed.json`.
See [the storage and lock rules](../AGENTS.md) before building or testing.

## Already done: don't redo

- The web launcher, simple fallback window, settings catalog, tooltips, profiles
  and presets, and Series X 1080p presets (1b455a0f to 619a0df7).
- Updates on System and About, the 5-minute background check, Force
  update, and the update window closing by itself (fcdda23a, adb07f1a,
  386f3f4c).
- The Repair false alarm (94cf8612). The broken
  `refs/remotes/upstream/HEAD` is already gone from `<repo>`.
- The first-run 30 FPS cap (cb25ea70).
- The Warm-up page, including the runner progress and cancel (269ba375), the
  previous look restored (c4ec46af), and the runner settings mirror
  (9d3048d2).
- The rebrand: one runner, `OMEGA_` page keys, no classic window (5 Dec).

## Known issues and loose ends

- The update window is visible on purpose, because the launcher is closed
  while it runs. It closes itself.
- The renderer and visual bugs (flicker, black textures, water, mirrors,
  FPS) belong to the runner threads, not to the launcher.

## Ideas not done yet

- Run the first-launch shader preparation automatically for each runner
  version (AGENTS.md, Foxhound checklist), with a Getting ready dialog
  that reuses the Warm-up page.
- Player profiles shipped: Home has four slots (`PlayerProfiles.Count`).
