[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string]$Archive,
    [Parameter(Mandatory)] [string]$OutputPath
)

$ErrorActionPreference = 'Stop'
# Kenney Input Prompts (CC0), as shipped in thyaguster's v0.8.11 source.
$artUrl = 'https://raw.githubusercontent.com/thyaguster/gta-vi-controller-icons-mod/68525b90d09cb52456dd749b6694093758ad9533/assets/kenney-input-prompts.zip'
$artHash = '0E1BB71F55B2604B6A6F954CE11441C68AEFA61F758C332C4D6F3BB690F51B79'
function Test-ArtArchive([string]$Path) {
    (Test-Path -LiteralPath $Path -PathType Leaf) -and
        (Get-FileHash -LiteralPath $Path).Hash -ceq $artHash
}

if (!(Test-ArtArchive $Archive)) {
    $download = "$Archive.download"
    try {
        Invoke-WebRequest -UseBasicParsing -Uri $artUrl -OutFile $download -TimeoutSec 45
        if (!(Test-ArtArchive $download)) { throw 'The mouse art archive failed SHA-256 verification.' }
        Move-Item -LiteralPath $download -Destination $Archive -Force
    } finally {
        if (Test-Path -LiteralPath $download) { Remove-Item -LiteralPath $download }
    }
}

Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.IO.Compression.FileSystem

$variants = [ordered]@{
    LMB = 'left'
    RMB = 'right'
    MMB = 'scroll'
    M4 = 'side_back'
    M5 = 'side_forward'
    WheelUp = 'scroll_up'
    WheelDown = 'scroll_down'
    WheelVertical = 'scroll_vertical'
    Mouse = 'move'
    MouseSide = 'side'
    MouseSmall = 'small'
    'M-Horizontal' = 'horizontal'
    'M-Vertical' = 'vertical'
    'M-Left' = 'horizontal'
    'M-Right' = 'horizontal'
    'M-Up' = 'vertical'
    'M-Down' = 'vertical'
}

function Get-ColorRuns([Drawing.Bitmap]$Bitmap, [string]$Key) {
    # Collapse consecutive rows with identical spans, as upstream's GFx converter does.
    $white = [Collections.Generic.List[string]]::new()
    $red = [Collections.Generic.List[string]]::new()
    $active = [Collections.Specialized.OrderedDictionary]::new()
    for ($y = 0; $y -lt 128; $y++) {
        $next = [Collections.Specialized.OrderedDictionary]::new()
        $x = 0
        while ($x -lt 128) {
            $pixel = $Bitmap.GetPixel($x, $y)
            if ($pixel.A -lt 128 -or
                ($Key -ceq 'M-Right' -and $x -lt 42) -or
                ($Key -ceq 'M-Left' -and $x -ge 94) -or
                ($Key -ceq 'M-Down' -and $y -lt 36) -or
                ($Key -ceq 'M-Up' -and $y -ge 92)) {
                # Horizontal arrows occupy x < 34 or x >= 94. The body spans x 42..86.
                $x++
                continue
            }
            $isRed = $pixel.G -lt 128
            $start = $x
            do {
                $x++
                if ($x -ge 128 -or ($Key -ceq 'M-Left' -and $x -ge 94)) { break }
                $pixel = $Bitmap.GetPixel($x, $y)
            } while ($pixel.A -ge 128 -and ($pixel.G -lt 128) -eq $isRed)
            $spanKey = "$start,$x,$isRed"
            if ($active.Contains($spanKey)) {
                $span = $active[$spanKey]
                $active.Remove($spanKey)
                $span.Bottom = $y + 1
            } else {
                $span = @{ Left = $start; Top = $y; Right = $x; Bottom = $y + 1; Red = $isRed }
            }
            $next.Add($spanKey, $span)
        }
        foreach ($span in $active.Values) {
            $run = "($($span.Left), $($span.Top), $($span.Right), $($span.Bottom))"
            if ($span.Red) { $red.Add($run) } else { $white.Add($run) }
        }
        $active = $next
    }
    foreach ($span in $active.Values) {
        $run = "($($span.Left), $($span.Top), $($span.Right), $($span.Bottom))"
        if ($span.Red) { $red.Add($run) } else { $white.Add($run) }
    }
    @(($white -join ', '), ($red -join ', '))
}

$zip = [IO.Compression.ZipFile]::OpenRead($Archive)
try {
    $rows = foreach ($variant in $variants.GetEnumerator()) {
        $entry = $zip.GetEntry("key/mouse_$($variant.Value).png")
        if (!$entry) { throw "Mouse asset is missing for $($variant.Key)." }
        $stream = $entry.Open()
        try {
            $bitmap = [Drawing.Bitmap]::new($stream)
            try {
                if ($bitmap.Width -ne 128 -or $bitmap.Height -ne 128) {
                    throw "Unexpected mouse asset size for $($variant.Key)."
                }
                $white, $red = Get-ColorRuns $bitmap $variant.Key
                '        "{0}" => (&[{1}], &[{2}]),' -f $variant.Key, $white, $red
            } finally { $bitmap.Dispose() }
        } finally { $stream.Dispose() }
    }
} finally { $zip.Dispose() }

$art = @(
    '// Generated from Kenney Input Prompts (CC0) by New-OmegaMousePromptArt.ps1.'
    'fn runs(key: &str) -> Option<(&''static [Run], &''static [Run])> {'
    '    Some(match key {'
    $rows
    '        _ => return None,'
    '    })'
    '}'
) -join [Environment]::NewLine

# Keyboard keys: the same Kenney art, one 128 px picture per key label. Each label is the
# text the prompts use for that key (`prompts.rs` key_label), so a key the prompts name
# picks its picture by that text.
$keyLabels = [ordered]@{
    'Shift' = 'shift'; 'Ctrl' = 'ctrl'; 'Alt' = 'alt'; 'Tab' = 'tab'; 'Caps' = 'capslock'
    'Esc' = 'escape'; 'Space' = 'space'; 'Home' = 'home'; 'End' = 'end'; 'PgUp' = 'page_up'
    'PgDn' = 'page_down'; 'Ins' = 'insert'; 'Del' = 'delete'
    ([string][char]0x21B5) = 'return'; ([string][char]0x232B) = 'backspace'
    ([string][char]0x2190) = 'arrow_left'; ([string][char]0x2191) = 'arrow_up'
    ([string][char]0x2192) = 'arrow_right'; ([string][char]0x2193) = 'arrow_down'
}
foreach ($letter in [char[]]'ABCDEFGHIJKLMNOPQRSTUVWXYZ') { $keyLabels[[string]$letter] = ([string]$letter).ToLower() }
foreach ($digit in 0..9) { $keyLabels["$digit"] = "$digit" }
foreach ($number in 1..12) { $keyLabels["F$number"] = "f$number" }

$zip = [IO.Compression.ZipFile]::OpenRead($Archive)
try {
    $keyRows = foreach ($label in $keyLabels.GetEnumerator()) {
        $entry = $zip.GetEntry("key/keyboard_$($label.Value).png")
        if (!$entry) { throw "Keyboard asset is missing for $($label.Key)." }
        $stream = $entry.Open()
        try {
            $bitmap = [Drawing.Bitmap]::new($stream)
            try {
                if ($bitmap.Width -ne 128 -or $bitmap.Height -ne 128) {
                    throw "Unexpected keyboard asset size for $($label.Key)."
                }
                $white, $red = Get-ColorRuns $bitmap $label.Key
                '        "{0}" => (&[{1}], &[{2}]),' -f $label.Key, $white, $red
            } finally { $bitmap.Dispose() }
        } finally { $stream.Dispose() }
    }
} finally { $zip.Dispose() }

$keyArt = @(
    '// Generated from Kenney Input Prompts (CC0) by New-OmegaMousePromptArt.ps1.'
    'fn keyboard_runs(key: &str) -> Option<(&''static [Run], &''static [Run])> {'
    '    Some(match key {'
    $keyRows
    '        _ => return None,'
    '    })'
    '}'
) -join [Environment]::NewLine

# The committed file has LF endings; this script's own are CRLF. A difference would change the
# runner's fingerprint and leave the checkout modified, which the release packer refuses.
$keyArt = $keyArt.Replace("`r`n", "`n")
$art = $art.Replace("`r`n", "`n")
$keyOutput = Join-Path (Split-Path -Parent $OutputPath) 'keyboard_art.generated.rs'
foreach ($pair in @(@($OutputPath, $art), @($keyOutput, $keyArt))) {
    if (!(Test-Path -LiteralPath $pair[0]) -or [IO.File]::ReadAllText($pair[0]) -cne $pair[1]) {
        [IO.File]::WriteAllText($pair[0], $pair[1])
    }
}
