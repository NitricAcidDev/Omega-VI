using System.Diagnostics;
using Microsoft.Win32;
using System.Text.Json;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private const string SixMRegistryKey = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\SixM Launcher";
    private static string SixMConfig => Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "SixM", "Launcher", "launcher.json");
    private bool sixMPending;
    private string? sixMMessage;
    private bool SixMEnabled => fileValues.GetValueOrDefault("OMEGA_ENV_OMEGA_SIX_M") != "0"
        && Environment.GetEnvironmentVariable("OMEGA_SIX_M") != "0";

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
            if (!remove && GamePath() is { } game && PreviewRunnerExe() is { } runner &&
                SixMProfile.Prepare(SixMConfig, Path.GetDirectoryName(game), Path.GetDirectoryName(runner), disableStartup: false))
            {
                string saves = Path.Combine(PlayerProfiles.Root, "sixm-win", "data");
                Directory.CreateDirectory(saves);
                if (!TryApplyModSwitches()) return new { toast = modSwitchError };
                start.Environment["LARP_DATA_DIR"] = saves;
                start.Environment["LARP_MODS_DIR"] = KeroseneMods;
                start.Environment["OMEGA_STORY_MODS_DIR"] = KeroseneMods;
                start.Environment["OMEGA_CUSTOM_MODS_DIR"] = CustomModsFolder;
                start.Environment["OMEGA_SESSION_MULTIPLAYER"] = "1";
                start.Environment["OMEGA_OFFLINE_SESSION"] = "0";
            }
            Process.Start(start)?.Dispose();
            return null;
        }
        catch (Exception e) when (e is IOException or JsonException or InvalidOperationException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            return new { toast = "Could not open SixM. " + e.Message };
        }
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
