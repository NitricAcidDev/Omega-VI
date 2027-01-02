using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// The Mods page's on/off switches for installed mods. Story and Sandbox select Kerosene independently.
/// Off renames the mod's loadable file to
/// "<name>.off": the runner loads only *.dll from its mods folder, ViceHook only *.asi there and
/// ScriptHook VI only shvi\plugins\*.asi, so an off mod loads nothing, while its files and its own
/// settings stay where they are. ViceHook.dll itself goes off when none of the mods it loads
/// (Kerosene, Kerosene Multiplayer) is on and no mod of the player's own that loads needs it
/// (Backend.CustomMods.cs, with the switches of single files). The files follow the switches as soon as a
/// switch changes with the game closed, and again before every start, so a switch changed while
/// the game runs counts from the next start. The installers see every file under its own name.
internal sealed partial class Backend
{
    private const string OffSuffix = ".off";
    private string? modSwitchError;

    private static readonly string[] ModSwitchKeys = ["KeroseneOn", "KeroseneSandboxOn", "KeroseneMultiOn", "MeritlineOn", "RevivedMpOn", "ViseOn"];

    private static bool ModSwitchKey(string key) => Array.IndexOf(ModSwitchKeys, key) >= 0;

    /// A mod file under its own name or switched off.
    private static bool ModFilePresent(string path) => File.Exists(path) || File.Exists(path + OffSuffix);

    private static string CoopPlugin(string gameDirectory) => Path.Combine(gameDirectory, "shvi", "plugins", "story_probe.asi");

    /// Each switchable file and whether it should load with these settings.
    private IEnumerable<(string Path, bool On)> ModFiles(Settings s, string? gameDirectory, bool soloSandbox = false)
    {
        // The old Kerosene MP addon is retired: a copy left on disk never loads.
        bool kerosene = (soloSandbox ? s.KeroseneSandboxOn ?? s.KeroseneOn : s.KeroseneOn) && KeroseneInstalled;
        yield return (Path.Combine(KeroseneMods, "Kerosene.asi"), kerosene);
        yield return (Path.Combine(KeroseneMods, "Multi.asi"), false);
        yield return (Path.Combine(KeroseneMods, "ViceHook.dll"), kerosene || OwnModNeedsViceHook(soloSandbox));
        yield return (Path.Combine(MeritlineMods, "Achievements.dll"), s.MeritlineOn);
        if (gameDirectory is not null)
        {
            yield return (CoopPlugin(gameDirectory), false);
        }
    }

    private string? GameDirectory() => GamePath() is { } game ? Path.GetDirectoryName(game) : null;

    private string? ThisTitleDirectory() =>
        GamePath() is { } game && GameFolder.IsThisTitle(game, GameExe) ? Path.GetDirectoryName(game) : null;

    /// One-time migration of the shared Kerosene hotkeys. Omega owns F5 for
    /// first person; Kerosene uses F4 for its menu, Page Up for noclip (its auto key F11 is the
    /// runner's fullscreen) and has no first-person key.
    private void ApplyKeroseneKeyDefaults()
    {
        if (!ModFilePresent(Path.Combine(KeroseneMods, "Kerosene.asi"))) return;

        string directory = Path.Combine(KeroseneMods, "Kerosene");
        string marker = Path.Combine(directory, "omega-keys-3");
        if (File.Exists(marker)) return;

        Directory.CreateDirectory(directory);
        string ini = Path.Combine(directory, "settings.ini");
        List<string> lines = File.Exists(ini) ? File.ReadAllLines(ini).ToList() : new();
        MigrateIniDefault(lines, "menu_key", "F4", "F5", "auto");
        MigrateIniDefault(lines, "noclip_key", "Page Up", "F11", "auto");
        MigrateIniDefault(lines, "first_person_key", "none", "F6", "auto");

        string pending = ini + ".omega-tmp";
        File.WriteAllLines(pending, lines);
        File.Move(pending, ini, overwrite: true);
        File.WriteAllText(marker, string.Empty);
    }

    private static void SetIniValue(List<string> lines, string key, string value)
    {
        int first = -1;
        for (int i = 0; i < lines.Count; i++)
        {
            int equals = lines[i].IndexOf('=');
            if (equals < 0 || !lines[i][..equals].Trim().Equals(key, StringComparison.OrdinalIgnoreCase)) continue;
            if (first < 0)
            {
                first = i;
                lines[i] = $"{key}={value}";
            }
            else lines.RemoveAt(i--);
        }
        if (first < 0) lines.Add($"{key}={value}");
    }

    private static void MigrateIniDefault(List<string> lines, string key, string value, params string[] previousDefaults)
    {
        string? current = lines.Select(line =>
        {
            int equals = line.IndexOf('=');
            return equals >= 0 && line[..equals].Trim().Equals(key, StringComparison.OrdinalIgnoreCase)
                ? line[(equals + 1)..].Trim()
                : null;
        }).FirstOrDefault(item => item is not null);
        if (current is null || previousDefaults.Contains(current, StringComparer.OrdinalIgnoreCase))
            SetIniValue(lines, key, value);
    }

    /// Puts every installed mod's files where its switch says. Only with the game closed.
    private void ApplyModSwitches(bool soloSandbox)
    {
        ApplyKeroseneKeyDefaults();
        foreach (var (path, on) in ModFiles(settings, ThisTitleDirectory(), soloSandbox).ToList())
            SetModFile(path, on);
        if (BenchSpotsInstalled)
            BenchSpots.Sync(KeroseneMods, BenchSpotSource(), KeroseneInstalled, File.Exists(Path.Combine(KeroseneMods, "Kerosene.asi")));
        foreach (var place in ModPlaces) ModModes.Apply(place, settings.ModModes, soloSandbox);
    }

    /// Every mod file under its own name, for an installer.
    private void RestoreModFiles()
    {
        foreach (var (path, _) in ModFiles(settings, ThisTitleDirectory()).ToList())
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
    private bool TryApplyModSwitches(bool soloSandbox = false)
    {
        if (RunnerIsRunning()) return true;
        try
        {
            ApplyModSwitches(soloSandbox);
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
