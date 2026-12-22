using System.Security.Cryptography;

namespace OmegaLauncher;

/// Where Omega Runner NG is installed (Setup & Updates → Change folder). The default is
/// Omega-RunnerNG in Omega's storage. For another folder, that path becomes a junction to it, so
/// setup, updates, repair, launch and the build scripts keep using the usual path.
///
/// link: the usual path. storage: the folder Omega's files are really in.
internal sealed class RunnerFolder(string link, string storage)
{
    internal const string Name = "Omega-RunnerNG";
    private const string LockFile = "package-install.lock";

    /// The chosen folder, or null for the default.
    internal string? Custom => FolderLink.Target(link);

    internal string Default => Path.Combine(storage, Name);

    internal string Current => Custom ?? Default;

    /// The chosen folder is gone: its drive is missing, or it was deleted.
    internal bool Missing => Custom is { } folder && !Directory.Exists(folder);

    /// Makes a deleted folder again, so that a runner can be installed there.
    internal void Ensure()
    {
        if (Custom is not { } folder)
        {
            Directory.CreateDirectory(link);
            return;
        }
        try { Directory.CreateDirectory(folder); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            throw new IOException($"The runner folder {folder} is not available. Connect its drive, or choose another folder in Setup & Updates.", e);
        }
    }

    /// Checks a folder the player picked ("" = the default). Returns where the runner goes (a
    /// folder with something in it gets an Omega-RunnerNG folder), or null when it is there
    /// already. Throws with what to tell them.
    internal string? Destination(string picked)
    {
        string to = picked.Trim().Length == 0 ? Default : Path.GetFullPath(picked.Trim());
        if (IsDefault(to)) return Custom is null ? null : Default;
        if (FolderLink.Same(to, Current)) return null;
        // A drive's own folder is never the runner's, even when the drive is empty.
        if (Path.GetPathRoot(to) == to || HasFiles(to)) to = Path.Combine(to, Name);
        to = to.TrimEnd('\\');
        if (IsDefault(to)) return Custom is null ? null : Default;
        if (FolderLink.Same(to, Current)) return null;
        string usual = Path.GetDirectoryName(link)!;
        if (new[] { usual, storage, Current }.Any(folder => FolderLink.Same(to, folder) || FolderLink.Inside(to, folder)))
            throw new InvalidOperationException("Choose a folder outside Omega's own folders.");
        if (to.StartsWith(@"\\", StringComparison.Ordinal) || new DriveInfo(Path.GetPathRoot(to)!).DriveType != DriveType.Fixed)
            throw new InvalidOperationException("Choose a folder on a drive inside this PC (not a network or removable drive).");
        if (HasFiles(to))
            throw new InvalidOperationException($"{to} is not empty. Choose another folder.");
        return to;
    }

    internal long Size() => Directory.Exists(Current) ? Files(Current).Sum(file => new FileInfo(Path.Combine(Current, file)).Length) : 0;

    /// Copies the runner to a folder from Destination, checks the copy, points Omega at it and
    /// then removes the old files. Until the switch nothing old is touched, and a failed switch
    /// is undone. Returns the old folder when some of its files could not be removed, else null.
    internal string? Move(string to, Func<bool> gameRunning, Action<double> progress)
    {
        const string running = "Close the game before moving the runner.";
        if (gameRunning()) throw new InvalidOperationException(running);
        string? custom = Custom;
        bool toDefault = IsDefault(to);
        string id = Guid.NewGuid().ToString("N");
        string usual = Path.GetDirectoryName(link)!;
        // The usual path is taken until the switch, so a move back is prepared beside it.
        string copy = toDefault ? Path.Combine(usual, Name + ".moving-" + id) : to;
        string from = custom ?? link;
        if (HasFiles(copy)) throw new IOException($"{copy} is not empty. Choose another folder.");
        string[] files = [];
        bool madeCopy = !Directory.Exists(copy);
        bool switched = false;
        try
        {
            Directory.CreateDirectory(copy);
            if (Directory.Exists(from))
            {
                // Setup holds the same file while it installs.
                using var lease = new FileStream(Path.Combine(from, LockFile), FileMode.OpenOrCreate, FileAccess.Write, FileShare.None);
                files = Files(from);
                long total = files.Sum(file => new FileInfo(Path.Combine(from, file)).Length), done = 0;
                var drive = new DriveInfo(Path.GetPathRoot(Path.GetFullPath(copy))!);
                if (drive.AvailableFreeSpace < total + (256L << 20))
                    throw new IOException($"{drive.Name} does not have enough free space for the runner ({total >> 20} MB).");
                foreach (string file in files)
                {
                    string source = Path.Combine(from, file), target = Path.Combine(copy, file);
                    Directory.CreateDirectory(Path.GetDirectoryName(target)!);
                    File.Copy(source, target);
                    if (!Hash(source).AsSpan().SequenceEqual(Hash(target)))
                        throw new IOException($"{file} was not copied correctly. Try again.");
                    done += new FileInfo(target).Length;
                    progress(total == 0 ? 1 : (double)done / total);
                }
            }
            if (gameRunning()) throw new InvalidOperationException(running);

            // The usual path makes way: a junction is removed (not what it leads to), a folder renamed.
            string? old = custom ?? (Directory.Exists(link) ? link + ".old-" + id : null);
            if (custom is not null) Directory.Delete(link);
            else if (old is not null) Rename(link, old);
            try
            {
                if (old is not null && Directory.Exists(old) && !Files(old).SequenceEqual(files))
                    throw new IOException("Another program changed the runner while it was moved. Try again.");
                if (toDefault) Rename(copy, link);
                else FolderLink.Create(link, copy);
            }
            catch
            {
                if (FolderLink.Target(link) is not null) Directory.Delete(link);
                if (custom is not null) FolderLink.Create(link, custom);
                else if (old is not null) Rename(old, link);
                throw;
            }
            switched = true;
            return old is null || RemoveFiles(old, files, removeRoot: true) ? null : old;
        }
        finally
        {
            if (!switched && Directory.Exists(copy)) RemoveFiles(copy, files, removeRoot: madeCopy);
        }
    }

    private bool IsDefault(string folder) => FolderLink.Same(folder, Default) || FolderLink.Same(folder, link);

    private static bool HasFiles(string folder) => Directory.Exists(folder) && Directory.EnumerateFileSystemEntries(folder).Any();

    /// Every file under a folder, as sorted relative paths. A linked folder in it stops the move:
    /// what it leads to belongs somewhere else.
    private static string[] Files(string folder)
    {
        var all = new List<string>();
        void Add(DirectoryInfo directory)
        {
            foreach (var entry in directory.EnumerateFileSystemInfos())
            {
                if (entry.LinkTarget is not null)
                    throw new IOException($"{entry.FullName} is a link to another place. Move it out of the runner folder first.");
                if (entry is DirectoryInfo child) Add(child);
                else all.Add(Path.GetRelativePath(folder, entry.FullName));
            }
        }
        Add(new DirectoryInfo(folder));
        all.Remove(LockFile);
        all.Sort(StringComparer.OrdinalIgnoreCase);
        return [.. all];
    }

    /// Removes only the files named, then the folders left empty. False when something stayed.
    private static bool RemoveFiles(string folder, string[] files, bool removeRoot)
    {
        if (!Directory.Exists(folder)) return true;
        foreach (string file in files.Append(LockFile))
        {
            try
            {
                string path = Path.Combine(folder, file);
                if (!File.Exists(path)) continue;
                File.SetAttributes(path, FileAttributes.Normal);
                File.Delete(path);
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        }
        try
        {
            foreach (string child in Directory.EnumerateDirectories(folder, "*", SearchOption.AllDirectories)
                .OrderByDescending(path => path.Length))
                if (!HasFiles(child)) Directory.Delete(child);
            if (HasFiles(folder)) return false;
            if (removeRoot) Directory.Delete(folder);
            return true;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return false; }
    }

    /// A virus scanner can hold a new file for a moment, which stops a rename.
    private static void Rename(string from, string to)
    {
        for (int attempt = 0; ; attempt++)
        {
            try { Directory.Move(from, to); return; }
            catch (Exception e) when (attempt < 8 && e is IOException or UnauthorizedAccessException) { Thread.Sleep(250); }
        }
    }

    private static byte[] Hash(string path)
    {
        using var file = File.OpenRead(path);
        return SHA256.HashData(file);
    }

    /// Whether the selected runner was built on this PC from a local source tree
    /// (runner/local.json). A launcher update must not swap it for the release's runner.
    internal static bool LocalBuildSelected(string root)
    {
        try
        {
            string slot = File.ReadAllText(Path.Combine(root, "current.txt")).Trim();
            if (slot.Length == 0 || slot != Path.GetFileName(slot) || !File.Exists(Path.Combine(root, slot, "omega.exe"))) return false;
            using var info = System.Text.Json.JsonDocument.Parse(File.ReadAllText(Path.Combine(root, slot, "build-info.json")));
            return info.RootElement.ValueKind == System.Text.Json.JsonValueKind.Object &&
                info.RootElement.TryGetProperty("localSource", out var local) && local.ValueKind == System.Text.Json.JsonValueKind.True;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or ArgumentException or System.Text.Json.JsonException) { return false; }
    }
}
