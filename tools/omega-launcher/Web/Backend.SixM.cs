using System.Diagnostics;
using Microsoft.Win32;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private const string SixMRelease = "https://github.com/PlaySixM/launcher/releases/tag/v0.2.43";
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
            canOpen = SixMEnabled && LaunchIdle,
            text = installed ? "SixM manages its own updates, game setup and servers."
                : "Download the official setup, then sign in and prepare your game in SixM.",
        };
    }

    private object? OpenSixM()
    {
        if (!SixMEnabled) return new { toast = "Enable SixM in Settings first." };
        if (!LaunchIdle || RunnerIsRunning()) return new { toast = "Close the game before opening SixM." };
        try
        {
            if (SixMExecutable() is not { } executable)
                WebLauncher.OpenExternal(SixMRelease);
            else
                Process.Start(new ProcessStartInfo(executable)
                {
                    WorkingDirectory = Path.GetDirectoryName(executable)!,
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
