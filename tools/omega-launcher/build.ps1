param([string]$OutputDirectory, [switch]$SelfContained, [string]$NativeKeysDll, [string]$BenchSpotsDll)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$obj = Join-Path $PSScriptRoot 'obj'
$null = New-Item -ItemType Directory -Path $obj -Force
& (Join-Path $repo 'scripts/New-OmegaIcon.ps1') -Folder $obj
# Keep the commit count and SHA alongside the release version in OmegaLauncher.csproj.
$count = git -C $repo rev-list --count HEAD
$sourceCommit = git -C $repo rev-parse HEAD
$commit = if ($sourceCommit) { $sourceCommit.Substring(0, 7) }
$version = @()
if (!$LASTEXITCODE -and $count -and $commit) {
    $version = @("-p:OmegaVersion=$count", "-p:OmegaCommit=$commit", "-p:OmegaSourceCommit=$sourceCommit")
}
if ($NativeKeysDll) { $version += "-p:NativeKeysDll=$((Resolve-Path -LiteralPath $NativeKeysDll).Path)" }
if ($BenchSpotsDll) { $version += "-p:BenchSpotsDll=$((Resolve-Path -LiteralPath $BenchSpotsDll).Path)" }
$output = if ($OutputDirectory) { $OutputDirectory } else { Join-Path $repo 'target/omega-launcher' }
$selfContainedArg = if ($SelfContained) { 'true' } else { 'false' }
dotnet publish (Join-Path $PSScriptRoot 'OmegaLauncher.csproj') @version -c Release -r win-x64 --self-contained $selfContainedArg -p:PublishSingleFile=true -p:NuGetAudit=false --ignore-failed-sources -o $output
if ($LASTEXITCODE) { exit $LASTEXITCODE }
$primary = Join-Path $output 'Omega Launcher.exe'
# Existing shortcuts to the former preview and the second launcher can still start the current build.
foreach ($name in 'Omega Vodka Preview.exe', 'Omega Legacy Launcher.exe') {
    $previous = Join-Path $output $name
    if (Test-Path -LiteralPath $previous -PathType Leaf) {
        Copy-Item -LiteralPath $primary -Destination $previous -Force
    }
}
exit 0
