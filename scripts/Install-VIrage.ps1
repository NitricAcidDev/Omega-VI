# VIrage (https://github.com/VIrage-bench/VIrage, GPL-3.0-or-later), the benchmark on the
# launcher's Benchmark page. Downloads the headless package of one fixed release, checks it against
# the SHA-256 pinned below and unpacks it, licence files included, into
# %LOCALAPPDATA%\Omega\mod-data\virage\package. Nothing is put beside the runner or into the mods
# folder: only a benchmark start loads it (tools\omega-launcher\Web\Backend.Benchmark.cs).
# -Remove deletes the package; results in %LOCALAPPDATA%\Omega\benchmarks stay.
param(
    [switch]$Remove,
    [switch]$RequireClosed
)

$ErrorActionPreference = 'Stop'
# One fixed release, so results stay comparable. Read its changes before moving to another.
$version = '1.0.0'
$sha256 = '6349c732b1658376436b6b7ad213a1a1cd4df438bfdd2c5229542698dcdf62a0'

if ($RequireClosed -and (Get-Process omega,victory,darner -ErrorAction SilentlyContinue)) {
    throw 'Close the game before changing VIrage.'
}

$store = Join-Path $env:LOCALAPPDATA 'Omega\mod-data\virage'
$package = Join-Path $store 'package'

if ($Remove) {
    if (Test-Path -LiteralPath $package) { Remove-Item -LiteralPath $package -Recurse -Force }
    'VIrage removed.'
    return
}

[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
$name = "virage-v$version-headless-win-x64"
$url = "https://github.com/VIrage-bench/VIrage/releases/download/v$version/$name.zip"
$null = New-Item -ItemType Directory -Force $store
$zip = Join-Path $store "$name.part.zip"
$staging = Join-Path $store 'package.new'
try {
    Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $zip
    if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $sha256) {
        throw "$name.zip does not match its pinned SHA-256: not installed."
    }
    if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force }
    Expand-Archive -LiteralPath $zip -DestinationPath $staging
    $root = Join-Path $staging $name
    foreach ($file in 'VIrage-App.exe', 'mods\VIrage.asi', 'mods\VIrage.ini', 'LICENSE') {
        if (!(Test-Path -LiteralPath (Join-Path $root $file) -PathType Leaf)) { throw "$name.zip has no ${file}: not installed." }
    }
    [IO.File]::WriteAllText((Join-Path $root 'omega-virage.txt'), $version)
    if (Test-Path -LiteralPath $package) { Remove-Item -LiteralPath $package -Recurse -Force }
    Move-Item -LiteralPath $root -Destination $package
}
finally {
    if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
    if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force }
}
"VIrage $version installed."
