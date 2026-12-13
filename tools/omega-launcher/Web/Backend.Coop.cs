using System.Diagnostics;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// 4 Players Co-op on the Mods page: someone else's story-mode co-op mod (vyksav/4PlayersCoop),
/// put into the game folder's ScriptHook VI folder or taken out of it by
/// scripts\Install-4PlayersCoop.ps1. Installed, a start gets play.ps1 -Coop (ScriptHook VI on, one
/// device per pad); removed, the launcher passes nothing and nothing of it loads.
internal sealed partial class Backend
{
    private bool coopPending;
    private string? coopMessage;

    private static bool CoopInstalled(string? gameDirectory) => gameDirectory is not null
        && File.Exists(Path.Combine(gameDirectory, "shvi", "omega-coop.txt"))
        && File.Exists(Path.Combine(gameDirectory, "shvi", "shvi_core.dll"))
        && ModFilePresent(CoopPlugin(gameDirectory));

    private static string? CoopVersion(string gameDirectory)
    {
        try { return File.ReadAllText(Path.Combine(gameDirectory, "shvi", "omega-coop.txt")).Trim(); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return null; }
    }

    private object CoopState(string? gameDirectory)
    {
        bool installed = CoopInstalled(gameDirectory);
        return new
        {
            pending = coopPending,
            installed,
            on = settings.CoopOn,
            version = installed ? CoopVersion(gameDirectory!) : null,
            canChange = repo is not null && gameDirectory is not null && !coopPending && !launchPending && !trainerPending,
            text = coopPending ? (installed ? "Removing 4 Players Co-op…" : "Downloading and installing 4 Players Co-op…")
                : coopMessage ?? ModSwitchText(installed, settings.CoopOn, "4 Players Co-op") ?? (gameDirectory is null ? "Choose the game folder first."
                    : installed
                    ? "Press F8 in offline story mode (controller: L3 + R3). Player 1 uses the first controller. Switch it off or remove it to start without it."
                    : "Not installed: the game starts without it, at no cost."),
        };
    }

    private async Task ChangeCoopAsync(bool remove, string? releaseVersion = null)
    {
        var game = GamePath();
        if (game is null || repo is null || coopPending || launchPending || trainerPending) return;
        if (RunnerIsRunning())
        {
            coopMessage = "Close the game before changing 4 Players Co-op.";
            PushState();
            return;
        }
        // The installer sees every mod file under its own name; the switches apply again after it.
        if (!TryRestoreModFiles(out var prepared))
        {
            coopMessage = prepared;
            PushState();
            return;
        }
        coopPending = true;
        coopMessage = null;
        PushState();
        string log = Path.Combine(StateDir, "coop.log");
        try
        {
            Directory.CreateDirectory(StateDir);
            var start = new ProcessStartInfo("powershell.exe")
            {
                WorkingDirectory = repo, UseShellExecute = false, CreateNoWindow = true,
                RedirectStandardOutput = true, RedirectStandardError = true,
            };
            foreach (var argument in new[] { "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned",
                "-File", Path.Combine(repo, "scripts", "Install-4PlayersCoop.ps1"),
                "-GameDirectory", Path.GetDirectoryName(game)!, "-RequireClosed" })
                start.ArgumentList.Add(argument);
            if (remove) start.ArgumentList.Add("-Remove");
            else
            {
                releaseVersion ??= modUpdates?.FirstOrDefault(update => update.Id == "coop" && update.Available)?.Target
                    ?? CoopVersion(Path.GetDirectoryName(game)!);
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
            coopMessage = installer.ExitCode == 0
                ? (remove ? "4 Players Co-op removed. The game starts without it." : "4 Players Co-op installed. Press F8 in offline story mode.")
                : (remove ? "Could not remove 4 Players Co-op." : "4 Players Co-op install failed.") + " See coop.log in Open logs.";
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            coopMessage = "Could not change 4 Players Co-op. " + error.Message;
        }
        finally
        {
            TryApplyModSwitches();
            coopPending = false;
            PushState();
        }
    }
}
