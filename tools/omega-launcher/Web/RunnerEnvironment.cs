using System.Diagnostics;

namespace OmegaLauncher.Web;

/// Launch-time runner settings selected in the launcher.
internal static class RunnerEnvironment
{
    // Only sizes in the runner's resolution picker. Leave ordinary displays on the title's default.
    internal static string WideOutput((int Width, int Height)? monitor)
    {
        if (monitor is not { } size || size.Width <= 0 || size.Height <= 0) return "";
        double aspect = (double)size.Width / size.Height;
        if (aspect < 2.2) return "";
        if (aspect >= 3.4) return size.Height >= 1440 ? "5120x1440" : "3840x1080";
        return size.Height switch
        {
            >= 2160 => "5120x2160",
            >= 1600 => "3840x1600",
            >= 1440 => "3440x1440",
            _ => "2560x1080",
        };
    }

    internal static string OutputResolution(string selected, string[] choices, bool fillWideScreens,
        Func<(int Width, int Height)?> gameMonitor, bool benchmark = false)
    {
        // Custom and A/B benchmarks inherit the picker verbatim. PortWatch sets its own size later.
        if (selected.Length != 0 || !fillWideScreens || benchmark) return selected;
        string wide = WideOutput(gameMonitor());
        return choices.Contains(wide, StringComparer.Ordinal) ? wide : "";
    }

    internal static bool IsDisplay(string display) =>
        display == "primary" ||
        (display.Length is > 11 and <= 128 && !display.Any(char.IsControl) &&
            (display.StartsWith(@"\\?\DISPLAY#", StringComparison.OrdinalIgnoreCase) ||
             (display.StartsWith(@"\\.\DISPLAY", StringComparison.OrdinalIgnoreCase) &&
              display.AsSpan(11).IndexOfAnyExceptInRange('0', '9') < 0)));

    internal static void Apply(ProcessStartInfo start, IReadOnlyDictionary<string, string> values)
    {
        const string prefix = "OMEGA_ENV_";
        if (!values.ContainsKey(prefix + "OMEGA_SIMULATION_STEP") && !start.Environment.ContainsKey("OMEGA_SIMULATION_STEP"))
            start.Environment["OMEGA_SIMULATION_STEP"] = "0";
        foreach (var (key, value) in values)
        {
            if (!key.StartsWith(prefix, StringComparison.Ordinal) || value.Length > 64) continue;
            string name = key[prefix.Length..];
            bool allowed = name.StartsWith("OMEGA_", StringComparison.Ordinal) ||
                name.StartsWith("LARP_", StringComparison.Ordinal) || name.StartsWith(LegacyNames.OldEnvironmentPrefix, StringComparison.Ordinal);
            if (!allowed || !name.All(c => c is (>= 'A' and <= 'Z') or (>= '0' and <= '9') or '_')) continue;
            if (!value.All(c => char.IsLetterOrDigit(c) || c is '_' or '-' or '.')) continue;
            // An explicitly selected runner default must also clear an inherited override.
            if (value.Length == 0) start.Environment.Remove(name);
            else start.Environment[name] = value;
        }
        // SafeExit is no longer a default mod. Older runners still carry it and load it unless this
        // is 0, whatever an earlier launcher saved.
        start.Environment["OMEGA_SAFE_EXIT"] = "0";
        // Display paths contain punctuation that must never be allowed for other switches.
        if (values.TryGetValue("OMEGA_GAME_DISPLAY", out var display))
        {
            if (IsDisplay(display)) start.Environment["LARP_DISPLAY"] = display;
            else start.Environment.Remove("LARP_DISPLAY");
        }
        // Steadier sound. Values set by hand in the environment win.
        if (values.GetValueOrDefault("OMEGA_STEADIER_SOUND") == "1")
        {
            start.Environment.TryAdd("LARP_AUDIO_BUFFER_MS", "150");
            start.Environment.TryAdd("LARP_AUDIO_MMCSS", "1");
        }
        // Match the runner's store IDs; never inherit a stale ownership selection.
        var owned = new List<string>();
        if (values.GetValueOrDefault("OMEGA_OWN_ULTIMATE_EDITION") == "1") owned.Add("9PN4LLBR8RCH");
        if (values.GetValueOrDefault("OMEGA_OWN_VICE_CITY_PACK") == "1") owned.Add("9PLVSSH8849X");
        if (owned.Count == 0) start.Environment.Remove("LARP_OWNED");
        else start.Environment["LARP_OWNED"] = string.Join(',', owned);
    }
}
