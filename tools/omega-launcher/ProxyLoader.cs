namespace OmegaLauncher;

/// A mod loader from another project that only works from the runner's own folder, described as
/// data. Its release is unpacked in one folder ("bundle") and the player's own files are kept in
/// another ("user"), both outside the runner. For one start the loader is put beside the runner's
/// exe and afterwards taken out again, so a runner update or a switched-off mod leaves no trace
/// and the player's files are never inside a folder an update replaces. Another loader that works
/// this way needs a new description, not new code.
internal sealed record ProxyLoaderSpec(
    string Name,
    /// The DLL Windows loads for the game. Someone else's copy in the runner folder is never touched.
    string Proxy,
    /// The loader's own files and folders, copied in for each start.
    string[] Files,
    string[] Folders,
    /// Folders the player adds to: linked into the runner folder, so changes are kept.
    string[] UserFolders,
    /// Settings the loader rewrites: copied in, and copied back afterwards.
    string[] UserFiles,
    /// Bundled files that start switched off, in a ".disabled" folder beside their own.
    string[] DisabledByDefault);

internal static class ProxyLoader
{
    private const string Disabled = ".disabled";

    private static string Mark(string runner, ProxyLoaderSpec spec) => Path.Combine(runner, $"omega-loader-{spec.Name}.txt");

    internal static bool Attached(ProxyLoaderSpec spec, string runner) => File.Exists(Mark(runner, spec));

    /// Brings the player's folders up to date with a newly unpacked bundle. The bundle's own files
    /// are replaced; settings (*.ini) and the player's own files stay, and a file the player moved
    /// to ".disabled" or switched off ("<name>.off", ModModes.cs) stays so.
    internal static void Seed(ProxyLoaderSpec spec, string bundle, string user)
    {
        foreach (string folder in spec.UserFolders)
        {
            Directory.CreateDirectory(Path.Combine(user, folder));
            string from = Path.Combine(bundle, folder);
            if (!Directory.Exists(from)) continue;
            foreach (string file in Directory.EnumerateFiles(from, "*", SearchOption.AllDirectories))
            {
                string name = Path.GetRelativePath(from, file);
                string target = Path.Combine(user, folder, name);
                string off = Path.Combine(user, folder, Disabled, name);
                if (File.Exists(off) || (!File.Exists(target) &&
                    spec.DisabledByDefault.Contains($"{folder}/{name.Replace('\\', '/')}", StringComparer.OrdinalIgnoreCase)))
                    target = off;
                else if (!File.Exists(target) && File.Exists(target + ModModes.Off)) target += ModModes.Off;
                if (File.Exists(target) && Path.GetExtension(name).Equals(".ini", StringComparison.OrdinalIgnoreCase)) continue;
                Directory.CreateDirectory(Path.GetDirectoryName(target)!);
                File.Copy(file, target, overwrite: true);
            }
        }
        Directory.CreateDirectory(user);
        foreach (string name in spec.UserFiles)
        {
            string from = Path.Combine(bundle, name), target = Path.Combine(user, name);
            if (File.Exists(from) && !File.Exists(target)) File.Copy(from, target);
        }
    }

    /// Puts the loader beside the runner for one start. Throws, having changed nothing, when the
    /// runner folder already holds a copy someone installed there by hand.
    internal static void Attach(ProxyLoaderSpec spec, string bundle, string user, string runner)
    {
        Detach(spec, user, runner);
        string[] own = [.. spec.Files.Where(name => File.Exists(Path.Combine(bundle, name)))];
        if (!own.Contains(spec.Proxy)) throw new IOException($"{spec.Name} is incomplete: reinstall it.");
        var folders = spec.Folders.Where(name => Directory.Exists(Path.Combine(bundle, name))).ToArray();
        foreach (string name in own.Concat(folders).Concat(spec.UserFolders).Concat(spec.UserFiles))
        {
            string there = Path.Combine(runner, name);
            // Our own link, left when the mark could not be written, is not someone else's.
            if (FolderLink.Target(there) is { } target && FolderLink.Inside(target, user)) continue;
            if (File.Exists(there) || Directory.Exists(there))
                throw new IOException($"The runner folder already has {name}. Remove that hand-made {spec.Name} install first.");
        }

        // The mark goes first, so a half-made install can always be taken out again.
        File.WriteAllLines(Mark(runner, spec), own.Concat(folders.Select(name => name + "/"))
            .Concat(spec.UserFiles));
        try
        {
            foreach (string name in own.Concat(spec.UserFolders))
                Directory.CreateDirectory(Path.GetDirectoryName(Path.Combine(runner, name))!);
            foreach (string name in own) File.Copy(Path.Combine(bundle, name), Path.Combine(runner, name));
            foreach (string name in folders) Copy(Path.Combine(bundle, name), Path.Combine(runner, name));
            foreach (string name in spec.UserFiles)
                if (File.Exists(Path.Combine(user, name))) File.Copy(Path.Combine(user, name), Path.Combine(runner, name));
            foreach (string name in spec.UserFolders)
            {
                string link = Path.Combine(runner, name), target = Path.Combine(user, name);
                Directory.CreateDirectory(target);
                if (FolderLink.Target(link) is null) FolderLink.Create(link, target);
            }
        }
        catch
        {
            Detach(spec, user, runner);
            throw;
        }
    }

    /// Takes out what Attach put in, keeping the settings the loader changed. Files the loader
    /// wrote itself (its log) stay.
    internal static void Detach(ProxyLoaderSpec spec, string user, string runner)
    {
        // Links first: they are recognised by where they lead, with or without the mark.
        foreach (string name in spec.UserFolders)
        {
            string link = Path.Combine(runner, name);
            if (FolderLink.Target(link) is { } target && FolderLink.Inside(target, user)) Directory.Delete(link);
        }
        string mark = Mark(runner, spec);
        if (!File.Exists(mark)) return;
        foreach (string line in File.ReadAllLines(mark))
        {
            string name = line.TrimEnd('/');
            // Only names the description knows: a damaged mark cannot delete anything else.
            if (line.EndsWith('/'))
            {
                if (spec.Folders.Contains(name) && Directory.Exists(Path.Combine(runner, name)))
                    Directory.Delete(Path.Combine(runner, name), recursive: true);
                continue;
            }
            string there = Path.Combine(runner, name);
            if (!File.Exists(there)) continue;
            if (spec.UserFiles.Contains(name))
            {
                Directory.CreateDirectory(user);
                File.Copy(there, Path.Combine(user, name), overwrite: true);
            }
            else if (!spec.Files.Contains(name)) continue;
            File.Delete(there);
        }
        File.Delete(mark);
    }

    private static void Copy(string from, string to)
    {
        foreach (string file in Directory.EnumerateFiles(from, "*", SearchOption.AllDirectories))
        {
            string target = Path.Combine(to, Path.GetRelativePath(from, file));
            Directory.CreateDirectory(Path.GetDirectoryName(target)!);
            File.Copy(file, target, overwrite: true);
        }
    }
}
