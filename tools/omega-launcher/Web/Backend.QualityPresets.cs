using System.Text.Json;
using System.Text.Json.Nodes;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private sealed record QualityPreset(string Id, string Name, Dictionary<string, string> Graphics,
        Dictionary<string, string> Tuning);

    // Picture presets by frame rate and sharpness. They set the upscaler, textures, draw distance,
    // crowds, traffic and 2x frame generation, and leave the reflection tuning and models alone.
    private static readonly (string Id, string Name, string Mode, string Textures, string Draw, string Density)[] PicturePresets =
    [
        ("max-fps", "Max FPS", "performance", "1 level down", "50%", "40%"),
        ("performance", "Performance", "balanced", "full", "70%", "50%"),
        ("balanced", "Balanced", "quality", "full", "80%", "75%"),
        ("high-quality", "Quality", "quality", "full", "100%", "100%"),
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

    private static readonly string[] ReflectionPresetKeys =
    [
        "OMEGA_ENV_OMEGA_REFLECTION_DEFAULTS",
        "OMEGA_ENV_OMEGA_RT_DENOISE",
        "OMEGA_ENV_OMEGA_RT_DENOISE_HISTORY",
        "OMEGA_ENV_OMEGA_FULL_RES_REFLECTIONS",
        "OMEGA_ENV_OMEGA_THIN_PROBES",
        "OMEGA_ENV_OMEGA_SUN_SHADOWS",
        "OMEGA_ENV_OMEGA_GI_MEDIUM",
        "OMEGA_ENV_OMEGA_SSR_SAMPLES",
    ];

    private static readonly string[] FpsModelKeys = ["ray_reconstruction", "neural_rendering"];
    private const string FpsModelSnapshotPrefix = "OMEGA_QUALITY_FPS_SAVED_";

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

    private void InitializeDefaultQualityPreset()
    {
        if (!string.IsNullOrEmpty(fileValues.GetValueOrDefault(QualitySelectionKey)) ||
            QualityTuningKeys.Any(key => !string.IsNullOrEmpty(fileValues.GetValueOrDefault(key))) ||
            File.Exists(QualityPresetFile) || launchPending || installingRunner || RunnerIsRunning()) return;

        var catalog = PreviewCatalog(PreviewRunnerExe());
        var overrides = AutomaticReflectionQuality();
        if (!FpsModelKeys.All(key => catalog.Any(row => row.Key == key && row.Choices.Contains("off"))) ||
            catalog.Any(row => row.Value.Length != 0 &&
                (overrides.ContainsKey(row.Key) || FpsModelKeys.Contains(row.Key)))) return;

        ApplyQualityPreset("fps", catalog);
    }

    private object QualityPresetState()
    {
        InitializeDefaultQualityPreset();
        var rows = PreviewCatalog(PreviewRunnerExe()).Where(PresetGraphicsKey).ToArray();
        var presets = ReadQualityPresets();
        string rt = PreviewRt;
        string? selected = fileValues.GetValueOrDefault(QualitySelectionKey);
        bool Disabled(string key) => ReflectionTuning.Current(key, fileValues.GetValueOrDefault(key)).Trim() == "0";
        var automatic = AutomaticReflectionQuality();
        bool overrideActive = rows.Any(row => automatic.ContainsKey(row.Key) && row.Value.Length != 0);
        bool fpsModelsOff = rows.Where(row => FpsModelKeys.Contains(row.Key)).All(row => row.Value == "off");
        string builtIn = overrideActive ? "current" : ReflectionPresetKeys.All(Disabled) && fpsModelsOff ? "fps" :
            ReflectionPresetKeys.Any(Disabled) ? "current" : "quality";
        bool Matches(QualityPreset preset) =>
            rows.Length != 0 &&
            (!preset.Graphics.TryGetValue("preview_rt", out var savedRt) || savedRt == rt) &&
            rows.All(row => !preset.Graphics.TryGetValue(row.Key, out var value) || value == row.Value) &&
            QualityTuningKeys.All(key => !preset.Tuning.TryGetValue(key, out var value) ||
                ReflectionTuning.Saved(key, value) == ReflectionTuning.Current(key, fileValues.GetValueOrDefault(key)));

        string active;
        if (selected is "fps" or "quality")
            active = selected == builtIn ? selected : "current";
        else if (PicturePresets.FirstOrDefault(preset => preset.Id == selected) is { Id: not null } picture)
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
            active = matches.Length == 1 ? matches[0].Id : matches.Length == 0 ? builtIn : "current";
        }
        return new { active, presets = presets.Select(preset => new { preset.Id, preset.Name }).ToArray() };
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
        if (name.Equals("Omega FPS", StringComparison.OrdinalIgnoreCase) ||
            name.Equals("Omega Quality", StringComparison.OrdinalIgnoreCase) ||
            name.Equals("Omega Quality (Experimental)", StringComparison.OrdinalIgnoreCase) ||
            PicturePresets.Any(preset => name.Equals(preset.Name, StringComparison.OrdinalIgnoreCase)))
            throw new ArgumentException("Choose a different name from the built-in presets.");
        var presets = ReadQualityPresets();
        if (presets.Any(preset => preset.Name.Equals(name, StringComparison.OrdinalIgnoreCase)))
            throw new ArgumentException("A preset with that name already exists.");
        if (presets.Count >= 32)
            throw new ArgumentException("Remove a saved preset before adding another.");

        var catalog = PreviewCatalog(PreviewRunnerExe());
        if (catalog.Length == 0)
            throw new InvalidOperationException("Install the runner before saving a graphics preset.");
        var graphics = catalog.Where(PresetGraphicsKey).ToDictionary(row => row.Key, row => row.Value, StringComparer.Ordinal);
        graphics["preview_rt"] = PreviewRt;
        var tuning = QualityTuningKeys.ToDictionary(key => key,
            key => ReflectionTuning.Current(key, fileValues.GetValueOrDefault(key)), StringComparer.Ordinal);
        var preset = new QualityPreset(Guid.NewGuid().ToString("N"), name, graphics, tuning);
        presets.Add(preset);
        WritePreviewFile(QualityPresetFile, [JsonSerializer.Serialize(presets)]);
        return new { preset.Id, toast = $"Saved {name}." };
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

    private void UpgradeLegacyFpsPreset()
    {
        if (fileValues.GetValueOrDefault(QualitySelectionKey) != "fps" ||
            ReflectionPresetKeys.Any(key => fileValues.GetValueOrDefault(key) != "0") ||
            FpsModelKeys.Any(key => !string.IsNullOrEmpty(fileValues.GetValueOrDefault(FpsModelSnapshotPrefix + key.ToUpperInvariant()))) ||
            launchPending || installingRunner || RunnerIsRunning()) return;

        // Keep presets that a player has since customized as Current settings.
        var reflectionOverrides = AutomaticReflectionQuality();
        var catalog = PreviewCatalog(PreviewRunnerExe());
        if (!catalog.Any(row => FpsModelKeys.Contains(row.Key)) ||
            catalog.Any(row => reflectionOverrides.ContainsKey(row.Key) && row.Value.Length != 0)) return;

        ApplyQualityPreset(new JsonObject { ["id"] = "fps" });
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
        bool fps = id == "fps";
        if (id is "fps" or "quality")
        {
            name = fps ? "Omega FPS" : "Omega Quality (Experimental)";
            tuning = ReflectionPresetKeys.ToDictionary(key => key, key => ReflectionTuning.Preset(key, fps), StringComparer.Ordinal);
            graphics = AutomaticReflectionQuality();
        }
        else if (PicturePresets.FirstOrDefault(item => item.Id == id) is { Id: not null } picture)
        {
            name = picture.Name;
            tuning = new(StringComparer.Ordinal) { [QualitySelectionKey] = id };
            ApplySavedGraphics(catalog,
                PicturePresetGraphics(picture.Mode, picture.Textures, picture.Draw, picture.Density), tuning);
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

        UpdateFpsModels(fps, catalog, graphics, tuning);
        tuning.Add(QualitySelectionKey, id);
        ApplySavedGraphics(catalog, graphics, tuning);
        return name;
    }

    private void UpdateFpsModels(bool fps, PreviewSetting[] catalog, Dictionary<string, string> graphics,
        Dictionary<string, string> tuning)
    {
        foreach (var row in catalog.Where(row => FpsModelKeys.Contains(row.Key)))
        {
            string savedKey = FpsModelSnapshotPrefix + row.Key.ToUpperInvariant();
            string? saved = fileValues.GetValueOrDefault(savedKey);
            if (fps)
            {
                // Reapplying while the model is off must keep the choice made before entering FPS.
                if (row.Value != "off" || string.IsNullOrEmpty(saved))
                    tuning[savedKey] = row.Value.Length == 0 ? "default" : row.Value;
                graphics[row.Key] = "off";
            }
            else if (saved is "default" or "on" or "off")
            {
                // A custom preset's own value or a later manual edit has priority.
                if (row.Value == "off")
                    graphics.TryAdd(row.Key, saved == "default" ? "" : saved);
                tuning[savedKey] = "";
            }
        }
    }

    private void ApplySavedGraphics(PreviewSetting[] catalog, Dictionary<string, string> graphics,
        Dictionary<string, string> tuning)
    {
        if (catalog.Length == 0)
            throw new InvalidOperationException("Install the runner before applying a saved graphics preset.");
        string[] original = ReadLinesIfPresent(PreviewGraphics) ?? [];
        List<string> lines = [.. original];
        var updates = new List<(string Path, string[] Lines)>();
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

        var (preferences, _) = SettingsPaths();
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
