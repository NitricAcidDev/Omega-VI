# Install the official ReVIvedMP Windows launcher bundle. Files are verified against
# GitHub's release digest; no release executable is run during installation.
param(
    [switch]$Remove,
    [ValidatePattern('^(v)?[0-9]+\.[0-9]+\.[0-9]+$')]
    [string]$ReleaseVersion
)

$ErrorActionPreference = 'Stop'
$version = '0.1.134'
$root = Join-Path $env:LOCALAPPDATA 'Omega/revived-mp'
$program = Join-Path $root 'program'
$marker = Join-Path $program 'version.txt'
$manifest = Join-Path $program 'installed-files.txt'

function Read-InstalledFiles {
    if (!(Test-Path -LiteralPath $manifest -PathType Leaf)) { return @() }
    foreach ($line in [IO.File]::ReadAllLines($manifest)) {
        $relative = $line.Trim()
        if (!$relative) { continue }
        if ([IO.Path]::IsPathRooted($relative) -or $relative -match '(^|[\\/])\.\.([\\/]|$)' -or $relative -match '[:*?"<>|]') {
            throw 'The installed ReVIvedMP file list is invalid.'
        }
        $relative.Replace('/', [IO.Path]::DirectorySeparatorChar)
    }
}

if ($Remove) {
    $old = @(Read-InstalledFiles)
    foreach ($relative in $old) {
        $path = Join-Path $program $relative
        $full = [IO.Path]::GetFullPath($path)
        $prefix = [IO.Path]::GetFullPath($program) + [IO.Path]::DirectorySeparatorChar
        if (!$full.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) { throw 'Refusing to remove a file outside the ReVIvedMP program folder.' }
        if (Test-Path -LiteralPath $full -PathType Leaf) { Remove-Item -LiteralPath $full -Force }
    }
    foreach ($file in @($marker, $manifest)) {
        if (Test-Path -LiteralPath $file -PathType Leaf) { Remove-Item -LiteralPath $file -Force }
    }
    'ReVIvedMP launcher files removed. ReVIvedMP data and save backups were kept.'
    return
}

if (Get-Process omega,victory,darner,vodka,larp,sixmoon,ReVIved-Launcher -ErrorAction SilentlyContinue) {
    throw 'Close the game and ReVIvedMP launcher before changing ReVIvedMP.'
}

if ($ReleaseVersion) { $version = $ReleaseVersion.TrimStart('v', 'V') }
if ($version -notmatch '^[0-9]+\.[0-9]+\.[0-9]+$') { throw 'Unsupported ReVIvedMP release version.' }
$tag = "v$version"
$archiveName = "ReVIved-$version-Multiplayer-Windows.zip"
$resolved = & (Join-Path $PSScriptRoot 'Get-OmegaModReleaseAsset.ps1') -Repository 'ReVIvedMP/ReVIved-MP' -Tag $tag -Name $archiveName -MaxSizeMB 512
$null = New-Item -ItemType Directory -Path $root -Force
$token = [Guid]::NewGuid().ToString('N')
$archive = Join-Path $root "$archiveName.$token.part"
$stage = Join-Path $root "stage-$token"
$backup = Join-Path $root "backup-$token"
$installed = [Collections.Generic.List[string]]::new()
$created = [Collections.Generic.List[string]]::new()
$oldFiles = @(Read-InstalledFiles)
$hadOldManifest = Test-Path -LiteralPath $manifest -PathType Leaf
$hadOldMarker = Test-Path -LiteralPath $marker -PathType Leaf
$committed = $false

try {
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    Invoke-WebRequest -UseBasicParsing -Uri $resolved.Url -OutFile $archive -TimeoutSec 180
    if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $resolved.Sha256) {
        throw "The ReVIvedMP release does not match GitHub's SHA-256 digest."
    }
    $null = New-Item -ItemType Directory -Path $stage, $backup -Force
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::OpenRead($archive)
    try {
        if ($zip.Entries.Count -gt 20000) { throw 'The ReVIvedMP package contains too many files.' }
        [long]$expanded = 0
        foreach ($entry in $zip.Entries) {
            $relative = $entry.FullName.Replace('/', [IO.Path]::DirectorySeparatorChar)
            if (!$relative -or [IO.Path]::IsPathRooted($relative) -or $relative -match '(^|[\\/])\.\.([\\/]|$)' -or $relative.Contains(':')) {
                throw 'The ReVIvedMP archive has an unsafe path.'
            }
            $expanded += $entry.Length
            if ($expanded -gt 2GB) { throw 'The expanded ReVIvedMP package is too large.' }
            if ($entry.FullName.EndsWith('/')) { continue }
            $destination = [IO.Path]::GetFullPath((Join-Path $stage $relative))
            $prefix = [IO.Path]::GetFullPath($stage) + [IO.Path]::DirectorySeparatorChar
            if (!$destination.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) { throw 'The ReVIvedMP archive has an unsafe destination.' }
            $null = New-Item -ItemType Directory -Path ([IO.Path]::GetDirectoryName($destination)) -Force
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $destination)
        }
    }
    finally { $zip.Dispose() }

    $launcher = Get-ChildItem -LiteralPath $stage -Filter 'ReVIved-Launcher.exe' -File -Recurse | Select-Object -First 1
    if (!$launcher) { throw 'The verified release is missing ReVIved-Launcher.exe.' }
    $packageRoot = $launcher.Directory.FullName
    if (!(Test-Path -LiteralPath (Join-Path $packageRoot 'mods') -PathType Container) -or
        !(Test-Path -LiteralPath (Join-Path $packageRoot 'server') -PathType Container)) {
        throw 'The ReVIvedMP package is missing its mods or server folder.'
    }
    $clientDll = Get-ChildItem -LiteralPath (Join-Path $packageRoot 'mods') -Filter 'revived-*.dll' -File | Select-Object -First 1
    if (!$clientDll) { throw 'The ReVIvedMP package is missing its client DLL.' }

    $files = @(Get-ChildItem -LiteralPath $packageRoot -File -Recurse | ForEach-Object { $_.FullName.Substring($packageRoot.Length + 1) })
    foreach ($relative in $files) {
        $source = Join-Path $packageRoot $relative
        $destination = Join-Path $program $relative
        $full = [IO.Path]::GetFullPath($destination)
        $prefix = [IO.Path]::GetFullPath($program) + [IO.Path]::DirectorySeparatorChar
        if (!$full.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) { throw 'Refusing to write outside the ReVIvedMP program folder.' }
        $null = New-Item -ItemType Directory -Path ([IO.Path]::GetDirectoryName($full)) -Force
        if (Test-Path -LiteralPath $full -PathType Leaf) {
            $saved = Join-Path $backup $relative
            $null = New-Item -ItemType Directory -Path ([IO.Path]::GetDirectoryName($saved)) -Force
            Move-Item -LiteralPath $full -Destination $saved -Force
        } else { $created.Add($relative) }
        Move-Item -LiteralPath $source -Destination $full -Force
        $installed.Add($relative)
    }

    foreach ($relative in $oldFiles) {
        if ($files -contains $relative) { continue }
        $path = Join-Path $program $relative
        if (Test-Path -LiteralPath $path -PathType Leaf) {
            $saved = Join-Path $backup $relative
            $null = New-Item -ItemType Directory -Path ([IO.Path]::GetDirectoryName($saved)) -Force
            Move-Item -LiteralPath $path -Destination $saved -Force
        }
    }
    if ($hadOldManifest) { Copy-Item -LiteralPath $manifest -Destination (Join-Path $backup 'installed-files.txt') -Force }
    if ($hadOldMarker) { Copy-Item -LiteralPath $marker -Destination (Join-Path $backup 'version.txt') -Force }
    [IO.File]::WriteAllLines($manifest, $files)
    [IO.File]::WriteAllText($marker, $version)
    $committed = $true
    "ReVIvedMP $version installed in $program. Open ReVIved-Launcher.exe to host or join."
}
finally {
    if (!$committed) {
        foreach ($relative in $installed) {
            $path = Join-Path $program $relative
            if (Test-Path -LiteralPath $path -PathType Leaf) { Remove-Item -LiteralPath $path -Force }
        }
        foreach ($relative in $oldFiles) {
            $saved = Join-Path $backup $relative
            if (Test-Path -LiteralPath $saved -PathType Leaf) {
                $destination = Join-Path $program $relative
                $null = New-Item -ItemType Directory -Path ([IO.Path]::GetDirectoryName($destination)) -Force
                Move-Item -LiteralPath $saved -Destination $destination -Force
            }
        }
        foreach ($relative in $created) {
            $path = Join-Path $program $relative
            if (Test-Path -LiteralPath $path -PathType Leaf) { Remove-Item -LiteralPath $path -Force }
        }
        foreach ($item in @(
            @{ Path = $manifest; Name = 'installed-files.txt'; Existed = $hadOldManifest },
            @{ Path = $marker; Name = 'version.txt'; Existed = $hadOldMarker }
        )) {
            $saved = Join-Path $backup $item.Name
            if ($item.Existed -and (Test-Path -LiteralPath $saved -PathType Leaf)) {
                Copy-Item -LiteralPath $saved -Destination $item.Path -Force
            } elseif (!$item.Existed -and (Test-Path -LiteralPath $item.Path -PathType Leaf)) {
                Remove-Item -LiteralPath $item.Path -Force
            }
        }
    }
    foreach ($temporary in @($archive, $stage, $backup)) {
        $full = [IO.Path]::GetFullPath($temporary)
        $prefix = [IO.Path]::GetFullPath($root) + [IO.Path]::DirectorySeparatorChar
        if ($full.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase) -and (Test-Path -LiteralPath $full)) {
            Remove-Item -LiteralPath $full -Recurse -Force
        }
    }
}
