using System.Diagnostics;
using System.Text.RegularExpressions;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private static string SixMRoot => Path.Combine(OmegaPaths.Root, "six-m");
    private static string SixMData => Path.Combine(PlayerProfiles.Root, "six-m", "data");
    private bool sixMPending;
    private string? sixMMessage;
    private bool SixMEnabled => fileValues.GetValueOrDefault("OMEGA_ENV_OMEGA_SIX_M") != "0"
        && Environment.GetEnvironmentVariable("OMEGA_SIX_M") != "0";

    private static string? SixMSlot()
    {
        string? name = ReadPinMarker(Path.Combine(SixMRoot, "active.txt"));
        if (name is null || !Regex.IsMatch(name, @"\Ap11\.[0-9]+-[a-f0-9]{32}\z")) return null;
        string folder = Path.Combine(SixMRoot, name);
        return File.Exists(Path.Combine(folder, "sixm.dll")) && File.Exists(Path.Combine(folder, "sixm_host.dll"))
            ? folder : null;
    }

    private static string? SixMVersion() => SixMSlot() is { } path ? Path.GetFileName(path).Split('-', 2)[0] : null;

    private object? SixMState()
    {
        if (!PreviewMode) return null;
        string? version = SixMVersion();
        return new
        {
            installed = version is not null,
            version,
            on = SixMEnabled,
            canChange = repo is not null && LaunchIdle,
            canOpen = version is not null && SixMEnabled && LaunchIdle && !RunnerIsRunning(),
            pending = sixMPending,
            text = sixMPending ? "Changing the SixM installation…" : sixMMessage ?? (version is null
                ? "Install SixM to add it to the start menu."
                : "Start SixM from this page or the runner’s start menu. Press F8 once in game."),
        };
    }

    private async Task ChangeSixMAsync(bool remove, string? releaseVersion = null)
    {
        if (repo is null || !LaunchIdle || RunnerIsRunning()) return;
        sixMPending = true;
        sixMMessage = null;
        PushState();
        try
        {
            var start = new ProcessStartInfo("powershell.exe")
            {
                WorkingDirectory = repo, UseShellExecute = false, CreateNoWindow = true,
                RedirectStandardOutput = true, RedirectStandardError = true,
            };
            foreach (string arg in new[] { "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned",
                "-File", Path.Combine(repo, "scripts", "Install-SixM.ps1") }) start.ArgumentList.Add(arg);
            if (remove) start.ArgumentList.Add("-Remove");
            else if ((releaseVersion ?? modUpdates?.FirstOrDefault(mod => mod.Id == "sixM" && mod.Available)?.Target
                ?? SixMVersion()) is { } tag)
            {
                start.ArgumentList.Add("-ReleaseVersion");
                start.ArgumentList.Add(tag);
            }
            using var process = Process.Start(start) ?? throw new IOException("Could not start the SixM installer.");
            var output = process.StandardOutput.ReadToEndAsync();
            var errors = process.StandardError.ReadToEndAsync();
            using var timeout = new CancellationTokenSource(TimeSpan.FromMinutes(3));
            try { await process.WaitForExitAsync(timeout.Token); }
            catch (OperationCanceledException)
            {
                if (!process.HasExited) process.Kill(entireProcessTree: true);
                await process.WaitForExitAsync();
                throw new IOException("The SixM installer timed out.");
            }
            Directory.CreateDirectory(StateDir);
            File.WriteAllText(Path.Combine(StateDir, "six-m.log"), await output + Environment.NewLine + await errors);
            sixMMessage = process.ExitCode == 0
                ? (remove ? "SixM removed. Multiplayer saves were kept." : "SixM installed.")
                : "Could not change SixM. See six-m.log in Open logs.";
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            sixMMessage = "Could not change SixM. " + e.Message;
        }
        finally
        {
            sixMPending = false;
            PushState();
        }
    }
}
