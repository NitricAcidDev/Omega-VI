using System.Diagnostics;

namespace OmegaLauncher;

internal static class NextGenStorage
{
    internal static string? Migrate()
    {
        string root = OmegaPaths.Root;
        string old = Path.Combine(root, LegacyNames.OldStorageFolder);
        if (!Directory.Exists(old) || File.Exists(Path.Combine(root, "runner-ng-migrated.txt"))) return null;

        try
        {
            using var guard = new Mutex(false, @"Local\OmegaRunnerNGStorage");
            bool locked;
            try { locked = guard.WaitOne(TimeSpan.FromSeconds(10)); }
            catch (AbandonedMutexException) { locked = true; }
            if (!locked) return "Omega is still moving its files. Try opening the launcher again.";
            try
            {
                if (Launcher.RunnerProcessNames.Any(name =>
                {
                    var processes = Process.GetProcessesByName(name);
                    try { return processes.Length > 0; }
                    finally { foreach (var process in processes) process.Dispose(); }
                })) return "Close the game before Omega moves the current runner’s settings.";

                MoveDirectory(old, root, "launcher", "launcher-ng");
                foreach (string name in new[] { "cache", "mods", "mods-off", "vi-mp" })
                    MoveDirectory(old, root, name, name);
                foreach (string name in new[] { "settings.ini", "output.txt", "ray-tracing.txt", "bindings.ini", "meritline-imported.txt" })
                    MoveFile(old, root, name);
                foreach (string file in Directory.EnumerateFiles(old, "title-defaults-*.tsv"))
                    MoveFile(old, root, Path.GetFileName(file));
                File.WriteAllText(Path.Combine(root, "runner-ng-migrated.txt"), "1");
            }
            finally { guard.ReleaseMutex(); }
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            return "Could not move Omega Runner NG files. " + error.Message;
        }
        return null;
    }

    private static void MoveDirectory(string source, string target, string from, string to)
    {
        string directory = Path.Combine(source, from);
        string destination = Path.Combine(target, to);
        if (Directory.Exists(directory) && !Directory.Exists(destination))
            Directory.Move(directory, destination);
    }

    private static void MoveFile(string source, string target, string name)
    {
        string file = Path.Combine(source, name);
        string destination = Path.Combine(target, name);
        if (File.Exists(file) && !File.Exists(destination))
            File.Move(file, destination);
    }
}
