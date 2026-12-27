using System.Text.Json;

namespace OmegaLauncher;

internal static class PlayerProfiles
{
    internal const int Count = 4;
    private sealed record ProfileIndex(int Selected, string[] Names);
    private static string IndexPath => Path.Combine(OmegaPaths.Root, "player-profiles.json");
    private static ProfileIndex index = Read();
    internal static int Active { get; } = index.Selected;
    internal static string Root => Active == 0 ? OmegaPaths.Root :
        Path.Combine(OmegaPaths.Root, "profiles", (Active + 1).ToString(System.Globalization.CultureInfo.InvariantCulture));
    internal static string Data => Path.Combine(Root, "data");
    internal static string FirstLauncherState => Path.Combine(OmegaPaths.Root, "launcher-ng");

    private static ProfileIndex Read()
    {
        var defaults = new ProfileIndex(0, Enumerable.Range(1, Count).Select(i => $"Player {i}").ToArray());
        try
        {
            if (File.Exists(IndexPath) && JsonSerializer.Deserialize<ProfileIndex>(File.ReadAllText(IndexPath)) is { } value &&
                value.Selected is >= 0 and < Count && value.Names is { Length: Count })
                return value;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException) { }
        return defaults;
    }

    internal static string[] Names => (string[])index.Names.Clone();

    internal static object[] Entries() => index.Names.Select((name, id) => new { id, name }).Cast<object>().ToArray();

    internal static void Rename(string name)
    {
        name = name.Trim();
        if (name.Length is < 1 or > 32 || name.Any(char.IsControl))
            throw new ArgumentException("Enter a profile name of 1 to 32 characters.");
        string[] names = (string[])index.Names.Clone();
        names[Active] = name;
        Save(index with { Names = names });
    }

    internal static void Select(int selected)
    {
        if (selected is < 0 or >= Count) throw new ArgumentException("Choose one of the four profiles.");
        Save(index with { Selected = selected });
    }

    private static void Save(ProfileIndex next)
    {
        Directory.CreateDirectory(OmegaPaths.Root);
        string staged = IndexPath + "." + Guid.NewGuid().ToString("N") + ".tmp";
        try
        {
            File.WriteAllText(staged, JsonSerializer.Serialize(next));
            File.Move(staged, IndexPath, overwrite: true);
            index = next;
        }
        finally { File.Delete(staged); }
    }
}
