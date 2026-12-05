<#
Moves Omega's files to %LOCALAPPDATA%\Omega (5 December 2026). They used to be in three folders
beside each other:

  %LOCALAPPDATA%\victory          ->  %LOCALAPPDATA%\Omega           (runners, saves, caches)
  %LOCALAPPDATA%\darner           ->  %LOCALAPPDATA%\Omega\darner    (the runner's settings, logs, cache)
  %LOCALAPPDATA%\Omega Launcher   ->  %LOCALAPPDATA%\Omega\launcher  (the launcher's settings, logs)

Each entry is moved (the same drive, so nothing is copied); one already in the new place is kept
there, and the old one stays in the old folder, which is then renamed <name>.moved-to-Omega-<time>
as a backup. The launcher does the same on its first start (tools/omega-launcher/Storage.cs);
play.ps1 and Build-OmegaRunner.ps1 call this first, so a build or a play from PowerShell before
that start finds the files in the new place. Nothing is moved while the game runs. Running it
again with nothing left to move does nothing.

-IncludeLauncher also moves the launcher's folder (the launcher passes nothing: it moves its own).
#>
param([switch]$IncludeLauncher, [switch]$Quiet)
$ErrorActionPreference = 'Stop'

$local = $env:LOCALAPPDATA
if (!$local) { return }
$root = Join-Path $local 'Omega'
$moves = @(
    @{ From = Join-Path $local 'victory'; To = $root },
    @{ From = Join-Path $local 'darner'; To = Join-Path $root 'darner' }
)
if ($IncludeLauncher) { $moves += @{ From = Join-Path $local 'Omega Launcher'; To = Join-Path $root 'launcher' } }
$pending = @($moves | Where-Object { Test-Path -LiteralPath $_.From -PathType Container })
if (!$pending) { return }
if (Get-Process omega, victory, darner -ErrorAction SilentlyContinue) {
    throw "Omega's files move to $root once: close the game, then try again."
}

function Move-Entries([string]$From, [string]$To) {
    $null = [IO.Directory]::CreateDirectory($To)
    foreach ($entry in Get-ChildItem -LiteralPath $From -Force) {
        $target = Join-Path $To $entry.Name
        try {
            if (!(Test-Path -LiteralPath $target)) {
                if ($entry.PSIsContainer) { [IO.Directory]::Move($entry.FullName, $target) }
                else { [IO.File]::Move($entry.FullName, $target) }
            } elseif ($entry.PSIsContainer -and (Test-Path -LiteralPath $target -PathType Container)) {
                Move-Entries $entry.FullName $target
            }
        } catch {
            # In use: left where it is, and moved by a later run.
            $script:inUse += $entry.FullName
        }
    }
    if (!(Get-ChildItem -LiteralPath $From -Force)) { [IO.Directory]::Delete($From) }
}

$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
foreach ($move in $pending) {
    $script:inUse = @()
    Move-Entries $move.From $move.To
    if ($script:inUse) {
        if (!$Quiet) { Write-Host "Moved $($move.From) to $($move.To), except what is in use (moved at a later run): $($script:inUse -join ', ')" }
    } elseif (Test-Path -LiteralPath $move.From) {
        # What the new place already had: the old copies are kept beside it, out of the way.
        $kept = "$($move.From).moved-to-Omega-$stamp"
        [IO.Directory]::Move($move.From, $kept)
        if (!$Quiet) { Write-Host "Moved $($move.From) to $($move.To) (what was there already kept; the old copies are in $kept)" }
    } elseif (!$Quiet) {
        Write-Host "Moved $($move.From) to $($move.To)"
    }
}
