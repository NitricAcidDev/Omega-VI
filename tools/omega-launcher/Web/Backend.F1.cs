using System.Text;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// The F1 rows kept outside the runner's settings file: the key bindings (bindings.ini). The
/// page sees them as BIND_<name>; they are read with the settings file every second, so a
/// change made in F1 shows here too.
internal sealed partial class Backend
{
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

    /// Omega: bindings.ini names that hold keys, not a switch.
    private static readonly HashSet<string> PreviewKeyBindings = new(StringComparer.OrdinalIgnoreCase)
    {
        "MoveUp", "MoveDown", "MoveLeft", "MoveRight", "Sprint", "RT", "LT", "A", "B", "X", "Y", "LB", "RB",
        "LS", "Crouch", "Block", "RS", "Focus", "Menu", "View", "DpadUp", "DpadDown", "DpadLeft", "DpadRight",
        "LookUp", "LookDown", "LookLeft", "LookRight",
    };

    private static bool F1FileKey(string key) => key.StartsWith("BIND_", StringComparison.Ordinal);

    private static string? TestFolder() =>
        Environment.GetEnvironmentVariable("OMEGA_LAUNCHER_DARNER_FILE") is { Length: > 0 } test ? Path.GetDirectoryName(Path.GetFullPath(test)) : null;

    private static string BindingsFile() => Path.Combine(ProfileRunnerSettings, "bindings.ini");

    /// The F1 values of bindings.ini, added to the settings file's.
    private static void AddF1Files(Dictionary<string, string> values)
    {
        foreach (string line in ReadLinesIfPresent(BindingsFile()) ?? [])
        {
            if (BindingLine(line) is not var (name, value)) continue;
            // The first line of a name counts, as in F1 (`Binds::value`).
            values["BIND_" + name] = value;
        }
    }

    /// A `name = value` line of bindings.ini (case aside, comments cut), by F1's name.
    private static (string Name, string Value)? BindingLine(string line)
    {
        string code = line.Split('#')[0];
        int eq = code.IndexOf('=');
        if (eq < 0) return null;
        string name = code[..eq].Trim();
        string? known = PreviewBindings.Keys.FirstOrDefault(n => n.Equals(name, StringComparison.OrdinalIgnoreCase) ||
            PreviewBindings[n].Contains(name, StringComparer.OrdinalIgnoreCase));
        return known is null ? null : (known, code[(eq + 1)..].Trim());
    }

    private void SetF1File(string key, string text)
    {
        if (text.Contains('\n') || text.Contains('\r')) throw new ArgumentException("A setting cannot hold a line break.");
        SetBinding(key["BIND_".Length..], text);
    }

    /// As F1's KEY BINDINGS: the name's first line replaced (others of it dropped), else added.
    private static void SetBinding(string name, string value)
    {
        string known = PreviewBindings.Keys.FirstOrDefault(n => n == name) ?? throw new ArgumentException("Unknown key binding " + name);
        if (RunnerIsRunning()) throw new InvalidOperationException("Use F1 while the game is running.");
        if (known == "VehicleAutoCenter" && value is not ("auto" or "on" or "off"))
            throw new ArgumentException("Unknown vehicle auto-center mode.");
        if (known == "SprintMode" && value is not ("console" or "tap" or "holda" or "click" or "hold"))
            throw new ArgumentException("Unknown sprint mode.");
        if (known == "FocusMode" && value is not ("toggle" or "hold"))
            throw new ArgumentException("Unknown focus key mode.");
        if (PreviewKeyBindings.Contains(known) &&
            !System.Text.RegularExpressions.Regex.IsMatch(value, @"\A[A-Za-z0-9 ,]{0,80}\z"))
            throw new ArgumentException("Keys are names such as C, Ctrl or Mouse4, separated by commas.");
        if (known is not ("AimSensitivity" or "Sensitivity" or "VehicleAutoCenter" or "SprintMode" or "FocusMode")
            && !PreviewKeyBindings.Contains(known) && value is not ("0" or "1"))
            throw new ArgumentException("Choose On or Off.");
        if (known is ("Sensitivity" or "AimSensitivity") && !(float.TryParse(value, System.Globalization.NumberStyles.Float, System.Globalization.CultureInfo.InvariantCulture, out float s) && s > 0 && float.IsFinite(s)))
            throw new ArgumentException("The mouse sensitivity is a number above 0.");
        string file = BindingsFile();
        if (!File.Exists(file))
            throw new InvalidOperationException("Start the game once to create its bindings.");
        string text = File.ReadAllText(file);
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

    /// Written beside it, then put in its place: the file is the old one or the new one.
    private static void WriteWhole(string file, string text)
    {
        string temp = file + ".omega-" + Environment.ProcessId + ".tmp";
        File.WriteAllText(temp, text, new UTF8Encoding(false));
        File.Move(temp, file, overwrite: true);
    }
}
