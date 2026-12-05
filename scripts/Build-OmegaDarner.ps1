# Build the Darner-based NVIDIA runner (git.gtahub.st/TrustNo1/Darner, GPL-3.0: VIctory-NVIDIA
# continued under a new name) with Omega's darner-*.patch files, and install it beside the classic
# runner. The classic runner (Build-OmegaNvidia.ps1) stays the fallback; play.ps1 -Runner darner
# and the launcher's runner choice pick this one.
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
# Darner v2026.12.02.02 (the stable release of 3 December 2026).
$commit = 'fa84f7e6168c9ec0b8e5245738456d5ddefcd138'
$release = 'v2026.12.02.02'
# The source lives here. The exact release commit above determines what gets built.
$origin = 'https://git.gtahub.st/TrustNo1/Darner.git'
if (!$SourceDir) {
    $SourceDir = Join-Path $env:LOCALAPPDATA ('victory/darner-source-' + $commit.Substring(0, 8))
}
$env:GIT_TERMINAL_PROMPT = '0'

if (!(Test-Path -LiteralPath (Join-Path $SourceDir '.git'))) {
    Invoke-CheckedNative $git @('-c', 'credential.helper=', 'clone', '--no-checkout', $origin, $SourceDir) `
        "Could not clone Darner from $origin."
    [IO.File]::WriteAllText((Join-Path $SourceDir '.git/omega-darner-source'), "Managed by Omega's Build-OmegaDarner.ps1: reset to $commit at every build.`n")
}
if (!(Test-Path -LiteralPath (Join-Path $SourceDir '.git/omega-darner-source'))) {
    throw "$SourceDir is not a source folder this script made; pass an empty -SourceDir or delete it."
}
& $git -C $SourceDir rev-parse --verify --quiet "$commit^{commit}" | Out-Null
if ($LASTEXITCODE) {
    Invoke-CheckedNative $git @('-c', 'credential.helper=', '-C', $SourceDir, 'fetch', '--tags', $origin) `
        "Could not fetch Darner from $origin."
}
# The folder is this script's: back to the pinned commit (the build cache in target stays).
Invoke-CheckedNative $git @('-C', $SourceDir, 'checkout', '--force', '--detach', $commit) "Could not check out Darner $commit."
Invoke-CheckedNative $git @('-C', $SourceDir, 'clean', '-fd', '--quiet') "Could not clean the managed Darner source folder."
if ((& $git -C $SourceDir rev-parse HEAD) -ne $commit) { throw "Darner source is not at $commit." }

# Omega's changes, in name order.
$patches = Get-ChildItem -LiteralPath $PSScriptRoot -Filter 'darner-*.patch' | Sort-Object Name
foreach ($patch in $patches) {
    Invoke-CheckedNative $git @('-C', $SourceDir, 'apply', '--whitespace=nowarn', '--', $patch.FullName) `
        "Could not apply $($patch.Name) to Darner $commit."
    Write-Host "Applied $($patch.Name)"
}
# Use the original Omega runner icon for both the executable and the game window.
$targetDir = Join-Path (Resolve-Path -LiteralPath $SourceDir).Path 'target'
$iconDir = Join-Path $targetDir 'omega-icon'
$runnerIcon = Join-Path $repo 'crates/victory-gpu/assets/omega.png'
& (Join-Path $PSScriptRoot 'New-OmegaIcon.ps1') -Folder $iconDir -ImagePath $runnerIcon
Copy-Item -LiteralPath (Join-Path $iconDir 'omega.ico') -Destination (Join-Path $SourceDir 'apps/darner/darner.ico') -Force

$omegaCount = & $git -C $repo rev-list --count HEAD
$omegaCommit = & $git -C $repo rev-parse --short=7 HEAD
# Not a release tag, so Darner's update check (which would point at Darner's own downloads)
# never runs; the window caption and F3 panel name this build.
$buildName = "Omega V$omegaCount ($omegaCommit) on Darner $release"
$old = @{ Name = $env:DARNER_BUILD_NAME; Footer = $env:OMEGA_MENU_FOOTER; Lto = $env:CARGO_PROFILE_RELEASE_LTO; Units = $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS }
Push-Location $SourceDir
try {
    $env:DARNER_BUILD_NAME = $buildName
    $env:OMEGA_MENU_FOOTER = "GITHUB.COM/NITRICACIDDEV/OMEGA-VI  V$omegaCount ON DARNER"
    if ($OptimizedBuild) {
        $env:CARGO_PROFILE_RELEASE_LTO = 'fat'
        $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '1'
    }
    Invoke-CheckedNative $cargo @('build', '--release', '--locked', '-p', 'darner', '--target-dir', $targetDir) 'The Omega Darner runner build failed.'
} finally {
    $env:DARNER_BUILD_NAME = $old.Name
    $env:OMEGA_MENU_FOOTER = $old.Footer
    $env:CARGO_PROFILE_RELEASE_LTO = $old.Lto
    $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = $old.Units
    Pop-Location
}
Write-Host "Built $buildName"
if ($BuildOnly) { return }

# Installed beside the classic runner; a running game finishes its session (darner.next).
$target = Join-Path $env:LOCALAPPDATA 'victory/darner-runner/omega-v1'
$null = [IO.Directory]::CreateDirectory($target)
$active = Join-Path $target 'darner.exe'
$pending = Join-Path $target 'darner.next'
$running = Get-Process darner -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $active }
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
[IO.File]::WriteAllText((Join-Path $target 'omega-darner-v1'), "$commit`n$buildName`n")
Write-Host "Installed $install"
