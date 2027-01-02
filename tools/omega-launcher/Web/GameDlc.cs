namespace OmegaLauncher.Web;

/// Finds which owned-content packs the game folder actually carries, and the
/// labels the launcher shows for them. The first pack is DLC 1 and the second
/// is DLC 2. When the files do not say which pack is present, both of those
/// labels stay visible.
internal static class GameDlc
{
    internal const string SpecialEditionLabel = "DLC 1";
    internal const string BonusPackLabel = "DLC 2";
    internal const string SpecialEditionStoreId = "9PN4LLBR8RCH";
    internal const string BonusPackStoreId = "9PLVSSH8849X";
    internal const string UltimateEditionStoreId = "9NNZSNHLR63L";

    internal readonly record struct Scan(bool Known, bool SpecialEdition, bool BonusPack)
    {
        internal bool ShowSpecialEdition => !Known || SpecialEdition;
        internal bool ShowBonusPack => !Known || BonusPack;
    }

    static readonly string[] SpecialEditionMarkers =
    [
        SpecialEditionStoreId,
        UltimateEditionStoreId,
        "SpecialEditionContent",
        "Special Edition Content",
        "Ultimate Edition",
    ];

    static readonly string[] BonusPackMarkers =
    [
        BonusPackStoreId,
        "DayOneContent",
        "Vintage Vice City",
        "VintageViceCity",
        "Vintage VC Pack",
    ];

    const int MaxDepth = 6;
    const int MaxEntries = 40_000;
    const int MaxManifestBytes = 256 * 1024;

    internal static Scan Find(string? gameDirectory)
    {
        if (string.IsNullOrWhiteSpace(gameDirectory)) return default;
        try
        {
            if (!Directory.Exists(gameDirectory)) return default;
            bool special = false, bonus = false;
            int seen = 0;
            ConsiderPath(gameDirectory, ref special, ref bonus);
            ScanTree(gameDirectory, 0, ref special, ref bonus, ref seen);
            string? parent = Directory.GetParent(gameDirectory)?.FullName;
            if (parent is not null)
            {
                foreach (string sibling in Directory.EnumerateFileSystemEntries(parent))
                {
                    if (string.Equals(sibling, gameDirectory, StringComparison.OrdinalIgnoreCase)) continue;
                    ConsiderPath(sibling, ref special, ref bonus);
                    if (Directory.Exists(sibling) && LooksLikePack(Path.GetFileName(sibling)))
                        ScanTree(sibling, 1, ref special, ref bonus, ref seen);
                    if (special && bonus) break;
                }
            }
            bool known = special || bonus;
            return new Scan(known, special, bonus);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or ArgumentException)
        {
            return default;
        }
    }

    internal static Dictionary<string, string> ForLaunch(IReadOnlyDictionary<string, string> values, Scan scan)
    {
        if (!scan.Known) return values as Dictionary<string, string> ?? new Dictionary<string, string>(values);
        var next = new Dictionary<string, string>(values);
        if (!scan.SpecialEdition) next["OMEGA_OWN_ULTIMATE_EDITION"] = "";
        if (!scan.BonusPack) next["OMEGA_OWN_VICE_CITY_PACK"] = "";
        return next;
    }

    static void ScanTree(string directory, int depth, ref bool special, ref bool bonus, ref int seen)
    {
        if (depth > MaxDepth || seen >= MaxEntries || (special && bonus)) return;
        IEnumerable<string> entries;
        try { entries = Directory.EnumerateFileSystemEntries(directory); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return; }
        foreach (string path in entries)
        {
            if (seen++ >= MaxEntries || (special && bonus)) return;
            ConsiderPath(path, ref special, ref bonus);
            if (File.Exists(path)) ReadManifest(path, ref special, ref bonus);
            else if (Directory.Exists(path)) ScanTree(path, depth + 1, ref special, ref bonus, ref seen);
        }
    }

    static void ConsiderPath(string path, ref bool special, ref bool bonus)
    {
        string name = Path.GetFileName(path);
        if (Matches(name, SpecialEditionMarkers)) special = true;
        if (Matches(name, BonusPackMarkers)) bonus = true;
    }

    static void ReadManifest(string path, ref bool special, ref bool bonus)
    {
        string name = Path.GetFileName(path);
        if (!IsManifest(name)) return;
        try
        {
            var info = new FileInfo(path);
            if (!info.Exists || info.Length == 0 || info.Length > MaxManifestBytes) return;
            string text = File.ReadAllText(path);
            if (Matches(text, SpecialEditionMarkers)) special = true;
            if (Matches(text, BonusPackMarkers)) bonus = true;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
    }

    static bool IsManifest(string name) =>
        name.Equals("MicrosoftGame.config", StringComparison.OrdinalIgnoreCase) ||
        name.Equals("AppxManifest.xml", StringComparison.OrdinalIgnoreCase) ||
        name.Contains("dlc", StringComparison.OrdinalIgnoreCase) ||
        name.Contains("package", StringComparison.OrdinalIgnoreCase) ||
        name.Contains("store", StringComparison.OrdinalIgnoreCase);

    static bool LooksLikePack(string name) =>
        Matches(name, SpecialEditionMarkers) || Matches(name, BonusPackMarkers) ||
        name.Contains("dlc", StringComparison.OrdinalIgnoreCase) ||
        name.Contains("content", StringComparison.OrdinalIgnoreCase);

    static bool Matches(string text, string[] markers)
    {
        foreach (string marker in markers)
            if (text.Contains(marker, StringComparison.OrdinalIgnoreCase)) return true;
        return false;
    }
}
