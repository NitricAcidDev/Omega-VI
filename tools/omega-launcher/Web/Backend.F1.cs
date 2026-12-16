using System.Text;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// The F1 rows kept outside the runner's settings file: TOOLS' two folders (folders.txt
/// in the runner's default home, menu.rs `save_folders`) and the key bindings
/// (bindings.ini in the home in use, menu.rs `binds`). The page sees them as F1_HOME,
/// F1_CACHE and BIND_<name>; they are read with the settings file every second, so a
/// change made in F1 shows here too.
internal sealed partial class Backend
{
    /// The names of bindings.ini's lines, as F1 lists them (menu.rs `binds::ROWS`).
    private static readonly string[] BindingNames = ["MoveUp", "MoveDown", "MoveLeft", "MoveRight", "RT", "LT", "A", "B", "X", "Y",
        "LB", "RB", "LS", "RS", "Menu", "View", "DpadUp", "DpadDown", "DpadLeft", "DpadRight", "LookUp", "LookDown", "LookLeft", "LookRight", "Sensitivity"];

    private static readonly Dictionary<string, string[]> PreviewBindings = new(StringComparer.OrdinalIgnoreCase)
    {
        ["AimSensitivity"] = ["MouseSensitivity"],
        ["Sensitivity"] = [],
        ["InvertY"] = [],
        ["VehicleAutoCenter"] = ["vehicle_auto_center"],
        ["KeyboardDriving"] = ["keyboard_driving"],
        ["NativeActions"] = ["native_actions"],
        ["WheelWeaponSwitch"] = ["wheel_weapon_switch"],
        ["MenuMouse"] = [],
        // Omega: the rest of F1's Controls page, so the launcher and F1 show the same file.
        ["SprintMode"] = [],
        ["FocusMode"] = [],
        ["AutoPadLayout"] = ["auto_pad_layout"],
        ["MoveUp"] = [], ["MoveDown"] = [], ["MoveLeft"] = [], ["MoveRight"] = [],
        ["Sprint"] = [], ["RT"] = [], ["LT"] = [], ["A"] = [], ["B"] = [], ["X"] = [], ["Y"] = [],
        ["LB"] = [], ["RB"] = [], ["LS"] = [], ["Crouch"] = [], ["Block"] = [], ["RS"] = [], ["Focus"] = [],
        ["Menu"] = [], ["View"] = [], ["DpadUp"] = [], ["DpadDown"] = [], ["DpadLeft"] = [], ["DpadRight"] = [],
        ["LookUp"] = [], ["LookDown"] = [], ["LookLeft"] = [], ["LookRight"] = [],
    };

    /// Omega: Runner NG bindings.ini names that hold keys, not a switch.
    private static readonly HashSet<string> PreviewKeyBindings = new(StringComparer.OrdinalIgnoreCase)
    {
        "MoveUp", "MoveDown", "MoveLeft", "MoveRight", "Sprint", "RT", "LT", "A", "B", "X", "Y", "LB", "RB",
        "LS", "Crouch", "Block", "RS", "Focus", "Menu", "View", "DpadUp", "DpadDown", "DpadLeft", "DpadRight",
        "LookUp", "LookDown", "LookLeft", "LookRight",
    };

    /// What the runner writes the first time (the repository's bindings.ini).
    private const string DefaultBindings = """
        # Edit while the game is closed, or save for your next launch.
        # Multiple keys for one button are separated by commas. Mouse1 = left, Mouse2 = right.
        # A-Z, 0-9, named keys below, or Windows virtual key codes such as 0xA2.
        # WheelUp and WheelDown are the mouse wheel: each notch is one short press (about 70 ms,
        # 40 ms apart when queued), e.g. "DpadUp = Up, WheelUp". Bound to nothing by default.
        # Sensitivity is stick deflection per cursor pixel over an 8 ms polling interval.
        # LookUp, LookDown, LookLeft and LookRight push the right stick from keys (the mouse still
        # looks). I, J, K and L by default.
        Sensitivity = 0.135
        MoveUp = W
        MoveDown = S
        MoveLeft = A
        MoveRight = D
        RT = Mouse1
        LT = Mouse2
        A = Enter
        B = R, Backspace, C
        X = Space
        Y = F
        LB = Tab
        RB = Q
        LS = C
        Crouch = Ctrl
        Block = E
        RS = Mouse3
        Menu = Esc
        View = M
        DpadUp = Up
        DpadDown = Down
        DpadLeft = Left
        DpadRight = Right
        LookUp = I
        LookDown = K
        LookLeft = J
        LookRight = L
        Sprint = Shift
        SprintMode = console
        AutoPadLayout = 1
        Focus = CapsLock

        """;

    private static bool F1FileKey(string key) => key is "F1_HOME" or "F1_CACHE" || key.StartsWith("BIND_", StringComparison.Ordinal);

    private static string? TestFolder() =>
        Environment.GetEnvironmentVariable("OMEGA_LAUNCHER_DARNER_FILE") is { Length: > 0 } test ? Path.GetDirectoryName(Path.GetFullPath(test)) : null;

    private static string FoldersFile() => Path.Combine(TestFolder() ?? OmegaPaths.RunnerHome, "folders.txt");

    private static string BindingsFile() => Launcher.PreviewMode ? Path.Combine(ProfileRunnerSettings, "bindings.ini") : Path.Combine(Path.GetDirectoryName(Path.GetFullPath(SettingsPaths().File))!, "bindings.ini");

    /// The F1 values of folders.txt and bindings.ini, added to the settings file's.
    private static void AddF1Files(Dictionary<string, string> values)
    {
        if (!Launcher.PreviewMode)
        {
            var folders = ReadKeys(ReadLinesIfPresent(FoldersFile()) ?? []);
            values["F1_HOME"] = folders.GetValueOrDefault("DARNER_HOME", "");
            values["F1_CACHE"] = folders.GetValueOrDefault("DARNER_CACHE_DIR", "");
        }
        foreach (string line in ReadLinesIfPresent(BindingsFile()) ?? [])
        {
            if (BindingLine(line) is not var (name, value)) continue;
            // The first line of a name counts, as in F1 (`Binds::value`).
            if (Launcher.PreviewMode) values["BIND_" + name] = value;
            else values.TryAdd("BIND_" + name, value);
        }
    }

    /// A `name = value` line of bindings.ini (case aside, comments cut), by F1's name.
    private static (string Name, string Value)? BindingLine(string line)
    {
        string code = line.Split('#')[0];
        int eq = code.IndexOf('=');
        if (eq < 0) return null;
        string name = code[..eq].Trim();
        string? known = Launcher.PreviewMode
            ? PreviewBindings.Keys.FirstOrDefault(n => n.Equals(name, StringComparison.OrdinalIgnoreCase) ||
                PreviewBindings[n].Contains(name, StringComparer.OrdinalIgnoreCase))
            : BindingNames.FirstOrDefault(n => n.Equals(name, StringComparison.OrdinalIgnoreCase));
        return known is null ? null : (known, code[(eq + 1)..].Trim());
    }

    private void SetF1File(string key, string text)
    {
        if (text.Contains('\n') || text.Contains('\r')) throw new ArgumentException("A setting cannot hold a line break.");
        if (key.StartsWith("BIND_", StringComparison.Ordinal)) SetBinding(key["BIND_".Length..], text);
        else if (Launcher.PreviewMode) throw new ArgumentException("Use the Preview’s Folders tab.");
        else SaveFolder(key == "F1_HOME", text);
    }

    /// As F1's KEY BINDINGS: the name's first line replaced (others of it dropped), else added.
    private static void SetBinding(string name, string value)
    {
        string[] names = Launcher.PreviewMode ? [.. PreviewBindings.Keys] : BindingNames;
        string known = names.FirstOrDefault(n => n == name) ?? throw new ArgumentException("Unknown key binding " + name);
        if (Launcher.PreviewMode && RunnerIsRunning()) throw new InvalidOperationException("Use F1 while the game is running.");
        if (Launcher.PreviewMode && known == "VehicleAutoCenter" && value is not ("auto" or "on" or "off"))
            throw new ArgumentException("Unknown vehicle auto-center mode.");
        if (Launcher.PreviewMode && known == "SprintMode" && value is not ("console" or "tap" or "holda" or "click" or "hold"))
            throw new ArgumentException("Unknown sprint mode.");
        if (Launcher.PreviewMode && known == "FocusMode" && value is not ("toggle" or "hold"))
            throw new ArgumentException("Unknown focus key mode.");
        if (Launcher.PreviewMode && PreviewKeyBindings.Contains(known) &&
            !System.Text.RegularExpressions.Regex.IsMatch(value, @"\A[A-Za-z0-9 ,]{0,80}\z"))
            throw new ArgumentException("Keys are names such as C, Ctrl or Mouse4, separated by commas.");
        if (Launcher.PreviewMode && known is not ("AimSensitivity" or "Sensitivity" or "VehicleAutoCenter" or "SprintMode" or "FocusMode")
            && !PreviewKeyBindings.Contains(known) && value is not ("0" or "1"))
            throw new ArgumentException("Choose On or Off.");
        if (known is ("Sensitivity" or "AimSensitivity") && !(float.TryParse(value, System.Globalization.NumberStyles.Float, System.Globalization.CultureInfo.InvariantCulture, out float s) && s > 0 && float.IsFinite(s)))
            throw new ArgumentException("The mouse sensitivity is a number above 0.");
        string file = BindingsFile();
        if (Launcher.PreviewMode && !File.Exists(file))
            throw new InvalidOperationException("Start the Preview once to create its bindings.");
        string text = File.Exists(file) ? File.ReadAllText(file) : DefaultBindings.Replace("\n", "\r\n");
        string end = text.Contains("\r\n") ? "\r\n" : "\n";
        var lines = new List<string>();
        bool done = false;
        foreach (string line in text.Split('\n').Select(l => l.TrimEnd('\r')))
        {
            if (BindingLine(line) is var (n, _) && n == known)
            {
                if (!done) lines.Add($"{known} = {value}");
                done = true;
                continue;
            }
            lines.Add(line);
        }
        while (lines.Count > 0 && lines[^1].Length == 0) lines.RemoveAt(lines.Count - 1);
        if (!done) lines.Add($"{known} = {value}");
        WriteWhole(file, string.Join(end, lines) + end);
    }

    /// As F1's TOOLS rows (`save_folders`): the folder picked, and where the next start moves
    /// the files from (an earlier pick's, when no start has moved them yet, is kept).
    private void SaveFolder(bool home, string value)
    {
        string file = FoldersFile();
        var lines = new List<(string Key, string Value)>();
        foreach (string line in ReadLinesIfPresent(file) ?? [])
        {
            if (line.StartsWith('#')) continue;
            int eq = line.IndexOf('=');
            if (eq < 0) continue;
            string k = line[..eq].Trim();
            lines.RemoveAll(l => l.Key == k);
            lines.Add((k, line[(eq + 1)..].Trim()));
        }
        string Picked(string k) => lines.FirstOrDefault(l => l.Key == k).Value ?? "";
        string homeNow = Picked("DARNER_HOME") is { Length: > 0 } h ? h : TestFolder() ?? OmegaPaths.RunnerHome;
        string? cacheNow = Picked("DARNER_CACHE_DIR") is { Length: > 0 } c ? c
            : settings.CacheFolder is { Length: > 0 } lc ? lc
            : Directory.Exists(Path.Combine(homeNow, "cache")) ? Path.Combine(homeNow, "cache") : null;
        var (key, from, now) = home ? ("DARNER_HOME", "MOVE_HOME_FROM", homeNow) : ("DARNER_CACHE_DIR", "MOVE_CACHE_FROM", cacheNow);
        lines.RemoveAll(l => l.Key == key);
        lines.Add((key, value));
        if (now is not null && !lines.Any(l => l.Key == from)) lines.Add((from, now));
        // A cache in the runner's folder goes along when that folder moves.
        if (home && cacheNow is not null && !lines.Any(l => l.Key == "MOVE_CACHE_FROM")) lines.Add(("MOVE_CACHE_FROM", cacheNow));
        var text = new StringBuilder("# The folders picked in F1 (TOOLS). Empty: the default.\r\n");
        foreach (var (k, v) in lines) text.Append(k).Append('=').Append(v).Append("\r\n");
        Directory.CreateDirectory(Path.GetDirectoryName(file)!);
        WriteWhole(file, text.ToString());
    }

    /// Written beside it, then put in its place: the file is the old one or the new one.
    private static void WriteWhole(string file, string text)
    {
        string temp = file + ".omega-" + Environment.ProcessId + ".tmp";
        File.WriteAllText(temp, text, new UTF8Encoding(false));
        File.Move(temp, file, overwrite: true);
    }
}
