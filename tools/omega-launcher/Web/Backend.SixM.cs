using System.Diagnostics;
using Microsoft.Win32;
using System.Text.Json;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private const string SixMRegistryKey = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\SixM Launcher";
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

    private object? SixMState()
    {
        if (!PreviewMode) return null;
        bool installed = SixMExecutable() is not null;
        return new
        {
            installed,
            on = SixMEnabled,
            pending = sixMPending,
            canInstall = LaunchIdle,
            canOpen = installed && LaunchIdle && SixMEnabled,
            canRemove = installed && LaunchIdle,
            text = sixMMessage ?? (installed
                ? "SixM manages game setup, servers and its own updates."
                : "Install the official launcher here, then sign in and prepare your host in SixM."),
        };
    }

    private object? OpenSixM(bool remove = false)
    {
        if (!LaunchIdle || RunnerIsRunning()) return new { toast = "Close the game before opening SixM." };
        try
        {
            if (SixMExecutable() is not { } executable)
                return new { toast = remove ? "SixM is already uninstalled." : "Install SixM from Mods first." };
            if (!remove && !SixMEnabled) return new { toast = "Enable SixM in Mods first." };

            string directory = Path.GetDirectoryName(executable)!;
            string application = remove ? Path.Combine(directory, "Uninstall SixM.exe") : executable;
            if (remove && !File.Exists(application))
                return new { toast = "The SixM uninstaller is missing. Reinstall SixM to repair it." };
            Process.Start(new ProcessStartInfo(application)
            {
                WorkingDirectory = directory,
                UseShellExecute = false,
            })?.Dispose();
            return null;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            return new { toast = "Could not open SixM. " + e.Message };
        }
    }

    private async Task<object> InstallSixMAsync()
    {
        if (!LaunchIdle || RunnerIsRunning())
            return new { toast = "Close the game and wait for other installs to finish." };
        if (SixMIsRunning())
            return new { toast = "Exit SixM from its tray icon before reinstalling." };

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
            await SixMSetup.DownloadAsync(setup, timeout.Token);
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
            if (installer.ExitCode != 0 || SixMExecutable() is null)
                throw new IOException($"SixM setup did not finish successfully (exit code {installer.ExitCode}).");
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
