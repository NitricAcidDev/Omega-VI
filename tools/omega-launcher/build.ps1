param([string]$OutputDirectory)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$obj = Join-Path $PSScriptRoot 'obj'
$null = New-Item -ItemType Directory -Path $obj -Force
& (Join-Path $repo 'scripts/New-OmegaIcon.ps1') -Folder $obj
# The version is the number of commits on the checkout's branch (and the
# commit), baked in so the launcher shows the version it was built from.
$count = git -C $repo rev-list --count HEAD
$commit = git -C $repo rev-parse --short=7 HEAD
$version = @()
if (!$LASTEXITCODE -and $count -and $commit) {
    $version = @("-p:OmegaVersion=$count", "-p:OmegaCommit=$commit", "-p:Version=0.1.$count")
}
$output = if ($OutputDirectory) { $OutputDirectory } else { Join-Path $repo 'target/omega-launcher' }
dotnet publish (Join-Path $PSScriptRoot 'OmegaLauncher.csproj') @version -c Release -r win-x64 --self-contained false -p:PublishSingleFile=true -p:NuGetAudit=false --ignore-failed-sources -o $output
if ($LASTEXITCODE) { exit $LASTEXITCODE }
Copy-Item -LiteralPath (Join-Path $output 'Omega Launcher.exe') -Destination (Join-Path $output 'Omega Vodka Preview.exe') -Force
exit 0