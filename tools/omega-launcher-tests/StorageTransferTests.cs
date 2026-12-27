using OmegaLauncher;

internal static class StorageTransferTests
{
    internal static void Run(Action<bool, string> check)
    {
        var temp = Directory.CreateTempSubdirectory("omega-storage-retry-");
        try
        {
            string request = Path.Combine(temp.FullName, "move.txt");
            string root = Path.Combine(temp.FullName, "default");
            string custom = Directory.CreateDirectory(Path.Combine(temp.FullName, "custom")).FullName;
            File.WriteAllText(Path.Combine(custom, "a"), "first");
            File.WriteAllText(Path.Combine(custom, "b"), "second");
            // A legacy move back to the default starts with only a blank destination line.
            File.WriteAllText(request, "\n");
            string? error = StorageTransfer.Resume(request, root, custom, (from, to) =>
            {
                Directory.CreateDirectory(to);
                File.Move(Path.Combine(from, "a"), Path.Combine(to, "a"));
                throw new IOException("file in use");
            });
            check(error is not null && error.Contains(custom) && error.Contains(root) &&
                File.ReadAllLines(request).SequenceEqual([root, custom]),
                "Partial storage moves report both locations and retain the original source");
            bool blocked = false;
            try { StorageTransfer.Write(request, root, "other"); }
            catch (IOException) { blocked = true; }
            check(blocked, "A second request cannot replace the recovery record");
            error = StorageTransfer.Resume(request, root, root, (from, to) =>
                File.Move(Path.Combine(from, "b"), Path.Combine(to, "b")));
            check(error is null && !File.Exists(request) && File.ReadAllText(Path.Combine(root, "a")) == "first" &&
                File.ReadAllText(Path.Combine(root, "b")) == "second",
                "Retry finishes with both files even when the default directory already exists");

            StorageTransfer.Write(request, custom, root);
            error = StorageTransfer.Resume(request, root, root, (_, _) => { });
            check(error is not null && File.Exists(request), "A missing junction cannot complete a storage move");
            File.WriteAllText(request, "");
            bool moved = false;
            error = StorageTransfer.Resume(request, root, root, (_, _) => moved = true);
            check(!moved && error is not null && File.Exists(request), "An empty move request cannot start a transfer");
        }
        finally { temp.Delete(recursive: true); }
    }
}
