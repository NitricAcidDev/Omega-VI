namespace OmegaLauncher.Web;

/// The built-in quality presets, by frame rate and sharpness, and what a new installation starts with.
/// On an RTX card every one but Max FPS turns on Raw reflections, the Ray Reconstruction they need and
/// Omega's tuning, and Max FPS turns those off. Other cards cannot run Raw reflections: there only
/// Quality touches reflections, as before.
internal static class PicturePresets
{
    internal sealed record Preset(string Id, string Name, string Mode, string Textures, string Draw, string Density, bool Raw);

    internal const string QualityId = "high-quality";

    internal static readonly Preset[] All =
    [
        new("max-fps", "Max FPS", "performance", "1 level down", "50%", "40%", false),
        new("performance", "Performance", "balanced", "full", "70%", "50%", true),
        new("balanced", "Balanced", "quality", "full", "80%", "75%", true),
        new(QualityId, "Quality", "quality", "full", "100%", "100%", true),
    ];

    internal static Preset? Find(string? id) => All.FirstOrDefault(preset => preset.Id == id);

    /// Omega's tuning of the title's own reflection filter. Raw reflections have no such filter, so
    /// this acts where they are off or ended early.
    internal static readonly (string Key, string On, string Off)[] FilterTuning =
    [
        ("OMEGA_ENV_OMEGA_RT_DENOISE", "1", "0"),
        // Keeps the title's roughness floor; the length itself is the next row's.
        ("OMEGA_ENV_OMEGA_RT_DENOISE_HISTORY", "1", "0"),
        ("OMEGA_ENV_OMEGA_RT_DENOISE_RAMP", "2", ""),
        ("OMEGA_ENV_LARP_RR_MIRROR_BIAS", "0.6", ""),
    ];

    /// Omega's graphics defaults: water reflections, sun shadows, indirect light and screen-space
    /// samples, each only where the player's own row is on Default. Empty is the runner's on.
    internal static readonly (string Key, string On, string Off)[] GraphicsDefaults =
    [
        ("OMEGA_ENV_OMEGA_REFLECTION_DEFAULTS", "", "0"),
        ("OMEGA_ENV_OMEGA_SUN_SHADOWS", "", "0"),
        ("OMEGA_ENV_OMEGA_GI_MEDIUM", "", "0"),
        ("OMEGA_ENV_OMEGA_SSR_SAMPLES", "", "0"),
    ];

    internal static readonly (string Key, string On, string Off)[] Tuning = [.. FilterTuning, .. GraphicsDefaults];

    internal static readonly string[] ModelKeys = ["ray_reconstruction", "raw_reflections"];

    /// The rows that make a preset what it is.
    internal static Dictionary<string, string> Graphics(Preset preset, bool rtx, bool rayRegen)
    {
        var rows = new Dictionary<string, string>(StringComparer.Ordinal)
        {
            // An empty upscaler is the runner's own choice: DLSS where the card has it, else FSR.
            ["upscaler"] = "", ["upscaler_mode"] = preset.Mode, ["texture_detail"] = preset.Textures,
            ["draw_scale"] = preset.Draw, ["lod_scale"] = "", ["crowd_density"] = preset.Density,
            ["traffic_density"] = preset.Density, ["frame_generation"] = "2x",
        };
        if (rtx)
            foreach (string key in ModelKeys) rows[key] = preset.Raw ? "on" : "off";
        else if (rayRegen)
            rows["ray_regeneration"] = preset.Raw ? "on" : "off";
        return rows;
    }

    /// The rows that make a preset what it is.
    internal static Dictionary<string, string> Graphics(Preset preset, bool rtx) => Graphics(preset, rtx, false);

    /// The reflection rows that go with a preset; `from` is the preset chosen before it.
    internal static (Dictionary<string, string> Graphics, Dictionary<string, string> Tuning) Reflections(
        Preset preset, string? from, bool rtx, bool rayRegen = false)
    {
        var graphics = new Dictionary<string, string>(StringComparer.Ordinal);
        var tuning = new Dictionary<string, string>(StringComparer.Ordinal);
        if (rtx)
            foreach (var row in Tuning) tuning[row.Key] = preset.Raw ? row.On : row.Off;
        else if (rayRegen)
            graphics["ray_regeneration"] = preset.Raw ? "on" : "off";
        else if (preset.Id == QualityId || from == QualityId)
        {
            bool quality = preset.Id == QualityId;
            foreach (var row in FilterTuning) tuning[row.Key] = quality ? row.On : row.Off;
            graphics["ray_reconstruction"] = quality ? "on" : "off";
        }
        return (graphics, tuning);
    }

    /// Whether the card's name is one that has DLSS Ray Reconstruction, which Raw reflections need.
    internal static bool IsRtx(string? name) =>
        name is not null && name.Contains("NVIDIA", StringComparison.OrdinalIgnoreCase) &&
        name.Split([' ', '\t'], StringSplitOptions.RemoveEmptyEntries).Contains("RTX", StringComparer.OrdinalIgnoreCase);

    /// Whether the card's name is a Radeon RX 9000, which FSR Ray Regeneration needs.
    internal static bool IsRayRegen(string? name)
    {
        if (name is null) return false;
        if (!name.Contains("AMD", StringComparison.OrdinalIgnoreCase) &&
            !name.Contains("Radeon", StringComparison.OrdinalIgnoreCase)) return false;
        var parts = name.Split([' ', '\t'], StringSplitOptions.RemoveEmptyEntries);
        for (int i = 0; i < parts.Length; i++)
        {
            string part = parts[i];
            if (part.Equals("RX", StringComparison.OrdinalIgnoreCase) && i + 1 < parts.Length)
                part = parts[i + 1];
            else if (part.StartsWith("RX", StringComparison.OrdinalIgnoreCase) && part.Length > 2)
                part = part[2..];
            else continue;
            if (part.Length >= 4 && part[0] == '9' && part.Take(4).All(char.IsAsciiDigit)) return true;
        }
        return false;
    }
}
