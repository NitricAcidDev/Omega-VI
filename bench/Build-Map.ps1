# Lays a survey's pictures (bench\New-AbTrack.ps1 -Kind Survey) out as one map: a tile a cell, north
# up, each labelled with its centre in world metres, so a model can look at one picture and choose a
# place. The map stays beside the survey's results, outside the repository (it shows the title).
#
#   .\bench\Build-Map.ps1 [-Folder <survey ab folder>] [-Tile 256]
param([string]$Folder, [int]$Tile = 256)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
if (-not $Folder) {
    $Folder = (Get-Content -LiteralPath (Join-Path $env:LOCALAPPDATA 'Omega\benchmarks\ab-last.json') -Raw | ConvertFrom-Json).folder
}
$test = Get-Content -LiteralPath (Join-Path $Folder 'test.json') -Raw | ConvertFrom-Json
if (-not $test.survey) { throw "$Folder is not a survey." }
$n = [int]$test.survey.columns
$run = (Get-Content -LiteralPath (Join-Path $Folder 'ab.json') -Raw | ConvertFrom-Json).runs[0].folder
$map = New-Object Drawing.Bitmap ($n * $Tile), ($n * $Tile)
$g = [Drawing.Graphics]::FromImage($map)
$font = New-Object Drawing.Font 'Segoe UI', 8
$g.Clear([Drawing.Color]::Black)
$index = @()
foreach ($shot in $test.shots) {
    if ($shot.name -notmatch '^c_(\d+)_(\d+)$') { continue }
    $col = [int]$Matches[1]; $row = [int]$Matches[2]
    $files = @(Get-ChildItem -LiteralPath (Join-Path $run "shots\$($shot.name)") -Filter '*.png' -ErrorAction SilentlyContinue | Sort-Object Name)
    if ($files) {
        $image = [Drawing.Image]::FromFile($files[[int]($files.Count / 2)].FullName)
        try {
            # The middle square of the picture is the cell under the camera.
            $side = [math]::Min($image.Width, $image.Height)
            $source = New-Object Drawing.Rectangle ([int](($image.Width - $side) / 2)), ([int](($image.Height - $side) / 2)), $side, $side
            $g.DrawImage($image, (New-Object Drawing.Rectangle ($col * $Tile), ($row * $Tile), $Tile, $Tile), $source, [Drawing.GraphicsUnit]::Pixel)
        } finally { $image.Dispose() }
    }
    $g.DrawRectangle([Drawing.Pens]::DimGray, $col * $Tile, $row * $Tile, $Tile - 1, $Tile - 1)
    $g.DrawString("$([int]$shot.x), $([int]$shot.y)", $font, [Drawing.Brushes]::Yellow, $col * $Tile + 3, $row * $Tile + 3)
    $index += [ordered]@{ cell = $shot.name; x = $shot.x; y = $shot.y; picture = [bool]$files }
}
$out = Join-Path $Folder 'map.png'
$map.Save($out, [Drawing.Imaging.ImageFormat]::Png)
$g.Dispose(); $map.Dispose()
[IO.File]::WriteAllText((Join-Path $Folder 'map.json'), ($index | ConvertTo-Json), [Text.UTF8Encoding]::new($false))
"Map: $out ($(@($index | Where-Object picture).Count) of $($index.Count) cells)"
