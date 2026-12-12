# Install the pinned VI:MP client for Omega's Vodka preview. Keep its own
# ViceHook build separate from Kerosene's, and never run anything from the zip.
param([switch]$Remove)

$ErrorActionPreference = 'Stop'
if (Get-Process omega,victory,darner,vodka,larp -ErrorAction SilentlyContinue) {
    throw 'Close the game before changing VI-MP.'
}
$root = Join-Path $env:LOCALAPPDATA 'Omega/vodka/vi-mp'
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

$version = 'v0.2.7'
$archiveName = "VI-MP-$version-windows-x64"
$sha256 = 'A50C2B6DF4491E4A72FBBD7EA05014E65A71E89B0B7C59D46EE0A6133E5B2AAD'
$url = "https://github.com/bcortezf/VI-MP/releases/download/$version/$archiveName.zip"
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
        Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $download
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
"VI-MP $version installed for Vodka Preview."
