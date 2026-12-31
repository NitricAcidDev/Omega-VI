# VIrage (https://github.com/VIrage-bench/VIrage, GPL-3.0-or-later), the benchmark on the
# launcher's Benchmark page. Checks the latest stable headless package against GitHub's
# asset SHA-256 and unpacks it, licence files included, into
# %LOCALAPPDATA%\Omega\mod-data\virage\package. Nothing is put beside the runner or into the mods
# folder: only a benchmark start loads it (tools\omega-launcher\Web\Backend.Benchmark.cs).
# -Remove deletes the package; results in %LOCALAPPDATA%\Omega\benchmarks stay.
param(
    [switch]$Remove,
    [switch]$RequireClosed
)

$ErrorActionPreference = 'Stop'
$minimumVersion = '1.1.2'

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
$api = 'https://api.github.com/repos/VIrage-bench/VIrage/releases/latest'
try {
    $release = Invoke-RestMethod -Uri $api -UserAgent 'OmegaLauncher/1.0' -TimeoutSec 15
}
catch {
    throw "Could not check the latest VIrage release on GitHub. Check your connection or try again after the API rate limit resets. $($_.Exception.Message)"
}
if ($release.draft -ne $false -or $release.prerelease -ne $false -or
    [string]$release.tag_name -cnotmatch '^v([0-9]+\.[0-9]+\.[0-9]+)$') {
    throw 'GitHub did not return a stable VIrage release with a valid version.'
}
$version = $Matches[1]
if (([version]$version).Major -ne 1 -or [version]$version -lt [version]$minimumVersion) {
    throw "VIrage $version is incompatible. This launcher needs VIrage 1.x from $minimumVersion onwards."
}
$name = "virage-v$version-headless-win-x64"
$url = "https://github.com/VIrage-bench/VIrage/releases/download/v$version/$name.zip"
$assets = @($release.assets | Where-Object { $_.name -ceq "$name.zip" -and $_.browser_download_url -ceq $url })
if ($assets.Count -ne 1 -or [string]$assets[0].digest -notmatch '^sha256:([a-fA-F0-9]{64})$') {
    throw "GitHub did not provide $name.zip with a SHA-256 digest. VIrage was not installed."
}
$sha256 = $Matches[1]
$null = New-Item -ItemType Directory -Force $store
$id = [guid]::NewGuid().ToString('N')
$zip = Join-Path $store "$id.zip"
$staging = Join-Path $store "package.new-$id"
$previous = Join-Path $store "package.old-$id"
try {
    Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $zip -TimeoutSec 300
    if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $sha256) {
        throw "$name.zip does not match GitHub's SHA-256. VIrage was not installed."
    }
    Expand-Archive -LiteralPath $zip -DestinationPath $staging
    $root = Join-Path $staging $name
    # Keep in step with VirageRun.Routes and the short PortWatch preset.
    foreach ($file in 'VIrage-App.exe', 'mods\VIrage.asi', 'mods\VIrage.ini', 'LICENSE',
        'mods\routes\city_60s.flight', 'mods\routes\city_brickell_50kmh_60s.flight', 'mods\routes\night_fog_60s.flight',
        'mods\tracks\zones\fast-drive.toml', 'mods\tracks\virage-reference.toml', 'mods\tracks\portwatch-short.toml') {
        if (!(Test-Path -LiteralPath (Join-Path $root $file) -PathType Leaf)) { throw "$name.zip has no ${file}: not installed." }
    }
    [IO.File]::WriteAllText((Join-Path $root 'omega-virage.txt'), $version)
    if (Test-Path -LiteralPath $package) { [IO.Directory]::Move($package, $previous) }
    try { [IO.Directory]::Move($root, $package) }
    catch {
        if (Test-Path -LiteralPath $previous) { [IO.Directory]::Move($previous, $package) }
        throw
    }
    if (Test-Path -LiteralPath $previous) { Remove-Item -LiteralPath $previous -Recurse -Force }
}
finally {
    if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
    if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force }
}
"VIrage $version installed."
