param(
    [Parameter(Mandatory)]
    [string]$GameDirectory,
    [switch]$RequireClosed,
    [switch]$Remove,
    [ValidatePattern('^v0\.[0-9]+\.[0-9]+$')]
    [string]$ReleaseVersion
)

$ErrorActionPreference = 'Stop'
function Assert-RunnerClosed {
    if ($RequireClosed -and (Get-Process omega,victory,darner,vodka,larp,sixmoon -ErrorAction SilentlyContinue)) {
        throw 'Close the game before updating ScriptHook VI.'
    }
}
Assert-RunnerClosed
$game = (Resolve-Path -LiteralPath $GameDirectory).Path
if (!(Test-Path -LiteralPath (Join-Path $game 'game_scarlett_master.exe') -PathType Leaf)) {
    throw 'Select the Xbox game folder containing game_scarlett_master.exe.'
}
if ($Remove) {
    # Archive the trainer and any staged plugin update. The core and native
    # database are shared with other plugins, including 4 Players Co-op.
    $shvi = Join-Path $game 'shvi'
    $files = @('plugins/trainer.asi', 'plugins/trainer.asi.off',
        'plugins/trainer.asi.next', 'plugins/trainer.asi.next-hashes',
        'plugins/trainer.asi.off.next', 'plugins/trainer.asi.off.next-hashes',
        'omega-version.txt') | ForEach-Object { Join-Path $shvi $_ } |
        Where-Object { Test-Path -LiteralPath $_ -PathType Leaf }
    if ($files) {
        $backup = Join-Path $shvi ("trainer-backups/" + [Guid]::NewGuid().ToString('N'))
        $null = [IO.Directory]::CreateDirectory($backup)
        Assert-RunnerClosed
        foreach ($file in $files) {
            [IO.File]::Move($file, (Join-Path $backup (Split-Path -Leaf $file)))
        }
    }
    Write-Output 'ScriptHook VI trainer removed. Shared runtime files were kept.'
    return
}

# Co-op owns the active core. Its installer restores omega-core.dll on removal.
$coopOwnsCore = Test-Path -LiteralPath (Join-Path $game 'shvi/omega-coop.txt') -PathType Leaf
$coreRelative = if ($coopOwnsCore) { 'shvi/omega-core.dll' } else { 'shvi/shvi_core.dll' }

# v0.1.0. Since 57b1946 it releases the game's native lock after a native faults (before, the game
# hung for good: 2026-12-11), went through an in-game test pass of every trainer category and adds
# the crash report helper shvi_crash.exe.
$revision = 'a5529d4cc223b4e168de36bb1ce7b1c39410149f'
if ($ReleaseVersion -and $coopOwnsCore) {
    throw 'This game folder uses the ScriptHook core bundled with 4 Players Co-op.'
}
$source = Join-Path $env:LOCALAPPDATA 'Omega/scripthook-vi-source'
$build = Join-Path $source $(if ($ReleaseVersion) { "omega-build-$ReleaseVersion" } else { 'omega-build-status-off' })
if (!(Test-Path -LiteralPath (Join-Path $source '.git'))) {
    git init $source
    if ($LASTEXITCODE) { throw 'Could not create the ScriptHook VI source checkout.' }
    git -C $source remote add origin https://github.com/modpapi/scripthook-vi.git
    if ($LASTEXITCODE) { throw 'Could not configure the ScriptHook VI source checkout.' }
}
$changes = git -C $source status --porcelain --untracked-files=no
if ($LASTEXITCODE -or $changes) { throw 'ScriptHook VI source has local changes.' }
if ($ReleaseVersion) {
    $publicRepo = 'https://github.com/modpapi/scripthook-vi.git'
    git -C $source fetch --depth 1 --no-tags $publicRepo "refs/tags/$ReleaseVersion"
    if ($LASTEXITCODE) { throw 'Could not fetch the official ScriptHook VI release tag.' }
    $revision = git -C $source rev-parse 'FETCH_HEAD^{commit}'
    if ($LASTEXITCODE -or $revision -notmatch '^[0-9a-f]{40}$') { throw 'The release tag did not resolve to a source commit.' }
}
$actual = git -C $source rev-parse --verify -q HEAD
if ($actual -ne $revision) {
    if (!$ReleaseVersion) {
        git -C $source fetch --depth 1 origin $revision
        if ($LASTEXITCODE) { throw 'Could not fetch the supported ScriptHook VI source.' }
    }
    git -C $source switch --detach $revision
    if ($LASTEXITCODE) { throw 'Could not check out the pinned ScriptHook VI source.' }
}
$actual = git -C $source rev-parse HEAD
if ($LASTEXITCODE -or $actual -ne $revision) { throw 'Expected the pinned ScriptHook VI source revision.' }
if (!(Get-Command cmake -ErrorAction SilentlyContinue)) {
    # Visual Studio ships CMake without putting it on PATH.
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
    if (Test-Path -LiteralPath $vswhere -PathType Leaf) {
        $vs = & $vswhere -latest -products * -property installationPath
        $vsCmake = Join-Path "$vs" 'Common7/IDE/CommonExtensions/Microsoft/CMake/CMake/bin'
        if (Test-Path -LiteralPath (Join-Path $vsCmake 'cmake.exe') -PathType Leaf) { $env:Path = "$vsCmake;$env:Path" }
    }
}
if (!(Get-Command cmake -ErrorAction SilentlyContinue)) { throw 'CMake was not found (install it, or Visual Studio with C++).' }
if (Test-Path -LiteralPath (Join-Path $build 'CMakeCache.txt') -PathType Leaf) {
    # A build folder made under another checkout path makes CMake refuse it: start that one afresh.
    $cacheHome = Select-String -LiteralPath (Join-Path $build 'CMakeCache.txt') -Pattern '^CMAKE_HOME_DIRECTORY:INTERNAL=(.*)$'
    if ($cacheHome -and ([IO.Path]::GetFullPath($cacheHome.Matches[0].Groups[1].Value) -ne [IO.Path]::GetFullPath($source))) {
        Rename-Item -LiteralPath $build -NewName ((Split-Path $build -Leaf) + '.moved-' + (Get-Date -Format 'yyyyMMdd-HHmmss'))
    }
}

$trainerBinary = Join-Path $build 'shvi/plugins/trainer.asi'
$trainerRelative = 'shvi/plugins/trainer.asi'
$trainerTarget = Join-Path $game $trainerRelative
if (!(Test-Path -LiteralPath $trainerTarget -PathType Leaf) -and
    (Test-Path -LiteralPath "$trainerTarget.off" -PathType Leaf)) {
    $trainerRelative += '.off'
    $trainerTarget = Join-Path $game $trainerRelative
}
$trainerMarker = Join-Path $game 'shvi/omega-status-line-off'
$coreReceipt = Join-Path $game 'shvi/omega-shvi-core.sha256'
$deferred = $false
$unmodifiedTrainer = Join-Path $source 'omega-build/shvi/plugins/trainer.asi'
$originalTrainerHash = if (Test-Path -LiteralPath $unmodifiedTrainer -PathType Leaf) {
    (Get-FileHash -LiteralPath $unmodifiedTrainer).Hash
}
$managedTrainerHash = if (Test-Path -LiteralPath $trainerMarker -PathType Leaf) {
    [IO.File]::ReadAllText($trainerMarker).Trim()
} elseif (Test-Path -LiteralPath "$trainerTarget.next-hashes" -PathType Leaf) {
    $pendingHashes = [IO.File]::ReadAllLines("$trainerTarget.next-hashes")
    if ($pendingHashes.Length -eq 2) { $pendingHashes[0] }
}

$header = Join-Path $source 'samples/trainer/trainer.hpp'
$original = [IO.File]::ReadAllBytes($header)
$upstream = [Text.Encoding]::UTF8.GetString($original)
$default = 'bool showStatus = true;'
if ([regex]::Matches($upstream, [regex]::Escape($default)).Count -ne 1) {
    throw 'Could not find the pinned trainer status-line default.'
}
$patched = $upstream.Replace($default, 'bool showStatus = false;')
# "Give the largest weapon collection" tried every collection in turn. On 2026-12-11 the fourth one
# (fists_or_knife) faulted inside the game and the game stopped drawing frames for good. Collections 1 to 3
# are the ones seen working (4 listed weapons each, the most any gave), so the scan stops after them.
$scanStep = 'if (scan_.index < total) {'
if ([regex]::Matches($patched, [regex]::Escape($scanStep)).Count -ne 1) {
    throw 'Could not find the pinned trainer weapon collection scan.'
}
$patched = $patched.Replace($scanStep, 'if (scan_.index < total && scan_.index <= 3) {')
try {
    [IO.File]::WriteAllText($header, $patched, [Text.UTF8Encoding]::new($false))
    cmake -S $source -B $build -A x64
    if ($LASTEXITCODE) { throw 'ScriptHook VI configuration failed.' }
    cmake --build $build --config Release --target shvi_core shvi_crash trainer --parallel
    if ($LASTEXITCODE) { throw 'ScriptHook VI build failed.' }
} finally {
    if ([IO.File]::ReadAllText($header) -eq $patched) {
        [IO.File]::WriteAllBytes($header, $original)
    }
}
if ($originalTrainerHash -and (Get-FileHash -LiteralPath $trainerBinary).Hash -eq $originalTrainerHash) {
    throw 'The rebuilt trainer still matches the unmodified trainer.'
}

$coreTarget = Join-Path $game $coreRelative
$files = [ordered]@{
    $trainerRelative = $trainerBinary
    # The table the release installs (CMake: crossmap renamed to the game's PE timestamp).
    'shvi/natives/1794606036.json' = (Join-Path $source 'crossmap/gta6_xbox_1.0.2.1.json')
    # The core builds as ScriptHookVI.dll; Omega's runner loads it as shvi\shvi_core.dll (runner patch 07).
    $coreRelative = (Join-Path $build 'Release/ScriptHookVI.dll')
    'shvi/shvi_crash.exe' = (Join-Path $build 'Release/shvi_crash.exe')
}
# Identify standalone cores before replacing them. The standby core in a
# Co-op install can also be refreshed, with its prior bytes backed up.
$ownCores = @(Get-ChildItem -LiteralPath $source -Directory -Filter 'omega-build*' |
    ForEach-Object { Get-ChildItem -LiteralPath (Join-Path $_.FullName 'Release') -File -ErrorAction SilentlyContinue } |
    Where-Object Name -in 'shvi_core.dll','ScriptHookVI.dll' |
    ForEach-Object { (Get-FileHash -LiteralPath $_.FullName).Hash })
if (Test-Path -LiteralPath $coreReceipt -PathType Leaf) {
    $ownCores += [IO.File]::ReadAllText($coreReceipt).Trim()
}
$replace = @()
foreach ($relative in $files.Keys) {
    $target = Join-Path $game $relative
    $sourceFile = $files[$relative]
    if (!(Test-Path -LiteralPath $sourceFile -PathType Leaf)) { throw "Missing build output $sourceFile" }
    if (Test-Path -LiteralPath $target -PathType Leaf) {
        $current = (Get-FileHash -LiteralPath $target).Hash
        if ($current -eq (Get-FileHash -LiteralPath $sourceFile).Hash) { continue }
        $ours = if ($target -eq $trainerTarget) { $current -in @($originalTrainerHash, $managedTrainerHash) }
                elseif ($target -eq $coreTarget) { $coopOwnsCore -or $current -in $ownCores }
                else { $true }  # the generated native table and the crash helper: only this release writes them
        if (!$ours) { throw "Preserving the existing ScriptHook VI file at $target." }
        if ($target -ne $trainerTarget) { $replace += $target }
    }
}
if ($replace.Count -and (Get-Process omega,victory,darner,vodka,larp,sixmoon -ErrorAction SilentlyContinue)) {
    throw 'Close the game before updating ScriptHook VI.'
}
Assert-RunnerClosed
foreach ($relative in $files.Keys) {
    $target = Join-Path $game $relative
    $null = [IO.Directory]::CreateDirectory((Split-Path $target))
    if (!(Test-Path -LiteralPath $target)) {
        [IO.File]::Copy($files[$relative], $target)
    } elseif ($target -in $replace -and $target -eq $coreTarget) {
        $id = [Guid]::NewGuid().ToString('N')
        $stagedCore = "$target.$id.tmp"
        try {
            [IO.File]::Copy($files[$relative], $stagedCore)
            [IO.File]::Replace($stagedCore, $target, "$target.$id.backup")
        } finally {
            [IO.File]::Delete($stagedCore)
        }
    } elseif ($target -in $replace) {
        [IO.File]::Copy($files[$relative], $target, $true)
    } elseif ($target -eq $trainerTarget -and
        (Get-FileHash -LiteralPath $target).Hash -ne (Get-FileHash -LiteralPath $trainerBinary).Hash) {
        if (Get-Process omega,victory,darner,vodka,larp,sixmoon -ErrorAction SilentlyContinue) {
            $oldHash = (Get-FileHash -LiteralPath $target).Hash
            [IO.File]::Copy($trainerBinary, "$target.next", $true)
            $newHash = (Get-FileHash -LiteralPath $trainerBinary).Hash
            [IO.File]::WriteAllLines("$target.next-hashes", @($oldHash, $newHash))
            $deferred = $true
            continue
        }
        $staged = $target + '.' + [Guid]::NewGuid().ToString('N') + '.tmp'
        $backup = $target + '.' + [Guid]::NewGuid().ToString('N') + '.backup'
        try {
            [IO.File]::Copy($trainerBinary, $staged)
            [IO.File]::Replace($staged, $target, $backup)
        } finally {
            [IO.File]::Delete($staged)
        }
    }
}
if ($deferred) {
    Write-Output 'ScriptHook VI update staged. Close the game and launch with the trainer enabled to install it.'
    return
}
[IO.File]::WriteAllText($trainerMarker, (Get-FileHash -LiteralPath $trainerTarget).Hash)
[IO.File]::WriteAllText($coreReceipt, (Get-FileHash -LiteralPath $coreTarget).Hash)
$installedVersion = if ($ReleaseVersion) { $ReleaseVersion } else { $revision }
[IO.File]::WriteAllText((Join-Path $game 'shvi/omega-version.txt'), $installedVersion)
Write-Output 'ScriptHook VI trainer installed. Press F4 in offline story gameplay.'
