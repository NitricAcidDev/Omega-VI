using System.Diagnostics;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// Kerosene Trailer Editor PR Test on the Mods page: EXPERIMENTAL. The latest Kerosene release built on this PC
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
        // The switch follows what is really loaded: a Kerosene update removes the test build, and the switch goes off with it.
        bool on = installed || (keroseneTrailerPending && settings.TrailerTestOn);
        return new
        {
            pending = keroseneTrailerPending,
            installed,
            on,
            experimental = true,
            canChange = repo is not null && !keroseneTrailerPending && !kerosenePending && !keroseneMultiPending && !launchPending,
            text = keroseneTrailerPending ? (settings.TrailerTestOn ? "Building Kerosene with PR 254 on this PC. This takes a few minutes…" : "Restoring the official Kerosene…")
                : keroseneTrailerMessage ?? (on
                    ? (installed
                        ? "On: the latest Kerosene release built with PR 254 (Vehicle > Trailer Management). Not verified in game."
                        : "On, not built yet: the first turn-on builds it on this PC, which takes a few minutes and needs the Visual Studio C++ tools.")
                    : (installed
                        ? "Off: the official Kerosene is in use. Turn on to load the test build again."
                        : "Off, not installed. Turn on to build the latest Kerosene with PR 254 on this PC; the game starts as before if that fails.")),
        };
    }

    /// The card's switch. On builds (or reuses the built file) and loads it; off puts the official Kerosene back.
    /// Nothing is changed when turning off a test that was never installed.
    internal async Task SetKeroseneTrailerAsync(bool enabled)
    {
        if (keroseneTrailerPending) return;
        settings = settings with { TrailerTestOn = enabled };
        SaveSettings();
        if (enabled) await ChangeKeroseneTrailerAsync(remove: false);
        else if (KeroseneTrailerInstalled) await ChangeKeroseneTrailerAsync(remove: true);
        else PushState();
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
            if (PreviewMode) start.ArgumentList.Add("-PreviewRunner");
            if (remove) start.ArgumentList.Add("-Remove");
            using var installer = Process.Start(start) ?? throw new IOException("Could not start the installer.");
            var output = installer.StandardOutput.ReadToEndAsync();
            var errors = installer.StandardError.ReadToEndAsync();
            await Task.WhenAll(output, errors, installer.WaitForExitAsync());
            File.WriteAllText(log, output.Result + Environment.NewLine + errors.Result);
            string text = output.Result + errors.Result;
            string? placed = text.Split('\n').Select(line => line.Trim()).FirstOrDefault(line => line.StartsWith("PR 254 could not be placed", StringComparison.Ordinal));
            if (installer.ExitCode != 0 && !remove && placed is not null)
                keroseneTrailerMessage = placed;
            else if (installer.ExitCode != 0 && !remove && text.Contains("The Kerosene build failed"))
                keroseneTrailerMessage = "PR 254 was placed in this Kerosene release, but it did not build, so nothing was installed. The official Kerosene is unchanged. See kerosene-trailer-test.log in Open logs.";
            else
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
