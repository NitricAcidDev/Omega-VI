# JF PC Native Controls (https://git.gtahub.st/jfmmm/jf-pc-native-controls, GPL-3.0-or-later),
# native keyboard and mouse as an optional mod on the launcher's Mods page. Downloads one pinned
# release, checks its SHA-256 and unpacks it into %LOCALAPPDATA%\Omega\mod-data\jf-controls\bundle.
# Nothing is put beside the runner here: the launcher does that for each Story start
# (tools\omega-launcher\ProxyLoader.cs). -Remove deletes the bundle; the player's keys and settings
# in ...\jf-controls\user stay.
param(
    [switch]$Remove,
    [switch]$RequireClosed
)

$ErrorActionPreference = 'Stop'
$version = '1.3.3'
$sha256 = 'e31e77299dcc2a734a5068895453d00151d80c7076dfef3f33911e238402ae0c'

if ($RequireClosed -and (Get-Process omega,victory,darner -ErrorAction SilentlyContinue)) {
    throw 'Close the game before changing JF Native Controls.'
}

$store = Join-Path $env:LOCALAPPDATA 'Omega\mod-data\jf-controls'
$bundle = Join-Path $store 'bundle'

if ($Remove) {
    if (Test-Path -LiteralPath $bundle) { Remove-Item -LiteralPath $bundle -Recurse -Force }
    'JF Native Controls removed: nothing of it loads.'
    return
}

[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
$name = "jf-pc-native-controls-$version.zip"
$url = "https://git.gtahub.st/jfmmm/jf-pc-native-controls/releases/download/v$version/$name"
$null = New-Item -ItemType Directory -Force $store
$zip = Join-Path $store "$name.part.zip"
$staging = Join-Path $store 'bundle.new'
try {
    Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $zip
    if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $sha256) {
        throw "$name does not match its pinned SHA-256: not installed."
    }
    if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force }
    Expand-Archive -LiteralPath $zip -DestinationPath $staging
    if (!(Test-Path -LiteralPath (Join-Path $staging 'mods\native_input.dll'))) {
        throw "$name does not have the mod's DLL: not installed."
    }
    [IO.File]::WriteAllText((Join-Path $staging 'omega-jf.txt'), $version)
    if (Test-Path -LiteralPath $bundle) { Remove-Item -LiteralPath $bundle -Recurse -Force }
    Move-Item -LiteralPath $staging -Destination $bundle
}
finally {
    if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
    if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force }
}
"JF Native Controls $version installed."
