# Build an isolated Omega preview from the pinned Vodka source.
[CmdletBinding()]
param(
    [string]$Upstream,
    [string]$RuntimeDirectory,
    # NVIDIA's signed DLSS 5 Neural Rendering model (RTX 50). Copied into the
    # slot's dlss folder when it matches the hash Vodka 0.7.3 pins.
    [string]$NeuralRenderingDll = (Join-Path $env:LOCALAPPDATA 'Omega\nvidia-sdk\dlssnr\nvngx_dlssnr.dll'),
    [switch]$IfChanged,
    [ValidateRange(1, 32)][int]$Jobs = 4
)

$ErrorActionPreference = 'Stop'
# Vodka v0.7.3. Slots keep the v063- name: the launcher and packer match it.
$revision = '8ae22b02f19c15bf0da60a8f0d4fb076004e88f7'
$neuralRenderingHash = '2BC19BC09A7B89DD44F73E2AC0108FCC586E2154BDD0830F242F4F040E28789F'
$project = Split-Path -Parent $PSScriptRoot
$preview = Join-Path $env:LOCALAPPDATA 'Omega\Omega-RunnerNG'
$build = Join-Path $project 'target\omega-vodka'
$mouseArt = Join-Path $PSScriptRoot 'New-OmegaMousePromptArt.ps1'
$patches = @(Get-ChildItem -LiteralPath $PSScriptRoot -Filter 'vodka-*.patch' | Sort-Object { [int]($_.Name -replace '^vodka-(\d+)-.*$', '$1') })
if (!$patches) { throw 'Could not find the Omega Vodka patches.' }

function Assert-Idle {
    if (Get-Process -Name omega, darner, vodka, larp, sixmoon -ErrorAction SilentlyContinue) {
        throw 'Close the game before building or installing the preview.'
    }
}

function Invoke-Checked([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program exited with code $LASTEXITCODE." }
}

# Validate the installed slot before skipping a build. Include all shipped
# runtime files but ignore caches and logs created later by the runner.
function Test-PreviewSlot([string]$Path, [string]$Signature) {
    try {
        $manifest = Get-Content -LiteralPath (Join-Path $Path 'installed.json') -Raw | ConvertFrom-Json
        if ($manifest.signature -cne $Signature -or !$manifest.files) { return $false }
        $found = @{}
        foreach ($file in $manifest.files) {
            if ($file.name -match '[:/]|(^|\\)\.\.(\\|$)' -or [IO.Path]::IsPathRooted($file.name)) { return $false }
            $installed = Join-Path $Path $file.name
            if ((Get-FileHash -LiteralPath $installed).Hash -cne $file.hash) { return $false }
            $found[$file.name] = $true
        }
        return ($found['omega.exe'] -and $found['graphics.tsv'] -and $found['SDL3.dll'])
    } catch { return $false }
}

Assert-Idle
New-Item -ItemType Directory -Force -Path $build, $preview | Out-Null
$lease = [IO.File]::Open((Join-Path $build 'build.lock'), 'OpenOrCreate', 'ReadWrite', 'None')
try {
    $fingerprint = $revision + (($patches | ForEach-Object { (Get-FileHash -LiteralPath $_.FullName).Hash }) -join '')
    $hash = (Get-FileHash -InputStream ([IO.MemoryStream]::new([Text.Encoding]::UTF8.GetBytes($fingerprint)))).Hash.Substring(0, 16).ToLowerInvariant()
    $selection = Join-Path $preview 'current.txt'
    $inputs = @($PSCommandPath, $mouseArt, (Join-Path $PSScriptRoot 'New-OmegaIcon.ps1'), (Join-Path $project 'branding\omega.png'))
    $signature = $hash + ((Get-FileHash -LiteralPath $inputs).Hash -join '')
    if ($IfChanged -and (Test-Path -LiteralPath $selection -PathType Leaf)) {
        $current = [IO.File]::ReadAllText($selection).Trim()
        if ($current -cmatch "^v063-$hash-[a-f0-9]{8}$" -and (Test-PreviewSlot (Join-Path $preview $current) $signature)) {
            Write-Host "Runner NG already current ($hash)"
            return
        }
    }
    $source = Join-Path $build "source-$hash"
    if (!(Test-Path -LiteralPath (Join-Path $source '.git'))) {
        if (!$Upstream) {
            $Upstream = Join-Path $build 'upstream-073'
            if (!(Test-Path -LiteralPath (Join-Path $Upstream '.git'))) {
                Invoke-Checked git @('clone', '--depth', '1', '--branch', 'v0.7.3', 'https://github.com/skuza-oss/vodka.git', $Upstream)
            }
        }
        $actual = Invoke-Checked git @('-C', $Upstream, 'rev-parse', "$revision^{commit}")
        if ($actual -cne $revision) { throw "Could not resolve Vodka commit $revision." }
        Invoke-Checked git @('clone', '--no-checkout', '--no-hardlinks', $Upstream, $source)
    }
    Invoke-Checked git @('-C', $source, 'checkout', '--detach', $revision)
    # A later patch can edit files introduced earlier. Git must check the
    # entire series as one input to see intermediate versions of those files.
    $stack = Join-Path $build "patches-$hash.patch"
    $parts = foreach ($patch in $patches) {
        [IO.File]::ReadAllText($patch.FullName).Replace("`r`n", "`n").TrimEnd([char]10)
    }
    [IO.File]::WriteAllText($stack, ($parts -join "`n") + "`n")
    # Compare with the expected tree, including new files. Reversing a
    # series that edits a file after creating it is not a reliable check.
    $oldIndex = $env:GIT_INDEX_FILE
    $indexPath = Join-Path $build ("index-" + [guid]::NewGuid().ToString('N'))
    try {
        $env:GIT_INDEX_FILE = $indexPath
        Invoke-Checked git @('-C', $source, 'read-tree', $revision)
        Invoke-Checked git @('-C', $source, 'apply', '--cached', '--whitespace=error-all', $stack)
        & git -C $source diff --quiet
        $needsPatch = $LASTEXITCODE
        if ($needsPatch -gt 1) { throw 'Could not verify the preview source.' }
    } finally {
        $env:GIT_INDEX_FILE = $oldIndex
        [IO.File]::Delete($indexPath)
    }
    if ($needsPatch) {
        Invoke-Checked git @('-C', $source, 'apply', '--check', '--whitespace=error-all', $stack)
        Invoke-Checked git @('-C', $source, 'apply', $stack)
    }

    & $mouseArt -Archive (Join-Path $build 'kenney-input-prompts.zip') `
        -OutputPath (Join-Path $source 'crates\larp-game\src\prompts\mouse_art.generated.rs')

    $icon = Join-Path $build 'branding'
    & (Join-Path $PSScriptRoot 'New-OmegaIcon.ps1') -Folder $icon -ImagePath (Join-Path $project 'branding\omega.png')
    $resourceScript = Join-Path $icon 'omega.rc'
    @'
1 ICON "omega.ico"
1 VERSIONINFO
FILEVERSION 0,7,3,0
PRODUCTVERSION 0,7,3,0
FILEOS 0x40004
FILETYPE 1
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "FileDescription", "Omega\0"
            VALUE "FileVersion", "0.7.3.0\0"
            VALUE "InternalName", "omega\0"
            VALUE "OriginalFilename", "omega.exe\0"
            VALUE "ProductName", "Omega VI\0"
            VALUE "ProductVersion", "0.7.3.0\0"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0409, 1200
    END
END
'@ | Set-Content -LiteralPath $resourceScript -Encoding ascii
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

    $variables = @{
        CARGO_TARGET_DIR = Join-Path $build 'cargo'
        CARGO_PROFILE_RELEASE_LTO = 'fat'
        CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '1'
        OMEGA_WIN_RESOURCE = $resource
        RUSTFLAGS = '-C target-cpu=x86-64-v3'
        VODKA_BUILD_ID = "omega-$hash"
    }
    $previous = @{}
    foreach ($name in $variables.Keys) {
        $previous[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
        [Environment]::SetEnvironmentVariable($name, $variables[$name], 'Process')
    }
    Push-Location -LiteralPath $source
    try {
        Assert-Idle
        Invoke-Checked cargo @('build', '--release', '--locked', '-p', 'larp', '--target', 'x86_64-pc-windows-msvc', '--jobs', "$Jobs")
    } finally {
        Pop-Location
        foreach ($name in $previous.Keys) {
            [Environment]::SetEnvironmentVariable($name, $previous[$name], 'Process')
        }
    }

    Assert-Idle
    $exe = Join-Path $variables.CARGO_TARGET_DIR 'x86_64-pc-windows-msvc\release\omega.exe'
    $version = "v063-$hash-" + [guid]::NewGuid().ToString('N').Substring(0, 8)
    $slot = Join-Path $preview $version
    New-Item -ItemType Directory -Path $slot | Out-Null
    $identity = (Get-Item -LiteralPath $exe).VersionInfo
    if ($identity.FileDescription -cne 'Omega' -or $identity.OriginalFilename -cne 'omega.exe') {
        throw 'The built runner does not have the Omega Windows file identity.'
    }
    Copy-Item -LiteralPath $exe -Destination $slot
    $catalog = @(Invoke-Checked (Join-Path $slot 'omega.exe') @('graphics-catalog'))
    if ($catalog.Count -lt 109 -or
        @($catalog | Where-Object { $_.Split([char]9).Count -lt 8 }).Count -or
        @($catalog | ForEach-Object { $_.Split([char]9)[0] } | Sort-Object -Unique).Count -ne $catalog.Count) {
        throw 'The built runner returned an incomplete graphics catalog.'
    }
    $catalog | Set-Content -LiteralPath (Join-Path $slot 'graphics.tsv') -Encoding utf8
    Copy-Item -LiteralPath (Join-Path $source 'target\shader-replace') -Destination $slot -Recurse
    Copy-Item -LiteralPath (Join-Path $source 'LICENSE') -Destination $slot
    $licenses = Join-Path $slot 'licenses'
    New-Item -ItemType Directory -Path $licenses | Out-Null
    Copy-Item -LiteralPath (Join-Path $source 'crates\larp-gpu\d3d12ma\LICENSE.txt') -Destination (Join-Path $licenses 'D3D12MA-LICENSE.txt')
    Copy-Item -LiteralPath (Join-Path $source 'crates\larp-gpu\d3d12ma\NOTICES.txt') -Destination (Join-Path $licenses 'D3D12MA-NOTICES.txt')
    Copy-Item -LiteralPath (Join-Path $source 'crates\larp-ultrawide\CREDITS.txt') -Destination $licenses

    if (!$RuntimeDirectory) {
        foreach ($runtimeRoot in @($preview, (Join-Path $env:LOCALAPPDATA 'Omega\vodka-runner'))) {
            $currentFile = Join-Path $runtimeRoot 'current.txt'
            if (!(Test-Path -LiteralPath $currentFile -PathType Leaf)) { continue }
            $currentSlot = [IO.File]::ReadAllText($currentFile).Trim()
            if ($currentSlot -cmatch '^v063-[a-f0-9]{16}-[a-f0-9]{8}$') {
                $candidate = Join-Path $runtimeRoot $currentSlot
                if (Test-Path -LiteralPath $candidate -PathType Container) { $RuntimeDirectory = $candidate; break }
            }
        }
    }
    if ($RuntimeDirectory) {
        foreach ($name in 'D3D12', 'dlss', 'streamline', 'mfg', 'fsr', 'xess', 'SDL3.dll', 'sdl3-license.txt') {
            $runtime = Join-Path $RuntimeDirectory $name
            if (Test-Path -LiteralPath $runtime) { Copy-Item -LiteralPath $runtime -Destination $slot -Recurse }
        }
    }
    & (Join-Path $source 'scripts\get-runtimes.ps1') -Destination $slot -Components D3D12,DLSS,DLSSRR,Streamline,MFG,FSR,XeSS,SDL3
    # DLSS 5 Neural Rendering stays off until it is turned on in F1 or the launcher.
    $neuralTarget = Join-Path $slot 'dlss\nvngx_dlssnr.dll'
    if (Test-Path -LiteralPath $NeuralRenderingDll -PathType Leaf) {
        $neuralSignature = Get-AuthenticodeSignature -LiteralPath $NeuralRenderingDll
        if ((Get-FileHash -LiteralPath $NeuralRenderingDll).Hash -cne $neuralRenderingHash -or
            $neuralSignature.Status -ne 'Valid' -or
            $neuralSignature.SignerCertificate.Subject -notmatch '(^|, )CN=NVIDIA Corporation(,|$)') {
            throw "$NeuralRenderingDll is not NVIDIA's signed DLSS 5 model that Vodka 0.7.3 pins."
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
    Assert-Idle
    $files = foreach ($file in Get-ChildItem -LiteralPath $slot -File -Recurse) {
        @{ name = $file.FullName.Substring($slot.Length + 1); hash = (Get-FileHash -LiteralPath $file.FullName).Hash }
    }
    @{ signature = $signature; files = $files } | ConvertTo-Json -Depth 4 |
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
