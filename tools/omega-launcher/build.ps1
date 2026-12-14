param([string]$OutputDirectory, [switch]$SelfContained)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$obj = Join-Path $PSScriptRoot 'obj'
$null = New-Item -ItemType Directory -Path $obj -Force
& (Join-Path $repo 'scripts/New-OmegaIcon.ps1') -Folder $obj
# The version is the number of commits on the checkout's branch (and the
# commit), baked in so the launcher shows the version it was built from.
$count = git -C $repo rev-list --count HEAD
$sourceCommit = git -C $repo rev-parse HEAD
$commit = if ($sourceCommit) { $sourceCommit.Substring(0, 7) }
$version = @()
if (!$LASTEXITCODE -and $count -and $commit) {
    $version = @("-p:OmegaVersion=$count", "-p:OmegaCommit=$commit", "-p:OmegaSourceCommit=$sourceCommit", "-p:Version=0.1.$count")
}
$output = if ($OutputDirectory) { $OutputDirectory } else { Join-Path $repo 'target/omega-launcher' }
$selfContainedArg = if ($SelfContained) { 'true' } else { 'false' }
dotnet publish (Join-Path $PSScriptRoot 'OmegaLauncher.csproj') @version -c Release -r win-x64 --self-contained $selfContainedArg -p:PublishSingleFile=true -p:NuGetAudit=false --ignore-failed-sources -o $output
if ($LASTEXITCODE) { exit $LASTEXITCODE }
$primary = Join-Path $output 'Omega Launcher.exe'
Copy-Item -LiteralPath $primary -Destination (Join-Path $output 'Omega Legacy Launcher.exe') -Force
# Existing shortcuts to the former preview can still start the current build.
$previous = Join-Path $output 'Omega Vodka Preview.exe'
if (Test-Path -LiteralPath $previous -PathType Leaf) {
    Copy-Item -LiteralPath $primary -Destination $previous -Force
}
exit 0