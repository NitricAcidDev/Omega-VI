using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// Kerosene on the Mods page: someone else's story-mode mod menu (ACDevkit/Kerosene, MIT), put
/// into the runner's mods folder or taken out of it by scripts\Install-Kerosene.ps1. The runner
/// loads the mods folder's DLLs at a start, so with it removed nothing of it loads at all.
internal sealed partial class Backend
{
    private bool kerosenePending;
    private string? keroseneMessage;

    private static string StandardMods => Path.Combine(OmegaPaths.RunnerHome, "mods");
    private static string KeroseneMods => PreviewMode ? Path.Combine(PreviewRoot, "mods") : StandardMods;

    private static bool KeroseneInstalled =>
        ModFilePresent(Path.Combine(KeroseneMods, "ViceHook.dll")) && ModFilePresent(Path.Combine(KeroseneMods, "Kerosene.asi"));

    private static string? KeroseneVersion
    {
        get
        {
            try { return File.ReadAllText(Path.Combine(KeroseneMods, "omega-kerosene.txt")).Trim(); }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return null; }
        }
    }

    private object KeroseneState()
    {
        bool installed = KeroseneInstalled;
        bool enabled = settings.KeroseneOn || (PreviewMode && settings.KeroseneSandboxOn == true);
        return new
        {
            pending = kerosenePending,
            installed,
            on = enabled,
            version = installed ? KeroseneVersion : null,
            canChange = !kerosenePending && !keroseneMultiPending && !launchPending,
            text = kerosenePending ? (installed ? "Removing Kerosene…" : "Downloading and installing Kerosene…")
                : keroseneMessage ?? ModSwitchText(installed, enabled, "Kerosene") ?? (installed
                    ? "Press F4 in a session with Kerosene enabled (controller: RB + d-pad left). Changes apply at the next launch."
                    : PreviewMode ? "Install Kerosene to use it in Story or Sandbox."
                        : "Not installed: the game starts without it, at no cost."),
        };
    }

    private async Task ChangeKeroseneAsync(bool remove, string? releaseVersion = null)
    {
        if (kerosenePending || keroseneMultiPending || launchPending) return;
        if (RunnerIsRunning())
        {
            keroseneMessage = "Close the game before changing Kerosene.";
            PushState();
            return;
        }
        // The installer sees every mod file under its own name; the switches apply again after it.
        if (!TryRestoreModFiles(out var prepared))
        {
            keroseneMessage = prepared;
            PushState();
            return;
        }
        // An official install or update replaces the Trailer Editor PR Test build: when it was on, it is built again for the new release.
        bool keepTrailerTest = !remove && (KeroseneTrailerInstalled || settings.TrailerTestOn);
        kerosenePending = true;
        keroseneMessage = null;
        PushState();
        try
        {
            var result = await RunModInstallerAsync("Install-Kerosene.ps1", "kerosene.log",
                ["-RequireClosed", .. PreviewMode ? ["-PreviewRunner"] : Array.Empty<string>(), .. remove ? ["-Remove"] : Array.Empty<string>()],
                remove ? null : releaseVersion ?? ReleaseToInstall("kerosene", KeroseneVersion));
            keroseneMessage = result.Ok
                ? (remove ? "Kerosene removed. The game starts without it." : "Kerosene installed. Press F4 in offline story mode; F5 toggles Omega's first person.")
                : result.Failure(remove ? "Could not remove Kerosene." : "Kerosene install failed.", "kerosene.log");
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            keroseneMessage = "Could not change Kerosene. " + error.Message;
        }
        finally
        {
            TryApplyModSwitches();
            kerosenePending = false;
            PushState();
        }
        if (keepTrailerTest && !KeroseneTrailerInstalled && KeroseneInstalled)
        {
            settings = settings with { TrailerTestOn = true };
            SaveSettings();
            await ChangeKeroseneTrailerAsync(remove: false);
        }
    }
}
