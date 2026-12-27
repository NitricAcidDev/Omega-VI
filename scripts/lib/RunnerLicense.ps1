# Existing launchers reject extra ZIP entries. Keep the original licence and the
# overlay font notice in the existing LICENSE entry, without editing the slot.
function Write-RunnerPackageLicense {
    param(
        [Parameter(Mandatory)]$Archive,
        [Parameter(Mandatory)][string]$Slot,
        [Parameter(Mandatory)]$Receipt
    )

    $texts = [IO.MemoryStream]::new()
    try {
        foreach ($name in 'LICENSE', 'licenses/OVERLAY-FONTS-OFL.txt') {
            $source = Join-Path $Slot $name
            $record = @($Receipt.files | Where-Object { $_.name.Replace('\', '/') -ceq $name })
            $bytes = [IO.File]::ReadAllBytes($source)
            $inputBytes = [IO.MemoryStream]::new($bytes)
            try { $hash = (Get-FileHash -InputStream $inputBytes -Algorithm SHA256).Hash }
            finally { $inputBytes.Dispose() }
            if (!$bytes.Length -or $record.Count -ne 1 -or $record[0].hash -cne $hash) {
                throw "Runner checksum failed for $name."
            }
            if ($texts.Length) {
                $heading = [Text.Encoding]::UTF8.GetBytes("`n`n--- Overlay fonts ---`n`n")
                $texts.Write($heading, 0, $heading.Length)
            }
            $texts.Write($bytes, 0, $bytes.Length)
        }
        $texts.Position = 0
        $output = $Archive.CreateEntry('LICENSE').Open()
        try { $texts.CopyTo($output) }
        finally { $output.Dispose() }
        $texts.Position = 0
        return (Get-FileHash -InputStream $texts -Algorithm SHA256).Hash
    } finally { $texts.Dispose() }
}
