using System.Diagnostics;
using System.Reflection.PortableExecutable;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private static string ViMpRoot => Path.Combine(VodkaRoot, "vi-mp");
    private static string ViMpMods => Path.Combine(ViMpRoot, "mods");
    private static string ViMpData => Path.Combine(ViMpRoot, "data");
    private static string ViMpClient => Path.Combine(ViMpRoot, "vimp.exe");
    private static string ViMpVersionFile => Path.Combine(ViMpRoot, "version.txt");

    private static bool ViMpInstalled =>
        File.Exists(ViMpVersionFile) && File.Exists(ViMpClient) &&
        File.Exists(Path.Combine(ViMpMods, "ViceHook.dll")) &&
        File.Exists(Path.Combine(ViMpMods, "vimp.asi"));

    private bool viMpPending;
    private string? viMpMessage;

    private object? ViMpState()
    {
        if (!PreviewMode) return null;
        bool installed = ViMpInstalled;
        string? version = null;
        try { if (installed) version = File.ReadAllText(ViMpVersionFile).Trim(); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        return new
        {
            pending = viMpPending,
            installed,
            version,
            canChange = repo is not null && LaunchIdle,
            on = settings.ViMpOn,
            text = viMpPending ? "Changing the VI-MP installation…"
                : viMpMessage ?? (installed
                    ? settings.ViMpOn ? "VI-MP loads on the next launch with separate freeroam saves." : "Turn on Load VI-MP to use it on the next launch."
                    : "Install VI-MP to enable its freeroam profile."),
        };
    }

    private async Task ChangeViMpAsync(bool remove)
    {
        if (repo is null || !LaunchIdle) return;
        if (RunnerIsRunning())
        {
            viMpMessage = "Close the game before changing VI-MP.";
            PushState();
            return;
        }
        viMpPending = true;
        viMpMessage = null;
        PushState();
        try
        {
            Directory.CreateDirectory(StateDir);
            var start = new ProcessStartInfo("powershell.exe")
            {
                WorkingDirectory = repo, UseShellExecute = false, CreateNoWindow = true,
                RedirectStandardOutput = true, RedirectStandardError = true,
            };
            foreach (string argument in new[] { "-NoProfile", "-NonInteractive", "-ExecutionPolicy",
                "RemoteSigned", "-File", Path.Combine(repo, "scripts", "Install-ViMp.ps1") })
                start.ArgumentList.Add(argument);
            if (remove) start.ArgumentList.Add("-Remove");
            using var installer = Process.Start(start) ?? throw new IOException("Could not start the installer.");
            var output = installer.StandardOutput.ReadToEndAsync();
            var errors = installer.StandardError.ReadToEndAsync();
            await Task.WhenAll(output, errors, installer.WaitForExitAsync());
            File.WriteAllText(Path.Combine(StateDir, "vi-mp.log"), output.Result + Environment.NewLine + errors.Result);
            viMpMessage = installer.ExitCode == 0
                ? (remove ? "VI-MP removed. Freeroam data was kept." : "VI-MP installed.")
                : "Could not change VI-MP. See vi-mp.log in Open logs.";
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            viMpMessage = "Could not change VI-MP. " + e.Message;
        }
        finally
        {
            viMpPending = false;
            PushState();
        }
    }

    private static bool ViMpGameSupported(string exe)
    {
        try
        {
            using var image = new PEReader(File.OpenRead(exe));
            return image.PEHeaders.CoffHeader.TimeDateStamp == 1794606036;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or BadImageFormatException)
        {
            return false;
        }
    }
}
