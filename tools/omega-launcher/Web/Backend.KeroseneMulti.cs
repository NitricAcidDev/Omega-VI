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

    private static string KeroseneSessionMods => Path.Combine(OmegaPaths.Root, "kerosene-mp-mods");
    private static string KeroseneSessionSaves => Path.Combine(OmegaPaths.Root, "kerosene-mp-saves");

    // Only the dedicated session sees the multiplayer binary. Managed copies
    // stay available for updates and keep their disabled names for story play.
    private static void PrepareKeroseneSessionMods()
    {
        Directory.CreateDirectory(KeroseneSessionMods);
        foreach (string name in new[] { "ViceHook.dll", "Kerosene.asi", "Multi.asi" })
        {
            string source = Path.Combine(KeroseneMods, name);
            if (!File.Exists(source)) source += OffSuffix;
            string target = Path.Combine(KeroseneSessionMods, name);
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
            string target = Path.Combine(KeroseneSessionMods, name);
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
    }

    private static string ChapterOneTemplate(string title) =>
        Path.Combine(OmegaPaths.Root, "kerosene-mp-chapter1", title, "saves");

    private static (string? Slot, string Root) FindKeroseneSeed(string title, string storyRoot)
    {
        string template = ChapterOneTemplate(title);
        if (FindChapterOneSlot(template, confirmedTemplate: true) is { } confirmed)
            return (confirmed, template);
        string story = Path.Combine(storyRoot, title, "saves");
        return (FindChapterOneSlot(story), story);
    }

    private bool CanStartKeroseneSession(string game)
    {
        string title = SaveTitleDirectory(game);
        return Directory.Exists(Path.Combine(KeroseneSessionSaves, title)) ||
            FindKeroseneSeed(title, Path.Combine(OmegaPaths.Root, "data")).Slot is not null;
    }

    private string KeroseneSessionStatus()
    {
        if (GamePath() is not { } game) return "Choose the game folder first.";
        try
        {
            return CanStartKeroseneSession(game)
                ? "Choose Kerosene MP on the start screen to open its separate save."
                : "Kerosene MP needs a save from just after Lucia leaves prison. Place it in " +
                    ChapterOneTemplate(SaveTitleDirectory(game)) + ".";
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.Xml.XmlException)
        {
            return "Could not check the Kerosene MP save. " + e.Message;
        }
    }

    private static void SeedKeroseneChapterOne(string game, string storyRoot)
    {
        string title = SaveTitleDirectory(game);
        string target = Path.Combine(KeroseneSessionSaves, title);
        if (Directory.Exists(target)) return;

        var (source, sourceRoot) = FindKeroseneSeed(title, storyRoot);
        if (source is null)
            throw new IOException("A save from just after Lucia leaves prison is required. Put that save profile in " +
                ChapterOneTemplate(title) + ".");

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

    private static string? FindChapterOneSlot(string saves, bool confirmedTemplate = false)
    {
        if (!Directory.Exists(saves)) return null;
        string? found = null;
        long newest = 0;
        var options = new EnumerationOptions { RecurseSubdirectories = true, AttributesToSkip = FileAttributes.ReparsePoint };
        foreach (string slot in Directory.EnumerateDirectories(saves, "SARC*~*", options))
        {
            string? version = Directory.EnumerateDirectories(slot, "v*")
                .Select(path => (path, version: long.TryParse(Path.GetFileName(path)[1..], out long n) ? n : -1))
                .Where(v => v.version >= 0 && File.Exists(Path.Combine(v.path, "manifest")))
                .OrderByDescending(v => v.version).Select(v => v.path).FirstOrDefault();
            if (version is null) continue;
            var (savedAt, label) = ReadSaveHeader(Path.Combine(version, "1"));
            if (savedAt > newest && (confirmedTemplate || (label is not null &&
                Regex.IsMatch(label, @"\b(?:after Lucia leaves prison|Lucia released from prison)\b",
                    RegexOptions.IgnoreCase | RegexOptions.CultureInvariant))))
            {
                newest = savedAt;
                found = version;
            }
        }
        return found;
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
        return new
        {
            pending = keroseneMultiPending,
            installed,
            on = settings.KeroseneMultiOn,
            version = installed ? KeroseneMultiVersion : null,
            canInstall = repo is not null && kerosene && !keroseneMultiPending && !kerosenePending && !launchPending,
            canChange = repo is not null && !keroseneMultiPending && !kerosenePending && !launchPending,
            text = keroseneMultiPending ? (installed ? "Removing Kerosene Multiplayer…" : "Downloading and installing Kerosene Multiplayer…")
                : keroseneMultiMessage ?? ModSwitchText(installed, settings.KeroseneMultiOn, "Kerosene Multiplayer")
                    ?? (PreviewMode && KeroseneSessionAvailable
                        ? KeroseneSessionStatus()
                        : installed
                    && kerosene && !settings.KeroseneOn ? "Inactive while Kerosene is switched off: it is an addon of Kerosene's menu."
                    : installed
                    ? (kerosene
                        ? "Installed, off. To play online: Kerosene (F5) > Addons > Kerosene Multi > Multiplayer > On. Switch it off or remove it to start without it."
                        : "Installed but inactive: it needs Kerosene, which is not installed.")
                    : kerosene ? "Not installed: the game starts without it, at no cost."
                    : "Install Kerosene first: this is an addon of its menu."),
        };
    }

    private async Task ChangeKeroseneMultiAsync(bool remove)
    {
        if (repo is null || keroseneMultiPending || kerosenePending || launchPending) return;
        if (RunnerIsRunning())
        {
            keroseneMultiMessage = "Close the game before changing Kerosene Multiplayer.";
            PushState();
            return;
        }
        // The installer sees every mod file under its own name; the switches apply again after it.
        if (!TryRestoreModFiles(out var prepared))
        {
            keroseneMultiMessage = prepared;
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
