using System.Diagnostics;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// Test scenes from the Benchmark page, and in an A/B test ("scene" in the test file).
internal sealed partial class Backend
{
    private static string TestSceneHome => ModFolders.Resolve("test-scenes");
    private static string TestSceneMods => Path.Combine(TestSceneHome, "mods");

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

    private object? StartTestScene(string scene)
    {
        if (TestScenes.List(Path.GetDirectoryName(PreviewRunnerExe())).All(known => known.Id != scene))
            return new { toast = "This runner does not have that test scene." };
        return LaunchPreview(shadersOnly: false, soloSandbox: true, singleDirect: true, testScene: scene);
    }

    /// Points a prepared Sandbox start at the scene: a copy of the Sandbox saves and of the game's
    /// settings, made new every time, and no mod but the scene's. Nothing played there is kept.
    private static void PrepareTestScene(ProcessStartInfo start, string slot, string game, string storyData, string? checkout, string scene)
    {
        TestScenes.Prepare(slot, TestSceneMods, ViceHookFiles);
        string title = SaveTitleDirectory(game);
        string sandbox = SoloSandboxSaves(title);
        // The first Sandbox start of all makes its saves; after that they are only read.
        if (!Directory.Exists(sandbox)) PrepareSoloSandbox(start, game, storyData, checkout);
        string data = Path.Combine(TestSceneHome, "data"), saves = Path.Combine(data, title, "saves");
        if (Directory.Exists(data)) Directory.Delete(data, recursive: true);
        CopyPreviewDirectory(sandbox, saves);
        string storage = Path.Combine(storyData, title, "storage");
        if (Directory.Exists(storage)) CopyPreviewDirectory(storage, Path.Combine(data, title, "storage"));

        var env = start.Environment;
        env["LARP_DATA_DIR"] = data;
        env["OMEGA_COOP_SAVE_DIR"] = saves;
        env["OMEGA_MODE_PLAYTIME_DIR"] = data;
        env["LARP_MODS_DIR"] = TestSceneMods;
        env["LARP_MODS_DIR_ONLY"] = "1";
        env["OMEGA_EXCLUSIVE_MODS"] = "1";
        env["OMEGA_PREVIEW_VI_MP"] = "0";
        env.Remove("LARP_NO_MODS");
        env.Remove("OMEGA_STORY_MODS_DIR");
        env.Remove("OMEGA_CUSTOM_MODS_DIR");
        TestScenes.Ask(start, slot, scene, Path.Combine(TestSceneHome, "status.txt"), benchmark: false);
    }

    /// Puts the scene beside VIrage in an A/B test. VIrage stays in its own folder: in one with
    /// ViceHook it would be loaded too late to start the game by itself.
    private static void PrepareAbScene(ProcessStartInfo start, string scene, string run)
    {
        string slot = Path.GetDirectoryName(start.FileName)!;
        // A variant's own runner may be from before the scenes: then the installed one's are used.
        if (TestScenes.List(slot).All(known => known.Id != scene)) slot = Path.GetDirectoryName(PreviewRunnerExe()) ?? slot;
        if (TestScenes.List(slot).All(known => known.Id != scene)) throw new InvalidDataException($"The runner has no test scene \"{scene}\".");
        TestScenes.Prepare(slot, TestSceneMods, ViceHookFiles);
        // Exactly these two folders: the runner reads one alone when either of these is set.
        start.Environment.Remove("LARP_MODS_DIR_ONLY");
        start.Environment.Remove("OMEGA_EXCLUSIVE_MODS");
        start.Environment["OMEGA_STORY_MODS_DIR"] = TestSceneMods;
        TestScenes.Ask(start, slot, scene, Path.Combine(run, "scene.txt"), benchmark: true);
    }
}
