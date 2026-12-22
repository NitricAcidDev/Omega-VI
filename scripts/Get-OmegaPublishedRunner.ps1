# Download the published runner that runner/published.json pins and check it, so GitHub can build
# and release Omega without the runner's base source. Nothing is compiled or installed.
[CmdletBinding()]
param(
    # Where to write the runner package. Without it the download is only checked.
    [string]$OutputFile
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
. (Join-Path $PSScriptRoot 'lib\RunnerBuild.ps1')
$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$pin = Get-Content -LiteralPath (Join-Path $repo 'runner\published.json') -Raw | ConvertFrom-Json
if ($pin.release -cnotmatch '\Av[0-9]+(\.[0-9]+){0,2}\z' -or $pin.asset -cnotmatch '\A[A-Za-z0-9.+-]+\.zip\z' -or
    $pin.sha256 -cnotmatch '\A[0-9a-f]{64}\z' -or $pin.build -cnotmatch '\A[0-9a-f]{16}\z') {
    throw 'runner/published.json needs a release tag, an asset name, its sha256 and its build.'
}

$download = Join-Path ([IO.Path]::GetTempPath()) ('omega-runner-' + [guid]::NewGuid().ToString('N') + '.zip')
try {
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    $url = "https://github.com/NitricAcidDev/Omega-VI/releases/download/$($pin.release)/$($pin.asset)"
    Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $download -TimeoutSec 600
    if ((Get-FileHash -LiteralPath $download).Hash -ne $pin.sha256) {
        throw "The runner downloaded from $($pin.release) does not match runner/published.json."
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::OpenRead($download)
    try {
        $reader = [IO.StreamReader]::new($zip.GetEntry('package.json').Open())
        try { $package = $reader.ReadToEnd() | ConvertFrom-Json } finally { $reader.Dispose() }
    } finally { $zip.Dispose() }
    if ($package.build -cne $pin.build) { throw "The published runner is build $($package.build), not $($pin.build)." }

    $manifest = Read-RunnerManifest (Join-Path $repo 'runner\manifest.json')
    if ([int]$package.shaderCacheRevision -ne [int]$manifest.shaderCacheRevision) {
        # Said, not failed: Main can move to a new base before a runner for it is released.
        Write-Host "::warning::runner/manifest.json has shader cache revision $($manifest.shaderCacheRevision), the published runner ($($pin.release)) has $($package.shaderCacheRevision). This package contains the published runner."
    }
    $hash = (Get-RunnerPlan $repo $manifest).Hash
    if ($hash -cne $pin.build) {
        # Said, not failed: patches can be committed before the PC has built and released them.
        Write-Host "::warning::The runner patches (build $hash) are newer than the published runner ($($pin.build), $($pin.release)). This package does not contain them."
    }
    if ($OutputFile) { Copy-Item -LiteralPath $download -Destination $OutputFile }
    Write-Host "Published runner $($pin.release) checked (build $($pin.build))"
} finally {
    if (Test-Path -LiteralPath $download) { Remove-Item -LiteralPath $download -Force }
}
