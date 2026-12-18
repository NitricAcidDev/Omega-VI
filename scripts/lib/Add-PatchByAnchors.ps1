# Places a unified diff into a source tree that is not the one the diff was made against.
# Each hunk is put where its own code is found now: first its whole old block (context and removed
# lines, compared with the leading and trailing white space ignored), then, for a single change
# region, its removed lines alone, or the code just before it (or just after it) as an anchor for added
# lines. New files are written as they are. Used by Install-KeroseneTrailerTest.ps1 when a plain
# `git apply` does not fit the Kerosene release in hand.
#
# Add-PatchByAnchors -Tree <folder> -PatchPath <file> returns a list of what could not be placed
# (empty when everything went in).

function ConvertFrom-PatchFile([string]$Path) {
    $files = New-Object System.Collections.Generic.List[object]
    $cur = $null
    $hunk = $null
    foreach ($line in [IO.File]::ReadAllLines($Path)) {
        if ($line -match '^diff --git a/(.+) b/(.+)$') {
            $cur = @{ Path = $Matches[2]; New = $false; Hunks = (New-Object System.Collections.Generic.List[object]) }
            $files.Add($cur)
            $hunk = $null
            continue
        }
        if ($null -eq $cur) { continue }
        if ($null -eq $hunk -and $line -eq '--- /dev/null') { $cur.New = $true; continue }
        if ($line -match '^@@ -(\d+)(?:,\d+)? \+\d+(?:,\d+)? @@') {
            $hunk = @{ Start = [int]$Matches[1]; Lines = (New-Object System.Collections.Generic.List[string]) }
            $cur.Hunks.Add($hunk)
            continue
        }
        if ($null -ne $hunk -and !$line.StartsWith('\')) { $hunk.Lines.Add($line) }
    }
    , $files
}

function Find-LineBlock($Lines, [string[]]$Block, [int]$Near) {
    if ($Block.Count -eq 0 -or $Lines.Count -lt $Block.Count) { return -1 }
    $hits = New-Object System.Collections.Generic.List[int]
    for ($i = 0; $i -le $Lines.Count - $Block.Count; $i++) {
        $same = $true
        for ($j = 0; $j -lt $Block.Count; $j++) {
            if ($Lines[$i + $j].Trim() -ne $Block[$j].Trim()) { $same = $false; break }
        }
        if ($same) { $hits.Add($i) }
    }
    if ($hits.Count -eq 0) { return -1 }
    $best = $hits[0]
    foreach ($h in $hits) { if ([Math]::Abs($h - $Near) -lt [Math]::Abs($best - $Near)) { $best = $h } }
    return $best
}

# An anchor must carry enough text to be that code and not a stray brace.
function Test-MeaningfulBlock([string[]]$Block) {
    $n = 0
    foreach ($b in $Block) { $n += $b.Trim().Length }
    return $n -ge 12
}

function Add-OneHunk($Lines, $Hunk, [bool]$AppendOk) {
    $kinds = @(); $texts = @()
    foreach ($l in $Hunk.Lines) {
        if ($l.Length -eq 0) { $kinds += ' '; $texts += '' }
        else { $kinds += [string]$l[0]; $texts += $l.Substring(1) }
    }
    $old = @(); $new = @()
    for ($i = 0; $i -lt $kinds.Count; $i++) {
        if ($kinds[$i] -ne '+') { $old += $texts[$i] }
        if ($kinds[$i] -ne '-') { $new += $texts[$i] }
    }
    $near = $Hunk.Start - 1
    if ($old.Count -gt 0 -and (Test-MeaningfulBlock $old)) {
        $at = Find-LineBlock $Lines $old $near
        if ($at -ge 0) {
            $Lines.RemoveRange($at, $old.Count)
            $Lines.InsertRange($at, [string[]]$new)
            return $true
        }
    }
    # Change regions, last first so an earlier one keeps its place.
    $regions = @(); $i = 0
    while ($i -lt $kinds.Count) {
        if ($kinds[$i] -eq ' ') { $i++; continue }
        $s = $i
        while ($i -lt $kinds.Count -and $kinds[$i] -ne ' ') { $i++ }
        $regions += , @($s, ($i - 1))
    }
    if ($regions.Count -eq 0) { return $true }
    for ($r = $regions.Count - 1; $r -ge 0; $r--) {
        $rs = $regions[$r][0]; $re = $regions[$r][1]
        $rm = @(); $add = @()
        for ($k = $rs; $k -le $re; $k++) {
            if ($kinds[$k] -eq '-') { $rm += $texts[$k] } else { $add += $texts[$k] }
        }
        $prevEnd = if ($r -gt 0) { $regions[$r - 1][1] + 1 } else { 0 }
        $nextStart = if ($r -lt $regions.Count - 1) { $regions[$r + 1][0] } else { $kinds.Count }
        $pre = @(); for ($k = $prevEnd; $k -lt $rs; $k++) { $pre += $texts[$k] }
        $post = @(); for ($k = $re + 1; $k -lt $nextStart; $k++) { $post += $texts[$k] }
        $done = $false
        if ($rm.Count -gt 0 -and (Test-MeaningfulBlock $rm)) {
            $at = Find-LineBlock $Lines $rm $near
            if ($at -ge 0) {
                $Lines.RemoveRange($at, $rm.Count)
                $Lines.InsertRange($at, [string[]]$add)
                $done = $true
            }
        }
        if (!$done -and $rm.Count -eq 0) {
            for ($n = [Math]::Min(3, $pre.Count); $n -ge 1 -and !$done; $n--) {
                $anchor = [string[]]$pre[($pre.Count - $n)..($pre.Count - 1)]
                if (!(Test-MeaningfulBlock $anchor)) { continue }
                $at = Find-LineBlock $Lines $anchor $near
                if ($at -ge 0) { $Lines.InsertRange($at + $n, [string[]]$add); $done = $true }
            }
            for ($n = [Math]::Min(3, $post.Count); $n -ge 1 -and !$done; $n--) {
                $anchor = [string[]]$post[0..($n - 1)]
                if (!(Test-MeaningfulBlock $anchor)) { continue }
                $at = Find-LineBlock $Lines $anchor $near
                if ($at -ge 0) { $Lines.InsertRange($at, [string[]]$add); $done = $true }
            }
            # Entries of a keyed list (the locale .ini) do not depend on where they stand: they go at the end.
            if (!$done -and $AppendOk) {
                $Lines.AddRange([string[]]$add)
                $done = $true
            }
        }
        if (!$done) { return $false }
    }
    return $true
}

function Add-PatchByAnchors([string]$Tree, [string]$PatchPath) {
    $failed = New-Object System.Collections.Generic.List[string]
    foreach ($f in (ConvertFrom-PatchFile $PatchPath)) {
        $target = Join-Path $Tree ($f.Path -replace '/', '\')
        if ($f.New) {
            if (Test-Path -LiteralPath $target) { $failed.Add("$($f.Path) (a file of that name already exists)"); continue }
            $content = @()
            foreach ($h in $f.Hunks) { foreach ($l in $h.Lines) { if ($l.StartsWith('+')) { $content += $l.Substring(1) } } }
            $null = New-Item -ItemType Directory -Force (Split-Path $target)
            [IO.File]::WriteAllText($target, (($content -join "`n") + "`n"), (New-Object Text.UTF8Encoding $false))
            continue
        }
        if (!(Test-Path -LiteralPath $target)) { $failed.Add("$($f.Path) (not in this release)"); continue }
        $bytes = [IO.File]::ReadAllBytes($target)
        $bom = $bytes.Length -ge 3 -and $bytes[0] -eq 0xEF -and $bytes[1] -eq 0xBB -and $bytes[2] -eq 0xBF
        $raw = (New-Object Text.UTF8Encoding $false).GetString($bytes, $(if ($bom) { 3 } else { 0 }), $bytes.Length - $(if ($bom) { 3 } else { 0 }))
        $nl = if ($raw.Contains("`r`n")) { "`r`n" } else { "`n" }
        $lines = New-Object 'System.Collections.Generic.List[string]'
        $lines.AddRange([string[]]($raw -split "\r?\n"))
        if ($lines.Count -gt 0 -and $lines[$lines.Count - 1] -eq '') { $lines.RemoveAt($lines.Count - 1) }
        $changed = $false
        foreach ($h in $f.Hunks) {
            if (Add-OneHunk $lines $h ($f.Path -like '*.ini')) { $changed = $true }
            else { $failed.Add("$($f.Path) hunk at line $($h.Start)") }
        }
        if ($changed) {
            [IO.File]::WriteAllText($target, (($lines -join $nl) + $nl), (New-Object Text.UTF8Encoding $bom))
        }
    }
    , $failed
}
