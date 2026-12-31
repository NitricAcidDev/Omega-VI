using System.Diagnostics;
using System.Globalization;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;

namespace OmegaLauncher.Web;

/// A/B tests (bench/README.md). A test file names a VIrage track beside it and what each variant
/// changes: settings in the run's own graphics file, variables, and the runner folder. The launcher,
/// started with `--ab-test <test.json> [--variants a,b] [--out <folder>]`, runs every variant as a
/// benchmark, alternating their order each round, and closes. With shots in the test, each start ends
/// with one more measured run in which the runner saves bursts of frames (OMEGA_SHOTS_FILE), so the
/// runs that are timed stay capture-free. bench/score.py turns the folder into a short table.
internal sealed partial class Backend
{
    private Task? benchmarkRun;

    internal sealed record AbShot(string Name, double At, int Count);

    internal sealed record AbVariant(string Name, Dictionary<string, string> Settings, Dictionary<string, string> Env, string? Runner);

    internal sealed record AbTest(string Name, string Track, int Runs, int Starts, bool WarmUp, bool Uncapped,
        Dictionary<string, string> Settings, Dictionary<string, string> Env, AbVariant[] Variants, AbShot[] Shots, string? Scene);

    /// What one benchmark start of a test changes. ShotRun is the measured run that saves frames, 0 for none.
    internal sealed record AbRun(string Folder, string Variant, Dictionary<string, string> Settings,
        Dictionary<string, string> Env, string? Runner, AbShot[] Shots, int ShotRun, string? Scene);

    private static readonly Regex AbName = new("^[a-z0-9][a-z0-9_-]{0,47}$");

    internal static string AbLastFile => Path.Combine(BenchmarksFolder, "ab-last.json");

    internal static AbTest ReadAbTest(string file)
    {
        var root = JsonNode.Parse(File.ReadAllText(file)) as JsonObject ?? throw new InvalidDataException("The test is not a JSON object.");
        string Text(JsonObject o, string key, string? fallback = null) =>
            o[key]?.GetValue<string>() ?? fallback ?? throw new InvalidDataException($"The test has no \"{key}\".");
        Dictionary<string, string> Map(JsonObject o, string key)
        {
            var map = new Dictionary<string, string>(StringComparer.Ordinal);
            if (o[key] is JsonObject values)
                foreach (var (name, value) in values)
                    map[name] = value switch
                    {
                        JsonValue v when v.TryGetValue(out string? s) => s,
                        JsonValue v when v.TryGetValue(out bool b) => b ? "on" : "off",
                        JsonValue v => v.ToJsonString(),
                        _ => throw new InvalidDataException($"\"{key}.{name}\" is not a value."),
                    };
            return map;
        }
        string Named(string name, string what) => AbName.IsMatch(name) ? name
            : throw new InvalidDataException($"{what} \"{name}\": use lower-case letters, digits, - and _.");
        int Number(string key, int fallback, int least, int most)
        {
            int value = root[key]?.GetValue<int>() ?? fallback;
            return value >= least && value <= most ? value : throw new InvalidDataException($"\"{key}\" is {least} to {most}.");
        }
        var variants = (root["variants"] as JsonArray ?? throw new InvalidDataException("The test has no \"variants\"."))
            .Select(node => node as JsonObject ?? throw new InvalidDataException("A variant is not an object."))
            .Select(v => new AbVariant(Named(Text(v, "name"), "Variant"), Map(v, "settings"), Map(v, "env"), v["runner"]?.GetValue<string>()))
            .ToArray();
        if (variants.Length is < 1 or > 6 || variants.DistinctBy(v => v.Name).Count() != variants.Length)
            throw new InvalidDataException("A test has one to six variants, each with its own name.");
        var shots = (root["shots"] as JsonArray ?? [])
            .Select(node => node as JsonObject ?? throw new InvalidDataException("A shot is not an object."))
            .Select(s => new AbShot(Named(Text(s, "name"), "Shot"), s["at"]?.GetValue<double>() ?? 0, s["count"]?.GetValue<int>() ?? 16))
            .ToArray();
        if (shots.Any(s => s.Count is < 3 or > 48 || s.At < 0) || shots.DistinctBy(s => s.Name).Count() != shots.Length)
            throw new InvalidDataException("Each shot has its own name, \"at\" seconds into the route and 3 to 48 frames.");
        // A file beside the test, or one of VIrage's own: "virage:tracks/zones/fast-drive.toml".
        string track = Text(root, "track");
        string own = track.StartsWith("virage:", StringComparison.Ordinal) ? track["virage:".Length..] : "";
        bool fine = own.Length > 0
            ? !own.Contains("..", StringComparison.Ordinal) && !Path.IsPathRooted(own)
            : Path.GetFileName(track) == track;
        if (!fine || !track.EndsWith(".toml", StringComparison.OrdinalIgnoreCase))
            throw new InvalidDataException("\"track\" is a .toml file beside the test, or virage:<a track below VIrage's mods folder>.");
        int runs = Number("runs", 2, 0, 10);
        if (runs == 0 && shots.Length == 0) throw new InvalidDataException("A test with no timed run needs shots.");
        return new AbTest(Named(Text(root, "name"), "Test"), track, runs, Number("starts", 1, 1, 5),
            root["warmUp"]?.GetValue<bool>() ?? true, root["uncapped"]?.GetValue<bool>() ?? false,
            Map(root, "settings"), Map(root, "env"), variants, shots,
            root["scene"]?.GetValue<string>() is { } scene ? Named(scene, "Scene") : null);
    }

    /// Runs the test's variants one after another. 0: every start finished; 1: one did not; 2: none ran.
    internal async Task<int> RunAbTest(string file, string? only, string? outFolder)
    {
        string folder = "";
        var runs = new JsonArray();
        int code = 2;
        string message = "";
        try
        {
            AbTest test = ReadAbTest(file);
            if (!VirageInstalled) throw new InvalidOperationException("VIrage is not installed: Benchmark page, Install.");
            string[] wanted = only?.Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries) ?? [];
            var variants = test.Variants.Where(v => wanted.Length == 0 || wanted.Contains(v.Name)).ToArray();
            if (variants.Length == 0) throw new InvalidDataException("No variant of the test has those names.");
            folder = Path.GetFullPath(outFolder ?? Path.Combine(BenchmarksFolder,
                $"ab-{DateTime.UtcNow.ToString("yyyyMMdd-HHmmss", CultureInfo.InvariantCulture)}-{test.Name}"));
            Directory.CreateDirectory(folder);
            bool virage = test.Track.StartsWith("virage:", StringComparison.Ordinal);
            // VIrage reads tracks below its own folder: one beside the test is copied there.
            string route = virage ? test.Track["virage:".Length..] : $"tracks/ab/{test.Name}.toml";
            string source = virage ? Path.Combine(VirageMods, route.Replace('/', Path.DirectorySeparatorChar))
                : Path.Combine(Path.GetDirectoryName(Path.GetFullPath(file))!, test.Track);
            if (!File.Exists(source)) throw new FileNotFoundException($"No track at {source}.");
            File.Copy(file, Path.Combine(folder, "test.json"), overwrite: true);
            File.Copy(source, Path.Combine(folder, "track.toml"), overwrite: true);
            if (!virage)
            {
                Directory.CreateDirectory(Path.Combine(VirageMods, "tracks", "ab"));
                File.Copy(source, Path.Combine(VirageMods, "tracks", "ab", test.Name + ".toml"), overwrite: true);
            }
            int measured = test.Runs + (test.Shots.Length > 0 ? 1 : 0);
            code = 0;
            for (int round = 0; round < test.Starts && code == 0; round++)
                foreach (var variant in round % 2 == 0 ? variants : variants.Reverse())
                {
                    string run = Path.Combine(folder, $"{round + 1}-{variant.Name}");
                    var ab = new AbRun(run, variant.Name, Merge(test.Settings, variant.Settings), Merge(test.Env, variant.Env),
                        variant.Runner, test.Shots, test.Shots.Length > 0 ? measured : 0, test.Scene);
                    benchmarkRun = null;
                    object? refused = LaunchPreview(shadersOnly: false, benchmark:
                        new BenchmarkPlan("ab-" + test.Name, route, $"{test.Name} / {variant.Name}", measured, test.WarmUp,
                            test.Uncapped, Ab: ab));
                    string status = "refused", said = refused is null ? "" : JsonSerializer.Serialize(refused);
                    if (benchmarkRun is { } running)
                    {
                        await running;
                        string result = Path.Combine(run, BenchmarkFile);
                        var node = File.Exists(result) ? JsonNode.Parse(File.ReadAllText(result)) : null;
                        status = node?["Status"]?.GetValue<string>() ?? "failed";
                        said = node?["Message"]?.GetValue<string>() ?? "No result.";
                        // Numbers from a street without the scene on it would look like a result.
                        if (test.Scene is not null && status is ("complete" or "disturbed") &&
                            TestScenes.Problem(Path.Combine(run, "scene.txt")) is { } problem)
                            (status, said) = ("failed", problem);
                    }
                    runs.Add(new JsonObject { ["round"] = round + 1, ["variant"] = variant.Name, ["folder"] = run, ["status"] = status, ["message"] = said });
                    if (status is not ("complete" or "disturbed")) { code = 1; message = $"{variant.Name}: {said}"; break; }
                }
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or InvalidDataException
            or InvalidOperationException or JsonException or FormatException)
        {
            message = error.Message;
        }
        var summary = new JsonObject { ["test"] = Path.GetFullPath(file), ["folder"] = folder, ["exit"] = code, ["message"] = message, ["runs"] = runs };
        Directory.CreateDirectory(BenchmarksFolder);
        File.WriteAllText(AbLastFile, summary.ToJsonString(new JsonSerializerOptions { WriteIndented = true }));
        if (folder.Length > 0) File.WriteAllText(Path.Combine(folder, "ab.json"), summary.ToJsonString(new JsonSerializerOptions { WriteIndented = true }));
        return code;
    }

    private static Dictionary<string, string> Merge(Dictionary<string, string> all, Dictionary<string, string> own)
    {
        var merged = new Dictionary<string, string>(all, StringComparer.Ordinal);
        foreach (var (key, value) in own) merged[key] = value;
        return merged;
    }

    /// The variant's settings, written into the run's own graphics file like the benchmark's own.
    private static void ApplyAbSettings(string graphics, PreviewSetting[] catalog, AbRun ab, Dictionary<string, string> chosen)
    {
        List<string> lines = File.Exists(graphics) ? [.. File.ReadAllLines(graphics)] : [];
        foreach (var (key, value) in ab.Settings)
        {
            var setting = catalog.SingleOrDefault(row => row.Key == key)
                ?? throw new InvalidDataException($"No setting is called \"{key}\".");
            if (value.Length > 0 && !setting.Choices.Contains(value))
                throw new InvalidDataException($"\"{key}\" has no choice \"{value}\": {string.Join(", ", setting.Choices)}.");
            EditPreviewEntry(lines, setting, value);
            chosen[key] = value;
        }
        WritePreviewFile(graphics, lines);
    }

    /// The variant's variables and runner, before the game starts; then saves its frames while it runs.
    private static Task ApplyAbStart(ProcessStartInfo start, BenchmarkPlan plan, string run, CancellationToken over)
    {
        var ab = plan.Ab!;
        foreach (var (name, value) in ab.Env)
            if (value.Length == 0) start.Environment.Remove(name);
            else start.Environment[name] = value;
        if (ab.Runner is { Length: > 0 } runner)
        {
            string exe = File.Exists(runner) ? runner : Path.Combine(runner, Path.GetFileName(start.FileName));
            if (!File.Exists(exe)) throw new IOException($"Variant {ab.Variant}: no runner at {runner}.");
            start.FileName = Path.GetFullPath(exe);
            start.WorkingDirectory = Path.GetDirectoryName(start.FileName)!;
        }
        if (ab.Scene is { } scene) PrepareAbScene(start, scene, run);
        File.WriteAllText(Path.Combine(run, "variant.json"), new JsonObject
        {
            ["variant"] = ab.Variant,
            ["runner"] = start.FileName,
            ["settings"] = new JsonObject([.. ab.Settings.Select(p => KeyValuePair.Create(p.Key, (JsonNode?)p.Value))]),
            ["env"] = new JsonObject([.. ab.Env.Select(p => KeyValuePair.Create(p.Key, (JsonNode?)p.Value))]),
            ["shotRun"] = ab.ShotRun,
            ["scene"] = ab.Scene,
        }.ToJsonString(new JsonSerializerOptions { WriteIndented = true }));
        if (ab.ShotRun == 0) return Task.CompletedTask;
        string requests = Path.Combine(run, "shots", "requests.txt");
        Directory.CreateDirectory(Path.GetDirectoryName(requests)!);
        File.WriteAllText(requests, "# NAME COUNT, written by the launcher during the last measured run\n");
        start.Environment["OMEGA_SHOTS_FILE"] = requests;
        string log = Path.Combine(VirageMods, "VIrage", "VIrage.log");
        return ScheduleShots(log, File.Exists(log) ? new FileInfo(log).Length : 0, requests, ab, over);
    }

    /// Follows VIrage's log: once the run that saves frames starts, asks for each burst at its time
    /// into the route (after VIrage's warm-up).
    private static async Task ScheduleShots(string log, long from, string requests, AbRun ab, CancellationToken over)
    {
        var warmUp = new Regex(@"warm-up (\d+(?:\.\d+)?) s");
        var started = new Regex($@"\brun_{ab.ShotRun:00} started\b");
        double warm = 10;
        Stopwatch? clock = null;
        string pending = "";
        var left = new Queue<AbShot>(ab.Shots.OrderBy(s => s.At));
        try
        {
            while (left.Count > 0)
            {
                await Task.Delay(100, over);
                if (clock is null)
                {
                    if (!File.Exists(log)) continue;
                    if (new FileInfo(log).Length < from) from = 0; // rotated
                    using var stream = new FileStream(log, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
                    stream.Seek(from, SeekOrigin.Begin);
                    using var reader = new StreamReader(stream);
                    pending += await reader.ReadToEndAsync(over);
                    from = stream.Position;
                    int end = pending.LastIndexOf('\n');
                    if (end < 0) continue;
                    foreach (string line in pending[..end].Split('\n'))
                    {
                        if (warmUp.Match(line) is { Success: true } w) warm = double.Parse(w.Groups[1].Value, CultureInfo.InvariantCulture);
                        if (started.IsMatch(line)) clock = Stopwatch.StartNew();
                    }
                    pending = pending[(end + 1)..];
                    continue;
                }
                if (clock.Elapsed.TotalSeconds < warm + left.Peek().At) continue;
                var shot = left.Dequeue();
                File.AppendAllText(requests, $"{shot.Name} {shot.Count}\n");
            }
        }
        catch (OperationCanceledException) { }
        catch (IOException) { }
    }
}
