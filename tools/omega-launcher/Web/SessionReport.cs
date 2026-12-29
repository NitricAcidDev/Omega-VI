using System.Globalization;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace OmegaLauncher.Web;

/// The graphics settings of one session, as words for the page ("Default" when the
/// runner's own value was left).
internal sealed record SessionSettings(string Console, string Output, string Upscaler, string RayTracing,
    string RayReconstruction, string RawReflections, string FrameGeneration, string NeuralRendering)
{
    internal (string Name, string Value)[] Rows() =>
    [
        ("Console profile", Console), ("Output resolution", Output), ("Upscaler", Upscaler),
        ("Ray tracing", RayTracing), ("Ray Reconstruction", RayReconstruction), ("Raw reflections", RawReflections),
        ("Frame generation", FrameGeneration), ("Neural Rendering", NeuralRendering),
    ];
}

/// What one switch cost or saved, measured by the runner while the game was played
/// (`larp_gpu::playtest`): it turns the switch off and on in turn and compares neighbouring
/// stretches of play. Milliseconds are a rendered frame's, on less off.
internal sealed record PlayTest(string Name, int Rounds, double Milliseconds, double Error, double OffFps, double OnFps, string Verdict);

/// One kept session. FPS figures are base FPS: the frames the game rendered and presented,
/// without the frames generated between them.
internal sealed record SessionReport(DateTimeOffset Start, long DurationSeconds, double GameplayMinutes,
    double AverageFps, double FrameTime99Ms, double SlowestFps, string Exit, string Runner,
    SessionSettings Settings, bool Partial, PlayTest[]? Tests = null)
{
    internal string Id => Start.ToString("O", CultureInfo.InvariantCulture);
}

/// What a play log says about a session. A null setting was not in the log.
internal sealed record SessionLogSummary(double GameplaySeconds, double AverageFps, double FrameTime99Ms,
    double SlowestFps, bool Partial, string? Output, string? Upscaler, string? RayTracing,
    string? RayReconstruction, string? RawReflections, string? FrameGeneration, string? NeuralRendering,
    PlayTest[] Tests)
{
    /// The log's facts over the saved choices: the log is what ran.
    internal SessionSettings Over(SessionSettings saved) => saved with
    {
        Output = Output ?? saved.Output,
        // The log names the upscaler only; the saved choice has its mode too.
        Upscaler = Upscaler is null || saved.Upscaler.StartsWith(Upscaler, StringComparison.OrdinalIgnoreCase) ? saved.Upscaler
            : saved.Upscaler.StartsWith("Default", StringComparison.Ordinal) ? Upscaler + saved.Upscaler["Default".Length..]
            : Upscaler,
        RayTracing = RayTracing ?? saved.RayTracing,
        RayReconstruction = RayReconstruction ?? saved.RayReconstruction,
        RawReflections = RawReflections ?? saved.RawReflections,
        FrameGeneration = FrameGeneration ?? saved.FrameGeneration,
        NeuralRendering = NeuralRendering ?? saved.NeuralRendering,
    };
}

/// Reads the runner's play log a line at a time. About every five seconds the runner writes
/// the times between the title's presents since the last such line ("times between presents
/// over N frames ... total interval T us"), then a line with the draws per frame. The presents
/// are counted once per title frame (host.rs, `Meter::frame`), also while frame generation
/// runs, so these are base frames.
///
/// A report counts as gameplay only when its draws per frame and the report's before are at
/// least GameplayDraws: logos and loading draw about 1 to 12 a frame, and the pause menu and
/// map held 60 FPS at up to about 1,200. Gameplay is mostly 1,400 to 8,000. Light gameplay
/// scenes under the limit are left out. Lines that do not parse are ignored.
internal sealed partial class SessionLogParser
{
    internal const int GameplayDraws = 1500;
    internal const double MinimumGameplaySeconds = 60;
    private const int BuildLineWithin = 200;

    [GeneratedRegex(@"larp_gpu::host:.*?times between presents over (\d+) frames:.*?99th (\d+(?:\.\d+)?),.*?total interval (\d+) us", RegexOptions.CultureInvariant)]
    private static partial Regex Intervals();
    [GeneratedRegex(@"larp_gpu::host:.*?\d+(?:\.\d+)? fps, \d+(?:\.\d+)? ms/frame.*?, (\d+) draws/frame", RegexOptions.CultureInvariant)]
    private static partial Regex Draws();
    [GeneratedRegex(@"DLSS: feature made render=(\d+x\d+) output=(\d+x\d+).*?ray_reconstruction=(true|false)", RegexOptions.CultureInvariant)]
    private static partial Regex Feature();
    [GeneratedRegex(@"upscaler: the title made its FidelityFX context upscaler=""([A-Za-z]+)""", RegexOptions.CultureInvariant)]
    private static partial Regex UpscalerMade();
    [GeneratedRegex(@"frame generation: on, \d+ generated to each frame of the title \((\d+x)\)", RegexOptions.CultureInvariant)]
    private static partial Regex GenerationOn();
    [GeneratedRegex(@"name=""([a-z0-9_-]{1,40})"" rounds=(\d+) .*?mean_ms=([+-]?\d+\.\d+) error_ms=(\d+\.\d+|inf) off_fps=(\d+\.\d+) on_fps=(\d+\.\d+) verdict=""([a-z ]{1,40})""", RegexOptions.CultureInvariant)]
    private static partial Regex TestRound();

    private readonly List<(int Frames, long Micros, double P99)> counted = [];
    /// Each line has the sum so far, so the last one of a name is its result.
    private readonly Dictionary<string, PlayTest> tests = new(StringComparer.Ordinal);
    private (int Frames, long Micros, double P99, DateTimeOffset At)? pending;
    private int previousDraws;
    private int lines;
    private bool buildSeen, dropped;
    private string? output, upscaler, rayTracing, reconstruction, raw, generation, neural;

    internal void Add(string line)
    {
        lines++;
        if (lines <= BuildLineWithin && line.Contains(" omega: ", StringComparison.Ordinal) &&
            line.Contains("build version=", StringComparison.Ordinal)) buildSeen = true;
        if (line.StartsWith("[logging: dropped ", StringComparison.Ordinal)) dropped = true;
        if (line.Contains("larp_gpu::host:", StringComparison.Ordinal)) Meter(line);
        else if (line.Contains("play test: round", StringComparison.Ordinal)) Test(line);
        else if (line.Contains("larp_gpu::", StringComparison.Ordinal) || line.Contains("omega::", StringComparison.Ordinal))
            Fact(line);
    }

    private void Meter(string line)
    {
        int space = line.IndexOf(' ');
        if (space <= 0 || !DateTimeOffset.TryParse(line.AsSpan(0, space), CultureInfo.InvariantCulture,
                DateTimeStyles.AssumeUniversal, out var at)) return;
        var match = Intervals().Match(line);
        if (match.Success)
        {
            pending = int.TryParse(match.Groups[1].Value, NumberStyles.None, CultureInfo.InvariantCulture, out int frames) &&
                long.TryParse(match.Groups[3].Value, NumberStyles.None, CultureInfo.InvariantCulture, out long micros) &&
                double.TryParse(match.Groups[2].Value, NumberStyles.AllowDecimalPoint, CultureInfo.InvariantCulture, out double p99) &&
                frames is > 0 and < 1_000_000 && micros >= frames * 500L && p99 is > 0 and < 100_000
                ? (frames, micros, p99, at) : null;
            return;
        }
        match = Draws().Match(line);
        if (!match.Success ||
            !int.TryParse(match.Groups[1].Value, NumberStyles.None, CultureInfo.InvariantCulture, out int draws)) return;
        // The two lines of one report are written together.
        if (pending is { } report && (at - report.At).Duration() < TimeSpan.FromSeconds(2) &&
            draws >= GameplayDraws && previousDraws >= GameplayDraws)
            counted.Add((report.Frames, report.Micros, report.P99));
        pending = null;
        previousDraws = draws;
    }

    private void Test(string line)
    {
        var match = TestRound().Match(line);
        if (!match.Success) return;
        var c = CultureInfo.InvariantCulture;
        double Number(int group) => double.TryParse(match.Groups[group].Value, NumberStyles.Float, c, out double value) ? value : 0;
        if (int.TryParse(match.Groups[2].Value, NumberStyles.None, c, out int rounds))
            tests[match.Groups[1].Value] = new(match.Groups[1].Value, rounds, Number(3), Number(4), Number(5), Number(6),
                match.Groups[7].Value);
    }

    private void Fact(string line)
    {
        Match match;
        if ((match = Feature().Match(line)).Success)
        {
            output = match.Groups[2].Value;
            upscaler = "DLSS";
            reconstruction = match.Groups[3].Value == "true" ? "On" : "Off";
        }
        else if ((match = UpscalerMade().Match(line)).Success) upscaler = match.Groups[1].Value;
        else if ((match = GenerationOn().Match(line)).Success) generation = match.Groups[1].Value;
        else if (line.Contains("frame generation: off; the title's frames", StringComparison.Ordinal)) generation = "Off";
        else if (line.Contains("DLSS: switched denoiser", StringComparison.Ordinal))
            reconstruction = line.Contains("to=\"Ray Reconstruction\"", StringComparison.Ordinal) ? "On" : "Off";
        else if (line.Contains("host ray tracing: on,", StringComparison.Ordinal)) rayTracing = "Hardware";
        else if (line.Contains("host ray tracing: off,", StringComparison.Ordinal)) rayTracing = "Off";
        else if (line.Contains("raw reflections: Omega's reflection tuning is left out", StringComparison.Ordinal)) raw = "On";
        else if (line.Contains("raw reflections: off for the rest of this run", StringComparison.Ordinal)) raw = "Off";
        else if (line.Contains("DLSS neural rendering: feature made", StringComparison.Ordinal)) neural = "On";
        else if (line.Contains("DLSS neural rendering: off", StringComparison.Ordinal)) neural = "Off";
    }

    /// Null with under a minute of gameplay: too little to report.
    internal SessionLogSummary? Result()
    {
        long frames = 0, micros = 0;
        double slowest = double.MaxValue;
        foreach (var interval in counted)
        {
            frames += interval.Frames;
            micros += interval.Micros;
            slowest = Math.Min(slowest, interval.Frames * 1e6 / interval.Micros);
        }
        if (micros < MinimumGameplaySeconds * 1e6) return null;
        // The middle of the reports' 99th percentiles, each weighted by its frames.
        long seen = 0;
        double p99 = 0;
        foreach (var interval in counted.OrderBy(i => i.P99))
        {
            seen += interval.Frames;
            p99 = interval.P99;
            if (seen * 2 >= frames) break;
        }
        return new(micros / 1e6, frames * 1e6 / micros, p99, slowest, !buildSeen || dropped,
            output, upscaler, rayTracing, reconstruction, raw, generation, neural,
            [.. tests.Values.OrderBy(t => t.Milliseconds)]);
    }

    internal static SessionLogSummary? Read(string path)
    {
        var parser = new SessionLogParser();
        using var stream = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
        using var reader = new StreamReader(stream);
        while (reader.ReadLine() is { } line) parser.Add(line);
        return parser.Result();
    }
}

/// The newest sessions, newest first, in one JSON file.
internal static class SessionHistory
{
    internal const int Kept = 100;
    private static readonly object Gate = new();

    internal static SessionReport[] Load(string path)
    {
        lock (Gate)
        {
            try
            {
                if (!File.Exists(path)) return [];
                var list = JsonSerializer.Deserialize<SessionReport?[]>(File.ReadAllText(path));
                return list is null ? [] : [.. list.OfType<SessionReport>().Where(r => r.Settings is not null).Take(Kept)];
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException) { return []; }
        }
    }

    internal static void Add(string path, SessionReport report)
    {
        lock (Gate)
        {
            SessionReport[] next = [report, .. Load(path).Take(Kept - 1)];
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            string staged = path + "." + Guid.NewGuid().ToString("N") + ".tmp";
            try
            {
                File.WriteAllText(staged, JsonSerializer.Serialize(next));
                File.Move(staged, path, overwrite: true);
            }
            finally { File.Delete(staged); }
        }
    }

    internal static void Clear(string path)
    {
        lock (Gate) File.Delete(path);
    }

    internal static string Text(IEnumerable<SessionReport> reports)
    {
        var text = new StringBuilder("Omega VI session report (base FPS: generated frames are not counted)\n");
        foreach (var r in reports)
        {
            var c = CultureInfo.InvariantCulture;
            text.Append('\n').Append(r.Start.ToLocalTime().ToString("d MMM yyyy, HH:mm", c)).Append('\n');
            text.Append(c, $"Runner: {r.Runner}\n");
            text.Append(c, $"Session: {r.DurationSeconds / 60.0:0} min, gameplay counted: {r.GameplayMinutes:0.0} min\n");
            text.Append(c, $"Average base FPS: {r.AverageFps:0.0}\n");
            text.Append(c, $"99th percentile frame time (typical): {r.FrameTime99Ms:0.0} ms\n");
            text.Append(c, $"Slowest interval: {r.SlowestFps:0.0} FPS\n");
            text.Append(c, $"Exit: {r.Exit}\n");
            foreach (var (name, value) in r.Settings.Rows()) text.Append(c, $"{name}: {value}\n");
            foreach (var t in r.Tests ?? [])
                text.Append(c, $"Measured while playing, {t.Name}: {t.Milliseconds:+0.00;-0.00} ms a frame on against off (+/- {t.Error:0.00}, {t.Rounds} rounds, {t.OffFps:0.0} to {t.OnFps:0.0} FPS), {t.Verdict}\n");
            if (r.Partial) text.Append("The log was incomplete: this covers only part of the session.\n");
        }
        return text.ToString();
    }
}
