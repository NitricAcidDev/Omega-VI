using System.Text.RegularExpressions;

namespace OmegaLauncher;

/// Rename a saved spot, or copy it into a checkout's bench\custom folder.
internal static class BenchSpotFiles
{
    internal static bool ValidId(string name) =>
        Regex.IsMatch(name, @"\A[a-z0-9][a-z0-9-]{0,47}\z") &&
        !Regex.IsMatch(name, @"\A(con|prn|aux|nul|com[1-9]|lpt[1-9])\z");

    private static string[] Names(string id) => [id + ".toml", id + ".json", "spot.txt"];

    internal static void Rename(string benchmarks, string name, string next)
    {
        if (!ValidId(next)) throw new IOException("Use up to 48 lower-case letters, digits and dashes.");
        var spot = BenchSpots.Get(benchmarks, name);
        if (next == name) return;
        string target = Path.Combine(Path.GetDirectoryName(spot.Folder)!, next);
        if (Directory.Exists(target) || File.Exists(target)) throw new IOException("A spot with that name already exists.");
        string[] old = [.. Names(name).Select(file => Path.Combine(spot.Folder, file))];
        if (Directory.EnumerateFileSystemEntries(spot.Folder).Except(old, StringComparer.OrdinalIgnoreCase).Any())
            throw new IOException("This spot contains extra files. Move them out before renaming it.");

        string[] texts =
        [
            File.ReadAllText(old[0]).Replace($"# {name} (", $"# {next} (").Replace($"name = \"{name}\"", $"name = \"{next}\""),
            File.ReadAllText(old[1]).Replace($"\"name\": \"{name}\"", $"\"name\": \"{next}\"").Replace($"\"{name}.toml\"", $"\"{next}.toml\""),
            Regex.Replace(spot.Text, @"(?m)^name[ \t]*=[ \t]*[^\r\n]*", "name = " + next).Replace($"-Out {name}.toml", $"-Out {next}.toml"),
        ];
        // The new spot is written whole before the old one goes.
        Directory.CreateDirectory(target);
        try
        {
            string[] files = Names(next);
            for (int i = 0; i < files.Length; i++) File.WriteAllText(Path.Combine(target, files[i]), texts[i]);
        }
        catch
        {
            foreach (string file in Names(next)) File.Delete(Path.Combine(target, file));
            Directory.Delete(target);
            throw;
        }
        BenchSpots.Delete(benchmarks, name);
    }

    /// False when the checkout already has a different spot of this name and <paramref name="replace"/> is off.
    internal static bool AddToRepo(string benchmarks, string name, string checkout, string user, bool replace)
    {
        var spot = BenchSpots.Get(benchmarks, name);
        var files = Names(name).Select(file => (file, text: File.ReadAllText(Path.Combine(spot.Folder, file)))).ToArray();
        // Nothing that names this PC or its owner goes into the repository.
        string personal = @"[A-Za-z]:[\\/]|\\\\[A-Za-z0-9]|/(Users|home)/";
        if (user.Length > 2) personal += $@"|(?<![A-Za-z0-9]){Regex.Escape(user)}(?![A-Za-z0-9])";
        if (files.Any(f => Regex.IsMatch(f.text, personal, RegexOptions.IgnoreCase) ||
                Regex.IsMatch(name, personal, RegexOptions.IgnoreCase)))
            throw new IOException("This spot holds a folder path or your Windows user name. Rename it or edit it first.");

        string target = Path.Combine(checkout, "bench", "custom", name);
        if (!replace && files.Any(f => File.Exists(Path.Combine(target, f.file)) &&
                File.ReadAllText(Path.Combine(target, f.file)) != f.text))
            return false;
        Directory.CreateDirectory(target);
        foreach (var (file, text) in files) File.WriteAllText(Path.Combine(target, file), text);
        return true;
    }
}
