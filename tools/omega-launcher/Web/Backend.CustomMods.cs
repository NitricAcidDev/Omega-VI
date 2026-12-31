using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// The Story and Sandbox switches of the player's own mods and of VISE's plugins and scripts
/// (ModModes.cs). The choices are kept in settings.json as ModModes.
internal sealed partial class Backend
{
    private static string CustomModsFolder => ModFolders.Resolve("custom");

    private static readonly string[] ModLibraries = [".asi", ".dll"];

    /// The mods folder holds the mods with their own cards and any the player put beside them,
    /// which load with or without Load custom mods.
    private static ModModes.Place LooseMods => new("mods", KeroseneMods, ModLibraries,
        ["Kerosene.asi", "Multi.asi", "ViceHook.dll", "Achievements.dll", BenchSpots.Plugin]);

    private static ModModes.Place CustomMods => new("custom", CustomModsFolder, ModLibraries, []);

    /// VISE's folders. The runner itself loads what is in "mods", which is beside it with VISE.
    private static ModModes.Place[] ViseMods =>
    [
        new("vise/plugins", Path.Combine(ViseUser, "plugins"), [".asi"], []),
        new("vise/scripts", Path.Combine(ViseUser, "scripts"), [".luau"], []),
        new("vise/mods", Path.Combine(ViseUser, "mods"), ModLibraries, []),
    ];

    private static ModModes.Place[] ModPlaces => [LooseMods, CustomMods, .. ViseMods];

    private object ModList(params ModModes.Place[] places)
    {
        try
        {
            return new
            {
                items = places.SelectMany(place => ModModes.List(place, settings.ModModes)).Select(mod => new
                {
                    id = mod.Id,
                    name = mod.Name,
                    story = mod.Story,
                    sandbox = mod.Sandbox,
                    // False while the card's own Load switch keeps the whole folder out.
                    loads = mod.Place.Id == "mods" || (mod.Place.Id == "custom" ? settings.CustomModsOn : settings.ViseOn),
                    note = mod.Aside ? "Switched off in VISE"
                        : mod.Place.Id == "mods" ? "In the mods folder"
                        : mod.Place.Id == "vise/plugins" && File.Exists(Path.Combine(ViseBundle, "plugins", mod.Name)) ? "Part of VISE"
                        : mod.Place.Id == "vise/scripts" ? "Script" : "",
                }).ToArray(),
                error = "",
            };
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            return new { items = Array.Empty<object>(), error = "Could not read the mods. " + error.Message };
        }
    }

    private object CustomModsState() => ModList(LooseMods, CustomMods);

    /// One switch from the page. The files follow now with the game closed, else at the next start.
    private object? SetModMode(string id, bool sandbox, bool on)
    {
        try
        {
            var mod = ModPlaces.SelectMany(place => ModModes.List(place, settings.ModModes)).FirstOrDefault(mod => mod.Id == id);
            if (mod is null) return new { toast = "That mod is not there any more." };
            if (mod.Aside && on)
            {
                if (RunnerIsRunning()) return new { toast = $"Close the game before switching on {mod.Name}." };
                ModModes.TakeBack(mod);
            }
            settings = settings with { ModModes = ModModes.With(settings.ModModes, mod, sandbox, on) };
            SaveSettings();
            return TryApplyModSwitches() ? null : new { toast = modSwitchError };
        }
        finally { PushState(); }
    }

    /// Whether a mod that loads in this mode needs ViceHook, which otherwise goes with Kerosene.
    private bool OwnModNeedsViceHook(bool sandbox) =>
        (settings.CustomModsOn ? new[] { LooseMods, CustomMods } : [LooseMods])
        .SelectMany(place => ModModes.List(place, settings.ModModes))
        .Any(mod => mod.In(sandbox) && ModModes.NeedsViceHook(mod));
}
