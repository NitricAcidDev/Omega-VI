using System.Diagnostics;
using Microsoft.Win32;
using System.Text.Json;
using System.Text.RegularExpressions;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private const string SixMRegistryKey = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\SixM Launcher";
    private static string SixMConfig => Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "SixM", "Launcher", "launcher.json");
    private bool sixMPending;
    private string? sixMMessage;
    private bool SixMEnabled
    {
        get
        {
            string? inherited = Environment.GetEnvironmentVariable("OMEGA_SIX_M");
            return inherited != "0" &&
                (fileValues.GetValueOrDefault("OMEGA_ENV_OMEGA_SIX_M") ?? inherited) is "" or "1";
        }
    }

    private static string? SixMExecutable()
    {
        using var registration = Registry.CurrentUser.OpenSubKey(SixMRegistryKey);
        if (registration?.GetValue("InstallLocation") is not string directory || !Path.IsPathFullyQualified(directory))
            return null;
        string executable = Path.Combine(directory, "SixM.exe");
        return File.Exists(executable) ? executable : null;
    }

    private static string? SixMVersion()
    {
        using var registration = Registry.CurrentUser.OpenSubKey(SixMRegistryKey);
        return registration?.GetValue("DisplayVersion") as string;
    }

    private object? SixMState()
    {
        if (!PreviewMode) return null;
        bool installed = SixMExecutable() is not null;
        return new
        {
            installed,
            version = installed ? SixMVersion() : null,
            on = SixMEnabled,
            pending = sixMPending,
            canInstall = LaunchIdle,
            canOpen = installed && LaunchIdle && SixMEnabled,
            canRemove = installed && LaunchIdle,
            text = sixMMessage ?? (installed
                ? "SixM manages host setup, separate multiplayer saves and servers."
                : "Install the official launcher here, then sign in and prepare your host in SixM."),
        };
    }

    private object? OpenSixM(bool remove = false)
    {
        if (!LaunchIdle || RunnerIsRunning()) return new { toast = "Close the game before opening SixM." };
        if (!remove && SixMIsRunning()) return new { toast = "SixM is already open. Exit it from the tray to reload its folders from Omega." };
        try
        {
            if (SixMExecutable() is not { } executable)
                return new { toast = remove ? "SixM is already uninstalled." : "Install SixM from Mods first." };
            if (!remove && !SixMEnabled) return new { toast = "Enable SixM in Mods first." };

            string directory = Path.GetDirectoryName(executable)!;
            string application = remove ? Path.Combine(directory, "Uninstall SixM.exe") : executable;
            if (remove && !File.Exists(application))
                return new { toast = "The SixM uninstaller is missing. Reinstall SixM to repair it." };
            var start = new ProcessStartInfo(application) { WorkingDirectory = directory, UseShellExecute = false };
            if (!remove)
            {
                if (GamePath() is not { } game || PreviewRunnerExe() is not { } runner)
                    return new { toast = "Choose a valid game folder and install Omega Runner NG before opening SixM." };
                if (!ConfirmSixMKeys()) return null;

                string host = StageSixMHost(runner);
                string data = Path.Combine(host, "data");
                SeedMultiplayerDefaultSave(data, game);
                SyncGameSettingsTo(data, game);
                StageSixMSettings(host);
                if (SixMProfile.Prepare(SixMConfig, Path.GetDirectoryName(game), host, disableStartup: false))
                {
                    ApplyAdvancedEnvironment(start);
                    start.Environment["DARNER_HOME"] = Path.Combine(PlayerProfiles.Root, "sixm-win", "runner-home");
                    start.Environment["OMEGA_SESSION_MULTIPLAYER"] = "1";
                    start.Environment["OMEGA_OFFLINE_SESSION"] = "0";
                }
            }
            Process.Start(start)?.Dispose();
            return null;
        }
        catch (Exception e) when (e is IOException or JsonException or InvalidOperationException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            return new { toast = "Could not open SixM. " + e.Message };
        }
    }

    private bool ConfirmSixMKeys()
    {
        if (settings.SkipSixMKeysWarning) return true;

        var verification = new TaskDialogVerificationCheckBox { Text = "Do not show again" };
        var open = new TaskDialogButton("Open SixM");
        var dialog = new TaskDialogPage
        {
            Caption = "Omega VI",
            Heading = "SixM uses different shortcuts",
            Text = "SixM reserves F2–F6 for Character, Inventory, Bank, HUD and Online. "
                + "When you run the Omega host, a conflicting Stats shortcut moves to F9 and first person uses Ctrl+Alt+F7. "
                + "If you enable a trainer in SixM, give its menu a key outside F2–F6. "
                + "On first use, select Prepare in SixM’s Installations page.",
            Verification = verification,
            AllowCancel = true,
            Buttons = { open, TaskDialogButton.Cancel },
        };
        if (TaskDialog.ShowDialog(window, dialog) != open) return false;
        if (verification.Checked)
        {
            settings = settings with { SkipSixMKeysWarning = true };
            SaveSettings();
        }
        return true;
    }

    private static string StageSixMHost(string runner)
    {
        string slot = Path.GetDirectoryName(runner)!;
        string storage = Path.Combine(PlayerProfiles.Root, "sixm-win", "hosts");
        string host = Path.Combine(storage, Path.GetFileName(slot));
        if (File.Exists(Path.Combine(host, "vodka.exe"))) return host;

        Directory.CreateDirectory(storage);
        string pending = Path.Combine(storage, ".pending-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(pending);
        try
        {
            foreach (string folder in new[] { "D3D12", "shader-replace", "licenses", "streamline", "dlss", "xess", "fsr", "mfg" })
            {
                string source = Path.Combine(slot, folder);
                if (Directory.Exists(source))
                    CopyPreviewDirectory(source, Path.Combine(pending, folder));
            }
            string license = Path.Combine(slot, "LICENSE");
            if (File.Exists(license)) File.Copy(license, Path.Combine(pending, "LICENSE"));
            // Preserve the runner's real bytes and build identity. SixM checks the fork's
            // executable in this layout and stages its own multiplayer copy.
            File.Copy(runner, Path.Combine(pending, "vodka.exe"));
            try { Directory.Move(pending, host); }
            catch (IOException) when (File.Exists(Path.Combine(host, "vodka.exe"))) { }
        }
        finally { if (Directory.Exists(pending)) Directory.Delete(pending, recursive: true); }
        return host;
    }

    private void StageSixMSettings(string host)
    {
        string bindings = BindingsFile();
        if (File.Exists(bindings))
            CopySixMSetting(bindings, Path.Combine(host, "bindings.ini"));

        // SixM imports a trainer only if its own review checks accept the DLL.
        string mods = Path.Combine(host, "mods");
        string source = Path.Combine(KeroseneMods, "Kerosene.asi");
        if (!File.Exists(source)) source += OffSuffix;
        string target = Path.Combine(mods, "Kerosene.asi");
        if (!settings.KeroseneOn || !File.Exists(source))
        {
            if (File.Exists(target)) File.Delete(target);
            return;
        }
        Directory.CreateDirectory(mods);
        CopySixMSetting(source, target);
        string sourceSettings = KeroseneMenuSettings(KeroseneMods);
        string targetSettings = KeroseneMenuSettings(mods);
        string contents = File.Exists(sourceSettings) ? File.ReadAllText(sourceSettings) : "";
        contents = Regex.Replace(contents, @"(?im)^([ \t]*menu_key[ \t]*=[ \t]*)F[2-6](?=[ \t]*(?:[;#]|\r?$))", "$1Insert");
        contents = Regex.Replace(contents, @"(?im)^([ \t]*(?:first_person_key|noclip_key)[ \t]*=[ \t]*)F[2-6](?=[ \t]*(?:[;#]|\r?$))", "$1none");
        if (!Regex.IsMatch(contents, @"(?im)^[ \t]*menu_key[ \t]*="))
            contents += Environment.NewLine + "menu_key=Insert" + Environment.NewLine;
        Directory.CreateDirectory(Path.GetDirectoryName(targetSettings)!);
        if (!File.Exists(targetSettings) || File.ReadAllText(targetSettings) != contents)
            File.WriteAllText(targetSettings, contents);
    }

    private static void CopySixMSetting(string source, string target)
    {
        if (File.Exists(target) && File.GetLastWriteTimeUtc(source) == File.GetLastWriteTimeUtc(target) &&
            new FileInfo(source).Length == new FileInfo(target).Length) return;
        File.Copy(source, target, overwrite: true);
    }

    private async Task<object> InstallSixMAsync(string? releaseTag = null)
    {
        if (!LaunchIdle || RunnerIsRunning() || (releaseTag is null && updatingMods))
            return new { toast = "Close the game and wait for other installs to finish." };
        if (SixMIsRunning())
            return new { toast = "Exit SixM from its tray icon before reinstalling." };

        bool freshInstall = SixMExecutable() is null;
        sixMPending = true;
        sixMMessage = "Downloading and verifying the official SixM setup…";
        PushState();
        DirectoryInfo? temporary = null;
        string? setup = null;
        try
        {
            temporary = Directory.CreateTempSubdirectory("omega-sixm-");
            setup = Path.Combine(temporary.FullName, "SixM-Setup.exe");
            using var timeout = new CancellationTokenSource(TimeSpan.FromMinutes(8));
            await SixMSetup.DownloadAsync(setup, timeout.Token, releaseTag);
            if (RunnerIsRunning() || SixMIsRunning())
                throw new InvalidOperationException("Close the game and SixM before installing.");
            sixMMessage = "Installing SixM…";
            PushState();

            var start = new ProcessStartInfo(setup) { UseShellExecute = false, WorkingDirectory = temporary.FullName };
            start.ArgumentList.Add("/S");
            using var installer = Process.Start(start) ?? throw new IOException("The SixM installer could not start.");
            try { await installer.WaitForExitAsync(timeout.Token); }
            catch (OperationCanceledException)
            {
                if (!installer.HasExited) installer.Kill(entireProcessTree: true);
                throw;
            }
            if (installer.ExitCode != 0 || SixMExecutable() is null ||
                (releaseTag is not null && NeedsModUpdate(SixMVersion(), releaseTag)))
                throw new IOException($"SixM setup did not finish successfully (exit code {installer.ExitCode}).");
            if (freshInstall)
                SixMProfile.Prepare(SixMConfig, gameDirectory: null, hostDirectory: null, disableStartup: true);
            sixMMessage = "SixM installed. Select Open SixM to sign in and prepare your host.";
        }
        catch (Exception error) when (error is IOException or InvalidDataException or HttpRequestException or JsonException
            or KeyNotFoundException or FormatException or UnauthorizedAccessException or InvalidOperationException
            or System.ComponentModel.Win32Exception or OperationCanceledException)
        {
            sixMMessage = error is OperationCanceledException ? "SixM setup timed out." : "Could not install SixM. " + error.Message;
        }
        finally
        {
            try
            {
                if (setup is not null) File.Delete(setup);
                temporary?.Delete();
            }
            catch (Exception error) when (error is IOException or UnauthorizedAccessException) { }
            sixMPending = false;
            PushState();
        }
        return new { toast = sixMMessage };
    }

    private static bool SixMIsRunning()
    {
        var processes = Process.GetProcessesByName("sixm_launcher");
        try { return processes.Length != 0; }
        finally { foreach (var process in processes) process.Dispose(); }
    }
}
