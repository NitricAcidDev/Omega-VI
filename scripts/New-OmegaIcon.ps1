# Writes a 256x256 PNG and its Windows icon. With no image supplied, draw the launcher's icon.
param(
    [Parameter(Mandatory)][string]$Folder,
    [string]$ImagePath
)
$ErrorActionPreference = 'Stop'
$null = New-Item -ItemType Directory -Path $Folder -Force
$png = Join-Path $Folder 'launcher.png'
if ($ImagePath) {
    Copy-Item -LiteralPath $ImagePath -Destination $png -Force
} else {
    Add-Type -AssemblyName System.Drawing
    $bitmap = [Drawing.Bitmap]::new(256, 256)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $graphics.SmoothingMode = [Drawing.Drawing2D.SmoothingMode]::AntiAlias
    # A rounded tile.
    $tile = [Drawing.Drawing2D.GraphicsPath]::new()
    $tile.AddArc(6, 6, 116, 116, 180, 90)
    $tile.AddArc(134, 6, 116, 116, 270, 90)
    $tile.AddArc(134, 134, 116, 116, 0, 90)
    $tile.AddArc(6, 134, 116, 116, 90, 90)
    $tile.CloseFigure()
    $background = [Drawing.Drawing2D.LinearGradientBrush]::new(
        [Drawing.Rectangle]::new(0, 0, 256, 256),
        [Drawing.Color]::FromArgb(255, 82, 140), [Drawing.Color]::FromArgb(82, 34, 190), 60)
    $blend = [Drawing.Drawing2D.ColorBlend]::new(3)
    $blend.Colors = [Drawing.Color[]]@(
        [Drawing.Color]::FromArgb(255, 92, 134), [Drawing.Color]::FromArgb(178, 52, 224), [Drawing.Color]::FromArgb(78, 34, 180))
    $blend.Positions = [single[]]@(0, 0.5, 1)
    $background.InterpolationColors = $blend
    $glyph = [Drawing.Drawing2D.GraphicsPath]::new()
    $slant = [Drawing.Drawing2D.Matrix]::new()
    $center = [Drawing.Drawing2D.Matrix]::new()
    $face = [Drawing.FontFamily]::new('Segoe UI')
    try {
        $graphics.FillPath($background, $tile)
        $glyph.AddString([string][char]0x03A9, $face, [int][Drawing.FontStyle]::Bold,
            196, [Drawing.PointF]::Empty, [Drawing.StringFormat]::GenericTypographic)
        # Lean it like the launcher's italic headings.
        $slant.Shear(-0.18, 0)
        $glyph.Transform($slant)
        $bounds = $glyph.GetBounds()
        $center.Translate(128 - $bounds.X - $bounds.Width / 2, 128 - $bounds.Y - $bounds.Height / 2)
        $glyph.Transform($center)
        $graphics.FillPath([Drawing.Brushes]::White, $glyph)
        $bitmap.Save($png, [Drawing.Imaging.ImageFormat]::Png)
    } finally {
        $face.Dispose()
        $center.Dispose()
        $slant.Dispose()
        $glyph.Dispose()
        $background.Dispose()
        $tile.Dispose()
        $graphics.Dispose()
        $bitmap.Dispose()
    }
}
$art = [IO.File]::ReadAllBytes($png)
# ICO directory for one 256x256 PNG-encoded image.
$bytes = [IO.MemoryStream]::new()
$writer = [IO.BinaryWriter]::new($bytes)
try {
    $writer.Write([uint16]0)
    $writer.Write([uint16]1)
    $writer.Write([uint16]1)
    $writer.Write([uint32]0)
    $writer.Write([uint16]1)
    $writer.Write([uint16]32)
    $writer.Write([uint32]$art.Length)
    $writer.Write([uint32]22)
    $writer.Write($art)
    [IO.File]::WriteAllBytes((Join-Path $Folder 'omega.ico'), $bytes.ToArray())
} finally {
    $writer.Dispose()
}
