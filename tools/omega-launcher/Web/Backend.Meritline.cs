using System.Diagnostics;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// Meritline on the Mods page: someone else's achievement pop-ups and list (iamdopamine/Meritline,
/// MIT code licence), built from its pinned source with darner's image name added and put into the
/// runner's mods folder, or taken out of it, by scripts\Install-Meritline.ps1. Removed, nothing of
/// it loads. It has no network code of its own.
internal sealed partial class Backend
{
    private bool meritlinePending;
    private string? meritlineMessage;

    private static string MeritlineMods => Launcher.PreviewMode ? KeroseneMods : StandardMods;

    private static void ImportMeritline()
    {
        string name = "omega-meritline.txt";
        string version = Path.Combine(StandardMods, name);
        string target = Path.Combine(KeroseneMods, name);
        string imported = Path.Combine(PreviewRoot, "meritline-imported.txt");
        string active = Path.Combine(StandardMods, "Achievements.dll");
        string source = File.Exists(active) ? active : active + OffSuffix;
        if (File.Exists(imported) || !File.Exists(version) || !File.Exists(source)) return;
        Directory.CreateDirectory(KeroseneMods);
        if (!File.Exists(target))
        {
            string plugin = Path.Combine(KeroseneMods, "Achievements.dll");
            if (!File.Exists(plugin) && !File.Exists(plugin + OffSuffix))
                File.Copy(source, plugin);
            File.Copy(version, target);
        }
        File.WriteAllText(imported, "1");
    }

    private static bool MeritlineInstalled =>
        ModFilePresent(Path.Combine(MeritlineMods, "Achievements.dll")) && File.Exists(Path.Combine(MeritlineMods, "omega-meritline.txt"));

    private static string? MeritlineVersion
    {
        get
        {
            try { return File.ReadAllText(Path.Combine(MeritlineMods, "omega-meritline.txt")).Trim(); }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return null; }
        }
    }

    private object MeritlineState()
    {
        bool installed = MeritlineInstalled;
        return new
        {
            pending = meritlinePending,
            installed,
            on = settings.MeritlineOn,
            version = installed ? MeritlineVersion : null,
            canChange = repo is not null && !meritlinePending && !launchPending,
            text = meritlinePending ? (installed ? "Removing Meritline…" : "Downloading Meritline's source and building it (about a minute)…")
                : meritlineMessage ?? ModSwitchText(installed, settings.MeritlineOn, "Meritline") ?? (installed
                    ? "Installed. In game: Home (Runner NG) or the Xbox Guide button opens the list. Switch it off or remove it to start without it."
                    : "Not installed: the game starts without it, at no cost."),
        };
    }

    private async Task ChangeMeritlineAsync(bool remove, string? releaseVersion = null)
    {
        if (repo is null || meritlinePending || launchPending) return;
        if (RunnerIsRunning())
        {
            meritlineMessage = "Close the game before changing Meritline.";
            PushState();
            return;
        }
        // The installer sees every mod file under its own name; the switches apply again after it.
        if (!TryRestoreModFiles(out var prepared))
        {
            meritlineMessage = prepared;
            PushState();
            return;
        }
        meritlinePending = true;
        meritlineMessage = null;
        PushState();
        string log = Path.Combine(StateDir, "meritline.log");
        try
        {
            Directory.CreateDirectory(StateDir);
            var start = new ProcessStartInfo("powershell.exe")
            {
                WorkingDirectory = repo, UseShellExecute = false, CreateNoWindow = true,
                RedirectStandardOutput = true, RedirectStandardError = true,
            };
            foreach (var argument in new[] { "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned",
                "-File", Path.Combine(repo, "scripts", "Install-Meritline.ps1"), "-RequireClosed" })
                start.ArgumentList.Add(argument);
            if (PreviewMode) start.ArgumentList.Add("-CurrentRunner");
            if (remove) start.ArgumentList.Add("-Remove");
            else
            {
                releaseVersion ??= modUpdates?.FirstOrDefault(update => update.Id == "meritline" && update.Available)?.Target
                    ?? MeritlineVersion;
                if (!string.IsNullOrWhiteSpace(releaseVersion))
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
            if (installer.ExitCode == 0 && PreviewMode)
                File.WriteAllText(Path.Combine(PreviewRoot, "meritline-imported.txt"), "1");
            meritlineMessage = installer.ExitCode == 0
                ? (remove ? "Meritline removed. The game starts without it."
                    : "Meritline installed. In game: Home (Runner NG) or the Xbox Guide button.")
                : (remove ? "Could not remove Meritline." : "Meritline install failed.") + " See meritline.log in Open logs.";
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            meritlineMessage = "Could not change Meritline. " + error.Message;
        }
        finally
        {
            TryApplyModSwitches();
            meritlinePending = false;
            PushState();
        }
    }
}
