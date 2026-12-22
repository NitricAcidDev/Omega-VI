using System.Runtime.InteropServices;
using System.Text.Json;
using System.Text.RegularExpressions;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// The Warm-up page: speed, time left, free memory and the recent runs of the
/// shader preparation (which runs hidden, with its output in the logs folder).
internal sealed partial class Backend
{
    private static readonly string WarmupRunsFile = Path.Combine(StateDir, "warmup-runs.json");
    private const int KeptRuns = 20;
    private static string DeferredShaderCache => Path.Combine(StateDir, "shader-cache-notice.txt");
    private int? warmingShaderRevision;

    private static int? ShaderCacheNotice(string? runner)
    {
        if (runner is null || Environment.GetEnvironmentVariable("OMEGA_SHADER_WARMUP_NOTICE") == "0" ||
            RunnerPackage.ReadShaderCacheBuild(runner) is not { ShaderCacheUpdate: true, ShaderCacheRevision: > 0 } cache)
            return null;
        try
        {
            if (File.Exists(DeferredShaderCache) && int.TryParse(File.ReadAllText(DeferredShaderCache), out int revision) &&
                revision >= cache.ShaderCacheRevision) return null;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        return cache.ShaderCacheRevision;
    }

    private object? DeferShaderCacheNotice()
    {
        if (ShaderCacheNotice(PreviewRunnerExe()) is not { } revision) return null;
        if (!SaveShaderCacheChoice(revision)) return new { toast = "Could not save your warm-up choice." };
        PushState();
        return null;
    }

    private static bool SaveShaderCacheChoice(int revision)
    {
        try
        {
            Directory.CreateDirectory(StateDir);
            File.WriteAllText(DeferredShaderCache, revision.ToString(System.Globalization.CultureInfo.InvariantCulture));
            return true;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return false; }
    }

    private int shaderDone, shaderTotal;
    private DateTime shaderStarted;
    private string shaderRunner = "";
    /// (time, pipelines done) over the last few seconds, for the speed.
    private readonly Queue<(DateTime When, int Done)> shaderSamples = new();

    private sealed record WarmupRun(DateTime When, string Runner, int Pipelines, int Total, double Seconds,
        string Result, int? ShadersCached = null, int? ShadersFailed = null, bool Preview = false);

    private void WarmupStarted(int? shaderCacheRevision)
    {
        warmingShaderRevision = shaderCacheRevision;
        shaderDone = shaderTotal = 0;
        shaderSamples.Clear();
        shaderStarted = DateTime.Now;
        shaderRunner = "Omega Runner NG";
    }

    private void WarmupCounted(int done, int total)
    {
        if (total != shaderTotal) shaderSamples.Clear();
        shaderDone = done;
        shaderTotal = total;
        DateTime now = DateTime.UtcNow;
        shaderSamples.Enqueue((now, done));
        while (shaderSamples.Count > 2 && now - shaderSamples.Peek().When > TimeSpan.FromSeconds(15))
            shaderSamples.Dequeue();
    }

    /// Pipelines a second over the last seconds, or 0 before there is enough to tell.
    private double WarmupSpeed()
    {
        if (shaderSamples.Count < 2) return 0;
        var first = shaderSamples.Peek();
        var last = shaderSamples.Last();
        double seconds = (last.When - first.When).TotalSeconds;
        return seconds < 1 || last.Done <= first.Done ? 0 : (last.Done - first.Done) / seconds;
    }

    private void WarmupFinished(string result)
    {
        var (cached, failed) = WarmupShaderTotals();
        if (result == "Done" && cached is null)
            result = shaderTotal == 0 ? "No shaders" : "Summary unavailable";
        if (result == "Done" && cached is > 0 && warmingShaderRevision is { } revision &&
            ShaderCacheNotice(PreviewRunnerExe()) == revision)
            SaveShaderCacheChoice(revision);
        warmingShaderRevision = null;
        var runs = ReadWarmupRuns();
        runs.Insert(0, new WarmupRun(shaderStarted, shaderRunner, shaderDone, shaderTotal,
            (DateTime.Now - shaderStarted).TotalSeconds, result, cached, failed, Preview: true));
        try
        {
            Directory.CreateDirectory(StateDir);
            File.WriteAllText(WarmupRunsFile, JsonSerializer.Serialize(runs.Take(KeptRuns).ToList()));
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
    }

    private static string WarmupLog => Path.Combine(StateDir, "shader-stdout.log");

    private (int? Cached, int? Failed) WarmupShaderTotals()
    {
        string log = WarmupLog;
        try
        {
            if (File.GetLastWriteTime(log) < shaderStarted) return (null, null);
            // The launcher still holds shader-stdout.log open for writing here (TrackShaders
            // disposes its writer after the run), so read it with write sharing: File.ReadLines
            // failed with a sharing violation and every Runner NG run showed "Summary unavailable".
            using var reader = new StreamReader(new FileStream(log, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete));
            while (reader.ReadLine() is { } line)
            {
                var summary = Regex.Match(line, @"^prepared\s+(\d+)/(\d+) shaders \(\d+ cached, \d+ newly translated, (\d+) pipelines, (\d+) skipped\)");
                if (!summary.Success) continue;
                shaderTotal = Number(summary.Groups[2].Value);
                shaderDone = Number(summary.Groups[3].Value);
                return (Number(summary.Groups[1].Value), Number(summary.Groups[4].Value));
            }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        return (null, null);
    }

    private static List<WarmupRun> ReadWarmupRuns()
    {
        try { return JsonSerializer.Deserialize<List<WarmupRun>>(File.ReadAllText(WarmupRunsFile)) ?? []; }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException or NotSupportedException) { return []; }
    }

    private object WarmupState()
    {
        bool running = shaderProcess is not null;
        double speed = !running ? 0 : WarmupSpeed();
        double? left = running && speed > 0 && shaderTotal > shaderDone ? (shaderTotal - shaderDone) / speed : null;
        return new
        {
            running,
            done = shaderDone,
            total = shaderTotal,
            speed = Math.Round(speed, 1),
            left,
            elapsed = running ? (DateTime.Now - shaderStarted).TotalSeconds : 0,
            freeRam = FreeMemoryBytes(),
            runner = running ? shaderRunner : "Omega Runner NG",
            game = string.IsNullOrWhiteSpace(settings.Folder) ? "" : Path.GetFileName(settings.Folder.TrimEnd('\\', '/')),
            runs = ReadWarmupRuns().Select(r => new
            {
                when = r.When.ToString("dd MMM HH:mm"),
                r.Runner,
                r.Pipelines,
                r.Total,
                took = Took(r.Seconds),
                r.Result,
                r.ShadersCached,
                r.ShadersFailed,
                r.Preview,
            }),
        };
    }

    private static string Took(double seconds) =>
        seconds < 60 ? $"{seconds:0}s" : seconds < 3600 ? $"{(int)seconds / 60}m {(int)seconds % 60:00}s" : $"{(int)seconds / 3600}h {(int)seconds / 60 % 60:00}m";

    [StructLayout(LayoutKind.Sequential)]
    private struct MemoryStatus
    {
        public uint Length, Load;
        public ulong TotalPhys, AvailPhys, TotalPageFile, AvailPageFile, TotalVirtual, AvailVirtual, AvailExtendedVirtual;
    }

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool GlobalMemoryStatusEx(ref MemoryStatus status);

    private static ulong FreeMemoryBytes()
    {
        var status = new MemoryStatus { Length = (uint)Marshal.SizeOf<MemoryStatus>() };
        return GlobalMemoryStatusEx(ref status) ? status.AvailPhys : 0;
    }
}
