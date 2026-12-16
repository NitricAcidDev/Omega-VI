# Generates the README's performance card from docs/progress.json: one equal tile per rig,
# all measured at the single setting named in "setting". A rig without "fps" shows a dash.
[CmdletBinding()]
param(
    [string]$DataPath = (Join-Path $PSScriptRoot '../docs/progress.json'),
    [string]$OutPath = (Join-Path $PSScriptRoot '../docs/images/omega-progress.svg')
)

$ErrorActionPreference = 'Stop'
$data = Get-Content -Raw -Encoding UTF8 -LiteralPath $DataPath | ConvertFrom-Json
function Escape([string]$text) { [Security.SecurityElement]::Escape($text) }

$goal = [double]$data.goalFps
$goalText = $goal.ToString('0.#', [Globalization.CultureInfo]::InvariantCulture)
$setting = Escape $data.setting
$date = Escape $data.updated
$rigs = @($data.rigs)
$height = 168
$svg = [Collections.Generic.List[string]]::new()
$svg.Add(@"
<svg xmlns="http://www.w3.org/2000/svg" width="800" height="$height" viewBox="0 0 800 $height" role="img" aria-labelledby="title description">
  <title id="title">Omega VI performance</title>
  <desc id="description">Base frames per second at $setting. Target $goalText FPS. Updated $date.</desc>
  <defs>
    <linearGradient id="bg" x2="100%" y2="100%">
      <stop stop-color="#251438"/><stop offset="1" stop-color="#101831"/>
    </linearGradient>
  </defs>
  <rect x="1" y="1" width="798" height="$($height - 2)" rx="16" fill="url(#bg)" stroke="#694a93"/>
  <g font-family="Segoe UI, Arial, sans-serif">
    <text x="22" y="30" fill="#f5effa" font-size="19" font-weight="700">Omega VI performance</text>
    <text x="778" y="30" text-anchor="end" fill="#d2c2e0" font-size="13">Base FPS / $goalText FPS target</text>
    <text x="22" y="56" fill="#ff8acb" font-size="14" font-weight="700">$setting</text>
"@)

for ($index = 0; $index -lt $rigs.Count; $index++) {
    $rig = $rigs[$index]
    $x = 22 + $index * 384
    $name = Escape $rig.name
    $pc = Escape $rig.pc
    $note = Escape $rig.note
    $fps = [string][char]0x2014
    if ($null -ne $rig.fps) { $fps = Escape $rig.fps }
    $svg.Add(@"
    <g transform="translate($x 68)">
      <rect width="372" height="64" rx="9" fill="#302343" stroke="#60457e" stroke-opacity=".65"/>
      <text x="12" y="25" fill="#82d5ff" font-size="15" font-weight="700">$name</text>
      <text x="12" y="47" fill="#d2c2e0" font-size="12">$pc</text>
      <text x="360" y="32" text-anchor="end" fill="#f5effa" font-size="20" font-weight="700">$fps</text>
      <text x="360" y="50" text-anchor="end" fill="#c3b3d1" font-size="12">$note</text>
    </g>
"@)
}

$svg.Add(@"
    <text x="778" y="$($height - 18)" text-anchor="end" fill="#c3b3d1" font-size="12">$date</text>
  </g>
</svg>
"@)

$output = [IO.Path]::GetFullPath($OutPath)
[void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($output))
[IO.File]::WriteAllText($output, ($svg -join "`n") + "`n", [Text.UTF8Encoding]::new($false))
$output
