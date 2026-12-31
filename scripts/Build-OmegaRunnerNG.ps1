# Build Omega Runner NG as runner/manifest.json describes it: the pinned base source, any other
# enabled sources, and the patch sets on top. See docs/runner-build.md.
[CmdletBinding()]
param(
    # A local clone of the base source to use instead of cloning it.
    [string]$Upstream,
    [string]$RuntimeDirectory,
    # NVIDIA's signed DLSS 5 Neural Rendering model (RTX 50). Copied into the slot's dlss folder
    # when it matches the hash the manifest pins.
    [string]$NeuralRenderingDll,
    [switch]$IfChanged,
    # Parallel rustc jobs. Two logical processors are left free for the rest of the PC.
    [ValidateRange(1, 32)][int]$Jobs = [Math]::Min(32, [Math]::Max(4, [Environment]::ProcessorCount - 2)),
    # Source or patch set ids to turn on or off for this run (runner/local.json keeps a choice).
    [string[]]$Enable,
    [string[]]$Disable,
    # Print what would be built and stop.
    [switch]$ShowPlan,
    # Clone the sources, put the patches on, print the source folder and stop. Nothing is
    # compiled or installed, so it is safe while the game runs; a patch that does not apply
    # fails here.
    [switch]$SourceOnly,
    # Make a local source tree (base plus committed patches) in this new folder outside the
    # checkout, build from it from now on (runner/local.json), and stop.
    [string]$MakeLocalSource,
    # Do everything up to the compiler (source, generated files, Windows resource, build
    # environment), print the Cargo command and stop. Installs nothing.
    [switch]$DryRun,
    # Compile one half (the runner, or the native keys DLL), leave it in <build folder>/prebuilt
    # and stop. Installs nothing. GitHub compiles the halves on two machines at once.
    [ValidateSet('Runner', 'NativeKeys')][string]$CompileOnly,
    # Take a half from <build folder>/prebuilt when it was made from exactly this source;
    # compile it otherwise.
    [switch]$UsePrebuilt
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'lib\RunnerBuild.ps1')
$project = Split-Path -Parent $PSScriptRoot
$localSource = if (!$MakeLocalSource) { Get-RunnerLocalSourcePath $project }
$manifest = Read-RunnerManifest (Get-RunnerManifestPath $project $localSource)
$plan = Get-RunnerPlan $project $manifest $Enable $Disable
if ($MakeLocalSource) {
    $build = Resolve-RunnerBuildDirectory $project $manifest
    New-Item -ItemType Directory -Force -Path $build | Out-Null
    Write-Host "Local source tree: $(New-RunnerLocalSource $plan $build $Upstream $MakeLocalSource)"
    return
}
if ($localSource) { $plan = Use-RunnerLocalSource $plan $localSource -ReadOnly:$ShowPlan }
$hash = $plan.Hash

if ($ShowPlan) {
    Write-Host "Runner NG $hash"
    Write-Host "  base     $($plan.Base.id) $($plan.Base.repository) @ $($plan.Base.commit.Substring(0, 12))"
    foreach ($overlay in $plan.Overlays) { Write-Host "  overlay  $($overlay.id) $($overlay.repository) @ $($overlay.commit.Substring(0, 12))" }
    if ($localSource) { Write-Host "  local    $localSource (built as it stands, no patching)" }
    if (!$localSource -and $plan.Base.directory) { Write-Host "  source   $($plan.Base.directory) (built as it stands)" }
    foreach ($set in $plan.Sets) { Write-Host "  patches  $($set.Id): $($set.Patches.Count) from $($set.Directory)" }
    return
}

if (!$NeuralRenderingDll) {
    $NeuralRenderingDll = Expand-RunnerTokens $manifest.package.neuralRendering.defaultSource @{ localappdata = $env:LOCALAPPDATA }
}
$neuralRenderingHash = $manifest.package.neuralRendering.sha256
$preview = Join-Path $env:LOCALAPPDATA $manifest.slot.install
$build = Resolve-RunnerBuildDirectory $project $manifest

if ($SourceOnly) {
    New-Item -ItemType Directory -Force -Path $build | Out-Null
    $lease = [IO.File]::Open((Join-Path $build 'build.lock'), 'OpenOrCreate', 'ReadWrite', 'None')
    try { Write-Host (Initialize-RunnerSource $plan $build $Upstream) } finally { $lease.Dispose() }
    return
}

# Process names a runner has had; any of them running blocks installing a new one.
$runnerProcesses = @(($manifest.build.binary -replace '\.exe$', ''), 'darner', 'vodka', 'larp', 'sixmoon')
function Assert-Idle {
    if (Get-Process -Name $runnerProcesses -ErrorAction SilentlyContinue) {
        throw 'Close the game before building or installing the runner.'
    }
}

Assert-Idle
New-Item -ItemType Directory -Force -Path $build | Out-Null
if (!$CompileOnly) { New-Item -ItemType Directory -Force -Path $preview | Out-Null }
$prebuilt = Join-Path $build 'prebuilt'

# Omega's own native keys (runner\native-input): its own workspace, loaded by the runner on request.
function Build-NativeKeys {
    $bindsTarget = Join-Path $build 'native-binds'
    Push-Location -LiteralPath (Join-Path $project 'runner\native-input')
    try {
        Assert-Idle
        Invoke-Checked cargo @('build', '--release', '--locked', '-p', 'native-mod', '--target', $manifest.build.target, '--target-dir', $bindsTarget, '--jobs', "$Jobs") | Out-Host
    } finally { Pop-Location }
    return Join-Path $bindsTarget "$($manifest.build.target)\release\omega_input.dll"
}
# The two plugins each have a small workspace of their own.
function Build-RunnerPlugin([string]$Workspace, [string]$Dll) {
    $pluginTarget = Join-Path $build $Workspace
    Push-Location -LiteralPath (Join-Path $project "runner\$Workspace")
    try {
        Assert-Idle
        Invoke-Checked cargo @('build', '--release', '--locked', '--target', $manifest.build.target, '--target-dir', $pluginTarget, '--jobs', "$Jobs") | Out-Host
    } finally { Pop-Location }
    return Join-Path $pluginTarget "$($manifest.build.target)\release\$Dll"
}
function Get-TestScenesId { return Get-RunnerTreeHash $project 'runner/test-scenes' ([pscustomobject]@{ generate = @() }) }
function Get-BenchSpotsId {
    # Bench spots also compiles the scene plugin's native bindings and camera calibration.
    return (Get-RunnerTreeHash $project 'runner/bench-spots' ([pscustomobject]@{ generate = @() })) + '-' + (Get-TestScenesId)
}
function Get-NativeKeysId { return Get-RunnerTreeHash $project 'runner/native-input' ([pscustomobject]@{ generate = @() }) }

$lease = [IO.File]::Open((Join-Path $build 'build.lock'), 'OpenOrCreate', 'ReadWrite', 'None')
try {
    $selection = Join-Path $preview 'current.txt'
    $inputs = @($PSCommandPath) + @($manifest.inputs | ForEach-Object { Join-Path $project $_ }) + @(Join-Path $project 'runner\manifest.json')
    $launcherProject = [xml](Get-Content -LiteralPath (Join-Path $project 'tools\omega-launcher\OmegaLauncher.csproj') -Raw)
    $releaseVersion = $launcherProject.Project.PropertyGroup.VersionPrefix
    if ($releaseVersion -cnotmatch '\A[0-9]{1,4}(\.[0-9]{1,4}){2}\z') {
        throw 'Omega VersionPrefix must have three numeric parts.'
    }
    $inputs += @(Get-ChildItem -LiteralPath (Join-Path $project 'runner\native-input'), (Join-Path $project 'runner\test-scenes'), (Join-Path $project 'runner\bench-spots') -File -Recurse |
        Where-Object { $_.FullName -notmatch '\\target\\' } | Sort-Object FullName | ForEach-Object FullName)
    $signature = $hash + ((Get-FileHash -LiteralPath $inputs).Hash -join '') + ':' + $releaseVersion
    if ($CompileOnly -ceq 'NativeKeys') {
        $id = Get-NativeKeysId
        Save-RunnerPrebuilt $prebuilt (Build-NativeKeys) $id
        Save-RunnerPrebuilt $prebuilt (Build-RunnerPlugin 'test-scenes' 'omega_scenes.dll') (Get-TestScenesId)
        Save-RunnerPrebuilt $prebuilt (Build-RunnerPlugin 'bench-spots' 'omega_spots.dll') (Get-BenchSpotsId)
        Write-Host "Native keys compiled ($id)"
        return
    }
    if (!$CompileOnly -and $IfChanged -and (Test-Path -LiteralPath $selection -PathType Leaf)) {
        $current = [IO.File]::ReadAllText($selection).Trim()
        if ((Test-RunnerSlotName $current) -and (Test-RunnerSlot (Join-Path $preview $current) $signature $manifest.package.requiredFiles)) {
            Write-Host "Runner NG already current ($hash)"
            return
        }
    }
    $source = Initialize-RunnerSource $plan $build $Upstream
    $tokens = @{ build = $build; source = $source; repo = $project; hash = $hash; localappdata = $env:LOCALAPPDATA }

    $binary = $manifest.build.binary
    $identity = $manifest.build.identity
    $runnerId = "$hash $releaseVersion"
    $exe = if ($UsePrebuilt) { Get-RunnerPrebuilt $prebuilt $binary $runnerId }
    if (!$exe) {
        foreach ($step in @($manifest.generate)) {
            $arguments = @{}
            foreach ($name in $step.arguments.PSObject.Properties.Name) {
                $arguments[$name] = Expand-RunnerTokens $step.arguments.$name $tokens
            }
            & (Join-Path $project $step.script) @arguments
        }

        $icon = Join-Path $build 'branding'
        & (Join-Path $PSScriptRoot 'New-OmegaIcon.ps1') -Folder $icon -ImagePath (Join-Path $project 'branding\omega.png')
        $commaVersion = ($releaseVersion + '.0').Replace('.', ',')
        $resourceScript = Join-Path $icon 'omega.rc'
        @"
1 ICON "omega.ico"
1 VERSIONINFO
FILEVERSION $commaVersion
PRODUCTVERSION $commaVersion
FILEOS 0x40004
FILETYPE 1
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "FileDescription", "$($identity.fileDescription)\0"
            VALUE "FileVersion", "$releaseVersion\0"
            VALUE "InternalName", "$($identity.internalName)\0"
            VALUE "OriginalFilename", "$($identity.originalFilename)\0"
            VALUE "ProductName", "$($identity.productName)\0"
            VALUE "ProductVersion", "$releaseVersion\0"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0409, 1200
    END
END
"@ | Set-Content -LiteralPath $resourceScript -Encoding ascii
        $resource = Join-Path $icon 'omega.res'
        $kits = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Windows Kits\10\bin'
        $rc = Get-ChildItem -LiteralPath $kits -Directory |
            Sort-Object Name -Descending |
            ForEach-Object { Join-Path $_.FullName 'x64\rc.exe' } |
            Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } |
            Select-Object -First 1
        if (!$rc) { throw 'The Windows SDK resource compiler was not found.' }
        Push-Location -LiteralPath $icon
        try { Invoke-Checked $rc @('/nologo', '/fo', $resource, $resourceScript) }
        finally { Pop-Location }

        $tokens.resource = $resource
        $cargoTarget = Join-Path $build 'cargo'
        $variables = @{
            CARGO_TARGET_DIR = $cargoTarget
            CARGO_PROFILE_RELEASE_LTO = $manifest.build.cargoProfile.LTO
            CARGO_PROFILE_RELEASE_CODEGEN_UNITS = $manifest.build.cargoProfile.CODEGEN_UNITS
            RUSTFLAGS = $manifest.build.rustflags
        }
        foreach ($name in $manifest.build.environment.PSObject.Properties.Name) {
            $variables[$name] = Expand-RunnerTokens $manifest.build.environment.$name $tokens
        }
        if ($DryRun) {
            foreach ($name in ($variables.Keys | Sort-Object)) { Write-Host "  $name=$($variables[$name])" }
            Write-Host "  cd $source"
            Write-Host "  cargo build --release --locked -p $($manifest.build.package) --target $($manifest.build.target) --jobs $Jobs"
            return
        }
        $previous = @{}
        foreach ($name in $variables.Keys) {
            $previous[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
            [Environment]::SetEnvironmentVariable($name, $variables[$name], 'Process')
        }
        Push-Location -LiteralPath $source
        try {
            Assert-Idle
            Invoke-Checked cargo @('build', '--release', '--locked', '-p', $manifest.build.package, '--target', $manifest.build.target, '--jobs', "$Jobs")
        } finally {
            Pop-Location
            foreach ($name in $previous.Keys) {
                [Environment]::SetEnvironmentVariable($name, $previous[$name], 'Process')
            }
        }
        $exe = Join-Path $cargoTarget "$($manifest.build.target)\release\$binary"
    }
    if ($CompileOnly) {
        Save-RunnerPrebuilt $prebuilt $exe $runnerId
        Write-Host "Runner NG compiled ($runnerId)"
        return
    }

    Assert-Idle
    $commit = Get-RunnerCommit $project $hash
    $version = New-RunnerSlotName $preview $commit.Number $commit.Commit
    $slot = Join-Path $preview $version
    New-Item -ItemType Directory -Path $slot | Out-Null
    $tokens.slot = $slot
    $found = (Get-Item -LiteralPath $exe).VersionInfo
    if ($found.FileDescription -cne $identity.fileDescription -or $found.OriginalFilename -cne $identity.originalFilename -or
        $found.ProductVersion -cne $releaseVersion) {
        throw 'The built runner does not have the Omega Windows file identity.'
    }
    Copy-Item -LiteralPath $exe -Destination $slot
    $nativeKeys = if ($UsePrebuilt) { Get-RunnerPrebuilt $prebuilt 'omega_input.dll' (Get-NativeKeysId) }
    if (!$nativeKeys) { $nativeKeys = Build-NativeKeys }
    $null = New-Item -ItemType Directory -Path (Join-Path $slot 'native-binds')
    Copy-Item -LiteralPath $nativeKeys -Destination (Join-Path $slot 'native-binds')
    Copy-Item -LiteralPath (Join-Path $project 'runner\native-input\LICENSE') -Destination (Join-Path $slot 'native-binds')
    $testScenes = if ($UsePrebuilt) { Get-RunnerPrebuilt $prebuilt 'omega_scenes.dll' (Get-TestScenesId) }
    if (!$testScenes) { $testScenes = Build-RunnerPlugin 'test-scenes' 'omega_scenes.dll' }
    $null = New-Item -ItemType Directory -Path (Join-Path $slot 'test-scenes')
    Copy-Item -LiteralPath $testScenes -Destination (Join-Path $slot 'test-scenes\omega_scenes.asi')
    Copy-Item -LiteralPath (Join-Path $project 'runner\test-scenes\scenes') -Destination (Join-Path $slot 'test-scenes') -Recurse
    $benchSpots = if ($UsePrebuilt) { Get-RunnerPrebuilt $prebuilt 'omega_spots.dll' (Get-BenchSpotsId) }
    if (!$benchSpots) { $benchSpots = Build-RunnerPlugin 'bench-spots' 'omega_spots.dll' }
    $null = New-Item -ItemType Directory -Path (Join-Path $slot 'bench-spots')
    Copy-Item -LiteralPath $benchSpots -Destination (Join-Path $slot 'bench-spots\omega_spots.asi')
    $catalog = @(Invoke-Checked (Join-Path $slot $binary) @('graphics-catalog'))
    if ($catalog.Count -lt $manifest.build.minimumGraphicsRows -or
        @($catalog | Where-Object { $_.Split([char]9).Count -lt 8 }).Count -or
        @($catalog | ForEach-Object { $_.Split([char]9)[0] } | Sort-Object -Unique).Count -ne $catalog.Count) {
        throw 'The built runner returned an incomplete graphics catalog.'
    }
    $catalog | Set-Content -LiteralPath (Join-Path $slot 'graphics.tsv') -Encoding utf8

    foreach ($copy in @($manifest.package.copy)) {
        $from = Expand-RunnerTokens $copy.from $tokens
        $to = Expand-RunnerTokens $copy.to $tokens
        if (!(Test-Path -LiteralPath $from)) {
            if ($copy.required) { throw "Missing $from." }
            continue
        }
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $to) | Out-Null
        Copy-Item -LiteralPath $from -Destination $to -Recurse
    }

    if (!$RuntimeDirectory) {
        $roots = @($preview) + @(@($manifest.slot.legacyRuntimeRoots) | Where-Object { $_ } | ForEach-Object { Join-Path $env:LOCALAPPDATA $_ })
        $RuntimeDirectory = Find-RunnerSlot $roots
    }
    if ($RuntimeDirectory) {
        foreach ($name in $manifest.package.runtimes.reuse) {
            $runtime = Join-Path $RuntimeDirectory $name
            if (Test-Path -LiteralPath $runtime) { Copy-Item -LiteralPath $runtime -Destination $slot -Recurse }
        }
    }
    & (Expand-RunnerTokens $manifest.package.runtimes.script $tokens) -Destination $slot -Components @($manifest.package.runtimes.components)

    # DLSS 5 Neural Rendering stays off until it is turned on in F1 or the launcher.
    $neuralTarget = Join-Path $slot $manifest.package.neuralRendering.target
    if (Test-Path -LiteralPath $NeuralRenderingDll -PathType Leaf) {
        $neuralSignature = Get-AuthenticodeSignature -LiteralPath $NeuralRenderingDll
        if ((Get-FileHash -LiteralPath $NeuralRenderingDll).Hash -cne $neuralRenderingHash -or
            $neuralSignature.Status -ne 'Valid' -or
            $neuralSignature.SignerCertificate.Subject -notmatch ('(^|, )CN=' + [regex]::Escape($manifest.package.neuralRendering.signer) + '(,|$)')) {
            throw "$NeuralRenderingDll is not NVIDIA's signed DLSS 5 model that the manifest pins."
        }
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $neuralTarget) | Out-Null
        Copy-Item -LiteralPath $NeuralRenderingDll -Destination $neuralTarget -Force
    } elseif (Test-Path -LiteralPath $neuralTarget -PathType Leaf) {
        if ((Get-FileHash -LiteralPath $neuralTarget).Hash -cne $neuralRenderingHash) {
            Remove-Item -LiteralPath $neuralTarget
            Write-Warning 'Removed an unpinned DLSS 5 model from the previous runtime files.'
        }
    } else {
        Write-Warning "DLSS 5 Neural Rendering is unavailable: $NeuralRenderingDll was not found."
    }

    # What this build is made of, kept beside the files for anyone asking later.
    [ordered]@{
        hash = $hash
        # True also for the checkout's own source when the published runner is not built from it,
        # so that a launcher update does not replace this build with an older one.
        localSource = [bool]$localSource -or ($plan.Base.directory -and
            $hash -cne (Get-Content -LiteralPath (Join-Path $project 'runner\published.json') -Raw | ConvertFrom-Json).build)
        sources = @(@($plan.Base) + @($plan.Overlays) | ForEach-Object { [ordered]@{ id = $_.id; repository = $_.repository; ref = $_.ref; commit = $_.commit } })
        patchSets = @($plan.Sets | ForEach-Object { [ordered]@{ id = $_.Id; patches = $_.Patches.Count } })
    } | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $slot 'build-info.json') -Encoding utf8

    Assert-Idle
    $files = foreach ($file in Get-ChildItem -LiteralPath $slot -File -Recurse) {
        @{ name = $file.FullName.Substring($slot.Length + 1); hash = (Get-FileHash -LiteralPath $file.FullName).Hash }
    }
    $cacheRevision = [int]$manifest.shaderCacheRevision
    @{
        signature = $signature
        files = $files
        shaderCacheRevision = $cacheRevision
        shaderCacheUpdate = Get-ShaderCacheUpdate $preview $cacheRevision
    } | ConvertTo-Json -Depth 4 |
        Set-Content -LiteralPath (Join-Path $slot 'installed.json') -Encoding utf8
    $pending = Join-Path $preview "$version.txt"
    [IO.File]::WriteAllText($pending, $version)
    if (Test-Path -LiteralPath $selection) {
        $previousSelection = Join-Path $preview "$version.previous"
        [IO.File]::Replace($pending, $selection, $previousSelection)
        [IO.File]::Delete($previousSelection)
    }
    else { [IO.File]::Move($pending, $selection) }
    Write-Host "Omega Runner NG built at $slot"
} finally {
    $lease.Dispose()
}
