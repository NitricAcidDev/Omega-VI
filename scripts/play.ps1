# Starts the title with the settings this fork is played with (README.md, "How to run it").
#   scripts\play.ps1 -Exe <path of your own copy's executable>
# -Safe         without the newer, faster ways (the first thing to try when something is wrong)
# -Console      series-s for 1080p (default) or series-x for the 4K profile
# -RayTracing   the title's experimental ray-traced indirect light
# -ShadowBoost  lift the darkest areas with ray tracing off
# -LowMemory    use smaller memory windows for buffer copies
# -Build        target\diag (the default, the build all measurements are of) or target\release
# -Runner       darner (the default and the launcher's only runner: Omega's Darner, built by
#               Build-Victory.ps1), classic (the old NVIDIA runner, Build-OmegaNvidia.ps1, kept for
#               comparisons) or victory (this checkout's target\<Build>\victory.exe)
# -Nvidia       kept for older command lines: darner and classic are the NVIDIA runners
# -More         other settings: -More @{VICTORY_PANEL='1'}
# Run it from a normal window, not as administrator: the driver then keeps its shader cache elsewhere.
param(
    [Parameter(Mandatory)][string]$Exe,
    [switch]$Safe,
    [switch]$RayTracing,
    [switch]$ShadowBoost,
    [switch]$LowMemory,
    [switch]$OriginalGraphics,
    [switch]$PerformanceLog,
    [switch]$WindowTitleStats,
    [switch]$PipelineTrace,
    [switch]$AudioTrace,
    [switch]$Nvidia,
    [switch]$WaterLight,
    [switch]$WaterWave64,
    [switch]$PreloadShaders,
    [switch]$PrepareShadersOnly,
    [switch]$UnifiedTuning,
    [switch]$Trainer,
    # darner (Build-Victory.ps1 / Build-OmegaDarner.ps1: Darner, VIctory-NVIDIA continued, with
    # Omega's darner-*.patch files), classic (Build-OmegaNvidia.ps1) or victory (target\<Build>).
    [ValidateSet('darner', 'classic', 'victory')][string]$Runner = 'darner',
    # The NVIDIA runner's one-time warm-up: the first start of a new victory.exe
    # restarts by itself 10 s after it reaches the world, since a new build's
    # first run otherwise stays at about 14 fps with DLSS Frame Generation.
    [switch]$WarmupRestart,
    [ValidateSet('off', 'dlaa', 'quality', 'balanced', 'performance')][string]$Dlss = 'quality',
    [ValidateSet(0, 2, 3, 4, 5, 6)][int]$FrameGeneration = 0,
    [ValidateSet('15', '30', '40', '45', '50', '60', '120', 'unlimited')][string]$FrameLimit,
    [ValidateRange(0, 100)][int]$CpuLimitPercent,
    [ValidateRange(0, 1024)][int]$RamLimitGiB,
    [string]$LegacyRoot,
    [string]$CacheDirectory,
    [string]$StreamlineDirectory,
    [ValidateSet('series-s', 'series-x')][string]$Console = 'series-s',
    [ValidateSet('diag', 'release')][string]$Build = 'diag',
    [hashtable]$More = @{}
)
# Omega's files are in %LOCALAPPDATA%\Omega since 5 December 2026: brought over once.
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
# Darner and the classic runner are both NVIDIA runners (DLSS, frame generation, the F1 menu).
if ($Runner -eq 'victory') {
    if ($Nvidia) { throw '-Nvidia starts the darner or classic runner; leave it out for -Runner victory.' }
}
else { $Nvidia = [switch]$true }
if (!$Nvidia -and ($WaterLight -or $PreloadShaders -or $PrepareShadersOnly -or $UnifiedTuning -or $Trainer)) {
    throw 'Water Light, shader preload, Unified tuning and the trainer need the darner or classic runner.'
}

if ($UnifiedTuning -and $LowMemory) {
    throw 'Unified tuning adds a GPU memory budget. Turn off Low-memory mode to use it.'
}
$settings = @{
    VICTORY_TEXTURE_NO_WAIT = '1'; VICTORY_RELAY = '2'; VICTORY_WIDE_BACK = '1'; VICTORY_CARD_REHASH_RUNS = '1'
    VICTORY_JOIN_COPIES = '1'; VICTORY_INDIRECT_WINDOW = '1'; VICTORY_RELAY_COPY = '1'; VICTORY_CARD_STEPS = '2'
    VICTORY_INDIRECT_BATCH = '2'; VICTORY_MAP_THREADS = '1'; VICTORY_TITLE_PRIORITIES = '0'; VICTORY_CARD_AWAKE = '1'
    VICTORY_PANEL = '1'; VICTORY_NAN_SCRUB = '1'; VICTORY_SYNC_FINE = '1'
    VICTORY_SHOW_AFTER = '1'; VICTORY_D3D12_DRED = 'light'; VICTORY_SKIP_PIPELINES = 'none'
    # Refresh helpers wait awake up to 100 us for work instead of sleeping
    # (docs/performance-nvidia.md: NVIDIA runner, 34 cycles, 1.65 ms faster).
    VICTORY_WIDE_SPIN = '100'
}
if ($Safe) {
    $settings.VICTORY_UNDER_WIDE = '0'; $settings.VICTORY_LAND_ECHO = '0'
} else {
    $settings.VICTORY_THIN = '1'; $settings.VICTORY_JOIN_PARTS = '8'; $settings.VICTORY_UPLOAD_AHEAD = '1'
}
if ($RayTracing) { $settings.VICTORY_BVH_BUILDER = '1' }
if (!$OriginalGraphics -and !$RayTracing) {
    $settings.VICTORY_AMBIENT = '0.8'
    if ($ShadowBoost) { $settings.VICTORY_AMBIENT_FLOOR = '0.09' }
    $settings.VICTORY_AMBIENT_PROBE_LIMIT = '2'
    $settings.VICTORY_AMBIENT_AIR = '1.5'
}
if ($LowMemory) {
    $settings.VICTORY_WINDOW_KB = '2048'
}
if ($PerformanceLog) {
    # victory_gpu::hwrt: Darner's hardware ray tracing status every 5 s (builds, BLAS memory).
    $settings.VICTORY_LOG = 'warn,victory_gpu::host=info,victory_gpu::ambient=info,victory_gpu::hwrt=info'
    if (!$Nvidia) { $settings.VICTORY_LOG += ',victory_gpu::pipeline=info' }
}
# Per-shader and pipeline logs are useful for diagnosing rendering, but the
# NVIDIA timing counters do not need them. Opt in for a targeted capture.
if ($PipelineTrace) {
    if (!$settings.VICTORY_LOG) { $settings.VICTORY_LOG = 'warn' }
    if ($settings.VICTORY_LOG -notmatch 'victory_gpu::pipeline=info') {
        $settings.VICTORY_LOG += ',victory_gpu::pipeline=info'
    }
}
if ($AudioTrace) {
    $log = if ($settings.VICTORY_LOG) { $settings.VICTORY_LOG } else { 'warn' }
    $settings.VICTORY_LOG = "$log,victory_hle::modules::audio=debug,victory_hle::modules::audio::capture=warn,victory_hle::modules::apu=debug"
}
if ($FrameLimit) {
    $settings.VICTORY_FPS_LIMIT = $FrameLimit
    if ($FrameLimit -ne 'unlimited' -and [int]$FrameLimit -gt 30) {
        $settings.VICTORY_FRAME_INTERVAL_MS = (1000.0 / [int]$FrameLimit).ToString(
            '0.######', [Globalization.CultureInfo]::InvariantCulture)
    }
}
if ($WaterWave64) { $settings.VICTORY_WAVE_WIDE_ONLY = 'water-base' }
foreach ($k in $More.Keys) { $settings[$k] = $More[$k] }

$darnerDir = Join-Path $env:LOCALAPPDATA 'Omega/darner-runner/omega-v1'
$darner = $Runner -eq 'darner'
$victory = if ($darner) {
    $directory = $darnerDir
    if (!(Test-Path -LiteralPath (Join-Path $directory 'omega-darner-v1') -PathType Leaf)) {
        throw 'Build the Darner runner first: .\Build-Victory.ps1 (or scripts\Build-OmegaDarner.ps1).'
    }
    Join-Path $directory 'darner.exe'
}
elseif ($Nvidia) {
    $directory = Join-Path $env:LOCALAPPDATA 'Omega/nvidia-runner/omega-options-v1'
    if (!(Test-Path -LiteralPath (Join-Path $directory 'omega-branding-v1') -PathType Leaf)) {
        throw 'Build the Omega NVIDIA runner with scripts/Build-OmegaNvidia.ps1 first.'
    }
    Join-Path $directory 'victory.exe'
}
    else { Join-Path $PSScriptRoot "..\target\$Build\victory.exe" }
if (-not (Test-Path -LiteralPath $victory -PathType Leaf)) { throw "No $victory. Build it first (README.md)." }
if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) { throw "No $Exe." }
if ($CacheDirectory) {
    $cacheRoot = [IO.Path]::GetFullPath($CacheDirectory)
    $cacheName = if ($Nvidia) { 'cache-nvidia' } else { 'cache' }
    $env:VICTORY_CACHE_DIR = Join-Path $cacheRoot $cacheName
}
if ($Nvidia -and $StreamlineDirectory) {
    $sdk = [IO.Path]::GetFullPath($StreamlineDirectory)
    if (!(Test-Path -LiteralPath (Join-Path $sdk 'sl.interposer.dll') -PathType Leaf)) {
        throw 'The Streamline directory must contain sl.interposer.dll.'
    }
    $env:VICTORY_STREAMLINE_DIR = $sdk
}
if ($LegacyRoot) {
    $data = if (!$env:VICTORY_DATA_DIR) { Join-Path $env:LOCALAPPDATA 'Omega/data' }
    $cache = if (!$env:VICTORY_CACHE_DIR) { Join-Path $env:LOCALAPPDATA 'Omega/cache' } else { $env:VICTORY_CACHE_DIR }
    & (Join-Path $PSScriptRoot 'Migrate-VictoryStorage.ps1') -LegacyRoot $LegacyRoot -DataDirectory $data -CacheDirectory $cache
    if ($data) { $env:VICTORY_DATA_DIR = $data }
    if ($cache) { $env:VICTORY_CACHE_DIR = $cache }
}
# (Other settings left over in this window go; where your files are stays.)
$paths = 'VICTORY_CONFIG', 'VICTORY_GAME_DIR', 'VICTORY_CACHE_DIR', 'VICTORY_DATA_DIR'
if ($Nvidia) { $paths += 'VICTORY_STREAMLINE_DIR' }
Get-ChildItem Env:VICTORY_* | Where-Object { $_.Name -notin $paths } | ForEach-Object { Remove-Item "Env:$($_.Name)" }
$Exe = (Resolve-Path -LiteralPath $Exe).Path
if ($Trainer) {
    $trainerRoot = Join-Path (Split-Path -LiteralPath $Exe) 'shvi'
    $trainerFile = Join-Path $trainerRoot 'plugins/trainer.asi'
    if (Test-Path -LiteralPath "$trainerFile.next-hashes" -PathType Leaf) {
        if (Get-Process victory,darner -ErrorAction SilentlyContinue) {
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
if ($darner) {
    Get-ChildItem Env:DARNER_* | ForEach-Object { Remove-Item "Env:$($_.Name)" }
    # Darner keeps its own folder (%LOCALAPPDATA%\Omega\darner) for its settings file, shader cache and
    # logs, but plays the same saves as the classic runner: its data folder is the classic one
    # (%LOCALAPPDATA%\Omega\data, or VICTORY_DATA_DIR), nothing copied. %LOCALAPPDATA%\Omega
    # itself is never moved (darner-01-keep-victory-folder.patch). Before Darner's first start the
    # saves are backed up once to victory\save-backups\<title>-before-darner-<time>.
    $darnerHome = Join-Path $env:LOCALAPPDATA 'Omega/darner'
    $victoryData = if ($env:VICTORY_DATA_DIR) { $env:VICTORY_DATA_DIR } else { Join-Path $env:LOCALAPPDATA 'Omega/data' }
    $null = [IO.Directory]::CreateDirectory($darnerHome)
    $backedUp = Join-Path $darnerHome 'omega-saves-backed-up'
    if (!(Test-Path -LiteralPath $backedUp) -and (Test-Path -LiteralPath $victoryData)) {
        if (Get-Process victory -ErrorAction SilentlyContinue) { throw 'Close the game normally before the first Darner start backs up the saves.' }
        $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
        foreach ($title in Get-ChildItem -LiteralPath $victoryData -Directory) {
            $backup = Join-Path $env:LOCALAPPDATA "Omega/save-backups/$($title.Name)-before-darner-$stamp"
            foreach ($part in 'saves', 'storage') {
                $from = Join-Path $title.FullName $part
                if (Test-Path -LiteralPath $from) {
                    $null = [IO.Directory]::CreateDirectory($backup)
                    Copy-Item -LiteralPath $from -Destination $backup -Recurse -ErrorAction Stop
                }
            }
        }
        [IO.File]::WriteAllText($backedUp, "Saves backed up to victory\save-backups (*-before-darner-$stamp) before Darner first used $victoryData.`r`n")
    }
    $env:DARNER_DATA_DIR = $victoryData
    # Darner's home is in Omega's folder (scripts/Move-OmegaStorage.ps1), not its default.
    $env:DARNER_HOME = $darnerHome
    if ($CacheDirectory) { $env:DARNER_CACHE_DIR = Join-Path $cacheRoot 'cache-darner' }
    # NVIDIA's DLSS files: the folder chosen in the launcher, else the classic runner's copy.
    $sdk = if ($StreamlineDirectory) { [IO.Path]::GetFullPath($StreamlineDirectory) } else { Join-Path $env:LOCALAPPDATA 'Omega/nvidia-sdk/Streamline/bin/x64' }
    if (Test-Path -LiteralPath (Join-Path $sdk 'sl.interposer.dll') -PathType Leaf) { $env:DARNER_STREAMLINE_DIR = $sdk }
    if ($settings.VICTORY_LOG) { $env:DARNER_LOG = $settings.VICTORY_LOG -replace 'victory_', 'darner_' }
    foreach ($name in 'VICTORY_CACHE_DIR', 'VICTORY_DATA_DIR', 'VICTORY_STREAMLINE_DIR', 'VICTORY_CONFIG') { Remove-Item "Env:$name" -ErrorAction SilentlyContinue }
    $pending = Join-Path $directory 'darner.next'
    if ([IO.File]::Exists($pending)) {
        if (Get-Process darner -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $victory }) {
            throw 'Close the game normally before starting the updated Darner runner.'
        }
        [IO.File]::Replace($pending, $victory, [NullString]::Value)
    }
    $useDlss = !$OriginalGraphics -and $Dlss -ne 'off'
    $launch = @($(if ($PrepareShadersOnly) { 'warm-up' } else { 'play' }), $Exe,
        '--dlss', $(if ($useDlss) { $Dlss } else { 'off' }), '--fg-type', 'dlss')
    if ($PrepareShadersOnly) { $launch += '--progress', (Join-Path $darnerHome 'logs\warm-up.json') }
    if ($Console -eq 'series-s') { $launch += '--series-s' }
    if ($useDlss -and $FrameGeneration -gt 0) { $launch += '--framegen', $FrameGeneration }
    if ($FrameLimit) { $launch += '--fps', $(if ($FrameLimit -eq 'unlimited') { '1000' } else { $FrameLimit }) }
    if ($PreloadShaders) { $launch += '--preload' }
    if ($PerformanceLog) { $launch += '--set', 'DARNER_PANEL=1' }
    if ($WindowTitleStats) { $launch += '--set', 'DARNER_OMEGA_TITLE_STATS=1' }
    # --set survives Darner's environment cleanup and its F1 restart. (Without it the runner
    # still shows omega-icon.png from its own folder: darner-42-omega-window-icon-by-default.patch.)
    $omegaIcon = Join-Path $directory 'omega-icon.png'
    if ([IO.File]::Exists($omegaIcon)) { $launch += '--set', "DARNER_ICON=$omegaIcon" }
    # ScriptHook VI from <game folder>\shvi (darner-07-scripthook-trainer.patch).
    if ($Trainer) { $launch += '--set', 'DARNER_OMEGA_TRAINER=1' }
    # A new darner.exe's first run can stay at a flat frame rate (often 14 fps, Present about
    # 40 ms) for as long as it runs, while every later run is normal (Darner's notes: likely the
    # driver's cache of the program). The first start of each build therefore restarts once by
    # itself after 10 s of scenes and writes this build's mark (DARNER_WARMUP_RESTART, kept to
    # one restart by darner-45-warmup-restart-once.patch). -More @{DARNER_WARMUP_RESTART='0'}: none.
    if (!$PrepareShadersOnly) {
        # (Not $build: PowerShell names are not case-sensitive, so that is the -Build parameter,
        # whose ValidateSet refused the hash and left every build's mark named omega-release.)
        $runnerHash = (Get-FileHash -LiteralPath $victory -Algorithm SHA256).Hash.Substring(0, 16).ToLowerInvariant()
        $warmed = Join-Path $darnerHome "warmed\omega-$runnerHash"
        if (!(Test-Path -LiteralPath $warmed -PathType Leaf)) {
            $launch += '--set', 'DARNER_WARMUP_RESTART=10', '--set', "DARNER_WARMUP_MARK=$warmed"
        }
    }
    foreach ($key in $More.Keys) { $launch += '--set', "$key=$($More[$key])" }
    Invoke-OmegaRunner $victory $launch
    exit $LASTEXITCODE
}
if ($Nvidia) {
    $pending = Join-Path $directory 'victory.next'
    if ([IO.File]::Exists($pending)) {
        if (Get-Process victory -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $victory }) {
            throw 'Close Victory normally before starting the updated NVIDIA runner.'
        }
        [IO.File]::Replace($pending, $victory, [NullString]::Value)
    }
    # The two renderers use separate compiled caches and the same title saves.
    if (!$env:VICTORY_CACHE_DIR) {
        $env:VICTORY_CACHE_DIR = Join-Path $env:LOCALAPPDATA 'Omega/cache-nvidia'
    }
    $sdk = Join-Path $env:LOCALAPPDATA 'Omega/nvidia-sdk/Streamline/bin/x64'
    if (!$env:VICTORY_STREAMLINE_DIR -and (Test-Path -LiteralPath (Join-Path $sdk 'sl.interposer.dll') -PathType Leaf)) {
        $env:VICTORY_STREAMLINE_DIR = $sdk
    }
    if ($settings.VICTORY_LOG) { $env:VICTORY_LOG = $settings.VICTORY_LOG }
    $useDlss = !$OriginalGraphics -and $Dlss -ne 'off'
    $estimate = !$OriginalGraphics -and !$RayTracing
    $options = @{
        VICTORY_MENU_CONSOLE = $Console
        VICTORY_MENU_DLSS = $(if ($useDlss) { $Dlss } else { 'off' })
        VICTORY_MENU_FRAMEGEN = $(if ($useDlss) { $FrameGeneration } else { 0 })
        # No -FrameLimit: the runner's own default, as the warm-up restart (which
        # reads only victory-settings.txt) gets it; a fixed 30 here capped only the first run.
        VICTORY_MENU_FPS = $(if ($FrameLimit -eq 'unlimited') { '1000' } elseif ($FrameLimit) { $FrameLimit } else { '' })
        VICTORY_BVH_BUILDER = $(if ($RayTracing) { '1' } else { '' })
        VICTORY_AMBIENT_ONCE = $(if ($estimate) { '1' } else { '' })
        VICTORY_WINDOW_KB = $(if ($LowMemory) { '2048' } else { '' })
        VICTORY_PANEL = $(if ($PerformanceLog) { '1' } else { '0' })
        VICTORY_OMEGA_AUDIO_TRACE = $(if ($AudioTrace) { '1' } else { '' })

        VICTORY_TEXTURE_CATCHUP = '1'
    }

    if (!$options.VICTORY_MENU_FPS) { $options.Remove('VICTORY_MENU_FPS') }
    if ($settings.VICTORY_FRAME_INTERVAL_MS) {
        $options.VICTORY_FRAME_INTERVAL_MS = $settings.VICTORY_FRAME_INTERVAL_MS
    }

    # The NVIDIA runner supplies its own lighting defaults. Keep the saved
    # renderer options unless this launch explicitly bypasses the fallback.
    if (!$estimate) {
        $options.VICTORY_AMBIENT = ''
        $options.VICTORY_AMBIENT_AIR = ''
        $options.VICTORY_AMBIENT_SPECULAR = ''
    }
    if ($PSBoundParameters.ContainsKey('WaterLight')) {
        $options.VICTORY_WATER_LIGHT = if ($WaterLight) { '1' } else { '' }
    }
    if ($PSBoundParameters.ContainsKey('WaterWave64')) {
        $options.VICTORY_OMEGA_WATER_WAVE64 = if ($WaterWave64) { '1' } else { '0' }
    }
    $env:VICTORY_OMEGA_LAUNCH = ($options.GetEnumerator() | ForEach-Object { "$($_.Key)=$($_.Value)" }) -join [char]10
    $launch = @('play', $Exe, '--fg-type', 'dlss')
    if (!$WarmupRestart -or $PrepareShadersOnly) { $launch += '--set', 'VICTORY_WARMUP_RESTART=0' }
    if ($UnifiedTuning) {
        # Upstream carries command-line switches across an F1 restart.
        $launch += '--set', 'VICTORY_WINDOWS_BAR_MB=1024', '--set', 'VICTORY_THIN_THREADS=6'
    }
    if ($PrepareShadersOnly) { $launch += '--preload-only' }
    elseif ($PreloadShaders) { $launch += '--preload' }
    if ($Trainer) { $launch += '--set', 'VICTORY_OMEGA_TRAINER=1' }
    foreach ($key in $More.Keys) { $launch += '--set', "$key=$($More[$key])" }
    try { Invoke-OmegaRunner $victory $launch } finally { Remove-Item Env:VICTORY_OMEGA_LAUNCH }
    exit $LASTEXITCODE
}
foreach ($k in $settings.Keys) { Set-Item "Env:$k" $settings[$k] }
Push-Location (Join-Path $PSScriptRoot '..')   # victory.toml is looked for here
try { Invoke-OmegaRunner $victory @('run', $Exe, '--console', $Console, '--execute') } finally { Pop-Location }
exit $LASTEXITCODE
