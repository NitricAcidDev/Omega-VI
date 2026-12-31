using System.Diagnostics;

namespace OmegaLauncher;

/// The graphics test scenes (runner\test-scenes): a ViceHook plugin and its scene files, in the
/// runner's own folder. They only load in a start that asks for one, from a mods folder of their own.
internal static class TestScenes
{
    internal const string Plugin = "omega_scenes.asi";
    internal const string Host = "ViceHook.dll";

    internal sealed record Scene(string Id, string Name, string About);

    internal static string Folder(string slot) => Path.Combine(slot, "test-scenes");
    private static string SceneFiles(string slot) => Path.Combine(Folder(slot), "scenes");

    /// The scenes this runner has; none with a runner from before them.
    internal static Scene[] List(string? slot)
    {
        if (slot is null || !File.Exists(Path.Combine(Folder(slot), Plugin)) || !Directory.Exists(SceneFiles(slot))) return [];
        try
        {
            return [.. Directory.EnumerateFiles(SceneFiles(slot), "*.txt").Order(StringComparer.OrdinalIgnoreCase).Select(Read)];
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return []; }
    }

    internal static Scene Read(string file)
    {
        string id = Path.GetFileNameWithoutExtension(file), name = id, about = "";
        foreach (string line in File.ReadLines(file))
        {
            int at = line.IndexOf('=');
            if (at < 0) continue;
            string value = line[(at + 1)..].Trim();
            switch (line[..at].Trim())
            {
                case "name": name = value; break;
                case "about": about = value; break;
            }
        }
        return new(id, name, about);
    }

    /// Makes the mods folder with the plugin and the ViceHook that is installed. <paramref name="viceHooks"/>
    /// are the places it can be in, switched off or not.
    internal static void Prepare(string slot, string mods, IEnumerable<string> viceHooks)
    {
        string host = viceHooks.FirstOrDefault(File.Exists)
            ?? throw new IOException("A test scene needs ViceHook, which comes with Kerosene: install Kerosene on the Mods page. It can stay switched off.");
        Directory.CreateDirectory(mods);
        File.Copy(host, Path.Combine(mods, Host), overwrite: true);
        File.Copy(Path.Combine(Folder(slot), Plugin), Path.Combine(mods, Plugin), overwrite: true);
    }

    /// Asks the plugin for a scene. In a benchmark VIrage has the camera, the hour and the weather.
    internal static void Ask(ProcessStartInfo start, string slot, string scene, string status, bool benchmark)
    {
        File.Delete(status);
        start.Environment["OMEGA_TEST_SCENES"] = SceneFiles(slot);
        start.Environment["OMEGA_TEST_SCENE"] = scene;
        start.Environment["OMEGA_TEST_SCENE_BENCH"] = benchmark ? "1" : "0";
        start.Environment["OMEGA_TEST_SCENE_STATUS"] = status;
    }

    /// Why a finished run does not show its scene, or null when it does. A scene with a missing
    /// prop still counts: every variant misses the same one.
    internal static string? Problem(string status)
    {
        if (!File.Exists(status)) return "The test scene did not start: ViceHook or its plugin did not load, or no game script ran.";
        var values = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (string line in File.ReadLines(status))
            if (line.IndexOf('=') is > 0 and int at) values.TryAdd(line[..at].Trim(), line[(at + 1)..].Trim());
        if (values.GetValueOrDefault("state") != "ready")
            return "The test scene was not placed. " + values.GetValueOrDefault("reason", "The game was still making its props.");
        return values.GetValueOrDefault("placed") is null or "0" ? "The game made none of the test scene's props." : null;
    }
}
