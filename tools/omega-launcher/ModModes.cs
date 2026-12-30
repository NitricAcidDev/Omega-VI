namespace OmegaLauncher;

/// Story and Sandbox switches for single mod files: the player's own mods and VISE's plugins and
/// scripts. Off for a mode renames the file to "&lt;name&gt;.off" before that mode starts, as the
/// Mods page's other switches do: every loader here goes by the file's extension (the runner
/// *.dll and *.asi, ViceHook and VISE *.asi, VISE's Luau *.luau), so it is never opened.
/// A file nobody switched has no choice stored and is left exactly as it is.
internal static class ModModes
{
    internal const string Off = ".off";
    /// VISE's own folder for plugins and scripts it does not load.
    private const string SetAside = ".disabled";

    /// A folder mods load from. Files named in Skip have a card of their own.
    internal sealed record Place(string Id, string Folder, string[] Extensions, string[] Skip);

    /// Aside: only in VISE's ".disabled" folder, so it loads in neither mode.
    internal sealed record Mod(Place Place, string Name, bool Story, bool Sandbox, bool Aside)
    {
        internal string Id => Place.Id + "/" + Name;
        internal string File => Path.Combine(Place.Folder, Name);
        internal bool In(bool sandbox) => sandbox ? Sandbox : Story;
    }

    internal static List<Mod> List(Place place, IReadOnlyDictionary<string, string>? choices)
    {
        // Read once: a file being switched meanwhile is not looked for a second time.
        var loadable = Names(place, place.Folder, "");
        var off = Names(place, place.Folder, Off);
        var aside = Names(place, Path.Combine(place.Folder, SetAside), "");
        return loadable.Union(off, StringComparer.OrdinalIgnoreCase).Union(aside, StringComparer.OrdinalIgnoreCase)
            .Order(StringComparer.OrdinalIgnoreCase)
            .Select(name =>
            {
                if (!loadable.Contains(name) && !off.Contains(name)) return new Mod(place, name, false, false, Aside: true);
                var (story, sandbox) = Choice(choices, place.Id + "/" + name) ?? (loadable.Contains(name), loadable.Contains(name));
                return new Mod(place, name, story, sandbox, Aside: false);
            }).ToList();
    }

    /// Puts each switched file where its choice for this mode says. Throws when one cannot be
    /// moved: the game must not start with a mod that is switched off.
    internal static void Apply(Place place, IReadOnlyDictionary<string, string>? choices, bool sandbox)
    {
        foreach (var mod in List(place, choices))
        {
            if (mod.Aside || Choice(choices, mod.Id) is null) continue;
            string off = mod.File + Off;
            // With both there, the file under its own name is the newer one.
            if (!mod.In(sandbox))
            {
                if (File.Exists(mod.File)) File.Move(mod.File, off, overwrite: true);
            }
            else if (!File.Exists(mod.File)) File.Move(off, mod.File);
        }
    }

    /// The choices after one switch. The other mode is stored as it was.
    internal static Dictionary<string, string> With(IReadOnlyDictionary<string, string>? choices, Mod mod, bool sandbox, bool on)
    {
        var next = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        foreach (var (id, choice) in choices ?? new Dictionary<string, string>()) next[id] = choice;
        next[mod.Id] = (sandbox ? mod.Story : on, sandbox ? on : mod.Sandbox) switch
        {
            (true, true) => "both",
            (true, false) => "story",
            (false, true) => "sandbox",
            _ => "off",
        };
        return next;
    }

    /// Takes a file out of VISE's ".disabled" folder, for a player switching it on here.
    internal static void TakeBack(Mod mod)
    {
        if (mod.Aside) File.Move(Path.Combine(mod.Place.Folder, SetAside, mod.Name), mod.File);
    }

    /// Whether a plugin is linked against ViceHook.dll, and so cannot load without it.
    internal static bool NeedsViceHook(Mod mod)
    {
        string file = File.Exists(mod.File) ? mod.File : mod.File + Off;
        if (!File.Exists(file)) return false;
        return System.Text.Encoding.Latin1.GetString(File.ReadAllBytes(file)).Contains("ViceHook.dll", StringComparison.OrdinalIgnoreCase);
    }

    private static (bool Story, bool Sandbox)? Choice(IReadOnlyDictionary<string, string>? choices, string id) =>
        choices?.FirstOrDefault(pair => pair.Key.Equals(id, StringComparison.OrdinalIgnoreCase)).Value switch
        {
            "both" => (true, true),
            "story" => (true, false),
            "sandbox" => (false, true),
            "off" => (false, false),
            _ => null,
        };

    private static HashSet<string> Names(Place place, string folder, string suffix)
    {
        var names = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        if (!Directory.Exists(folder)) return names;
        foreach (string file in Directory.EnumerateFiles(folder))
        {
            string name = Path.GetFileName(file);
            if (!name.EndsWith(suffix, StringComparison.OrdinalIgnoreCase)) continue;
            name = name[..^suffix.Length];
            if (place.Extensions.Contains(Path.GetExtension(name), StringComparer.OrdinalIgnoreCase) &&
                !place.Skip.Contains(name, StringComparer.OrdinalIgnoreCase)) names.Add(name);
        }
        return names;
    }
}
