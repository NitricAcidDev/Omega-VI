# Meritline (https://github.com/iamdopamine/Meritline, MIT code licence), console-style achievement
# pop-ups and a list of the game's 54 achievements, as an optional mod on the launcher's Mods page.
# Installs the newest published Achievements.dll, checked against GitHub's digest, into the runner's
# mods folder (%LOCALAPPDATA%\Omega\mods), or takes it out again. The runner loads every *.dll there;
# removed, nothing of it loads and a start costs exactly what it did before. No Rust, no build. The
# names, Gamerscore and icons of the launcher's Achievements page come from the pinned v1.1.0 source.
#
# What it does in the game (from reading the source): it swaps two of the game's import slots for
# libHttpClient's SetRequestBody calls and reads, without changing, request bodies that hold
# "progressUpdate" (the game reporting achievement progress). It draws in two topmost windows of its
# own, polls the keys and XInput (Guide button included) 25 times a second on its own thread, plays a
# sound on unlock, and keeps settings in HKCU\Software\Meritline. With auto-pause on it sends Escape.
# It has no network code of its own: no Winsock, WinHTTP or WinINet, no process creation, no
# WriteProcessMemory.
param(
    [switch]$Remove,
    [switch]$RequireClosed,
    # Accepted from launchers that pass it; there is one runner.
    [switch]$CurrentRunner,
    [ValidatePattern('^v?1\.[0-9]+\.[0-9]+$')]
    [string]$ReleaseVersion
)

$ErrorActionPreference = 'Stop'
$version = '1.1.0'
$url = "https://github.com/iamdopamine/Meritline/archive/refs/tags/v$version.zip"
# SHA-256 over "<file SHA-256> <path>" lines of every file in the tag, sorted by path: GitHub's
# archive zips can be repacked, the files in them cannot change.
$treeSha256 = '2AAA28D11EE117441889C297D23E17438E49F5F721B95225D999A20DF9AF4E4C'

if ($RequireClosed -and (Get-Process omega,victory,darner -ErrorAction SilentlyContinue)) {
    throw 'Close the game before changing Meritline.'
}

$omega = Join-Path $env:LOCALAPPDATA 'Omega'
. (Join-Path $PSScriptRoot 'Move-OmegaMods.ps1')
$mods = Join-Path $omega 'mods'
$dll = Join-Path $mods 'Achievements.dll'
$marker = Join-Path $mods 'omega-meritline.txt'

if ($Remove) {
    # Unlocked achievements stay in %LOCALAPPDATA%\Omega\meritline and its settings in
    # HKCU\Software\Meritline, for a later install; neither is read by anything else.
    foreach ($path in $dll, $marker) {
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
    }
    'Meritline removed: nothing of it loads.'
    return
}

function Get-TreeHash([string]$root) {
    $root = (Resolve-Path -LiteralPath $root).Path.TrimEnd('\') + '\'
    $lines = Get-ChildItem -LiteralPath $root -Recurse -File -Force |
        ForEach-Object { '{0} {1}' -f (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash, $_.FullName.Substring($root.Length).Replace('\', '/') } |
        Sort-Object { $_.Substring(65) } -CaseSensitive
    $bytes = [Text.Encoding]::UTF8.GetBytes(($lines -join "`n") + "`n")
    $sha = [Security.Cryptography.SHA256]::Create()
    try { return ([BitConverter]::ToString($sha.ComputeHash($bytes))).Replace('-', '') } finally { $sha.Dispose() }
}

# The pinned source, in a folder of its own and checked file by file. Returns the unpacked crate.
function Get-PinnedSource([string]$store) {
    $zip = Join-Path $store "Meritline-$version.zip"
    $null = New-Item -ItemType Directory -Force $store
    if (!(Test-Path -LiteralPath $zip -PathType Leaf)) {
        [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
        Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile "$zip.part"
        Move-Item -LiteralPath "$zip.part" -Destination $zip -Force
    }
    $unpacked = Join-Path $store 'src'
    if (Test-Path -LiteralPath $unpacked) { Remove-Item -LiteralPath $unpacked -Recurse -Force }
    Expand-Archive -LiteralPath $zip -DestinationPath $unpacked
    $crate = Join-Path $unpacked "Meritline-$version"
    if (!(Test-Path -LiteralPath (Join-Path $crate 'Cargo.toml'))) { throw "The Meritline $version archive has no Cargo.toml: not installed." }
    $got = Get-TreeHash $crate
    if ($got -ne $treeSha256) {
        Remove-Item -LiteralPath $zip -Force
        throw "The Meritline $version source does not match the pinned files ($got): not installed."
    }
    return $crate
}

# For the launcher's Achievements page: the English names and descriptions (src\catalog_en.tsv),
# each one's Gamerscore (src\data.rs) and the 128 px icons, next to Meritline's own progress.txt.
# They stay in the user's storage: the icons are the game's art, not Omega's to ship.
function Save-LauncherCatalog([string]$crate) {
    $shared = Join-Path $omega 'meritline'
    $null = New-Item -ItemType Directory -Force (Join-Path $shared 'icons')
    $scores = [Text.RegularExpressions.Regex]::Matches([IO.File]::ReadAllText((Join-Path $crate 'src/data.rs')), '\(\s*"(?:[^"\\]|\\.)*"\s*,\s*(\d+)\s*,') |
        ForEach-Object { $_.Groups[1].Value }
    $names = [IO.File]::ReadAllLines((Join-Path $crate 'src/catalog_en.tsv'), [Text.Encoding]::UTF8) | Where-Object { $_ -match '^\d+\t' }
    if ($scores.Count -ne 54 -or $names.Count -ne 54) { throw "Meritline's achievement table is not 54 entries ($($scores.Count) scores, $($names.Count) names): not installed." }
    $catalog = foreach ($line in $names) {
        $id, $name, $how = $line.Split("`t", 3)
        "$id`t$($scores[[int]$id - 1])`t$name`t$how"
    }
    [IO.File]::WriteAllLines((Join-Path $shared 'launcher-catalog.tsv'), [string[]]$catalog, (New-Object Text.UTF8Encoding $false))
    Copy-Item -Path (Join-Path $crate 'icons/*.png') -Destination (Join-Path $shared 'icons') -Force
}

# The runner maps the game under larp's image name, so the published DLL works unchanged.
if ($ReleaseVersion) { $tag = 'v' + $ReleaseVersion.TrimStart('v') }
else {
    # The public feed lists every release and does not count against GitHub's hourly API limit.
    $feed = (Invoke-WebRequest -UseBasicParsing -Uri 'https://github.com/iamdopamine/Meritline/releases.atom' -TimeoutSec 30).Content
    $tag = [regex]::Matches([string]$feed, 'releases/tag/(v1\.[0-9]+\.[0-9]+)"') | ForEach-Object { $_.Groups[1].Value } |
        Sort-Object { [version]$_.Substring(1) } | Select-Object -Last 1
    if (!$tag) { throw 'GitHub lists no Meritline release: not installed.' }
}
$null = New-Item -ItemType Directory -Force $mods
$asset = & (Join-Path $PSScriptRoot 'Get-OmegaModReleaseAsset.ps1') -Repository 'iamdopamine/Meritline' -Tag $tag -Name 'Achievements.dll' -AllowPrerelease
if (!(Test-Path -LiteralPath $dll -PathType Leaf) -and (Test-Path -LiteralPath "$dll.off" -PathType Leaf)) { $dll += '.off' }
$temp = "$dll." + [guid]::NewGuid().ToString('N') + '.part'
try {
    Invoke-WebRequest -UseBasicParsing -Uri $asset.Url -OutFile $temp -TimeoutSec 60
    if ((Get-FileHash -LiteralPath $temp).Hash -ne $asset.Sha256) { throw 'Meritline release checksum did not match.' }
    if (Get-Process omega,victory,darner,vodka,larp,sixmoon -ErrorAction SilentlyContinue) {
        throw 'Close the game before changing Meritline.'
    }
    if (Test-Path -LiteralPath $dll -PathType Leaf) { [IO.File]::Replace($temp, $dll, "$dll.previous") }
    else { [IO.File]::Move($temp, $dll) }
    [IO.File]::WriteAllText($marker, $tag.Substring(1))
    "Meritline $tag installed. Achievement progress was kept. In game: Home or the Xbox Guide button opens it."
} finally { [IO.File]::Delete($temp) }

# The mod works without the launcher's Achievements page, so a failure here only leaves that out.
$shared = Join-Path $omega 'meritline'
if (!(Test-Path -LiteralPath (Join-Path $shared 'launcher-catalog.tsv') -PathType Leaf) -or
    !(Test-Path -LiteralPath (Join-Path $shared 'icons') -PathType Container)) {
    try {
        $store = Join-Path (Get-OmegaModFolder 'meritline-build' $omega) $version
        Save-LauncherCatalog (Get-PinnedSource $store)
        Remove-Item -LiteralPath (Join-Path $store 'src') -Recurse -Force
    } catch { "The launcher's Achievements page has no list yet: $($_.Exception.Message) Reinstall Meritline to try again." }
}
