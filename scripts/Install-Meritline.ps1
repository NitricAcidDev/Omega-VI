# Meritline (https://github.com/iamdopamine/Meritline, MIT code licence), console-style achievement
# pop-ups and a list of the game's 54 achievements, as an optional mod on the launcher's Mods page.
# Installs Achievements.dll into the runner's mods folder (%LOCALAPPDATA%\Omega\darner\mods), or
# takes it out again. The runner loads every *.dll there; removed, nothing of it loads and a start
# costs exactly what it did before.
#
# Omega Runner NG (-CurrentRunner, Omega\mods) maps the game under larp's image name, so it takes the
# newest published Achievements.dll as it is, checked against GitHub's digest: no Rust, no build. The
# names, Gamerscore and icons of the launcher's Achievements page come from the pinned v1.1.0 source.
#
# Why the legacy runner builds it instead: the published DLL only hooks the game when the game's
# image has larp's name (larp-image-<hash>.dll). Darner maps the same game build under its own name
# (darner-image-b99f876b74d4a77f.dll, same SizeOfImage, the game's libHttpClient at the very export
# offsets the mod checks), so the release DLL would sit there showing nothing. This script takes the
# pinned v1.1.0 source, checks every file against a pinned hash, changes three lines and builds it
# with the PC's own Rust (the crate has no dependencies, no build script, nothing is fetched):
#   1. darner's image name is added to the mod's list of known images, under the same size check
#      the mod already makes for larp's AMD image (same game build, same offsets);
#   2. its files go to %LOCALAPPDATA%\Omega\meritline instead of %LOCALAPPDATA%\victory\Achievements;
#   3. its open key becomes Ctrl+Shift+F11, because its own Ctrl+Shift+F8 also presses F8, which the
#      runner reads as a memory flush and 4 Players Co-op and Kerosene Multiplayer read as their keys.
#
# What it does in the game (from reading the source): it swaps two of the game's import slots for
# libHttpClient's SetRequestBody calls and reads, without changing, request bodies that hold
# "progressUpdate" (the game reporting achievement progress); darner keeps the game's own HTTP on
# loopback, the body is still handed over. It draws in two topmost windows of its own, polls the keys
# and XInput (Guide button included) 25 times a second on its own thread, plays a sound on unlock,
# and keeps settings in HKCU\Software\Meritline. With auto-pause on it sends Escape. It has no
# network code of its own: no Winsock, WinHTTP or WinINet, no process creation, no WriteProcessMemory.
param(
    [switch]$Remove,
    [switch]$RequireClosed,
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
$mods = Join-Path $omega $(if ($CurrentRunner) { 'mods' } else { 'darner/mods' })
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

# Runner NG uses the upstream larp image layout, so the published DLL works there unchanged.
if ($CurrentRunner) {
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
    return
}

function Edit-Once([string]$file, [string]$old, [string]$new) {
    $text = [IO.File]::ReadAllText($file)
    $at = $text.IndexOf($old, [StringComparison]::Ordinal)
    if ($at -lt 0 -or $text.IndexOf($old, $at + 1, [StringComparison]::Ordinal) -ge 0) { throw "Meritline source is not the pinned text ($([IO.Path]::GetFileName($file))): not installed." }
    [IO.File]::WriteAllText($file, $text.Remove($at, $old.Length).Insert($at, $new))
}

$cargo = Get-Command cargo -ErrorAction SilentlyContinue
if (!$cargo) { throw 'Meritline is built from source on this PC and needs Rust (rustup.rs): cargo was not found.' }

$store = Join-Path (Get-OmegaModFolder 'meritline-build' $omega) $version
$crate = Get-PinnedSource $store
$runtime = Join-Path $crate 'src/runtime.rs'
Edit-Once $runtime @'
    "larp-image-b99f876b74d4a77f.dll",
];
'@.Replace("`r`n", "`n") @'
    "larp-image-b99f876b74d4a77f.dll",
    // Omega: darner maps the same game build (same size, same import slots) under its own name.
    "darner-image-b99f876b74d4a77f.dll",
];
'@.Replace("`r`n", "`n")
Edit-Once $runtime 'if image.name == KNOWN_IMAGES[1] && image.size != 184995840' 'if (image.name == KNOWN_IMAGES[1] || image.name == KNOWN_IMAGES[2]) && image.size != 184995840'
Edit-Once $runtime 'if image.name == KNOWN_IMAGES[1] && image.size == 184995840' 'if (image.name == KNOWN_IMAGES[1] || image.name == KNOWN_IMAGES[2]) && image.size == 184995840'
Edit-Once (Join-Path $crate 'src/state.rs') 'PathBuf::from(base).join("victory").join("Achievements")' 'PathBuf::from(base).join("Omega").join("meritline")'
Edit-Once (Join-Path $crate 'src/settings.rs') 'pub const DEFAULT_SHORTCUT:usize=CTRL|SHIFT|0x77;' 'pub const DEFAULT_SHORTCUT:usize=CTRL|SHIFT|0x7a; // Omega: Ctrl+Shift+F11 (F8 is the runner''s flush key)'

# Built from the store folder, so no cargo config of the repository or the source applies.
$env:CARGO_TARGET_DIR = Join-Path $store 'target'
Push-Location $store
try {
    # cargo writes its progress ("Compiling ...") to stderr. Under Windows PowerShell with
    # ErrorActionPreference Stop, a redirected stderr line is a terminating error, so the first
    # progress line used to fail the install. Only cargo's exit code decides here.
    $ErrorActionPreference = 'Continue'
    & $cargo.Source build --locked --offline --release --lib --manifest-path (Join-Path $crate 'Cargo.toml') 2>&1 | ForEach-Object { "$_" }
    $exit = $LASTEXITCODE
    $ErrorActionPreference = 'Stop'
    if ($exit -ne 0) { throw "Building Meritline failed (cargo exit $exit): not installed." }
} finally { $ErrorActionPreference = 'Stop'; Pop-Location }
$built = Join-Path $env:CARGO_TARGET_DIR 'release/achievements.dll'
if (!(Test-Path -LiteralPath $built)) { throw 'The Meritline build made no achievements.dll: not installed.' }

$null = New-Item -ItemType Directory -Force $mods
Copy-Item -LiteralPath $built -Destination $dll -Force
Copy-Item -LiteralPath (Join-Path $crate 'LICENSE') -Destination $store -Force

Save-LauncherCatalog $crate
Remove-Item -LiteralPath (Join-Path $store 'src') -Recurse -Force
[IO.File]::WriteAllText($marker, $version)
"Meritline $version installed in $mods. In game: Ctrl+Shift+F11 or the Xbox Guide button opens it."
