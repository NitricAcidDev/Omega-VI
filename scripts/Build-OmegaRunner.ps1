# Build Omega's runner from its upstream source in this repository (third_party/runner) with
# Omega's scripts/runner-*.patch files, and install it as %LOCALAPPDATA%\Omega\runner\omega.exe.
# The upstream source is Darner (git.gtahub.st/TrustNo1/Darner, GPL-3.0); see CREDITS.md.
param(
    [string]$SourceDir,
    [switch]$BuildOnly,
    [switch]$OptimizedBuild
)

$ErrorActionPreference = 'Stop'
$git = (Get-Command git -CommandType Application -TotalCount 1 -ErrorAction Stop).Source
$cargo = (Get-Command cargo -CommandType Application -TotalCount 1 -ErrorAction Stop).Source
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
    [IO.File]::WriteAllText((Join-Path $SourceDir '.git/omega-darner-source'), "Managed by Omega's Build-OmegaRunner.ps1: reset to the upstream release $commit at every build.`n")
}
if (!(Test-Path -LiteralPath (Join-Path $SourceDir '.git/omega-darner-source'))) {
    throw "$SourceDir is not a source folder this script made; pass an empty -SourceDir or delete it."
}
$gitDir = (Resolve-Path -LiteralPath (Join-Path $SourceDir '.git')).Path
if ($fromRepo) {
    # The repository's copy goes into the source folder's own store through an index of its own;
    # a commit with fixed names and dates makes the same commit at every build.
    $index = Join-Path $gitDir 'omega-vendored-index'
    $saved = @{}
    foreach ($name in 'GIT_INDEX_FILE', 'GIT_AUTHOR_NAME', 'GIT_AUTHOR_EMAIL', 'GIT_AUTHOR_DATE', 'GIT_COMMITTER_NAME', 'GIT_COMMITTER_EMAIL', 'GIT_COMMITTER_DATE') {
        $saved[$name] = [Environment]::GetEnvironmentVariable($name)
    }
    try {
        [IO.File]::Delete($index)
        $env:GIT_INDEX_FILE = $index
        Invoke-CheckedNative $git @("--git-dir=$gitDir", "--work-tree=$vendored", 'add', '--all', '.') "Could not read $vendored."
        $tree = (& $git "--git-dir=$gitDir" write-tree)
        if ($LASTEXITCODE -or $tree -ne $vendoredTree) {
            throw "third_party/runner is not the upstream release $release as vendored (tree $tree, expected $vendoredTree). Put Omega's changes in scripts/runner-*.patch and restore the folder from git."
        }
        $env:GIT_AUTHOR_NAME = 'Darner'; $env:GIT_COMMITTER_NAME = 'Omega VI'
        $env:GIT_AUTHOR_EMAIL = 'darner@invalid'; $env:GIT_COMMITTER_EMAIL = 'omega@invalid'
        $env:GIT_AUTHOR_DATE = '2026-12-03T00:00:00Z'; $env:GIT_COMMITTER_DATE = '2026-12-03T00:00:00Z'
        $base = (& $git "--git-dir=$gitDir" commit-tree $vendoredTree -m "Darner $release ($commit) as vendored in Omega VI")
        if ($LASTEXITCODE -or !$base) { throw 'Could not record the vendored runner source.' }
    } finally {
        foreach ($name in $saved.Keys) { [Environment]::SetEnvironmentVariable($name, $saved[$name]) }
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
# The folder is this script's: back to the release (the build cache in target stays).
Invoke-CheckedNative $git @('-C', $SourceDir, 'checkout', '--force', '--detach', $base) "Could not check out the runner source $release."
Invoke-CheckedNative $git @('-C', $SourceDir, 'clean', '-fd', '--quiet') "Could not clean the managed runner source folder."
if ((& $git -C $SourceDir rev-parse HEAD) -ne $base) { throw "The runner source is not at $release." }

# Omega's changes, in name order.
$patches = Get-ChildItem -LiteralPath $PSScriptRoot -Filter 'runner-*.patch' | Sort-Object Name
foreach ($patch in $patches) {
    Invoke-CheckedNative $git @('-C', $SourceDir, 'apply', '--whitespace=nowarn', '--', $patch.FullName) `
        "Could not apply $($patch.Name) to the runner source $commit."
    Write-Host "Applied $($patch.Name)"
}
# One build cache for every upstream release. Each release has a source folder of its own, and
# a cache inside it started empty: the update to v2026.12.04.01 compiled every crate again.
# The first build with the shared cache takes over the newest release's cache, when no build
# is using it.
$targetDir = Join-Path $env:LOCALAPPDATA 'Omega/darner-target'
if (!(Test-Path -LiteralPath $targetDir)) {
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
Copy-Item -LiteralPath (Join-Path $iconDir 'omega.ico') -Destination (Join-Path $SourceDir 'apps/darner/darner.ico') -Force

$omegaCount = & $git -C $repo rev-list --count HEAD
$omegaCommit = & $git -C $repo rev-parse --short=7 HEAD
# Not a release tag, so the upstream update check (which would point at upstream's downloads)
# never runs; the window caption and F3 panel name this build.
$buildName = "Omega V$omegaCount ($omegaCommit)"
$old = @{ Name = $env:DARNER_BUILD_NAME; Footer = $env:OMEGA_MENU_FOOTER; Lto = $env:CARGO_PROFILE_RELEASE_LTO; Units = $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS }
Push-Location $SourceDir
try {
    $env:DARNER_BUILD_NAME = $buildName
    $env:OMEGA_MENU_FOOTER = "GITHUB.COM/NITRICACIDDEV/OMEGA-VI  V$omegaCount"
    if ($OptimizedBuild) {
        $env:CARGO_PROFILE_RELEASE_LTO = 'fat'
        $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '1'
    }
    Invoke-CheckedNative $cargo @('build', '--release', '--locked', '-p', 'darner', '--target-dir', $targetDir) 'The Omega runner build failed.'
} finally {
    $env:DARNER_BUILD_NAME = $old.Name
    $env:OMEGA_MENU_FOOTER = $old.Footer
    $env:CARGO_PROFILE_RELEASE_LTO = $old.Lto
    $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = $old.Units
    Pop-Location
}
Write-Host "Built $buildName"
if ($BuildOnly) { return }

# %LOCALAPPDATA%\Omega\runner\omega.exe; a running game finishes its session (omega.next).
$target = Join-Path $env:LOCALAPPDATA 'Omega/runner'
$null = [IO.Directory]::CreateDirectory($target)
$active = Join-Path $target 'omega.exe'
$pending = Join-Path $target 'omega.next'
$running = Get-Process omega -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $active }
$install = if ($running) { $pending } else { $active }
$stage = Join-Path $target ('.omega-install-' + [Guid]::NewGuid())
try {
    [IO.File]::Copy((Join-Path $targetDir 'release/darner.exe'), $stage)
    if ([IO.File]::Exists($install)) { [IO.File]::Replace($stage, $install, [NullString]::Value) }
    else { [IO.File]::Move($stage, $install) }
    if ($running) { Write-Output 'The update will be installed at the next launch.' }
    else { [IO.File]::Delete($pending) }
} finally { [IO.File]::Delete($stage) }
Copy-Item -LiteralPath (Join-Path $iconDir 'launcher.png') -Destination (Join-Path $target 'omega-icon.png') -Force
[IO.File]::WriteAllText((Join-Path $target 'omega-runner-v1'), "$commit`n$buildName`n")
# Until every launcher looks for omega.exe, the same build also goes where older launchers look.
# Remove this block once the launcher's own runner path has been omega.exe for a release.
$oldTarget = Join-Path $env:LOCALAPPDATA 'Omega/darner-runner/omega-v1'
if (Test-Path -LiteralPath $oldTarget -PathType Container) {
    $oldActive = Join-Path $oldTarget 'darner.exe'
    $oldRunning = Get-Process darner -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $oldActive }
    $oldInstall = if ($oldRunning) { Join-Path $oldTarget 'darner.next' } else { $oldActive }
    Copy-Item -LiteralPath (Join-Path $targetDir 'release/darner.exe') -Destination $oldInstall -Force
    Copy-Item -LiteralPath (Join-Path $iconDir 'launcher.png') -Destination (Join-Path $oldTarget 'omega-icon.png') -Force
    [IO.File]::WriteAllText((Join-Path $oldTarget 'omega-darner-v1'), "$commit`n$buildName`n")
}
Write-Host "Installed $install"
