# Offline ZIP compatibility fixture. Never select a runner or package a release.
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot '..\lib\RunnerLicense.ps1')
Add-Type -AssemblyName System.IO.Compression
$slot = Join-Path ([IO.Path]::GetTempPath()) ('omega-license-' + [guid]::NewGuid().ToString('N'))
$folder = Join-Path $slot 'licenses'
$runner = Join-Path $slot 'LICENSE'
$font = Join-Path $folder 'OVERLAY-FONTS-OFL.txt'
[void][IO.Directory]::CreateDirectory($folder)
try {
    $first = "Test runner`r`n"
    $second = "Test font $([char]0x00A9)`n"
    [IO.File]::WriteAllText($runner, $first)
    [IO.File]::WriteAllText($font, $second)
    $receipt = @{ files = @(
        @{ name = 'LICENSE'; hash = (Get-FileHash -LiteralPath $runner).Hash },
        @{ name = 'licenses\OVERLAY-FONTS-OFL.txt'; hash = (Get-FileHash -LiteralPath $font).Hash }
    ) }
    $stream = [IO.MemoryStream]::new()
    try {
        $zip = [IO.Compression.ZipArchive]::new($stream, [IO.Compression.ZipArchiveMode]::Create, $true)
        try {
            $digest = Write-RunnerPackageLicense $zip $slot $receipt
            foreach ($invalid in @(
                @{ files = @($receipt.files[0]) },
                @{ files = $receipt.files + $receipt.files[1] },
                @{ files = @($receipt.files[0], @{ name = $receipt.files[1].name; hash = 'wrong' }) },
                @{ files = @(@{ name = 'LICENSE'; hash = 'wrong' }, $receipt.files[1]) }
            )) {
                $rejected = $false
                try { Write-RunnerPackageLicense $zip $slot $invalid }
                catch {
                    if ($_.Exception.Message -notlike 'Runner checksum failed for *') { throw }
                    $rejected = $true
                }
                if (!$rejected) { throw 'An invalid receipt was accepted.' }
            }
        } finally { $zip.Dispose() }
        $stream.Position = 0
        $zip = [IO.Compression.ZipArchive]::new($stream, [IO.Compression.ZipArchiveMode]::Read, $true)
        try {
            if ($zip.Entries.Count -ne 1 -or $zip.Entries[0].FullName -cne 'LICENSE') {
                throw 'The licence changed the legacy entry list.'
            }
            $entry = $zip.Entries[0]
            $contents = $entry.Open()
            try { $actual = (Get-FileHash -InputStream $contents -Algorithm SHA256).Hash }
            finally { $contents.Dispose() }
            if ($actual -cne $digest) { throw 'The package digest does not match the extracted licence.' }
            $reader = [IO.StreamReader]::new($entry.Open())
            try { $text = $reader.ReadToEnd() }
            finally { $reader.Dispose() }
            if ($text -cne "$first`n`n--- Overlay fonts ---`n`n$second") { throw 'A licence changed.' }
        } finally { $zip.Dispose() }
    } finally { $stream.Dispose() }
    if ([IO.File]::ReadAllText($runner) -cne $first -or [IO.File]::ReadAllText($font) -cne $second) {
        throw 'The packaging step modified the original slot.'
    }
    Write-Host 'Runner licence compatibility checks passed.'
} finally {
    [IO.File]::Delete($font)
    [IO.File]::Delete($runner)
    [IO.Directory]::Delete($folder)
    [IO.Directory]::Delete($slot)
}
