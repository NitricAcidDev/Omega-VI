param(
    [string]$ShortcutDirectory = $PSScriptRoot,
    [switch]$LauncherOnly,
    [switch]$VodkaPreview
)

$ErrorActionPreference = 'Stop'
$shortcutRoot = (Resolve-Path -LiteralPath $ShortcutDirectory).Path
Push-Location $PSScriptRoot
try {
    if ($VodkaPreview -and $LauncherOnly) { throw 'Choose either -VodkaPreview or -LauncherOnly.' }
    if ($VodkaPreview) {
        & (Join-Path $PSScriptRoot 'scripts/Build-OmegaVodka.ps1')
    } elseif (!$LauncherOnly) {
        # The runner (scripts/Build-OmegaRunner.ps1), installed as
        # %LOCALAPPDATA%\Omega\runner\omega.exe.
        & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'scripts/Build-OmegaRunner.ps1')
        if ($LASTEXITCODE) { exit $LASTEXITCODE }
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
