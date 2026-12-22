# Kerosene "Trailer Editor PR Test": EXPERIMENTAL. The latest Kerosene release (or -Tag) built from source with
# ACDevkit/Kerosene pull request 254 (Vehicle > Trailer Management) applied, as an optional mod on the
# launcher's Mods page. Not verified in game: the PR's own test notes list in-game testing as pending.
#
# What it does: installs the official Kerosene 0.13.5-alpha first (Install-Kerosene.ps1), then
# replaces only Kerosene.asi with a build of the same source plus the PR. The source is the GitHub
# tag archive, checked against a pinned SHA-256. The patch is in scripts\kerosene-patches, checked
# against a pinned SHA-256, and must apply to that tag with git apply, or nothing is built. The
# PR's tests\ files are left out (the build does not need them). The build uses the Visual Studio
# C++ tools already on this PC (vswhere finds them; build.bat builds Kerosene.asi with MSVC).
#
# Off (or -Remove): Install-Kerosene.ps1 copies the official Kerosene.asi back over the test build,
# and the marker file goes. Kerosene's settings and bookmarks are not touched.
# Kerosene updates: Install-Kerosene.ps1 removes the test marker when it installs the official file,
# so the launcher shows this option as off after an update. Turn it on again to rebuild.
param(
    [switch]$Remove,
    [switch]$RequireClosed,
    # The Omega VI runner's mods folder (%LOCALAPPDATA%\Omega\mods), as for Install-Kerosene.ps1; without it the legacy runner's.
    [Alias('VodkaPreview')]
    [switch]$PreviewRunner,
    # Empty: the latest Kerosene release (or 0.13.5-alpha when GitHub does not answer).
    [string]$Tag
)

$ErrorActionPreference = 'Stop'
$fallbackTag = 'v0.13.5-alpha'
$patchFile = Join-Path $PSScriptRoot 'kerosene-patches\254-trailer-management.patch'
$patchSha256 = 'B49E682FD24BE11F45D86016F487BFEB6C1580410E62BCA7986FE2E5E4D2871E'

if ($RequireClosed -and (Get-Process omega,victory,darner,vodka,larp -ErrorAction SilentlyContinue)) {
    throw 'Close the game before changing Kerosene.'
}

$omega = Join-Path $env:LOCALAPPDATA 'Omega'
. (Join-Path $PSScriptRoot 'Move-OmegaMods.ps1')
Move-OmegaModFolders $omega
$mods = Join-Path $omega $(if ($PreviewRunner) { 'mods' } else { 'darner\mods' })
$marker = Join-Path $mods 'omega-kerosene-trailer-test.txt'
$installer = Join-Path $PSScriptRoot 'Install-Kerosene.ps1'
. (Join-Path $PSScriptRoot 'lib\Add-PatchByAnchors.ps1')

if ($Remove) {
    & $installer -RequireClosed:$RequireClosed -PreviewRunner:$PreviewRunner
    if (Test-Path -LiteralPath $marker) { Remove-Item -LiteralPath $marker -Force }
    'Kerosene Trailer Editor PR Test removed: the official Kerosene is back.'
    return
}

$git = (Get-Command git.exe -ErrorAction SilentlyContinue).Source
if (!$git) { $git = 'C:\Program Files\Git\cmd\git.exe' }
if (!(Test-Path -LiteralPath $git)) { throw 'Git for Windows is needed to apply the patch. Install it, then turn this on again.' }

# Visual Studio's C++ tools: vswhere by its full path, then the compiler's own folders set by hand.
# (vcvars64.bat is not used: it fails on this PC's install path, which has brackets in it.)
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
if (!(Test-Path -LiteralPath $vswhere)) { throw 'Visual Studio Build Tools with the C++ workload are not installed: the Trailer Editor PR Test needs them.' }
$vsPath = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath | Select-Object -First 1
if (!$vsPath) { throw 'Visual Studio Build Tools with the C++ workload are not installed: the Trailer Editor PR Test needs them.' }
$msvcVersion = (Get-Content -LiteralPath (Join-Path $vsPath 'VC\Auxiliary\Build\Microsoft.VCToolsVersion.default.txt')).Trim()
$msvc = Join-Path $vsPath "VC\Tools\MSVC\$msvcVersion"
$kits = (Get-ItemProperty 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows Kits\Installed Roots' -ErrorAction Stop).KitsRoot10
$sdkVersion = (Get-ChildItem -LiteralPath (Join-Path $kits 'Include') -Directory | Where-Object Name -match '^10\.' | Sort-Object Name | Select-Object -Last 1).Name
if (!$sdkVersion) { throw 'The Windows SDK is not installed: the Trailer Editor PR Test needs it.' }

# Which Kerosene: the release asked for, else the latest release.
if (!$Tag) {
    try { $Tag = (Invoke-RestMethod -Uri 'https://api.github.com/repos/ACDevkit/Kerosene/releases/latest' -Headers @{ 'User-Agent' = 'OmegaLauncher/1.0' } -TimeoutSec 15).tag_name }
    catch {
        # Past GitHub's hourly API limit the public feed still lists the releases, newest first.
        try {
            $feed = (Invoke-WebRequest -UseBasicParsing -Uri 'https://github.com/ACDevkit/Kerosene/releases.atom' -TimeoutSec 15).Content
            $Tag = [regex]::Match([string]$feed, 'releases/tag/(v0\.[0-9]+\.[0-9]+(?:-alpha)?)"').Groups[1].Value
        } catch { $Tag = '' }
        if (!$Tag) { $Tag = $fallbackTag }
    }
}
if ($Tag -notmatch '^v?0\.[0-9]+\.[0-9]+(?:-alpha)?$') { throw "Not a Kerosene release: $Tag" }
$Tag = 'v' + $Tag.TrimStart('v')
$version = $Tag.Substring(1)
if ((Get-FileHash -LiteralPath $patchFile -Algorithm SHA256).Hash -ne $patchSha256) {
    throw 'The PR 254 patch file does not match its pinned SHA-256: not built.'
}

# The tag's commit as GitHub lists it; the source is cloned from that tag and must be that commit.
$store = Join-Path (Join-Path $omega 'kerosene-trailer-test') $version
$null = New-Item -ItemType Directory -Force $store
$refs = @(& $git ls-remote 'https://github.com/ACDevkit/Kerosene.git' "refs/tags/$Tag" "refs/tags/$Tag^{}")
$peeled = $refs | Where-Object { $_ -match '\^\{\}$' } | Select-Object -First 1
$direct = $refs | Where-Object { $_ -notmatch '\^\{\}$' } | Select-Object -First 1
if (!$direct) { throw "Kerosene $Tag was not found on GitHub: not built." }
$commit = (($(if ($peeled) { $peeled } else { $direct }) -split "`t")[0]).Trim()

# The built Kerosene.asi is kept in the store, so turning the test back on does not rebuild it.
$cache = Join-Path $store 'Kerosene.asi'
$tree = Join-Path $store 'source'
if (!(Test-Path -LiteralPath $cache -PathType Leaf)) {
if (Test-Path -LiteralPath $tree) { Remove-Item -LiteralPath $tree -Recurse -Force }
& $git -c core.autocrlf=false clone -q --depth 1 --branch $Tag 'https://github.com/ACDevkit/Kerosene.git' $tree
if ($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath $tree)) { throw "Could not fetch Kerosene ${Tag}: not built." }
if ((& $git -C $tree rev-parse HEAD).Trim() -ne $commit) { throw "Kerosene ${Tag} is not the commit GitHub lists for it: not built." }

# The patch as it is when it fits this release; otherwise each hunk is placed by the code around it
# (scripts\lib\Add-PatchByAnchors.ps1). Either way the build below must succeed before anything is installed.
& $git -C $tree apply --check -- $patchFile
if ($LASTEXITCODE -eq 0) {
    & $git -C $tree apply -- $patchFile
    if ($LASTEXITCODE -ne 0) { throw 'git apply failed: nothing built.' }
}
else {
    'PR 254 does not apply as it is to Kerosene ' + $version + ': placing each of its hunks by the code around it.'
    $notPlaced = Add-PatchByAnchors $tree $patchFile
    if ($notPlaced.Count -gt 0) {
        throw "PR 254 could not be placed in Kerosene ${version}: " + ($notPlaced -join '; ') + '. Nothing was built or changed; the official Kerosene stays.'
    }
}
Push-Location $tree
try {

    # Same toolset and SDK paths that vcvars64.bat would set, without running it.
    $bin = Join-Path $msvc 'bin\Hostx64\x64'
    $sdkBin = Join-Path $kits "bin\$sdkVersion\x64"
    $env:PATH = "$bin;$sdkBin;$env:PATH"
    $env:INCLUDE = @((Join-Path $msvc 'include'), (Join-Path $kits "Include\$sdkVersion\ucrt"), (Join-Path $kits "Include\$sdkVersion\um"), (Join-Path $kits "Include\$sdkVersion\shared"), (Join-Path $kits "Include\$sdkVersion\winrt")) -join ';'
    $env:LIB = @((Join-Path $msvc 'lib\x64'), (Join-Path $kits "Lib\$sdkVersion\ucrt\x64"), (Join-Path $kits "Lib\$sdkVersion\um\x64")) -join ';'
    # build.bat is run from a small .cmd so its output goes to a log and its final "press any key"
    # gets no input (NUL), instead of waiting for one.
    $log = Join-Path $store 'build.log'
    $wrapper = Join-Path $store 'build-kerosene.cmd'
    [IO.File]::WriteAllText($wrapper, "@echo off`r`ncd /d `"$tree`"`r`ncall `"$tree\build.bat`" < NUL`r`n", [Text.Encoding]::ASCII)
    # Not -Wait: that also waits for vctip.exe, a telemetry helper cl.exe leaves running, so it would never return.
    $build = Start-Process -FilePath cmd.exe -ArgumentList '/c', $wrapper -NoNewWindow -PassThru -RedirectStandardOutput $log -RedirectStandardError "$log.err"
    if (!$build.WaitForExit(1800000)) { $build.Kill(); throw "The Kerosene build did not finish in 30 minutes (see $log): nothing installed." }
    $built = Join-Path $tree 'build\Kerosene.asi'
    if (!(Test-Path -LiteralPath $built)) { throw "The Kerosene build failed (see $log): nothing installed." }
    Copy-Item -LiteralPath $built -Destination $cache -Force
}
finally { Pop-Location }
}

# Official files first (ViceHook, Kerosene's data and menu entries), then the test build's Kerosene.asi.
& $installer -RequireClosed:$RequireClosed -PreviewRunner:$PreviewRunner -ReleaseVersion $Tag
Copy-Item -LiteralPath $cache -Destination (Join-Path $mods 'Kerosene.asi') -Force
[IO.File]::WriteAllText($marker, "Kerosene $version + PR 254 (Trailer Management), EXPERIMENTAL, built locally")
'Kerosene Trailer Editor PR Test installed (experimental, not verified in game). Press F4 in offline story mode; Vehicle > Trailer Management.'
