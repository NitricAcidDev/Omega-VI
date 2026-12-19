using System.Diagnostics;
using Microsoft.Win32;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private const string SixMRelease = "https://github.com/PlaySixM/launcher/releases/latest";
    private const string SixMRegistryKey = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\SixM Launcher";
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
            canOpen = LaunchIdle && (!installed || SixMEnabled),
            canRemove = installed && LaunchIdle,
            text = installed ? "SixM manages its own updates, game setup and servers."
                : "Download the official setup, then sign in and prepare your game in SixM.",
        };
    }

    private object? OpenSixM(bool remove = false)
    {
        if (!LaunchIdle || RunnerIsRunning()) return new { toast = "Close the game before opening SixM." };
        try
        {
            if (SixMExecutable() is not { } executable)
            {
                if (remove) return new { toast = "SixM is already uninstalled." };
                WebLauncher.OpenExternal(SixMRelease);
                return null;
            }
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
}
