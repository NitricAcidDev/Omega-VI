#Requires -Version 5.1
[CmdletBinding()]
param(
    [string]$GameFolder,
    [string]$DemoRoot,
    [switch]$ShowLaunch,
    [switch]$LaunchPlan,
    [switch]$Launch
)

$ErrorActionPreference = 'Stop'
$omega = Join-Path $env:LOCALAPPDATA 'Omega'
$repo = Split-Path -Parent $PSScriptRoot
$version = '0.6.2'
$zipHash = '825A7727980AAEE9FAEB8F1825960881A99916BBBBA2D527D284FF4F1134C4FC'
$installerHash = '2202DB6EDF5D9E1EC9B8A4836A884C895B8D23D60E223325B3E68C6CFFB7E78E'
$runtimeHash = 'AB4BC6F80B43A7AE5D455F134F9271F3EE522858BE4AF313FFE02623A79FF879'
$gameHash = 'E95020B2FA4A721DB3DF59FDECF75621730AC559D8835252F6C3B658D5A08993'
$loader = 'amd_fidelityfx_loader_xbox.dll'
$originalLoader = 'amd_fidelityfx_loader_xbox_original.dll'
$packageMetadata = @('.pri','.alignmentchunk','.png')

function Assert-GameClosed {
    if (Get-Process omega,darner,larp,vodka,sixmoon -ErrorAction SilentlyContinue) {
        throw 'Close the game before preparing or starting the TrueKeys demo.'
    }
}

function Test-Hash([string]$Path, [string]$Expected) {
    (Test-Path -LiteralPath $Path -PathType Leaf) -and
        (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash -eq $Expected
}

function Initialize-ContentTree([string]$Source, [string]$Destination, [string]$Root) {
    if (!(Test-Path -LiteralPath $Source -PathType Container)) {
        throw "The selected game is missing a required content folder: $Source."
    }
    $installed = Get-Item -LiteralPath $Destination -Force -ErrorAction SilentlyContinue
    if ($installed -and !($installed.Attributes -band [IO.FileAttributes]::ReparsePoint)) { return }
    if ($installed -and ($installed.LinkType -ne 'Junction' -or
        !([IO.Path]::GetFullPath($installed.Target).TrimEnd('\')).Equals($Source, [StringComparison]::OrdinalIgnoreCase))) {
        throw "The demo content link has an unexpected target: $Destination. Choose a fresh -DemoRoot."
    }

    # Keep the package directory tree real. Only the immutable archives share
    # storage with the original install.
    $pending = Join-Path $Root ('content-stage-' + [Guid]::NewGuid().ToString('N'))
    $oldLink = $pending + '.junction'
    $null = [IO.Directory]::CreateDirectory($pending)
    $moved = $false
    try {
        foreach ($entry in Get-ChildItem -LiteralPath $Source -Recurse -Force) {
            if ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) {
                throw "The source content folder contains a link: $($entry.Name)."
            }
            $target = Join-Path $pending ($entry.FullName.Substring($Source.Length + 1))
            if ($entry.PSIsContainer) {
                $null = [IO.Directory]::CreateDirectory($target)
            } else {
                $null = [IO.Directory]::CreateDirectory((Split-Path -Parent $target))
                if ($entry.Extension -in '.rpf','.xvd','.ttpf') {
                    $null = New-Item -ItemType HardLink -Path $target -Target $entry.FullName
                } else {
                    Copy-Item -LiteralPath $entry.FullName -Destination $target
                }
            }
        }
        if ($installed) {
            [IO.Directory]::Move($Destination, $oldLink)
            $moved = $true
        }
        $null = [IO.Directory]::CreateDirectory((Split-Path -Parent $Destination))
        [IO.Directory]::Move($pending, $Destination)
        if ($moved) { [IO.Directory]::Delete($oldLink) }
    } catch {
        if ($moved -and !(Test-Path -LiteralPath $Destination)) {
            [IO.Directory]::Move($oldLink, $Destination)
        }
        throw
    } finally {
        if ((Split-Path -Parent ([IO.Path]::GetFullPath($pending))) -eq $Root -and
            (Test-Path -LiteralPath $pending -PathType Container)) {
            Remove-Item -LiteralPath $pending -Recurse -Force
        }
    }
}

Assert-GameClosed
$profile = $omega
$index = Join-Path $omega 'player-profiles.json'
if (Test-Path -LiteralPath $index -PathType Leaf) {
    $selected = (Get-Content -LiteralPath $index -Raw | ConvertFrom-Json).Selected
    if ($selected -in 1,2,3) { $profile = Join-Path $omega ('profiles/' + (1 + $selected)) }
}
$settingsFile = Join-Path $profile 'launcher-ng/settings.json'
$settings = if (Test-Path -LiteralPath $settingsFile -PathType Leaf) {
    Get-Content -LiteralPath $settingsFile -Raw | ConvertFrom-Json
}
if (!$GameFolder) { $GameFolder = $settings.Folder }
if (!$GameFolder) { throw 'Select the game folder in Omega or pass -GameFolder.' }
$GameFolder = (Resolve-Path -LiteralPath $GameFolder).ProviderPath.TrimEnd('\')
if (!$DemoRoot) { $DemoRoot = Join-Path ([IO.Path]::GetPathRoot($GameFolder)) 'Omega/truekeys-demo' }
$DemoRoot = [IO.Path]::GetFullPath($DemoRoot).TrimEnd('\')
$comparison = [StringComparison]::OrdinalIgnoreCase
if ($DemoRoot.Equals($GameFolder, $comparison) -or $DemoRoot.StartsWith($GameFolder + '\', $comparison) -or
    $GameFolder.StartsWith($DemoRoot + '\', $comparison) -or
    $DemoRoot.Equals($repo, $comparison) -or $DemoRoot.StartsWith($repo + '\', $comparison)) {
    throw 'Choose a demo folder outside the game folder and repository.'
}
if ([IO.Path]::GetPathRoot($GameFolder) -ne [IO.Path]::GetPathRoot($DemoRoot)) {
    throw 'The demo and game folder must be on the same drive for archive hard links.'
}
$game = Get-ChildItem -LiteralPath $GameFolder -File -Filter '*.exe' |
    Where-Object { Test-Hash $_.FullName $gameHash } | Select-Object -First 1
if (!$game) { throw 'TrueKeys v0.6.2 requires its supported game build.' }
if (!(Test-Path -LiteralPath (Join-Path $GameFolder $loader) -PathType Leaf) -or
    (Test-Path -LiteralPath (Join-Path $GameFolder $originalLoader)) -or (Test-Hash (Join-Path $GameFolder $loader) $runtimeHash)) {
    throw 'Choose a game folder with its original FidelityFX loader.'
}

$title = Join-Path $DemoRoot 'game'
$data = Join-Path $DemoRoot 'data'
$marker = Join-Path $DemoRoot 'ready.txt'
$logs = Join-Path $DemoRoot 'logs'
$null = New-Item -ItemType Directory -Force $DemoRoot,$logs
$lease = [IO.File]::Open((Join-Path $DemoRoot 'prepare.lock'), 'OpenOrCreate', 'ReadWrite', 'None')
try {
    if (!(Test-Path -LiteralPath $marker)) {
        if (Test-Path -LiteralPath $title) { throw 'A partial demo exists. Pass -DemoRoot with a fresh path.' }
        $zip = Join-Path $DemoRoot "truekeys-$version-windows.zip"
        if (!(Test-Hash $zip $zipHash)) {
            $pending = $zip + '.part'
            try {
                $url = "https://github.com/FiveNine/truekeys/releases/download/v$version/truekeys-$version-windows.zip"
                Invoke-WebRequest -Uri $url -OutFile $pending -UseBasicParsing -TimeoutSec 45
                if (!(Test-Hash $pending $zipHash)) { throw 'TrueKeys release checksum mismatch.' }
                Move-Item -LiteralPath $pending -Destination $zip -Force
            } finally {
                if (Test-Path -LiteralPath $pending) { Remove-Item -LiteralPath $pending }
            }
        }
        $package = Join-Path $DemoRoot 'package'
        if (!(Test-Path -LiteralPath $package)) { Expand-Archive -LiteralPath $zip -DestinationPath $package }
        $installer = Join-Path $package "truekeys-$version/truekeys.exe"
        if (!(Test-Hash $installer $installerHash) -or
            !(Test-Hash (Join-Path (Split-Path -Parent $installer) 'truekeys.dll') $runtimeHash)) {
            throw 'TrueKeys installer or runtime checksum mismatch.'
        }

        $null = New-Item -ItemType Directory -Path $title
        foreach ($file in Get-ChildItem -LiteralPath $GameFolder -File) {
            $target = Join-Path $title $file.Name
            if ($file.Extension -in '.rpf','.xvd') {
                $null = New-Item -ItemType HardLink -Path $target -Target $file.FullName
            } elseif ($file.FullName -eq $game.FullName -or $file.Extension -in '.dll','.bin','.xml','.config') {
                Copy-Item -LiteralPath $file.FullName -Destination $target
            }
        }
        foreach ($tree in 'pack','data/ttdb') {
            Initialize-ContentTree (Join-Path $GameFolder $tree) (Join-Path $title $tree) $DemoRoot
        }
        $bindings = Join-Path $title 'bindings.ini'
        [IO.File]::WriteAllText($bindings, "Enabled = 0" + [Environment]::NewLine)
        $installerArgs = @('--install', ('"' + $title + '"'), '--no-vodka')
        $job = Start-Process $installer -ArgumentList $installerArgs -WorkingDirectory (Split-Path -Parent $installer) -WindowStyle Hidden -PassThru -RedirectStandardOutput (Join-Path $logs 'install.log') -RedirectStandardError (Join-Path $logs 'install.err')
        if (!$job.WaitForExit(30000)) { $job.Kill(); throw 'TrueKeys setup timed out.' }
        if ($job.ExitCode) { throw "TrueKeys setup failed with code $($job.ExitCode)." }
        if (!(Test-Hash (Join-Path $title $loader) $runtimeHash)) { throw 'TrueKeys did not install its verified runtime.' }

        Assert-GameClosed
        $originalData = Join-Path $profile 'data'
        $null = New-Item -ItemType Directory -Path $data
        if (Test-Path -LiteralPath $originalData -PathType Container) {
            foreach ($sourceTitle in Get-ChildItem -LiteralPath $originalData -Directory | Where-Object Name -Match '^[0-9a-fA-F]{8}$') {
                $targetTitle = Join-Path $data $sourceTitle.Name
                $null = New-Item -ItemType Directory -Path $targetTitle
                foreach ($name in 'saves','storage','settings.ini') {
                    $source = Join-Path $sourceTitle.FullName $name
                    if (Test-Path -LiteralPath $source) {
                        Copy-Item -LiteralPath $source -Destination $targetTitle -Recurse
                    }
                }
            }
            if (Get-ChildItem -LiteralPath $data -Recurse -Force -Attributes ReparsePoint) {
                throw 'The copied profile contains links. Choose a fresh demo folder and a profile with local saves.'
            }
        }
        foreach ($name in 'settings.ini','output.txt','ray-tracing.txt') {
            $source = Join-Path $profile $name
            if (Test-Path -LiteralPath $source -PathType Leaf) { Copy-Item -LiteralPath $source -Destination $DemoRoot }
        }
        [IO.File]::WriteAllText($marker, $GameFolder)
    }

    if ([IO.File]::ReadAllText($marker) -ne $GameFolder -or
        !(Test-Hash (Join-Path $title $loader) $runtimeHash) -or
        !(Test-Hash (Join-Path $title $game.Name) $gameHash) -or
        !(Test-Path -LiteralPath (Join-Path $title 'truekeys.ini') -PathType Leaf) -or
        !(Test-Path -LiteralPath (Join-Path $title 'input_icons_truekeys.gfx') -PathType Leaf) -or
        !(Test-Path -LiteralPath (Join-Path $title $originalLoader) -PathType Leaf)) {
        throw 'The demo files are incomplete or belong to a different game folder. Use a fresh -DemoRoot.'
    }
    foreach ($tree in 'pack','data/ttdb') {
        Initialize-ContentTree (Join-Path $GameFolder $tree) (Join-Path $title $tree) $DemoRoot
    }

    # Existing demos can receive the package metadata without restaging saves,
    # modifications to TrueKeys bindings, or the linked game archives.
    foreach ($metadata in Get-ChildItem -LiteralPath $GameFolder -File | Where-Object Extension -In $packageMetadata) {
        $destination = Join-Path $title $metadata.Name
        if (!(Test-Path -LiteralPath $destination)) {
            Copy-Item -LiteralPath $metadata.FullName -Destination $destination
        }
    }
    $trueKeysIni = Join-Path $title 'truekeys.ini'
    $refined = Join-Path $DemoRoot 'omega-input-v1'
    if (!(Test-Path -LiteralPath $refined)) {
        # TrueKeys owns gameplay look, but it must leave the cursor free for
        # Omega's F1 overlay. Apply this once and keep later edits to the INI.
        $originalIni = [IO.File]::ReadAllText($trueKeysIni)
        $text = $originalIni
        $text = [regex]::Replace($text, '(?m)^([ 	]*confine_cursor[ 	]*=[ 	]*)true(?![A-Za-z0-9_])', '${1}false')
        # Refine the stock layout only. Keep a player's existing custom
        # confirmation keys and keep Space as the on-foot jump key.
        $stockConfirm = 'Space = FRONTEND_ACCEPT GAME_MENU_ACCEPT FRONTEND_RDOWN SKIP_CUTSCENE'
        $stockMap = 'Space = MAP_MENU_ACCEPT FEED_MESSAGE_ACCEPT PHONE_NOTIFICATION_ACCEPT'
        $stockAlias = 'Enter = key:Space       # accept (Space is the native accept key)'
        if ($text.Contains($stockConfirm) -and $text.Contains($stockMap) -and $text.Contains($stockAlias)) {
            $text = $text.Replace($stockConfirm, 'Enter = FRONTEND_ACCEPT GAME_MENU_ACCEPT FRONTEND_RDOWN SKIP_CUTSCENE')
            $text = $text.Replace($stockMap, 'Enter = MAP_MENU_ACCEPT FEED_MESSAGE_ACCEPT PHONE_NOTIFICATION_ACCEPT')
            $text = $text.Replace($stockAlias + [Environment]::NewLine, '').Replace($stockAlias + "`n", '')
            $text = $text.Replace('Mouse1 = key:Space     # over an item (see menu_click_on_item)',
                'Mouse1 = key:Enter     # over an item (see menu_click_on_item)')
        }
        if ($text -cne $originalIni) {
            $nextIni = $trueKeysIni + '.omega-pending'
            [IO.File]::WriteAllText($nextIni, $text)
            [IO.File]::Replace($nextIni, $trueKeysIni, $trueKeysIni + '.before-omega-input-v1')
        }
        [IO.File]::WriteAllText($refined, '1')
    }
    if (!$Launch -and !$ShowLaunch -and !$LaunchPlan) {
        Write-Output "TrueKeys demo installed at $DemoRoot"
        return
    }

    $slots = Join-Path $omega 'Omega-RunnerNG'
    $slotName = (Get-Content -LiteralPath (Join-Path $slots 'current.txt') -Raw).Trim()
    if ($slotName -cnotmatch '^v\d+-[a-f0-9]+-[a-f0-9]+$') { throw 'The installed runner slot is invalid.' }
    $slot = Join-Path $slots $slotName
    $runner = Join-Path $slot 'omega.exe'
    if (!(Test-Path -LiteralPath $runner -PathType Leaf)) { throw 'Install Omega Runner NG before starting the demo.' }

    $stamp = [DateTime]::UtcNow.ToString('yyyyMMdd-HHmmss-fff')
    $runLog = Join-Path $logs "runner-$stamp-$PID.log"
    $start = [Diagnostics.ProcessStartInfo]::new($runner)
    $start.WorkingDirectory = $slot
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $console = if ($settings.SeriesX) { 'series-x' } else { 'series-s' }
    $titleExe = Join-Path $title $game.Name
    $runnerArgs = @('run', $titleExe, '--execute', '--console', $console)
    $start.Arguments = 'run "' + $titleExe + '" --execute --console ' + $console
    $envs = @{
        LARP_GAME_DIR = $title
        LARP_DATA_DIR = $data
        LARP_CACHE_DIR = Join-Path $omega 'cache'
        LARP_MNK = '0'
        LARP_MOUSE_RAW_THREAD = '0'
        LARP_MNK_BINDINGS = Join-Path $title 'bindings.ini'
        DARNER_MNK_BINDINGS = Join-Path $title 'bindings.ini'
        LARP_PROMPTS = 'xbox'
        LARP_NO_MODS = '1'
        LARP_LAZY_PIPELINES = '0'
        LARP_FRAME_GENERATION = 'off'
        OMEGA_F1_SOFTWARE_CURSOR = '1'
        LARP_LOG = 'info'
        LARP_LOG_FILE = $runLog
        LARP_MEM_LOG = '1'
        LARP_SHADER_REPLACE = Join-Path $slot 'shader-replace'
        LARP_DLSS_PATH = Join-Path $slot 'dlss'
        LARP_STREAMLINE_DIR = Join-Path $slot 'streamline'
        LARP_FSR_PATH = Join-Path $slot 'fsr'
        LARP_XESS_PATH = Join-Path $slot 'xess'
        DARNER_HOME = $DemoRoot
        OMEGA_START_MENU = '0'
        OMEGA_GRAPHICS_FILE = Join-Path $DemoRoot 'settings.ini'
        OMEGA_SESSION_MULTIPLAYER = '0'
        OMEGA_PREVIEW_VI_MP = '0'
        OMEGA_PREVIEW_KEROSENE_MP = '0'
        OMEGA_OFFLINE_SESSION = '1'
        OMEGA_SINGLE_MODE = 'story'
    }
    if ($env:OMEGA_TRUEKEYS_ALLOW_FRAME_GENERATION -eq '1') { $envs.Remove('LARP_FRAME_GENERATION') }
    if ($env:OMEGA_F1_SOFTWARE_CURSOR -eq '0') { $envs.OMEGA_F1_SOFTWARE_CURSOR = '0' }
    if ($settings.CacheFolder) { $envs.LARP_CACHE_DIR = $settings.CacheFolder }
    if ($settings.StreamlineFolder) { $envs.LARP_STREAMLINE_DIR = $settings.StreamlineFolder }
    $rtFile = Join-Path $DemoRoot 'ray-tracing.txt'
    $output = Join-Path $DemoRoot 'output.txt'
    if (Test-Path -LiteralPath $rtFile -PathType Leaf) { $envs.LARP_RT = (Get-Content -LiteralPath $rtFile -Raw).Trim() }
    if (Test-Path -LiteralPath $output -PathType Leaf) { $envs.LARP_RESOLUTION = (Get-Content -LiteralPath $output -Raw).Trim() }
    foreach ($pair in $envs.GetEnumerator()) { $start.EnvironmentVariables[$pair.Key] = $pair.Value }

    Assert-GameClosed
    if ($LaunchPlan) {
        [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
        [pscustomobject]@{ Runner=$runner; Arguments=$runnerArgs; Environment=$envs } | ConvertTo-Json -Compress -Depth 3
        return
    }
    if ($ShowLaunch) {
        [pscustomobject]@{
            Runner = $start.FileName
            Arguments = $runnerArgs
            Data = $start.EnvironmentVariables['LARP_DATA_DIR']
            Log = $start.EnvironmentVariables['LARP_LOG_FILE']
            OmegaKeyboard = $start.EnvironmentVariables['LARP_MNK']
            OmegaRawMouseThread = $start.EnvironmentVariables['LARP_MOUSE_RAW_THREAD']
            OmegaPrompts = $start.EnvironmentVariables['LARP_PROMPTS']
            ExtraModsDisabled = $start.EnvironmentVariables['LARP_NO_MODS']
        }
        return
    }
    $process = [Diagnostics.Process]::Start($start)
    if (!$process) { throw 'Omega Runner NG did not start.' }
    try { Write-Output "Started the offline TrueKeys demo (PID $($process.Id)). Log: $runLog" }
    finally { $process.Dispose() }
} finally {
    $lease.Dispose()
}
