# Kerosene, the story-mode mod menu (https://github.com/ACDevkit/Kerosene, MIT), as an optional
# mod on the launcher's Mods page. Installs the pinned release into the runner's mods folder
# (%LOCALAPPDATA%\Omega\darner\mods, the DARNER_HOME play.ps1 sets), or takes it out again.
#
# The runner loads every *.dll in that folder at a start (darner play.rs, load_mods); ViceHook.dll
# then loads Kerosene.asi. Off means neither file is there, so nothing loads and a start costs
# exactly what it did before: no FPS, RAM or startup cost.
#
# Downloaded only from the repository's GitHub release, checked against the SHA-256 GitHub
# publishes for that asset, and never run: only the three menu entries of the zip's mods folder
# are copied (its install.bat is not used). Whatever an install replaces is kept in
# mods-backup\<time>.
param(
    [switch]$Remove,
    [switch]$RequireClosed,
    [Alias('VodkaPreview')]
    [switch]$PreviewRunner,
    [ValidatePattern('^v?0\.[0-9]+\.[0-9]+(?:-alpha)?$')]
    [string]$ReleaseVersion
)

$ErrorActionPreference = 'Stop'
$version = '0.13.5-alpha'
# The package for the managed runner ships the same native mod files with an optional XInput loader.
# The runner's built-in loader handles ViceHook, so only the mods are installed.
$package = if ($PreviewRunner) { 'larp' } else { 'victory-darner' }
$asset = "Kerosene-$version-$package.zip"
$url = "https://github.com/ACDevkit/Kerosene/releases/download/v$version/$asset"
$sha256 = if ($PreviewRunner) { '4B45EC4AFCD5E666E7FAFE6F1897EC344801C5C8EBD1540F3AF5F7274AA3D30E' }
          else { '5BC842421413BBB2D50A7872B497D8502EC036A26A52E21552FD6AC478DDC7A3' }

if ($RequireClosed -and (Get-Process omega,victory,darner,vodka,larp -ErrorAction SilentlyContinue)) {
    throw 'Close the game before changing Kerosene.'
}

$omega = Join-Path $env:LOCALAPPDATA 'Omega'
$runnerHome = if ($PreviewRunner) { $omega } else { Join-Path $omega 'darner' }
. (Join-Path $PSScriptRoot "Move-OmegaMods.ps1")
Move-OmegaModFolders $omega
$mods = Join-Path $runnerHome 'mods'
$marker = Join-Path $mods 'omega-kerosene.txt'
$entries = 'ViceHook.dll', 'Kerosene.asi', 'Kerosene'

if ($Remove) {
    # Kerosene's own settings, bookmarks and outfits stay in mods-off\Kerosene for a later install.
    $off = Get-OmegaModFolder 'off' $omega
    foreach ($name in 'ViceHook.dll', 'Kerosene.asi', 'ViceHook.log', 'omega-kerosene.txt', 'omega-kerosene-trailer-test.txt') {
        $path = Join-Path $mods $name
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
    }
    $data = Join-Path $mods 'Kerosene'
    if (Test-Path -LiteralPath $data) {
        $null = New-Item -ItemType Directory -Force $off
        $kept = Join-Path $off 'Kerosene'
        if (Test-Path -LiteralPath $kept) { Remove-Item -LiteralPath $kept -Recurse -Force }
        Move-Item -LiteralPath $data -Destination $kept
    }
    'Kerosene removed: the runner loads nothing of it.'
    return
}

if ($ReleaseVersion -and $ReleaseVersion.TrimStart('v') -ne $version) {
    $candidate = $ReleaseVersion.TrimStart('v')
    if ([version]($candidate.Split('-')[0]) -ge [version]($version.Split('-')[0])) {
        $version = $candidate
        $asset = "Kerosene-$version-$package.zip"
        $releaseAsset = & (Join-Path $PSScriptRoot 'Get-OmegaModReleaseAsset.ps1') -Repository 'ACDevkit/Kerosene' -Tag "v$version" -Name $asset -AllowPrerelease
        $url = $releaseAsset.Url
        $sha256 = $releaseAsset.Sha256
    }
}

# The zip, in a folder of its own, checked before anything is taken out of it.
$store = Join-Path (Get-OmegaModFolder 'kerosene' $omega) $version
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

$unpacked = Join-Path $store "unpacked-$package"
if (Test-Path -LiteralPath $unpacked) { Remove-Item -LiteralPath $unpacked -Recurse -Force }
Expand-Archive -LiteralPath $zip -DestinationPath $unpacked
foreach ($name in $entries) {
    if (!(Test-Path -LiteralPath (Join-Path $unpacked "mods/$name"))) { throw "$asset has no mods\${name}: not installed." }
}

$null = New-Item -ItemType Directory -Force $mods
# Settings kept by an earlier Remove come back first, so the zip's files go over them as on an update.
$kept = Join-Path (Get-OmegaModFolder 'off' $omega) 'Kerosene'
if (!(Test-Path -LiteralPath (Join-Path $mods 'Kerosene')) -and (Test-Path -LiteralPath $kept)) {
    Move-Item -LiteralPath $kept -Destination (Join-Path $mods 'Kerosene')
}
$backup = Join-Path (Get-OmegaModFolder 'backup' $omega) ((Get-Date -Format 'yyyy-MM-dd_HHmmss'))
foreach ($name in 'ViceHook.dll', 'Kerosene.asi') {
    $path = Join-Path $mods $name
    $new = Join-Path $unpacked "mods/$name"
    if ((Test-Path -LiteralPath $path) -and (Get-FileHash -LiteralPath $path).Hash -ne (Get-FileHash -LiteralPath $new).Hash) {
        $null = New-Item -ItemType Directory -Force $backup
        Copy-Item -LiteralPath $path -Destination $backup -Force
    }
}
Copy-Item -LiteralPath (Join-Path $unpacked 'mods/ViceHook.dll') -Destination $mods -Force
Copy-Item -LiteralPath (Join-Path $unpacked 'mods/Kerosene.asi') -Destination $mods -Force
Copy-Item -Path (Join-Path $unpacked 'mods/Kerosene') -Destination $mods -Recurse -Force
$licences = Join-Path $store "licenses-$package"
if (Test-Path -LiteralPath (Join-Path $unpacked 'licenses')) {
    if (Test-Path -LiteralPath $licences) { Remove-Item -LiteralPath $licences -Recurse -Force }
    Move-Item -LiteralPath (Join-Path $unpacked 'licenses') -Destination $licences
}
Remove-Item -LiteralPath $unpacked -Recurse -Force
[IO.File]::WriteAllText($marker, $version)
# An official install replaces a Trailer Editor PR Test build, so that test's marker goes with it.
$trailerMarker = Join-Path $mods 'omega-kerosene-trailer-test.txt'
if (Test-Path -LiteralPath $trailerMarker) { Remove-Item -LiteralPath $trailerMarker -Force }
# Kerosene menu on F4. Omega's F5 first-person toggle stays in control.
& (Join-Path $PSScriptRoot 'Set-KeroseneKeys.ps1') -Mods $mods -Force
"Kerosene $version installed in $mods. Press F4 in game (controller: RB + d-pad left). Press F5 for Omega first person."
