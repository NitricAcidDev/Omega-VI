# Kept only so a launcher installed before the build moved to runner/manifest.json can still
# update: it runs this path after pulling. It hands every argument to Build-OmegaRunnerNG.ps1.
# New code calls that script. Remove this file once no installed launcher is older than the
# release that ships it.
[CmdletBinding()]
param(
    [string]$Upstream,
    [string]$RuntimeDirectory,
    [string]$NeuralRenderingDll,
    [switch]$IfChanged,
    [ValidateRange(1, 32)][int]$Jobs = 4
)
$forward = @{}
foreach ($name in $PSBoundParameters.Keys) { $forward[$name] = $PSBoundParameters[$name] }
& (Join-Path $PSScriptRoot 'Build-OmegaRunnerNG.ps1') @forward
