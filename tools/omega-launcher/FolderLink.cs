using System.Diagnostics;

namespace OmegaLauncher;

/// Folder junctions: how a folder Omega looks for in one place is kept in another (the storage
/// location, the runner folder). Programs that use the usual path need no change.
internal static class FolderLink
{
    /// Where a junction leads, or null for a plain folder or none.
    internal static string? Target(string link)
    {
        try { return new DirectoryInfo(link).LinkTarget is { } target ? Path.GetFullPath(target) : null; }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return null; }
    }

    internal static void Create(string link, string target)
    {
        // mklink reads a "/" inside a path ("mods/native-input") as the start of a switch.
        link = Path.GetFullPath(link);
        target = Path.GetFullPath(target);
        Directory.CreateDirectory(Path.GetDirectoryName(link)!);
        // Both paths are quoted: cmd would otherwise read an & in a folder name as a new command.
        using var mklink = Process.Start(new ProcessStartInfo("cmd.exe", $"/d /s /c \"mklink /J \"{link}\" \"{target}\"\"")
        { UseShellExecute = false, CreateNoWindow = true })!;
        mklink.WaitForExit();
        if (mklink.ExitCode != 0 || Target(link) is not { } made || !Same(made, target))
            throw new IOException($"Could not link {link} to {target}.");
    }

    internal static bool Same(string a, string b) =>
        string.Equals(a.TrimEnd('\\'), b.TrimEnd('\\'), StringComparison.OrdinalIgnoreCase);

    internal static bool Inside(string path, string folder) =>
        path.StartsWith(folder.TrimEnd('\\') + "\\", StringComparison.OrdinalIgnoreCase);
}
