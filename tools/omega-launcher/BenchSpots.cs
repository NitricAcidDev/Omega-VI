using System.Globalization;
using System.Text.RegularExpressions;

namespace OmegaLauncher;

/// The Kerosene add-on and the three files it writes per spot.
internal static class BenchSpots
{
    internal const string Plugin = "omega_spots.asi";
    internal static string Source(string slot) => Path.Combine(slot, "bench-spots", Plugin);

    /// The presence of either copy is the switch. Only the copy beside an active
    /// Kerosene may load, even if a different mod keeps ViceHook running in Story.
    internal static void Sync(string mods, string? source, bool installed, bool load)
    {
        string active = Path.Combine(mods, Plugin), off = active + ModModes.Off;
        if (!installed)
        {
            if (File.Exists(active)) File.Delete(active);
            if (File.Exists(off)) File.Delete(off);
            return;
        }

        string target = load ? active : off, other = load ? off : active;
        string current = File.Exists(target) ? target : other;
        if (source is not null && File.Exists(source) &&
            (!File.Exists(current) || !File.ReadAllBytes(source).AsSpan().SequenceEqual(File.ReadAllBytes(current))))
        {
            string pending = target + "." + Guid.NewGuid().ToString("N") + ".tmp";
            try
            {
                File.Copy(source, pending);
                File.Move(pending, target, overwrite: true);
            }
            finally { if (File.Exists(pending)) File.Delete(pending); }
        }
        if (File.Exists(other))
        {
            if (File.Exists(target)) File.Delete(other);
            else File.Move(other, target);
        }
    }

    internal sealed record Spot(string Name, string Camera, int Hour, string Weather, string Folder, string Text)
    {
        internal string Track => Path.Combine(Folder, Name + ".toml");
    }

    private static bool PlainDirectory(string path) =>
        Directory.Exists(path) && !File.GetAttributes(path).HasFlag(FileAttributes.ReparsePoint);

    private static bool PlainFile(string path) =>
        File.Exists(path) && !File.GetAttributes(path).HasFlag(FileAttributes.ReparsePoint);

    // Omega itself may be the owner's storage junction. Nothing below it on
    // the way to a spot may redirect a read or deletion to a different tree.
    private static string? Root(string benchmarks)
    {
        string spots = Path.Combine(benchmarks, "spots");
        return PlainDirectory(benchmarks) && PlainDirectory(spots) ? spots : null;
    }

    private static Spot? Read(string root, string name)
    {
        if (!Regex.IsMatch(name, @"\A[a-z0-9][a-z0-9-]{0,47}\z")) return null;
        string folder = Path.Combine(root, name);
        string file = Path.Combine(folder, "spot.txt");
        if (!PlainDirectory(folder) || !PlainFile(file) || new FileInfo(file).Length > 8192 ||
            !PlainFile(Path.Combine(folder, name + ".toml")) || !PlainFile(Path.Combine(folder, name + ".json"))) return null;

        string text = File.ReadAllText(file);
        var fields = new Dictionary<string, string>();
        foreach (string line in text.Split('\n'))
        {
            if (line.TrimStart().StartsWith('#')) continue;
            int at = line.IndexOf('=');
            if (at > 0) fields[line[..at].Trim()] = line[(at + 1)..].Trim();
        }
        if (fields.GetValueOrDefault("name") != name || !fields.TryGetValue("camera", out string? camera) ||
            !int.TryParse(fields.GetValueOrDefault("hour"), out int hour) || hour is < 0 or > 23) return null;
        string[] coordinates = camera.Split(',');
        if (coordinates.Length != 3 || !coordinates.All(value =>
            float.TryParse(value, NumberStyles.Float, CultureInfo.InvariantCulture, out float n) && float.IsFinite(n))) return null;
        string? weather = fields.GetValueOrDefault("weather") switch
        {
            "am_clear" => "sunny",
            "am_cloudy" => "overcast",
            "am_fog" => "fog",
            _ => null,
        };
        return weather is null ? null : new(name, camera, hour, weather, folder, text);
    }

    internal static IEnumerable<Spot> List(string benchmarks)
    {
        if (Root(benchmarks) is not { } root) yield break;
        foreach (string folder in Directory.EnumerateDirectories(root).OrderDescending(StringComparer.Ordinal))
        {
            Spot? spot;
            try { spot = Read(root, Path.GetFileName(folder)); }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { continue; }
            if (spot is not null) yield return spot;
        }
    }

    internal static Spot Get(string benchmarks, string name) =>
        Root(benchmarks) is { } root && Read(root, name) is { } spot ? spot :
            throw new IOException("That spot is missing or incomplete. Refresh My spots.");

    internal static void Delete(string benchmarks, string name)
    {
        var spot = Get(benchmarks, name);
        string[] files = [spot.Track, Path.Combine(spot.Folder, name + ".json"), Path.Combine(spot.Folder, "spot.txt")];
        // No recursive removal, even inside a genuine spot. Preserve any user additions.
        if (Directory.EnumerateFileSystemEntries(spot.Folder).Except(files, StringComparer.OrdinalIgnoreCase).Any())
            throw new IOException("This spot contains extra files. Move them out before deleting it.");
        foreach (string file in files) File.Delete(file);
        Directory.Delete(spot.Folder);
    }
}
