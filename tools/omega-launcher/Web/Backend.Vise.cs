using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// VISE on the Mods page: letilav0/VISE (MIT), a script and plugin loader with its own trainer
/// menu. scripts\Install-VISE.ps1 downloads its release into Omega\mod-data\vise\bundle; the
/// player's plugins, scripts and settings live in ...\vise\user. ProxyLoader puts it beside the
/// runner for a single player start and takes it out again when the game closes.
internal sealed partial class Backend
{
    private static readonly ProxyLoaderSpec Vise = new(
        Name: "VISE",
        Proxy: "xinput1_4.dll",
        Files: ["xinput1_4.dll", "vise_core.dll", "ViceHook.dll", "vise-bundle.json"],
        Folders: ["profiles"],
        UserFolders: ["plugins", "scripts", "mods"],
        UserFiles: ["vise.ini", "ViceHook.ini"],
        // Omega has its own mouse and keyboard controls.
        DisabledByDefault: ["plugins/vise-mnk.asi"]);

    private bool visePending;
    private string? viseMessage;

    private static string ViseHome => ModFolders.Resolve("vise");
    private static string ViseBundle => Path.Combine(ViseHome, "bundle");
    private static string ViseUser => Path.Combine(ViseHome, "user");
    private static string ViseVersionFile => Path.Combine(ViseBundle, "omega-vise.txt");

    private static bool ViseInstalled =>
        File.Exists(Path.Combine(ViseBundle, Vise.Proxy)) && File.Exists(ViseVersionFile);

    private object ViseState()
    {
        bool installed = ViseInstalled;
        return new
        {
            pending = visePending,
            installed,
            on = settings.ViseOn,
            mods = installed ? ModList(ViseMods) : null,
            version = installed ? ReadPinMarker(ViseVersionFile) : null,
            canChange = !visePending && !launchPending,
            text = visePending ? (installed ? "Changing VISE…" : "Downloading and installing VISE…")
                : viseMessage ?? ModSwitchText(installed, settings.ViseOn, "VISE") ?? (installed
                    ? "Installed. In game: Insert opens the VISE menu."
                    : "Not installed: the game starts without it, at no cost."),
        };
    }

    /// Takes VISE out of every installed runner build, so only a start that wants it has it.
    private static void DetachVise()
    {
        if (!Directory.Exists(RunnerPackage.Root)) return;
        foreach (string slot in Directory.EnumerateDirectories(RunnerPackage.Root))
            ProxyLoader.Detach(Vise, ViseUser, slot);
    }

    /// Before a game start: VISE beside this runner when wanted, nowhere otherwise.
    private string? PrepareVise(string runnerDirectory, bool wanted)
    {
        try
        {
            DetachVise();
            if (wanted && settings.ViseOn && ViseInstalled)
                ProxyLoader.Attach(Vise, ViseBundle, ViseUser, runnerDirectory);
            return null;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            return "Could not prepare VISE. " + e.Message;
        }
    }

    /// After the game closed, and after the switch changed: nothing of VISE stays in the runner.
    private void CleanUpVise()
    {
        if (RunnerIsRunning()) return;
        try { DetachVise(); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            viseMessage = "Could not take VISE out of the runner folder. " + e.Message;
        }
    }

    private async Task ChangeViseAsync(bool remove, string? releaseVersion = null)
    {
        if (visePending || launchPending) return;
        if (RunnerIsRunning())
        {
            viseMessage = "Close the game before changing VISE.";
            PushState();
            return;
        }
        visePending = true;
        viseMessage = null;
        PushState();
        try
        {
            DetachVise();
            var result = await RunModInstallerAsync("Install-VISE.ps1", "vise.log",
                ["-RequireClosed", .. remove ? ["-Remove"] : Array.Empty<string>()],
                remove ? null : releaseVersion ?? upstreamModTags.GetValueOrDefault("vise"));
            if (result.Ok && !remove) ProxyLoader.Seed(Vise, ViseBundle, ViseUser);
            viseMessage = result.Ok
                ? (remove ? "VISE removed. Your plugins, scripts and settings are kept."
                    : settings.ViseOn ? "VISE installed. In game: Insert opens its menu."
                    : "VISE installed. Load VISE is off: switch it on to use it.")
                : result.Failure(remove ? "Could not remove VISE." : "VISE install failed.", "vise.log");
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            viseMessage = "Could not change VISE. " + error.Message;
        }
        finally
        {
            // An update may have put back a file that is switched off.
            TryApplyModSwitches();
            visePending = false;
            PushState();
        }
    }
}
