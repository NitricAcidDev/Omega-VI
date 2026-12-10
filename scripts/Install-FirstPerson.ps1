# First Person Mod (https://github.com/mexht/first-person-mod, MIT) as an optional mod on the
# launcher's Mods page. Installs the pinned release into the runner's mods folder
# (%LOCALAPPDATA%\Omega\darner\mods), or takes it out again.
#
# first_person.asi is a ViceHook plugin: ViceHook.dll, which Install-Kerosene.ps1 puts there,
# loads it, so it needs Kerosene installed. The runner itself loads only *.dll from that folder:
# without Kerosene, or once removed, nothing of it loads and a start costs exactly what it did
# before.
#
# What it does in the game: it turns on GTA VI's own hidden first-person view mode. It redirects
# one call to the camera controller's update (through a stub in int3 padding) and hooks the
# SET_INPUT_EXCLUSIVE native with MinHook; both only after checking the build (PE timestamp
# 1794606036) and the exact bytes at both places, otherwise it logs and does nothing. Its imports
# are KERNEL32, the CRT and ViceHook only: no network, no process creation, no registry.
#
# Keys: its default toggle is F7, which under darner is the GPU panel's hard memory flush, so an
# install here sets toggle_key=116 (F5), a key nothing else in Omega uses.
#
# Downloaded only from the repository's GitHub release, checked against the SHA-256 GitHub
# publishes for that asset and against a pinned hash of first_person.asi, and never run.
param(
    [switch]$Remove,
    [switch]$RequireClosed
)

$ErrorActionPreference = 'Stop'
$version = '0.1.1'
$asset = "first-person-mod-$version.zip"
$url = "https://github.com/mexht/first-person-mod/releases/download/v$version/$asset"
$sha256 = '2CEDC0B78A2B5AD1B67402EEC127FC71B7798E17B56F2F33AEA4817CECE521BB'
$asiSha256 = '86E7D2819372228A6DEA693D16DB751C2BBF463E78B5C1D7B4DFDEF2BFFA5741'
$toggleKey = 116  # VK_F5

if ($RequireClosed -and (Get-Process omega,victory,darner -ErrorAction SilentlyContinue)) {
    throw 'Close the game before changing First Person.'
}

$omega = Join-Path $env:LOCALAPPDATA 'Omega'
$mods = Join-Path $omega 'darner/mods'
$marker = Join-Path $mods 'omega-first-person.txt'
$off = Join-Path $omega 'darner/mods-off'

if ($Remove) {
    # Its settings stay in mods-off\first_person.ini for a later install.
    foreach ($name in 'first_person.asi', 'omega-first-person.txt') {
        $path = Join-Path $mods $name
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
    }
    $ini = Join-Path $mods 'first_person.ini'
    if (Test-Path -LiteralPath $ini) {
        $null = New-Item -ItemType Directory -Force $off
        Move-Item -LiteralPath $ini -Destination (Join-Path $off 'first_person.ini') -Force
    }
    'First Person removed: nothing of it loads.'
    return
}

if (!(Test-Path -LiteralPath (Join-Path $mods 'ViceHook.dll'))) {
    throw 'Install Kerosene first: its ViceHook loads First Person.'
}

# The zip, in a folder of its own, checked before anything is taken out of it.
$store = Join-Path $omega "first-person/$version"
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

$unpacked = Join-Path $store 'unpacked'
if (Test-Path -LiteralPath $unpacked) { Remove-Item -LiteralPath $unpacked -Recurse -Force }
Expand-Archive -LiteralPath $zip -DestinationPath $unpacked
$asi = Join-Path $unpacked 'first_person.asi'
if (!(Test-Path -LiteralPath $asi)) { throw "$asset has no first_person.asi: not installed." }
if ((Get-FileHash -LiteralPath $asi -Algorithm SHA256).Hash -ne $asiSha256) { throw "first_person.asi in $asset is not the pinned build: not installed." }

$null = New-Item -ItemType Directory -Force $mods
# Settings kept by an earlier Remove come back; a first install writes the plugin's defaults,
# with the toggle on F5. A toggle left on F7 (darner's hard flush) moves to F5.
$settings = Join-Path $mods 'first_person.ini'
$kept = Join-Path $off 'first_person.ini'
if (!(Test-Path -LiteralPath $settings) -and (Test-Path -LiteralPath $kept)) { Move-Item -LiteralPath $kept -Destination $settings }
if (!(Test-Path -LiteralPath $settings)) {
    $defaults = @(
        '[first_person]', 'enabled=1', 'in_vehicles=1', 'first_person_value=2', "toggle_key=$toggleKey", '',
        '[third_person]', 'items=1', 'input_exclusive=1', 'rest_sequence=1', 'weapons=1', 'repeated_requests=1', ''
    ) -join "`r`n"
    [IO.File]::WriteAllText($settings, $defaults)
} else {
    $text = [IO.File]::ReadAllText($settings)
    $text = [Text.RegularExpressions.Regex]::Replace($text, '(?im)^(\s*toggle_key\s*=\s*)118\s*$', "`${1}$toggleKey")
    [IO.File]::WriteAllText($settings, $text)
}

Copy-Item -LiteralPath $asi -Destination $mods -Force
foreach ($name in 'LICENSE', 'README.md', 'CHANGELOG.md') {
    $path = Join-Path $unpacked $name
    if (Test-Path -LiteralPath $path) { Copy-Item -LiteralPath $path -Destination $store -Force }
}
Remove-Item -LiteralPath $unpacked -Recurse -Force
[IO.File]::WriteAllText($marker, $version)
"First Person $version installed in $mods. Press F5 in game to switch between first and third person."
