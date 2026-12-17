# Build Omega's runner from its upstream source in this repository (third_party/runner) with
# Omega's scripts/runner-*.patch files, and install it as %LOCALAPPDATA%\Omega\runner\omega.exe.
# The upstream source is Darner (git.gtahub.st/TrustNo1/Darner, GPL-3.0); see CREDITS.md.
param(
    [string]$SourceDir,
    [switch]$BuildOnly,
    [switch]$IfChanged,
    [switch]$OptimizedBuild,
    # Thin LTO for the last step instead of fat: on a 4-core test machine (6 December) the final
    # step took 89 s instead of 257 s and a build from scratch 3.4 min instead of 6.2. Its effect
    # on FPS is not measured yet, so it is opt-in and builds in a cache of its own
    # (darner-target-thin), and the build name says "thin LTO". Make it the default only after
    # a bench of the same save shows the same gameplay FPS and 1 % low.
    [switch]$ThinLto,
    # By default the compiler may use AVX2 and the rest of x86-64-v3 in all of the runner, as
    # the upstream runner builds, not only in the few places that ask the processor at run time. The
    # game's own code needs AVX2, so every processor that runs it has them. -BaselineCpu builds
    # without, to compare, in a cache of its own, and the build name says "baseline CPU".
    [switch]$BaselineCpu
)

$ErrorActionPreference = 'Stop'
$git = (Get-Command git -CommandType Application -TotalCount 1 -ErrorAction Stop).Source
# Git and cargo write progress to stderr. Handle their status explicitly on Windows PowerShell.
function Invoke-CheckedNative {
    param([string]$Command, [string[]]$Arguments, [string]$Failure)
    $ErrorActionPreference = 'Continue'
    & $Command @Arguments
    if ($LASTEXITCODE -ne 0) { throw $Failure }
}
try { [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false) } catch { }
$repo = Split-Path $PSScriptRoot -Parent
# Omega's files (and this build's source and cache) are in %LOCALAPPDATA%\Omega: brought over once.
& (Join-Path $PSScriptRoot 'Move-OmegaStorage.ps1')
# The upstream release v2026.12.04.01 (5 December 2026).
$commit = '9b288a707e4a0e0ced054d53d7da00178c9d0a59'
$release = 'v2026.12.04.01'
$target = Join-Path $env:LOCALAPPDATA 'Omega/runner'
$active = Join-Path $target 'omega.exe'
$pending = Join-Path $target 'omega.next'
$mark = Join-Path $target 'omega-runner-v1'
$runnerInputs = @('third_party/runner', 'scripts/runner-*.patch', 'scripts/Build-OmegaRunner.ps1',
    'scripts/New-OmegaIcon.ps1', 'scripts/Move-OmegaStorage.ps1', 'branding/omega.png')
$runnerCommit = (& $git -C $repo log -1 --format=%H HEAD -- @runnerInputs)
if ($LASTEXITCODE -or !$runnerCommit) { throw 'Could not identify the runner source revision.' }
$omegaCount = & $git -C $repo rev-list --count $runnerCommit
$omegaCommit = & $git -C $repo rev-parse --short=7 $runnerCommit
$buildName = "Omega V$omegaCount ($omegaCommit)"
$localInputs = @(& $git -C $repo status --porcelain --untracked-files=all -- @runnerInputs)
if ($LASTEXITCODE -ne 0) { throw 'Could not check the runner source for local changes.' }
if ($localInputs.Count) { $buildName += ' modified' }
if ($ThinLto) { $buildName += ' thin LTO' }
if ($OptimizedBuild) { $buildName += ' single codegen unit' }
if ($BaselineCpu) { $buildName += ' baseline CPU' }
$receipt = @(Get-Content -LiteralPath $mark -ErrorAction SilentlyContinue)
if ($IfChanged -and !$BuildOnly -and !$SourceDir -and !$localInputs.Count -and
    $receipt.Count -eq 4 -and $receipt[0] -eq $commit -and $receipt[1] -eq $buildName -and
    $receipt[2] -eq $runnerCommit -and (Test-Path -LiteralPath $active -PathType Leaf) -and
    (Test-Path -LiteralPath (Join-Path $target 'omega-icon.png') -PathType Leaf) -and
    !(Test-Path -LiteralPath $pending)) {
    $installedHash = Get-FileHash -LiteralPath $active -Algorithm SHA256 -ErrorAction SilentlyContinue
    if ($installedHash -and $installedHash.Hash -eq $receipt[3]) {
        Write-Host "Runner already current ($buildName)"
        return
    }
}
$cargo = (Get-Command cargo -CommandType Application -TotalCount 1 -ErrorAction Stop).Source
# The upstream source is part of this repository: third_party/runner is the release above as it
# was published, less its two pictures (docs/runner.md), so a build downloads nothing.
# $vendoredTree is that folder as git stores it; a copy that differs from it by one byte is
# refused, since Omega's changes belong in scripts/runner-*.patch. Only a checkout without the
# folder fetches the release from $origin.
$vendored = Join-Path $repo 'third_party/runner'
$vendoredTree = 'b997374a321971d6d817c640c57aa7fcc0f1a358'
$origin = 'https://git.gtahub.st/TrustNo1/Darner.git'
if (!$SourceDir) {
    $SourceDir = Join-Path $env:LOCALAPPDATA ('Omega/darner-source-' + $commit.Substring(0, 8))
}
$env:GIT_TERMINAL_PROMPT = '0'
$fromRepo = Test-Path -LiteralPath (Join-Path $vendored 'Cargo.toml')

if (!(Test-Path -LiteralPath (Join-Path $SourceDir '.git'))) {
    if ($fromRepo) {
        $null = [IO.Directory]::CreateDirectory($SourceDir)
        Invoke-CheckedNative $git @('-C', $SourceDir, 'init', '--quiet') "Could not make the runner source folder $SourceDir."
    } else {
        Invoke-CheckedNative $git @('-c', 'credential.helper=', 'clone', '--no-checkout', $origin, $SourceDir) `
            "Could not clone the runner source from $origin."
    }
    [IO.File]::WriteAllText((Join-Path $SourceDir '.git/omega-darner-source'), "Managed by Omega's Build-OmegaRunner.ps1: moved to the upstream release $commit with Omega's patches at every build.`n")
}
if (!(Test-Path -LiteralPath (Join-Path $SourceDir '.git/omega-darner-source'))) {
    throw "$SourceDir is not a source folder this script made; pass an empty -SourceDir or delete it."
}
$gitDir = (Resolve-Path -LiteralPath (Join-Path $SourceDir '.git')).Path
# Commits this script makes have fixed names and dates, so the same tree makes the same commit
# at every build. Git reads its index and the commit's names from these variables.
$gitVariables = 'GIT_INDEX_FILE', 'GIT_AUTHOR_NAME', 'GIT_AUTHOR_EMAIL', 'GIT_AUTHOR_DATE', 'GIT_COMMITTER_NAME', 'GIT_COMMITTER_EMAIL', 'GIT_COMMITTER_DATE'
function Use-FixedCommitNames {
    $env:GIT_AUTHOR_NAME = 'Darner'; $env:GIT_COMMITTER_NAME = 'Omega VI'
    $env:GIT_AUTHOR_EMAIL = 'darner@invalid'; $env:GIT_COMMITTER_EMAIL = 'omega@invalid'
    $env:GIT_AUTHOR_DATE = '2026-12-03T00:00:00Z'; $env:GIT_COMMITTER_DATE = '2026-12-03T00:00:00Z'
}
$saved = @{}
foreach ($name in $gitVariables) { $saved[$name] = [Environment]::GetEnvironmentVariable($name) }
if ($fromRepo) {
    # The repository's copy goes into the source folder's own store through an index of its own.
    $index = Join-Path $gitDir 'omega-vendored-index'
    try {
        [IO.File]::Delete($index)
        $env:GIT_INDEX_FILE = $index
        Invoke-CheckedNative $git @("--git-dir=$gitDir", "--work-tree=$vendored", 'add', '--all', '.') "Could not read $vendored."
        $tree = (& $git "--git-dir=$gitDir" write-tree)
        if ($LASTEXITCODE -or $tree -ne $vendoredTree) {
            throw "third_party/runner is not the upstream release $release as vendored (tree $tree, expected $vendoredTree). Put Omega's changes in scripts/runner-*.patch and restore the folder from git."
        }
        Use-FixedCommitNames
        $base = (& $git "--git-dir=$gitDir" commit-tree $vendoredTree -m "Darner $release ($commit) as vendored in Omega VI")
        if ($LASTEXITCODE -or !$base) { throw 'Could not record the vendored runner source.' }
    } finally {
        foreach ($name in $saved.Keys) {
            if ($null -eq $saved[$name]) { Remove-Item -LiteralPath "Env:$name" -ErrorAction SilentlyContinue }
            else { [Environment]::SetEnvironmentVariable($name, $saved[$name], [EnvironmentVariableTarget]::Process) }
        }
        [IO.File]::Delete($index)
    }
} else {
    & $git -C $SourceDir rev-parse --verify --quiet "$commit^{commit}" | Out-Null
    if ($LASTEXITCODE) {
        Invoke-CheckedNative $git @('-c', 'credential.helper=', '-C', $SourceDir, 'fetch', '--tags', $origin) `
            "Could not fetch the runner source from $origin."
    }
    $base = $commit
}

# One build cache for every upstream release. Each release has a source folder of its own, and
# a cache inside it started empty: the update to v2026.12.04.01 compiled every crate again.
# The first build with the shared cache takes over the newest release's cache, when no build
# is using it.
$cacheName = 'darner-target'
if ($ThinLto) { $cacheName += '-thin' }
if ($BaselineCpu) { $cacheName += '-baseline' }
$targetDir = Join-Path $env:LOCALAPPDATA "Omega/$cacheName"
if (!$ThinLto -and !$BaselineCpu -and !(Test-Path -LiteralPath $targetDir)) {
    $previous = Get-ChildItem -Directory -Path (Join-Path $env:LOCALAPPDATA 'Omega') -Filter 'darner-source-*' -ErrorAction SilentlyContinue |
        ForEach-Object { Join-Path $_.FullName 'target' } |
        Where-Object { Test-Path -LiteralPath (Join-Path $_ 'release') } |
        Sort-Object { (Get-Item -LiteralPath $_).LastWriteTime } -Descending | Select-Object -First 1
    if ($previous) {
        try {
            [IO.Directory]::Move($previous, $targetDir)
            Write-Host "Build cache moved from $previous"
        } catch {
            Write-Host "Build cache starts empty ($previous is in use)."
        }
    }
}
$null = [IO.Directory]::CreateDirectory($targetDir)
# Use the original Omega runner icon for both the executable and the game window.
$iconDir = Join-Path $targetDir 'omega-icon'
$runnerIcon = Join-Path $repo 'branding/omega.png'
& (Join-Path $PSScriptRoot 'New-OmegaIcon.ps1') -Folder $iconDir -ImagePath $runnerIcon

# Omega's changes, in name order, and the icon make a tree of their own in the source folder's
# store (an index of its own, as above), and the folder moves to that tree with one checkout.
# Git writes only the files that differ from the last build, so cargo compiles again only the
# crates whose files changed. Resetting the folder to the release and applying every patch to it
# at every build rewrote every patched file, the locales (watched by darner-core's build script,
# which every crate depends on) and the icon, and every crate was compiled again each time.
$index = Join-Path $gitDir 'omega-patched-index'
# By their number, then name: runner-100 comes after runner-99 (a sort by name put it before runner-11).
$patches = Get-ChildItem -LiteralPath $PSScriptRoot -Filter 'runner-*.patch' |
    Sort-Object { if ($_.Name -match '^runner-(\d+)') { [int]$Matches[1] } else { [int]::MaxValue } }, Name
try {
    [IO.File]::Delete($index)
    $env:GIT_INDEX_FILE = $index
    Invoke-CheckedNative $git @('-C', $SourceDir, 'read-tree', $base) "Could not read the runner source $release."
    foreach ($patch in $patches) {
        Invoke-CheckedNative $git @('-C', $SourceDir, 'apply', '--cached', '--whitespace=nowarn', '--', $patch.FullName) `
            "Could not apply $($patch.Name) to the runner source $commit."
        Write-Host "Applied $($patch.Name)"
    }
    $icon = (& $git -C $SourceDir hash-object -w -- (Join-Path $iconDir 'omega.ico'))
    if ($LASTEXITCODE -or !$icon) { throw 'Could not add the Omega icon to the runner source.' }
    Invoke-CheckedNative $git @('-C', $SourceDir, 'update-index', '--add', '--cacheinfo', "100644,$icon,apps/darner/darner.ico") 'Could not add the Omega icon to the runner source.'
    $tree = (& $git -C $SourceDir write-tree)
    if ($LASTEXITCODE -or !$tree) { throw 'Could not record the patched runner source.' }
    Use-FixedCommitNames
    $patched = (& $git -C $SourceDir commit-tree $tree -p $base -m "Darner $release with Omega's runner patches")
    if ($LASTEXITCODE -or !$patched) { throw 'Could not record the patched runner source.' }
} finally {
    foreach ($name in $saved.Keys) {
        if ($null -eq $saved[$name]) { Remove-Item -LiteralPath "Env:$name" -ErrorAction SilentlyContinue }
        else { [Environment]::SetEnvironmentVariable($name, $saved[$name], [EnvironmentVariableTarget]::Process) }
    }
    [IO.File]::Delete($index)
}
# The folder is this script's: anything else in it (a change of one's own, a file left behind,
# or a folder from before, at the release with the patches applied on top) goes back to the
# patched tree. When nothing changed, nothing is checked out, so the build scripts that watch
# the folder's git files (darner-gpu's) do not run again either.
$head = (& $git -C $SourceDir rev-parse --verify --quiet HEAD)
$local = (& $git -C $SourceDir status --porcelain --untracked-files=all)
if ($head -ne $patched -or $local) {
    Invoke-CheckedNative $git @('-C', $SourceDir, 'checkout', '--force', '--quiet', '--detach', $patched) "Could not check out the patched runner source."
    Invoke-CheckedNative $git @('-C', $SourceDir, 'clean', '-fd', '--quiet') "Could not clean the managed runner source folder."
    Write-Host 'Runner source updated'
} else {
    Write-Host 'Runner source unchanged'
}
if ((& $git -C $SourceDir rev-parse HEAD) -ne $patched) { throw "The runner source is not at $release with Omega's patches." }

$old = @{ RunnerName = $env:DARNER_BUILD_NAME; Name = $env:OMEGA_BUILD_NAME; Footer = $env:OMEGA_MENU_FOOTER; Lto = $env:CARGO_PROFILE_RELEASE_LTO; Units = $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS; Flags = $env:RUSTFLAGS; EncodedFlags = $env:CARGO_ENCODED_RUSTFLAGS }
Push-Location $SourceDir
try {
    # Only the executable consumes the changing label. A fixed library label also
    # keeps the GPU build script from watching the managed checkout's HEAD.
    $env:DARNER_BUILD_NAME = 'Omega'
    $env:OMEGA_BUILD_NAME = $buildName
    $env:OMEGA_MENU_FOOTER = "GITHUB.COM/NITRICACIDDEV/OMEGA-VI  V$omegaCount"
    # Fat LTO always: the program is optimised as one unit at the end. Before that, each crate
    # compiles in 16 units on every core instead of one (upstream's diag profile does the same;
    # its notes say fat LTO still optimises the whole program). -OptimizedBuild keeps upstream's
    # single unit.
    $env:CARGO_PROFILE_RELEASE_LTO = $(if ($ThinLto) { 'thin' } else { 'fat' })
    $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = $(if ($OptimizedBuild) { '1' } else { '16' })
    if (!$BaselineCpu) {
        # CARGO_ENCODED_RUSTFLAGS would win over RUSTFLAGS.
        $env:CARGO_ENCODED_RUSTFLAGS = $null
        $env:RUSTFLAGS = "$($old.Flags) -C target-cpu=x86-64-v3".Trim()
    }
    Invoke-CheckedNative $cargo @('build', '--release', '--locked', '--timings', '-p', 'darner', '-p', 'omega-nvngx', '--target-dir', $targetDir) 'The Omega runner build failed.'
} finally {
    $env:DARNER_BUILD_NAME = $old.RunnerName
    $env:OMEGA_BUILD_NAME = $old.Name
    $env:OMEGA_MENU_FOOTER = $old.Footer
    $env:CARGO_PROFILE_RELEASE_LTO = $old.Lto
    $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = $old.Units
    $env:RUSTFLAGS = $old.Flags
    $env:CARGO_ENCODED_RUSTFLAGS = $old.EncodedFlags
    Pop-Location
}
Write-Host "Built $buildName"
if ($BuildOnly) { return }

# %LOCALAPPDATA%\Omega\runner\omega.exe; a running game finishes its session (omega.next).
$null = [IO.Directory]::CreateDirectory($target)
$running = Get-Process omega -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $active }
$install = if ($running) { $pending } else { $active }
$stage = Join-Path $target ('.omega-install-' + [Guid]::NewGuid())
try {
    # runner-108 names the program omega.exe in every build (never darner.exe).
    [IO.File]::Copy((Join-Path $targetDir 'release/omega.exe'), $stage)
    if ([IO.File]::Exists($install)) { [IO.File]::Replace($stage, $install, [NullString]::Value) }
    else { [IO.File]::Move($stage, $install) }
    if ($running) { Write-Output 'The update will be installed at the next launch.' }
    else {
        [IO.File]::Delete($pending)
        # The symbols beside the program, for DARNER_PROFILE=1's names (runner-147); a running
        # game keeps the old ones until the next build, and dbghelp then finds the build's own.
        $pdb = Join-Path $targetDir 'release/omega.pdb'
        if ([IO.File]::Exists($pdb)) { Copy-Item -LiteralPath $pdb -Destination (Join-Path $target 'omega.pdb') -Force }
    }
} finally { [IO.File]::Delete($stage) }
# omega_nvngx.dll beside the program: the calls into NVIDIA's neural rendering model, which the
# player supplies (runner-191). A game using it keeps it loaded: then the next build installs it.
try { Copy-Item -LiteralPath (Join-Path $targetDir 'release/omega_nvngx.dll') -Destination (Join-Path $target 'omega_nvngx.dll') -Force -ErrorAction Stop }
catch { Write-Host "omega_nvngx.dll not replaced (in use?): $($_.Exception.Message)" }
Copy-Item -LiteralPath (Join-Path $iconDir 'launcher.png') -Destination (Join-Path $target 'omega-icon.png') -Force
$installHash = (Get-FileHash -LiteralPath $install -Algorithm SHA256).Hash
[IO.File]::WriteAllText($mark, "$commit`n$buildName`n$runnerCommit`n$installHash`n")
Write-Host "Installed $install"

# A new omega.exe's first run with frame generation could stay at about 14 fps (runner-80 then
# restarts the game once). The build runs the new omega.exe once with DLSS frame generation for
# about three seconds in a small window of its own (`upscaler-check --device --present`), so the
# player's first start is not the program's first run with frame generation. Best effort: left
# out while any omega.exe or darner.exe runs (NitricAcidDev may be playing) or without the DLSS files,
# done once per build (a mark per omega.exe hash, warmed\first-run-<hash>, so a rebuild with
# nothing new does not open it again), never fails the build; it closes by itself after about
# three seconds (stopped after 60 s at most). Its lines go to logs\omega-first-run.log.
$gameRunning = Get-Process omega, darner -ErrorAction SilentlyContinue
if (!$gameRunning) {
    $streamline = Join-Path $env:LOCALAPPDATA 'Omega/nvidia-sdk/Streamline/bin/x64'
    $runnerHome = Join-Path $env:LOCALAPPDATA 'Omega/darner'
    $runnerHash = (Get-FileHash -LiteralPath $active -Algorithm SHA256).Hash.Substring(0, 16).ToLowerInvariant()
    $firstRunMark = Join-Path $runnerHome "warmed/first-run-$runnerHash"
    if ((Test-Path -LiteralPath (Join-Path $streamline 'sl.interposer.dll') -PathType Leaf) -and
        !(Test-Path -LiteralPath $firstRunMark -PathType Leaf) -and
        !(Test-Path -LiteralPath (Join-Path $runnerHome "warmed/omega-$runnerHash") -PathType Leaf)) {
        $probeLog = Join-Path $runnerHome 'logs/omega-first-run.log'
        $saved = @{ Streamline = $env:DARNER_STREAMLINE_DIR; Home = $env:DARNER_HOME }
        try {
            $null = [IO.Directory]::CreateDirectory((Split-Path $probeLog))
            $env:DARNER_STREAMLINE_DIR = $streamline
            $env:DARNER_HOME = $runnerHome
            $probe = Start-Process -FilePath $active -ArgumentList @('upscaler-check', '--device', '--present', '--output', '960x540') `
                -WindowStyle Hidden -RedirectStandardOutput $probeLog -PassThru
            $null = $probe.Handle # Windows PowerShell gives the exit code only to a process whose handle was read
            if ($probe.WaitForExit(60000)) {
                Write-Host "First run of the new build with frame generation: done (exit code $($probe.ExitCode))"
                $null = [IO.Directory]::CreateDirectory((Split-Path $firstRunMark))
                [IO.File]::WriteAllText($firstRunMark, "first run with frame generation done at build time`n")
            } else {
                $probe.Kill()
                $null = [IO.Directory]::CreateDirectory((Split-Path $firstRunMark))
                [IO.File]::WriteAllText($firstRunMark, "first run with frame generation stopped after 60 s`n")
                Write-Host 'First run of the new build with frame generation: no end after 60 s, stopped'
            }
        } catch {
            Write-Host "First run of the new build with frame generation left out: $($_.Exception.Message)"
        } finally {
            $env:DARNER_STREAMLINE_DIR = $saved.Streamline
            $env:DARNER_HOME = $saved.Home
        }
    }
}
