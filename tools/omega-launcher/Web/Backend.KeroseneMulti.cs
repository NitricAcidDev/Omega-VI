using System.Diagnostics;
using System.Text.RegularExpressions;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// Kerosene Multiplayer on the Mods page: someone else's online co-op addon for the Kerosene menu
/// (Satanas1275/Kerosene-multiplayer, CC BY-NC-SA 4.0), put into the runner's mods folder or
/// taken out of it by scripts\Install-KeroseneMulti.ps1. ViceHook (Kerosene) loads it, so without
/// Kerosene or once removed nothing of it loads. It installs switched off and only goes online
/// (the author's ROCKNITE relays) when turned on in Kerosene's Addons page.
internal sealed partial class Backend
{
    private bool keroseneMultiPending;
    private string? keroseneMultiMessage;

    private bool KeroseneSessionAvailable =>
        settings.KeroseneMultiOn && KeroseneMultiInstalled && KeroseneInstalled;

    private static string KeroseneSessionMods => Path.Combine(PlayerProfiles.Root, "kerosene-mp-mods");
    private static string KeroseneSessionSaves => Path.Combine(PlayerProfiles.Root, "kerosene-mp-saves");
    private static string KeroseneGuestData => Path.Combine(PlayerProfiles.Root, "kerosene-mp-guests");

    // Only the dedicated session sees the multiplayer binary. Managed copies
    // stay available for updates and keep their disabled names for story play.
    private static void PrepareKeroseneSessionMods(string destination, string? lobbyCode)
    {
        Directory.CreateDirectory(destination);
        foreach (string name in new[] { "ViceHook.dll", "Kerosene.asi", "Multi.asi" })
        {
            string source = Path.Combine(KeroseneMods, name);
            if (!File.Exists(source)) source += OffSuffix;
            string target = Path.Combine(destination, name);
            string pending = target + "." + Guid.NewGuid().ToString("N") + ".part";
            try
            {
                File.Copy(source, pending);
                File.Move(pending, target, overwrite: true);
            }
            finally { File.Delete(pending); }
        }
        foreach (string name in new[] { "Kerosene", "Multi" })
        {
            string source = Path.Combine(KeroseneMods, name);
            string target = Path.Combine(destination, name);
            if (Directory.Exists(source) && !Directory.Exists(target))
            {
                string pending = target + "." + Guid.NewGuid().ToString("N") + ".part";
                try
                {
                    CopyVodkaDirectory(source, pending);
                    Directory.Move(pending, target);
                }
                finally
                {
                    if (Directory.Exists(pending)) Directory.Delete(pending, recursive: true);
                }
            }
        }

        // Use the latest menu preferences from story or an existing co-op install.
        string targetMenu = KeroseneMenuSettings(destination);
        string sharedMenu = KeroseneMenuSettings(KeroseneMods);
        string coOpMenu = KeroseneMenuSettings(KeroseneSessionMods);
        string newest = File.Exists(coOpMenu) &&
            (!File.Exists(sharedMenu) || File.GetLastWriteTimeUtc(coOpMenu) > File.GetLastWriteTimeUtc(sharedMenu))
            ? coOpMenu : sharedMenu;
        CopyNewerKeroseneMenuSettings(newest, targetMenu);

        // The installer leaves shared settings off. Enable the addon only
        // in the profile opened by the explicit multiplayer action.
        string settingsPath = Path.Combine(destination, "Multi", "settings.ini");
        if (!File.Exists(settingsPath)) throw new IOException("Reinstall Kerosene Multiplayer to restore its settings.");
        string previous = File.ReadAllText(settingsPath);
        string updated = Regex.Replace(previous, @"(?im)^[ \t]*(?:enabled|on)[ \t]*=[^\r\n]*", "enabled=1");
        if (updated == previous && !Regex.IsMatch(previous, @"(?im)^[ \t]*enabled[ \t]*=1[ \t]*\r?$"))
            updated = "enabled=1\r\n" + updated;
        if (lobbyCode is not null)
        {
            updated = Regex.Replace(updated, @"(?im)^[ \t]*lobby_(?:code|public|room|node)[ \t]*=[^\r\n]*(?:\r?\n|$)", "");
            updated = updated.TrimEnd() + $"\r\nlobby_code={lobbyCode}\r\nlobby_public=0\r\nlobby_room=\r\nlobby_node=\r\n";
        }
        if (previous == updated) return;
        string staged = settingsPath + "." + Guid.NewGuid().ToString("N") + ".part";
        try
        {
            File.WriteAllText(staged, updated);
            File.Move(staged, settingsPath, overwrite: true);
        }
        finally { File.Delete(staged); }
    }

    private static string KeroseneMenuSettings(string mods) => Path.Combine(mods, "Kerosene", "settings.ini");

    private static void CopyNewerKeroseneMenuSettings(string source, string target)
    {
        if (string.Equals(source, target, StringComparison.OrdinalIgnoreCase) || !File.Exists(source) ||
            (File.Exists(target) && File.GetLastWriteTimeUtc(target) >= File.GetLastWriteTimeUtc(source)))
            return;
        Directory.CreateDirectory(Path.GetDirectoryName(target)!);
        string staged = target + "." + Guid.NewGuid().ToString("N") + ".part";
        try
        {
            File.Copy(source, staged);
            File.Move(staged, target, overwrite: true);
        }
        finally { File.Delete(staged); }
    }

    private static bool TryReadKeroseneLobbyAction(string? request, out bool sandbox, out string? code)
    {
        sandbox = request?.StartsWith("sandbox-", StringComparison.Ordinal) == true;
        code = null;
        string mode = sandbox ? "sandbox" : "kerosene";
        if (request == mode + "-host")
        {
            code = "";
            return true;
        }
        string prefix = mode + "-join ";
        if (request is null || !request.StartsWith(prefix, StringComparison.Ordinal) ||
            request.Length != prefix.Length + 6)
            return false;
        foreach (char c in request.AsSpan(prefix.Length))
            if (!char.IsAsciiDigit(c) && !char.IsAsciiLetterUpper(c)) return false;
        code = request[prefix.Length..];
        return true;
    }

    private static string ChapterOneTemplate(string title) =>
        Path.Combine(PlayerProfiles.Root, "kerosene-mp-chapter1", title, "saves");

    private static (string? Slot, string Root) FindKeroseneSeed(string title, string storyRoot)
    {
        string template = ChapterOneTemplate(title);
        if (FindChapterOneSlot(template, confirmedTemplate: true) is { } confirmed)
            return (confirmed, template);
        string story = Path.Combine(storyRoot, title, "saves");
        return (FindBuildingALife(story) ?? FindChapterOneSlot(story), story);
    }

    private static string? FindBuildingALife(string saves) =>
        StoryCheckpoints(saves).Where(save =>
            string.Equals(save.Label, "Building a Life", StringComparison.OrdinalIgnoreCase))
            .OrderByDescending(save => save.SavedAt).FirstOrDefault()?.Directory;

    private bool CanStartKeroseneSession(string game, string? selectedSave = null)
    {
        string title = SaveTitleDirectory(game);
        return Directory.Exists(Path.Combine(KeroseneSessionSaves, title)) ||
            FindKeroseneSeed(title, PlayerProfiles.Data).Slot is not null ||
            (!string.IsNullOrEmpty(selectedSave) &&
                StoryCheckpoints(Path.Combine(PlayerProfiles.Data, title, "saves")).Any(save => save.Id == selectedSave));
    }

    private sealed record CoOpCheckpoint(string Id, string Label, long SavedAt, string Directory);
    private sealed record CoOpSession(bool Ready, bool CanStart, object[] Choices, string Status);

    private CoOpSession? KeroseneSessionState()
    {
        if (!PreviewMode || !KeroseneSessionAvailable || GamePath() is not { } game) return null;
        try
        {
            string title = SaveTitleDirectory(game);
            bool ready = CanStartKeroseneSession(game);
            string story = Path.Combine(PlayerProfiles.Data, title, "saves");
            object[] choices = ready ? [] : StoryCheckpoints(story).OrderByDescending(save => save.SavedAt)
                .Select(save => new { id = save.Id, label = save.Label }).ToArray();
            string status = ready ? "Open Co-op in the runner to host or join a lobby using your co-op checkpoint."
                : choices.Length != 0 ? "Choose the story save from just after Lucia leaves prison. Omega copies it into a separate co-op profile."
                : "Add a save from just after Lucia leaves prison to " + ChapterOneTemplate(title) + ".";
            return new(ready, LaunchIdle && !RunnerIsRunning() && !updatingMods, choices, status);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.Xml.XmlException)
        {
            return new(false, false, [], "Could not check the Kerosene MP save. " + e.Message);
        }
    }

    private static string PrepareKeroseneGuest(ProcessStartInfo start, string title, string storyData, string? selectedSave)
    {
        var (checkpoint, source) = FindKeroseneSeed(title, storyData);
        if (checkpoint is null && !string.IsNullOrEmpty(selectedSave))
        {
            source = Path.Combine(storyData, title, "saves");
            checkpoint = StoryCheckpoints(source).FirstOrDefault(save => save.Id == selectedSave)?.Directory;
        }
        if (checkpoint is null)
        {
            source = Path.Combine(KeroseneSessionSaves, title, "saves");
            checkpoint = StoryCheckpoints(source).OrderByDescending(save => save.SavedAt).FirstOrDefault()?.Directory;
        }
        if (checkpoint is null)
            throw new IOException("Choose a post-prison story save under Mods → Kerosene Multiplayer.");

        // The title folder keeps the guest play-time meter. Only the saves are temporary.
        string saves = Path.Combine(KeroseneGuestData, title, Guid.NewGuid().ToString("N"));
        try
        {
            CopyVodkaDirectory(checkpoint, Path.Combine(saves, Path.GetRelativePath(source, checkpoint)));
            CopyKeroseneProfileSettings(title, storyData, saves);
            SeedKeroseneAutosaveAt(saves);
            start.Environment["LARP_DATA_DIR"] = KeroseneGuestData;
            start.Environment["OMEGA_COOP_SAVE_DIR"] = saves;
            return saves;
        }
        catch
        {
            RemoveTemporaryGameSession(saves);
            throw;
        }
    }

    private static void SeedKeroseneChapterOne(string game, string storyRoot, string? selectedSave)
    {
        string title = SaveTitleDirectory(game);
        string target = Path.Combine(KeroseneSessionSaves, title);
        if (Directory.Exists(target)) return;

        var (source, sourceRoot) = FindKeroseneSeed(title, storyRoot);
        if (source is null && !string.IsNullOrEmpty(selectedSave))
        {
            sourceRoot = Path.Combine(storyRoot, title, "saves");
            source = StoryCheckpoints(sourceRoot).FirstOrDefault(save => save.Id == selectedSave)?.Directory;
        }
        if (source is null)
            throw new IOException("Choose a post-prison story save under Mods → Kerosene Multiplayer.");

        Directory.CreateDirectory(KeroseneSessionSaves);
        string pending = Path.Combine(KeroseneSessionSaves, $".chapter1-{Guid.NewGuid():N}");
        string destination = Path.Combine(pending, "saves", Path.GetRelativePath(sourceRoot, source));
        try
        {
            CopyVodkaDirectory(source, destination);
            Directory.Move(pending, target);
        }
        finally
        {
            if (Directory.Exists(pending)) Directory.Delete(pending, recursive: true);
        }
    }

    private static void CopyKeroseneProfileSettings(string title, string storyRoot, string? destinationSaves = null)
    {
        string storySaves = Path.Combine(storyRoot, title, "saves");
        string coopSaves = destinationSaves ?? Path.Combine(KeroseneSessionSaves, title, "saves");
        var containers = StoryCheckpoints(coopSaves)
            .Select(save => Path.GetDirectoryName(Path.GetDirectoryName(save.Directory)!)!)
            .Distinct(StringComparer.OrdinalIgnoreCase);
        foreach (string container in containers)
        {
            string source = Path.Combine(storySaves, Path.GetRelativePath(coopSaves, container));
            if (!Directory.Exists(source)) continue;
            foreach (string profile in Directory.EnumerateDirectories(source, "SettingsProfileSettings~*"))
            {
                string destination = Path.Combine(container, Path.GetFileName(profile));
                if (Directory.Exists(destination) && KeroseneProfileSettingsWrite(destination) >= KeroseneProfileSettingsWrite(profile)) continue;
                string pending = Path.Combine(coopSaves, $".profile-{Guid.NewGuid():N}");
                string backup = pending + ".previous";
                try
                {
                    CopyVodkaDirectory(profile, pending);
                    if (Directory.Exists(destination)) Directory.Move(destination, backup);
                    try { Directory.Move(pending, destination); }
                    catch
                    {
                        if (Directory.Exists(backup)) Directory.Move(backup, destination);
                        throw;
                    }
                    RemoveTemporaryGameSession(backup);
                }
                finally { RemoveTemporaryGameSession(pending); }
            }
        }
    }

    private static DateTime KeroseneProfileSettingsWrite(string profile) =>
        Directory.EnumerateFiles(profile, "*", new EnumerationOptions
        {
            RecurseSubdirectories = true,
            AttributesToSkip = FileAttributes.ReparsePoint,
        }).Select(File.GetLastWriteTimeUtc).DefaultIfEmpty(DateTime.MinValue).Max();

    private static void SeedKeroseneAutosave(string title) =>
        SeedKeroseneAutosaveAt(Path.Combine(KeroseneSessionSaves, title, "saves"));

    private static void SeedKeroseneAutosaveAt(string saves)
    {
        var checkpoints = StoryCheckpoints(saves).Take(2).ToArray();
        if (checkpoints.Length != 1) return;
        string source = checkpoints[0].Directory;
        string original = Path.GetFileName(Path.GetDirectoryName(source)!).Split('~', 2)[0];
        const string autosave = "SARC0015";
        if (original == autosave) return;

        ulong hash = 0xcbf29ce484222325UL;
        foreach (char b in autosave) hash = unchecked((hash ^ b) * 0x100000001b3UL);
        string account = Path.GetDirectoryName(Path.GetDirectoryName(source)!)!;
        string target = Path.Combine(account, $"{autosave}~{hash:x16}");
        if (Directory.Exists(target)) return;
        string pending = Path.Combine(saves, $".autosave-{Guid.NewGuid():N}");
        string version = Path.Combine(pending, "v1");
        try
        {
            CopyVodkaDirectory(source, version);
            string manifestPath = Path.Combine(version, "manifest");
            byte[] manifest = File.ReadAllBytes(manifestPath);
            if (manifest.Length < 4 + autosave.Length ||
                System.Buffers.Binary.BinaryPrimitives.ReadInt32LittleEndian(manifest) != autosave.Length ||
                !manifest.AsSpan(4, autosave.Length).SequenceEqual(System.Text.Encoding.ASCII.GetBytes(original)))
                throw new InvalidDataException("Could not read the Kerosene MP checkpoint manifest.");
            System.Text.Encoding.ASCII.GetBytes(autosave, manifest.AsSpan(4, autosave.Length));
            File.WriteAllBytes(manifestPath, manifest);
            Directory.Move(pending, target);
        }
        finally
        {
            if (Directory.Exists(pending)) Directory.Delete(pending, recursive: true);
        }
    }

    private static string? FindChapterOneSlot(string saves, bool confirmedTemplate = false) =>
        StoryCheckpoints(saves).Where(save => confirmedTemplate ||
            Regex.IsMatch(save.Label, @"\b(?:after Lucia leaves prison|Lucia released from prison)\b",
                RegexOptions.IgnoreCase | RegexOptions.CultureInvariant))
            .OrderByDescending(save => save.SavedAt).FirstOrDefault()?.Directory;

    private static IEnumerable<CoOpCheckpoint> StoryCheckpoints(string saves)
    {
        if (!Directory.Exists(saves)) yield break;
        var options = new EnumerationOptions { RecurseSubdirectories = true, AttributesToSkip = FileAttributes.ReparsePoint };
        foreach (string slot in Directory.EnumerateDirectories(saves, "SARC*~*", options))
        {
            string? version = Directory.EnumerateDirectories(slot, "v*")
                .Select(path => (path, number: long.TryParse(Path.GetFileName(path)[1..], out long n) ? n : -1))
                .Where(v => v.number >= 0 && (File.GetAttributes(v.path) & FileAttributes.ReparsePoint) == 0 &&
                    File.Exists(Path.Combine(v.path, "manifest")))
                .OrderByDescending(v => v.number).Select(v => v.path).FirstOrDefault();
            if (version is null) continue;
            var (savedAt, label) = ReadSaveHeader(Path.Combine(version, "1"));
            if (savedAt > 0)
                yield return new(Path.GetRelativePath(saves, version), label ?? Path.GetFileName(slot), savedAt, version);
        }
    }

    private static bool KeroseneMultiInstalled => ModFilePresent(Path.Combine(KeroseneMods, "Multi.asi"));

    private static string? KeroseneMultiVersion
    {
        get
        {
            try { return File.ReadAllText(Path.Combine(KeroseneMods, "omega-kerosene-multi.txt")).Trim(); }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return null; }
        }
    }

    private object KeroseneMultiState()
    {
        bool installed = KeroseneMultiInstalled, kerosene = KeroseneInstalled;
        CoOpSession? session = KeroseneSessionState();
        return new
        {
            pending = keroseneMultiPending,
            installed,
            on = settings.KeroseneMultiOn,
            version = installed ? KeroseneMultiVersion : null,
            session,
            canInstall = repo is not null && kerosene && !keroseneMultiPending && !kerosenePending && !launchPending,
            canChange = repo is not null && !keroseneMultiPending && !kerosenePending && !launchPending,
            text = keroseneMultiPending ? (installed ? "Removing Kerosene Multiplayer…" : "Downloading and installing Kerosene Multiplayer…")
                : keroseneMultiMessage ?? ModSwitchText(installed, settings.KeroseneMultiOn, "Kerosene Multiplayer")
                    ?? session?.Status
                    ?? (installed
                    && kerosene && !settings.KeroseneOn ? "Inactive while Kerosene is switched off: it is an addon of Kerosene's menu."
                    : installed
                    ? (kerosene
                        ? "Installed, off. To play online: Kerosene (F5) > Addons > Kerosene Multi > Multiplayer > On. Switch it off or remove it to start without it."
                        : "Installed but inactive: it needs Kerosene, which is not installed.")
                    : kerosene ? "Not installed: the game starts without it, at no cost."
                    : "Install Kerosene first: this is an addon of its menu."),
        };
    }

    private async Task ChangeKeroseneMultiAsync(bool remove, string? releaseVersion = null)
    {
        if (repo is null || keroseneMultiPending || kerosenePending || launchPending) return;
        if (RunnerIsRunning())
        {
            keroseneMultiMessage = "Close the game before changing Kerosene Multiplayer.";
            PushState();
            return;
        }
        keroseneMultiPending = true;
        keroseneMultiMessage = null;
        PushState();
        string log = Path.Combine(StateDir, "kerosene-multi.log");
        try
        {
            Directory.CreateDirectory(StateDir);
            var start = new ProcessStartInfo("powershell.exe")
            {
                WorkingDirectory = repo, UseShellExecute = false, CreateNoWindow = true,
                RedirectStandardOutput = true, RedirectStandardError = true,
            };
            foreach (var argument in new[] { "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned",
                "-File", Path.Combine(repo, "scripts", "Install-KeroseneMulti.ps1"), "-RequireClosed" })
                start.ArgumentList.Add(argument);
            if (PreviewMode) start.ArgumentList.Add("-VodkaPreview");
            if (remove) start.ArgumentList.Add("-Remove");
            else
            {
                releaseVersion ??= modUpdates?.FirstOrDefault(update => update.Id == "keroseneMulti")?.Target
                    ?? KeroseneMultiVersion;
                if (releaseVersion is not null && Regex.IsMatch(releaseVersion, @"^1\.[0-9]+\.[0-9]+$"))
                {
                    start.ArgumentList.Add("-ReleaseVersion");
                    start.ArgumentList.Add(releaseVersion);
                }
            }
            using var installer = Process.Start(start) ?? throw new IOException("Could not start the installer.");
            var output = installer.StandardOutput.ReadToEndAsync();
            var errors = installer.StandardError.ReadToEndAsync();
            await Task.WhenAll(output, errors, installer.WaitForExitAsync());
            File.WriteAllText(log, output.Result + Environment.NewLine + errors.Result);
            keroseneMultiMessage = installer.ExitCode == 0
                ? (remove ? "Kerosene Multiplayer removed. The game starts without it."
                    : "Kerosene Multiplayer installed, off. Turn it on in Kerosene (F5) > Addons > Kerosene Multi.")
                : (remove ? "Could not remove Kerosene Multiplayer." : "Kerosene Multiplayer install failed.") + " See kerosene-multi.log in Open logs.";
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            keroseneMultiMessage = "Could not change Kerosene Multiplayer. " + error.Message;
        }
        finally
        {
            TryApplyModSwitches();
            keroseneMultiPending = false;
            PushState();
        }
    }
}
