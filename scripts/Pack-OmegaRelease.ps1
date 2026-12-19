[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$OutputDirectory,
    [string]$RunnerDirectory,
    [string]$UpstreamCheckout
)

$ErrorActionPreference = 'Stop'
if (Get-Process -Name omega, darner, vodka, larp, sixmoon -ErrorAction SilentlyContinue) {
    throw 'Close the game before packaging a release.'
}
. (Join-Path $PSScriptRoot 'lib\RunnerBuild.ps1')
$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$manifest = Read-RunnerManifest (Join-Path $repo 'runner\manifest.json')
$plan = Get-RunnerPlan $repo $manifest
$output = [IO.Path]::GetFullPath($OutputDirectory)
if ($output -eq $repo -or $output.StartsWith($repo + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
    throw 'Choose a release output folder outside the source checkout.'
}
if (!$RunnerDirectory) {
    $runners = Join-Path $env:LOCALAPPDATA $manifest.slot.install
    $selected = [IO.File]::ReadAllText((Join-Path $runners 'current.txt')).Trim()
    if ($selected -cnotmatch ('^' + $manifest.slot.prefix + '-[a-f0-9]{16}-[a-f0-9]{8}$')) { throw 'No valid Runner NG build is selected.' }
    $RunnerDirectory = Join-Path $runners $selected
}
$slot = (Resolve-Path -LiteralPath $RunnerDirectory).Path
$slotName = Split-Path -Leaf $slot
if ($slotName -cnotmatch ('^' + $manifest.slot.prefix + '-([a-f0-9]{16})-[a-f0-9]{8}$')) { throw 'Select a built Runner NG slot.' }
$build = $Matches[1]
$revision = $plan.Base.commit
if ($build -cne $plan.Hash) { throw 'The selected runner was built from different patches. Build this revision before packaging.' }

$installed = Get-Content -LiteralPath (Join-Path $slot 'installed.json') -Raw | ConvertFrom-Json
$cacheRevision = [int]$installed.shaderCacheRevision
if ($cacheRevision -ne [int]$manifest.shaderCacheRevision) { throw 'Build the runner with the current shader cache revision before packaging.' }
$coreFiles = @('omega.exe', 'graphics.tsv', 'LICENSE', 'licenses/D3D12MA-LICENSE.txt',
    'licenses/D3D12MA-NOTICES.txt', 'licenses/CREDITS.txt',
    'builtin-mods/SafeExit.dll', 'builtin-mods/SafeExit-LICENSE.txt')
$hashes = [ordered]@{}
foreach ($name in $coreFiles) {
    $entry = @($installed.files | Where-Object { $_.name.Replace('\', '/') -ceq $name })
    $file = Join-Path $slot $name
    $hash = (Get-FileHash -LiteralPath $file).Hash
    if ($entry.Count -ne 1 -or $hash -cne $entry[0].hash) { throw "Runner checksum failed for $name." }
    $hashes[$name] = $hash
}

if (!$UpstreamCheckout) {
    $cache = if ($plan.Base.cache) { $plan.Base.cache } else { 'upstream-' + $plan.Base.id }
    $UpstreamCheckout = Join-Path (Resolve-RunnerBuildDirectory $repo $manifest) $cache
}
if (!(Test-Path -LiteralPath $UpstreamCheckout -PathType Container)) {
    throw 'Provide -UpstreamCheckout with a checkout of the base source containing the pinned revision.'
}
git -C $UpstreamCheckout cat-file -e "$revision^{commit}"
if ($LASTEXITCODE) { throw 'The upstream checkout does not contain the pinned revision.' }
$changes = @(git -C $repo status --porcelain)
if ($LASTEXITCODE -or $changes.Count) { throw 'Commit the source changes before packaging so the binary and source archives match.' }

if (Test-Path -LiteralPath $output) { throw 'Choose a new output folder for this release.' }
[void][IO.Directory]::CreateDirectory($output)
$tempBase = (Resolve-Path -LiteralPath ([IO.Path]::GetTempPath())).Path
$stage = Join-Path $tempBase ("omega-package-" + [guid]::NewGuid().ToString('N'))
$launcherOutput = Join-Path $stage 'launcher-build'
$bundleStage = Join-Path $stage 'bundle'
[void][IO.Directory]::CreateDirectory($bundleStage)
try {
    & powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File (Join-Path $repo 'tools\omega-launcher\build.ps1') -OutputDirectory $launcherOutput -SelfContained
    if ($LASTEXITCODE) { throw 'The release launcher did not build.' }
    Copy-Item -LiteralPath (Join-Path $launcherOutput 'Omega Launcher.exe') -Destination $bundleStage

    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $package = Join-Path $bundleStage 'Omega Runner NG.zip'
    $zip = [IO.Compression.ZipFile]::Open($package, [IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($name in $coreFiles) {
            [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, (Join-Path $slot $name), $name)
        }
        $writer = [IO.StreamWriter]::new($zip.CreateEntry('package.json').Open(), [Text.UTF8Encoding]::new($false))
        try {
            $writer.Write((([ordered]@{ build = $build; files = $hashes; shaderCacheRevision = $cacheRevision }) | ConvertTo-Json -Depth 4))
        } finally { $writer.Dispose() }
    } finally { $zip.Dispose() }

    @'
OMEGA VI FOR WINDOWS x64

1. Extract this bundle to a folder.
2. Open Omega Launcher.exe. If WebView2 is missing, follow the launcher prompt.
3. In Setup & Updates, select Install runner. Setup downloads and verifies the runtimes.
4. Choose your own Xbox game folder containing game_scarlett_master.exe.
5. Return to Home and select Launch. Press F1 in game for Omega settings.

Use Setup & Updates to check for updates, install a newer runner package, repair the runner,
or find the release downloads. Game files are supplied separately by the player.
'@ | Set-Content -LiteralPath (Join-Path $bundleStage 'Start Here.txt') -Encoding utf8
    Copy-Item -LiteralPath (Join-Path $repo 'LICENSE') -Destination $bundleStage
    $bundle = Join-Path $output 'Omega-VI-Windows-x64.zip'
    Compress-Archive -LiteralPath @(
        (Join-Path $bundleStage 'Omega Launcher.exe'),
        $package,
        (Join-Path $bundleStage 'Start Here.txt'),
        (Join-Path $bundleStage 'LICENSE')
    ) -DestinationPath $bundle
    Copy-Item -LiteralPath $package -Destination (Join-Path $output 'Omega-Runner-NG.zip')

} finally {
    $resolved = (Resolve-Path -LiteralPath $stage).Path
    if ($resolved -eq $stage -and (Split-Path -Parent $resolved) -eq $tempBase) {
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}

$omegaSource = Join-Path $output 'Omega-VI-Source.zip'
$runnerSource = Join-Path $output 'Runner-Upstream-Source.zip'
git -C $repo archive --format=zip --prefix=omega-vi/ --output=$omegaSource HEAD
if ($LASTEXITCODE) { throw 'Could not archive the Omega source.' }
git -C $UpstreamCheckout archive --format=zip --prefix="runner-upstream-$($plan.Base.ref)/" --output=$runnerSource $revision
if ($LASTEXITCODE) { throw 'Could not archive the upstream runner source.' }
$assets = @($bundle, (Join-Path $output 'Omega-Runner-NG.zip'), $omegaSource, $runnerSource)
$checksums = foreach ($asset in $assets) {
    "$((Get-FileHash -LiteralPath $asset).Hash.ToLowerInvariant())  $(Split-Path -Leaf $asset)"
}
$checksums | Set-Content -LiteralPath (Join-Path $output 'SHA256SUMS.txt') -Encoding ascii
$assets
