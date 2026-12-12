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
    [switch]$VodkaPreview
)

$ErrorActionPreference = 'Stop'
$version = '1.1.0'
$asset = "kerosene-multiplayer-$version.zip"
$url = "https://github.com/Satanas1275/Kerosene-multiplayer/releases/download/$version/$asset"
$sha256 = '4BC818C36583AA96376135E693D22220F07336D7F951E1260F77FA61D513F207'
$asiSha256 = 'B6242687FE93FC17C6B82BAD19646B6CD2F7E1A098B8CB23A07BCAFA74628397'

if ($RequireClosed -and (Get-Process omega,victory,darner,vodka,larp -ErrorAction SilentlyContinue)) {
    throw 'Close the game before changing Kerosene Multiplayer.'
}

$omega = Join-Path $env:LOCALAPPDATA 'Omega'
$homeName = if ($VodkaPreview) { 'vodka' } else { 'darner' }
$runnerHome = Join-Path $omega $homeName
$mods = Join-Path $runnerHome 'mods'
$marker = Join-Path $mods 'omega-kerosene-multi.txt'
$off = Join-Path $runnerHome 'mods-off'

if ($Remove) {
    # Its settings (name, lobby code) stay in mods-off\Multi for a later install.
    foreach ($name in 'Multi.asi', 'omega-kerosene-multi.txt') {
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

if (!(Test-Path -LiteralPath (Join-Path $mods 'ViceHook.dll')) -or !(Test-Path -LiteralPath (Join-Path $mods 'Kerosene.asi'))) {
    throw 'Install Kerosene first: Kerosene Multiplayer is an addon of its menu.'
}

# The zip, in a folder of its own, checked before anything is taken out of it.
$store = Join-Path $omega "kerosene-multi/$version"
$zip = Join-Path $store $asset
$null = New-Item -ItemType Directory -Force $store
if (!(Test-Path -LiteralPath $zip -PathType Leaf) -or (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $sha256) {
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    $part = "$zip.part"
    Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $part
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
if ((Get-FileHash -LiteralPath $asi -Algorithm SHA256).Hash -ne $asiSha256) { throw "Multi.asi in $asset is not the pinned build: not installed." }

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

Copy-Item -LiteralPath $asi -Destination $mods -Force
foreach ($name in 'LICENSE', 'README.md') {
    $path = Join-Path $unpacked $name
    if (Test-Path -LiteralPath $path) { Copy-Item -LiteralPath $path -Destination $store -Force }
}
Remove-Item -LiteralPath $unpacked -Recurse -Force
[IO.File]::WriteAllText($marker, $version)
"Kerosene Multiplayer $version installed in $mods, off. Turn it on in game: Kerosene (F5) > Addons > Kerosene Multi > Multiplayer."
