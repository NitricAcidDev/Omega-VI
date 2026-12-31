# VIrage (https://github.com/VIrage-bench/VIrage, GPL-3.0-or-later), the benchmark on the
# launcher's Benchmark page. Downloads the latest stable headless package, checks it against
# the SHA256SUMS published with that release and unpacks it, licence files included, into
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
# GitHub's ordinary pages, not its API: the API allows 60 requests an hour for a whole connection.
$releases = 'https://github.com/VIrage-bench/VIrage/releases'
$kept = 'An installed VIrage stays as it is and keeps working.'
try {
    $request = [Net.HttpWebRequest]::Create("$releases/latest")
    $request.Method = 'HEAD'
    $request.AllowAutoRedirect = $false
    $request.UserAgent = 'OmegaLauncher/1.0'
    $request.Timeout = 15000
    $response = $request.GetResponse()
    try { $location = [string]$response.Headers['Location'] } finally { $response.Close() }
}
catch {
    $failed = $_.Exception
    while ($failed -and !($failed -is [Net.WebException])) { $failed = $failed.InnerException }
    $wait = 0
    if ($failed -and $failed.Response) { $null = [int]::TryParse([string]$failed.Response.Headers['Retry-After'], [ref]$wait) }
    $when = if ($wait -gt 0) { "Try again after $((Get-Date).AddSeconds($wait).ToString('HH:mm'))." } else { 'Try again in a few minutes.' }
    throw "Could not reach VIrage's releases on GitHub. $when $kept"
}
if ($location -cnotmatch ('^' + [regex]::Escape($releases) + '/tag/v([0-9]+\.[0-9]+\.[0-9]+)$')) {
    throw "GitHub did not name a stable VIrage release. Try again in a few minutes. $kept"
}
$version = $Matches[1]
if (([version]$version).Major -ne 1 -or [version]$version -lt [version]$minimumVersion) {
    throw "VIrage $version is incompatible. This launcher needs VIrage 1.x from $minimumVersion onwards."
}
$name = "virage-v$version-headless-win-x64"
$url = "https://github.com/VIrage-bench/VIrage/releases/download/v$version/$name.zip"
$null = New-Item -ItemType Directory -Force $store
$id = [guid]::NewGuid().ToString('N')
$zip = Join-Path $store "$id.zip"
$staging = Join-Path $store "package.new-$id"
$previous = Join-Path $store "package.old-$id"
$sums = Join-Path $store "$id.sums"
try {
    try {
        Invoke-WebRequest -UseBasicParsing -Uri "$releases/download/v$version/SHA256SUMS" -OutFile $sums -TimeoutSec 60
        Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $zip -TimeoutSec 300
    }
    catch { throw "Could not download VIrage $version from GitHub. Try again in a few minutes. $kept" }
    $lines = @(Get-Content -LiteralPath $sums | Where-Object { $_ -cmatch ('^([a-fA-F0-9]{64})\s+\*?' + [regex]::Escape("$name.zip") + '$') })
    if ($lines.Count -ne 1) { throw "VIrage $version publishes no SHA-256 for $name.zip. It was not installed." }
    $sha256 = $lines[0].Substring(0, 64)
    if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $sha256) {
        throw "$name.zip does not match the release's SHA-256. VIrage was not installed."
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
    if (Test-Path -LiteralPath $sums) { Remove-Item -LiteralPath $sums -Force }
    if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
    if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force }
}
"VIrage $version installed."
