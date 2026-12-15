using System.Globalization;
using System.Text;

namespace OmegaLauncher.Web;

/// Play time on Home: the runner's count (runner-230, omega-playtime.txt in the title's data
/// folder) and the game's own save slots. A slot's header blob ("1", "Save Game Header") is
/// plain: the time it was saved (Unix seconds at 0x10) and its name (UTF-16 from 0x24, such as
/// "(Autosave) Welcome to Vice City"). The play time inside a save is in its enciphered body,
/// which nothing here can read, so a save made before the count shows no time until it is
/// saved again.
internal sealed partial class Backend
{
    private const string PlaytimeFile = "omega-playtime.txt";
    private (DateTime stamp, object state)? playtimeCache;

    private sealed record PlaytimeSave(string Name, long Seconds, bool Whole);

    /// The four play time categories and where each keeps its title folders (a title folder holds
    /// omega-playtime.txt and the game's saves): Story is data\, Sandbox is Single Player's
    /// sandbox-single\, VI-MP its own data folder and ReVIved (ReVIvedMP) its saves folder.
    private static (string key, string label, string root)[] PlaytimeCategories(string data) =>
    [
        ("story", "Story", data),
        ("sandbox", "Sandbox", SoloSandboxRoot),
        ("vimp", "VI-MP", ViMpData),
        ("revived", "ReVIved", Path.Combine(RevivedMpData, "saves")),
    ];

    private object PlaytimeState()
    {
        string data = Launcher.PreviewMode ? PlayerProfiles.Data : Path.Combine(OmegaPaths.Root, "data");
        // Read again only when a count file or a save changed.
        DateTime stamp = DateTime.MinValue;
        try
        {
            var roots = PlaytimeCategories(data).Select(c => c.root)
                .Concat([KeroseneSessionSaves, KeroseneGuestData, SandboxPlaytime]);
            foreach (string title in roots.Where(Directory.Exists).SelectMany(Directory.EnumerateDirectories))
            {
                foreach (string path in new[] { Path.Combine(title, PlaytimeFile), Path.Combine(title, "saves") })
                {
                    var t = File.Exists(path) ? File.GetLastWriteTimeUtc(path) : Directory.Exists(path) ? LatestWrite(path) : DateTime.MinValue;
                    if (t > stamp) stamp = t;
                }
            }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        if (playtimeCache is { } cached && cached.stamp == stamp) return cached.state;
        var state = ReadPlaytime(data);
        playtimeCache = (stamp, state);
        return state;
    }

    private static DateTime LatestWrite(string saves)
    {
        var latest = DateTime.MinValue;
        foreach (string dir in Directory.EnumerateDirectories(saves, "*", SearchOption.AllDirectories))
        {
            var t = Directory.GetLastWriteTimeUtc(dir);
            if (t > latest) latest = t;
        }
        return latest;
    }

    private static object ReadPlaytime(string data)
    {
        long since = 0, estimate = 0;
        bool counted = false;
        var seconds = new Dictionary<string, long>();
        var saves = new List<(long at, object save)>();
        foreach (var (key, label, root) in PlaytimeCategories(data))
        {
            long total = 0;
            try
            {
                foreach (string title in Directory.Exists(root) ? Directory.EnumerateDirectories(root) : [])
                {
                    var known = new Dictionary<string, PlaytimeSave>(StringComparer.Ordinal);
                    string file = Path.Combine(title, PlaytimeFile);
                    if (File.Exists(file))
                    {
                        counted = true;
                        foreach (string line in File.ReadAllLines(file))
                        {
                            string[] f = line.Split('\t');
                            if (f.Length >= 2 && f[0] == "total" && long.TryParse(f[1], out long t)) total += t;
                            else if (f.Length >= 2 && f[0] == "since" && long.TryParse(f[1], out long s) && (since == 0 || s < since)) since = s;
                            else if (f.Length >= 4 && f[0] == "save" && long.TryParse(f[2], out long sec)) known[f[1]] = new PlaytimeSave(f[1], sec, f[3] == "1");
                        }
                    }
                    // An estimate of the play before the count, already added to the count
                    // (omega-playtime-estimate.txt: "estimate <seconds> <saves> <count began>").
                    string guess = Path.Combine(title, "omega-playtime-estimate.txt");
                    if (File.Exists(guess))
                    {
                        foreach (string line in File.ReadAllLines(guess))
                        {
                            string[] f = line.Split('\t');
                            if (f.Length >= 2 && f[0] == "estimate" && long.TryParse(f[1], out long e)) estimate += e;
                        }
                    }
                    string saveRoot = Path.Combine(title, "saves");
                    if (!Directory.Exists(saveRoot)) saveRoot = title;
                    foreach (string container in Directory.EnumerateDirectories(saveRoot, "SARC*~*", SearchOption.AllDirectories))
                    {
                        string name = Path.GetFileName(container).Split('~')[0];
                        string? version = Directory.EnumerateDirectories(container, "v*")
                            .OrderByDescending(v => long.TryParse(Path.GetFileName(v)[1..], out long n) ? n : -1)
                            .FirstOrDefault();
                        if (version is null) continue;
                        var (savedAt, header) = ReadSaveHeader(Path.Combine(version, "1"));
                        known.TryGetValue(name, out var count);
                        saves.Add((savedAt, new
                        {
                            name,
                            mode = key,
                            modeLabel = label,
                            label = string.IsNullOrWhiteSpace(header) ? name : header,
                            savedAt = savedAt > 0 ? DateTimeOffset.FromUnixTimeSeconds(savedAt).LocalDateTime.ToString("d MMM yyyy, HH:mm", CultureInfo.InvariantCulture) : null,
                            seconds = count?.Seconds,
                            whole = count?.Whole ?? false,
                            hours = count is null ? null : Hours(count.Seconds),
                        }));
                    }
                }
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
            seconds[key] = total;
        }
        // Older Sandbox multiplayer sessions count as Sandbox; Kerosene co-op keeps its own total.
        long sandbox = seconds["sandbox"] + ReadModeSeconds(SandboxPlaytime);
        long coOp = ReadModeSeconds(KeroseneSessionSaves) + ReadModeSeconds(KeroseneGuestData);
        long story = seconds["story"], viMp = seconds["vimp"], revived = seconds["revived"];
        return new
        {
            counted = counted || sandbox > 0 || coOp > 0,
            total = Hours(story + sandbox + viMp + revived + coOp),
            story = Hours(story),
            sandbox = Hours(sandbox),
            viMp = Hours(viMp),
            revived = Hours(revived),
            coOp = coOp > 0 ? Hours(coOp) : null,
            estimate = estimate > 0 ? Hours(estimate) : null,
            since = since > 0 ? DateTimeOffset.FromUnixTimeSeconds(since).LocalDateTime.ToString("d MMM yyyy", CultureInfo.InvariantCulture) : null,
            saves = saves.OrderByDescending(s => s.at).Select(s => s.save).ToList(),
        };
    }

    /// The save time and name in a slot's header blob; (0, null) when it is not one.
    private static long ReadModeSeconds(string root)
    {
        try
        {
            if (!Directory.Exists(root)) return 0;
            long total = 0;
            foreach (string title in Directory.EnumerateDirectories(root))
            {
                string meter = Path.Combine(title, PlaytimeFile);
                if (!File.Exists(meter)) continue;
                foreach (string line in File.ReadLines(meter))
                    if (line.StartsWith("total\t", StringComparison.Ordinal) && long.TryParse(line.AsSpan(6), out long seconds))
                        total += seconds;
            }
            return total;
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException) { return 0; }
    }

    private static (long savedAt, string? label) ReadSaveHeader(string path)
    {
        try
        {
            using var stream = File.OpenRead(path);
            if (stream.Length < 0x28) return (0, null);
            using var header = new BinaryReader(stream);
            stream.Position = 0x10;
            long at = header.ReadUInt32();
            stream.Position = 0x24;
            var text = new StringBuilder();
            while (stream.Position + 1 < stream.Length)
            {
                ushort unit = header.ReadUInt16();
                if (unit == 0) break;
                text.Append((char)unit);
            }
            string label = text.ToString().Trim();
            return (at, label.Length > 0 ? label : null);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return (0, null); }
    }

    private static string Hours(long seconds) =>
        seconds < 60 ? "under a minute" : $"{seconds / 3600} h {seconds / 60 % 60:00} m";
}
