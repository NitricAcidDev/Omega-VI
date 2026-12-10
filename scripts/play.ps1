# Starts the title with Omega's runner (README.md, "How to run it").
#   scripts\play.ps1 -Exe <path of your own copy's executable>
# -Console      series-s for 1080p (default) or series-x
# -Dlss, -FrameGeneration, -FrameLimit   the runner's DLSS, frame generation and frame cap
# -PerformanceLog   the stats panel and the runner's timing lines in its log
# -PrepareShadersOnly   compile the shaders and pipelines, then stop (the launcher's Prepare shaders)
# -More         other settings for the runner: -More @{DARNER_PANEL='1'}
# The runner is %LOCALAPPDATA%\Omega\runner\omega.exe (Build-Omega.ps1). Run this from a normal
# window, not as administrator: the driver then keeps its shader cache elsewhere.
param(
    [Parameter(Mandatory)][string]$Exe,
    [switch]$OriginalGraphics,
    [switch]$PerformanceLog,
    [switch]$WindowTitleStats,
    [switch]$PipelineTrace,
    [switch]$AudioTrace,
    [switch]$PreloadShaders,
    [switch]$PrepareShadersOnly,
    [switch]$Trainer,
    [switch]$Coop,
    # The multiplayer mods installed (coop, kerosene): the start menu's MULTIPLAYER tile (runner-220).
    [string]$Multiplayer,
    [ValidateSet('off', 'dlaa', 'quality', 'balanced', 'performance')][string]$Dlss = 'quality',
    [ValidateSet(0, 2, 3, 4, 5, 6)][int]$FrameGeneration = 0,
    [ValidateSet('15', '30', '40', '45', '50', '60', '120', 'unlimited')][string]$FrameLimit,
    [ValidateRange(0, 100)][int]$CpuLimitPercent,
    [ValidateRange(0, 1024)][int]$RamLimitGiB,
    [string]$LegacyRoot,
    [string]$CacheDirectory,
    [string]$StreamlineDirectory,
    [ValidateSet('series-s', 'series-x')][string]$Console = 'series-s',
    [hashtable]$More = @{},
    # Older launchers pass these; there is one runner now, so they change nothing.
    [string]$Runner,
    [string]$Build,
    [switch]$Nvidia,
    [switch]$Safe,
    [switch]$RayTracing,
    [switch]$ShadowBoost,
    [switch]$LowMemory,
    [switch]$WaterLight,
    [switch]$WaterWave64,
    [switch]$UnifiedTuning,
    [switch]$WarmupRestart
)
# Omega's files are in %LOCALAPPDATA%\Omega: brought over once.
& (Join-Path $PSScriptRoot 'Move-OmegaStorage.ps1')

function Invoke-OmegaRunner {
    param([string]$RunnerPath, [string[]]$RunnerArguments)

    if ($PrepareShadersOnly -or (!$CpuLimitPercent -and !$RamLimitGiB)) {
        & $RunnerPath @RunnerArguments
        return
    }
    if (!('OmegaProcessLimits' -as [type])) {
        Add-Type -Path (Join-Path $PSScriptRoot 'OmegaProcessLimits.cs') -ErrorAction Stop
    }
    try {
        $runnerFile = (Resolve-Path -LiteralPath $RunnerPath -ErrorAction Stop).ProviderPath
        $global:LASTEXITCODE = [OmegaProcessLimits]::Run(
            $runnerFile, $RunnerArguments, (Get-Location).ProviderPath, $CpuLimitPercent, $RamLimitGiB)
    }
    catch {
        throw $_.Exception.GetBaseException()
    }
}

# The runner's log filter (its upstream module names).
$log = $null
if ($PerformanceLog) {
    $log = 'warn,darner_gpu::host=info,darner_gpu::ambient=info,darner_gpu::hwrt=info,darner_gpu::cardledger=info,darner_gpu::descriptor::noneutral=info,darner_gpu::list::thin=info,darner_game::prompts=info,darner_hle::modules::gameinput::prompt=info'
}
if ($PipelineTrace) {
    if (!$log) { $log = 'warn' }
    if ($log -notmatch 'darner_gpu::pipeline=info') { $log += ',darner_gpu::pipeline=info' }
}
if ($AudioTrace) {
    if (!$log) { $log = 'warn' }
    $log += ',darner_hle::modules::audio=debug,darner_hle::modules::audio::capture=warn,darner_hle::modules::apu=debug'
}

$directory = Join-Path $env:LOCALAPPDATA 'Omega/runner'
$runner = Join-Path $directory 'omega.exe'
if (!(Test-Path -LiteralPath $runner -PathType Leaf)) { throw "No $runner. Build it first: .\Build-Omega.ps1" }
if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) { throw "No $Exe." }
$Exe = (Resolve-Path -LiteralPath $Exe).Path

$dataDir = Join-Path $env:LOCALAPPDATA 'Omega/data'
if ($LegacyRoot) {
    # An old install that kept its files under its own folder: copied into Omega's once.
    & (Join-Path $PSScriptRoot 'Migrate-OldStorage.ps1') -LegacyRoot $LegacyRoot -DataDirectory $dataDir -CacheDirectory (Join-Path $env:LOCALAPPDATA 'Omega/cache')
}
if ($Trainer) {
    $trainerRoot = Join-Path (Split-Path -LiteralPath $Exe) 'shvi'
    $trainerFile = Join-Path $trainerRoot 'plugins/trainer.asi'
    if (Test-Path -LiteralPath "$trainerFile.next-hashes" -PathType Leaf) {
        if (Get-Process omega, darner -ErrorAction SilentlyContinue) {
            throw 'Close the game normally before installing the staged trainer update.'
        }
        $hashes = [IO.File]::ReadAllLines("$trainerFile.next-hashes")
        $current = (Get-FileHash -LiteralPath $trainerFile -ErrorAction Stop).Hash
        if ($hashes.Length -ne 2) { throw 'The staged trainer update is incomplete.' }
        if ($current -ne $hashes[1]) {
            $pendingHash = (Get-FileHash -LiteralPath "$trainerFile.next" -ErrorAction Stop).Hash
            if ($current -ne $hashes[0] -or $pendingHash -ne $hashes[1]) {
                throw 'The trainer files changed after the update was staged.'
            }
            $backup = $trainerFile + '.' + [Guid]::NewGuid().ToString('N') + '.backup'
            [IO.File]::Replace("$trainerFile.next", $trainerFile, $backup)
        }
        [IO.File]::WriteAllText((Join-Path $trainerRoot 'omega-status-line-off'), $hashes[1])
        [IO.File]::Delete("$trainerFile.next-hashes")
    }
}

# Kerosene's keys moved to F5 (menu) and F6 (first person) once for an earlier install.
& (Join-Path $PSScriptRoot 'Set-KeroseneKeys.ps1') -Mods (Join-Path $env:LOCALAPPDATA 'Omega/darner/mods')
# Settings left over in this window go: the runner gets only what is set here.
Get-ChildItem Env:DARNER_* | ForEach-Object { Remove-Item "Env:$($_.Name)" }
# The runner's home: its settings file, shader cache and logs, in Omega's folder
# (scripts/Move-OmegaStorage.ps1); the saves are Omega's (%LOCALAPPDATA%\Omega\data).
$runnerHome = Join-Path $env:LOCALAPPDATA 'Omega/darner'
$null = [IO.Directory]::CreateDirectory($runnerHome)
$env:DARNER_DATA_DIR = $dataDir
$env:DARNER_HOME = $runnerHome
if ($CacheDirectory) { $env:DARNER_CACHE_DIR = Join-Path ([IO.Path]::GetFullPath($CacheDirectory)) 'cache-runner' }
# NVIDIA's DLSS files: the folder chosen in the launcher, else Omega's copy.
$sdk = if ($StreamlineDirectory) { [IO.Path]::GetFullPath($StreamlineDirectory) } else { Join-Path $env:LOCALAPPDATA 'Omega/nvidia-sdk/Streamline/bin/x64' }
if (Test-Path -LiteralPath (Join-Path $sdk 'sl.interposer.dll') -PathType Leaf) { $env:DARNER_STREAMLINE_DIR = $sdk }
if ($log) { $env:DARNER_LOG = $log }
# A build installed while the game ran waits as omega.next.
$pending = Join-Path $directory 'omega.next'
if ([IO.File]::Exists($pending)) {
    if (Get-Process omega -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $runner }) {
        throw 'Close the game normally before starting the updated runner.'
    }
    [IO.File]::Replace($pending, $runner, [NullString]::Value)
}
$useDlss = !$OriginalGraphics -and $Dlss -ne 'off'
$launch = @($(if ($PrepareShadersOnly) { 'warm-up' } else { 'play' }), $Exe,
    '--dlss', $(if ($useDlss) { $Dlss } else { 'off' }), '--fg-type', 'dlss')
if ($PrepareShadersOnly) { $launch += '--progress', (Join-Path $runnerHome 'logs\warm-up.json') }
if ($Console -eq 'series-s') { $launch += '--series-s' }
if ($useDlss -and $FrameGeneration -gt 0) { $launch += '--framegen', $FrameGeneration }
if ($FrameLimit) { $launch += '--fps', $(if ($FrameLimit -eq 'unlimited') { '1000' } else { $FrameLimit }) }
if ($PreloadShaders) { $launch += '--preload' }
if ($PerformanceLog -and !$PrepareShadersOnly) {
    $launch += '--set', 'DARNER_PANEL=1', '--set', 'DARNER_QUEUE_GAPS=1'
}
if ($WindowTitleStats) { $launch += '--set', 'DARNER_OMEGA_TITLE_STATS=1' }
# --set survives the runner's environment cleanup and its F1 restart (runner-42).
$omegaIcon = Join-Path $directory 'omega-icon.png'
if ([IO.File]::Exists($omegaIcon)) { $launch += '--set', "DARNER_ICON=$omegaIcon" }
# ScriptHook VI from <game folder>\shvi (runner-07).
if ($Trainer -or $Coop) { $launch += '--set', 'DARNER_OMEGA_TRAINER=1' }
# 4 Players Co-op (scripts/Install-4PlayersCoop.ps1): each host pad its own device, so the second
# to fourth pads drive their clones and not the protagonist too (the runner folds every pad into
# one by default).
if ($Coop) { $launch += '--set', 'DARNER_ONE_PAD=0' }
if ($Multiplayer -match '^[A-Za-z0-9,]+$') { $launch += '--set', "DARNER_OMEGA_MULTIPLAYER=$Multiplayer" }
# A new build's first run can stay at a flat frame rate (often 14 fps, Present about 40 ms) for
# as long as it runs, while every later run is normal (likely the driver's state for the
# program). The first start of each build measures its first 10 s of scenes and restarts once
# only when it is held near 14 fps; either way it writes this build's mark
# (runner-45). -More @{DARNER_WARMUP_RESTART='0'}: no check.
if (!$PrepareShadersOnly) {
    $runnerHash = (Get-FileHash -LiteralPath $runner -Algorithm SHA256).Hash.Substring(0, 16).ToLowerInvariant()
    $warmed = Join-Path $runnerHome "warmed\omega-$runnerHash"
    if (!(Test-Path -LiteralPath $warmed -PathType Leaf)) {
        $launch += '--set', 'DARNER_WARMUP_RESTART=10', '--set', "DARNER_WARMUP_MARK=$warmed"
    }
}
foreach ($key in $More.Keys) { $launch += '--set', "$key=$($More[$key])" }
Invoke-OmegaRunner $runner $launch
exit $LASTEXITCODE
