param(
    [string]$ShortcutDirectory = $PSScriptRoot,
    [switch]$LauncherOnly,
    [Alias('VodkaPreview')]
    [switch]$PreviewRunner
)

$ErrorActionPreference = 'Stop'
$shortcutRoot = (Resolve-Path -LiteralPath $ShortcutDirectory).Path
Push-Location $PSScriptRoot
try {
    if ($LauncherOnly -and $PreviewRunner) {
        throw 'Choose one of -PreviewRunner or -LauncherOnly.'
    }
    if (!$LauncherOnly) {
        & (Join-Path $PSScriptRoot 'scripts/Build-OmegaRunnerNG.ps1') -IfChanged
    }
    & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'tools/omega-launcher/build.ps1')
    if ($LASTEXITCODE) { exit $LASTEXITCODE }

    $launcher = Join-Path $PSScriptRoot 'target/omega-launcher/Omega Launcher.exe'
    $shortcutPath = Join-Path $shortcutRoot 'Omega VI Launcher.lnk'
    $oldShortcut = Join-Path $shortcutRoot 'Omega Launcher.lnk'
    $paths = @($shortcutPath)
    if (Test-Path -LiteralPath $oldShortcut -PathType Leaf) {
        $paths += $oldShortcut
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
