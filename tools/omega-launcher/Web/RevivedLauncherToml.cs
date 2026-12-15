namespace OmegaLauncher.Web;

/// Points the ReVIvedMP launcher's own settings (launcher.toml) at Omega's layer folder.
/// Only top-level keys before the first [table] are touched; everything else in the file
/// (hosting, recent servers, voice, theme) is kept as the user left it.
internal static class RevivedLauncherToml
{
    // Keys that would make ReVIvedMP start another exe or use other save/shader folders
    // than the ones Omega passes to its runner. Absent means the launcher's default.
    private static readonly string[] Dropped = { "layer_exe", "saves_data", "shaders_dir" };

    internal static string Connect(string? existing, string layerRoot, bool seriesX)
    {
        if (layerRoot.Contains('\'') || layerRoot.Contains('\n'))
            throw new ArgumentException("The ReVIvedMP layer folder path cannot be written to launcher.toml.", nameof(layerRoot));
        var wanted = new Dictionary<string, string>
        {
            ["larp_root"] = "'" + layerRoot + "'",
            ["console"] = seriesX ? "\"SeriesX\"" : "\"SeriesS\"",
        };
        var lines = (existing ?? "").Replace("\r\n", "\n").Split('\n').ToList();
        if (lines.Count > 0 && lines[^1].Length == 0) lines.RemoveAt(lines.Count - 1);
        int tableStart = lines.FindIndex(line => line.TrimStart().StartsWith('['));
        if (tableStart < 0) tableStart = lines.Count;

        var result = new List<string>();
        var written = new HashSet<string>();
        for (int index = 0; index < lines.Count; index++)
        {
            string line = lines[index];
            if (index < tableStart && KeyOf(line) is { } key)
            {
                if (Dropped.Contains(key)) continue;
                if (wanted.TryGetValue(key, out string? value))
                {
                    if (written.Add(key)) result.Add(key + " = " + value);
                    continue;
                }
            }
            if (index == tableStart) AddMissing(result, wanted, written);
            result.Add(line);
        }
        if (tableStart >= lines.Count) AddMissing(result, wanted, written);
        return string.Join("\n", result) + "\n";
    }

    private static void AddMissing(List<string> result, Dictionary<string, string> wanted, HashSet<string> written)
    {
        // Missing keys go at the very top, before any table, so TOML keeps them top-level.
        int at = 0;
        foreach (var (key, value) in wanted)
            if (written.Add(key)) result.Insert(at++, key + " = " + value);
    }

    private static string? KeyOf(string line)
    {
        int equals = line.IndexOf('=');
        if (equals <= 0) return null;
        string key = line[..equals].Trim();
        return key.Length > 0 && key.All(c => char.IsAsciiLetterOrDigit(c) || c == '_') ? key : null;
    }
}
