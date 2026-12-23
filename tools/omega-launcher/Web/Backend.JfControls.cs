using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// JF PC Native Controls on the Mods page: a mod DLL the runner loads from its mods folder.
/// scripts\Install-JFControls.ps1 downloads its release into Omega\mod-data\jf-controls\bundle;
/// the player's keys and settings (mods\native-input) are kept in ...\jf-controls\user. It turns
/// the runner's own keyboard and mouse path off by itself while it is loaded, so the two never
/// answer the same key. Put beside the runner for a Story start and taken out again afterwards.
internal sealed partial class Backend
{
    private static readonly ProxyLoaderSpec Jf = new(
        Name: "JF",
        Proxy: "mods/native_input.dll",
        Files: ["mods/native_input.dll"],
        Folders: [],
        UserFolders: ["mods/native-input"],
        UserFiles: [],
        DisabledByDefault: []);

    private bool jfPending;
    private string? jfMessage;

    private static string JfHome => ModFolders.Resolve("jf-controls");
    private static string JfBundle => Path.Combine(JfHome, "bundle");
    private static string JfUser => Path.Combine(JfHome, "user");
    private static string JfVersionFile => Path.Combine(JfBundle, "omega-jf.txt");

    private static bool JfInstalled =>
        File.Exists(Path.Combine(JfBundle, Jf.Proxy)) && File.Exists(JfVersionFile);

    private object JfState()
    {
        bool installed = JfInstalled;
        return new
        {
            pending = jfPending,
            installed,
            on = settings.JfOn,
            version = installed ? ReadPinMarker(JfVersionFile) : null,
            canChange = !jfPending && !launchPending,
            text = jfPending ? (installed ? "Changing JF Native Controls…" : "Downloading and installing JF Native Controls…")
                : jfMessage ?? ModSwitchText(installed, settings.JfOn, "JF Native Controls") ?? (installed
                    ? "Installed. In game: F2 opens its menu."
                    : "Not installed: the game uses Omega's own controls."),
        };
    }

    private static void DetachJf()
    {
        if (!Directory.Exists(RunnerPackage.Root)) return;
        foreach (string slot in Directory.EnumerateDirectories(RunnerPackage.Root))
            ProxyLoader.Detach(Jf, JfUser, slot);
    }

    /// Before a game start: the mod beside this runner when wanted, nowhere otherwise.
    private string? PrepareJf(string runnerDirectory, bool wanted)
    {
        try
        {
            DetachJf();
            if (wanted && settings.JfOn && JfInstalled)
                ProxyLoader.Attach(Jf, JfBundle, JfUser, runnerDirectory);
            return null;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            return "Could not prepare JF Native Controls. " + e.Message;
        }
    }

    private void CleanUpJf()
    {
        if (RunnerIsRunning()) return;
        try { DetachJf(); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            jfMessage = "Could not take JF Native Controls out of the runner folder. " + e.Message;
        }
    }

    private async Task ChangeJfAsync(bool remove)
    {
        if (jfPending || launchPending) return;
        if (RunnerIsRunning())
        {
            jfMessage = "Close the game before changing JF Native Controls.";
            PushState();
            return;
        }
        jfPending = true;
        jfMessage = null;
        PushState();
        try
        {
            DetachJf();
            var result = await RunModInstallerAsync("Install-JFControls.ps1", "jf-controls.log",
                ["-RequireClosed", .. remove ? ["-Remove"] : Array.Empty<string>()], null);
            if (result.Ok && !remove) ProxyLoader.Seed(Jf, JfBundle, JfUser);
            jfMessage = result.Ok
                ? (remove ? "JF Native Controls removed. Your keys and settings are kept."
                    : settings.JfOn ? "JF Native Controls installed. In game: F2 opens its menu."
                    : "JF Native Controls installed. Load it is off: switch it on to use it.")
                : result.Failure(remove ? "Could not remove JF Native Controls." : "JF Native Controls install failed.", "jf-controls.log");
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            jfMessage = "Could not change JF Native Controls. " + error.Message;
        }
        finally
        {
            jfPending = false;
            PushState();
        }
    }
}
