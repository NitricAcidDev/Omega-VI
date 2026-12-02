# Screenshots of NVIDIA runner settings, unattended: for each variant the game
# starts like Benchmark-Nvidia.ps1 (last save, stand-in pad Enter x4), and
# after -Settle seconds the game window is saved -Count times, -Every seconds
# apart, as <OutDir>\<variant>-<n>.png (PrintWindow of the client area, which
# holds the game picture even under other windows). Then the game is closed
# and the next variant starts. The player stays where the save puts them,
# unless the variant has an '_autorun' key: its lines go to the ScriptHook
# trainer's shvi\trainer_autorun.txt ("<seconds> <feature id> [value]", seconds
# from the first frame with the player, e.g. "5 tp.x 1200", "6 tp.streamed",
# "7 time.hour 12"); the trainer is turned on for that run and the file removed
# after it. Each step and the player's position every ten seconds go to shvi.log.
#
#   .\scripts\Shots-Nvidia.ps1 -Exe 'E:\GTA6 Dump\game_scarlett_master.exe' -OutDir E:\Omega\screenshots\overnight `
#       -Variants ([ordered]@{ 'both' = @{ VICTORY_WATER_LIGHT = '1' }; 'off' = @{ VICTORY_WATER_LIGHT = '' } })
param(
    [Parameter(Mandatory)][string]$Exe,
    [Parameter(Mandatory)][string]$OutDir,
    [Parameter(Mandatory)][System.Collections.IDictionary]$Variants,
    [int]$Settle = 150,
    [int]$Count = 3,
    [int]$Every = 20,
    [ValidateSet('off', 'dlaa', 'quality', 'balanced', 'performance')][string]$Dlss = 'quality'
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -Namespace OmegaShots -Name Win -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr hdc, uint flags);
[DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hwnd, out RECT rect);
[StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
'@
function Save-Window([IntPtr]$hwnd, [string]$path) {
    $r = New-Object OmegaShots.Win+RECT
    if (-not [OmegaShots.Win]::GetClientRect($hwnd, [ref]$r) -or $r.Right -le 0 -or $r.Bottom -le 0) { return $false }
    $bmp = New-Object System.Drawing.Bitmap $r.Right, $r.Bottom
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $hdc = $g.GetHdc()
    # 1: client area only, 2: full content (DirectX windows).
    $ok = [OmegaShots.Win]::PrintWindow($hwnd, $hdc, 3)
    $g.ReleaseHdc($hdc); $g.Dispose()
    if ($ok) { $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png) }
    $bmp.Dispose()
    return $ok
}
for ($i = 0; $i -lt 20 -and (Get-Process victory -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Seconds 3 }
if (Get-Process victory -ErrorAction SilentlyContinue) { throw 'Victory is already running.' }
$null = New-Item -ItemType Directory -Force $OutDir
$logs = Join-Path $env:LOCALAPPDATA 'victory\logs'
foreach ($name in $Variants.Keys) {
    Write-Host ("[{0}] {1}" -f (Get-Date -Format HH:mm:ss), $name) -ForegroundColor Cyan
    $more = @{ VICTORY_KEYS = '10:Enter,14:Enter,18:Enter,22:Enter'; VICTORY_GAME_KEYBOARD = '1' }
    $autorun = $null
    foreach ($k in $Variants[$name].Keys) {
        if ($k -eq '_autorun') { $autorun = $Variants[$name][$k] } else { $more[$k] = $Variants[$name][$k] }
    }
    $autorunFile = Join-Path (Split-Path $Exe -Parent) 'shvi\trainer_autorun.txt'
    if ($autorun) {
        $more['VICTORY_OMEGA_TRAINER'] = '1'
        Set-Content -LiteralPath $autorunFile -Value $autorun -Encoding ascii
    }
    $before = Get-Date
    $job = Start-Job -ScriptBlock {
        param($play, $exe, $dlss, $more)
        & $play -Exe $exe -Nvidia -Build release -Console series-s -WaterLight -PerformanceLog -Dlss $dlss -FrameGeneration 0 -More $more *> $null
    } -ArgumentList (Join-Path $PSScriptRoot 'play.ps1'), $Exe, $Dlss, $more
    Start-Sleep -Seconds $Settle
    $safe = ($name -replace '[^\w.-]+', '_')
    for ($n = 1; $n -le $Count; $n++) {
        $p = Get-Process victory -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
        if (-not $p) { Write-Host '  game not running' -ForegroundColor Red; break }
        $path = Join-Path $OutDir ("{0}-{1}.png" -f $safe, $n)
        if (Save-Window $p.MainWindowHandle $path) { Write-Host "  $path" } else { Write-Host '  capture failed' -ForegroundColor Red }
        if ($n -lt $Count) { Start-Sleep -Seconds $Every }
    }
    $log = Get-ChildItem $logs -Filter 'victory-nvidia-play-*.log' | Where-Object { $_.LastWriteTime -gt $before } |
        Sort-Object LastWriteTime | Select-Object -Last 1
    if ($log) { Write-Host "  log: $($log.FullName)" }
    Get-Process victory -ErrorAction SilentlyContinue | ForEach-Object { [void]$_.CloseMainWindow() }
    Start-Sleep -Seconds 8
    Get-Process victory -ErrorAction SilentlyContinue | Stop-Process -Force
    Stop-Job $job -ErrorAction SilentlyContinue; Remove-Job $job -Force -ErrorAction SilentlyContinue
    if ($autorun) { Remove-Item -LiteralPath $autorunFile -ErrorAction SilentlyContinue }
}
