using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// The Mods page's on/off switch for each installed mod (settings.json KeroseneOn, KeroseneMultiOn,
/// MeritlineOn, CoopOn; all on by default). Off renames the mod's loadable file to
/// "<name>.off": the runner loads only *.dll from its mods folder, ViceHook only *.asi there and
/// ScriptHook VI only shvi\plugins\*.asi, so an off mod loads nothing, while its files and its own
/// settings stay where they are. ViceHook.dll itself goes off when none of the mods it loads
/// (Kerosene, Kerosene Multiplayer) is on. The files follow the switches as soon as a
/// switch changes with the game closed, and again before every start, so a switch changed while
/// the game runs counts from the next start. The installers see every file under its own name.
internal sealed partial class Backend
{
    private const string OffSuffix = ".off";
    private string? modSwitchError;

    private static readonly string[] ModSwitchKeys = ["KeroseneOn", "KeroseneMultiOn", "MeritlineOn", "CoopOn", "Trainer"];

    private static bool ModSwitchKey(string key) => Array.IndexOf(ModSwitchKeys, key) >= 0;

    /// A mod file under its own name or switched off.
    private static bool ModFilePresent(string path) => File.Exists(path) || File.Exists(path + OffSuffix);

    private static string TrainerPlugin(string gameDirectory) => Path.Combine(gameDirectory, "shvi", "plugins", "trainer.asi");
    private static string CoopPlugin(string gameDirectory) => Path.Combine(gameDirectory, "shvi", "plugins", "story_probe.asi");

    /// Each switchable file and whether it should load with these settings.
    private IEnumerable<(string Path, bool On)> ModFiles(Settings s, string? gameDirectory)
    {
        // Kerosene Multiplayer is an addon of Kerosene's menu: it loads only with Kerosene on.
        bool kerosene = s.KeroseneOn && KeroseneInstalled;
        yield return (Path.Combine(KeroseneMods, "Kerosene.asi"), kerosene);
        yield return (Path.Combine(KeroseneMods, "Multi.asi"), !PreviewMode && kerosene && s.KeroseneMultiOn);
        yield return (Path.Combine(KeroseneMods, "ViceHook.dll"), kerosene);
        yield return (Path.Combine(MeritlineMods, "Achievements.dll"), s.MeritlineOn);
        if (gameDirectory is not null)
        {
            yield return (CoopPlugin(gameDirectory), s.CoopOn);
            yield return (TrainerPlugin(gameDirectory), s.Trainer);
        }
        if (PreviewMode) yield break;
        // The old separate First Person mod: Kerosene has first person itself now, so a copy an
        // earlier launcher installed never loads.
        yield return (Path.Combine(KeroseneMods, "first_person.asi"), false);
    }

    private string? GameDirectory() => GamePath() is { } game ? Path.GetDirectoryName(game) : null;

    /// Puts every installed mod's files where its switch says. Only with the game closed.
    private void ApplyModSwitches()
    {
        foreach (var (path, on) in ModFiles(settings, GameDirectory()).ToList())
            SetModFile(path, on);
    }

    /// Every mod file under its own name, for an installer.
    private void RestoreModFiles()
    {
        foreach (var (path, _) in ModFiles(settings, GameDirectory()).ToList())
            SetModFile(path, on: true);
    }

    private static void SetModFile(string path, bool on)
    {
        string off = path + OffSuffix;
        if (on)
        {
            if (!File.Exists(off)) return;
            // A file under its own name is the newer one (an install after the switch went off).
            if (File.Exists(path)) File.Delete(off);
            else File.Move(off, path);
        }
        else if (File.Exists(path)) File.Move(path, off, overwrite: true);
    }

    /// ApplyModSwitches when the game is closed; a failure is shown on the Mods page.
    private bool TryApplyModSwitches()
    {
        if (RunnerIsRunning()) return true;
        try
        {
            ApplyModSwitches();
            modSwitchError = null;
            return true;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            modSwitchError = "Could not switch a mod's files: " + e.Message;
            return false;
        }
    }

    /// Before an installer runs: its files under their own names. False (with the message) if not.
    private bool TryRestoreModFiles(out string? message)
    {
        try
        {
            RestoreModFiles();
            message = null;
            return true;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            message = "Could not prepare the mod's files: " + e.Message;
            return false;
        }
    }

    /// A mod card's line: the switch's state first when it is off.
    private string? ModSwitchText(bool installed, bool on, string name) =>
        modSwitchError is { } error && installed ? error
        : installed && !on ? $"Switched off: the game starts without {name}, as if it were not installed. Switch it on to load it at the next start."
        : null;
}
