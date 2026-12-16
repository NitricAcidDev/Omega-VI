using System.Text.Json;
using System.Text.RegularExpressions;

namespace OmegaLauncher.Web;

/// <summary>
/// Pure release logic for the mod updater: version parsing and ordering, which tags a mod may
/// follow, and picking the newest release from a GitHub response. No I/O, so it is unit tested.
/// </summary>
internal static class ModReleases
{
    /// <summary>Tags each mod may follow. Anything else (betas, side builds like "-l4.1.15") is ignored.</summary>
    public static string TagPattern(string id) => id switch
    {
        "trainer" => @"^v0\.[0-9]+\.[0-9]+$",
        "kerosene" => @"^v[0-9]+\.[0-9]+\.[0-9]+(?:-alpha)?$",
        "meritline" => @"^v1\.[0-9]+\.[0-9]+$",
        "viMp" => @"^v[0-9]+\.[0-9]+\.[0-9]+$",
        "revivedMp" => @"^v[0-9]+\.[0-9]+\.[0-9]+$",
        _ => @"^v[0-9]+\.[0-9]+\.[0-9]+$",
    };

    /// <summary>Whether GitHub may flag this mod's releases as pre-releases and still be offered.</summary>
    public static bool AllowsPrerelease(string id) => id is "kerosene" or "meritline";

    private sealed record Parsed(long[] Core, string[] Pre);

    private static Parsed? Parse(string? version)
    {
        if (string.IsNullOrWhiteSpace(version)) return null;
        string text = version.Trim().TrimStart('v', 'V');
        int plus = text.IndexOf('+');
        if (plus >= 0) text = text[..plus];
        string[] halves = text.Split('-', 2);
        string[] numbers = halves[0].Split('.');
        if (numbers.Length is 0 or > 4) return null;
        var core = new long[4];
        for (int i = 0; i < numbers.Length; i++)
            if (!long.TryParse(numbers[i], out core[i]) || core[i] < 0) return null;
        return new(core, halves.Length > 1 ? halves[1].Split('.') : []);
    }

    /// <summary>Semantic-version order: 0.3.2 &lt; 0.3.10, 0.3.3-beta.2 &lt; 0.3.3. Null when unparseable.</summary>
    public static int? Compare(string? left, string? right)
    {
        if (Parse(left) is not { } a || Parse(right) is not { } b) return null;
        for (int i = 0; i < 4; i++)
            if (a.Core[i] != b.Core[i]) return a.Core[i].CompareTo(b.Core[i]);
        if (a.Pre.Length == 0 || b.Pre.Length == 0) return b.Pre.Length.CompareTo(a.Pre.Length); // a release beats its pre-releases
        for (int i = 0; i < Math.Min(a.Pre.Length, b.Pre.Length); i++)
        {
            bool aNumber = long.TryParse(a.Pre[i], out long x), bNumber = long.TryParse(b.Pre[i], out long y);
            int order = aNumber && bNumber ? x.CompareTo(y)
                : aNumber != bNumber ? (aNumber ? -1 : 1)
                : string.CompareOrdinal(a.Pre[i], b.Pre[i]);
            if (order != 0) return Math.Sign(order);
        }
        return a.Pre.Length.CompareTo(b.Pre.Length);
    }

    /// <summary>True when <paramref name="available"/> should replace <paramref name="installed"/>.</summary>
    public static bool NeedsUpdate(string? installed, string available)
    {
        if (string.IsNullOrWhiteSpace(installed)) return true;
        string a = installed.Trim().TrimStart('v', 'V'), b = available.Trim().TrimStart('v', 'V');
        if (string.Equals(a, b, StringComparison.OrdinalIgnoreCase)) return false;
        // An unreadable marker (a commit hash, a hand edit) cannot be ordered: take the pinned release.
        return Compare(available, installed) is not { } order || order > 0;
    }

    /// <summary>The newest tag matching <paramref name="pattern"/>, or null.</summary>
    public static string? Newest(IEnumerable<string?> tags, string pattern)
    {
        string? best = null;
        foreach (string? tag in tags)
        {
            if (tag is null || !Regex.IsMatch(tag, pattern, RegexOptions.None, TimeSpan.FromSeconds(1))) continue;
            if (best is null || Compare(tag, best) is > 0) best = tag;
        }
        return best;
    }

    /// <summary>Newest wanted tag in a GitHub "list releases" response. Drafts are never offered.</summary>
    public static string? FromReleaseList(string json, string pattern, bool allowPrerelease)
    {
        using var document = JsonDocument.Parse(json);
        if (document.RootElement.ValueKind != JsonValueKind.Array) return null;
        var tags = new List<string?>();
        foreach (JsonElement release in document.RootElement.EnumerateArray())
        {
            if (release.ValueKind != JsonValueKind.Object) continue;
            if (Flag(release, "draft") || (!allowPrerelease && Flag(release, "prerelease"))) continue;
            if (release.TryGetProperty("tag_name", out var tag) && tag.ValueKind == JsonValueKind.String)
                tags.Add(tag.GetString());
        }
        return Newest(tags, pattern);
    }

    /// <summary>Newest wanted tag in a project's releases.atom feed (not subject to the API rate limit).</summary>
    public static string? FromAtomFeed(string xml, string pattern)
    {
        var tags = Regex.Matches(xml, "releases/tag/([^\"'<>?#]+)")
            .Select(match => Uri.UnescapeDataString(match.Groups[1].Value));
        return Newest(tags, pattern);
    }

    private static bool Flag(JsonElement element, string name) =>
        element.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.True;
}
