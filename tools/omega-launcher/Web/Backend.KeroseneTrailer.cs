using System.Diagnostics;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// Kerosene Trailer Editor PR Test on the Mods page: EXPERIMENTAL. Kerosene 0.13.5 built on this PC
/// with ACDevkit/Kerosene pull request 254 (Vehicle > Trailer Management), put in place by
/// scripts\Install-KeroseneTrailerTest.ps1. It needs the Visual Studio C++ tools and is not verified in
/// game. Removing it puts the official Kerosene back.
internal sealed partial class Backend
{
    private bool keroseneTrailerPending;
    private string? keroseneTrailerMessage;

    private static bool KeroseneTrailerInstalled => File.Exists(Path.Combine(KeroseneMods, "omega-kerosene-trailer-test.txt"));

    private object KeroseneTrailerState()
    {
        bool installed = KeroseneTrailerInstalled;
        return new
        {
            pending = keroseneTrailerPending,
            installed,
            experimental = true,
            canChange = repo is not null && !keroseneTrailerPending && !kerosenePending && !keroseneMultiPending && !launchPending,
            text = keroseneTrailerPending ? (installed ? "Restoring the official Kerosene…" : "Building Kerosene with PR 254 on this PC. This takes a few minutes…")
                : keroseneTrailerMessage ?? (installed
                    ? "Installed, experimental: Kerosene 0.13.5 built with PR 254 (Vehicle > Trailer Management). Not verified in game. Remove it to go back to the official Kerosene."
                    : "Experimental, not installed: builds Kerosene 0.13.5 with PR 254 on this PC. Needs the Visual Studio C++ tools; the game starts as before if it fails."),
        };
    }

    private async Task ChangeKeroseneTrailerAsync(bool remove)
    {
        if (repo is null || keroseneTrailerPending || kerosenePending || keroseneMultiPending || launchPending) return;
        if (RunnerIsRunning())
        {
            keroseneTrailerMessage = "Close the game before changing the Kerosene Trailer Editor PR Test.";
            PushState();
            return;
        }
        keroseneTrailerPending = true;
        keroseneTrailerMessage = null;
        PushState();
        string log = Path.Combine(StateDir, "kerosene-trailer-test.log");
        try
        {
            Directory.CreateDirectory(StateDir);
            var start = new ProcessStartInfo("powershell.exe")
            {
                WorkingDirectory = repo, UseShellExecute = false, CreateNoWindow = true,
                RedirectStandardOutput = true, RedirectStandardError = true,
            };
            foreach (var argument in new[] { "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned",
                "-File", Path.Combine(repo, "scripts", "Install-KeroseneTrailerTest.ps1"), "-RequireClosed" })
                start.ArgumentList.Add(argument);
            if (remove) start.ArgumentList.Add("-Remove");
            using var installer = Process.Start(start) ?? throw new IOException("Could not start the installer.");
            var output = installer.StandardOutput.ReadToEndAsync();
            var errors = installer.StandardError.ReadToEndAsync();
            await Task.WhenAll(output, errors, installer.WaitForExitAsync());
            File.WriteAllText(log, output.Result + Environment.NewLine + errors.Result);
            keroseneTrailerMessage = installer.ExitCode == 0
                ? (remove ? "Official Kerosene restored. The PR 254 test build is gone."
                    : "Experimental Kerosene build with PR 254 installed. Press F4 in offline story mode; Vehicle > Trailer Management.")
                : (remove ? "Could not restore the official Kerosene." : "The experimental build failed, so nothing was installed.") + " See kerosene-trailer-test.log in Open logs.";
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            keroseneTrailerMessage = "Could not change the Kerosene Trailer Editor PR Test. " + error.Message;
        }
        finally
        {
            TryApplyModSwitches();
            keroseneTrailerPending = false;
            PushState();
        }
    }
}
