# Scores an A/B test folder (bench/README.md): FPS from VIrage or the scene's play log, and for each shot the
# flash, spikes and sharpness of the saved frames inside the test's region. Prints one short table,
# writes score.json and one compare-<shot>.png per shot (the middle frame of each variant side by
# side) into the folder. Reads only; exits by itself.
#
#   .\bench\Score-AbTest.ps1 -Folder <ab folder>     (default: the last test, from benchmarks\ab-last.json)
param(
    [string]$Folder,
    [switch]$Json
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

if (-not $Folder) {
    $last = Join-Path $env:LOCALAPPDATA 'Omega\benchmarks\ab-last.json'
    if (-not (Test-Path -LiteralPath $last)) { throw 'No A/B test has run yet: give -Folder.' }
    $Folder = (Get-Content -LiteralPath $last -Raw | ConvertFrom-Json).folder
}
$test = Get-Content -LiteralPath (Join-Path $Folder 'test.json') -Raw | ConvertFrom-Json
$region = if ($test.score -and $test.score.region) { [double[]]$test.score.region } else { [double[]](0, 0, 1, 1) }

Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public static class AbScore
{
    // sRGB-encoded values 0..1, as shown: the frames are the tone-mapped picture.
    public static float[] Load(string path, double[] region, out int w, out int h)
    {
        using (var bitmap = new Bitmap(path))
        {
            int x0 = (int)(region[0] * bitmap.Width), y0 = (int)(region[1] * bitmap.Height);
            int x1 = (int)(region[2] * bitmap.Width), y1 = (int)(region[3] * bitmap.Height);
            w = Math.Max(1, x1 - x0); h = Math.Max(1, y1 - y0);
            var data = bitmap.LockBits(new Rectangle(x0, y0, w, h), ImageLockMode.ReadOnly, PixelFormat.Format24bppRgb);
            var bytes = new byte[data.Stride * h];
            Marshal.Copy(data.Scan0, bytes, 0, bytes.Length);
            bitmap.UnlockBits(data);
            var rgb = new float[w * h * 3];
            for (int y = 0; y < h; y++)
                for (int x = 0; x < w * 3; x++)
                    rgb[y * w * 3 + x] = bytes[y * data.Stride + x] / 255f;
            return rgb;
        }
    }

    static float Luma(float[] f, int i) { return 0.0722f * f[i] + 0.7152f * f[i + 1] + 0.2126f * f[i + 2]; } // BGR

    // flash: RMS distance of each frame from the mean of the frames before and after (lower is steadier).
    // spikes: per mille of pixels brighter than both neighbours' mean by 0.15 or more, the single-frame flashes.
    // sharpness: mean luma step to the next pixel right and down (blur lowers it).
    public static double[] Score(string[] files, double[] region)
    {
        int w = 0, h = 0;
        var frames = new float[files.Length][];
        for (int n = 0; n < files.Length; n++) frames[n] = Load(files[n], region, out w, out h);
        double flash = 0, spikes = 0, sharp = 0;
        for (int n = 1; n + 1 < frames.Length; n++)
        {
            float[] a = frames[n - 1], b = frames[n], c = frames[n + 1];
            double sum = 0; long count = 0;
            for (int i = 0; i < b.Length; i += 3)
            {
                for (int k = 0; k < 3; k++) { double d = b[i + k] - 0.5 * (a[i + k] + c[i + k]); sum += d * d; }
                if (Luma(b, i) - 0.5 * (Luma(a, i) + Luma(c, i)) >= 0.15) count++;
            }
            flash += Math.Sqrt(sum / b.Length);
            spikes += 1000.0 * count / (b.Length / 3);
        }
        foreach (var f in frames)
        {
            double s = 0;
            for (int y = 0; y + 1 < h; y++)
                for (int x = 0; x + 1 < w; x++)
                {
                    int i = (y * w + x) * 3;
                    s += Math.Abs(Luma(f, i) - Luma(f, i + 3)) + Math.Abs(Luma(f, i) - Luma(f, i + w * 3));
                }
            sharp += s / Math.Max(1, (w - 1) * (h - 1));
        }
        int inner = Math.Max(1, frames.Length - 2);
        return new[] { flash / inner, spikes / inner, sharp / frames.Length };
    }

    // The middle frame of each variant side by side, at most 640 pixels wide each.
    public static void Compare(string[] files, string[] names, double[] region, string output)
    {
        var tiles = new Bitmap[files.Length];
        try
        {
            int tw = 0, th = 0;
            for (int n = 0; n < files.Length; n++)
                using (var full = new Bitmap(files[n]))
                {
                    var crop = new Rectangle((int)(region[0] * full.Width), (int)(region[1] * full.Height),
                        (int)((region[2] - region[0]) * full.Width), (int)((region[3] - region[1]) * full.Height));
                    double scale = Math.Min(1.0, 640.0 / crop.Width);
                    tw = (int)(crop.Width * scale); th = (int)(crop.Height * scale);
                    tiles[n] = new Bitmap(tw, th);
                    using (var g = Graphics.FromImage(tiles[n])) g.DrawImage(full, new Rectangle(0, 0, tw, th), crop, GraphicsUnit.Pixel);
                }
            using (var sheet = new Bitmap(tw * files.Length, th + 22))
            using (var g = Graphics.FromImage(sheet))
            using (var font = new Font("Segoe UI", 10f))
            {
                g.Clear(Color.Black);
                for (int n = 0; n < files.Length; n++)
                {
                    g.DrawImage(tiles[n], n * tw, 22);
                    g.DrawString(names[n], font, Brushes.White, n * tw + 4, 2);
                }
                sheet.Save(output, ImageFormat.Png);
            }
        }
        finally { foreach (var t in tiles) if (t != null) t.Dispose(); }
    }
}
'@

$ab = Get-Content -LiteralPath (Join-Path $Folder 'ab.json') -Raw | ConvertFrom-Json
$rows = @()
$middle = @{}
foreach ($run in $ab.runs) {
    $timed = if (!$test.scene) {
        $variant = Get-Content -LiteralPath (Join-Path $run.folder 'variant.json') -Raw | ConvertFrom-Json
        Get-ChildItem -LiteralPath (Join-Path $run.folder 'series') -Recurse -Filter 'run_*.json' -ErrorAction SilentlyContinue |
            Where-Object { $_.BaseName -match '^run_(\d+)$' -and [int]$Matches[1] -ne $variant.shotRun } |
            Sort-Object FullName | ForEach-Object { Get-Content -LiteralPath $_.FullName -Raw | ConvertFrom-Json } |
            Where-Object { -not $_.is_warmup_run }
    }
    $row = [ordered]@{
        variant = $run.variant; round = $run.round; status = $run.status
        runs = @($timed).Count; valid = @($timed | Where-Object valid).Count
    }
    if ($test.scene) {
        $row['runs'] = 1
        if ($run.status -ne 'complete') { $rows += [pscustomobject]$row; continue }
        $metrics = Get-Content -LiteralPath (Join-Path $run.folder 'scene-metrics.json') -Raw | ConvertFrom-Json
        $row['valid'] = 1
        $row['samples'] = $metrics.samples
        $row['avg_fps'] = [math]::Round($metrics.avg_fps, 1)
        $row['avg_ms'] = [math]::Round($metrics.avg_ms, 1)
    } elseif (@($timed).Count) {
        foreach ($k in 'avg_fps', 'low_1pct_avg_fps', 'p99_ms', 'hitches_50ms', 'vram_peak_mb', 'process_ram_peak_mb') {
            $row[$k] = [math]::Round((@($timed) | Measure-Object -Property $k -Average).Average, 1)
        }
        # Growth from run to run, for memory tests.
        $row['commit_mb_by_run'] = (@($timed) | ForEach-Object { [int]$_.commit_peak_mb }) -join '/'
        $row['invalid'] = (@($timed) | Where-Object { -not $_.valid } | ForEach-Object { $_.invalid_reason }) -join '; '

    }
    $shots = Join-Path $run.folder 'shots'
    foreach ($shot in $test.shots) {
        $dir = Join-Path $shots $shot.name
        $files = @(Get-ChildItem -LiteralPath $dir -Filter '*.png' -ErrorAction SilentlyContinue | Sort-Object Name | ForEach-Object FullName)
        if ($files.Count -lt 3 -or !(Test-Path -LiteralPath (Join-Path $dir 'frames.txt'))) { $row["$($shot.name)_flash"] = 'none'; continue }
        $s = [AbScore]::Score([string[]]$files, $region)
        $row["$($shot.name)_flash"] = [math]::Round($s[0] * 1000, 2)
        $row["$($shot.name)_spikes"] = [math]::Round($s[1], 3)
        $row["$($shot.name)_sharp"] = [math]::Round($s[2] * 1000, 2)
        # A frame the presenter skipped: the burst was not consecutive.
        $numbers = @(Get-Content -LiteralPath (Join-Path $dir 'frames.txt') | Where-Object { $_ -notmatch '^#' } | ForEach-Object { [long]($_ -split ' ')[1] })
        $gaps = 0; for ($i = 1; $i -lt $numbers.Count; $i++) { if ($numbers[$i] - $numbers[$i - 1] -ne 1) { $gaps++ } }
        $row["$($shot.name)_gaps"] = $gaps
        if (-not $middle.ContainsKey($shot.name)) { $middle[$shot.name] = @() }
        $middle[$shot.name] += , @("$($run.round)-$($run.variant)", $files[[int]($files.Count / 2)])
    }
    $rows += [pscustomobject]$row
}
foreach ($name in $middle.Keys) {
    $pairs = $middle[$name]
    [AbScore]::Compare([string[]]($pairs | ForEach-Object { $_[1] }), [string[]]($pairs | ForEach-Object { $_[0] }), $region,
        (Join-Path $Folder "compare-$name.png"))
}
$rows | ConvertTo-Json -Depth 3 | Set-Content -LiteralPath (Join-Path $Folder 'score.json') -Encoding utf8
if ($Json) { $rows | ConvertTo-Json -Depth 3; exit 0 }
# One table: a column per variant start, a row per number. Flash, spikes and sharpness are x1000 / per mille.
$names = @($rows[0].PSObject.Properties.Name | Where-Object { $_ -notin 'variant', 'round' })
$head = '| | ' + (($rows | ForEach-Object { "$($_.round)-$($_.variant)" }) -join ' | ') + ' |'
$head
'|---' * ($rows.Count + 1) + '|'
foreach ($n in $names) { "| $n | " + (($rows | ForEach-Object { $_.$n }) -join ' | ') + ' |' }
"Pictures: $((Get-ChildItem -LiteralPath $Folder -Filter 'compare-*.png' | ForEach-Object FullName) -join ', ')"
