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

    private int shaderDone, shaderTotal;
    private DateTime shaderStarted;
    private string shaderRunner = "";
    /// (time, pipelines done) over the last few seconds, for the speed.
    private readonly Queue<(DateTime When, int Done)> shaderSamples = new();

    private sealed record WarmupRun(DateTime When, string Runner, int Pipelines, int Total, double Seconds,
        string Result, int? ShadersCached = null, int? ShadersFailed = null);

    private static readonly string DarnerLogs = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "darner", "logs");
    private static readonly string DarnerProgressFile = Path.Combine(DarnerLogs, "warm-up.json");
    private static readonly string DarnerWarmupLog = DarnerProgressFile + ".log";

    /// The warm-up runs on the Darner runner, which reports through warm-up.json.
    private bool shaderDarner;
    private double? darnerSpeed, darnerLeft;
    private string? darnerProgressState;

    /// Darner's warm-up.json (format 1): state, step of steps, stepName, done, total,
    /// perSecond, secondsLeft, updatedAt. A file older than this run is ignored.
    private void ReadDarnerProgress()
    {
        try
        {
            if (File.GetLastWriteTime(DarnerProgressFile) < shaderStarted) return;
            if (System.Text.Json.Nodes.JsonNode.Parse(File.ReadAllText(DarnerProgressFile)) is not System.Text.Json.Nodes.JsonObject p) return;
            int Int(string key) => p[key] is { } v && v.GetValueKind() == JsonValueKind.Number ? (int)v.GetValue<double>() : 0;
            double? Num(string key) => p[key] is { } v && v.GetValueKind() == JsonValueKind.Number ? v.GetValue<double>() : null;
            int done = Int("done"), total = Int("total"), step = Int("step"), steps = Int("steps");
            string name = p["stepName"]?.GetValue<string>() ?? "";
            darnerProgressState = p["state"]?.GetValue<string>();
            if (total != shaderTotal) shaderSamples.Clear();
            shaderDone = done;
            shaderTotal = total;
            SetShaderProgress(done, total);
            darnerSpeed = Num("perSecond");
            darnerLeft = Num("secondsLeft");
            if (name.Length > 0)
                shaderText = steps > 0 && step > 0 ? $"{name} · step {step} of {steps}" : name;
            if (total > 0)
                shaderCounts = $"{done:N0} / {total:N0}";
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException or InvalidOperationException or FormatException) { }
    }

    /// Asks Darner to stop (it keeps what it has built). False when the file could not be made.
    private static bool DarnerCancel()
    {
        try
        {
            Directory.CreateDirectory(DarnerLogs);
            File.Create(DarnerProgressFile + ".cancel").Dispose();
            return true;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return false; }
    }

    private void WarmupStarted(Settings s)
    {
        shaderDarner = UsesDarner(s);
        darnerSpeed = darnerLeft = null;
        darnerProgressState = null;
        // A cancel left from a run that ended first must not stop this one.
        if (shaderDarner)
            try { File.Delete(DarnerProgressFile + ".cancel"); }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        shaderDone = shaderTotal = 0;
        shaderSamples.Clear();
        shaderStarted = DateTime.Now;
        string runner = UsesDarner(s) ? "Darner runner" : "NVIDIA runner";
        shaderRunner = BuiltVersion is null ? runner : $"{runner} · Omega v{BuiltVersion}";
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
        var runs = ReadWarmupRuns();
        runs.Insert(0, new WarmupRun(shaderStarted, shaderRunner, shaderDone, shaderTotal,
            (DateTime.Now - shaderStarted).TotalSeconds, result, cached, failed));
        try
        {
            Directory.CreateDirectory(StateDir);
            File.WriteAllText(WarmupRunsFile, JsonSerializer.Serialize(runs.Take(KeptRuns).ToList()));
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
    }

    private (int? Cached, int? Failed) WarmupShaderTotals()
    {
        string log = shaderDarner ? DarnerWarmupLog : Path.Combine(StateDir, "shader-stdout.log");
        try
        {
            if (File.GetLastWriteTime(log) < shaderStarted) return (null, null);
            foreach (string line in File.ReadLines(log))
            {
                var match = Regex.Match(line, @"^(\d+) shaders in the cache(?:, (\d+) do not translate)?, \d+ s$");
                if (match.Success)
                    return (Number(match.Groups[1].Value), match.Groups[2].Success ? Number(match.Groups[2].Value) : 0);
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
        double speed = !running ? 0 : shaderDarner ? darnerSpeed ?? 0 : WarmupSpeed();
        double? left = !running ? null : shaderDarner ? darnerLeft
            : speed > 0 && shaderTotal > shaderDone ? (shaderTotal - shaderDone) / speed : null;
        return new
        {
            running,
            done = shaderDone,
            total = shaderTotal,
            speed = Math.Round(speed, 1),
            left,
            elapsed = running ? (DateTime.Now - shaderStarted).TotalSeconds : 0,
            freeRam = FreeMemoryBytes(),
            runner = running ? shaderRunner : (UsesDarner(settings) ? "Darner runner" : "NVIDIA runner"),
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
