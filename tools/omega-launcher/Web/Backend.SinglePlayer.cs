using System.Diagnostics;

namespace OmegaLauncher.Web;

// Single Player's Sandbox: the start menu's Single Player page (runner patch 082) offers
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

    /// VI-MP and ReVIvedMP keep their saves in their own data folders. Once per folder (a marker
    /// file beside the title's saves), the default Sandbox save is added there as its own manual
    /// slot (SARC0004, "Building a Life"), so it shows in the game's Load menu next to the
    /// autosave the mode already made. Saves already there are never touched, and an existing
    /// SARC0004 slot is left alone (the owner's decisions of 16 Dec 2026).
    private void SeedMultiplayerDefaultSave(string dataRoot, string game)
    {
        try
        {
            string title = SaveTitleDirectory(game);
            string saves = Path.Combine(dataRoot, title, "saves");
            string marker = Path.Combine(dataRoot, title, "omega-default-save.txt");
            if (File.Exists(marker)) return;
            if (SoloSandboxDefault(repo, title) is not { } preset ||
                StoryCheckpoints(preset).OrderByDescending(save => save.SavedAt).FirstOrDefault()?.Directory is not { } checkpoint)
                return;
            const string slot = "SARC0004";
            string account = Path.Combine(saves, Path.GetRelativePath(preset, Path.GetDirectoryName(Path.GetDirectoryName(checkpoint)!)!));
            string target = Path.Combine(account, PreviewSaveContainerFolder(slot));
            Directory.CreateDirectory(account);
            if (!Directory.Exists(target))
            {
                string original = Path.GetFileName(Path.GetDirectoryName(checkpoint)!).Split('~', 2)[0];
                string pending = Path.Combine(saves, $".default-{Guid.NewGuid():N}");
                try
                {
                    string version = Path.Combine(pending, "v1");
                    CopyPreviewDirectory(checkpoint, version);
                    string manifestPath = Path.Combine(version, "manifest");
                    byte[] manifest = File.ReadAllBytes(manifestPath);
                    if (manifest.Length < 4 + slot.Length || original.Length != slot.Length ||
                        System.Buffers.Binary.BinaryPrimitives.ReadInt32LittleEndian(manifest) != slot.Length ||
                        !manifest.AsSpan(4, slot.Length).SequenceEqual(System.Text.Encoding.ASCII.GetBytes(original)))
                        throw new InvalidDataException("Could not read the default save manifest.");
                    System.Text.Encoding.ASCII.GetBytes(slot, manifest.AsSpan(4, slot.Length));
                    File.WriteAllBytes(manifestPath, manifest);
                    Directory.Move(pending, target);
                }
                finally
                {
                    RemoveTemporaryGameSession(pending);
                }
            }
            File.WriteAllText(marker, "1\r\n");
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or InvalidDataException or System.Xml.XmlException)
        {
            Trace.TraceWarning("Could not give the multiplayer folder the default save: {0}", e.Message);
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
        SeedSoloSandbox(title, saves, storyData, checkout);
        SyncSoloSandboxProfile(title, storyData);
        start.Environment["OMEGA_COOP_SAVE_DIR"] = saves;
        start.Environment["OMEGA_MODE_PLAYTIME_DIR"] = Path.GetDirectoryName(saves)!;
    }

    private static void SeedSoloSandbox(string title, string saves, string storyData, string? checkout)
    {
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
                CopyPreviewDirectory(checkpoint, Path.Combine(pending, Path.GetRelativePath(source, checkpoint)));
                CopyKeroseneProfileSettings(title, storyData, pending);
                SeedKeroseneAutosaveAt(pending);
                Directory.Move(pending, saves);
            }
            finally
            {
                RemoveTemporaryGameSession(pending);
            }
        }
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
            ReplaceKeroseneProfileContainer(destination, target, pending => CopyPreviewDirectory(profile, pending));
        }
    }

    private static void ReplacePlayerProfiles(string story, string sandbox)
    {
        var options = new EnumerationOptions { RecurseSubdirectories = true, AttributesToSkip = FileAttributes.ReparsePoint };
        foreach (string container in Directory.EnumerateDirectories(story, PreviewSaveContainerFolder("Player"), options).ToArray())
        {
            if (LatestKerosenePlayerVersion(container) is not { } latest) continue;
            string target = Path.Combine(sandbox, Path.GetRelativePath(story, container));
            string version = Path.Combine(target, Path.GetFileName(latest.Directory));
            if (LatestKerosenePlayerVersion(target) is { } current && current.Directory == version &&
                File.ReadAllBytes(Path.Combine(version, "0")).AsSpan().SequenceEqual(File.ReadAllBytes(Path.Combine(latest.Directory, "0"))))
                continue;
            ReplaceKeroseneProfileContainer(sandbox, target, pending =>
                CopyPreviewDirectory(latest.Directory, Path.Combine(pending, Path.GetFileName(latest.Directory))));
        }
    }
}
