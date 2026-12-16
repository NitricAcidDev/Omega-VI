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

    // Omega's ReVIvedMP keybinds (Windows key codes): voice chat F2, chat Y, player list Z,
    // mod menu F8. ReVIvedMP's own defaults are voice F3 and chat T, but T is D-pad right in
    // Omega and F3 its stats overlay. A missing key is always filled in. A key still on
    // ReVIvedMP's default is moved to Omega's only once (firstTime), so a bind the user sets
    // later, even back to F3 or T, is kept.
    internal const int VoiceKey = 0x71, ChatKey = 0x59, PlayerListKey = 0x5A, ModMenuKey = 0x77;
    private const int RevivedVoiceDefault = 0x72, RevivedChatDefault = 0x54;

    internal static string SeedKeys(string? existing, bool firstTime)
    {
        var lines = (existing ?? "").Replace("\r\n", "\n").Split('\n').ToList();
        if (lines.Count > 0 && lines[^1].Length == 0) lines.RemoveAt(lines.Count - 1);
        int tableStart = lines.FindIndex(line => line.TrimStart().StartsWith('['));
        if (tableStart < 0) tableStart = lines.Count;

        // voice_key is top-level.
        int voice = lines.FindIndex(0, tableStart, line => KeyOf(line) == "voice_key");
        if (voice < 0)
        {
            lines.Insert(tableStart, "voice_key = " + VoiceKey);
            tableStart++;
        }
        else if (firstTime && ValueOf(lines[voice]) == RevivedVoiceDefault)
        {
            lines[voice] = "voice_key = " + VoiceKey;
        }

        // The rest live in [keys].
        int keys = lines.FindIndex(line => line.Trim() == "[keys]");
        if (keys < 0)
        {
            lines.Add("");
            lines.Add("[keys]");
            keys = lines.Count - 1;
        }
        int end = lines.FindIndex(keys + 1, line => line.TrimStart().StartsWith('['));
        if (end < 0) end = lines.Count;
        foreach (var (key, value, revivedDefault) in new[]
        {
            ("chat", ChatKey, RevivedChatDefault),
            ("player_list", PlayerListKey, -1),
            ("mod_menu", ModMenuKey, -1),
        })
        {
            int at = lines.FindIndex(keys + 1, end - keys - 1, line => KeyOf(line) == key);
            if (at < 0)
            {
                // After the last line of the table that holds something.
                int insert = end;
                while (insert > keys + 1 && lines[insert - 1].Trim().Length == 0) insert--;
                lines.Insert(insert, key + " = " + value);
                end++;
            }
            else if (firstTime && ValueOf(lines[at]) == revivedDefault)
            {
                lines[at] = key + " = " + value;
            }
        }
        return string.Join("\n", lines) + "\n";
    }

    private static int? ValueOf(string line)
    {
        int equals = line.IndexOf('=');
        return equals > 0 && int.TryParse(line[(equals + 1)..].Trim(), out int value) ? value : null;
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
