using System.Text.Json;
using System.Text.Json.Nodes;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private sealed record QualityPreset(string Id, string Name, Dictionary<string, string> Graphics,
        Dictionary<string, string> Tuning);

    // Picture presets by frame rate and sharpness. They set the upscaler, textures, draw distance,
    // crowds, traffic and 2x frame generation. Quality also turns on the reflection tweaks
    // (QualityReflections) and Ray Reconstruction; the others leave reflections and models alone.
    private static readonly (string Id, string Name, string Mode, string Textures, string Draw, string Density)[] PicturePresets =
    [
        ("max-fps", "Max FPS", "performance", "1 level down", "50%", "40%"),
        ("performance", "Performance", "balanced", "full", "70%", "50%"),
        ("balanced", "Balanced", "quality", "full", "80%", "75%"),
        ("high-quality", "Quality", "quality", "full", "100%", "100%"),
    ];

    private const string QualityPresetId = "high-quality";

    /// What Quality sets for reflections, and what leaving it for another built-in preset
    /// puts back: a short history and a current-color bias on chrome against streaks.
    private static readonly (string Key, string Quality, string Off)[] QualityReflections =
    [
        ("OMEGA_ENV_OMEGA_RT_DENOISE", "1", "0"),
        // Keeps the title's roughness floor; the length itself is the next row's.
        ("OMEGA_ENV_OMEGA_RT_DENOISE_HISTORY", "1", "0"),
        ("OMEGA_ENV_OMEGA_RT_DENOISE_RAMP", "2", ""),
        ("OMEGA_ENV_LARP_RR_MIRROR_BIAS", "0.6", ""),
    ];

    private static Dictionary<string, string> PicturePresetGraphics(string mode, string textures, string draw, string density) =>
        new(StringComparer.Ordinal)
        {
            // An empty upscaler is the runner's own choice: DLSS where the card has it, else FSR.
            ["upscaler"] = "", ["upscaler_mode"] = mode, ["texture_detail"] = textures,
            ["draw_scale"] = draw, ["lod_scale"] = "", ["crowd_density"] = density, ["traffic_density"] = density,
            ["frame_generation"] = "2x",
        };

    private static string QualityPresetFile => Path.Combine(StateDir, "quality-presets.json");
    private static string CustomMixFile => Path.Combine(StateDir, "quality-custom.json");

    private static readonly string[] ReflectionPresetKeys =
    [
        "OMEGA_ENV_OMEGA_REFLECTION_DEFAULTS",
        "OMEGA_ENV_OMEGA_RT_DENOISE",
        "OMEGA_ENV_OMEGA_RT_DENOISE_HISTORY",
        "OMEGA_ENV_OMEGA_RT_DENOISE_RAMP",
        "OMEGA_ENV_LARP_RR_MIRROR_BIAS",
        "OMEGA_ENV_OMEGA_FULL_RES_REFLECTIONS",
        "OMEGA_ENV_OMEGA_THIN_PROBES",
        "OMEGA_ENV_OMEGA_SUN_SHADOWS",
        "OMEGA_ENV_OMEGA_GI_MEDIUM",
        "OMEGA_ENV_OMEGA_SSR_SAMPLES",
    ];

    private static readonly string[] DefaultOffModels = ["ray_reconstruction", "neural_rendering"];
    private const string DefaultSelection = "default";

    private static Dictionary<string, string> AutomaticReflectionQuality() => new(StringComparer.Ordinal)
    {
        ["reflection_quality"] = "", ["mirror_quality"] = "", ["global_illumination_quality"] = "",
        ["rt_directional_shadows"] = "", ["directional_screen_space_shadow_quality"] = "",
        ["ssro_sample_count"] = "",
        ["water_reflection_res_x"] = "", ["water_reflection_res_y"] = "", ["water_reflection_ssr"] = "",
    };

    private static readonly string[] QualityTuningKeys =
    [
        .. ReflectionPresetKeys,
        "OMEGA_ENV_LARP_PINGPONG_EXCHANGE", "OMEGA_ENV_LARP_RR_PRESET",
    ];

    private static List<QualityPreset> ReadQualityPresets() =>
        !File.Exists(QualityPresetFile) ? [] :
        JsonSerializer.Deserialize<List<QualityPreset>>(File.ReadAllText(QualityPresetFile)) ?? [];

    private const string QualitySelectionKey = "OMEGA_QUALITY_PRESET";

    /// A new installation starts with the title's own reflection settings and with Omega's
    /// reflection tuning, Ray Reconstruction and Neural Rendering off. It is not a listed preset.
    private void InitializeDefaultSettings()
    {
        if (!string.IsNullOrEmpty(fileValues.GetValueOrDefault(QualitySelectionKey)) ||
            QualityTuningKeys.Any(key => !string.IsNullOrEmpty(fileValues.GetValueOrDefault(key))) ||
            File.Exists(QualityPresetFile) || launchPending || installingRunner || RunnerIsRunning()) return;

        var catalog = PreviewCatalog(PreviewRunnerExe());
        var graphics = AutomaticReflectionQuality();
        if (!DefaultOffModels.All(key => catalog.Any(row => row.Key == key && row.Choices.Contains("off"))) ||
            catalog.Any(row => row.Value.Length != 0 &&
                (graphics.ContainsKey(row.Key) || DefaultOffModels.Contains(row.Key)))) return;

        foreach (string key in DefaultOffModels) graphics[key] = "off";
        var tuning = ReflectionPresetKeys.ToDictionary(key => key, _ => "0", StringComparer.Ordinal);
        tuning.Add(QualitySelectionKey, DefaultSelection);
        ApplySavedGraphics(catalog, graphics, tuning);
    }

    private object QualityPresetState()
    {
        InitializeDefaultSettings();
        var rows = PreviewCatalog(PreviewRunnerExe()).Where(PresetGraphicsKey).ToArray();
        var presets = ReadQualityPresets();
        var active = ActiveQualityPreset(rows, presets);
        bool canRestore = HasTierSelection() &&
            QualityRestore.Read(CustomMixFile)?.Restore(TierValues(rows)).Count > 0;
        return new { active, canRestore, presets = presets.Select(preset => new { preset.Id, preset.Name }).ToArray() };
    }

    private bool HasTierSelection() =>
        PicturePresets.Any(item => item.Id == fileValues.GetValueOrDefault(QualitySelectionKey));

    private string ActiveQualityPreset(PreviewSetting[] rows, List<QualityPreset> presets)
    {
        string rt = PreviewRt;
        string? selected = fileValues.GetValueOrDefault(QualitySelectionKey);
        bool Matches(QualityPreset preset) =>
            rows.Length != 0 &&
            (!preset.Graphics.TryGetValue("preview_rt", out var savedRt) || savedRt == rt) &&
            rows.All(row => !preset.Graphics.TryGetValue(row.Key, out var value) || value == row.Value) &&
            QualityTuningKeys.All(key => !preset.Tuning.TryGetValue(key, out var value) ||
                ReflectionTuning.Saved(key, value) == ReflectionTuning.Current(key, fileValues.GetValueOrDefault(key)));

        string active;
        if (PicturePresets.FirstOrDefault(preset => preset.Id == selected) is { Id: not null } picture)
        {
            // Frame generation can be changed on its own without leaving the preset.
            var wanted = PicturePresetGraphics(picture.Mode, picture.Textures, picture.Draw, picture.Density);
            active = rows.All(row => row.Key == "frame_generation" ||
                !wanted.TryGetValue(row.Key, out var value) || value == row.Value) ? picture.Id : "current";
        }
        else if (!string.IsNullOrEmpty(selected))
            active = presets.Any(preset => preset.Id == selected && Matches(preset)) ? selected : "current";
        else
        {
            // Older launchers did not record which preset they applied.
            var matches = presets.Where(Matches).Take(2).ToArray();
            active = matches.Length == 1 ? matches[0].Id : "current";
        }
        return active;
    }

    private Dictionary<string, string> TierValues(PreviewSetting[] catalog)
    {
        var keys = PicturePresetGraphics("", "", "", "");
        keys["ray_reconstruction"] = "";
        var values = catalog.Where(row => keys.ContainsKey(row.Key))
            .ToDictionary(row => row.Key, row => row.Value, StringComparer.Ordinal);
        foreach (var row in QualityReflections)
            values[row.Key] = ReflectionTuning.Current(row.Key, fileValues.GetValueOrDefault(row.Key));
        return values;
    }

    private static bool PresetGraphicsKey(PreviewSetting row) =>
        row.Key is not ("discord_presence" or "stats_transparency" or "panel_scale" or "first_person" or "first_person_fov" or "rain_fix");

    private void RequirePresetIdle()
    {
        if (RunnerIsRunning() || launchPending || installingRunner)
            throw new InvalidOperationException("Close the game before changing quality presets.");
    }

    private object SaveQualityPreset(JsonObject args)
    {
        RequirePresetIdle();
        string name = Str(args, "name").Trim();
        if (name.Length is < 1 or > 40 || name.Any(char.IsControl))
            throw new ArgumentException("Enter a preset name of 1 to 40 characters.");
        if (PicturePresets.Any(preset => name.Equals(preset.Name, StringComparison.OrdinalIgnoreCase)))
            throw new ArgumentException("Choose a different name from the built-in presets.");
        var presets = ReadQualityPresets();
        if (presets.Any(preset => preset.Name.Equals(name, StringComparison.OrdinalIgnoreCase)))
            throw new ArgumentException("A preset with that name already exists.");
        RequirePresetRoom(presets);

        var catalog = PreviewCatalog(PreviewRunnerExe());
        if (catalog.Length == 0)
            throw new InvalidOperationException("Install the runner before saving a graphics preset.");
        var (graphics, tuning) = CurrentPresetValues(catalog);
        var preset = new QualityPreset(Guid.NewGuid().ToString("N"), name, graphics, tuning);
        presets.Add(preset);
        WritePreviewFile(QualityPresetFile, [JsonSerializer.Serialize(presets)]);
        return new { preset.Id, toast = $"Saved {name}." };
    }

    private (Dictionary<string, string> Graphics, Dictionary<string, string> Tuning) CurrentPresetValues(PreviewSetting[] catalog)
    {
        var graphics = catalog.Where(PresetGraphicsKey).ToDictionary(row => row.Key, row => row.Value, StringComparer.Ordinal);
        graphics["preview_rt"] = PreviewRt;
        var tuning = QualityTuningKeys.ToDictionary(key => key,
            key => ReflectionTuning.Current(key, fileValues.GetValueOrDefault(key)), StringComparer.Ordinal);
        return (graphics, tuning);
    }

    private static void RequirePresetRoom(List<QualityPreset> presets)
    {
        if (presets.Count >= 32)
            throw new ArgumentException("Remove a saved preset before adding another.");
    }

    private static object RemoveQualityPreset(JsonObject args)
    {
        var presets = ReadQualityPresets();
        string id = Str(args, "id");
        var preset = presets.Find(item => item.Id == id) ??
            throw new ArgumentException("That saved preset is unavailable.");
        presets.Remove(preset);
        WritePreviewFile(QualityPresetFile, [JsonSerializer.Serialize(presets)]);
        return new { toast = $"Removed {preset.Name}.", qualityPresetsChanged = true };
    }

    private object ApplyQualityPreset(JsonObject args)
    {
        RequirePresetIdle();
        string name = ApplyQualityPreset(Str(args, "id"), PreviewCatalog(PreviewRunnerExe()));
        window.Emit("values", Values());
        PushState();
        return new { toast = $"Applied {name} for the next launch." };
    }

    private string ApplyQualityPreset(string id, PreviewSetting[] catalog)
    {
        string name;
        Dictionary<string, string> tuning;
        Dictionary<string, string> graphics;
        if (id == "restore-custom")
        {
            var restore = HasTierSelection() ? QualityRestore.Read(CustomMixFile)?.Restore(TierValues(catalog)) : null;
            if (restore is not { Count: > 0 }) throw new InvalidOperationException("No custom settings to restore.");
            tuning = new(StringComparer.Ordinal) { [QualitySelectionKey] = "current" };
            foreach (var row in QualityReflections)
            {
                if (!restore.Remove(row.Key, out var value)) continue;
                if (value.Length > 64 || !value.All(c => char.IsAsciiLetterOrDigit(c) || c is '_' or '-' or '.'))
                    throw new ArgumentException("The saved custom settings contain an invalid value.");
                tuning[row.Key] = value;
            }
            ApplySavedGraphics(catalog, restore, tuning);
            return "custom settings";
        }
        if (PicturePresets.FirstOrDefault(item => item.Id == id) is { Id: not null } picture)
        {
            name = picture.Name;
            tuning = new(StringComparer.Ordinal) { [QualitySelectionKey] = id };
            var wanted = PicturePresetGraphics(picture.Mode, picture.Textures, picture.Draw, picture.Density);
            bool quality = id == QualityPresetId;
            if (quality || fileValues.GetValueOrDefault(QualitySelectionKey) == QualityPresetId)
            {
                foreach (var row in QualityReflections) tuning[row.Key] = quality ? row.Quality : row.Off;
                wanted["ray_reconstruction"] = quality ? "on" : "off";
            }
            var previous = HasTierSelection() ? QualityRestore.Read(CustomMixFile) : null;
            var applying = new Dictionary<string, string>(wanted, StringComparer.Ordinal);
            foreach (var row in tuning) applying[row.Key] = row.Value;
            var mix = QualityRestore.Capture(previous, TierValues(catalog), applying);
            ApplySavedGraphics(catalog, wanted, tuning, mix);
            return name;
        }
        else
        {
            var preset = ReadQualityPresets().Find(item => item.Id == id) ??
                throw new ArgumentException("That saved preset is unavailable.");
            name = preset.Name;
            tuning = QualityTuningKeys.Where(preset.Tuning.ContainsKey).ToDictionary(
                key => key, key => ReflectionTuning.Saved(key, preset.Tuning[key]), StringComparer.Ordinal);
            if (tuning.Values.Any(value => value.Length > 64 ||
                    !value.All(c => char.IsAsciiLetterOrDigit(c) || c is '_' or '-' or '.')))
                throw new ArgumentException("This preset contains an invalid graphics value.");
            graphics = new(preset.Graphics, StringComparer.Ordinal);
        }

        tuning.Add(QualitySelectionKey, id);
        ApplySavedGraphics(catalog, graphics, tuning);
        return name;
    }

    private void ApplySavedGraphics(PreviewSetting[] catalog, Dictionary<string, string> graphics,
        Dictionary<string, string> tuning, QualityRestore? mix = null)
    {
        if (catalog.Length == 0)
            throw new InvalidOperationException("Install the runner before applying a saved graphics preset.");
        string[] original = ReadLinesIfPresent(PreviewGraphics) ?? [];
        List<string> lines = [.. original];
        var updates = new List<(string Path, string[] Lines)>();
        if (mix != null) updates.Add((CustomMixFile, [JsonSerializer.Serialize(mix)]));
        foreach (var row in catalog.Where(PresetGraphicsKey))
        {
            if (!graphics.TryGetValue(row.Key, out string? value) || value is null ||
                (value.Length != 0 && !row.Choices.Contains(value, StringComparer.Ordinal)) ||
                value == row.Value) continue;
            if (row.AtLaunch) updates.Add((PreviewResolution, [value]));
            else EditPreviewEntry(lines, row, value);
        }
        if (!lines.SequenceEqual(original)) updates.Add((PreviewGraphics, [.. lines]));
        if (graphics.TryGetValue("preview_rt", out var rt) && rt is ("off" or "hardware") && rt != PreviewRt)
            updates.Add((PreviewRayTracing, [rt]));

        string preferences = SettingsFile();
        var originals = updates.ToDictionary(update => update.Path, update => ReadLinesIfPresent(update.Path));
        if (tuning.Count != 0) originals.Add(preferences, ReadLinesIfPresent(preferences));
        var written = new List<string>();
        try
        {
            foreach (var update in updates)
            {
                WritePreviewFile(update.Path, update.Lines);
                written.Add(update.Path);
            }
            if (tuning.Count != 0)
            {
                // WriteFile can fail while reloading preferences after publishing them.
                written.Add(preferences);
                WriteFile(tuning);
            }
        }
        catch (Exception applyError)
        {
            var restoreErrors = new List<Exception>();
            written.Reverse();
            foreach (string path in written)
            {
                try
                {
                    if (originals[path] is { } previous) WritePreviewFile(path, previous);
                    else File.Delete(path);
                }
                catch (Exception error) when (error is IOException or UnauthorizedAccessException)
                {
                    restoreErrors.Add(error);
                }
            }
            if (TryReadFile(out var restored)) Reconcile(restored);
            if (restoreErrors.Count != 0)
                throw new IOException("Could not restore every setting after the preset failed.",
                    new AggregateException([applyError, .. restoreErrors]));
            throw;
        }
    }
}
