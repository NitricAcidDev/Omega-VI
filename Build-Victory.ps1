param(
    [string]$ShortcutDirectory = $PSScriptRoot,
    # Also this checkout's own target\diag\victory.exe (play.ps1 -Runner victory -Build diag).
    [switch]$Diagnostics,
    [switch]$LauncherOnly,
    # Also this checkout's own target\release\victory.exe (play.ps1 -Runner victory -Build release).
    [switch]$Victory
)

$ErrorActionPreference = 'Stop'
$shortcutRoot = (Resolve-Path -LiteralPath $ShortcutDirectory).Path
Push-Location $PSScriptRoot
try {
    if (!$LauncherOnly) {
        # The runner: Omega's Darner (scripts/Build-OmegaDarner.ps1), installed in
        # %LOCALAPPDATA%\victory\darner-runner\omega-v1. It is the launcher's only runner.
        & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'scripts/Build-OmegaDarner.ps1')
        if ($LASTEXITCODE) { exit $LASTEXITCODE }
        if ($Diagnostics) {
            cargo build --locked --profile diag --features diagnostics -p victory
            if ($LASTEXITCODE) { exit $LASTEXITCODE }
        }
        if ($Victory) {
            cargo build --locked --release -p victory
            if ($LASTEXITCODE) { exit $LASTEXITCODE }
        }
    }
    & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'tools/omega-launcher/build.ps1')
    if ($LASTEXITCODE) { exit $LASTEXITCODE }

    $launcher = Join-Path $PSScriptRoot 'target/omega-launcher/Omega Launcher.exe'
    $shortcutPath = Join-Path $shortcutRoot 'Omega VI Launcher.lnk'
    $legacyShortcut = Join-Path $shortcutRoot 'Omega Launcher.lnk'
    $paths = @($shortcutPath)
    if (Test-Path -LiteralPath $legacyShortcut -PathType Leaf) {
        $paths += $legacyShortcut
    }
    $shell = New-Object -ComObject WScript.Shell
    foreach ($path in $paths) {
        $shortcut = $shell.CreateShortcut($path)
        $shortcut.TargetPath = $launcher
        $shortcut.WorkingDirectory = $shortcutRoot
        $shortcut.IconLocation = "$launcher,0"
        $shortcut.Description = 'Set up and launch Omega VI'
        $shortcut.Save()
    }
    Write-Output $shortcutPath
} finally {
    Pop-Location
}
