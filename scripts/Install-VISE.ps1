# VISE (https://github.com/letilav0/VISE, MIT licence), a script and plugin loader with its own
# trainer menu, as an optional mod on the launcher's Mods page. Downloads a release's Windows
# runner bundle, checks it against GitHub's published SHA-256 and unpacks it into
# %LOCALAPPDATA%\Omega\mod-data\vise\bundle. Nothing is put beside the runner here: the launcher
# does that for each start (tools\omega-launcher\ProxyLoader.cs). The bundle's own installer is
# not run. -Remove deletes the bundle; the player's plugins, scripts and settings in ...\vise\user stay.
param(
    [switch]$Remove,
    [switch]$RequireClosed,
    [ValidatePattern('^v?[0-9]+\.[0-9]+\.[0-9]+$')]
    [string]$ReleaseVersion
)

$ErrorActionPreference = 'Stop'
# The release an install starts from when GitHub cannot be asked for a newer one.
$version = '0.9.7'

if ($RequireClosed -and (Get-Process omega,victory,darner -ErrorAction SilentlyContinue)) {
    throw 'Close the game before changing VISE.'
}

$store = Join-Path $env:LOCALAPPDATA 'Omega\mod-data\vise'
$bundle = Join-Path $store 'bundle'

if ($Remove) {
    if (Test-Path -LiteralPath $bundle) { Remove-Item -LiteralPath $bundle -Recurse -Force }
    'VISE removed: nothing of it loads.'
    return
}

if ($ReleaseVersion) { $version = $ReleaseVersion.TrimStart('v') }
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
$name = "VISE-Runner-Bundle-$version-windows-x64.zip"
$asset = & (Join-Path $PSScriptRoot 'Get-OmegaModReleaseAsset.ps1') -Repository 'letilav0/VISE' -Tag "v$version" -Name $name

$null = New-Item -ItemType Directory -Force $store
$zip = Join-Path $store "$name.part.zip"
$staging = Join-Path $store 'bundle.new'
try {
    Invoke-WebRequest -UseBasicParsing -Uri $asset.Url -OutFile $zip
    if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $asset.Sha256) {
        throw "$name does not match its published SHA-256: not installed."
    }
    if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force }
    Expand-Archive -LiteralPath $zip -DestinationPath $staging
    # The files may sit at the top of the archive or in one folder inside it.
    $root = $staging
    if (!(Test-Path -LiteralPath (Join-Path $root 'xinput1_4.dll'))) {
        $root = Get-ChildItem -LiteralPath $staging -Directory |
            Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'xinput1_4.dll') } |
            Select-Object -First 1 -ExpandProperty FullName
    }
    if (!$root -or !(Test-Path -LiteralPath (Join-Path $root 'vise_core.dll'))) {
        throw "$name does not have VISE's loader files: not installed."
    }
    [IO.File]::WriteAllText((Join-Path $root 'omega-vise.txt'), $version)
    if (Test-Path -LiteralPath $bundle) { Remove-Item -LiteralPath $bundle -Recurse -Force }
    Move-Item -LiteralPath $root -Destination $bundle
}
finally {
    if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
    if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force }
}
"VISE $version installed."
