using System.Net;
using System.Text.RegularExpressions;

namespace OmegaLauncher.Web;

/// Finds which owned-content packs the selected game folder carries, and the
/// labels the launcher shows for them. Each pack's display name comes from
/// MicrosoftGame.config (ShellVisuals DefaultDisplayName) or the package
/// manifest (DisplayName), including packs beside or under that folder, or
/// from a local dlc-names.txt beside the game or in the launcher state
/// folder. When that name cannot be read, the first pack is DLC 1 and the
/// second is DLC 2. When the files do not say which pack is present, both of
/// those fallback labels stay visible.
internal static class GameDlc
{
    internal const string SpecialEditionLabel = "DLC 1";
    internal const string BonusPackLabel = "DLC 2";
    internal const string SpecialEditionStoreId = "9PN4LLBR8RCH";
    internal const string BonusPackStoreId = "9PLVSSH8849X";
    internal const string UltimateEditionStoreId = "9NNZSNHLR63L";
    internal const string OwnDlc1Key = "OMEGA_OWN_DLC_1";
    internal const string OwnDlc2Key = "OMEGA_OWN_DLC_2";
    internal const string LegacyOwnDlc1Key = "OMEGA_OWN_ULTIMATE_EDITION";
    internal const string LegacyOwnDlc2Key = "OMEGA_OWN_VICE_CITY_PACK";
    internal const string LocalNamesFileName = "dlc-names.txt";

    internal readonly record struct Scan(
        bool Known,
        bool SpecialEdition,
        bool BonusPack,
        string? SpecialEditionName = null,
        string? BonusPackName = null)
    {
        internal bool ShowSpecialEdition => !Known || SpecialEdition;
        internal bool ShowBonusPack => !Known || BonusPack;
        internal string SpecialEditionLabel =>
            string.IsNullOrWhiteSpace(SpecialEditionName) ? GameDlc.SpecialEditionLabel : SpecialEditionName;
        internal string BonusPackLabel =>
            string.IsNullOrWhiteSpace(BonusPackName) ? GameDlc.BonusPackLabel : BonusPackName;
    }

    static readonly string[] SpecialEditionMarkers =
    [
        SpecialEditionStoreId,
        UltimateEditionStoreId,
        "SpecialEditionContent",
    ];

    static readonly string[] BonusPackMarkers =
    [
        BonusPackStoreId,
        "DayOneContent",
    ];

    const int MaxDepth = 6;
    const int MaxEntries = 40_000;
    const int MaxManifestBytes = 256 * 1024;
    const int MaxLabelLength = 256;

    static readonly Regex DefaultDisplayName = new(
        @"DefaultDisplayName\s*=\s*[""']([^""']+)[""']",
        RegexOptions.IgnoreCase | RegexOptions.CultureInvariant | RegexOptions.Compiled);
    static readonly Regex AppxDisplayName = new(
        @"<(?:[\w.]+:)?DisplayName(?:\s[^>]*)?>([^<]+)</(?:[\w.]+:)?DisplayName>",
        RegexOptions.IgnoreCase | RegexOptions.CultureInvariant | RegexOptions.Compiled);
    static readonly Regex VisualElementsDisplayName = new(
        @"VisualElements\b[^>]*\bDisplayName\s*=\s*[""']([^""']+)[""']",
        RegexOptions.IgnoreCase | RegexOptions.CultureInvariant | RegexOptions.Compiled);
    static readonly Regex LocalNameLine = new(
        @"^(?:DLC\s*)?([12])\s*[=:]\s*(.+)$",
        RegexOptions.IgnoreCase | RegexOptions.CultureInvariant | RegexOptions.Compiled);

    internal static Scan Find(string? gameDirectory)
    {
        if (string.IsNullOrWhiteSpace(gameDirectory)) return WithLocalNames(default, null);
        try
        {
            if (!Directory.Exists(gameDirectory)) return WithLocalNames(default, gameDirectory);
            bool special = false, bonus = false;
            string? specialName = null, bonusName = null;
            int seen = 0;
            ConsiderPath(gameDirectory, ref special, ref bonus);
            ScanPackageRoot(gameDirectory, ref special, ref bonus, ref specialName, ref bonusName);
            ScanTree(gameDirectory, 0, ref special, ref bonus, ref specialName, ref bonusName, ref seen);
            string? parent = Directory.GetParent(gameDirectory)?.FullName;
            if (parent is not null)
                ScanBeside(gameDirectory, parent, ref special, ref bonus, ref specialName, ref bonusName, ref seen);
            bool known = special || bonus;
            return WithLocalNames(new Scan(known, special, bonus, specialName, bonusName), gameDirectory);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or ArgumentException)
        {
            return WithLocalNames(default, gameDirectory);
        }
    }

    internal static Dictionary<string, string> ForLaunch(IReadOnlyDictionary<string, string> values, Scan scan)
    {
        var next = new Dictionary<string, string>(values);
        AdoptLegacyOwnedKeys(next);
        if (!scan.Known) return next;
        if (!scan.SpecialEdition)
        {
            next[OwnDlc1Key] = "";
            next[LegacyOwnDlc1Key] = "";
        }
        if (!scan.BonusPack)
        {
            next[OwnDlc2Key] = "";
            next[LegacyOwnDlc2Key] = "";
        }
        return next;
    }

    /// Saved files may still use the old owned-content keys. Copy those values
    /// onto the current keys when the current keys are absent.
    internal static void AdoptLegacyOwnedKeys(IDictionary<string, string> values)
    {
        AdoptLegacyKey(values, OwnDlc1Key, LegacyOwnDlc1Key);
        AdoptLegacyKey(values, OwnDlc2Key, LegacyOwnDlc2Key);
    }

    internal static bool OwnsDlc1(IReadOnlyDictionary<string, string> values) =>
        OwnedOn(values, OwnDlc1Key, LegacyOwnDlc1Key);

    internal static bool OwnsDlc2(IReadOnlyDictionary<string, string> values) =>
        OwnedOn(values, OwnDlc2Key, LegacyOwnDlc2Key);

    static Scan WithLocalNames(Scan scan, string? gameDirectory)
    {
        string? specialName = scan.SpecialEditionName;
        string? bonusName = scan.BonusPackName;
        ApplyLocalNames(gameDirectory, ref specialName, ref bonusName);
        return scan with { SpecialEditionName = specialName, BonusPackName = bonusName };
    }

    static void ApplyLocalNames(string? gameDirectory, ref string? specialName, ref string? bonusName)
    {
        if (specialName is not null && bonusName is not null) return;
        foreach (string path in LocalNameFiles(gameDirectory))
        {
            ReadLocalNameFile(path, ref specialName, ref bonusName);
            if (specialName is not null && bonusName is not null) return;
        }
    }

    static IEnumerable<string> LocalNameFiles(string? gameDirectory)
    {
        if (!string.IsNullOrWhiteSpace(gameDirectory))
            yield return Path.Combine(gameDirectory, LocalNamesFileName);
        string? state = Environment.GetEnvironmentVariable("OMEGA_LAUNCHER_STATE");
        if (!string.IsNullOrWhiteSpace(state))
        {
            yield return Path.Combine(state, LocalNamesFileName);
            yield break;
        }
        string local = Environment.GetEnvironmentVariable("LOCALAPPDATA") is { Length: > 0 } path
            ? path : Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
        if (string.IsNullOrWhiteSpace(local)) yield break;
        yield return Path.Combine(local, "Omega", "launcher-ng", LocalNamesFileName);
        yield return Path.Combine(local, "Omega", LocalNamesFileName);
    }

    static void ReadLocalNameFile(string path, ref string? specialName, ref string? bonusName)
    {
        try
        {
            var info = new FileInfo(path);
            if (!info.Exists || info.Length == 0 || info.Length > MaxManifestBytes) return;
            foreach (string raw in File.ReadAllLines(path))
            {
                string line = raw.Trim();
                if (line.Length == 0 || line.StartsWith('#') || line.StartsWith(';')) continue;
                Match match = LocalNameLine.Match(line);
                if (!match.Success) continue;
                string? label = CleanLabel(match.Groups[2].Value);
                if (label is null) continue;
                if (match.Groups[1].Value == "1") specialName ??= label;
                else bonusName ??= label;
            }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
    }

    static void AdoptLegacyKey(IDictionary<string, string> values, string current, string legacy)
    {
        if (values.ContainsKey(current)) return;
        if (values.TryGetValue(legacy, out string? value)) values[current] = value;
    }

    static bool OwnedOn(IReadOnlyDictionary<string, string> values, string current, string legacy)
    {
        // A new install has no saved line, and both packs start on. A saved off
        // value, including an older key, stays off.
        if (values.TryGetValue(current, out string? value)) return value == "1";
        if (values.TryGetValue(legacy, out value)) return value == "1";
        return true;
    }

    static void ScanBeside(string gameDirectory, string parent, ref bool special, ref bool bonus,
        ref string? specialName, ref string? bonusName, ref int seen)
    {
        IEnumerable<string> siblings;
        try { siblings = Directory.EnumerateFileSystemEntries(parent); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return; }
        foreach (string sibling in siblings)
        {
            try
            {
                if (string.Equals(sibling, gameDirectory, StringComparison.OrdinalIgnoreCase)) continue;
                ConsiderPath(sibling, ref special, ref bonus);
                if (Directory.Exists(sibling))
                {
                    ScanPackageRoot(sibling, ref special, ref bonus, ref specialName, ref bonusName);
                    if (LooksLikePack(Path.GetFileName(sibling)) || PackageCarriesPack(sibling))
                        ScanTree(sibling, 1, ref special, ref bonus, ref specialName, ref bonusName, ref seen);
                }
                else if (File.Exists(sibling))
                    ReadManifest(sibling, ref special, ref bonus, ref specialName, ref bonusName);
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
            if (special && bonus && specialName is not null && bonusName is not null) break;
        }
    }

    static void ScanPackageRoot(string directory, ref bool special, ref bool bonus,
        ref string? specialName, ref string? bonusName)
    {
        foreach (string folder in new[] { directory, Path.Combine(directory, "Content") })
        {
            if (!Directory.Exists(folder)) continue;
            IEnumerable<string> files;
            try { files = Directory.EnumerateFiles(folder); }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { continue; }
            foreach (string path in files)
                ReadManifest(path, ref special, ref bonus, ref specialName, ref bonusName);
        }
    }

    static bool PackageCarriesPack(string directory)
    {
        bool special = false, bonus = false;
        string? specialName = null, bonusName = null;
        ScanPackageRoot(directory, ref special, ref bonus, ref specialName, ref bonusName);
        return special || bonus;
    }

    static void ScanTree(string directory, int depth, ref bool special, ref bool bonus,
        ref string? specialName, ref string? bonusName, ref int seen)
    {
        if (depth > MaxDepth || seen >= MaxEntries) return;
        if (special && bonus && specialName is not null && bonusName is not null) return;
        IEnumerable<string> entries;
        try { entries = Directory.EnumerateFileSystemEntries(directory); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return; }
        foreach (string path in entries)
        {
            if (seen++ >= MaxEntries) return;
            if (special && bonus && specialName is not null && bonusName is not null) return;
            ConsiderPath(path, ref special, ref bonus);
            if (File.Exists(path)) ReadManifest(path, ref special, ref bonus, ref specialName, ref bonusName);
            else if (Directory.Exists(path))
                ScanTree(path, depth + 1, ref special, ref bonus, ref specialName, ref bonusName, ref seen);
        }
    }

    static void ConsiderPath(string path, ref bool special, ref bool bonus)
    {
        string name = Path.GetFileName(path);
        if (Matches(name, SpecialEditionMarkers)) special = true;
        if (Matches(name, BonusPackMarkers)) bonus = true;
    }

    static void ReadManifest(string path, ref bool special, ref bool bonus,
        ref string? specialName, ref string? bonusName)
    {
        string name = Path.GetFileName(path);
        if (!IsManifest(name)) return;
        try
        {
            var info = new FileInfo(path);
            if (!info.Exists || info.Length == 0 || info.Length > MaxManifestBytes) return;
            string text = File.ReadAllText(path);
            bool specialHit = Matches(text, SpecialEditionMarkers) || AncestorsMatch(path, SpecialEditionMarkers);
            bool bonusHit = Matches(text, BonusPackMarkers) || AncestorsMatch(path, BonusPackMarkers);
            if (specialHit) special = true;
            if (bonusHit) bonus = true;
            if (specialHit == bonusHit) return;
            string? display = ReadDisplayName(name, text);
            if (display is null) return;
            if (specialHit) specialName ??= display;
            else bonusName ??= display;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
    }

    static string? ReadDisplayName(string fileName, string text)
    {
        Match match;
        if (fileName.Equals("MicrosoftGame.config", StringComparison.OrdinalIgnoreCase))
            match = DefaultDisplayName.Match(text);
        else if (fileName.Equals("AppxManifest.xml", StringComparison.OrdinalIgnoreCase))
        {
            match = AppxDisplayName.Match(text);
            if (!match.Success) match = VisualElementsDisplayName.Match(text);
        }
        else
        {
            match = DefaultDisplayName.Match(text);
            if (!match.Success) match = AppxDisplayName.Match(text);
        }
        if (!match.Success) return null;
        return CleanLabel(match.Groups[1].Value);
    }

    static string? CleanLabel(string raw)
    {
        string value = WebUtility.HtmlDecode(raw).Trim();
        if (value.Length == 0 || value.Length > MaxLabelLength) return null;
        if (value.StartsWith("ms-resource:", StringComparison.OrdinalIgnoreCase)) return null;
        foreach (char c in value)
            if (char.IsControl(c)) return null;
        return value;
    }

    static bool AncestorsMatch(string path, string[] markers)
    {
        string? directory = Path.GetDirectoryName(path);
        for (int depth = 0; depth < MaxDepth && directory is not null; depth++)
        {
            if (Matches(Path.GetFileName(directory), markers)) return true;
            directory = Path.GetDirectoryName(directory);
        }
        return false;
    }

    static bool IsManifest(string name) =>
        !name.Equals(LocalNamesFileName, StringComparison.OrdinalIgnoreCase) &&
        (name.Equals("MicrosoftGame.config", StringComparison.OrdinalIgnoreCase) ||
        name.Equals("AppxManifest.xml", StringComparison.OrdinalIgnoreCase) ||
        name.Contains("dlc", StringComparison.OrdinalIgnoreCase) ||
        name.Contains("package", StringComparison.OrdinalIgnoreCase) ||
        name.Contains("store", StringComparison.OrdinalIgnoreCase));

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
