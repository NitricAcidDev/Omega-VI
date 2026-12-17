namespace OmegaLauncher;

/// Where the mods' own folders are (since 17 December 2026). The folder the runner loads mods
/// from (Omega\mods, with Kerosene's and Multi's files) stays where it was. Everything else the
/// mods need used to sit loose beside the saves and caches (kerosene, kerosene-multi,
/// meritline-build, custom-mods, mods-off, mods-backup ...); it now lives in
/// Omega\mod-data\&lt;name&gt;. Older installs are moved over in place by <see cref="Migrate"/>; until
/// that worked (a file in use, no write access) <see cref="Resolve"/> keeps pointing at the old
/// folder, so an update never loses a mod's files and never breaks the setup.
/// scripts/Move-OmegaMods.ps1 does the same for the mod install scripts.
internal static class ModFolders
{
    internal const string FolderName = "mod-data";

    /// New name inside mod-data, and where the folder used to be: "" = Omega itself,
    /// "darner" = the runner's home.
    internal static readonly (string Name, string OldName, string OldParent)[] Known =
    [
        ("kerosene", "kerosene", ""),
        ("kerosene-multi", "kerosene-multi", ""),
        ("meritline-build", "meritline-build", ""),
        ("4playerscoop", "4playerscoop", ""),
        ("first-person", "first-person", ""),
        ("custom", "custom-mods", ""),
        ("off", "mods-off", ""),
        ("off", "mods-off", "darner"),
        ("backup", "mods-backup", ""),
        ("backup", "mods-backup", "darner"),
    ];

    internal static string Path(string root, string name) => System.IO.Path.Combine(root, FolderName, name);

    /// The folder to use for a mod folder: the new one, or the old one while it is the only one.
    internal static string Resolve(string root, string name)
    {
        string current = Path(root, name);
        if (Directory.Exists(current)) return current;
        foreach (var (known, oldName, oldParent) in Known)
        {
            if (known != name) continue;
            string old = System.IO.Path.Combine(root, oldParent, oldName);
            if (Directory.Exists(old)) return old;
        }
        return current;
    }

    internal static string Resolve(string name) => Resolve(OmegaPaths.Root, name);

    /// Moves the old folders into mod-data (one drive, a rename). A folder whose new place already
    /// exists stays where it is (the new one wins). Returns the names moved; failures are skipped and tried at the next start.
    internal static List<string> Migrate(string root)
    {
        var moved = new List<string>();
        foreach (var (name, oldName, oldParent) in Known)
        {
            string old = System.IO.Path.Combine(root, oldParent, oldName);
            string target = Path(root, name);
            if (!Directory.Exists(old) || IsLink(old) || Directory.Exists(target)) continue;
            try
            {
                Directory.CreateDirectory(System.IO.Path.Combine(root, FolderName));
                Directory.Move(old, target);
                moved.Add(System.IO.Path.Combine(oldParent, oldName));
            }
            catch (Exception error) when (error is IOException or UnauthorizedAccessException) { }
        }
        return moved;
    }

    internal static void Migrate() => Migrate(OmegaPaths.Root);

    private static bool IsLink(string path) =>
        new DirectoryInfo(path).Attributes.HasFlag(FileAttributes.ReparsePoint);
}
