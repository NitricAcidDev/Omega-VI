# Generates the README's compact profile comparison from docs/progress.json.
[CmdletBinding()]
param(
    [string]$DataPath = (Join-Path $PSScriptRoot '../docs/progress.json'),
    [string]$OutPath = (Join-Path $PSScriptRoot '../docs/images/omega-progress.svg')
)

$ErrorActionPreference = 'Stop'
$data = Get-Content -Raw -Encoding UTF8 -LiteralPath $DataPath | ConvertFrom-Json
$invariant = [Globalization.CultureInfo]::InvariantCulture
function Number([double]$value) { $value.ToString('0.#', $invariant) }
function Escape([string]$text) { [Security.SecurityElement]::Escape($text) }

$rows = foreach ($console in 'Series S', 'Series X') {
    foreach ($mode in 'RT off', 'RT on') {
        $matching = @($data.profiles | Where-Object { $_.console -eq $console -and $_.mode -eq $mode })
        if ($matching.Count -ne 1) { throw "Expected exactly one profile for $console $mode" }
        $matching[0]
    }
}

$goal = Number $data.goalFps
$machine = Escape $data.pc
$date = Escape $data.updated
$featured = $data.featured
# A featured rig gets a full-width tile on top; the per-profile tiles move down below it.
$top = if ($null -ne $featured) { 140 } else { 44 }
$height = $top + 180
$svg = [Collections.Generic.List[string]]::new()
$svg.Add(@"
<svg xmlns="http://www.w3.org/2000/svg" width="800" height="$height" viewBox="0 0 800 $height" role="img" aria-labelledby="title description">
  <title id="title">Omega VI performance by profile</title>
  <desc id="description">Base frames per second for Series S and Series X with ray tracing off and on. Target $goal FPS. Updated $date.</desc>
  <defs>
    <linearGradient id="bg" x2="100%" y2="100%">
      <stop stop-color="#251438"/><stop offset="1" stop-color="#101831"/>
    </linearGradient>
  </defs>
  <rect x="1" y="1" width="798" height="$($height - 2)" rx="16" fill="url(#bg)" stroke="#694a93"/>
  <g font-family="Segoe UI, Arial, sans-serif">
    <text x="22" y="30" fill="#f5effa" font-size="19" font-weight="700">Omega VI performance</text>
    <text x="778" y="30" text-anchor="end" fill="#d2c2e0" font-size="13">Base FPS / $goal FPS target</text>
"@)

if ($null -ne $featured) {
    $fLabel = Escape $featured.label
    $fNote = Escape $featured.note
    $fPc = Escape $featured.pc
    $fFps = Escape $featured.fps
    $fBadge = Escape $featured.badge
    $svg.Add(@"
    <g transform="translate(22 44)">
      <rect width="756" height="64" rx="9" fill="#2c2a4a" stroke="#7dffb2" stroke-opacity=".8"/>
      <text x="12" y="25" fill="#7dffb2" font-size="15" font-weight="700">$fLabel</text>
      <text x="12" y="47" fill="#d2c2e0" font-size="13">$fNote</text>
      <text x="520" y="25" text-anchor="end" fill="#c3b3d1" font-size="12">$fPc</text>
      <rect x="600" y="18" width="56" height="24" rx="12" fill="#7dffb2" fill-opacity=".18" stroke="#7dffb2"/>
      <text x="628" y="35" text-anchor="middle" fill="#7dffb2" font-size="12" font-weight="700">$fBadge</text>
      <text x="744" y="40" text-anchor="end" fill="#f5effa" font-size="22" font-weight="700">$fFps</text>
    </g>
    <text x="22" y="$($top - 12)" fill="#c3b3d1" font-size="12">$machine</text>
"@)
}

for ($index = 0; $index -lt $rows.Count; $index++) {
    $row = $rows[$index]
    $x = 22 + ($index % 2) * 384
    $y = $top + [int][Math]::Floor($index / 2) * 73
    $accent = if ($row.mode -eq 'RT on') { '#ff8acb' } else { '#82d5ff' }
    $label = Escape "$($row.console) / $($row.mode)"
    $note = Escape $row.note
    $fps = [string][char]0x2014
    if ($null -ne $row.low -and $null -ne $row.high) {
        $fps = "$(Number $row.low) FPS"
        if ($row.low -ne $row.high) {
            $fps = "$(Number $row.low)$([char]0x2013)$(Number $row.high) FPS"
        }
    }
    $svg.Add(@"
    <g transform="translate($x $y)">
      <rect width="372" height="64" rx="9" fill="#302343" stroke="#60457e" stroke-opacity=".65"/>
      <text x="12" y="25" fill="$accent" font-size="15" font-weight="700">$label</text>
      <text x="12" y="47" fill="#d2c2e0" font-size="13">$note</text>
      <text x="360" y="37" text-anchor="end" fill="#f5effa" font-size="20" font-weight="700">$fps</text>
    </g>
"@)
}

$svg.Add(@"
    $(if ($null -eq $featured) { "<text x=`"22`" y=`"$($height - 18)`" fill=`"#c3b3d1`" font-size=`"12`">$machine</text>" })
    <text x="778" y="$($height - 18)" text-anchor="end" fill="#c3b3d1" font-size="12">$date</text>
  </g>
</svg>
"@)

$output = [IO.Path]::GetFullPath($OutPath)
[void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($output))
[IO.File]::WriteAllText($output, ($svg -join "`n") + "`n", [Text.UTF8Encoding]::new($false))
$output
