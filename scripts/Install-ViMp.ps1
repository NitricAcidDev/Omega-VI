# Install the pinned VI:MP client for Omega. Keep its own
# ViceHook build separate from Kerosene's, and never run anything from the zip.
param(
    [switch]$Remove,
    [ValidatePattern('^v[0-9]+\.[0-9]+\.[0-9]+$')]
    [string]$ReleaseVersion
)

$ErrorActionPreference = 'Stop'
if (Get-Process omega,victory,darner,vodka,larp -ErrorAction SilentlyContinue) {
    throw 'Close the game before changing VI-MP.'
}
$root = Join-Path $env:LOCALAPPDATA 'Omega/vi-mp'
$mods = Join-Path $root 'mods'
$marker = Join-Path $root 'version.txt'
$paths = [ordered]@{
    'ViceHook.dll' = (Join-Path $mods 'ViceHook.dll')
    'vimp.asi' = (Join-Path $mods 'vimp.asi')
    'vimp.exe' = (Join-Path $root 'vimp.exe')
    'LICENSE' = (Join-Path $root 'LICENSE.txt')
    'THIRD_PARTY.md' = (Join-Path $root 'THIRD_PARTY.md')
    'licenses/LICENSE-ViceHook.txt' = (Join-Path $root 'LICENSE-ViceHook.txt')
    'licenses/NOTICE-ViceHook.md' = (Join-Path $root 'NOTICE-ViceHook.md')
}
if ($Remove) {
    foreach ($file in @($marker) + @($paths.Values)) {
        if (Test-Path -LiteralPath $file -PathType Leaf) { Remove-Item -LiteralPath $file -Force }
    }
    'VI-MP removed. Its freeroam data and settings are still available for a later install.'
    return
}

$version = 'v0.2.8'
$archiveName = "VI-MP-$version-windows-x64"
# GitHub's digest for the v0.2.8 release asset. The release text lists
# a different digest from the Windows archive currently attached to the tag.
$sha256 = '6CDA25CD9446C5CD06D0C3A520908361D3E956A0392AF890FE2176358E822F74'
$url = "https://github.com/VI-MP/VI-MP/releases/download/$version/$archiveName.zip"
if ($ReleaseVersion -and ([version]($ReleaseVersion.TrimStart('v')) -gt [version]($version.TrimStart('v')))) {
    $version = $ReleaseVersion
    $archiveName = "VI-MP-$version-windows-x64"
    $releaseAsset = & (Join-Path $PSScriptRoot 'Get-OmegaModReleaseAsset.ps1') -Repository 'VI-MP/VI-MP' -Tag $version -Name "$archiveName.zip"
    $url = $releaseAsset.Url
    $sha256 = $releaseAsset.Sha256
}
$null = New-Item -ItemType Directory -Path $mods -Force
$archive = Join-Path $root "$archiveName.zip"
$token = [Guid]::NewGuid().ToString('N')
$download = "$archive.$token.part"
$temporary = @($download)
$trustExisting = (Test-Path -LiteralPath $archive -PathType Leaf) -and
    (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -eq $sha256
try {
    if (!$trustExisting) {
        [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
        Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $download -TimeoutSec 60
        if ((Get-FileHash -LiteralPath $download -Algorithm SHA256).Hash -ne $sha256) {
            throw "$archiveName.zip does not match the SHA-256 in the upstream release."
        }
        Move-Item -LiteralPath $download -Destination $archive -Force
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::OpenRead($archive)
    try {
        foreach ($key in $paths.Keys) {
            $entry = $zip.GetEntry("$archiveName/$key")
            if (!$entry) { throw "Verified release is missing $key." }
            $staged = $paths[$key] + ".$token.part"
            $temporary += $staged
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $staged)
        }
    }
    finally { $zip.Dispose() }
    if (Get-Process omega,victory,darner,vodka,larp -ErrorAction SilentlyContinue) {
        throw 'Close the game before changing VI-MP.'
    }
    if (Test-Path -LiteralPath $marker -PathType Leaf) { Remove-Item -LiteralPath $marker -Force }
    foreach ($file in $paths.Values) {
        Move-Item -LiteralPath ($file + ".$token.part") -Destination $file -Force
    }
    [IO.File]::WriteAllText($marker, $version)
}
finally {
    foreach ($file in $temporary) {
        if (Test-Path -LiteralPath $file -PathType Leaf) { Remove-Item -LiteralPath $file -Force }
    }
}
"VI-MP $version installed for Omega."
