using System.Diagnostics;
using System.Globalization;
using System.IO.Compression;

namespace OmegaLauncher.Web;

/// The play log of each session, packed into `play-logs` beside it. The runner's log is written
/// anew at every start, so without this a session could only be looked at until the next one.
internal static class PlayLogs
{
    internal const string Folder = "play-logs";
    private const string Pending = "pending.log";
    /// The newest this many stay, and no more than this many bytes of them.
    internal const int Kept = 12;
    internal const long MostBytes = 400L << 20;
    /// A start that ended at once says nothing.
    private const long LeastBytes = 64 << 10;

    /// Packs a finished log. Off the UI thread. False if there was nothing to keep.
    internal static bool Keep(string state, string log)
    {
        var from = new FileInfo(log);
        if (!from.Exists || from.Length < LeastBytes) return false;
        string folder = Path.Combine(state, Folder);
        Directory.CreateDirectory(folder);
        if (Holds(folder, from.LastWriteTimeUtc)) return false;
        string name = "play-" + from.LastWriteTime.ToString("yyyyMMdd-HHmmss", CultureInfo.InvariantCulture) + ".log.gz";
        string to = Path.Combine(folder, name), staged = to + ".tmp";
        try
        {
            using (var source = new FileStream(log, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete))
            using (var target = new FileStream(staged, FileMode.Create, FileAccess.Write))
            using (var packed = new GZipStream(target, CompressionLevel.Fastest))
                source.CopyTo(packed);
            File.SetLastWriteTimeUtc(staged, from.LastWriteTimeUtc);
            File.Move(staged, to, overwrite: true);
        }
        finally { File.Delete(staged); }
        Trim(folder);
        return true;
    }

    /// Before a start replaces the log: one nobody packed (the launcher was closed while the game
    /// ran) is put aside, which takes no time, and packed behind the start.
    internal static void PutAside(string state, string log)
    {
        try
        {
            var from = new FileInfo(log);
            string folder = Path.Combine(state, Folder);
            if (!from.Exists || from.Length < LeastBytes || Holds(folder, from.LastWriteTimeUtc)) return;
            Directory.CreateDirectory(folder);
            string aside = Path.Combine(folder, Pending);
            File.Move(log, aside, overwrite: true);
            _ = Task.Run(() =>
            {
                try
                {
                    Keep(state, aside);
                    File.Delete(aside);
                }
                catch (Exception e) when (e is IOException or UnauthorizedAccessException)
                {
                    Trace.TraceWarning("Could not pack an earlier play log: {0}", e.Message);
                }
            });
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            Trace.TraceWarning("Could not put an earlier play log aside: {0}", e.Message);
        }
    }

    private static FileInfo[] Packed(string folder) => Directory.Exists(folder)
        ? [.. new DirectoryInfo(folder).GetFiles("play-*.log.gz").OrderByDescending(f => f.LastWriteTimeUtc)] : [];

    private static bool Holds(string folder, DateTime written) =>
        Packed(folder).Any(f => (f.LastWriteTimeUtc - written).Duration() < TimeSpan.FromSeconds(2));

    private static void Trim(string folder)
    {
        long bytes = 0;
        int count = 0;
        foreach (var file in Packed(folder))
        {
            bytes += file.Length;
            // The newest stays whatever its size.
            if (++count > 1 && (count > Kept || bytes > MostBytes)) file.Delete();
        }
    }
}
