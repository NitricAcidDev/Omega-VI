using System.Diagnostics;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// First Person on the Mods page: someone else's ViceHook plugin that turns on the game's own
/// hidden first-person camera (mexht/first-person-mod, MIT), put into the runner's mods folder or
/// taken out of it by scripts\Install-FirstPerson.ps1. ViceHook (Kerosene) loads it, so without
/// Kerosene or once removed nothing of it loads. Toggled in game with F5 (F7 is darner's flush).
internal sealed partial class Backend
{
    private bool firstPersonPending;
    private string? firstPersonMessage;

    private static bool FirstPersonInstalled => File.Exists(Path.Combine(KeroseneMods, "first_person.asi"));

    private static string? FirstPersonVersion
    {
        get
        {
            try { return File.ReadAllText(Path.Combine(KeroseneMods, "omega-first-person.txt")).Trim(); }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return null; }
        }
    }

    private object FirstPersonState()
    {
        bool installed = FirstPersonInstalled, kerosene = KeroseneInstalled;
        return new
        {
            pending = firstPersonPending,
            installed,
            version = installed ? FirstPersonVersion : null,
            canInstall = repo is not null && kerosene && !firstPersonPending && !kerosenePending && !launchPending,
            canChange = repo is not null && !firstPersonPending && !kerosenePending && !launchPending,
            text = firstPersonPending ? (installed ? "Removing First Person…" : "Downloading and installing First Person…")
                : firstPersonMessage ?? (installed
                    ? (kerosene
                        ? "Press F5 in game to switch between first and third person. Remove it to start without it."
                        : "Installed but inactive: it needs Kerosene, which is not installed.")
                    : kerosene ? "Not installed: the game starts without it, at no cost."
                    : "Install Kerosene first: its ViceHook loads First Person."),
        };
    }

    private async Task ChangeFirstPersonAsync(bool remove)
    {
        if (repo is null || firstPersonPending || kerosenePending || launchPending) return;
        if (RunnerIsRunning())
        {
            firstPersonMessage = "Close the game before changing First Person.";
            PushState();
            return;
        }
        firstPersonPending = true;
        firstPersonMessage = null;
        PushState();
        string log = Path.Combine(StateDir, "first-person.log");
        try
        {
            Directory.CreateDirectory(StateDir);
            var start = new ProcessStartInfo("powershell.exe")
            {
                WorkingDirectory = repo, UseShellExecute = false, CreateNoWindow = true,
                RedirectStandardOutput = true, RedirectStandardError = true,
            };
            foreach (var argument in new[] { "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned",
                "-File", Path.Combine(repo, "scripts", "Install-FirstPerson.ps1"), "-RequireClosed" })
                start.ArgumentList.Add(argument);
            if (remove) start.ArgumentList.Add("-Remove");
            using var installer = Process.Start(start) ?? throw new IOException("Could not start the installer.");
            var output = installer.StandardOutput.ReadToEndAsync();
            var errors = installer.StandardError.ReadToEndAsync();
            await Task.WhenAll(output, errors, installer.WaitForExitAsync());
            File.WriteAllText(log, output.Result + Environment.NewLine + errors.Result);
            firstPersonMessage = installer.ExitCode == 0
                ? (remove ? "First Person removed. The game starts without it."
                    : "First Person installed. Press F5 in game to switch views.")
                : (remove ? "Could not remove First Person." : "First Person install failed.") + " See first-person.log in Open logs.";
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            firstPersonMessage = "Could not change First Person. " + error.Message;
        }
        finally
        {
            firstPersonPending = false;
            PushState();
        }
    }
}
