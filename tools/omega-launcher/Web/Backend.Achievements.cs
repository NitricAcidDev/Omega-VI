using System.Globalization;
using System.Text;

namespace OmegaLauncher.Web;

/// The Achievements page: Meritline's 54 achievements with what it has recorded. The catalog
/// (id, Gamerscore, English name, how to get it) and the icons are written to
/// %LOCALAPPDATA%\Omega\meritline by scripts\Install-Meritline.ps1; Meritline itself keeps
/// progress.txt there ("id percent unlocked_unix" lines). Its published build, run before Omega
/// built its own, used %LOCALAPPDATA%\victory\Achievements, which is read as well.
internal sealed partial class Backend
{
    private (DateTime stamp, object state)? achievementsCache;

    internal static string MeritlineData => Path.Combine(OmegaPaths.Root, "meritline");

    private static IEnumerable<string> ProgressFiles()
    {
        if (Launcher.PreviewMode && PlayerProfiles.Active != 0)
        {
            yield return Path.Combine(PlayerProfiles.Root, "meritline", "progress.txt");
            yield break;
        }
        yield return Path.Combine(MeritlineData, "progress.txt");
        yield return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "victory", "Achievements", "progress.txt");
    }

    private object AchievementsState()
    {
        string catalog = Path.Combine(MeritlineData, "launcher-catalog.tsv");
        // Read again only when the catalog or a progress file changed.
        DateTime stamp = DateTime.MinValue;
        foreach (string path in ProgressFiles().Prepend(catalog))
        {
            try
            {
                var t = File.Exists(path) ? File.GetLastWriteTimeUtc(path) : DateTime.MinValue;
                if (t > stamp) stamp = t;
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        }
        if (achievementsCache is { } cached && cached.stamp == stamp) return cached.state;
        var state = ReadAchievements(catalog);
        achievementsCache = (stamp, state);
        return state;
    }

    private static object ReadAchievements(string catalog)
    {
        // Best of both progress files for each id.
        var progress = new Dictionary<int, (int pct, long at)>();
        foreach (string path in ProgressFiles())
        {
            string[] lines;
            try { lines = File.Exists(path) ? File.ReadAllLines(path) : []; }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { continue; }
            foreach (string line in lines)
            {
                if (line.StartsWith('#')) continue;
                var v = line.Split(' ', StringSplitOptions.RemoveEmptyEntries);
                if (v.Length != 3 || !int.TryParse(v[0], out int id) || !int.TryParse(v[1], out int pct)
                    || !long.TryParse(v[2], out long at) || id is < 1 or > 54) continue;
                progress.TryGetValue(id, out var old);
                progress[id] = (Math.Max(old.pct, Math.Clamp(pct, 0, 100)), old.at != 0 && (at == 0 || old.at < at) ? old.at : at);
            }
        }

        var list = new List<object>();
        int unlocked = 0, score = 0, total = 0;
        string[] rows;
        try { rows = File.Exists(catalog) ? File.ReadAllLines(catalog, Encoding.UTF8) : []; }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { rows = []; }
        foreach (string row in rows)
        {
            var f = row.Split('\t');
            if (f.Length < 4 || !int.TryParse(f[0], out int id) || !int.TryParse(f[1], out int g)) continue;
            progress.TryGetValue(id, out var p);
            bool done = p.at != 0;
            total += g;
            if (done) { unlocked++; score += g; }
            list.Add(new
            {
                id,
                score = g,
                name = f[2],
                how = f[3],
                pct = done ? 100 : p.pct,
                unix = done ? p.at : 0,
                unlocked = done,
                at = done ? DateTimeOffset.FromUnixTimeSeconds(p.at).LocalDateTime.ToString("d MMM yyyy, HH:mm", CultureInfo.InvariantCulture) : null,
                icon = File.Exists(Path.Combine(MeritlineData, "icons", $"{id}.png")),
            });
        }
        return new { available = list.Count > 0, unlocked, count = list.Count, score, total, list };
    }
}
