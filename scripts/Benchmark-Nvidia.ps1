# Compares NVIDIA runner settings by frame time, unattended: for each variant
# the game starts, loads the last save with the stand-in pad (Enter x4), stands
# where the save puts the player, and after -Settle seconds the frame-rate
# lines of the next -Measure seconds are kept; then the game is closed and the
# next variant starts. Prints the median and 90th percentile of each and the
# change against the first. Run it while away from the PC: the window opens
# normally. It refuses to start while a game or service with kernel
# anti-cheat runs (Fortnite removed a player for a "Forbidden Tool" while
# Victory ran). Autosaves can move the player between variants: treat
# differences under about 5 % as noise and run it twice.
#
#   .\scripts\Benchmark-Nvidia.ps1 -Exe 'D:\...\game_scarlett_master.exe'
#   .\scripts\Benchmark-Nvidia.ps1 -Exe ... -Rounds 2 -Variants @{ 'async' = @{ VICTORY_ASYNC_SUBMIT = '1' } }
param(
    [Parameter(Mandatory)][string]$Exe,
    [int]$Settle = 150,
    [int]$Measure = 120,
    [int]$Rounds = 1,
    [ValidateSet('off', 'dlaa', 'quality', 'balanced', 'performance')][string]$Dlss = 'quality',
    [System.Collections.IDictionary]$Variants,
    # Frames shown per rendered frame (0: off, 2 to 6); a variant's '_fg' key overrides it.
    [int]$FrameGeneration = 0,
    # Frame limit: 30, 60 or unlimited (the base rate above 30 is only visible unlimited).
    [string]$FrameLimit = 'unlimited'
)

$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
if (-not $Variants) {
    $Variants = [ordered]@{
        'baseline'          = @{}
        'async submit'      = @{ VICTORY_ASYNC_SUBMIT = '1' }
        'constants in place' = @{ VICTORY_PORT_CONSTANTS = '1' }
    }
}
$antiCheat = 'FortniteClient-Win64-Shipping_EAC_EOS', 'FortniteClient-Win64-Shipping', 'EasyAntiCheat', 'EasyAntiCheat_EOS',
    'BEService', 'BEService_x64', 'vgc', 'VALORANT-Win64-Shipping', 'FACEIT', 'faceitservice'
$running = @($antiCheat | Where-Object { Get-Process $_ -ErrorAction SilentlyContinue })
if ($running) { throw "Close these first (kernel anti-cheat): $($running -join ', ')" }
# A game that is still closing (a run that just ended) gets a minute to go.
for ($i = 0; $i -lt 20 -and (Get-Process victory -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Seconds 3 }
if (Get-Process victory -ErrorAction SilentlyContinue) { throw 'Victory is already running.' }

$logs = Join-Path $env:LOCALAPPDATA 'victory\logs'
$results = [ordered]@{}
for ($round = 1; $round -le $Rounds; $round++) {
    foreach ($name in $Variants.Keys) {
        Write-Host ("[{0}] round {1}: {2}" -f (Get-Date -Format HH:mm:ss), $round, $name) -ForegroundColor Cyan
        $more = @{ VICTORY_KEYS = '10:Enter,14:Enter,18:Enter,22:Enter'; VICTORY_GAME_KEYBOARD = '1' }
        $fg = $FrameGeneration
        foreach ($k in $Variants[$name].Keys) {
            if ($k -eq '_fg') { $fg = [int]$Variants[$name][$k] } else { $more[$k] = $Variants[$name][$k] }
        }
        $before = Get-Date
        $job = Start-Job -ScriptBlock {
            param($play, $exe, $dlss, $more, $fg, $limit)
            & $play -Exe $exe -Nvidia -Build release -Console series-s -WaterLight -PerformanceLog -Dlss $dlss -FrameGeneration $fg -FrameLimit $limit -More $more *> $null
        } -ArgumentList (Join-Path $PSScriptRoot 'play.ps1'), $Exe, $Dlss, $more, $fg, $FrameLimit
        Start-Sleep -Seconds ($Settle + $Measure)
        $log = Get-ChildItem $logs -Filter 'victory-nvidia-play-*.log' | Where-Object { $_.LastWriteTime -gt $before } |
            Sort-Object LastWriteTime | Select-Object -Last 1
        Get-Process victory -ErrorAction SilentlyContinue | ForEach-Object { [void]$_.CloseMainWindow() }
        Start-Sleep -Seconds 8
        Get-Process victory -ErrorAction SilentlyContinue | Stop-Process -Force
        Stop-Job $job -ErrorAction SilentlyContinue; Remove-Job $job -Force -ErrorAction SilentlyContinue
        if (-not $log) { Write-Host '  no log' -ForegroundColor Red; continue }
        $cut = $before.ToUniversalTime().AddSeconds($Settle)
        $ms = foreach ($line in [IO.File]::ReadLines($log.FullName)) {
            if ($line -match '^(\S+)\s+INFO victory_gpu::host: [0-9.]+ fps, ([0-9.]+) ms/frame .*, ([0-9]+) draws/frame') {
                $at = [DateTime]::Parse($Matches[1]).ToUniversalTime()
                # world frames only (menus and loading screens draw a few dozen)
                if ($at -ge $cut -and [int]$Matches[3] -gt 500) { [double]$Matches[2] }
            }
        }
        if (-not $results.Contains($name)) { $results[$name] = New-Object System.Collections.Generic.List[double] }
        foreach ($v in $ms) { $results[$name].Add($v) }
        Write-Host ("  {0} five-second lines kept from {1}" -f @($ms).Count, $log.Name)
    }
}

function Pct($list, $p) { $s = @($list | Sort-Object); if (-not $s) { return [double]::NaN }; $s[[Math]::Min($s.Count - 1, [int][Math]::Floor($p * ($s.Count - 1)))] }
Write-Host ''
$base = $null
foreach ($name in $results.Keys) {
    $median = Pct $results[$name] 0.5; $p90 = Pct $results[$name] 0.9
    if ($null -eq $base) { $base = $median }
    $change = if ($base) { ($median - $base) / $base * 100 } else { 0 }
    "{0,-22} median {1,6:N1} ms ({2,5:N1} fps)  p90 {3,6:N1} ms  {4,6:+0.0;-0.0;0.0} % vs first  ({5} lines)" -f $name, $median, (1000 / $median), $p90, $change, $results[$name].Count
}
