using System.Diagnostics;

namespace OmegaLauncher;

/// Where Omega keeps its files: one folder, %LOCALAPPDATA%\Omega (since 5 December 2026).
/// The runner, saves and caches are in it, the runner's home in Omega\darner (its upstream
/// name; play.ps1 and the launcher set DARNER_HOME) and the launcher's own files in Omega\launcher.
internal static class OmegaPaths
{
    internal static readonly string Local = Environment.GetEnvironmentVariable("LOCALAPPDATA") is { Length: > 0 } path
        ? path : Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
    internal static readonly string Root = Path.Combine(Local, "Omega");
    internal static readonly string RunnerHome = Path.Combine(Root, "darner");
    internal static readonly string Launcher = Path.Combine(Root, "launcher");
}

/// Brings Omega's files over from the three folders they used to be in, on the first start of a
/// launcher that uses %LOCALAPPDATA%\Omega. scripts/Move-OmegaStorage.ps1 does the same for
/// play.ps1 and the runner build (all but the launcher's folder, which this moves itself).
/// Each entry is moved, not copied (one drive); one already in the new place stays, and the old
/// folder is then renamed &lt;name&gt;.moved-to-Omega-&lt;time&gt; with the old copies in it.
internal static class StorageMove
{
    private static (string From, string To)[] Moves() =>
    [
        (Path.Combine(OmegaPaths.Local, "victory"), OmegaPaths.Root),
        (Path.Combine(OmegaPaths.Local, "darner"), OmegaPaths.RunnerHome),
        (Path.Combine(OmegaPaths.Local, "Omega Launcher"), OmegaPaths.Launcher),
    ];

    /// Moves what is left in the old folders. Returns what to tell the player when the game runs
    /// (nothing is moved then), else null; files in use are left and moved at a later start.
    internal static string? Run()
    {
        // Isolated tests keep their files elsewhere and never touch the real ones.
        if (Environment.GetEnvironmentVariable("OMEGA_LAUNCHER_STATE") is { Length: > 0 }) return null;
        var pending = Moves().Where(m => Directory.Exists(m.From)).ToArray();
        if (pending.Length == 0) return null;
        foreach (var name in Launcher.RunnerProcessNames)
        {
            var running = Process.GetProcessesByName(name);
            foreach (var p in running) p.Dispose();
            if (running.Length != 0)
                return $"Omega now keeps its files in {OmegaPaths.Root} and moves them there once. Close the game, then open the launcher again.";
        }
        string stamp = DateTime.Now.ToString("yyyyMMdd-HHmmss");
        var failed = new List<string>();
        foreach (var (from, to) in pending)
        {
            Merge(from, to, failed);
            if (failed.Count == 0 && Directory.Exists(from))
            {
                try { Directory.Move(from, $"{from}.moved-to-Omega-{stamp}"); }
                catch (Exception e) when (e is IOException or UnauthorizedAccessException) { failed.Add(from); }
            }
        }
        // A file in use (the update window still writing update.log to the old launcher folder)
        // stays where it is: the old folder is kept and the next start moves the rest.
        return null;
    }

    private static void Merge(string from, string to, List<string> failed)
    {
        Directory.CreateDirectory(to);
        foreach (string dir in Directory.GetDirectories(from))
        {
            string target = Path.Combine(to, Path.GetFileName(dir));
            try
            {
                if (!Directory.Exists(target) && !File.Exists(target)) Directory.Move(dir, target);
                else if (Directory.Exists(target)) Merge(dir, target, failed);
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { failed.Add(dir); }
        }
        foreach (string file in Directory.GetFiles(from))
        {
            string target = Path.Combine(to, Path.GetFileName(file));
            try { if (!File.Exists(target) && !Directory.Exists(target)) File.Move(file, target); }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { failed.Add(file); }
        }
        try { if (!Directory.EnumerateFileSystemEntries(from).Any()) Directory.Delete(from); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
    }
}
