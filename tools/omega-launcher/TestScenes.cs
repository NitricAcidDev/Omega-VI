using System.Diagnostics;
using System.Globalization;
using System.Text.RegularExpressions;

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

    /// Use the plugin's own camera. VIrage's direct boot never gives ViceHook a script tick.
    internal static void Ask(ProcessStartInfo start, string slot, string scene, string status)
    {
        File.Delete(status);
        start.Environment["OMEGA_START_MENU"] = "0";
        start.Environment["OMEGA_SINGLE_MODE"] = "sandbox";
        start.Environment["OMEGA_SINGLE_DIRECT"] = "1";
        start.Environment["OMEGA_TEST_SCENES"] = SceneFiles(slot);
        start.Environment["OMEGA_TEST_SCENE"] = scene;
        start.Environment["OMEGA_TEST_SCENE_BENCH"] = "0";
        start.Environment["OMEGA_TEST_SCENE_STATUS"] = status;
    }

    // The plugin rewrites this file as props find the ground. Do not block its next write.
    internal static (string? State, string? Problem) ReadStatus(string status, string scene)
    {
        if (!File.Exists(status)) return (null, null);
        var values = new Dictionary<string, string>(StringComparer.Ordinal);
        using var stream = new FileStream(status, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
        using var reader = new StreamReader(stream);
        while (reader.ReadLine() is { } line)
            if (line.IndexOf('=') is > 0 and int at) values.TryAdd(line[..at].Trim(), line[(at + 1)..].Trim());
        string? state = values.GetValueOrDefault("state");
        if (state == "failed") return (state, values.GetValueOrDefault("reason", "The scene failed."));
        if (state != "ready") return (state, null);
        if (!int.TryParse(values.GetValueOrDefault("placed"), out int placed)) return ("placing", null);
        if (values.GetValueOrDefault("scene") != scene) return (state, "The game loaded a different scene.");
        return (state, placed > 0 ? null : "The game made none of the test scene's props.");
    }

    // larp-gpu/src/host.rs reports one interval about every second, before frame generation.
    private static readonly Regex Report = new(@"larp_gpu::host:.*?(\d+(?:\.\d+)?) fps, (\d+(?:\.\d+)?) ms/frame.*?, (\d+) draws/frame");

    internal sealed class Meter
    {
        private bool inWorld;
        internal bool AtPicker { get; private set; }
        internal int Samples { get; private set; }
        private double fps, ms;
        internal double AverageFps => fps / Samples;
        internal double AverageMs => ms / Samples;

        internal void Add(string line, bool measuring)
        {
            if (!line.Contains(" draws/frame", StringComparison.Ordinal)) return;
            var match = Report.Match(line);
            if (!match.Success || !int.TryParse(match.Groups[3].Value, out int draws)) return;
            inWorld |= draws > 1000;
            AtPicker = !inWorld && draws is > 0 and < 100;
            if (!measuring) return;
            fps += double.Parse(match.Groups[1].Value, CultureInfo.InvariantCulture);
            ms += double.Parse(match.Groups[2].Value, CultureInfo.InvariantCulture);
            Samples++;
        }
    }
}
