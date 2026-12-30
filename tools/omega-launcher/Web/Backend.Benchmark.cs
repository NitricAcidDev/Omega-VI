using System.Diagnostics;
using System.Globalization;
using System.Text.Json;
using System.Text.Json.Nodes;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// The Benchmark page: VIrage (VIrage-bench/VIrage, GPL-3.0-or-later) flies a fixed route in the
/// game and measures it. scripts\Install-VIrage.ps1 downloads one pinned release. A run starts the
/// installed runner with VIrage as its only mod, a data folder of its own and a copy of the
/// player's graphics settings; VIrage closes the game when it is done.
internal sealed partial class Backend
{
    private static string VirageHome => ModFolders.Resolve("virage");
    private static string ViragePackage => Path.Combine(VirageHome, "package");
    private static string VirageApp => Path.Combine(ViragePackage, "VIrage-App.exe");
    private static string VirageMods => Path.Combine(ViragePackage, "mods");
    private static string VirageVersionFile => Path.Combine(ViragePackage, "omega-virage.txt");
    private static string BenchmarksFolder => Path.Combine(OmegaPaths.Root, "benchmarks");
    private const string BenchmarkFile = "omega-run.json";

    private static bool VirageInstalled => File.Exists(VirageVersionFile) && File.Exists(VirageApp) &&
        File.Exists(Path.Combine(VirageMods, "VIrage.asi"));

    private sealed record BenchmarkPlan(string RouteId, string Route, string RouteName, int Repeats, bool WarmUp, bool Uncapped, bool PortWatch);

    private bool viragePending;
    private string? benchmarkMessage;
    private CancellationTokenSource? benchmarkStop;
    private object[]? benchmarkHistory;

    private object BenchmarkState()
    {
        bool installed = VirageInstalled;
        return new
        {
            installed,
            version = installed ? ReadPinMarker(VirageVersionFile) : null,
            pending = viragePending,
            running = benchmarkStop is not null,
            stopping = benchmarkStop?.IsCancellationRequested == true,
            canChange = LaunchIdle && !RunnerIsRunning(),
            canStart = installed && LaunchIdle && GamePath() is not null && PreviewRunnerExe() is not null,
            routes = VirageRun.Routes.Select(route => new { id = route.Id, name = route.Name }),
            text = benchmarkMessage ?? "",
            runs = benchmarkHistory ??= ReadBenchmarks(),
        };
    }

    private static object[] ReadBenchmarks()
    {
        var runs = new List<(string Id, VirageRun.Result Result)>();
        try
        {
            if (Directory.Exists(BenchmarksFolder))
                foreach (string folder in Directory.EnumerateDirectories(BenchmarksFolder))
                {
                    string file = Path.Combine(folder, BenchmarkFile);
                    if (!File.Exists(file)) continue;
                    try
                    {
                        if (JsonSerializer.Deserialize<VirageRun.Result>(File.ReadAllText(file)) is { Passes: not null } result)
                            runs.Add((Path.GetFileName(folder), result));
                    }
                    catch (Exception e) when (e is JsonException or IOException or UnauthorizedAccessException) { }
                }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        return [.. runs.OrderByDescending(run => run.Result.Started).Take(50).Select(run => new
        {
            id = run.Id,
            when = run.Result.Started.ToLocalTime().ToString("d MMM yyyy, HH:mm", CultureInfo.InvariantCulture),
            route = run.Result.Route,
            status = run.Result.Status,
            message = run.Result.Message,
            console = run.Result.Console,
            runner = run.Result.Runner,
            repeats = run.Result.Repeats,
            uncapped = run.Result.Uncapped,
            portWatch = run.Result.PortWatch,
            fps = Math.Round(run.Result.Mean(pass => pass.Fps), 1),
            low = Math.Round(run.Result.Mean(pass => pass.Low1), 1),
            p99 = Math.Round(run.Result.Mean(pass => pass.P99Ms), 1),
            passes = run.Result.Passes.Select(pass => new { name = pass.Name, fps = Math.Round(pass.Fps, 1) }),
            report = BenchmarkReport(Path.Combine(BenchmarksFolder, run.Id)) is not null,
        })];
    }

    private static string? BenchmarkReport(string folder) =>
        new[] { Path.Combine(folder, "report.html"), Path.Combine(folder, "series", "report.html") }.FirstOrDefault(File.Exists);

    private object? OpenBenchmark(string id, bool report)
    {
        // Only a folder this page lists: a name, never a path.
        if (id.Length == 0 || id != Path.GetFileName(id) || id is "." or "..") throw new ArgumentException("Unknown benchmark.");
        string folder = Path.Combine(BenchmarksFolder, id);
        string? target = report ? BenchmarkReport(folder) : Directory.Exists(folder) ? folder : null;
        if (target is null) return new { toast = report ? "That run has no report." : "That run's folder is gone." };
        Process.Start(new ProcessStartInfo(target) { UseShellExecute = true })?.Dispose();
        return null;
    }

    private async Task ChangeVirageAsync(bool remove)
    {
        if (!LaunchIdle) return;
        if (RunnerIsRunning())
        {
            benchmarkMessage = "Close the game before changing VIrage.";
            PushState();
            return;
        }
        viragePending = true;
        benchmarkMessage = remove ? "Removing VIrage…" : "Downloading VIrage…";
        PushState();
        try
        {
            var result = await RunModInstallerAsync("Install-VIrage.ps1", "virage.log",
                ["-RequireClosed", .. remove ? ["-Remove"] : Array.Empty<string>()]);
            benchmarkMessage = result.Ok ? (remove ? "VIrage removed. Your results are kept." : "VIrage installed.")
                : result.Failure(remove ? "Could not remove VIrage." : "VIrage install failed.", "virage.log");
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            benchmarkMessage = "Could not change VIrage. " + error.Message;
        }
        finally
        {
            viragePending = false;
            PushState();
        }
    }

    private object? StartBenchmark(JsonObject args)
    {
        if (!VirageInstalled) return new { toast = "Install VIrage first." };
        var route = VirageRun.Routes.SingleOrDefault(route => route.Id == Str(args, "route"));
        if (route.Id is null || !int.TryParse(Str(args, "repeats"), out int repeats) || repeats is not (1 or 3 or 5))
            throw new ArgumentException("Unknown benchmark choice.");
        if (!File.Exists(Path.Combine(VirageMods, route.Route.Replace('/', Path.DirectorySeparatorChar))))
            return new { toast = "VIrage is incomplete: reinstall it." };
        return LaunchPreview(shadersOnly: false, benchmark:
            new(route.Id, route.Route, route.Name, repeats, Bool(args, "warmUp"), Bool(args, "uncapped"),
                Str(args, "preset") switch
                {
                    "current" => false,
                    "portwatch" => true,
                    _ => throw new ArgumentException("Unknown benchmark settings."),
                }));
    }

    private object? StopBenchmark()
    {
        benchmarkStop?.Cancel();
        PushState();
        return null;
    }

    /// The run's own copy of the graphics settings. The player's file is only read.
    private static Dictionary<string, string> WriteBenchmarkGraphics(string target, PreviewSetting[] catalog, bool uncapped,
        bool portWatch)
    {
        List<string> lines = File.Exists(PreviewGraphics) ? [.. File.ReadAllLines(PreviewGraphics)] : [];
        var changes = VirageRun.GraphicsChanges(uncapped);
        if (portWatch)
        {
            string upscaler = catalog.SingleOrDefault(row => row.Key == "upscaler")?.Value ?? "";
            changes = changes.Concat(VirageRun.PortWatchChanges(VideoCard().Nvidia, upscaler,
                catalog.Where(row => row.Page == "untested").Select(row => row.Key)));
        }
        foreach (var (key, value) in changes)
            if (catalog.SingleOrDefault(row => row.Key == key) is { } setting &&
                (value.Length == 0 || setting.Choices.Contains(value)))
                EditPreviewEntry(lines, setting, value);
        WritePreviewFile(target, lines);
        var values = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (string line in lines)
            if (PreviewEntry(line) is { } entry) values[entry.Key] = entry.Value;
        return values;
    }

    /// Runs one benchmark from a start LaunchPreview prepared, up to the result in the history.
    private async Task TrackBenchmark(ProcessStartInfo start, BenchmarkPlan plan, string game, PreviewSetting[] catalog)
    {
        launchPending = true;
        using var stop = benchmarkStop = new CancellationTokenSource();
        benchmarkMessage = "Starting the benchmark. The game opens, flies the route and closes by itself. Leave the mouse and keyboard alone.";
        statusNote = "A benchmark is running.";
        PushState();
        bool seriesX = settings.SeriesX || plan.PortWatch;
        string console = seriesX ? "Series X" : "Series S";
        string runnerName = (Path.GetFileName(Path.GetDirectoryName(PreviewRunnerExe())) ?? "")
            .Replace("Omega-RunnerNG-", "", StringComparison.Ordinal);
        var result = new VirageRun.Result(plan.RouteName, DateTimeOffset.Now, plan.Repeats, plan.WarmUp, plan.Uncapped,
            console, runnerName, ReadPinMarker(VirageVersionFile) ?? "", "failed", "", [], plan.PortWatch);
        string run = Path.Combine(BenchmarksFolder,
            DateTime.UtcNow.ToString("yyyyMMdd-HHmmss", CultureInfo.InvariantCulture) + "-" + plan.RouteId);
        try
        {
            Directory.CreateDirectory(Path.Combine(run, "series"));
            string data = Path.Combine(VirageHome, "data"), graphics = Path.Combine(run, "settings.ini");
            // Fresh every time: only the game's own settings come from the player's folder.
            if (Directory.Exists(data)) Directory.Delete(data, recursive: true);
            string gameSettings = Path.Combine(SaveTitleDirectory(game), "storage", "settings", "settings.xml");
            Directory.CreateDirectory(Path.GetDirectoryName(Path.Combine(data, gameSettings))!);
            // PortWatch measures the console's own picture, so the game starts with its defaults there.
            if (!plan.PortWatch && File.Exists(Path.Combine(PlayerProfiles.Data, gameSettings)))
                File.Copy(Path.Combine(PlayerProfiles.Data, gameSettings), Path.Combine(data, gameSettings));
            var chosen = WriteBenchmarkGraphics(graphics, catalog, plan.Uncapped, plan.PortWatch);
            if (plan.PortWatch) VirageRun.ApplyPortWatch(start);
            chosen["console"] = seriesX ? "series-x" : "series-s";
            chosen["output"] = start.Environment.TryGetValue("LARP_RESOLUTION", out string? output) ? output ?? "" : "";
            chosen["ray_tracing"] = plan.PortWatch ? "hardware" : PreviewRt;
            File.WriteAllText(Path.Combine(run, "port.json"), VirageRun.Manifest(runnerName, chosen));
            VirageRun.Apply(start, plan.Route, plan.Repeats, plan.WarmUp, "Omega " + runnerName, VirageMods, data, graphics, run);

            int exitCode = await RunBenchmarkGame(start, run, stop.Token);
            string log = Path.Combine(VirageMods, "VIrage", "VIrage.log");
            if (File.Exists(log)) File.Copy(log, Path.Combine(run, "VIrage.log"), overwrite: true);
            if (stop.IsCancellationRequested)
                result = result with { Status = "stopped", Message = "Stopped before it finished." };
            else
            {
                benchmarkMessage = "Checking the results…";
                PushState();
                result = await ReadBenchmark(result, plan, run, exitCode, stop.Token);
            }
        }
        catch (OperationCanceledException) { result = result with { Status = "stopped", Message = "Stopped before it finished." }; }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or InvalidDataException
            or InvalidOperationException or JsonException or System.ComponentModel.Win32Exception)
        {
            result = result with { Message = "Could not run the benchmark. " + error.Message };
        }
        try
        {
            if (Directory.Exists(run))
                File.WriteAllText(Path.Combine(run, BenchmarkFile),
                    JsonSerializer.Serialize(result, new JsonSerializerOptions { WriteIndented = true }));
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            result = result with { Message = result.Message + " Could not save the result. " + error.Message };
        }
        benchmarkStop = null;
        benchmarkHistory = null;
        launchPending = false;
        statusNote = null;
        benchmarkMessage = result.Message;
        PushState();
    }

    private static async Task<int> RunBenchmarkGame(ProcessStartInfo start, string run, CancellationToken stop)
    {
        using var stdout = new FileStream(Path.Combine(run, "game-stdout.log"), FileMode.Create, FileAccess.Write, FileShare.Read);
        using var stderr = new FileStream(Path.Combine(run, "game-stderr.log"), FileMode.Create, FileAccess.Write, FileShare.Read);
        // Started like a normal game, so both are measured the same way.
        using var detached = DetachedProcess.Start(start, stdout.SafeFileHandle, stderr.SafeFileHandle);
        using var game = detached?.Process ?? Process.Start(start) ?? throw new IOException("The game did not start.");
        Task output = detached is not null ? Task.CompletedTask : Task.WhenAll(
            game.StandardOutput.BaseStream.CopyToAsync(stdout), game.StandardError.BaseStream.CopyToAsync(stderr));
        using (stop.Register(() =>
        {
            try { game.Kill(entireProcessTree: true); }
            catch (Exception e) when (e is InvalidOperationException or System.ComponentModel.Win32Exception or AggregateException) { }
        }))
            await game.WaitForExitAsync();
        await output;
        return detached?.ExitCode ?? game.ExitCode;
    }

    private static async Task<VirageRun.Result> ReadBenchmark(VirageRun.Result result, BenchmarkPlan plan, string run,
        int exitCode, CancellationToken stop)
    {
        string[] folders = VirageRun.SeriesFolders(Path.Combine(run, "series"));
        string[] summaries = [.. folders.Select(folder => Path.Combine(folder, "series_summary.json"))
            .Where(File.Exists).Select(File.ReadAllText)];
        // One report over all parts of a track. A plain route has VIrage's own.
        if (folders.Length > 1)
            await RunVirageApp(["report", .. folders, "--out", Path.Combine(run, "report.html")], null, stop);
        if (VirageRun.Failure(File.Exists(Path.Combine(run, "virage-loaded.txt")), exitCode) is { } failure)
            return result with { Message = failure };
        if (folders.Length == 0) return result with { Message = "VIrage wrote no result." };
        // VIrage's rule: only what its verifier accepts is a result.
        if ((await RunVirageApp(["verify", .. folders], Path.Combine(run, "verify.log"), stop)).ExitCode != 0)
            return result with { Message = "VIrage's check rejected the result. verify.log has the reason." };
        if (plan.Route.EndsWith(".toml", StringComparison.Ordinal))
        {
            var resolved = await RunVirageApp(["resolve-track", Path.Combine(VirageMods, plan.Route.Replace('/', '\\')), "--json"], null, stop);
            string? track = resolved.ExitCode == 0 ? JsonNode.Parse(resolved.Output)?["track_sha256"]?.GetValue<string>() : null;
            if (track is null || !folders.SelectMany(folder => Directory.EnumerateFiles(folder, "run_*.json"))
                    .All(file => VirageRun.NamesTrack(File.ReadAllText(file), track)))
                return result with { Message = "The result is not from the chosen route." };
        }
        VirageRun.Pass[] passes = [.. summaries.Select(VirageRun.ReadPass).OfType<VirageRun.Pass>()];
        if (passes.Length != folders.Length) return result with { Message = "VIrage wrote no averages." };
        bool disturbed = summaries.Any(VirageRun.Disturbed);
        return result with
        {
            Passes = passes,
            Status = disturbed ? "disturbed" : "complete",
            Message = disturbed ? "Finished, but other programs were using the PC. Close them and run it again to compare."
                : "Benchmark finished.",
        };
    }

    private static async Task<(int ExitCode, string Output)> RunVirageApp(string[] arguments, string? log, CancellationToken stop)
    {
        var start = new ProcessStartInfo(VirageApp)
        {
            WorkingDirectory = ViragePackage, UseShellExecute = false, CreateNoWindow = true,
            RedirectStandardOutput = true, RedirectStandardError = true,
        };
        foreach (string argument in arguments) start.ArgumentList.Add(argument);
        using var app = Process.Start(start) ?? throw new IOException("VIrage-App did not start.");
        using var limit = CancellationTokenSource.CreateLinkedTokenSource(stop);
        limit.CancelAfter(TimeSpan.FromMinutes(5));
        var output = app.StandardOutput.ReadToEndAsync();
        var errors = app.StandardError.ReadToEndAsync();
        try { await app.WaitForExitAsync(limit.Token); }
        catch (OperationCanceledException)
        {
            app.Kill(entireProcessTree: true);
            if (stop.IsCancellationRequested) throw;
            throw new IOException("VIrage-App took too long to check the result.");
        }
        await Task.WhenAll(output, errors);
        if (log is not null) File.WriteAllText(log, output.Result + errors.Result);
        return (app.ExitCode, output.Result);
    }
}
