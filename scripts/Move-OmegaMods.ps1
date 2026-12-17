<#
Moves the mods' own folders into %LOCALAPPDATA%\Omega\mod-data (17 December 2026). They used to
sit loose beside the saves and caches:

  Omega\kerosene, kerosene-multi, meritline-build, 4playerscoop, first-person  ->  mod-data\<same name>
  Omega\custom-mods                                                            ->  mod-data\custom
  Omega\mods-off  and  Omega\darner\mods-off                                   ->  mod-data\off
  Omega\mods-backup  and  Omega\darner\mods-backup                             ->  mod-data\backup

The folder the runner loads mods from (Omega\mods) stays where it is. Each folder is renamed (one
drive, nothing is copied); one whose new place already exists stays where it is. Nothing is
moved while the game runs, a failure is skipped and tried next time, and Get-OmegaModFolder
keeps returning the OLD folder until the move worked, so an install that could not be moved
still finds its files. The launcher does the same on start (tools/omega-launcher/ModFolders.cs).
Dot-source it (. .\Move-OmegaMods.ps1) to get the function; running it only migrates.
#>
$script:OmegaModsRoot = if ($env:LOCALAPPDATA) { Join-Path $env:LOCALAPPDATA 'Omega' } else { $null }
$script:OmegaModFolders = @(
    @('kerosene', 'kerosene', ''), @('kerosene-multi', 'kerosene-multi', ''), @('meritline-build', 'meritline-build', ''),
    @('4playerscoop', '4playerscoop', ''), @('first-person', 'first-person', ''), @('custom', 'custom-mods', ''),
    @('off', 'mods-off', ''), @('off', 'mods-off', 'darner'), @('backup', 'mods-backup', ''), @('backup', 'mods-backup', 'darner')
)

function Get-OmegaModFolder([Parameter(Mandatory)][string]$Name, [string]$Root = $script:OmegaModsRoot) {
    $current = Join-Path (Join-Path $Root 'mod-data') $Name
    if (Test-Path -LiteralPath $current -PathType Container) { return $current }
    foreach ($entry in $script:OmegaModFolders) {
        if ($entry[0] -ne $Name) { continue }
        $old = Join-Path (Join-Path $Root $entry[2]) $entry[1]
        if (Test-Path -LiteralPath $old -PathType Container) { return $old }
    }
    return $current
}

function Move-OmegaModFolders([string]$Root = $script:OmegaModsRoot) {
    if (!$Root -or !(Test-Path -LiteralPath $Root -PathType Container)) { return }
    if (Get-Process omega, victory, darner, vodka, larp, sixmoon -ErrorAction SilentlyContinue) { return }
    foreach ($entry in $script:OmegaModFolders) {
        $old = Join-Path (Join-Path $Root $entry[2]) $entry[1]
        $new = Join-Path (Join-Path $Root 'mod-data') $entry[0]
        if (!(Test-Path -LiteralPath $old -PathType Container) -or (Test-Path -LiteralPath $new)) { continue }
        if ((Get-Item -LiteralPath $old -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
        try {
            $null = [IO.Directory]::CreateDirectory((Join-Path $Root 'mod-data'))
            [IO.Directory]::Move($old, $new)
        } catch [System.IO.IOException], [System.UnauthorizedAccessException] { }
    }
}

if ($MyInvocation.InvocationName -ne '.') { Move-OmegaModFolders }
