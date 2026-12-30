namespace OmegaLauncher.Web;

/// Keeps the dump Windows writes when the game crashes. The PC's crash folder keeps ten dumps of
/// every program together, so another program that crashes often pushes the game's out within
/// hours (30 December: a driver fail-fast whose dump was gone by evening). Copied beside the logs.
internal static class CrashDumpKeeper
{
    private const int Kept = 3;
    private static readonly TimeSpan Recent = TimeSpan.FromMinutes(10);

    internal static string? KeepAfter(int exitCode, string stateDir)
    {
        if (exitCode == 0) return null;
        try
        {
            string from = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "CrashDumps");
            if (!Directory.Exists(from)) return null;
            DateTime since = DateTime.Now - Recent;
            FileInfo? dump = new DirectoryInfo(from).GetFiles("omega.exe.*.dmp")
                .Where(f => f.LastWriteTime >= since)
                .OrderByDescending(f => f.LastWriteTime)
                .FirstOrDefault();
            if (dump is null) return null;
            string to = Path.Combine(stateDir, "crash-dumps");
            Directory.CreateDirectory(to);
            string target = Path.Combine(to, $"omega-{dump.LastWriteTime:yyyyMMdd-HHmmss}-{unchecked((uint)exitCode):X8}.dmp");
            if (!File.Exists(target)) dump.CopyTo(target);
            foreach (FileInfo old in new DirectoryInfo(to).GetFiles("omega-*.dmp")
                         .OrderByDescending(f => f.LastWriteTime).Skip(Kept))
                old.Delete();
            return target;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return null; }
    }
}
