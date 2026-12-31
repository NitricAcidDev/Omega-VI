# Writes a VIrage camera track for an A/B test (bench/README.md). Positions are the title's world
# metres (x east, y north, z up), as in bench/places.json and VIrage's own zone files.
#
# A shot: the camera holds still, then slides sideways at a walking pace, looking the same way.
#   .\bench\New-AbTrack.ps1 -Kind Shot -Out bench\tests\water-night.toml -At 2183,1087,6 -Yaw -165 -Pitch -8 -Hour 22
# With -Turn it stays where it is and turns that many degrees instead (left is positive, as in -Yaw).
#   .\bench\New-AbTrack.ps1 -Kind Shot -Out bench\tests\water-balcony.toml -At 490,269,9 -Yaw 165 -Turn -90 -Pitch -12
# A glide: the camera travels a path at -Speed, its corners rounded, looking one way all along. -Path is
# x,y pairs one after the other; -At gives only the height, as 0,0,z.
#   .\bench\New-AbTrack.ps1 -Kind Glide -Out bench\tests\water-river.toml -Path 471,506,450,377 -At 0,0,5 -Yaw 110 -Pitch -7 -Speed 15
# A test scene's track (runner/test-scenes): the camera, hour and weather of its file.
#   .\bench\New-AbTrack.ps1 -Kind Scene -Scene glass -Out bench\tests\scene-glass.toml
# A survey: the camera looks straight down over a grid, held still over each cell, and the test file
# beside it saves one burst per cell; bench\Build-Map.ps1 lays them out as one picture.
#   .\bench\New-AbTrack.ps1 -Kind Survey -Out bench\tests\map-survey.toml -Center -2250,-650 -Size 10000 -Cell 1250
param(
    [Parameter(Mandatory)][ValidateSet('Shot', 'Glide', 'Survey', 'Scene')][string]$Kind,
    [Parameter(Mandatory)][string]$Out,
    [string]$Scene,
    [double[]]$At,
    [double[]]$Path,
    [double]$Yaw = 0,
    [double]$Pitch = -8,
    [double]$Still = 12,
    [double]$Slide = 20,
    [double]$Speed = 5,
    [double]$Turn = 0,
    [double[]]$Center = @(-2250, -650),
    [double]$Size = 10000,
    [double]$Cell = 1250,
    [double]$Height = 1500,
    [double]$Hold = 4,
    [int]$Hour = 22,
    [string]$Weather = 'sunny'
)
$ErrorActionPreference = 'Stop'
$inv = [Globalization.CultureInfo]::InvariantCulture
function N([double]$v) { $v.ToString('0.###', $inv) }
$samples = [Collections.Generic.List[string]]::new()
function Add([double]$t, [double]$x, [double]$y, [double]$z, [double]$p, [double]$w) {
    $samples.Add("    [$(N $t), $(N $x), $(N $y), $(N $z), $(N $p), $(N $w)],")
}
$name = [IO.Path]::GetFileNameWithoutExtension($Out)
$from = ''
if ($Kind -eq 'Scene') {
    $file = Join-Path $PSScriptRoot "..\runner\test-scenes\scenes\$Scene.txt"
    if (!$Scene -or !(Test-Path -LiteralPath $file)) { throw "No test scene $file." }
    foreach ($line in Get-Content -LiteralPath $file -Encoding utf8) {
        $key, $value = $line.Split('=', 2).Trim()
        if ($key.StartsWith('#')) { continue }
        switch ($key) {
            'camera' { $At = $value.Split(',') | ForEach-Object { [double]::Parse($_, $inv) } }
            'weather' { $Weather = $value }
            'hour' { $Hour = [int]$value }
            { $_ -in 'yaw', 'pitch', 'still', 'slide', 'speed' } { Set-Variable -Name $key -Value ([double]::Parse($value, $inv)) }
        }
    }
    # From here on it is a shot.
    $Kind = 'Shot'
    $from = "test scene $Scene, "
}
if ($Kind -eq 'Shot') {
    if ($At.Count -ne 3) { throw '-At is x,y,z.' }
    # VIrage's yaw: 0 looks north (+y), 90 west; the view is (-sin, cos), its right (cos, sin).
    $r = $Yaw * [math]::PI / 180
    $dx = [math]::Cos($r); $dy = [math]::Sin($r)
    Add 0 $At[0] $At[1] $At[2] $Pitch $Yaw
    Add $Still $At[0] $At[1] $At[2] $Pitch $Yaw
    for ($s = 1; $s -le $Slide; $s++) {
        if ($Turn) {
            Add ($Still + $s) $At[0] $At[1] $At[2] $Pitch ($Yaw + $Turn * $s / $Slide)
            continue
        }
        $d = $Speed * $s
        Add ($Still + $s) ($At[0] + $dx * $d) ($At[1] + $dy * $d) $At[2] $Pitch $Yaw
    }
    $about = "still for $Still s at $($At -join ', '), then $Slide s $(if ($Turn) { "turning $Turn degrees" } else { "sideways at $Speed m/s" })"
} elseif ($Kind -eq 'Glide') {
    if ($At.Count -ne 3 -or $Path.Count -lt 4 -or $Path.Count % 2 -or $Speed -le 0) { throw 'A glide needs -At 0,0,z, -Path x,y,x,y... and a -Speed above 0.' }
    $points = @(for ($i = 0; $i -lt $Path.Count; $i += 2) { , @($Path[$i], $Path[$i + 1]) })
    # Corners cut three times (Chaikin): the ends stay where they are.
    for ($round = 0; $round -lt 3; $round++) {
        $cut = @(, $points[0])
        for ($i = 1; $i -lt $points.Count; $i++) {
            $a = $points[$i - 1]; $b = $points[$i]
            $cut += , @(($a[0] * 0.75 + $b[0] * 0.25), ($a[1] * 0.75 + $b[1] * 0.25))
            $cut += , @(($a[0] * 0.25 + $b[0] * 0.75), ($a[1] * 0.25 + $b[1] * 0.75))
        }
        $points = $cut + , $points[-1]
    }
    # A sample a second, all the same way apart.
    $gone = 0.0; $next = 0.0; $t = 0
    for ($i = 1; $i -lt $points.Count; $i++) {
        $a = $points[$i - 1]; $b = $points[$i]
        $long = [math]::Sqrt([math]::Pow($b[0] - $a[0], 2) + [math]::Pow($b[1] - $a[1], 2))
        while ($long -gt 0 -and $next -le $gone + $long) {
            $f = ($next - $gone) / $long
            Add $t ($a[0] + ($b[0] - $a[0]) * $f) ($a[1] + ($b[1] - $a[1]) * $f) $At[2] $Pitch $Yaw
            $t++; $next += $Speed
        }
        $gone += $long
    }
    $about = "$($t - 1) s along a path at $Speed m/s, $($At[2]) m up"
} else {
    $n = [math]::Max(1, [int][math]::Ceiling($Size / $Cell))
    $t = 0.0
    $shots = @()
    for ($j = 0; $j -lt $n; $j++) {
        for ($i = 0; $i -lt $n; $i++) {
            # Rows alternate direction, so each move is one cell.
            $col = if ($j % 2) { $n - 1 - $i } else { $i }
            $x = $Center[0] - $Size / 2 + ($col + 0.5) * $Cell
            $y = $Center[1] + $Size / 2 - ($j + 0.5) * $Cell
            Add $t $x $y $Height -89 0
            Add ($t + $Hold) $x $y $Height -89 0
            $shots += [ordered]@{ name = "c_$($col)_$j"; at = $t + $Hold - 0.8; count = 3; x = $x; y = $y }
            $t += $Hold + 0.5
        }
    }
    $about = "a ${n}x$n grid of $Cell m cells looking down from $Height m around $($Center -join ', ')"
    $test = [ordered]@{
        name = $name; about = "Survey: $about. The pictures are the map (bench\Build-Map.ps1)."
        track = "$name.toml"; runs = 0; warmUp = $false; routeSeconds = [int]$t
        settings = [ordered]@{ frame_generation = 'off' }
        variants = @([ordered]@{ name = 'map' })
        survey = [ordered]@{ center = $Center; size = $Size; cell = $Cell; height = $Height; columns = $n }
        shots = $shots
    }
    $json = [IO.Path]::GetFullPath([IO.Path]::ChangeExtension($Out, '.json'))
    [IO.File]::WriteAllText($json, ($test | ConvertTo-Json -Depth 5), [Text.UTF8Encoding]::new($false))
}
$text = @"
# $name (bench/New-AbTrack.ps1): $from$about.
[route]
motion = "camera"

[[passes]]
name = "$name"
# The title cuts to its idle camera after about 80 s without input.
camera_nudge_s = 25
hour = $Hour
weather = "$Weather"

[path]
# seconds, x, y, z, pitch_deg, yaw_deg
samples = [
$($samples -join "`n")
]
"@
# VIrage reads the file without a byte order mark.
[IO.File]::WriteAllText([IO.Path]::GetFullPath($Out), $text.Replace("`r`n", "`n"), [Text.UTF8Encoding]::new($false))
"Wrote $Out ($($samples.Count) samples)"
