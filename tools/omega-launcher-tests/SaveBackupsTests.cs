using System.Buffers.Binary;
using System.Text;
using OmegaLauncher;

/// Save backups on synthetic saves in a temporary folder.
internal static class SaveBackupsTests
{
    private const string Title = "0A0B0C0D", OtherTitle = "0A0B0C0E";

    internal static void Run(Action<bool, string> check)
    {
        var temp = Directory.CreateTempSubdirectory("omega-save-backups-");
        try
        {
            Snapshots(check, Directory.CreateDirectory(Path.Combine(temp.FullName, "snapshots")).FullName);
            Retention(check, Directory.CreateDirectory(Path.Combine(temp.FullName, "retention")).FullName);
            Restores(check, Directory.CreateDirectory(Path.Combine(temp.FullName, "restores")).FullName);
            FailedSwap(check, Directory.CreateDirectory(Path.Combine(temp.FullName, "swap")).FullName);
            Links(check, Directory.CreateDirectory(Path.Combine(temp.FullName, "links")).FullName);
            Autosaves(check, Directory.CreateDirectory(Path.Combine(temp.FullName, "autosaves")).FullName);
            Traversal(check, Directory.CreateDirectory(Path.Combine(temp.FullName, "traversal")).FullName);
        }
        finally { temp.Delete(recursive: true); }
    }

    private static SaveBackups Backups(string root, Func<DateTimeOffset>? clock = null, Action<string, string>? move = null) =>
        new(Path.Combine(root, "save-backups"),
            [new("story", "Story", Path.Combine(root, "data")), new("sandbox", "Sandbox", Path.Combine(root, "sandbox-single"))],
            "v0.0.0", clock, move);

    private static string Write(string root, string path, string text)
    {
        string file = Path.Combine(root, path.Replace('/', '\\'));
        Directory.CreateDirectory(Path.GetDirectoryName(file)!);
        File.WriteAllText(file, text);
        return file;
    }

    private static void WriteSlot(string root, string slot, int version, uint savedAt, string name)
    {
        byte[] header = new byte[0x24 + (name.Length + 1) * 2];
        BinaryPrimitives.WriteUInt32LittleEndian(header.AsSpan(0x10), savedAt);
        Encoding.Unicode.GetBytes(name).CopyTo(header, 0x24);
        string folder = Path.Combine(root, "data", Title, "saves", "user", slot, "v" + version);
        Directory.CreateDirectory(folder);
        File.WriteAllBytes(Path.Combine(folder, "1"), header);
        File.WriteAllText(Path.Combine(folder, "0"), "body " + name);
    }

    private static string? Refusal(Action action)
    {
        try { action(); return null; }
        catch (IOException e) { return e.Message; }
    }

    private static void Autosaves(Action<bool, string> check, string root)
    {
        DateTimeOffset now = new(2026, 1, 1, 12, 0, 0, TimeSpan.Zero);
        var backups = Backups(root, () => now);
        var autosaves = new SaveBackups(Path.Combine(root, "autosaves"),
            [new("story", "Story", Path.Combine(root, "data"))], "v0.0.0", () => now);
        string slot = Path.Combine(root, "data", Title, "saves", "user", "SARC0015~aa");
        // The runner puts the new version beside the old one and then deletes the old one.
        void Save(int version, string name)
        {
            WriteSlot(root, "SARC0015~aa", version, (uint)(1_700_000_000 + version), name);
            if (Directory.Exists(Path.Combine(slot, "v" + (version - 1)))) Directory.Delete(Path.Combine(slot, "v" + (version - 1)), true);
            now = now.AddMinutes(1);
        }
        WriteSlot(root, "SARC0002~bb", 3, 1_700_000_500, "Manual slot");
        check(autosaves.KeepNewAutosaves() is { Created.Count: 0, Errors.Count: 0 }, "A manual save is not kept as an autosave");
        Save(8, "(Autosave) Mission 8");
        check(autosaves.KeepNewAutosaves().Created is [{ Manifest: { SaveName: "(Autosave) Mission 8", Files.Length: 2 } }], "A new autosave is copied alone");
        check(autosaves.KeepNewAutosaves().Created.Count == 0, "The same autosave is copied once");
        for (int version = 9; version <= 14; version++)
        {
            Save(version, "(Autosave) Mission " + version);
            autosaves.KeepNewAutosaves();
        }
        Directory.CreateDirectory(Path.Combine(slot, "v15.new"));
        var again = new SaveBackups(Path.Combine(root, "autosaves"), [new("story", "Story", Path.Combine(root, "data"))], "v0.0.0", () => now);
        check(again.KeepNewAutosaves() is { Created.Count: 0, Errors.Count: 0 }, "A restarted launcher and a half-written version add nothing");
        Directory.Delete(Path.Combine(slot, "v15.new"));
        var kept = autosaves.List();
        check(kept.Select(copy => copy.Manifest.SaveName).SequenceEqual(new[] { 14, 13, 12, 11, 10 }.Select(n => "(Autosave) Mission " + n)), "The newest five autosaves are kept");

        var wanted = kept.Single(copy => copy.Manifest.SaveName == "(Autosave) Mission 12");
        autosaves.RestoreAutosave(wanted.Id, backups);
        check(File.ReadAllText(Path.Combine(slot, "v15", "0")) == "body (Autosave) Mission 12" && File.Exists(Path.Combine(slot, "v14", "0")) &&
            File.ReadAllText(Path.Combine(root, "data", Title, "saves", "user", "SARC0002~bb", "v3", "0")) == "body Manual slot",
            "An autosave is put back as the slot's next version and other saves stay");
        check(backups.List() is [{ Manifest: { Reason: SaveBackups.BeforeRestore, Files.Length: 4 } }], "All saves are backed up before an autosave is restored");
        check(autosaves.KeepNewAutosaves() is { Created.Count: 0, Errors.Count: 0 } && autosaves.List().Count == 5, "A restored autosave does not push out another");

        File.WriteAllText(Path.Combine(wanted.Folder, "files", wanted.Manifest.Files[0].Path.Replace('/', '\\')), "tampered");
        check(Refusal(() => autosaves.RestoreAutosave(wanted.Id, backups)) is not null && !Directory.Exists(Path.Combine(slot, "v16")), "A changed autosave copy is refused");
    }

    private static void Snapshots(Action<bool, string> check, string root)
    {
        var backups = Backups(root);
        var none = backups.BackUpAll(SaveBackups.Automatic);
        check(none.Created.Count == 0 && none.Errors.Count == 0 && backups.List().Count == 0, "Without saves nothing is backed up");

        WriteSlot(root, "SARC0000~aa", 9, 1_700_000_000, "Older version");
        WriteSlot(root, "SARC0000~aa", 10, 1_700_000_100, "Synthetic slot");
        WriteSlot(root, "SARC0001~bb", 1, 1_700_000_050, "Another slot");
        Write(root, "data/" + Title + "/crashes.log", "log");
        Write(root, "data/" + Title + "/storage/cache", "cache");
        Write(root, "data/" + Title + " BAK/saves/old", "old");
        var round = backups.BackUpAll(SaveBackups.Automatic);
        check(round.Errors.Count == 0 && round.Created.Count == 1 && backups.List() is [{ Manifest: { Category: "story", SaveName: "Synthetic slot", SavedAt: 1_700_000_100, LauncherVersion: "v0.0.0" } }],
            "A backup records its category and the newest save slot");
        var made = backups.List().Single();
        check(made.Manifest.Files.Length == 6 && made.Manifest.Files.All(file => file.Path.StartsWith(Title + "/saves/", StringComparison.Ordinal)) &&
            SaveBackups.Verify(made) is null, "Only the saves are copied, not logs, caches or BAK folders");
        check(!Directory.EnumerateDirectories(Path.Combine(root, "save-backups"), ".s*").Any(), "No staging folder is left behind");

        check(backups.BackUpAll(SaveBackups.Automatic) is { Created.Count: 0, Unchanged.Count: 1 }, "Unchanged saves are not backed up again");
        check(backups.BackUpAll(SaveBackups.Manual).Created.Count == 1 && backups.BackUpAll(SaveBackups.Manual).Created.Count == 0,
            "A manual backup is made beside an automatic one, once");
        Write(root, "data/" + Title + "/saves/user/SARC0001~bb/v1/0", "changed");
        Write(root, "sandbox-single/" + Title + "/saves/user/a", "sandbox");
        check(backups.BackUpAll(SaveBackups.Automatic).Created.Count == 2, "Each changed category gets its own backup");

        string half = Directory.CreateDirectory(Path.Combine(root, "save-backups", "20260101-000000-000-story")).FullName;
        Write(half, "files/" + Title + "/saves/a", "half");
        check(backups.List().All(backup => backup.Folder != half), "A folder without a manifest is not listed");

        var stopped = new CancellationTokenSource();
        stopped.Cancel();
        bool cancelled = false;
        try { backups.BackUpAll(SaveBackups.Automatic, stopped.Token); }
        catch (OperationCanceledException) { cancelled = true; }
        check(cancelled, "A backup can be stopped");
    }

    private static void Retention(Action<bool, string> check, string root)
    {
        var now = new DateTimeOffset(2026, 1, 1, 12, 0, 0, TimeSpan.Zero);
        var backups = Backups(root, () => now);
        void Make(string reason)
        {
            Write(root, "data/" + Title + "/saves/a", reason + now.Ticks);
            if (backups.BackUpAll(reason).Created.Count != 1) throw new InvalidOperationException("No backup was made.");
        }
        Make(SaveBackups.Manual);
        string foreign = Directory.CreateDirectory(Path.Combine(root, "save-backups", "20250101-000000-000-story")).FullName;
        // Two a day for 20 days, then 20 on the last day.
        for (int day = 1; day <= 20; day++)
        {
            now = new DateTimeOffset(2026, 2, day, 9, 0, 0, TimeSpan.Zero);
            Make(SaveBackups.Automatic);
            now = now.AddHours(3);
            Make(SaveBackups.Automatic);
        }
        now = new DateTimeOffset(2026, 2, 21, 12, 0, 0, TimeSpan.Zero);
        for (int i = 0; i < 20; i++)
        {
            Make(SaveBackups.Automatic);
            now = now.AddMinutes(1);
        }
        var kept = backups.List();
        var automatic = kept.Where(backup => backup.Manifest.Reason == SaveBackups.Automatic).Select(backup => backup.Manifest.Time.UtcDateTime).ToList();
        check(automatic.Count(time => time.Day == 21) == 20, "The newest 20 automatic backups are kept");
        // 14 days before 21 February 12:19 is 7 February 12:19: the 12:00 one of the 7th is too old.
        check(automatic.Where(time => time.Day < 21).Select(time => (time.Day, time.Hour)).Order()
            .SequenceEqual(Enumerable.Range(8, 13).Select(day => (day, 12))), "Before those, the newest of each day is kept for 14 days");
        check(kept.Count(backup => backup.Manifest.Reason == SaveBackups.Manual) == 1 && Directory.Exists(foreign),
            "Manual backups and folders that are not ours are never pruned");
    }

    private static void Restores(Action<bool, string> check, string root)
    {
        var backups = Backups(root);
        string save = Write(root, "data/" + Title + "/saves/user/a", "first");
        var written = new DateTime(2026, 1, 2, 3, 4, 5, DateTimeKind.Utc);
        File.SetLastWriteTimeUtc(save, written);
        string first = backups.BackUpAll(SaveBackups.Manual).Created.Single().Id;
        File.WriteAllText(save, "second");
        string added = Write(root, "data/" + Title + "/saves/user/b", "added later");
        string log = Write(root, "data/" + Title + "/crashes.log", "log");
        string other = Write(root, "data/" + OtherTitle + "/saves/c", "other title");

        backups.Restore(first);
        check(File.ReadAllText(save) == "first" && File.GetLastWriteTimeUtc(save) == written && !File.Exists(added),
            "A restore puts back exactly the saves of the backup, with their times");
        check(File.Exists(log) && File.ReadAllText(other) == "other title" &&
            !Directory.EnumerateDirectories(Path.Combine(root, "data", Title), ".s*").Any(),
            "A restore leaves everything beside the saves alone and cleans up");
        var before = backups.List().Single(backup => backup.Manifest.Reason == SaveBackups.BeforeRestore);
        backups.Restore(before.Id);
        check(File.ReadAllText(save) == "second" && File.Exists(added), "The backup made before a restore can be restored");

        var target = backups.List().Single(backup => backup.Id == first);
        File.WriteAllText(Path.Combine(target.Folder, "files", Title, "saves", "user", "a"), "FIRST");
        int count = backups.List().Count;
        check(Refusal(() => backups.Restore(first)) is { } refusal && refusal.Contains("damaged") &&
            File.ReadAllText(save) == "second" && backups.List().Count == count, "A tampered backup is refused before anything changes");
        check(Refusal(() => backups.Restore("..")) is not null, "A backup that is not in the list cannot be restored");

        // A restore cut off between its two renames.
        string saves = Path.Combine(root, "data", Title, "saves");
        Directory.Move(saves, Path.Combine(root, "data", Title, ".saves-replaced-test"));
        backups.RecoverInterrupted();
        check(File.ReadAllText(save) == "second", "Saves moved aside by an interrupted restore come back");
    }

    private static void FailedSwap(Action<bool, string> check, string root)
    {
        string a = Write(root, "data/" + Title + "/saves/a", "old a");
        string b = Write(root, "data/" + OtherTitle + "/saves/b", "old b");
        string id = Backups(root).BackUpAll(SaveBackups.Manual).Created.Single().Id;
        File.WriteAllText(a, "live a");
        File.WriteAllText(b, "live b");

        // The new saves of the second title cannot be renamed into place.
        int placed = 0;
        var failing = Backups(root, move: (from, to) =>
        {
            if (Path.GetFileName(from).StartsWith(".saves-restoring-", StringComparison.Ordinal) && ++placed == 2)
                throw new IOException("synthetic failure");
            Directory.Move(from, to);
        });
        string? message = Refusal(() => failing.Restore(id));
        check(placed == 2 && message is not null && message.Contains("synthetic failure") &&
            File.ReadAllText(a) == "live a" && File.ReadAllText(b) == "live b", "A failed swap puts every title's saves back");
        check(!Directory.EnumerateDirectories(Path.Combine(root, "data"), ".s*", SearchOption.AllDirectories).Any(),
            "A failed swap leaves no staged folders");

        // The backup before the restore cannot be made.
        var full = Backups(root, move: (_, _) => throw new IOException("disk full"));
        check(Refusal(() => full.Restore(id)) is { } stopped && stopped.Contains("nothing was restored") && File.ReadAllText(a) == "live a",
            "Without a backup of the current saves nothing is restored");
    }

    private static void Links(Action<bool, string> check, string root)
    {
        string outside = Directory.CreateDirectory(Path.Combine(root, "outside")).FullName;
        File.WriteAllText(Path.Combine(outside, "private"), "outside");
        string save = Write(root, "data/" + Title + "/saves/user/a", "save");
        var backups = Backups(root);
        string plain = backups.BackUpAll(SaveBackups.Manual).Created.Single().Id;
        File.WriteAllText(save, "newer");
        string link = Path.Combine(root, "data", Title, "saves", "user", "linked");
        FolderLink.Create(link, outside);
        try
        {
            var made = backups.BackUpAll(SaveBackups.Automatic).Created.Single();
            check(made.Manifest.Files is [{ Path: Title + "/saves/user/a" }], "A junction inside the saves is not followed");
            check(Refusal(() => backups.Restore(plain)) is not null && File.ReadAllText(save) == "newer" && Directory.Exists(link),
                "Saves with a junction inside are not replaced");
        }
        finally { Directory.Delete(link); }
        check(File.Exists(Path.Combine(outside, "private")), "The junction's target is untouched");
    }

    private static void Traversal(Action<bool, string> check, string root)
    {
        check(SaveBackups.SafePath(Title + "/saves/user/a"), "A plain save path is accepted");
        foreach (string path in new[] { "../a", Title + "/saves/../../a", Title + "/saves/..\\a", Title + "/saves//a", "C:/saves/a",
            "/" + Title + "/saves/a", Title + "/saves/a:stream", Title + "/other/a", Title + "/saves", Title + "/saves/NUL", Title + "/saves/a." })
            check(!SaveBackups.SafePath(path), "A manifest path is rejected: " + path);

        string save = Write(root, "data/" + Title + "/saves/a", "save");
        var backups = Backups(root);
        var made = backups.BackUpAll(SaveBackups.Manual).Created.Single();
        string manifest = Path.Combine(made.Folder, "backup.json");
        File.WriteAllText(manifest, File.ReadAllText(manifest).Replace(Title + "/saves/a", Title + "/saves/../../../b"));
        check(backups.List().Count == 0 && Refusal(() => backups.Restore(made.Id)) is not null && File.ReadAllText(save) == "save",
            "A manifest that leads out of its folder is neither listed nor restored");
    }
}
