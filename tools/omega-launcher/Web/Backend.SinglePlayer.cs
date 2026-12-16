using System.Diagnostics;

namespace OmegaLauncher.Web;

// Single Player's Sandbox: the start menu's Single Player page (runner patch vodka-82) offers
// Story and Sandbox. Story plays the usual saves in data\. Sandbox keeps its own saves in
// sandbox-single\<title>\saves, started once from the checkout's default Sandbox save
// (saves\sandbox-default: a Building a Life autosave, the owner's decisions of 15 and 16 Dec 2026)
// or, without it, from the chapter one save Kerosene MP used (kerosene-mp-chapter1). Only the
// saves move (OMEGA_COOP_SAVE_DIR): the title storage, settings and mods stay the story's.
internal sealed partial class Backend
{
    private static string SoloSandboxRoot => Path.Combine(PlayerProfiles.Root, "sandbox-single");

    private static string SoloSandboxSaves(string title) => Path.Combine(SoloSandboxRoot, title, "saves");

    /// The default Sandbox saves for `title`: the checkout's, or else the copy built into the
    /// launcher, unpacked once into sandbox-default beside the other Omega files.
    private static string? SoloSandboxDefault(string? checkout, string title)
    {
        if (checkout is not null && Path.Combine(checkout, "saves", "sandbox-default", title, "saves") is var path &&
            StoryCheckpoints(path).Any())
            return path;
        string unpacked = Path.Combine(PlayerProfiles.Root, "sandbox-default", title, "saves");
        if (!StoryCheckpoints(unpacked).Any()) UnpackSandboxDefault(title, unpacked);
        return StoryCheckpoints(unpacked).Any() ? unpacked : null;
    }

    private static void UnpackSandboxDefault(string title, string saves)
    {
        var assembly = typeof(Backend).Assembly;
        // Resource names keep the folders with `\` from the build: sandbox-default/<title>\saves\...
        string prefix = $"sandbox-default/{title}\\saves\\";
        string[] names = assembly.GetManifestResourceNames()
            .Where(name => name.StartsWith(prefix, StringComparison.OrdinalIgnoreCase)).ToArray();
        if (names.Length == 0) return;
        string parent = Path.GetDirectoryName(saves)!;
        Directory.CreateDirectory(parent);
        string pending = Path.Combine(parent, $".saves-{Guid.NewGuid():N}");
        try
        {
            foreach (string name in names)
            {
                string relative = name[prefix.Length..].Replace('/', '\\');
                if (relative.Split('\\').Any(part => part is "" or "." or ".."))
                    throw new InvalidDataException("A built-in Sandbox save has an invalid path.");
                string target = Path.Combine(pending, relative);
                Directory.CreateDirectory(Path.GetDirectoryName(target)!);
                using Stream source = assembly.GetManifestResourceStream(name)!;
                using FileStream file = File.Create(target);
                source.CopyTo(file);
            }
            if (Directory.Exists(saves)) Directory.Delete(saves, recursive: true);
            Directory.Move(pending, saves);
        }
        finally
        {
            RemoveTemporaryGameSession(pending);
        }
    }

    /// VI-MP and ReVIvedMP keep their saves in their own data folders. The first time one of
    /// them opens with no checkpoint there, it gets the default Sandbox save too (the owner's
    /// decision of 16 Dec 2026). Saves already there are never touched.
    private void SeedMultiplayerDefaultSave(string dataRoot, string game)
    {
        try
        {
            string title = SaveTitleDirectory(game);
            string saves = Path.Combine(dataRoot, title, "saves");
            if (StoryCheckpoints(saves).Any()) return;
            if (SoloSandboxDefault(repo, title) is not { } preset ||
                StoryCheckpoints(preset).OrderByDescending(save => save.SavedAt).FirstOrDefault()?.Directory is not { } checkpoint)
                return;
            Directory.CreateDirectory(Path.GetDirectoryName(saves)!);
            string pending = Path.Combine(Path.GetDirectoryName(saves)!, $".saves-{Guid.NewGuid():N}");
            try
            {
                CopyVodkaDirectory(checkpoint, Path.Combine(pending, Path.GetRelativePath(preset, checkpoint)));
                CopyKeroseneProfileSettings(title, PlayerProfiles.Data, pending);
                SeedKeroseneAutosaveAt(pending);
                string story = Path.Combine(PlayerProfiles.Data, title, "saves");
                if (Directory.Exists(story)) ReplacePlayerProfiles(story, pending);
                // Other files of the folder (profile, play time) may exist already; only the saves move in.
                MergeSeededSaves(pending, saves);
            }
            finally
            {
                RemoveTemporaryGameSession(pending);
            }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or InvalidDataException or System.Xml.XmlException)
        {
            Trace.TraceWarning("Could not give the multiplayer folder the default save: {0}", e.Message);
        }
    }

    private static void MergeSeededSaves(string pending, string saves)
    {
        if (!Directory.Exists(saves)) { Directory.Move(pending, saves); return; }
        foreach (string file in Directory.EnumerateFiles(pending, "*", SearchOption.AllDirectories))
        {
            string target = Path.Combine(saves, Path.GetRelativePath(pending, file));
            if (File.Exists(target)) continue;
            Directory.CreateDirectory(Path.GetDirectoryName(target)!);
            File.Copy(file, target);
        }
    }

    /// The Sandbox saves exist, or the default or chapter one save that starts them does.
    private static bool SoloSandboxReady(string game, string? checkout)
    {
        try
        {
            string title = SaveTitleDirectory(game);
            return Directory.Exists(SoloSandboxSaves(title)) || SoloSandboxDefault(checkout, title) is not null ||
                FindKeroseneSeed(title, PlayerProfiles.Data).Slot is not null;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.Xml.XmlException or InvalidDataException)
        {
            Trace.TraceWarning("Could not check the Sandbox saves: {0}", e.Message);
            return false;
        }
    }

    /// Points the run at the Sandbox saves, making them from the default
    /// Sandbox save (or the chapter one save) the first time.
    private static void PrepareSoloSandbox(ProcessStartInfo start, string game, string storyData, string? checkout)
    {
        string title = SaveTitleDirectory(game);
        string saves = SoloSandboxSaves(title);
        if (!Directory.Exists(saves))
        {
            var (checkpoint, source) = SoloSandboxDefault(checkout, title) is { } preset
                ? ((string?)StoryCheckpoints(preset).OrderByDescending(save => save.SavedAt).First().Directory, preset)
                : FindKeroseneSeed(title, storyData);
            if (checkpoint is null)
                throw new IOException("Sandbox needs the chapter one save in " + ChapterOneTemplate(title) + ".");
            string parent = Path.GetDirectoryName(saves)!;
            Directory.CreateDirectory(parent);
            string pending = Path.Combine(parent, $".saves-{Guid.NewGuid():N}");
            try
            {
                CopyVodkaDirectory(checkpoint, Path.Combine(pending, Path.GetRelativePath(source, checkpoint)));
                CopyKeroseneProfileSettings(title, storyData, pending);
                SeedKeroseneAutosaveAt(pending);
                Directory.Move(pending, saves);
            }
            finally
            {
                RemoveTemporaryGameSession(pending);
            }
        }
        SyncSoloSandboxProfile(title, storyData);
        start.Environment["OMEGA_COOP_SAVE_DIR"] = saves;
        start.Environment["OMEGA_MODE_PLAYTIME_DIR"] = Path.GetDirectoryName(saves)!;
    }

    /// Story and Sandbox share one player: the game's settings (SettingsProfileSettings, the
    /// newer one wins both ways) and the profile with the accepted terms (Player, always the
    /// story's), so neither mode asks again. Only the game saves stay apart.
    private static void SyncSoloSandboxProfile(string title, string storyData)
    {
        string story = Path.Combine(storyData, title, "saves");
        string sandbox = SoloSandboxSaves(title);
        if (!Directory.Exists(story) || !Directory.Exists(sandbox)) return;
        try
        {
            CopyNewerSettingsProfiles(story, sandbox);
            CopyNewerSettingsProfiles(sandbox, story);
            ReplacePlayerProfiles(story, sandbox);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            Trace.TraceWarning("Could not share the game settings between Story and Sandbox: {0}", e.Message);
        }
    }

    private static void CopyNewerSettingsProfiles(string source, string destination)
    {
        var options = new EnumerationOptions { RecurseSubdirectories = true, AttributesToSkip = FileAttributes.ReparsePoint };
        foreach (string profile in Directory.EnumerateDirectories(source, "SettingsProfileSettings~*", options).ToArray())
        {
            string target = Path.Combine(destination, Path.GetRelativePath(source, profile));
            if (Directory.Exists(target) && KeroseneProfileSettingsWrite(target) >= KeroseneProfileSettingsWrite(profile)) continue;
            ReplaceKeroseneProfileContainer(destination, target, pending => CopyVodkaDirectory(profile, pending));
        }
    }

    private static void ReplacePlayerProfiles(string story, string sandbox)
    {
        var options = new EnumerationOptions { RecurseSubdirectories = true, AttributesToSkip = FileAttributes.ReparsePoint };
        foreach (string container in Directory.EnumerateDirectories(story, VodkaSaveContainerFolder("Player"), options).ToArray())
        {
            if (LatestKerosenePlayerVersion(container) is not { } latest) continue;
            string target = Path.Combine(sandbox, Path.GetRelativePath(story, container));
            string version = Path.Combine(target, Path.GetFileName(latest.Directory));
            if (LatestKerosenePlayerVersion(target) is { } current && current.Directory == version &&
                File.ReadAllBytes(Path.Combine(version, "0")).AsSpan().SequenceEqual(File.ReadAllBytes(Path.Combine(latest.Directory, "0"))))
                continue;
            ReplaceKeroseneProfileContainer(sandbox, target, pending =>
                CopyVodkaDirectory(latest.Directory, Path.Combine(pending, Path.GetFileName(latest.Directory))));
        }
    }
}
