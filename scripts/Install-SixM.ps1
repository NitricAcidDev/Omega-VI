# Install FasterMP (formerly SixM) into its own Omega multiplayer profile.
param(
    [switch]$Remove,
    [ValidatePattern('^p11\.[0-9]+$')]
    [string]$ReleaseVersion
)

$ErrorActionPreference = 'Stop'
if (Get-Process omega,darner,vodka,larp,sixmoon -ErrorAction SilentlyContinue) {
    throw 'Close the game before changing SixM.'
}
$root = Join-Path $env:LOCALAPPDATA 'Omega/six-m'
$active = Join-Path $root 'active.txt'
if ($Remove) {
    if (Test-Path -LiteralPath $active -PathType Leaf) { Remove-Item -LiteralPath $active }
    'SixM removed from Omega. Multiplayer saves and previous packages were kept.'
    return
}

$version = 'p11.200'
if ($ReleaseVersion) { $version = $ReleaseVersion }
$assetName = 'sixm-mod-p11.zip'
$project = 'traidy2222/FasterMP'
$headers = @{ 'User-Agent' = 'Omega-SixM-Installer' }
$sha256 = if ($version -eq 'p11.200') { 'E690186F0E083FFAE67C04D7A7C88F84012C14E78B98ED63BCFE11A80A6E35F5' } else {
    $release = Invoke-RestMethod -Uri "https://api.github.com/repos/$project/releases/tags/$version" -Headers $headers -TimeoutSec 20
    $asset = @($release.assets | Where-Object { $_.name -ceq $assetName })
    if ($release.tag_name -cne $version -or $release.draft -or $release.prerelease -or
        $asset.Count -ne 1 -or $asset[0].digest -notmatch '^sha256:([a-f0-9]{64})$') {
        throw 'GitHub did not provide a verified package digest for this release.'
    }
    $Matches[1]
}

$slotId = "$version-$([Guid]::NewGuid().ToString('N'))"
$slot = Join-Path $root $slotId
$zip = Join-Path $slot $assetName
New-Item -ItemType Directory -Force -Path $slot | Out-Null
try {
    Invoke-WebRequest -Uri "https://github.com/$project/releases/download/$version/$assetName" -Headers $headers -UseBasicParsing -OutFile $zip -TimeoutSec 90
    if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ine $sha256) { throw 'SixM package checksum did not match.' }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [IO.Compression.ZipFile]::OpenRead($zip)
    try {
        foreach ($file in 'sixm.dll','sixm_host.dll','LICENSE.txt') {
            $entries = @($archive.Entries | Where-Object { $_.Name -ieq $file })
            if ($entries.Count -eq 0 -and $file -eq 'LICENSE.txt') { continue }
            if ($entries.Count -ne 1 -or $entries[0].Length -le 0 -or $entries[0].Length -gt 100MB) {
                throw "SixM package did not contain exactly one valid $file."
            }
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entries[0], (Join-Path $slot $file), $false)
        }
    } finally { $archive.Dispose() }
    if (Get-Process omega,darner,vodka,larp,sixmoon -ErrorAction SilentlyContinue) { throw 'The game opened while installing.' }
    $pending = Join-Path $root "$slotId.txt"
    [IO.File]::WriteAllText($pending, $slotId)
    if (Test-Path -LiteralPath $active) {
        $previous = Join-Path $root "$slotId.previous"
        [IO.File]::Replace($pending, $active, $previous)
        [IO.File]::Delete($previous)
    }
    else { [IO.File]::Move($pending, $active) }
    "SixM / FasterMP $version installed."
} finally {
    if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip }
}
