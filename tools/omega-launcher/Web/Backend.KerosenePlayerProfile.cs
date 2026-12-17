namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private sealed record TemporaryKeroseneSession(string Directory, string Saves, string Profile);
    private sealed record PlayerVersion(string Directory, DateTime Committed);

    private static string PreviewSaveContainerFolder(string name)
    {
        ulong hash = 0xcbf29ce484222325UL;
        foreach (char b in name) hash = unchecked((hash ^ b) * 0x100000001b3UL);
        return $"{name}~{hash:x16}";
    }

    private static IEnumerable<string> PreviousKeroseneSessions(string parent)
    {
        if (!Directory.Exists(parent)) yield break;
        var options = new EnumerationOptions { AttributesToSkip = FileAttributes.ReparsePoint };
        foreach (string directory in Directory.EnumerateDirectories(parent, "*", options))
            if (Guid.TryParseExact(Path.GetFileName(directory), "N", out _))
                yield return directory;
    }

    private static void RestoreKerosenePlayerProfile(TemporaryKeroseneSession session, IEnumerable<string> previousSaves, string storySaves)
    {
        // An interrupted launcher can leave a complete save in its scratch directory.
        foreach (string previous in previousSaves)
            CopyKerosenePlayerProfiles(previous, session.Profile);
        CopyKerosenePlayerProfiles(session.Profile, session.Saves);
        CopyKerosenePlayerProfiles(storySaves, session.Saves, onlyIfMissing: true);
    }

    private static void CopyKerosenePlayerProfiles(string source, string destination, bool onlyIfMissing = false)
    {
        if (!Directory.Exists(source)) return;
        var options = new EnumerationOptions { RecurseSubdirectories = true, AttributesToSkip = FileAttributes.ReparsePoint };
        foreach (string container in Directory.EnumerateDirectories(source, PreviewSaveContainerFolder("Player"), options))
        {
            var committed = LatestKerosenePlayerVersion(container);
            if (committed is null) continue;
            string target = Path.Combine(destination, Path.GetRelativePath(source, container));
            if (LatestKerosenePlayerVersion(target) is { } current && (onlyIfMissing || current.Committed >= committed.Committed))
                continue;

            Directory.CreateDirectory(destination);
            ReplaceKeroseneProfileContainer(destination, target, pending =>
                CopyPreviewDirectory(committed.Directory, Path.Combine(pending, Path.GetFileName(committed.Directory))));
        }
    }

    private static PlayerVersion? LatestKerosenePlayerVersion(string container)
    {
        if (!Directory.Exists(container)) return null;
        var options = new EnumerationOptions { AttributesToSkip = FileAttributes.ReparsePoint };
        var versions = Directory.EnumerateDirectories(container, "v*", options)
            .Select(path => (path, name: Path.GetFileName(path)))
            .Where(v => v.name.Length > 1 && v.name[0] == 'v' && v.name[1] != '0')
            .Select(v => (v.path, number: ulong.TryParse(v.name.AsSpan(1), out ulong n) ? n : 0))
            .Where(v => v.number != 0)
            .OrderByDescending(v => v.number);
        foreach (var version in versions)
        {
            string manifest = Path.Combine(version.path, "manifest");
            if (!File.Exists(manifest) || !File.Exists(Path.Combine(version.path, "0")) ||
                !File.Exists(Path.Combine(version.path, "1"))) continue;

            using var reader = new BinaryReader(File.OpenRead(manifest));
            if (reader.BaseStream.Length < 10 || reader.ReadInt32() != "Player".Length ||
                !reader.ReadBytes("Player".Length).AsSpan().SequenceEqual("Player"u8)) continue;
            return new(version.path, File.GetLastWriteTimeUtc(manifest));
        }
        return null;
    }

    private static void ReplaceKeroseneProfileContainer(string root, string destination, Action<string> stage)
    {
        string pending = Path.Combine(root, $".profile-{Guid.NewGuid():N}");
        string backup = pending + ".previous";
        try
        {
            stage(pending);
            Directory.CreateDirectory(Path.GetDirectoryName(destination)!);
            if (Directory.Exists(destination)) Directory.Move(destination, backup);
            try { Directory.Move(pending, destination); }
            catch
            {
                if (Directory.Exists(backup)) Directory.Move(backup, destination);
                throw;
            }
            RemoveTemporaryGameSession(backup);
        }
        finally { RemoveTemporaryGameSession(pending); }
    }
}
