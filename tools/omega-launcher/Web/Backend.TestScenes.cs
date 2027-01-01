using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text.Json;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// Test scenes from the Benchmark page, and in an A/B test ("scene" in the test file).
internal sealed partial class Backend
{
    private static string TestSceneHome => ModFolders.Resolve("test-scenes");
    private static string TestSceneMods => Path.Combine(TestSceneHome, "mods");
    private sealed record ScenePlan(string Id, string? Folder = null, AbRun? Ab = null, int Seconds = 0, bool Uncapped = false)
    {
        internal string Data { get; } = Path.Combine(TestSceneHome, Folder is null ? "data" : $"data-{Guid.NewGuid():N}");
    }
    private Task? sceneRun;

    private static string[] ViceHookFiles =>
        [Path.Combine(KeroseneMods, TestScenes.Host), Path.Combine(KeroseneMods, TestScenes.Host + OffSuffix)];

    private object TestSceneState()
    {
        string? slot = Path.GetDirectoryName(PreviewRunnerExe());
        return new
        {
            scenes = TestScenes.List(slot).Select(scene => new { id = scene.Id, name = scene.Name, about = scene.About }),
            viceHook = ViceHookFiles.Any(File.Exists),
            canStart = LaunchIdle && !RunnerIsRunning() && GamePath() is not null,
        };
    }

    private object? StartTestScene(string scene) =>
        LaunchPreview(shadersOnly: false, soloSandbox: true, singleDirect: true, testScene: new(scene));

    /// --test-scene leaves the scene open for inspection. An A/B start closes after one camera pass.
    internal async Task<string?> RunTestScene(string scene, string? output, AbRun? ab = null, int seconds = 0, bool uncapped = false)
    {
        string run = Path.GetFullPath(output ?? Path.Combine(BenchmarksFolder, $"scene-{DateTime.UtcNow:yyyyMMdd-HHmmss}"));
        var plan = new ScenePlan(scene, run, ab, seconds, uncapped);
        sceneRun = null;
        try
        {
            Directory.CreateDirectory(run);
            if (ab is not null && Directory.EnumerateFileSystemEntries(run).Any())
                return "Choose a new output folder to avoid scoring an earlier run.";
            var refused = LaunchPreview(shadersOnly: false, soloSandbox: true, singleDirect: true, testScene: plan);
            if (sceneRun is null) throw new IOException(JsonSerializer.SerializeToNode(refused)?["toast"]?.ToString() ?? "Scene refused.");
            await sceneRun;
            return null;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or InvalidDataException
            or InvalidOperationException or System.ComponentModel.Win32Exception)
        {
            // Preserve the plugin's list of missing models even when it placed nothing.
            string status = Path.Combine(run, "scene.txt");
            if (Directory.Exists(run))
            {
                string[] details = sceneRun is not null && File.Exists(status) ? File.ReadAllLines(status) : [];
                File.WriteAllLines(status, ["state = failed", $"reason = {e.Message}",
                    .. details.Where(line => !line.StartsWith("state =") && !line.StartsWith("reason ="))]);
            }
            return e.Message;
        }
        finally { RemoveTemporaryGameSession(plan.Data); }
    }

    /// Points a prepared Sandbox start at the scene: a copy of the Sandbox saves and of the game's
    /// settings, made new every time, and no mod but the scene's. Nothing played there is kept.
    private void PrepareTestScene(ProcessStartInfo start, string slot, string game, ScenePlan plan, PreviewSetting[] catalog)
    {
        if (plan.Ab is { } ab)
        {
            VirageRun.PrepareBenchmark(start);
            ApplyAbStart(start, ab);
            // A variant may predate the plugin. Fall back to the installed scene in that case.
            string variant = Path.GetDirectoryName(start.FileName)!;
            if (TestScenes.List(variant).Any(s => s.Id == plan.Id)) slot = variant;
        }
        if (TestScenes.List(slot).All(s => s.Id != plan.Id)) throw new InvalidDataException("This runner does not have that test scene.");
        TestScenes.Prepare(slot, TestSceneMods, ViceHookFiles);
        string title = SaveTitleDirectory(game);
        string sandbox = SoloSandboxSaves(title);
        string data = plan.Data, saves = Path.Combine(data, title, "saves");
        if (plan.Folder is null && Directory.Exists(data)) Directory.Delete(data, recursive: true);
        if (Directory.Exists(sandbox)) CopyPreviewDirectory(sandbox, saves);
        else SeedSoloSandbox(title, saves, PlayerProfiles.Data, repo);
        string story = Path.Combine(PlayerProfiles.Data, title, "saves");
        if (Directory.Exists(story)) ReplacePlayerProfiles(story, saves);
        string storage = Path.Combine(PlayerProfiles.Data, title, "storage");
        if (Directory.Exists(storage)) CopyPreviewDirectory(storage, Path.Combine(data, title, "storage"));

        var env = start.Environment;
        string CopySetting(string source)
        {
            string copy = Path.Combine(data, Path.GetFileName(source));
            if (File.Exists(source)) File.Copy(source, copy);
            return copy;
        }
        if (plan.Ab is { } test)
        {
            string graphics = Path.Combine(test.Folder, "settings.ini");
            var chosen = WriteBenchmarkGraphics(graphics, catalog, plan.Uncapped, null);
            ApplyAbSettings(graphics, catalog, test, chosen);
            env["OMEGA_GRAPHICS_FILE"] = graphics;
        }
        else env["OMEGA_GRAPHICS_FILE"] = CopySetting(PreviewGraphics);
        env["OMEGA_LAUNCHER_PREFS"] = CopySetting(SettingsFile());
        // Automated starts need the default Confirm binding even if the player remapped Enter.
        if (testing) env["LARP_MNK"] = "1";
        env["LARP_MNK_BINDINGS"] = env["DARNER_MNK_BINDINGS"] = testing ? Path.Combine(data, "bindings.ini") : CopySetting(BindingsFile());
        if (PreviewDefaultsPath(game, settings.SeriesX) is { } defaults)
            env["OMEGA_GRAPHICS_DEFAULTS"] = CopySetting(defaults);
        env["VICTORY_ACH_DIR"] = Path.Combine(data, "meritline");
        env["LARP_DATA_DIR"] = data;
        env["OMEGA_COOP_SAVE_DIR"] = saves;
        env["OMEGA_MODE_PLAYTIME_DIR"] = data;
        env["LARP_MODS_DIR"] = TestSceneMods;
        env["LARP_MODS_DIR_ONLY"] = "1";
        env["OMEGA_EXCLUSIVE_MODS"] = "1";
        env["OMEGA_PREVIEW_VI_MP"] = "0";
        env["OMEGA_REVIVED_MP"] = "0";
        env.Remove("OMEGA_SHARED_TITLE_STORAGE");
        env.Remove("OMEGA_PREVIEW_RESTART_REQUEST");
        env.Remove("LARP_NO_MODS");
        env.Remove("OMEGA_STORY_MODS_DIR");
        env.Remove("OMEGA_CUSTOM_MODS_DIR");
        string status = plan.Folder is { } run ? Path.Combine(run, "scene.txt") : Path.Combine(TestSceneHome, "status.txt");
        TestScenes.Ask(start, slot, plan.Id, status);
    }

    private static async Task RunSceneGame(ProcessStartInfo start, string run, ScenePlan plan)
    {
        var meter = new TestScenes.Meter();
        string status = Path.Combine(run, "scene.txt");
        await RunBenchmarkGame(start, run, CancellationToken.None, watchScene: async (game, exit) =>
        {
            using var log = new StreamReader(new FileStream(Path.Combine(run, "game-stderr.log"),
                FileMode.Open, FileAccess.Read, FileShare.ReadWrite));
            var loading = Stopwatch.StartNew();
            var shots = new Queue<AbShot>((plan.Ab?.Shots ?? []).OrderBy(s => s.At));
            Stopwatch? route = null;
            int nextEnter = 60;
            while (!exit.IsCompleted)
            {
                // Discard the interval straddling ready, which can still include loading.
                while (log.ReadLine() is { } line) meter.Add(line, route?.Elapsed.TotalSeconds >= 1);
                if (route is null)
                {
                    var (state, problem) = TestScenes.ReadStatus(status, plan.Id);
                    if (problem is not null) throw new IOException(problem);
                    if (state == "ready")
                    {
                        if (plan.Ab is null) { await exit; return; }
                        route = Stopwatch.StartNew();
                    }
                    else if (loading.Elapsed.TotalMinutes >= 5)
                        throw new IOException("Scene not ready after five minutes. Check the Player picker and ViceHook.log for a script tick.");
                    else if (state is null && meter.AtPicker && nextEnter < 220 && loading.Elapsed.TotalSeconds >= nextEnter)
                    {
                        await ConfirmPlayer(game);
                        nextEnter = (int)loading.Elapsed.TotalSeconds + 20;
                    }
                }
                if (route is not null)
                {
                    if (route.Elapsed.TotalSeconds >= plan.Seconds) return;
                    while (shots.TryPeek(out var shot) && route.Elapsed.TotalSeconds >= shot.At)
                    {
                        File.AppendAllText(start.Environment["OMEGA_SHOTS_FILE"]!, $"{shot.Name} {shot.Count}\n");
                        shots.Dequeue();
                    }
                }
                await Task.WhenAny(exit, Task.Delay(100));
            }
            throw new IOException("The game closed before the scene finished.");
        });
        if (plan.Ab is null) return;
        if (TestScenes.ReadStatus(status, plan.Id) is not ("ready", null))
            throw new IOException("The requested scene did not stay ready.");
        if (meter.Samples == 0) throw new IOException("No frame reports in game-stderr.log after the scene was ready.");
        File.WriteAllText(Path.Combine(run, "scene-metrics.json"), JsonSerializer.Serialize(new
        {
            samples = meter.Samples, avg_fps = meter.AverageFps, avg_ms = meter.AverageMs,
        }));
    }

    // The title's Player picker waits for a held Enter. Never send it to another window.
    private static async Task ConfirmPlayer(Process game)
    {
        game.Refresh();
        nint window = game.MainWindowHandle;
        if (window == 0) return;
        SetForegroundWindow(window);
        if (GetForegroundWindow() != window) return;
        keybd_event(0x0D, 0x1C, 0, 0);
        await Task.Delay(120);
        keybd_event(0x0D, 0x1C, 2, 0);
    }

    [DllImport("user32.dll")] private static extern bool SetForegroundWindow(nint window);
    [DllImport("user32.dll")] private static extern nint GetForegroundWindow();
    [DllImport("user32.dll")] private static extern void keybd_event(byte key, byte scan, uint flags, nuint extra);
}
