# Fetch the pinned MIT-licensed SafeExit DLL and its license into the built runner.
param(
    [Parameter(Mandatory)][string]$Cache,
    [Parameter(Mandatory)][string]$Destination
)
$ErrorActionPreference = 'Stop'
$files = @(
    @{
        Name = 'SafeExit.dll'
        Url = 'https://github.com/hamzahadu/SafeExit/releases/download/v1.0.1/SafeExit.dll'
        Sha = '0AF4E57530EFC3C1D81FE7EDE9195EC9E04DE77CF966F4088191EAE614E8E34F'
    },
    @{
        Name = 'SafeExit-LICENSE.txt'
        Url = 'https://raw.githubusercontent.com/hamzahadu/SafeExit/v1.0.1/LICENSE'
        Sha = '515E5B72CB88A8DC2628619C2B6802D2F269E7015CE1A135C1A5609909619C2A'
    }
)
$cacheDir = Join-Path $Cache 'safe-exit-v1.0.1'
New-Item -ItemType Directory -Force -Path $cacheDir, $Destination | Out-Null
foreach ($file in $files) {
    $local = Join-Path $cacheDir $file.Name
    if (!(Test-Path -LiteralPath $local -PathType Leaf) -or
        (Get-FileHash -LiteralPath $local -Algorithm SHA256).Hash -cne $file.Sha) {
        $pending = "$local.$([Guid]::NewGuid().ToString('N')).part"
        try {
            Invoke-WebRequest -Uri $file.Url -OutFile $pending -UseBasicParsing -TimeoutSec 60
            if ((Get-FileHash -LiteralPath $pending -Algorithm SHA256).Hash -cne $file.Sha) {
                throw "SafeExit package checksum mismatch for $($file.Name)."
            }
            Move-Item -LiteralPath $pending -Destination $local -Force
        } finally {
            if (Test-Path -LiteralPath $pending) { Remove-Item -LiteralPath $pending }
        }
    }
    Copy-Item -LiteralPath $local -Destination $Destination
}
