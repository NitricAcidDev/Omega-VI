# Tests of the runner build: the manifest, the patch sets, the patched source tree, the build
# folder and slot handling, and how names from before the rename still work. Offline: it builds
# throw-away git repositories, never the real runner. Exit code 1 when anything fails.
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\tests\Test-RunnerBuild.ps1
[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..')).Path
. (Join-Path $repo 'scripts\lib\RunnerBuild.ps1')

$script:failures = New-Object System.Collections.Generic.List[string]
$script:count = 0
function Test-Case([string]$Name, [scriptblock]$Body) {
    $script:count++
    try { & $Body; Write-Host "  ok    $Name" }
    catch { $script:failures.Add("$Name`n        $($_.Exception.Message)"); Write-Host "  FAIL  $Name" -ForegroundColor Red }
}
function Assert-True($Condition, [string]$Message = 'condition is false') { if (!$Condition) { throw $Message } }
function Assert-Equal($Actual, $Expected, [string]$Message = '') {
    if ($Actual -cne $Expected) { throw "$Message expected '$Expected', got '$Actual'" }
}
function Assert-Throws([scriptblock]$Body, [string]$Pattern) {
    try { & $Body } catch {
        if ($_.Exception.Message -notmatch $Pattern) { throw "threw '$($_.Exception.Message)', expected a match for '$Pattern'" }
        return
    }
    throw "did not throw (expected '$Pattern')"
}

$work = Join-Path ([IO.Path]::GetTempPath()) ('omega-runner-tests-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $work | Out-Null
$env:GIT_CONFIG_GLOBAL = Join-Path $work 'gitconfig'
[IO.File]::WriteAllText($env:GIT_CONFIG_GLOBAL, "[user]`n  name = test`n  email = test@localhost`n[core]`n  autocrlf = false`n[protocol `"file`"]`n  allow = always`n")

function New-Json($Value) { $Value | ConvertTo-Json -Depth 8 }
function New-TestRoot {
    $root = Join-Path $work ([guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path (Join-Path $root 'runner\patches') | Out-Null
    return $root
}
function New-TestManifest($Overrides) {
    $manifest = [ordered]@{
        schema = 1
        slot = [ordered]@{ install = 'Omega\Omega-RunnerNG'; legacyRuntimeRoots = @() }
        build = [ordered]@{ directory = 'target/runner'; legacyDirectories = @('target/old-runner') }
        sources = @([ordered]@{ id = 'base'; kind = 'base'; enabled = $true; repository = 'https://example.invalid/base.git'; ref = 'v1'; commit = ('a' * 40) })
        patchSets = @([ordered]@{ id = 'main'; source = 'base'; enabled = $true; directory = 'runner/patches' })
        generate = @()
    }
    if ($Overrides) { foreach ($key in $Overrides.Keys) { $manifest[$key] = $Overrides[$key] } }
    return $manifest
}
function Write-TestManifest([string]$Root, $Manifest) {
    $path = Join-Path $Root 'runner\manifest.json'
    [IO.File]::WriteAllText($path, (New-Json $Manifest))
    return $path
}
function Write-Patch([string]$Directory, [string]$Name, [string]$Text) {
    New-Item -ItemType Directory -Force -Path $Directory | Out-Null
    [IO.File]::WriteAllText((Join-Path $Directory $Name), $Text.Replace("`r`n", "`n"))
}
function Invoke-Git([string]$Directory, [string[]]$Arguments) {
    $out = & git -C $Directory @Arguments
    if ($LASTEXITCODE) { throw "git $($Arguments -join ' ') failed in $Directory" }
    return $out
}
function New-GitRepository([string]$Name, [hashtable]$Files) {
    $dir = Join-Path $work $Name
    New-Item -ItemType Directory -Path $dir | Out-Null
    & git init --quiet -b main $dir
    foreach ($file in $Files.Keys) {
        $path = Join-Path $dir $file
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $path) | Out-Null
        [IO.File]::WriteAllText($path, $Files[$file])
    }
    Invoke-Git $dir @('add', '-A')
    Invoke-Git $dir @('commit', '--quiet', '-m', 'first')
    Invoke-Git $dir @('tag', 'v1')
    return $dir
}
function Get-FileUrl([string]$Path) { 'file:///' + $Path.Replace('\', '/') }
function Get-Head([string]$Dir) { (Invoke-Git $Dir @('rev-parse', 'HEAD')).Trim() }
# A one-file patch adding a line to a.txt, made by git so it applies for real.
function New-LinePatch([string]$Repository, [string]$File, [string]$Line) {
    $path = Join-Path $Repository $File
    $text = [IO.File]::ReadAllText($path)
    [IO.File]::WriteAllText($path, $text + $Line + "`n")
    $diff = @(& git -C $Repository diff --no-color --no-ext-diff) | Where-Object { $_ -notmatch '^index ' }
    Invoke-Git $Repository @('checkout', '--quiet', '--', $File)
    return ($diff -join "`n") + "`n"
}

try {
    Write-Host 'The real manifest and patches'
    $manifestPath = Join-Path $repo 'runner\manifest.json'

    Test-Case 'runner/manifest.json is valid' {
        $manifest = Read-RunnerManifest $manifestPath
        Assert-Equal $manifest.slot.install 'Omega\Omega-RunnerNG' 'install folder'
    }
    Test-Case 'the real plan builds the runner source kept in the checkout, with no patches' {
        $manifest = Read-RunnerManifest $manifestPath
        $plan = Get-RunnerPlan $repo $manifest
        Assert-Equal $plan.Base.directory 'runner/source'
        Assert-Equal $plan.Sets.Count 0 'patch sets;'
        Assert-True (Test-Path -LiteralPath (Join-Path $repo 'runner\source\Cargo.toml')) 'runner/source is missing'
        Assert-True ($plan.Hash -cmatch '^[0-9a-f]{16}$') 'no fingerprint'
    }
    Test-Case 'shader cache notices follow incompatible updates and survive compatible rebuilds' {
        $root = New-TestRoot
        $slotName = 'v063-0123456789abcdef-01234567'
        $slot = Join-Path $root $slotName
        Assert-Equal (Get-ShaderCacheUpdate $root 1) $false 'fresh install'
        New-Item -ItemType Directory -Path $slot | Out-Null
        [IO.File]::WriteAllText((Join-Path $root 'current.txt'), $slotName)
        [IO.File]::WriteAllText((Join-Path $slot 'omega.exe'), '')
        $installed = Join-Path $slot 'installed.json'
        [IO.File]::WriteAllText($installed, '{}')
        Assert-Equal (Get-ShaderCacheUpdate $root 0) $false 'compatible update'
        Assert-Equal (Get-ShaderCacheUpdate $root 1) $true 'first incompatible update'
        [IO.File]::WriteAllText($installed, '{"shaderCacheRevision":1,"shaderCacheUpdate":true}')
        Assert-Equal (Get-ShaderCacheUpdate $root 1) $true 'compatible rebuild preserves pending notice'
        Assert-Equal (Get-ShaderCacheUpdate $root 0) $false 'rollback'
    }
    Test-Case 'numbers sort as numbers, not as text (100 after 99)' {
        $root = New-TestRoot
        foreach ($name in '99-b.patch', '100-c.patch', '007-a.patch') { Write-Patch (Join-Path $root 'runner\patches') $name "x`n" }
        $files = Get-RunnerPatchFiles (Join-Path $root 'runner\patches')
        Assert-Equal (($files | ForEach-Object { $_.Number }) -join ',') '7,99,100'
    }
    Test-Case 'source kept in the checkout is fingerprinted by its content, uncommitted edits included' {
        $dir = New-GitRepository ('kept-' + [guid]::NewGuid().ToString('N')) @{ 'runner/source/a.txt' = "one`n" }
        $m = New-TestManifest @{ patchSets = @() }
        $m.sources[0].directory = 'runner/source'
        $manifest = Read-RunnerManifest (Write-TestManifest $dir $m)
        $before = (Get-RunnerPlan $dir $manifest).Hash
        [IO.File]::WriteAllText((Join-Path $dir 'runner\source\a.txt'), "two`n")
        $plan = Get-RunnerPlan $dir $manifest
        Assert-True ($plan.Hash -cne $before) 'the edit did not change the fingerprint'
        Assert-Equal (Initialize-RunnerSource $plan $dir $null) (Join-Path $dir 'runner/source')
        Assert-Equal @(Invoke-Git $dir @('diff', '--cached', '--name-only')).Count 0 'something was staged;'
    }
    Test-Case 'the packer and the updater find the same slot names as the builder' {
        $pack = Get-Content -LiteralPath (Join-Path $repo 'scripts\Pack-OmegaRelease.ps1') -Raw
        Assert-True ($pack -match 'Test-RunnerSlotName') 'the packer does not take the slot names from the builder'
        Assert-True ($pack -match 'RunnerBuild\.ps1') 'the packer does not use the manifest'
    }

    Write-Host 'Manifest rules'
    Test-Case 'two bases are refused' {
        $root = New-TestRoot
        $m = New-TestManifest @{ sources = @(
                [ordered]@{ id = 'base'; kind = 'base'; enabled = $true; repository = 'https://x.invalid/a'; ref = 'v1'; commit = ('a' * 40) },
                [ordered]@{ id = 'other'; kind = 'base'; enabled = $true; repository = 'https://x.invalid/b'; ref = 'v1'; commit = ('b' * 40) }) }
        Assert-Throws { Read-RunnerManifest (Write-TestManifest $root $m) } 'exactly one enabled base'
    }
    Test-Case 'an enabled source needs a 40-character commit' {
        $root = New-TestRoot
        $m = New-TestManifest @{ sources = @([ordered]@{ id = 'base'; kind = 'base'; enabled = $true; repository = 'https://x.invalid/a'; ref = 'v1'; commit = 'abc123' }) }
        Assert-Throws { Read-RunnerManifest (Write-TestManifest $root $m) } '40-character commit'
    }
    Test-Case 'paths that climb out or name a drive are refused' {
        $root = New-TestRoot
        $m = New-TestManifest @{ patchSets = @([ordered]@{ id = 'main'; source = 'base'; enabled = $true; directory = '..\elsewhere' }) }
        Assert-Throws { Read-RunnerManifest (Write-TestManifest $root $m) } 'directory must be relative'
        $m = New-TestManifest @{ build = [ordered]@{ directory = 'C:\temp'; legacyDirectories = @() } }
        Assert-Throws { Read-RunnerManifest (Write-TestManifest $root $m) } 'build.directory'
    }
    Test-Case 'a patch set naming an unknown source is refused' {
        $root = New-TestRoot
        $m = New-TestManifest @{ patchSets = @([ordered]@{ id = 'main'; source = 'nope'; enabled = $true; directory = 'runner/patches' }) }
        Assert-Throws { Read-RunnerManifest (Write-TestManifest $root $m) } 'unknown source'
    }
    Test-Case 'a duplicate patch number or a badly named patch is refused' {
        $root = New-TestRoot
        Write-Patch (Join-Path $root 'runner\patches') '001-a.patch' "x`n"
        Write-Patch (Join-Path $root 'runner\patches') '1-b.patch' "x`n"
        Assert-Throws { Get-RunnerPatchFiles (Join-Path $root 'runner\patches') } 'used twice'
        Remove-Item (Join-Path $root 'runner\patches\1-b.patch')
        Write-Patch (Join-Path $root 'runner\patches') 'Fix-Things.patch' "x`n"
        Assert-Throws { Get-RunnerPatchFiles (Join-Path $root 'runner\patches') } 'NNN-lower-case-words'
    }

    Write-Host 'Turning sets and sources on and off'
    Test-Case 'a disabled set adds nothing and does not change the fingerprint' {
        $root = New-TestRoot
        Write-Patch (Join-Path $root 'runner\patches') '001-a.patch' "x`n"
        Write-Patch (Join-Path $root 'runner\extra') '001-b.patch' "y`n"
        $m = New-TestManifest @{ patchSets = @(
                [ordered]@{ id = 'main'; source = 'base'; enabled = $true; directory = 'runner/patches' },
                [ordered]@{ id = 'extra'; source = 'base'; enabled = $false; directory = 'runner/extra' }) }
        $path = Write-TestManifest $root $m
        $off = Get-RunnerPlan $root (Read-RunnerManifest $path)
        Assert-Equal $off.Sets.Count 1
        $on = Get-RunnerPlan $root (Read-RunnerManifest $path) @('extra')
        Assert-Equal $on.Sets.Count 2
        Assert-True ($on.Hash -cne $off.Hash) 'turning a set on did not change the fingerprint'
        $again = Get-RunnerPlan $root (Read-RunnerManifest $path) @('extra') @('extra')
        Assert-Equal $again.Hash $off.Hash 'disable wins over enable on the same command line;'
    }
    Test-Case 'runner/local.json turns a set on for this machine only' {
        $root = New-TestRoot
        Write-Patch (Join-Path $root 'runner\patches') '001-a.patch' "x`n"
        Write-Patch (Join-Path $root 'runner\extra') '001-b.patch' "y`n"
        $m = New-TestManifest @{ patchSets = @(
                [ordered]@{ id = 'main'; source = 'base'; enabled = $true; directory = 'runner/patches' },
                [ordered]@{ id = 'extra'; source = 'base'; enabled = $false; directory = 'runner/extra' }) }
        $path = Write-TestManifest $root $m
        [IO.File]::WriteAllText((Join-Path $root 'runner\local.json'), '{ "enable": ["extra"], "disable": ["main"] }')
        $plan = Get-RunnerPlan $root (Read-RunnerManifest $path)
        Assert-Equal (($plan.Sets | ForEach-Object { $_.Id }) -join ',') 'extra'
        Assert-Throws { Get-RunnerPlan $root (Read-RunnerManifest $path) @('missing') } 'is not a source or patch set'
    }
    Test-Case 'a local source tree may bring its own manifest' {
        $root = New-TestRoot
        $tree = Join-Path $root 'tree'
        New-Item -ItemType Directory -Force -Path $tree | Out-Null
        $shared = Join-Path $root 'runner\manifest.json'
        Assert-Equal (Get-RunnerManifestPath $root '') $shared
        Assert-Equal (Get-RunnerManifestPath $root $tree) $shared
        [IO.File]::WriteAllText((Join-Path $tree 'omega-manifest.json'), '{}')
        Assert-Equal (Get-RunnerManifestPath $root $tree) (Join-Path $tree 'omega-manifest.json')
    }
    Test-Case 'a patch set whose source is off is refused' {
        $root = New-TestRoot
        Write-Patch (Join-Path $root 'runner\patches') '001-a.patch' "x`n"
        Write-Patch (Join-Path $root 'runner\extra') '001-b.patch' "y`n"
        $m = New-TestManifest @{
            sources = @(
                [ordered]@{ id = 'base'; kind = 'base'; enabled = $true; repository = 'https://x.invalid/a'; ref = 'v1'; commit = ('a' * 40) },
                [ordered]@{ id = 'feature'; kind = 'overlay'; enabled = $false; repository = 'https://x.invalid/f'; ref = 'v1'; commit = ('b' * 40) })
            patchSets = @(
                [ordered]@{ id = 'main'; source = 'base'; enabled = $true; directory = 'runner/patches' },
                [ordered]@{ id = 'extra'; source = 'feature'; enabled = $true; directory = 'runner/extra' }) }
        $path = Write-TestManifest $root $m
        Assert-Throws { Get-RunnerPlan $root (Read-RunnerManifest $path) } 'its source ''feature'' is off'
    }

    Write-Host 'The patched source tree'
    $baseRepo = New-GitRepository 'upstream-base' @{ 'a.txt' = "one`n"; 'crates/lib/b.txt' = "bee`n" }
    $baseCommit = Get-Head $baseRepo
    $baseUrl = Get-FileUrl $baseRepo

    Test-Case 'patches apply in order onto the pinned commit, and a rerun changes nothing' {
        $root = New-TestRoot
        Write-Patch (Join-Path $root 'runner\patches') '001-two.patch' (New-LinePatch $baseRepo 'a.txt' 'two')
        # The second patch edits the line the first one added.
        Write-Patch (Join-Path $root 'runner\patches') '002-three.patch' @"
diff --git a/a.txt b/a.txt
--- a/a.txt
+++ b/a.txt
@@ -1,2 +1,3 @@
 one
 two
+three
"@
        $m = New-TestManifest @{ sources = @([ordered]@{ id = 'base'; kind = 'base'; enabled = $true; repository = $baseUrl; ref = 'v1'; commit = $baseCommit }) }
        $manifest = Read-RunnerManifest (Write-TestManifest $root $m)
        $plan = Get-RunnerPlan $root $manifest
        $build = Join-Path $root 'target\runner'
        New-Item -ItemType Directory -Path $build | Out-Null
        $source = Initialize-RunnerSource $plan $build $baseRepo
        Assert-Equal ([IO.File]::ReadAllText((Join-Path $source 'a.txt'))) "one`ntwo`nthree`n" 'patched file;'
        $stamp = (Get-Item (Join-Path $source 'a.txt')).LastWriteTimeUtc
        Start-Sleep -Milliseconds 1100
        $again = Initialize-RunnerSource $plan $build $baseRepo
        Assert-Equal $again $source 'same source folder;'
        Assert-Equal (Get-Item (Join-Path $again 'a.txt')).LastWriteTimeUtc $stamp 'the second run rewrote a patched file;'
    }
    Test-Case 'a patch that does not apply stops the build' {
        $root = New-TestRoot
        Write-Patch (Join-Path $root 'runner\patches') '001-bad.patch' @"
diff --git a/a.txt b/a.txt
--- a/a.txt
+++ b/a.txt
@@ -1 +1,2 @@
 not the first line
+extra
"@
        $m = New-TestManifest @{ sources = @([ordered]@{ id = 'base'; kind = 'base'; enabled = $true; repository = $baseUrl; ref = 'v1'; commit = $baseCommit }) }
        $plan = Get-RunnerPlan $root (Read-RunnerManifest (Write-TestManifest $root $m))
        $build = Join-Path $root 'target\runner'
        New-Item -ItemType Directory -Path $build | Out-Null
        Assert-Throws { Initialize-RunnerSource $plan $build $baseRepo } 'git exited|patch'
    }
    Test-Case 'a feature from another repository: copied files and cherry-picked commits become one more patch' {
        $feature = New-GitRepository 'upstream-feature' @{ 'add/new.txt' = "feature file`n"; 'f.txt' = "f`n" }
        [IO.File]::WriteAllText((Join-Path $feature 'f.txt'), "f`nmore`n")
        Invoke-Git $feature @('commit', '--quiet', '-am', 'second')
        $pick = Get-Head $feature
        # The picked commit edits f.txt, which the base does not have: give the base a copy first.
        $root = New-TestRoot
        Write-Patch (Join-Path $root 'runner\patches') '001-f.patch' @"
diff --git a/f.txt b/f.txt
new file mode 100644
--- /dev/null
+++ b/f.txt
@@ -0,0 +1 @@
+f
"@
        $m = New-TestManifest @{
            sources = @(
                [ordered]@{ id = 'base'; kind = 'base'; enabled = $true; repository = $baseUrl; ref = 'v1'; commit = $baseCommit },
                [ordered]@{ id = 'feature'; kind = 'overlay'; enabled = $true; repository = (Get-FileUrl $feature); ref = 'v1'; commit = (Get-Head $feature)
                    copy = @([ordered]@{ from = 'add/new.txt'; to = 'crates/feature/new.txt' }) })
            patchSets = @([ordered]@{ id = 'main'; source = 'base'; enabled = $true; directory = 'runner/patches' }) }
        $manifest = Read-RunnerManifest (Write-TestManifest $root $m)
        $plan = Get-RunnerPlan $root $manifest
        $plain = Get-RunnerPlan $root $manifest $null @('feature')
        Assert-True ($plan.Hash -cne $plain.Hash) 'the overlay did not change the fingerprint'
        $build = Join-Path $root 'target\runner'
        New-Item -ItemType Directory -Path $build | Out-Null
        # Fetching the feature happens from its pinned clone; give it ahead of time.
        $featureClone = Join-Path $build 'upstream-feature'
        Invoke-Git $work @('clone', '--quiet', $feature, $featureClone)
        $source = Initialize-RunnerSource $plan $build $baseRepo
        Assert-Equal ([IO.File]::ReadAllText((Join-Path $source 'crates\feature\new.txt'))) "feature file`n" 'copied file;'
        Assert-Equal ([IO.File]::ReadAllText((Join-Path $source 'f.txt'))) "f`n" 'main patches still apply;'
    }
    Test-Case 'cherry-picking a commit of another repository carries its change' {
        $feature = New-GitRepository 'upstream-feature2' @{ 'g.txt' = "g`n" }
        [IO.File]::WriteAllText((Join-Path $feature 'g.txt'), "g`nchanged`n")
        Invoke-Git $feature @('commit', '--quiet', '-am', 'second')
        $pick = Get-Head $feature
        # A base that has g.txt as the feature's first commit had it.
        $base2 = New-GitRepository 'upstream-base2' @{ 'g.txt' = "g`n" }
        $root = New-TestRoot
        Write-Patch (Join-Path $root 'runner\patches') '001-none.patch' "diff --git a/g.txt b/g.txt`n--- a/g.txt`n+++ b/g.txt`n@@ -1,2 +1,3 @@`n g`n changed`n+tail`n"
        $m = New-TestManifest @{
            sources = @(
                [ordered]@{ id = 'base'; kind = 'base'; enabled = $true; repository = (Get-FileUrl $base2); ref = 'v1'; commit = (Get-Head $base2) },
                [ordered]@{ id = 'feature'; kind = 'overlay'; enabled = $true; repository = (Get-FileUrl $feature); ref = 'v1'; commit = $pick; cherryPick = @($pick) })
            patchSets = @([ordered]@{ id = 'main'; source = 'base'; enabled = $true; directory = 'runner/patches' }) }
        $plan = Get-RunnerPlan $root (Read-RunnerManifest (Write-TestManifest $root $m))
        $build = Join-Path $root 'target\runner'
        New-Item -ItemType Directory -Path $build | Out-Null
        Invoke-Git $work @('clone', '--quiet', $feature, (Join-Path $build 'upstream-feature'))
        $source = Initialize-RunnerSource $plan $build $base2
        Assert-Equal ([IO.File]::ReadAllText((Join-Path $source 'g.txt'))) "g`nchanged`ntail`n" 'cherry-picked change then patch;'
    }

    Write-Host 'Build folder, slots and old installs'
    Test-Case 'an older build folder is renamed once with its contents' {
        $root = New-TestRoot
        $m = New-TestManifest
        $manifest = Read-RunnerManifest (Write-TestManifest $root $m)
        $old = Join-Path $root 'target\old-runner'
        New-Item -ItemType Directory -Path (Join-Path $old 'cargo') | Out-Null
        [IO.File]::WriteAllText((Join-Path $old 'cargo\cache.bin'), 'cache')
        $dir = Resolve-RunnerBuildDirectory $root $manifest
        Assert-Equal $dir (Join-Path $root 'target/runner') 'new folder;'
        Assert-True (Test-Path (Join-Path $dir 'cargo\cache.bin')) 'the build cache did not come along'
        Assert-True (-not (Test-Path $old)) 'the old folder is still there'
        Assert-Equal (Resolve-RunnerBuildDirectory $root $manifest) $dir 'second call;'
    }
    Test-Case 'an older build folder that is still in use is used where it is' {
        $root = New-TestRoot
        $manifest = Read-RunnerManifest (Write-TestManifest $root (New-TestManifest))
        $old = Join-Path $root 'target\old-runner'
        New-Item -ItemType Directory -Path $old | Out-Null
        $held = [IO.File]::Open((Join-Path $old 'busy.lock'), 'Create', 'ReadWrite', 'None')
        try { $dir = Resolve-RunnerBuildDirectory $root $manifest 3>$null } finally { $held.Dispose() }
        Assert-Equal $dir $old 'in-place folder;'
        Assert-True (Test-Path (Join-Path $old 'busy.lock')) 'the held file is gone'
    }
    Test-Case 'an installed slot counts as current only while every file matches' {
        $slot = Join-Path $work 'slot'
        New-Item -ItemType Directory -Path $slot | Out-Null
        foreach ($name in 'omega.exe', 'graphics.tsv', 'SDL3.dll') { [IO.File]::WriteAllText((Join-Path $slot $name), $name) }
        $files = foreach ($name in 'omega.exe', 'graphics.tsv', 'SDL3.dll') { @{ name = $name; hash = (Get-FileHash (Join-Path $slot $name)).Hash } }
        [IO.File]::WriteAllText((Join-Path $slot 'installed.json'), (New-Json @{ signature = 'sig'; files = @($files) }))
        $required = @('omega.exe', 'graphics.tsv', 'SDL3.dll')
        Assert-True (Test-RunnerSlot $slot 'sig' $required) 'a good slot was refused'
        Assert-True (-not (Test-RunnerSlot $slot 'other' $required)) 'a different signature was accepted'
        [IO.File]::WriteAllText((Join-Path $slot 'SDL3.dll'), 'changed')
        Assert-True (-not (Test-RunnerSlot $slot 'sig' $required)) 'a changed file was accepted'
    }
    Test-Case 'a file compiled earlier is used only when it is whole and made from the same source' {
        $folder = Join-Path $work 'prebuilt'
        $built = Join-Path $work 'half.dll'
        [IO.File]::WriteAllText($built, 'compiled')
        Assert-True ($null -eq (Get-RunnerPrebuilt $folder 'half.dll' 'a')) 'a missing file was used'
        Save-RunnerPrebuilt $folder $built 'a'
        $kept = Join-Path $folder 'half.dll'
        Assert-Equal (Get-RunnerPrebuilt $folder 'half.dll' 'a') $kept
        Assert-True ($null -eq (Get-RunnerPrebuilt $folder 'half.dll' 'b' 3>$null)) 'a file from other source was used'
        [IO.File]::WriteAllText($kept, 'damaged')
        Assert-True ($null -eq (Get-RunnerPrebuilt $folder 'half.dll' 'a' 3>$null)) 'a damaged file was used'
    }
    Test-Case 'a build is named after its commit, with a number when the name is taken' {
        $root = Join-Path $work 'slot-names'
        New-Item -ItemType Directory -Path $root | Out-Null
        $first = New-RunnerSlotName $root '1234' 'abc1234'
        Assert-Equal $first 'Omega-RunnerNG-V1234+abc1234' 'first build;'
        New-Item -ItemType Directory -Path (Join-Path $root $first) | Out-Null
        Assert-Equal (New-RunnerSlotName $root '1234' 'abc1234') 'Omega-RunnerNG-V1234+abc1234-2' 'second build;'
        foreach ($name in $first, "$first-2", 'Omega-RunnerNG-V3.1.0', 'v063-0123456789abcdef-01234567') {
            Assert-True (Test-RunnerSlotName $name) "$name was refused"
        }
        foreach ($name in '..\evil', 'Omega-RunnerNG', 'Omega-RunnerNG-V3.1.0\x', 'Omega-RunnerNG-Vabc') {
            Assert-True (-not (Test-RunnerSlotName $name)) "$name was accepted"
        }
    }
    Test-Case 'the selected slot is found in the install folder or an older one' {
        $new = Join-Path $work 'slots-new'; $old = Join-Path $work 'slots-old'
        $name = 'v063-0123456789abcdef-01234567'
        New-Item -ItemType Directory -Path $new, (Join-Path $old $name) | Out-Null
        [IO.File]::WriteAllText((Join-Path $old 'current.txt'), $name)
        Assert-Equal (Find-RunnerSlot @($new, $old)) (Join-Path $old $name) 'older install;'
        [IO.File]::WriteAllText((Join-Path $old 'current.txt'), '..\evil')
        Assert-True ($null -eq (Find-RunnerSlot @($new, $old))) 'a path that is not a slot name was used'
    }
    Test-Case 'Build-OmegaVodka.ps1, the path an older launcher runs after updating, reaches the new builder' {
        $stub = Join-Path $work 'shim'
        New-Item -ItemType Directory -Path $stub | Out-Null
        Copy-Item (Join-Path $repo 'scripts\Build-OmegaVodka.ps1') $stub
        [IO.File]::WriteAllText((Join-Path $stub 'Build-OmegaRunnerNG.ps1'),
            "param([switch]`$IfChanged, [int]`$Jobs = 4, [string]`$Upstream)`n[IO.File]::WriteAllText((Join-Path `$PSScriptRoot 'got.txt'), ""`$IfChanged `$Jobs"")`n")
        & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $stub 'Build-OmegaVodka.ps1') -IfChanged -Jobs 6
        Assert-Equal ([IO.File]::ReadAllText((Join-Path $stub 'got.txt')).Trim()) 'True 6' 'forwarded arguments;'
    }
    Test-Case 'the mod installers still take -VodkaPreview from an older launcher' {
        foreach ($name in 'Install-Kerosene.ps1', 'Install-KeroseneMulti.ps1') {
            $tokens = $null; $errors = $null
            $ast = [Management.Automation.Language.Parser]::ParseFile((Join-Path $repo "scripts\$name"), [ref]$tokens, [ref]$errors)
            Assert-True ($errors.Count -eq 0) "$name does not parse"
            $param = $ast.ParamBlock.Parameters | Where-Object { $_.Name.VariablePath.UserPath -eq 'PreviewRunner' }
            Assert-True ($null -ne $param) "$name has no -PreviewRunner"
            $aliases = foreach ($attribute in $param.Attributes) { if ($attribute.TypeName.Name -eq 'Alias') { $attribute.PositionalArguments.Value } }
            Assert-True ($aliases -contains 'VodkaPreview') "$name no longer accepts -VodkaPreview"
        }
    }
    Test-Case 'Build-Omega.ps1 still accepts -VodkaPreview' {
        $tokens = $null; $errors = $null
        $ast = [Management.Automation.Language.Parser]::ParseFile((Join-Path $repo 'Build-Omega.ps1'), [ref]$tokens, [ref]$errors)
        $param = $ast.ParamBlock.Parameters | Where-Object { $_.Name.VariablePath.UserPath -eq 'PreviewRunner' }
        $aliases = foreach ($attribute in $param.Attributes) { if ($attribute.TypeName.Name -eq 'Alias') { $attribute.PositionalArguments.Value } }
        Assert-True ($aliases -contains 'VodkaPreview') 'no -VodkaPreview alias'
    }

    Write-Host 'Settings and folders saved under the old names'
    $legacy = Add-Type -Path (Join-Path $repo 'tools\omega-launcher\LegacyNames.cs') -PassThru | Where-Object { $_.Name -eq 'LegacyNames' }
    $flags = [Reflection.BindingFlags]'NonPublic,Static'
    function Get-CallArguments { $list = New-Object 'object[]' $args.Count; for ($i = 0; $i -lt $args.Count; $i++) { $list[$i] = $args[$i].PSObject.BaseObject }; return ,$list }
    Test-Case 'old setting keys are renamed in place, values kept' {
        $lines = New-Object 'System.Collections.Generic.List[string]'
        $lines.AddRange([string[]]@('# header', 'DARNER_VODKA_MNK=0', 'DARNER_PANEL=1', 'DARNER_ENV_VODKA_SCOPED_BARRIERS=0'))
        $changed = $legacy.GetMethod('RenameSettingLines', $flags).Invoke($null, (Get-CallArguments $lines 'DARNER_'))
        Assert-True $changed 'nothing was renamed'
        Assert-Equal ($lines -join '|') '# header|DARNER_MOUSE_KEYBOARD=0|DARNER_PANEL=1|DARNER_ENV_OMEGA_SCOPED_BARRIERS=0'
    }
    Test-Case 'a key already saved under the new name wins and the old line goes' {
        $lines = New-Object 'System.Collections.Generic.List[string]'
        $lines.AddRange([string[]]@('DARNER_VODKA_MNK=0', 'DARNER_MOUSE_KEYBOARD=1'))
        [void]$legacy.GetMethod('RenameSettingLines', $flags).Invoke($null, (Get-CallArguments $lines 'DARNER_'))
        Assert-Equal ($lines -join '|') 'DARNER_MOUSE_KEYBOARD=1'
    }
    Test-Case 'a file with no old keys is left alone' {
        $lines = New-Object 'System.Collections.Generic.List[string]'
        $lines.AddRange([string[]]@('DARNER_PANEL=1', '# DARNER_VODKA_MNK=0'))
        $changed = $legacy.GetMethod('RenameSettingLines', $flags).Invoke($null, (Get-CallArguments $lines 'DARNER_'))
        Assert-True (-not $changed) 'a comment or an unrelated line was rewritten'
    }
    Test-Case 'every old key has a current name that carries no upstream name' {
        $pairs = $legacy.GetField('SettingKeys', $flags).GetValue($null)
        Assert-True ($pairs.Count -ge 3) 'the key list is missing'
        foreach ($pair in $pairs) { Assert-True ($pair.Value -cnotmatch 'VODKA') "$($pair.Value) still names the upstream" }
    }
    Test-Case 'a cache saved under the old folder name is renamed, or used in place when held open' {
        $chosen = Join-Path $work 'cache-choice'
        $old = Join-Path $chosen 'omega-vodka-cache'
        New-Item -ItemType Directory -Path $old | Out-Null
        [IO.File]::WriteAllText((Join-Path $old 'shader.bin'), 'hours of work')
        $method = $legacy.GetMethod('CacheDirectory', $flags)
        $held = [IO.File]::Open((Join-Path $old 'shader.bin'), 'Open', 'Read', 'None')
        try { $inPlace = $method.Invoke($null, (Get-CallArguments ([string]$chosen))) } finally { $held.Dispose() }
        Assert-Equal $inPlace $old 'folder held open;'
        $moved = $method.Invoke($null, (Get-CallArguments ([string]$chosen)))
        Assert-Equal $moved (Join-Path $chosen 'omega-runner-cache') 'renamed folder;'
        Assert-Equal ([IO.File]::ReadAllText((Join-Path $moved 'shader.bin'))) 'hours of work' 'cache contents;'
        Assert-Equal ($method.Invoke($null, (Get-CallArguments ([string]$chosen)))) $moved 'second call;'
    }

    Write-Host 'No upstream name where it does not belong'
    Test-Case 'file names, script names and patch names carry no upstream name' {
        $names = @(& git -C $repo ls-files) + @(& git -C $repo ls-files --others --exclude-standard)
        $bad = @($names | Where-Object { $_ -match '(?i)vodka' -and $_ -ne 'scripts/Build-OmegaVodka.ps1' -and $_ -notlike 'runner/source/*' })
        Assert-True ($bad.Count -eq 0) ("names: " + ($bad -join ', '))
    }
    Test-Case 'text files name the upstream only where listed (credits, old-name fallbacks)' {
        $allowed = @(
            'README.md',                                  # credits
            'HANDOFF.md',                                 # credits the upstream and links to it
            'runner/manifest.json',                       # repository, credit, the upstream build variable, old folders
            'runner/patches/*',                           # diffs against the upstream's own code
            'runner/source/*',                            # the upstream's own code, edited in place
            'runner/native-input/*',                      # the native keys' fork, built on the upstream's code
            '.gitattributes', 'xtask/src/policy.rs',      # name runner/source's files
            'scripts/Build-OmegaVodka.ps1',               # the path an older launcher runs
            'scripts/Get-OmegaRunnerRuntimes.ps1',        # GPL attribution header
            'scripts/Install-*.ps1',                      # -VodkaPreview alias and old process names
            'scripts/Pack-OmegaRelease.ps1',              # old process names
            'scripts/Move-OmegaMods.ps1',                 # old process names
            'scripts/TrueKeys-Demo.ps1',                  # old process names and the external installer flag
            'docs/runner-build.md',                       # the table of old names that still work
            'scripts/tests/Test-RunnerBuild.ps1',         # this list
            'scripts/lib/RunnerBuild.ps1',                # old process names
            'scripts/Build-OmegaRunnerNG.ps1',            # old process names
            'Build-Omega.ps1',                            # -VodkaPreview alias
            'tools/omega-launcher/LegacyNames.cs',        # the old names themselves
            'tools/omega-launcher-tests/Program.cs',      # checks of the old names
            'tools/omega-launcher/Updater.cs',            # the old launcher copy's name, in the update script
            'tools/omega-launcher/build.ps1'              # the same name, for old shortcuts
        )
        $hits = foreach ($file in (& git -C $repo ls-files)) {
            if ($file -match '\.(png|ico|jpg|zip|lnk|bin|dll|exe)$' -or $file -like 'saves/*') { continue }
            $path = Join-Path $repo $file
            if (!(Test-Path -LiteralPath $path -PathType Leaf)) { continue }
            # Links to the upstream's own pages are credits, not names.
            $text = [regex]::Replace([IO.File]::ReadAllText($path), 'https?://\S+', '')
            if ($text -match '(?i)vodka') {
                $ok = $false
                foreach ($pattern in $allowed) { if ($file -like $pattern) { $ok = $true } }
                if (!$ok) { $file }
            }
        }
        Assert-True (!$hits) ("unexpected mentions in: " + (@($hits) -join ', '))
    }
} finally {
    Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host ''
if ($script:failures.Count) {
    Write-Host "$($script:failures.Count) of $($script:count) failed:" -ForegroundColor Red
    $script:failures | ForEach-Object { Write-Host "  $_" -ForegroundColor Red }
    exit 1
}
Write-Host "All $($script:count) runner build tests passed."
