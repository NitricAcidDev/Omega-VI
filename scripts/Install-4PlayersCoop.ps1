# 4 Players Co-op (https://github.com/vyksav/4PlayersCoop, by vyksav) as an optional mod on the
# launcher's Mods page: 2 to 4 players on one screen in story mode, with a shared camera. Installs
# the pinned release's ScriptHook VI part into <game folder>\shvi, or takes it out again.
#
# The release is made for LARP: its larp-coop.exe (a whole runner of its own) and Play-Coop.cmd are
# never copied or run. Only the plugin (story_probe.asi), its settings (coop.ini) and the co-op
# build of ScriptHook VI's core (shvi_core.dll, which adds the shared camera) are used, through
# the ScriptHook VI host Omega's runner already has (play.ps1 -Coop). Omega's own core, when there
# is one, waits in shvi\omega-core.dll and comes back on Remove.
#
# Off means story_probe.asi and the marker are gone, so the launcher does not pass -Coop and a
# start costs exactly what it did before: no FPS, RAM or startup cost.
#
# Downloaded only from the repository's GitHub release and checked against the SHA-256 GitHub
# publishes for that asset. The release has no licence file: it is downloaded from its author's
# page on request and never shipped with Omega.
param(
    [Parameter(Mandatory)]
    [string]$GameDirectory,
    [switch]$Remove,
    [switch]$RequireClosed,
    [ValidatePattern('^v?1\.[0-9]+\.[0-9]+$')]
    [string]$ReleaseVersion
)

$ErrorActionPreference = 'Stop'
$version = '1.0.0'
$asset = '4PlayersCoop-v1.0-Release.zip'
$url = "https://github.com/vyksav/4PlayersCoop/releases/download/v$version/$asset"
$sha256 = 'B5E856F71F276F67BAB1482ADD2F449691A02CD49BECBB84961DD038F38576BF'
# The files taken out of the zip, checked again after unpacking.
$files = [ordered]@{
    'runtime\shvi\plugins\story_probe.asi' = '88F6A250C45107BCBBDA4B9D673E55C683B670576E7C414109216FEFF1D9AD07'
    'runtime\shvi\shvi_core.dll' = '2A5FA4D788FBAB4B884BF088165E31CB47D9650F8BD072E1940874227B4A2559'
    'runtime\shvi\natives\1794606036.json' = '4CF36D398780C4BC669EB61CEBBCDF2D92EB7C75423119FA1D4561264198F4F7'
}

if ($RequireClosed -and (Get-Process omega, victory, darner, vodka, larp, sixmoon -ErrorAction SilentlyContinue)) {
    throw 'Close the game before changing 4 Players Co-op.'
}
$game = (Resolve-Path -LiteralPath $GameDirectory).Path
if (!(Test-Path -LiteralPath (Join-Path $game 'game_scarlett_master.exe') -PathType Leaf)) {
    throw 'Select the Xbox game folder containing game_scarlett_master.exe.'
}
$shvi = Join-Path $game 'shvi'
$plugin = Join-Path $shvi 'plugins\story_probe.asi'
$pluginOff = "$plugin.off"
if (!(Test-Path -LiteralPath $plugin -PathType Leaf) -and (Test-Path -LiteralPath $pluginOff -PathType Leaf)) {
    $plugin = $pluginOff
}
$core = Join-Path $shvi 'shvi_core.dll'
$omegaCore = Join-Path $shvi 'omega-core.dll'
$marker = Join-Path $shvi 'omega-coop.txt'
$coreReceipt = Join-Path $shvi 'omega-coop-core.sha256'
$coopCoreHash = $files['runtime\shvi\shvi_core.dll']
$oldCoopCoreHash = if (Test-Path -LiteralPath $coreReceipt -PathType Leaf) {
    [IO.File]::ReadAllText($coreReceipt).Trim()
} else {
    $coopCoreHash
}

if ($Remove) {
    foreach ($path in (Join-Path $shvi 'plugins\story_probe.asi'), $pluginOff, $marker, $coreReceipt, (Join-Path $shvi 'probe_status.txt')) {
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
    }
    if (Test-Path -LiteralPath $omegaCore -PathType Leaf) {
        Move-Item -LiteralPath $omegaCore -Destination $core -Force
    } elseif ((Test-Path -LiteralPath $core -PathType Leaf) -and (Get-FileHash -LiteralPath $core).Hash -eq $oldCoopCoreHash) {
        # No ScriptHook VI before the install: the co-op core goes too.
        Remove-Item -LiteralPath $core -Force
    }
    # coop.ini (the number of players) stays for a later install; nothing reads it without the plugin.
    '4 Players Co-op removed: nothing of it loads.'
    return
}

$useReleaseMetadata = $ReleaseVersion -and ([version]($ReleaseVersion.TrimStart('v')) -gt [version]$version)
if ($useReleaseMetadata) {
    $version = $ReleaseVersion.TrimStart('v')
    $asset = "4PlayersCoop-v$version-Windows-x64.zip"
    $releaseAsset = & (Join-Path $PSScriptRoot 'Get-OmegaModReleaseAsset.ps1') -Repository 'vyksav/4PlayersCoop' -Tag "v$version" -Name $asset
    $sha256 = $releaseAsset.Sha256
    $url = $releaseAsset.Url
}

# The zip, in a folder of its own, checked before anything is taken out of it.
$store = Join-Path $env:LOCALAPPDATA "Omega/4playerscoop/$version"
$zip = Join-Path $store $asset
$null = New-Item -ItemType Directory -Force $store
if (!(Test-Path -LiteralPath $zip -PathType Leaf) -or (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $sha256) {
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    $part = "$zip.part"
    Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $part -TimeoutSec 60
    $got = (Get-FileHash -LiteralPath $part -Algorithm SHA256).Hash
    if ($got -ne $sha256) {
        Remove-Item -LiteralPath $part -Force
        throw "The downloaded $asset does not match the published SHA-256 ($got): not installed."
    }
    Move-Item -LiteralPath $part -Destination $zip -Force
}

# Only the needed entries are read out of the zip (its names use backslashes); nothing else of it
# touches the disk, larp-coop.exe and the scripts included.
Add-Type -AssemblyName System.IO.Compression.FileSystem
$unpacked = Join-Path $store 'unpacked'
if (Test-Path -LiteralPath $unpacked) { Remove-Item -LiteralPath $unpacked -Recurse -Force }
$null = New-Item -ItemType Directory -Force $unpacked
$archive = [IO.Compression.ZipFile]::OpenRead($zip)
try {
    foreach ($name in @($files.Keys) + 'runtime\shvi\coop.ini') {
        $entry = $archive.Entries | Where-Object { $_.FullName.Replace('/', '\') -eq $name } | Select-Object -First 1
        if (!$entry) { throw "$asset has no ${name}: not installed." }
        [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, (Join-Path $unpacked (Split-Path $name -Leaf)), $true)
    }
} finally {
    $archive.Dispose()
}
foreach ($name in $files.Keys) {
    $path = Join-Path $unpacked (Split-Path $name -Leaf)
    if (!$useReleaseMetadata -and (Get-FileHash -LiteralPath $path).Hash -ne $files[$name]) { throw "$name in $asset is not the pinned file: not installed." }
}

if ($RequireClosed -and (Get-Process omega,victory,darner,vodka,larp,sixmoon -ErrorAction SilentlyContinue)) {
    throw 'The game started while preparing the 4 Players Co-op update.'
}
$null = New-Item -ItemType Directory -Force (Join-Path $shvi 'plugins'), (Join-Path $shvi 'natives')
# Omega's own ScriptHook VI core (the trainer's) is kept once, for Remove.
if ((Test-Path -LiteralPath $core -PathType Leaf) -and !(Test-Path -LiteralPath $omegaCore) -and
    !(Test-Path -LiteralPath $marker -PathType Leaf) -and (Get-FileHash -LiteralPath $core).Hash -ne $oldCoopCoreHash) {
    Copy-Item -LiteralPath $core -Destination $omegaCore
}
Copy-Item -LiteralPath (Join-Path $unpacked 'shvi_core.dll') -Destination $core -Force
Copy-Item -LiteralPath (Join-Path $unpacked 'story_probe.asi') -Destination $plugin -Force
$natives = Join-Path $shvi 'natives\1794606036.json'
if (!(Test-Path -LiteralPath $natives)) { Copy-Item -LiteralPath (Join-Path $unpacked '1794606036.json') -Destination $natives }
$ini = Join-Path $shvi 'coop.ini'
if (!(Test-Path -LiteralPath $ini)) { Copy-Item -LiteralPath (Join-Path $unpacked 'coop.ini') -Destination $ini }
Remove-Item -LiteralPath $unpacked -Recurse -Force
[IO.File]::WriteAllText($coreReceipt, (Get-FileHash -LiteralPath $core).Hash)
[IO.File]::WriteAllText($marker, $version)
"4 Players Co-op $version installed in $shvi. Press F8 in offline story mode (controller: L3 + R3)."
