# Functions behind scripts/Build-OmegaRunnerNG.ps1. They read runner/manifest.json, work out which
# sources and patch sets are on, and prepare the patched source tree. Nothing here compiles or
# installs anything, so the tests (scripts/tests/Test-RunnerBuild.ps1) run all of it offline.
# Written for Windows PowerShell 5.1 as well as PowerShell 7.

function Invoke-Checked([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program exited with code $LASTEXITCODE." }
}

# A path from the manifest: relative, no drive, no "..".
function Test-SafeRelativePath([string]$Path) {
    if (!$Path) { return $false }
    if ([IO.Path]::IsPathRooted($Path) -or $Path -match '[:]') { return $false }
    foreach ($part in ($Path -split '[\\/]')) { if ($part -eq '..') { return $false } }
    return $true
}

function Read-RunnerManifest([string]$Path) {
    $manifest = Get-Content -LiteralPath $Path -Raw | ConvertFrom-Json
    $problems = New-Object System.Collections.Generic.List[string]
    $revision = $manifest.shaderCacheRevision
    if ($null -ne $revision -and (($revision -isnot [long] -and $revision -isnot [int]) -or $revision -lt 0 -or $revision -gt [int]::MaxValue)) {
        $problems.Add('shaderCacheRevision must be a nonnegative integer')
    }
    if ($manifest.schema -ne 1) { $problems.Add("schema must be 1, not '$($manifest.schema)'") }
    if (!(Test-SafeRelativePath $manifest.slot.install)) { $problems.Add('slot.install must be a relative folder') }
    if (!(Test-SafeRelativePath $manifest.build.directory)) { $problems.Add('build.directory must be a relative folder') }
    foreach ($legacy in @($manifest.build.legacyDirectories)) {
        if ($legacy -and !(Test-SafeRelativePath $legacy)) { $problems.Add("legacy build directory '$legacy' must be relative") }
    }
    foreach ($legacy in @($manifest.slot.legacyRuntimeRoots)) {
        if ($legacy -and !(Test-SafeRelativePath $legacy)) { $problems.Add("legacy runtime root '$legacy' must be relative") }
    }
    $sourceIds = @{}
    $bases = 0
    foreach ($source in @($manifest.sources)) {
        if ($source.id -cnotmatch '^[a-z0-9][a-z0-9-]*$') { $problems.Add("source id '$($source.id)' must be lower-case letters, digits and dashes"); continue }
        if ($sourceIds.ContainsKey($source.id)) { $problems.Add("source '$($source.id)' appears twice") }
        $sourceIds[$source.id] = $source
        if ($source.kind -cnotin 'base', 'overlay') { $problems.Add("source '$($source.id)' has kind '$($source.kind)', not base or overlay") }
        if ($source.kind -ceq 'base' -and $source.enabled) { $bases++ }
        if ($source.enabled) {
            if ($source.repository -cnotmatch '^(https://|file:///)') { $problems.Add("source '$($source.id)' needs an https repository") }
            if ($source.commit -cnotmatch '^[0-9a-f]{40}$') { $problems.Add("source '$($source.id)' needs a 40-character commit") }
            if (!$source.ref) { $problems.Add("source '$($source.id)' needs a ref (a tag or branch that contains the commit)") }
        }
        if ($source.directory -and ($source.kind -cne 'base' -or !(Test-SafeRelativePath $source.directory))) {
            $problems.Add("source '$($source.id)': directory is a relative folder of the checkout, for the base only")
        }
        if ($source.cache -and !(Test-SafeRelativePath $source.cache)) { $problems.Add("source '$($source.id)' cache folder must be relative") }
        foreach ($copy in @($source.copy)) {
            if ($copy -and (!(Test-SafeRelativePath $copy.from) -or !(Test-SafeRelativePath $copy.to))) {
                $problems.Add("source '$($source.id)' copy entries need relative paths")
            }
        }
    }
    if ($bases -ne 1) { $problems.Add("exactly one enabled base source is required, found $bases") }
    $setIds = @{}
    foreach ($set in @($manifest.patchSets)) {
        if ($set.id -cnotmatch '^[a-z0-9][a-z0-9-]*$') { $problems.Add("patch set id '$($set.id)' must be lower-case letters, digits and dashes"); continue }
        if ($setIds.ContainsKey($set.id)) { $problems.Add("patch set '$($set.id)' appears twice") }
        $setIds[$set.id] = $true
        if (!$sourceIds.ContainsKey($set.source)) { $problems.Add("patch set '$($set.id)' names an unknown source '$($set.source)'") }
        if (!(Test-SafeRelativePath $set.directory)) { $problems.Add("patch set '$($set.id)' directory must be relative") }
    }
    foreach ($step in @($manifest.generate)) {
        if (!(Test-SafeRelativePath $step.script)) { $problems.Add("generate step '$($step.id)' script must be relative") }
    }
    if ($problems.Count) { throw ("runner/manifest.json is not valid:`n  " + ($problems -join "`n  ")) }
    return $manifest
}

# An installed build's folder: Omega-RunnerNG-V<commit count>+<commit> (Nightly and builds made
# here) or Omega-RunnerNG-V<release> (Stable), with -2, -3... when that name is taken. Installs
# from before these names are v063-<hash>-<id>.
$RunnerSlotPattern = '\A(?:v063-[a-f0-9]{16}-[a-f0-9]{8}|Omega-RunnerNG-V(?:[0-9]{1,8}\+[a-f0-9]{7,12}|[0-9]{1,4}(?:\.[0-9]{1,4}){2})(?:-[0-9]{1,4})?)\z'

function Test-RunnerSlotName([string]$Name) { return $Name -cmatch $RunnerSlotPattern }

# A folder name for a new build of this commit that nothing in $Root has yet.
function New-RunnerSlotName([string]$Root, [string]$Number, [string]$Commit) {
    $name = "Omega-RunnerNG-V$Number+$Commit"
    $free = $name
    for ($i = 2; Test-Path -LiteralPath (Join-Path $Root $free); $i++) { $free = "$name-$i" }
    return $free
}

# The commit count and short commit of the checkout. 0 and the build hash without Git.
function Get-RunnerCommit([string]$Project, [string]$Hash) {
    $number = $null; $commit = $null
    if (Test-Path -LiteralPath (Join-Path $Project '.git')) {
        $number = git -C $Project rev-list --count HEAD
        $commit = git -C $Project rev-parse --short=7 HEAD
    }
    if (!$number -or !$commit) { $number = '0'; $commit = $Hash.Substring(0, 7) }
    return @{ Number = "$number"; Commit = "$commit" }
}

function Get-ShaderCacheUpdate([string]$Root, [int]$Revision) {
    $selection = Join-Path $Root 'current.txt'
    if (!(Test-Path -LiteralPath $selection -PathType Leaf)) { return $false }
    $current = [IO.File]::ReadAllText($selection).Trim()
    if (!(Test-RunnerSlotName $current)) { return $false }
    $slot = Join-Path $Root $current
    if (!(Test-Path -LiteralPath (Join-Path $slot 'omega.exe') -PathType Leaf)) { return $false }
    $installed = Join-Path $slot 'installed.json'
    $previous = if (Test-Path -LiteralPath $installed -PathType Leaf) {
        Get-Content -LiteralPath $installed -Raw | ConvertFrom-Json -ErrorAction SilentlyContinue
    }
    $previousRevision = 0
    if ($previous -and $null -ne $previous.shaderCacheRevision -and
        ![int]::TryParse([string]$previous.shaderCacheRevision, [ref]$previousRevision)) { return $false }
    return ($Revision -gt $previousRevision -or ($Revision -eq $previousRevision -and $previous.shaderCacheUpdate -eq $true))
}

# runner/local.json (git-ignored) turns sets and sources on or off on this machine only:
# { "enable": ["id"], "disable": ["id"] }. -Enable and -Disable on the builder do the same once.
function Get-RunnerOverrides([string]$Root, [string[]]$TurnOn, [string[]]$TurnOff) {
    $on = New-Object System.Collections.Generic.List[string]
    $off = New-Object System.Collections.Generic.List[string]
    $local = Join-Path $Root 'runner\local.json'
    if (Test-Path -LiteralPath $local -PathType Leaf) {
        $file = Get-Content -LiteralPath $local -Raw | ConvertFrom-Json
        foreach ($id in @($file.enable)) { if ($id) { $on.Add([string]$id) } }
        foreach ($id in @($file.disable)) { if ($id) { $off.Add([string]$id) } }
    }
    foreach ($id in @($TurnOn)) { if ($id) { $on.Add($id); [void]$off.Remove($id) } }
    foreach ($id in @($TurnOff)) { if ($id) { $off.Add($id); [void]$on.Remove($id) } }
    return @{ Enable = $on.ToArray(); Disable = $off.ToArray() }
}

# "042-name.patch": the number orders a set, the rest names it.
function Get-RunnerPatchFiles([string]$Directory) {
    $files = @(Get-ChildItem -LiteralPath $Directory -Filter '*.patch' -File -ErrorAction Stop)
    $seen = @{}
    $list = foreach ($file in $files) {
        if ($file.Name -cnotmatch '^(\d+)-[a-z0-9][a-z0-9-]*\.patch$') {
            throw "$($file.FullName): patch names are NNN-lower-case-words.patch"
        }
        $number = [int]$Matches[1]
        if ($seen.ContainsKey($number)) { throw "Patch number $number is used twice in ${Directory}: $($seen[$number]) and $($file.Name)" }
        $seen[$number] = $file.Name
        [pscustomobject]@{ Number = $number; Name = $file.Name; Path = $file.FullName; Hash = (Get-FileHash -LiteralPath $file.FullName).Hash }
    }
    return @($list | Sort-Object Number)
}

# Which sources and patch sets are on, their patches in order, and the build's fingerprint.
# For a single base source and one patch set the fingerprint is what the earlier builder computed
# (the commit followed by every patch's hash), so a build that is already installed still counts
# as current when nothing changed.
function Get-RunnerPlan([string]$Root, $Manifest, [string[]]$Enable, [string[]]$Disable) {
    $overrides = Get-RunnerOverrides $Root $Enable $Disable
    $known = @($Manifest.sources | ForEach-Object { $_.id }) + @($Manifest.patchSets | ForEach-Object { $_.id })
    foreach ($id in @($overrides.Enable) + @($overrides.Disable)) {
        if ($known -cnotcontains $id) { throw "'$id' is not a source or patch set in runner/manifest.json." }
    }
    $isOn = {
        param($item)
        if ($overrides.Disable -ccontains $item.id) { return $false }
        if ($overrides.Enable -ccontains $item.id) { return $true }
        return [bool]$item.enabled
    }
    $sources = @($Manifest.sources | Where-Object { & $isOn $_ })
    $bases = @($sources | Where-Object { $_.kind -ceq 'base' })
    if ($bases.Count -ne 1) { throw "Exactly one base source must be on, found $($bases.Count)." }
    foreach ($source in $sources) {
        if ($source.commit -cnotmatch '^[0-9a-f]{40}$') { throw "Source '$($source.id)' is on but has no pinned commit." }
    }
    $sets = New-Object System.Collections.Generic.List[object]
    foreach ($set in @($Manifest.patchSets)) {
        if (!(& $isOn $set)) { continue }
        if (!($sources | Where-Object { $_.id -ceq $set.source })) {
            throw "Patch set '$($set.id)' is on but its source '$($set.source)' is off."
        }
        $directory = Join-Path $Root $set.directory
        $sets.Add([pscustomobject]@{ Id = $set.id; Source = $set.source; Directory = $directory; Patches = @(Get-RunnerPatchFiles $directory) })
    }
    $overlayText = ''
    foreach ($source in ($sources | Where-Object { $_.kind -ceq 'overlay' })) {
        $overlayText += '|overlay:' + $source.id + ':' + $source.commit + ':' + (ConvertTo-Json @($source.copy) -Compress -Depth 4) +
            ':' + (ConvertTo-Json @($source.cherryPick) -Compress)
    }
    $patchHashes = foreach ($set in $sets) { foreach ($patch in $set.Patches) { $patch.Hash } }
    $text = $bases[0].commit + $overlayText + (@($patchHashes) -join '')
    $hash = (Get-FileHash -InputStream ([IO.MemoryStream]::new([Text.Encoding]::UTF8.GetBytes($text)))).Hash.Substring(0, 16).ToLowerInvariant()
    # A base with a directory is source kept in the checkout: it is built as it stands, and the
    # fingerprint is its content, uncommitted edits included.
    if ($bases[0].directory) {
        if ($overlayText -or @($patchHashes).Count) { throw 'A base kept in the checkout takes no overlays or patch sets: edit its files.' }
        $hash = (Get-RunnerTreeHash $Root $bases[0].directory $Manifest).Substring(0, 16)
    }
    return [pscustomobject]@{
        Root = $Root; Manifest = $Manifest; Base = $bases[0]
        Overlays = @($sources | Where-Object { $_.kind -ceq 'overlay' })
        Sets = $sets.ToArray(); Hash = $hash
    }
}

function Get-RunnerStackText($Plan, [string[]]$OverlayPatchFiles) {
    $parts = New-Object System.Collections.Generic.List[string]
    foreach ($file in @($OverlayPatchFiles)) { $parts.Add([IO.File]::ReadAllText($file).Replace("`r`n", "`n").TrimEnd([char]10)) }
    foreach ($set in $Plan.Sets) {
        foreach ($patch in $set.Patches) { $parts.Add([IO.File]::ReadAllText($patch.Path).Replace("`r`n", "`n").TrimEnd([char]10)) }
    }
    return ($parts -join "`n") + "`n"
}

# Where intermediate files live. A checkout from before the manifest keeps its files in an older
# folder: it is renamed once (its Cargo build cache comes along), or used in place when something
# still holds it open.
function Resolve-RunnerBuildDirectory([string]$Root, $Manifest) {
    $new = Join-Path $Root $Manifest.build.directory
    if (Test-Path -LiteralPath $new -PathType Container) { return $new }
    foreach ($legacy in @($Manifest.build.legacyDirectories)) {
        if (!$legacy) { continue }
        $old = Join-Path $Root $legacy
        if (!(Test-Path -LiteralPath $old -PathType Container)) { continue }
        try {
            Move-Item -LiteralPath $old -Destination $new -ErrorAction Stop
            Write-Host "Moved the build folder to $new"
            return $new
        } catch {
            Write-Warning "Could not move $old to $new ($($_.Exception.Message)); using it where it is."
            return $old
        }
    }
    return $new
}

# A clone of the repository at the pinned commit, kept between builds.
function Get-RunnerUpstream($Source, [string]$BuildDirectory, [string]$Override) {
    $dir = $Override
    if (!$dir) {
        $cache = if ($Source.cache) { $Source.cache } else { 'upstream-' + $Source.id }
        $dir = Join-Path $BuildDirectory $cache
    }
    if (!(Test-Path -LiteralPath (Join-Path $dir '.git'))) {
        try { Invoke-Checked git @('clone', '--quiet', '--depth', '1', '--branch', $Source.ref, $Source.repository, $dir) }
        catch {
            throw ("The source of '$($Source.id)' could not be downloaded. Build on a PC that already has it " +
                "(a local source tree, docs/runner-build.md), or install the released runner from Setup & Updates.")
        }
    }
    & git -C $dir cat-file -e "$($Source.commit)^{commit}"
    if ($LASTEXITCODE) {
        Invoke-Checked git @('-C', $dir, 'fetch', '--quiet', '--depth', '1', 'origin', $Source.commit)
    }
    $actual = Invoke-Checked git @('-C', $dir, 'rev-parse', "$($Source.commit)^{commit}")
    if ($actual -cne $Source.commit) { throw "Could not resolve $($Source.id) commit $($Source.commit)." }
    return $dir
}

# An overlay source (a second repository) becomes a patch of its own: its files are copied, or its
# commits cherry-picked, onto a scratch copy of the base, and the difference is the patch. That
# way every feature, from any repository, reaches the build as an ordinary patch that goes in the
# same checks and fingerprint.
function New-RunnerOverlayPatch($Plan, $Overlay, [string]$BuildDirectory, [string]$BaseUpstream, [string]$OverlayUpstream) {
    $work = Join-Path $BuildDirectory ('overlay-work-' + [guid]::NewGuid().ToString('N'))
    # Its files are copied from the pinned commit, not from whatever the clone has checked out.
    Invoke-Checked git @('-C', $OverlayUpstream, 'checkout', '--quiet', '--detach', $Overlay.commit)
    try {
        Invoke-Checked git @('clone', '--quiet', '--no-checkout', '--no-hardlinks', $BaseUpstream, $work)
        Invoke-Checked git @('-C', $work, 'config', 'core.autocrlf', 'false')
        Invoke-Checked git @('-C', $work, 'checkout', '--quiet', '--detach', $Plan.Base.commit)
        foreach ($copy in @($Overlay.copy)) {
            if (!$copy) { continue }
            $from = Join-Path $OverlayUpstream $copy.from
            $to = Join-Path $work $copy.to
            if (!(Test-Path -LiteralPath $from)) { throw "Overlay '$($Overlay.id)' has no $($copy.from) at $($Overlay.commit)." }
            [void](New-Item -ItemType Directory -Force -Path (Split-Path -Parent $to))
            if (Test-Path -LiteralPath $from -PathType Container) {
                if (Test-Path -LiteralPath $to) { Remove-Item -LiteralPath $to -Recurse -Force }
                Copy-Item -LiteralPath $from -Destination $to -Recurse
                $git = Join-Path $to '.git'
                if (Test-Path -LiteralPath $git) { Remove-Item -LiteralPath $git -Recurse -Force }
            } else { Copy-Item -LiteralPath $from -Destination $to -Force }
        }
        foreach ($pick in @($Overlay.cherryPick)) {
            if (!$pick) { continue }
            if ($pick -cnotmatch '^[0-9a-f]{40}$') { throw "Overlay '$($Overlay.id)': cherry-pick commits are full 40-character ids." }
            Invoke-Checked git @('-C', $work, 'fetch', '--quiet', $OverlayUpstream, $pick)
            Invoke-Checked git @('-C', $work, '-c', 'user.name=omega', '-c', 'user.email=omega@localhost', 'cherry-pick', '--no-commit', $pick)
        }
        Invoke-Checked git @('-C', $work, 'add', '-A')
        $diff = @(& git -C $work diff --cached --no-color --no-ext-diff)
        if ($LASTEXITCODE) { throw "git diff failed for overlay '$($Overlay.id)'." }
        if (!$diff.Count) { throw "Overlay '$($Overlay.id)' changes nothing." }
        if ($diff -match '^Binary files ') { throw "Overlay '$($Overlay.id)' changes a binary file; only text files are carried." }
        $lines = $diff | Where-Object { $_ -notmatch '^index [0-9a-f]+\.\.[0-9a-f]+' }
        $out = Join-Path $BuildDirectory ("overlay-$($Overlay.id)-$($Overlay.commit.Substring(0, 12)).patch")
        [IO.File]::WriteAllText($out, ($lines -join "`n") + "`n")
        return $out
    } finally {
        if (Test-Path -LiteralPath $work) { Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue }
    }
}

# A local source tree: the base source with the patches already committed, edited directly and built
# as it stands. runner/local.json names it ("source"); it lives outside the checkout.
function Get-RunnerLocalSourcePath([string]$Root) {
    $local = Join-Path $Root 'runner\local.json'
    if (!(Test-Path -LiteralPath $local -PathType Leaf)) { return $null }
    $path = (Get-Content -LiteralPath $local -Raw | ConvertFrom-Json).source
    if (!$path) { return $null }
    if (!(Test-Path -LiteralPath (Join-Path $path '.git'))) {
        throw "runner/local.json names the source tree '$path', which is not there."
    }
    return [string]$path
}

# A local tree on another base brings its own manifest (omega-manifest.json at its top): the base
# commit, the shader cache revision and the files to package go with the code, not with the checkout.
function Get-RunnerManifestPath([string]$Root, [string]$LocalSource) {
    if ($LocalSource) {
        $own = Join-Path $LocalSource 'omega-manifest.json'
        if (Test-Path -LiteralPath $own -PathType Leaf) { return $own }
    }
    return Join-Path $Root 'runner\manifest.json'
}

# The patches a local tree takes: the ones git tracks in the checkout.
function Get-RunnerCommittedPatches($Plan) {
    foreach ($set in $Plan.Sets) {
        $tracked = @(& git -C $Plan.Root ls-files -- $set.Directory | ForEach-Object { Split-Path -Leaf $_ })
        foreach ($patch in $set.Patches) {
            if ($tracked -ccontains $patch.Name) { $patch }
            else { Write-Warning "$($patch.Name) is not committed; it is left out of the local source tree." }
        }
    }
}

# Make the tree once, from the cached base source (or -Upstream), and name it in runner/local.json.
function New-RunnerLocalSource($Plan, [string]$BuildDirectory, [string]$BaseUpstream, [string]$Path) {
    $Path = [IO.Path]::GetFullPath($Path)
    $rootPrefix = [IO.Path]::GetFullPath($Plan.Root).TrimEnd('\') + '\'
    if (($Path + '\').StartsWith($rootPrefix, [StringComparison]::OrdinalIgnoreCase)) {
        throw 'Keep the local source tree outside the checkout.'
    }
    if (Test-Path -LiteralPath $Path) { throw "$Path already exists." }
    if ($Plan.Overlays.Count) { throw 'Turn overlay sources off before making a local source tree.' }
    $patches = @(Get-RunnerCommittedPatches $Plan)
    $base = Get-RunnerUpstream $Plan.Base $BuildDirectory $BaseUpstream
    Invoke-Checked git @('clone', '--quiet', '--no-checkout', '--no-hardlinks', $base, $Path)
    Invoke-Checked git @('-C', $Path, 'config', 'core.autocrlf', 'false')
    Invoke-Checked git @('-C', $Path, 'checkout', '--quiet', '-b', 'omega', $Plan.Base.commit)
    # Nothing is ever pushed or pulled from here.
    Invoke-Checked git @('-C', $Path, 'remote', 'remove', 'origin')
    if ($patches.Count) {
        $stack = Join-Path $BuildDirectory 'local-source-stack.patch'
        $set = [pscustomobject]@{ Patches = $patches }
        [IO.File]::WriteAllText($stack, (Get-RunnerStackText ([pscustomobject]@{ Sets = @($set) }) @()))
        Invoke-Checked git @('-C', $Path, 'apply', '--index', '--whitespace=error-all', $stack)
        Invoke-Checked git @('-C', $Path, '-c', 'user.name=omega', '-c', 'user.email=omega@localhost',
            'commit', '--quiet', '--no-verify', '-m', "Omega changes ($($patches.Count) patches)")
    }
    Set-Content -LiteralPath (Join-Path $Path '.git\omega-patches.txt') -Encoding ascii -Value @($patches | ForEach-Object { "$($_.Name) $($_.Hash)" })

    $local = Join-Path $Plan.Root 'runner\local.json'
    $settings = if (Test-Path -LiteralPath $local -PathType Leaf) { Get-Content -LiteralPath $local -Raw | ConvertFrom-Json } else { [pscustomobject]@{} }
    $settings | Add-Member -NotePropertyName source -NotePropertyValue $Path -Force
    [IO.File]::WriteAllText($local, ($settings | ConvertTo-Json -Depth 4))
    return $Path
}

# The git tree id of a repository's files (or of one folder in it) as they are on disk. A private
# index is used, so nothing is staged.
function Get-RunnerTreeHash([string]$Repository, [string]$Directory, $Manifest) {
    $oldIndex = $env:GIT_INDEX_FILE
    $index = Join-Path ([IO.Path]::GetTempPath()) ('omega-index-' + [guid]::NewGuid().ToString('N'))
    $prefix = if ($Directory) { $Directory.Replace('\', '/').TrimEnd('/') + '/' } else { '' }
    try {
        $env:GIT_INDEX_FILE = $index
        Invoke-Checked git @('-C', $Repository, 'read-tree', 'HEAD')
        Invoke-Checked git @('-C', $Repository, 'add', '-A', '--', $(if ($Directory) { $Directory } else { '.' }))
        # Files the build writes itself are not part of the fingerprint.
        foreach ($value in @($Manifest.generate | ForEach-Object { $_.arguments.PSObject.Properties.Value })) {
            if ($value -like '{source}/*') { Invoke-Checked git @('-C', $Repository, 'rm', '-r', '--cached', '--quiet', '--force', '--ignore-unmatch', '--', ($prefix + $value.Substring(9))) }
        }
        $arguments = @('-C', $Repository, 'write-tree')
        if ($prefix) { $arguments += "--prefix=$prefix" }
        return [string](Invoke-Checked git $arguments)
    } finally {
        $env:GIT_INDEX_FILE = $oldIndex
        [IO.File]::Delete($index)
    }
}

# Point the plan at the local tree. A patch committed to the checkout after the tree was made is put
# into it (unless -ReadOnly), so a pulled change is not silently lost. The fingerprint is the tree's
# content, uncommitted edits included.
function Use-RunnerLocalSource($Plan, [string]$Path, [switch]$ReadOnly) {
    $record = Join-Path $Path '.git\omega-patches.txt'
    $have = @{}
    if (Test-Path -LiteralPath $record) {
        foreach ($line in Get-Content -LiteralPath $record) { $name, $hash = $line -split ' ', 2; $have[$name] = $hash }
    }
    foreach ($patch in @(Get-RunnerCommittedPatches $Plan)) {
        if (!$have.ContainsKey($patch.Name)) {
            if ($ReadOnly) { Write-Warning "$($patch.Name) is new and not in the local source tree yet."; continue }
            & git -C $Path apply --whitespace=nowarn $patch.Path
            if ($LASTEXITCODE) { throw "$($patch.Name) does not apply to the local source tree. Make its change there by hand, then add the line '$($patch.Name) $($patch.Hash)' to $record." }
            Add-Content -LiteralPath $record -Value "$($patch.Name) $($patch.Hash)" -Encoding ascii
            Write-Host "Put $($patch.Name) into the local source tree."
        } elseif ($have[$patch.Name] -cne $patch.Hash) {
            Write-Warning "$($patch.Name) changed after the local source tree took it; the tree keeps its own version."
        }
    }
    $tree = Get-RunnerTreeHash $Path '' $Plan.Manifest
    $Plan.Sets = @()
    $Plan.Hash = ([string]$tree).Substring(0, 16)
    $Plan | Add-Member -NotePropertyName LocalSource -NotePropertyValue $Path -Force
    return $Plan
}

# Clone the base at its commit into source-<hash> and put every enabled source and patch set on
# it, in manifest order. Run again with the same inputs it changes nothing, so Cargo's own
# incremental state stays valid. Returns the source folder.
function Initialize-RunnerSource($Plan, [string]$BuildDirectory, [string]$BaseUpstream) {
    if ($Plan.LocalSource) { return $Plan.LocalSource }
    if ($Plan.Base.directory) { return Join-Path $Plan.Root $Plan.Base.directory }
    $source = Join-Path $BuildDirectory "source-$($Plan.Hash)"
    $baseClone = Get-RunnerUpstream $Plan.Base $BuildDirectory $BaseUpstream
    if (!(Test-Path -LiteralPath (Join-Path $source '.git'))) {
        Invoke-Checked git @('clone', '--quiet', '--no-checkout', '--no-hardlinks', $baseClone, $source)
    }
    Invoke-Checked git @('-C', $source, 'checkout', '--quiet', '--detach', $Plan.Base.commit)
    $overlayFiles = @()
    foreach ($overlay in $Plan.Overlays) {
        $overlayClone = Get-RunnerUpstream $overlay $BuildDirectory $null
        $overlayFiles += New-RunnerOverlayPatch $Plan $overlay $BuildDirectory $baseClone $overlayClone
    }
    # A later patch can edit files introduced earlier. Git must check the entire series as one
    # input to see intermediate versions of those files.
    $stack = Join-Path $BuildDirectory "patches-$($Plan.Hash).patch"
    [IO.File]::WriteAllText($stack, (Get-RunnerStackText $Plan $overlayFiles))
    # Compare with the expected tree, including new files. Reversing a series that edits a file
    # after creating it is not a reliable check.
    $oldIndex = $env:GIT_INDEX_FILE
    $indexPath = Join-Path $BuildDirectory ('index-' + [guid]::NewGuid().ToString('N'))
    try {
        $env:GIT_INDEX_FILE = $indexPath
        Invoke-Checked git @('-C', $source, 'read-tree', $Plan.Base.commit)
        Invoke-Checked git @('-C', $source, 'apply', '--cached', '--whitespace=error-all', $stack)
        & git -C $source diff --quiet
        $needsPatch = $LASTEXITCODE
        if ($needsPatch -gt 1) { throw 'Could not verify the patched source.' }
    } finally {
        $env:GIT_INDEX_FILE = $oldIndex
        [IO.File]::Delete($indexPath)
    }
    if ($needsPatch) {
        Invoke-Checked git @('-C', $source, 'apply', '--check', '--whitespace=error-all', $stack)
        Invoke-Checked git @('-C', $source, 'apply', $stack)
    }
    return $source
}

# {build}, {source} and so on in manifest strings.
function Expand-RunnerTokens([string]$Text, [hashtable]$Tokens) {
    foreach ($name in $Tokens.Keys) { $Text = $Text.Replace('{' + $name + '}', [string]$Tokens[$name]) }
    $left = [regex]::Match($Text, '\{[a-z]+\}')
    if ($left.Success) { throw "Unknown token $($left.Value) in '$Text'." }
    return $Text
}

# One compiled file kept for a later packaging run, with the source it was made from beside it.
function Save-RunnerPrebuilt([string]$Directory, [string]$File, [string]$Id) {
    New-Item -ItemType Directory -Force -Path $Directory | Out-Null
    $target = Join-Path $Directory (Split-Path -Leaf $File)
    Copy-Item -LiteralPath $File -Destination $target
    [IO.File]::WriteAllText("$target.id", "$Id $((Get-FileHash -LiteralPath $target).Hash)")
}

# That file, or $null when it is missing, damaged or made from other source.
function Get-RunnerPrebuilt([string]$Directory, [string]$Name, [string]$Id) {
    $target = Join-Path $Directory $Name
    if (!(Test-Path -LiteralPath $target -PathType Leaf) -or !(Test-Path -LiteralPath "$target.id" -PathType Leaf)) { return $null }
    if ([IO.File]::ReadAllText("$target.id") -cne "$Id $((Get-FileHash -LiteralPath $target).Hash)") {
        Write-Warning "$Name was compiled from other source; compiling it here."
        return $null
    }
    return $target
}

# Validate the installed slot before skipping a build. Include all shipped runtime files but
# ignore caches and logs created later by the runner.
function Test-RunnerSlot([string]$Path, [string]$Signature, [string[]]$RequiredFiles) {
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
        foreach ($name in $RequiredFiles) { if (!$found[$name]) { return $false } }
        return $true
    } catch { return $false }
}

# The selected slot's folder, in the install root or an older one. $null when none is installed.
function Find-RunnerSlot([string[]]$Roots) {
    foreach ($root in $Roots) {
        $currentFile = Join-Path $root 'current.txt'
        if (!(Test-Path -LiteralPath $currentFile -PathType Leaf)) { continue }
        $name = [IO.File]::ReadAllText($currentFile).Trim()
        if (Test-RunnerSlotName $name) {
            $candidate = Join-Path $root $name
            if (Test-Path -LiteralPath $candidate -PathType Container) { return $candidate }
        }
    }
    return $null
}
