# Kerosene Multiplayer (https://github.com/Satanas1275/Kerosene-multiplayer, CC BY-NC-SA 4.0), an
# online free-roam co-op addon for the Kerosene mod menu, as an optional mod on the launcher's
# Mods page. Installs the pinned release into the runner's mods folder
# (%LOCALAPPDATA%\Omega\darner\mods), or takes it out again.
#
# Multi.asi is a Kerosene addon loaded by ViceHook.dll, which Install-Kerosene.ps1 puts there, so
# it needs Kerosene 0.10 or newer. The runner itself loads only *.dll from that folder: without
# Kerosene, or once removed, nothing of it loads and a start costs exactly what it did before.
#
# Network: unlike the game (which darner keeps on loopback), a mod DLL uses the PC's own Winsock.
# When the player turns it on in Kerosene's Addons page (it ships with enabled=0, and an install
# here always writes enabled=0), it fetches https://online-services.rocknite-studio.com/nodes.json
# and keeps a TLS WebSocket open to one of the wss://node-*.rocknite-studio.com relays, run by the
# mod's author (ROCKNITE-STUDIO). Opening its public lobby list fetches that list from the same
# host. Off, it sends nothing.
#
# Downloaded only from the repository's GitHub release, checked against the SHA-256 GitHub
# publishes for that asset and against a pinned hash of Multi.asi, and never run.
param(
    [switch]$Remove,
    [switch]$RequireClosed,
    [switch]$VodkaPreview,
    [ValidatePattern('^1\.[0-9]+\.[0-9]+$')]
    [string]$ReleaseVersion
)

$ErrorActionPreference = 'Stop'
$version = '1.1.1'
$sha256 = '15831637F7EAE233626F8788A1F96835E6CE880B1EEEA3D990916151903CEB9C'
$asiSha256 = '3784124088E9DCDFD8E8EAB36C42173A53EF4B16058FF169590159EB30B324CF'

if ($RequireClosed -and (Get-Process omega,victory,darner,vodka,larp -ErrorAction SilentlyContinue)) {
    throw 'Close the game before changing Kerosene Multiplayer.'
}

$omega = Join-Path $env:LOCALAPPDATA 'Omega'
$runnerHome = if ($VodkaPreview) { $omega } else { Join-Path $omega 'darner' }
$mods = Join-Path $runnerHome 'mods'
$marker = Join-Path $mods 'omega-kerosene-multi.txt'
$off = Join-Path $runnerHome 'mods-off'

if ($Remove) {
    # Its settings (name, lobby code) stay in mods-off\Multi for a later install.
    foreach ($name in 'Multi.asi', 'Multi.asi.off', 'omega-kerosene-multi.txt') {
        $path = Join-Path $mods $name
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
    }
    $data = Join-Path $mods 'Multi'
    if (Test-Path -LiteralPath $data) {
        $null = New-Item -ItemType Directory -Force $off
        $kept = Join-Path $off 'Multi'
        if (Test-Path -LiteralPath $kept) { Remove-Item -LiteralPath $kept -Recurse -Force }
        Move-Item -LiteralPath $data -Destination $kept
    }
    'Kerosene Multiplayer removed: nothing of it loads.'
    return
}

foreach ($dependency in 'ViceHook.dll', 'Kerosene.asi') {
    $file = Join-Path $mods $dependency
    if (!(Test-Path -LiteralPath $file -PathType Leaf) -and !(Test-Path -LiteralPath "$file.off" -PathType Leaf)) {
        throw 'Install Kerosene first: Kerosene Multiplayer is an addon of its menu.'
    }
}

# The fallback release has fixed hashes. For a newer compatible tag, trust
# GitHub's digest for that exact repository, tag, and named release asset.
$useReleaseMetadata = $ReleaseVersion -and ([version]$ReleaseVersion -gt [version]$version)
if ($useReleaseMetadata) { $version = $ReleaseVersion }
$asset = "kerosene-multiplayer-$version.zip"
$url = "https://github.com/Satanas1275/Kerosene-multiplayer/releases/download/$version/$asset"
if ($useReleaseMetadata) {
    $api = "https://api.github.com/repos/Satanas1275/Kerosene-multiplayer/releases/tags/$version"
    $release = Invoke-RestMethod -Uri $api -Headers @{'User-Agent'='OmegaLauncher/1.0'} -TimeoutSec 15
    $entry = @($release.assets | Where-Object { $_.name -ceq $asset -and $_.browser_download_url -ceq $url })
    if ($release.tag_name -cne $version -or $release.draft -or $release.prerelease -or $entry.Count -ne 1 -or
        $entry[0].digest -notmatch '^sha256:[a-fA-F0-9]{64}$' -or $entry[0].size -le 0 -or $entry[0].size -gt 32MB) {
        throw "Could not verify the official Kerosene Multiplayer $version package."
    }
    $sha256 = $entry[0].digest.Substring(7)
    $asiSha256 = $null # The whole verified archive covers Multi.asi.
}
# The zip, in a folder of its own, checked before anything is taken out of it.
$store = Join-Path $omega "kerosene-multi/$version"
$zip = Join-Path $store $asset
$null = New-Item -ItemType Directory -Force $store
if (!(Test-Path -LiteralPath $zip -PathType Leaf) -or (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $sha256) {
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    $part = "$zip.part"
    Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $part -TimeoutSec 45
    $got = (Get-FileHash -LiteralPath $part -Algorithm SHA256).Hash
    if ($got -ne $sha256) {
        Remove-Item -LiteralPath $part -Force
        throw "The downloaded $asset does not match the published SHA-256 ($got): not installed."
    }
    Move-Item -LiteralPath $part -Destination $zip -Force
}

$unpacked = Join-Path $store "unpacked-$homeName"
if (Test-Path -LiteralPath $unpacked) { Remove-Item -LiteralPath $unpacked -Recurse -Force }
Expand-Archive -LiteralPath $zip -DestinationPath $unpacked
$asi = Join-Path $unpacked 'Multi.asi'
$ini = Join-Path $unpacked 'Multi/settings.ini'
if (!(Test-Path -LiteralPath $asi) -or !(Test-Path -LiteralPath $ini)) { throw "$asset has no Multi.asi or Multi\settings.ini: not installed." }
if ($asiSha256 -and (Get-FileHash -LiteralPath $asi -Algorithm SHA256).Hash -ne $asiSha256) { throw "Multi.asi in $asset did not match its release checksum." }

$null = New-Item -ItemType Directory -Force $mods
$data = Join-Path $mods 'Multi'
# Settings kept by an earlier Remove come back; a first install takes the zip's.
$kept = Join-Path $off 'Multi'
if (!(Test-Path -LiteralPath $data) -and (Test-Path -LiteralPath $kept)) { Move-Item -LiteralPath $kept -Destination $data }
$null = New-Item -ItemType Directory -Force $data
$settings = Join-Path $data 'settings.ini'
if (!(Test-Path -LiteralPath $settings)) { Copy-Item -LiteralPath $ini -Destination $settings }
# Always starts off: it goes online only when turned on in Kerosene's Addons page.
$text = [IO.File]::ReadAllText($settings)
$text = [Text.RegularExpressions.Regex]::Replace($text, '(?im)^\s*(enabled|on)\s*=.*$', 'enabled=0')
if ($text -notmatch '(?im)^enabled=0') { $text = "enabled=0`r`n" + $text }
[IO.File]::WriteAllText($settings, $text)

$plugin = Join-Path $mods 'Multi.asi'
if (!(Test-Path -LiteralPath $plugin -PathType Leaf) -and
    ($VodkaPreview -or (Test-Path -LiteralPath "$plugin.off" -PathType Leaf))) {
    $plugin += '.off'
}
if ($RequireClosed -and (Get-Process omega,victory,darner,vodka,larp,sixmoon -ErrorAction SilentlyContinue)) {
    throw 'The game started while preparing the update. Try again after it closes.'
}
$stagedPlugin = $plugin + '.' + [Guid]::NewGuid().ToString('N') + '.part'
try {
    [IO.File]::Copy($asi, $stagedPlugin)
    if ([IO.File]::Exists($plugin)) {
        [IO.File]::Replace($stagedPlugin, $plugin, $plugin + '.previous')
    } else {
        [IO.File]::Move($stagedPlugin, $plugin)
    }
} finally {
    [IO.File]::Delete($stagedPlugin)
}
foreach ($name in 'LICENSE', 'README.md') {
    $path = Join-Path $unpacked $name
    if (Test-Path -LiteralPath $path) { Copy-Item -LiteralPath $path -Destination $store -Force }
}
Remove-Item -LiteralPath $unpacked -Recurse -Force
[IO.File]::WriteAllText($marker, $version)
"Kerosene Multiplayer $version installed in $mods, off. Turn it on in game: Kerosene (F5) > Addons > Kerosene Multi > Multiplayer."
