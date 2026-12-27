using System.Text.Json;

namespace OmegaLauncher.Web;

/// The player's mix before the first built-in tier. Keep a row across tier
/// changes only while it still has the value that the launcher applied.
internal sealed record QualityRestore(Dictionary<string, QualityRestore.Change> Rows)
{
    internal sealed record Change(string Before, string Applied);

    internal static QualityRestore? Read(string path)
    {
        try
        {
            if (!File.Exists(path) || new FileInfo(path).Length > 64 * 1024) return null;
            var saved = JsonSerializer.Deserialize<QualityRestore>(File.ReadAllText(path));
            return saved?.Rows is { Count: > 0 } &&
                saved.Rows.Values.All(change => change is { Before: not null, Applied: not null }) ? saved : null;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException)
        {
            return null;
        }
    }

    internal static QualityRestore Capture(QualityRestore? previous, Dictionary<string, string> current,
        Dictionary<string, string> applying)
    {
        var rows = new Dictionary<string, Change>(StringComparer.Ordinal);
        foreach (var (key, value) in current)
        {
            var before = previous?.Rows.GetValueOrDefault(key) is { } old && old.Applied == value
                ? old.Before : value;
            var next = applying.GetValueOrDefault(key, value);
            if (before != next) rows[key] = new(before, next);
        }
        return new(rows);
    }

    // The caller supplies only keys owned by the built-in tiers. A file
    // from another version must never write arbitrary launcher settings.
    internal Dictionary<string, string> Restore(Dictionary<string, string> current) =>
        current.Where(row => Rows.TryGetValue(row.Key, out var change) && change.Applied == row.Value)
            .ToDictionary(row => row.Key, row => Rows[row.Key].Before, StringComparer.Ordinal);
}
