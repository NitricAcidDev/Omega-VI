namespace OmegaLauncher;

/// Keep both paths outside the moving folders until the switch has succeeded. After a
/// partial move back to the default, the usual path is already a directory and no longer
/// tells us where the remaining files are.
internal static class StorageTransfer
{
    internal static void Write(string request, string to, string from, bool replace = false)
    {
        string pending = request + "." + Guid.NewGuid().ToString("N");
        try
        {
            File.WriteAllLines(pending, [to, from]);
            File.Move(pending, request, overwrite: replace);
        }
        finally { File.Delete(pending); }
    }

    internal static string? Resume(string request, string root, string current, Action<string, string> move)
    {
        string from = current, to = root;
        try
        {
            using var lease = new FileStream(request + ".lock", FileMode.OpenOrCreate, FileAccess.Write,
                FileShare.None, 1, FileOptions.DeleteOnClose);
            if (!File.Exists(request)) return null;
            string[] lines = File.ReadAllLines(request);
            if (lines.Length is < 1 or > 2)
                throw new IOException($"The storage request is incomplete. Check {request} before retrying.");
            if (lines[0].Trim() is { Length: > 0 } destination) to = destination;
            if (lines.Length == 2) from = lines[1].Trim();
            if (!Path.IsPathFullyQualified(from) || !Path.IsPathFullyQualified(to) ||
                FolderLink.Same(from, to) || FolderLink.Inside(from, to) || FolderLink.Inside(to, from))
                throw new IOException($"Check the storage paths in {request} before retrying.");
            // Upgrade a request from an older launcher before unlinking anything.
            if (lines.Length == 1) Write(request, to, from, replace: true);
            if (!new DriveInfo(Path.GetPathRoot(from)!).IsReady || !new DriveInfo(Path.GetPathRoot(to)!).IsReady)
                throw new IOException("Reconnect both storage drives before retrying.");
            move(from, to);
            if (!Directory.Exists(to) || (FolderLink.Same(to, root)
                ? FolderLink.Target(root) is not null
                : FolderLink.Target(root) is not { } target || !FolderLink.Same(target, to)))
                throw new IOException("The new storage location is unavailable.");
            File.Delete(request);
            return null;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or InvalidOperationException
            or ArgumentException or System.ComponentModel.Win32Exception)
        {
            return $"Omega could not finish moving files from {from} to {to}.\n\n{e.Message}\n\n" +
                "Files may be in both folders. Keep both folders intact. Close any programs using them, " +
                "then reopen the launcher to continue the move.";
        }
    }
}
