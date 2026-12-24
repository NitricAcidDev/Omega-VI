using System.Text.RegularExpressions;

namespace OmegaLauncher;

/// Every runner install gets a folder of its own, so an update leaves the one before it behind.
/// Only the selected runner stays. On Nightly the last Stable runner stays too, to roll back to.
internal static class RunnerSlots
{
    /// The name of the last runner that was selected on Stable.
    internal const string StableFile = "stable.txt";
    private const string Removing = ".remove-";
    private static readonly Regex SlotName = new(@"\Av063-[a-f0-9]{16}-[a-f0-9]{8}\z");

    internal static void Tidy(string root, bool stable, Func<bool> gameRunning)
    {
        try
        {
            if (!Directory.Exists(root) || gameRunning()) return;
            // The launcher's installer holds this file while it works.
            using var lease = new FileStream(Path.Combine(root, "package-install.lock"), FileMode.OpenOrCreate,
                FileAccess.Write, FileShare.None);
            string selection = Path.Combine(root, "current.txt");
            string current = Read(selection);
            // Without a working selected runner, an older folder may be all there is.
            if (!SlotName.IsMatch(current) || !File.Exists(Path.Combine(root, current, "omega.exe"))) return;
            string stableFile = Path.Combine(root, StableFile);
            if (stable) File.WriteAllText(stableFile, current);
            string kept = Read(stableFile);
            // A folder newer than the selection is a build that has not been selected yet.
            var selected = File.GetLastWriteTimeUtc(selection);
            foreach (string folder in Directory.GetDirectories(root))
            {
                string name = Path.GetFileName(folder);
                if (name.StartsWith(Removing, StringComparison.Ordinal)) Delete(folder);
                else if (SlotName.IsMatch(name) && name != current && name != kept &&
                    Directory.GetCreationTimeUtc(folder) < selected)
                {
                    // Renaming fails while a file in it is open, so a runner in use is never half deleted.
                    string doomed = Path.Combine(root, Removing + name);
                    try { Directory.Move(folder, doomed); }
                    catch (Exception error) when (error is IOException or UnauthorizedAccessException) { continue; }
                    Delete(doomed);
                }
            }
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException) { }
    }

    private static string Read(string path) => File.Exists(path) ? File.ReadAllText(path).Trim() : "";

    /// What cannot be deleted now is tried again on the next start.
    private static void Delete(string folder)
    {
        try { Directory.Delete(folder, recursive: true); }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException) { }
    }
}
