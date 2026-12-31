# Runs one A/B test (bench/README.md) and prints its table. Refuses while the game runs or another
# bench holds a lock, holds <locks>\bench-ab.lock while it runs, and exits by itself.
#
#   .\bench\Run-AbTest.ps1 bench\tests\water-night.json [-Variants raw-off,calm] [-Minutes 60]
param(
    [Parameter(Mandatory)][string]$Test,
    [string]$Variants,
    [string]$Out,
    [string]$Launcher,
    [string]$Locks = $(if ($env:OMEGA_LOCKS) { $env:OMEGA_LOCKS } else { 'E:\Omega\logs-share' }),
    [int]$Minutes = 0
)
$ErrorActionPreference = 'Stop'
# Windows PowerShell -File leaves $PSScriptRoot empty in parameter defaults.
if (-not $Launcher) { $Launcher = Join-Path $PSScriptRoot '..\target\omega-launcher\Omega Launcher.exe' }
$Test = (Resolve-Path -LiteralPath $Test).Path
if (-not (Test-Path -LiteralPath $Launcher)) { throw "No launcher at ${Launcher}: build it with tools\omega-launcher\build.ps1." }
$game = Get-Process -Name omega, darner, sixmoon, larp -ErrorAction SilentlyContinue
if ($game) { throw "The game is running ($($game.Name -join ', ')): an A/B test waits until it is closed." }
$held = @(Get-ChildItem -LiteralPath $Locks -Filter '*.lock' -ErrorAction SilentlyContinue)
if ($held) { throw "Another bench or build holds $($held.Name -join ', ')." }

$spec = Get-Content -LiteralPath $Test -Raw | ConvertFrom-Json
if ($Minutes -le 0) {
    # About three minutes to load each start, then the route's own time for each run.
    $names = @($spec.variants | ForEach-Object name)
    if ($Variants) { $names = @($Variants -split ',') }
    $starts = [math]::Max(1, [int]$spec.starts)
    $runs = [math]::Max(1, [int]$spec.runs) + 2
    $route = if ($spec.routeSeconds) { [int]$spec.routeSeconds } else { 90 }
    $Minutes = [int][math]::Ceiling($names.Count * $starts * (3 + $runs * ($route + 20) / 60.0)) + 5
}

$lock = Join-Path $Locks 'bench-ab.lock'
New-Item -ItemType Directory -Force -Path $Locks | Out-Null
Set-Content -LiteralPath $lock -Value "A/B test $Test, started $(Get-Date -Format s), pid $PID" -Encoding utf8
try {
    $arguments = @('--ab-test', "`"$Test`"")
    if ($Variants) { $arguments += @('--variants', $Variants) }
    if ($Out) { $arguments += @('--out', "`"$Out`"") }
    $started = Get-Date
    $process = Start-Process -FilePath $Launcher -ArgumentList $arguments -PassThru
    if (-not $process.WaitForExit($Minutes * 60 * 1000)) {
        Stop-Process -Id $process.Id -Force
        throw "The test took over $Minutes minutes: its launcher was stopped. A game it started may still be open."
    }
    $last = Join-Path $env:LOCALAPPDATA 'Omega\benchmarks\ab-last.json'
    $result = if (Test-Path -LiteralPath $last) { Get-Content -LiteralPath $last -Raw | ConvertFrom-Json }
    if (-not $result -or (Get-Item -LiteralPath $last).LastWriteTime -lt $started) { throw 'The launcher wrote no result.' }
    "Folder: $($result.folder)"
    if ($result.message) { "Note: $($result.message)" }
    if ($result.folder) { & (Join-Path $PSScriptRoot 'Score-AbTest.ps1') -Folder $result.folder }
    exit $result.exit
} finally {
    Remove-Item -LiteralPath $lock -ErrorAction SilentlyContinue
}
