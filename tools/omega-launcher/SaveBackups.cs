using System.Globalization;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace OmegaLauncher;

/// One place saves are kept: `Root` holds a folder per title ID, each with its saves in `saves`.
internal sealed record SaveCategory(string Key, string Label, string Root);

internal sealed record SaveBackupFile(string Path, long Size, string Sha256);

/// backup.json in each backup. `Files` are relative to the backup's files folder, which mirrors
/// the category's root: "7952987A/saves/...".
internal sealed record SaveBackupManifest(string Kind, int Format, DateTimeOffset Time, string Category, string Reason,
    string LauncherVersion, string? SaveName, long SavedAt, SaveBackupFile[] Files);

internal sealed record SaveBackup(string Id, string Folder, SaveBackupManifest Manifest)
{
    internal long Size => Manifest.Files.Sum(file => file.Size);
}

/// What one round over the categories did. A category that failed is in `Errors`; the others still ran.
internal sealed record SaveBackupRound(List<SaveBackup> Created, List<string> Unchanged, List<string> Errors);

/// Copies of the game's saves and putting one back. No window and no fixed paths, so the checks run
/// it on temporary folders. Every method blocks: call it off the UI thread.
///
/// A backup is made under a staging name, read back and hashed, and only then renamed into place, so
/// a folder with a backup's name is always complete. A restore works the same way beside the live
/// saves and swaps by rename; the old saves are put back if any step fails.
internal sealed partial class SaveBackups(string store, IReadOnlyList<SaveCategory> categories, string launcherVersion,
    Func<DateTimeOffset>? clock = null, Action<string, string>? move = null)
{
    internal const string Automatic = "automatic", Manual = "manual", BeforeRestore = "before-restore", Autosave = "autosave";
    internal const int KeepNewest = 20, KeepDays = 14, KeepAutosaves = 5;
    private const string Kind = "omega-save-backup", ManifestName = "backup.json", FilesFolder = "files", SavesFolder = "saves";
    private const string StampFormat = "yyyyMMdd-HHmmss-fff";
    private const string StagingPrefix = ".staging-", DeletingPrefix = ".deleting-";
    private const string RestoringPrefix = ".saves-restoring-", ReplacedPrefix = ".saves-replaced-", OldPrefix = ".saves-old-";

    /// One change to the backups or the saves at a time.
    private static readonly object Gate = new();
    private readonly Action<string, string> moveFolder = move ?? MoveFolder;

    private sealed record Source(string Path, string FullPath, long Size, DateTime Modified);

    [GeneratedRegex(@"^\d{8}-\d{6}-\d{3}-[a-z]+$", RegexOptions.CultureInvariant)]
    private static partial Regex BackupName();

    // Only title folders: not "7952987A BAK", logs or a mod's own folder.
    [GeneratedRegex("^[0-9A-Fa-f]{8}$", RegexOptions.CultureInvariant)]
    private static partial Regex TitleName();

    [GeneratedRegex(@"^(CON|PRN|AUX|NUL|COM\d|LPT\d)(\.|$)", RegexOptions.CultureInvariant | RegexOptions.IgnoreCase)]
    private static partial Regex DeviceName();

    // ---- Listing ----

    /// The complete backups, newest first. A folder without a valid manifest of ours is left out.
    internal List<SaveBackup> List()
    {
        var found = new List<SaveBackup>();
        if (!Directory.Exists(store)) return found;
        foreach (var folder in new DirectoryInfo(store).EnumerateDirectories())
            if (!IsLink(folder) && Read(folder.FullName) is { } backup)
                found.Add(backup);
        return [.. found.OrderByDescending(backup => backup.Manifest.Time)];
    }

    private SaveBackup? Read(string folder)
    {
        string id = Path.GetFileName(folder);
        if (!BackupName().IsMatch(id)) return null;
        try
        {
            string path = Path.Combine(folder, ManifestName);
            if (!File.Exists(path) || IsLink(new FileInfo(path))) return null;
            var manifest = JsonSerializer.Deserialize<SaveBackupManifest>(File.ReadAllText(path));
            return manifest is not null && Valid(manifest, id) ? new SaveBackup(id, folder, manifest) : null;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException or NotSupportedException) { return null; }
    }

    private bool Valid(SaveBackupManifest manifest, string id)
    {
        if (manifest.Kind != Kind || manifest.Format != 1 || manifest.Files is not { Length: > 0 } files ||
            manifest.Reason is not (Automatic or Manual or BeforeRestore or Autosave) ||
            !categories.Any(category => category.Key == manifest.Category) || id != Name(manifest.Time, manifest.Category))
            return false;
        var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        return files.All(file => file is { Path: not null, Sha256.Length: 64, Size: >= 0 } && SafePath(file.Path) && seen.Add(file.Path));
    }

    /// "<title>/saves/<file>" with plain names only: nothing that could lead out of the folder.
    internal static bool SafePath(string path)
    {
        string[] parts = path.Split('/');
        return parts.Length >= 3 && TitleName().IsMatch(parts[0]) && parts[1] == SavesFolder &&
            parts.All(part => part.Length > 0 && part.IndexOfAny(Path.GetInvalidFileNameChars()) < 0 &&
                part.IndexOfAny(['\\', ':']) < 0 && !part.EndsWith('.') && !part.EndsWith(' ') && !DeviceName().IsMatch(part));
    }

    private static string Name(DateTimeOffset time, string category) =>
        time.UtcDateTime.ToString(StampFormat, CultureInfo.InvariantCulture) + "-" + category;

    /// Null when every file is there and unchanged since the backup was made, else what is wrong.
    internal static string? Verify(SaveBackup backup, CancellationToken stop = default)
    {
        try
        {
            string files = Path.Combine(backup.Folder, FilesFolder);
            if (!Directory.Exists(files) || IsLink(new DirectoryInfo(files))) return "its files are missing.";
            foreach (var file in backup.Manifest.Files)
            {
                stop.ThrowIfCancellationRequested();
                string full = Inside(files, file.Path);
                for (string? parent = Path.GetDirectoryName(full); parent is not null && parent.Length > files.Length; parent = Path.GetDirectoryName(parent))
                    if (IsLink(new DirectoryInfo(parent))) return $"{file.Path} is behind a link.";
                var info = new FileInfo(full);
                if (!info.Exists) return $"{file.Path} is missing.";
                if (IsLink(info)) return $"{file.Path} is a link.";
                if (info.Length != file.Size || !SameHash(Hash(full), file.Sha256)) return $"{file.Path} has changed.";
            }
            return null;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return e.Message; }
    }

    // ---- Backing up ----

    /// Backs up each category. An automatic backup is skipped when the saves are the same as in the
    /// newest backup; a manual one when they are the same as in the newest manual backup, since
    /// only that kind is kept for good.
    internal SaveBackupRound BackUpAll(string reason, CancellationToken stop = default)
    {
        var round = new SaveBackupRound([], [], []);
        lock (Gate)
        {
            foreach (var category in categories)
            {
                stop.ThrowIfCancellationRequested();
                try
                {
                    Recover(category);
                    var sources = Scan(category.Root, out _);
                    if (sources.Count == 0) continue;
                    var files = HashAll(sources, stop);
                    var last = List().FirstOrDefault(backup => backup.Manifest.Category == category.Key &&
                        (reason != Manual || backup.Manifest.Reason == Manual));
                    if (last is not null && SameFiles(last.Manifest.Files, files) && Verify(last, stop) is null)
                    {
                        round.Unchanged.Add(category.Label);
                        continue;
                    }
                    round.Created.Add(Create(category, reason, sources, files, () => Scan(category.Root, out _), stop));
                }
                catch (Exception e) when (e is IOException or UnauthorizedAccessException)
                {
                    round.Errors.Add($"{category.Label}: {e.Message}");
                    continue;
                }
                try { if (reason == Automatic) Prune(category.Key); }
                catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
            }
        }
        return round;
    }

    private SaveBackup Create(SaveCategory category, string reason, List<Source> sources, SaveBackupFile[] files, Func<List<Source>> scanAgain, CancellationToken stop)
    {
        Directory.CreateDirectory(store);
        string staging = Path.Combine(store, StagingPrefix + Guid.NewGuid().ToString("N"));
        try
        {
            string copies = Path.Combine(staging, FilesFolder);
            for (int i = 0; i < files.Length; i++)
            {
                stop.ThrowIfCancellationRequested();
                CopyVerified(sources[i].FullPath, Inside(copies, files[i].Path), files[i]);
            }
            // The game may be running for a manual backup: never keep half of a save it was writing.
            if (!scanAgain().SequenceEqual(sources))
                throw new IOException("The saves changed while they were copied. Try again.");

            var (savedAt, saveName) = LatestSave(copies, files);
            var time = (clock?.Invoke() ?? DateTimeOffset.UtcNow).ToUniversalTime();
            time = new DateTimeOffset(time.Ticks - time.Ticks % TimeSpan.TicksPerMillisecond, TimeSpan.Zero);
            while (Directory.Exists(Path.Combine(store, Name(time, category.Key)))) time = time.AddMilliseconds(1);
            var manifest = new SaveBackupManifest(Kind, 1, time, category.Key, reason, launcherVersion, saveName, savedAt, files);
            string id = Name(time, category.Key);
            // Refuse now what a restore would refuse later.
            if (!Valid(manifest, id)) throw new IOException("A save file has a name that cannot be backed up.");
            using (var output = new FileStream(Path.Combine(staging, ManifestName), FileMode.CreateNew, FileAccess.Write))
            {
                JsonSerializer.Serialize(output, manifest);
                output.Flush(flushToDisk: true);
            }
            string folder = Path.Combine(store, id);
            moveFolder(staging, folder);
            return new SaveBackup(id, folder, manifest);
        }
        finally { TryDelete(staging); }
    }

    /// Keeps the newest 20 automatic backups of the category and the newest of each day for 14 days.
    /// Manual and before-restore backups are never touched, nor any folder without our manifest.
    private void Prune(string category)
    {
        var automatic = List().Where(backup => backup.Manifest.Category == category && backup.Manifest.Reason == Automatic).ToList();
        DateTime oldest = (clock?.Invoke() ?? DateTimeOffset.UtcNow).UtcDateTime.AddDays(-KeepDays);
        var days = new HashSet<DateTime>();
        for (int i = 0; i < automatic.Count; i++)
        {
            DateTime time = automatic[i].Manifest.Time.UtcDateTime;
            bool firstOfDay = days.Add(time.Date);
            if (i < KeepNewest || (firstOfDay && time >= oldest)) continue;
            Remove(automatic[i]);
        }
    }

    private void Remove(SaveBackup backup)
    {
        // Renamed first, so a delete that stops halfway is not listed as a backup.
        string gone = Path.Combine(store, DeletingPrefix + Guid.NewGuid().ToString("N"));
        moveFolder(backup.Folder, gone);
        TryDelete(gone);
    }

    // ---- Autosaves ----

    /// The slot folders seen so far with their newest version, so an unchanged one is not read again.
    private readonly Dictionary<string, string> seenAutosaves = new(StringComparer.OrdinalIgnoreCase);

    /// Copies each autosave that is not in this store yet and keeps the newest five of each category.
    /// The game has one autosave slot and replaces it, so this is called often while it runs: one the
    /// game replaces during the copy is an error in the round, and the next call takes the new one.
    internal SaveBackupRound KeepNewAutosaves()
    {
        var round = new SaveBackupRound([], [], []);
        lock (Gate)
        {
            foreach (var category in categories)
            {
                try
                {
                    foreach (var title in Titles(category.Root))
                        foreach (var slot in Slots(title))
                            KeepAutosave(category, title, slot, round);
                }
                catch (Exception e) when (e is IOException or UnauthorizedAccessException)
                {
                    round.Errors.Add($"{category.Label}: {e.Message}");
                }
            }
        }
        return round;
    }

    private void KeepAutosave(SaveCategory category, DirectoryInfo title, DirectoryInfo slot, SaveBackupRound round)
    {
        if (NewestVersion(slot) is not { } version) return;
        if (seenAutosaves.GetValueOrDefault(slot.FullName) == version.Name) return;
        if (!IsAutosave(slot, version))
        {
            seenAutosaves[slot.FullName] = version.Name;
            return;
        }
        List<Source> Files() => [.. new DirectoryInfo(version.FullName).EnumerateFiles().Where(file => !IsLink(file))
            .Select(file => new Source($"{title.Name}/{Path.GetRelativePath(title.FullName, file.FullName).Replace('\\', '/')}",
                file.FullName, file.Length, file.LastWriteTimeUtc)).OrderBy(file => file.Path, StringComparer.Ordinal)];
        var sources = Files();
        if (sources.Count == 0) return;
        var files = HashAll(sources, default);
        var kept = List().Where(backup => backup.Manifest.Category == category.Key && backup.Manifest.Reason == Autosave).ToList();
        // By content: one that was put back has a new version number.
        if (!kept.Any(backup => SameContent(backup.Manifest.Files, files)))
        {
            round.Created.Add(Create(category, Autosave, sources, files, Files, default));
            foreach (var old in kept.Skip(KeepAutosaves - 1)) Remove(old);
        }
        seenAutosaves[slot.FullName] = version.Name;
    }

    /// The save slots of a title: saves/<user>/<account>/SARC0015~<hash>, at any depth.
    private static IEnumerable<DirectoryInfo> Slots(DirectoryInfo title)
    {
        var saves = new DirectoryInfo(Path.Combine(title.FullName, SavesFolder));
        return !saves.Exists || IsLink(saves) ? [] : saves.EnumerateDirectories("SARC*~*", new EnumerationOptions
        {
            RecurseSubdirectories = true, MaxRecursionDepth = 4, AttributesToSkip = FileAttributes.ReparsePoint,
        }).ToArray();
    }

    private static long VersionNumber(string name) => name.StartsWith('v') &&
        long.TryParse(name.AsSpan(1), NumberStyles.None, CultureInfo.InvariantCulture, out long number) ? number : -1;

    /// The runner writes a version as v12.new and renames it, so one named v12 is complete.
    private static DirectoryInfo? NewestVersion(DirectoryInfo slot) =>
        slot.EnumerateDirectories("v*").Where(folder => VersionNumber(folder.Name) >= 0 && !IsLink(folder))
            .MaxBy(folder => VersionNumber(folder.Name));

    /// Slot 15 is the game's autosave; its name starts with "(Autosave)" in English only.
    private static bool IsAutosave(DirectoryInfo slot, DirectoryInfo version) =>
        slot.Name.StartsWith("SARC0015~", StringComparison.OrdinalIgnoreCase) ||
        ReadSlotHeader(Path.Combine(version.FullName, "1")).Name?.StartsWith("(Autosave)", StringComparison.OrdinalIgnoreCase) == true;

    private static bool SameContent(SaveBackupFile[] a, SaveBackupFile[] b)
    {
        static string Key(SaveBackupFile file) => $"{file.Path.Split('/')[^3]}/{Path.GetFileName(file.Path)}:{file.Sha256}".ToUpperInvariant();
        return a.Length == b.Length && a.Select(Key).ToHashSet().SetEquals(b.Select(Key));
    }

    /// Puts an autosave back as the slot's next version, the way the runner writes one itself, so the
    /// other saves are not touched and a step that fails leaves the current autosave in place.
    /// `backups` gets a copy of all the current saves first.
    internal SaveBackup RestoreAutosave(string id, SaveBackups backups)
    {
        lock (Gate)
        {
            var autosave = List().FirstOrDefault(found => found.Id == id && found.Manifest.Reason == Autosave)
                ?? throw new IOException("That autosave is missing or damaged. Your saves were not changed.");
            if (Verify(autosave) is { } problem)
                throw new IOException($"That autosave is damaged: {problem} Your saves were not changed.");
            var category = categories.First(found => found.Key == autosave.Manifest.Category);
            var folders = autosave.Manifest.Files.Select(file => file.Path[..file.Path.LastIndexOf('/')]).Distinct().ToArray();
            string[] parts = folders[0].Split('/');
            if (folders.Length != 1 || parts.Length < 4 || VersionNumber(parts[^1]) < 0)
                throw new IOException("That autosave is damaged. Your saves were not changed.");
            Recover(category);
            var live = Scan(category.Root, out string? link);
            if (link is not null)
                throw new IOException($"The current saves contain a link ({link}), so nothing was restored.");
            if (live.Count > 0)
            {
                try { backups.Create(category, BeforeRestore, live, HashAll(live, default), () => Scan(category.Root, out _), default); }
                catch (Exception e) when (e is IOException or UnauthorizedAccessException)
                {
                    throw new IOException("Could not back up the current saves first, so nothing was restored. " + e.Message, e);
                }
            }
            string slot = Inside(category.Root, string.Join('/', parts[..^1]));
            Directory.CreateDirectory(slot);
            long next = Directory.EnumerateDirectories(slot, "v*").Select(folder => VersionNumber(Path.GetFileName(folder)))
                .Append(0).Max() + 1;
            string version = Path.Combine(slot, "v" + next.ToString(CultureInfo.InvariantCulture)), staged = version + ".new";
            try
            {
                TryDelete(staged);
                foreach (var file in autosave.Manifest.Files)
                    CopyVerified(Inside(Path.Combine(autosave.Folder, FilesFolder), file.Path),
                        Path.Combine(staged, Path.GetFileName(file.Path)), file);
                moveFolder(staged, version);
            }
            finally { TryDelete(staged); }
            return autosave;
        }
    }

    // ---- Restoring ----

    /// Puts a backup back. Throws with the live saves as they were when anything fails. Titles that
    /// the backup does not have are left alone.
    internal SaveBackup Restore(string id)
    {
        lock (Gate)
        {
            var backup = List().FirstOrDefault(found => found.Id == id)
                ?? throw new IOException("That backup is missing or damaged. Your saves were not changed.");
            if (Verify(backup) is { } problem)
                throw new IOException($"That backup is damaged: {problem} Your saves were not changed.");
            var category = categories.First(found => found.Key == backup.Manifest.Category);
            Recover(category);

            var live = Scan(category.Root, out string? link);
            if (link is not null)
                throw new IOException($"The current saves contain a link ({link}), which a restore would not keep. Your saves were not changed.");
            if (live.Count > 0)
            {
                try { Create(category, BeforeRestore, live, HashAll(live, default), () => Scan(category.Root, out _), default); }
                catch (Exception e) when (e is IOException or UnauthorizedAccessException)
                {
                    throw new IOException("Could not back up the current saves first, so nothing was restored. " + e.Message, e);
                }
            }

            string mark = Guid.NewGuid().ToString("N");
            var titles = backup.Manifest.Files.GroupBy(file => file.Path.Split('/')[0], StringComparer.OrdinalIgnoreCase)
                .Select(files => (Files: files.ToArray(), Folder: Path.Combine(category.Root, files.Key))).ToList();
            try
            {
                foreach (var (files, folder) in titles)
                {
                    string staged = Path.Combine(folder, RestoringPrefix + mark);
                    foreach (var file in files)
                        CopyVerified(Inside(Path.Combine(backup.Folder, FilesFolder), file.Path),
                            Inside(staged, string.Join('/', file.Path.Split('/').Skip(2))), file);
                }
                if (!Scan(category.Root, out _).SequenceEqual(live))
                    throw new IOException("The saves changed during the restore. Close the game and try again.");
                Swap(titles.Select(title => title.Folder), mark);
            }
            finally
            {
                foreach (var (_, folder) in titles) TryDelete(Path.Combine(folder, RestoringPrefix + mark));
            }
            // Also in the before-restore backup, so a folder that cannot be deleted now is only left over.
            // Renamed first, so Recover never takes what is left of it for the saves.
            foreach (var (_, folder) in titles)
            {
                string replaced = Path.Combine(folder, ReplacedPrefix + mark), old = Path.Combine(folder, OldPrefix + mark);
                if (!Directory.Exists(replaced)) continue;
                try { moveFolder(replaced, old); }
                catch (Exception e) when (e is IOException or UnauthorizedAccessException) { continue; }
                TryDelete(old);
            }
            return backup;
        }
    }

    private void Swap(IEnumerable<string> titles, string mark)
    {
        var done = new Stack<(string From, string To)>();
        void Step(string from, string to) { moveFolder(from, to); done.Push((from, to)); }
        try
        {
            foreach (string folder in titles)
            {
                string saves = Path.Combine(folder, SavesFolder);
                if (Directory.Exists(saves)) Step(saves, Path.Combine(folder, ReplacedPrefix + mark));
                Step(Path.Combine(folder, RestoringPrefix + mark), saves);
            }
        }
        catch (Exception error)
        {
            string? stuck = null;
            while (done.TryPop(out var step))
            {
                try { moveFolder(step.To, step.From); }
                catch (Exception e) when (e is IOException or UnauthorizedAccessException) { stuck = step.To; }
            }
            throw new IOException(stuck is null
                ? "The restore failed and your saves were put back as they were. " + error.Message
                : $"The restore failed and not every folder could be put back. Your saves are in {stuck} and in the backup made before the restore. {error.Message}", error);
        }
    }

    /// Finishes what a restore that was cut off (a power cut, a killed launcher) left: a title whose
    /// saves were moved aside and not yet replaced gets them back.
    internal void RecoverInterrupted()
    {
        lock (Gate)
            foreach (var category in categories)
                try { Recover(category); }
                catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
    }

    private void Recover(SaveCategory category)
    {
        foreach (var title in Titles(category.Root))
        {
            string saves = Path.Combine(title.FullName, SavesFolder);
            if (Directory.Exists(saves)) continue;
            var aside = title.EnumerateDirectories(ReplacedPrefix + "*").Where(folder => !IsLink(folder))
                .OrderByDescending(folder => folder.LastWriteTimeUtc).FirstOrDefault();
            if (aside is not null) moveFolder(aside.FullName, saves);
        }
    }

    // ---- Files ----

    private static IEnumerable<DirectoryInfo> Titles(string root) => !Directory.Exists(root) ? [] :
        new DirectoryInfo(root).EnumerateDirectories().Where(folder => TitleName().IsMatch(folder.Name) && !IsLink(folder)).ToArray();

    /// Every file in the titles' saves folders, in a fixed order. Links are not followed; the first is reported.
    private static List<Source> Scan(string root, out string? link)
    {
        var found = new List<Source>();
        string? linked = null;
        void Walk(DirectoryInfo folder, string path)
        {
            if (IsLink(folder)) { linked ??= path; return; }
            foreach (var file in folder.EnumerateFiles())
            {
                if (IsLink(file)) linked ??= $"{path}/{file.Name}";
                else found.Add(new Source($"{path}/{file.Name}", file.FullName, file.Length, file.LastWriteTimeUtc));
            }
            foreach (var child in folder.EnumerateDirectories()) Walk(child, $"{path}/{child.Name}");
        }
        foreach (var title in Titles(root))
        {
            var saves = new DirectoryInfo(Path.Combine(title.FullName, SavesFolder));
            if (!saves.Exists) continue;
            if (IsLink(saves)) throw new IOException($"{saves.FullName} is a link, so its saves cannot be backed up or restored.");
            Walk(saves, $"{title.Name}/{SavesFolder}");
        }
        link = linked;
        found.Sort((a, b) => string.CompareOrdinal(a.Path, b.Path));
        return found;
    }

    private static SaveBackupFile[] HashAll(List<Source> sources, CancellationToken stop) => [.. sources.Select(source =>
    {
        stop.ThrowIfCancellationRequested();
        return new SaveBackupFile(source.Path, source.Size, Hash(source.FullPath));
    })];

    private static bool SameFiles(SaveBackupFile[] a, SaveBackupFile[] b) => a.Length == b.Length &&
        a.Zip(b).All(pair => pair.First.Path == pair.Second.Path && pair.First.Size == pair.Second.Size &&
            SameHash(pair.First.Sha256, pair.Second.Sha256));

    private static bool SameHash(string a, string b) => string.Equals(a, b, StringComparison.OrdinalIgnoreCase);

    private static FileStream OpenShared(string path) => new(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);

    private static string Hash(string path)
    {
        using var stream = OpenShared(path);
        return Convert.ToHexString(SHA256.HashData(stream));
    }

    /// Copies one file with its time (the launcher compares save times) and reads the copy back.
    private static void CopyVerified(string from, string to, SaveBackupFile expected)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(to)!);
        using (var input = OpenShared(from))
        using (var output = new FileStream(to, FileMode.CreateNew, FileAccess.Write))
        {
            input.CopyTo(output);
            output.Flush(flushToDisk: true);
        }
        File.SetLastWriteTimeUtc(to, File.GetLastWriteTimeUtc(from));
        if (new FileInfo(to).Length != expected.Size || !SameHash(Hash(to), expected.Sha256))
            throw new IOException($"The copy of {Path.GetFileName(from)} does not match.");
    }

    /// `path` under `folder`, refused if it would end up anywhere else.
    private static string Inside(string folder, string path)
    {
        string root = Path.GetFullPath(folder);
        string full = Path.GetFullPath(Path.Combine(root, path.Replace('/', Path.DirectorySeparatorChar)));
        return FolderLink.Inside(full, root) ? full : throw new IOException("A backup has a file outside its folder.");
    }

    private static bool IsLink(FileSystemInfo info) => info.Exists && (info.Attributes & FileAttributes.ReparsePoint) != 0;

    /// A virus scanner can hold a file just written for a moment.
    private static void MoveFolder(string from, string to)
    {
        for (int attempt = 1; ; attempt++)
        {
            try { Directory.Move(from, to); return; }
            catch (Exception e) when (attempt < 5 && e is IOException or UnauthorizedAccessException)
            {
                Thread.Sleep(100 * attempt);
            }
        }
    }

    private static void TryDelete(string folder)
    {
        try { if (Directory.Exists(folder)) Directory.Delete(folder, recursive: true); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
    }

    // ---- Save slots ----

    /// The newest save slot in the copied files: the latest version of each slot has the time and name.
    private static (long SavedAt, string? Name) LatestSave(string copies, SaveBackupFile[] files)
    {
        (long SavedAt, string? Name) latest = (0, null);
        var slots = files.Select(file => file.Path.Split('/'))
            .Where(parts => parts.Length >= 5 && parts[^1] == "1" && parts[^2].StartsWith('v') &&
                parts[^3].StartsWith("SARC", StringComparison.Ordinal) && long.TryParse(parts[^2].AsSpan(1), out _))
            .GroupBy(parts => string.Join('/', parts[..^2]));
        foreach (var slot in slots)
        {
            string[] version = slot.MaxBy(parts => long.Parse(parts[^2].AsSpan(1), CultureInfo.InvariantCulture))!;
            var header = ReadSlotHeader(Path.Combine([copies, .. version]));
            if (header.SavedAt > latest.SavedAt)
                latest = (header.SavedAt, header.Name ?? version[^3].Split('~')[0]);
        }
        return latest;
    }

    /// The save time (Unix seconds) and name in a slot's header blob; (0, null) when it is not one.
    internal static (long SavedAt, string? Name) ReadSlotHeader(string path)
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
}
