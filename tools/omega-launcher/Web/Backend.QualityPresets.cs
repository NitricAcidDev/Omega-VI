using System.Text.Json;
using System.Text.Json.Nodes;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private sealed record QualityPreset(string Id, string Name, Dictionary<string, string> Graphics,
        Dictionary<string, string> Tuning);

    private static string QualityPresetFile => Path.Combine(StateDir, "quality-presets.json");

    private static readonly string[] ReflectionPresetKeys =
    [
        "OMEGA_ENV_OMEGA_REFLECTION_DEFAULTS",
        "OMEGA_ENV_OMEGA_RT_DENOISE",
        "OMEGA_ENV_OMEGA_RT_DENOISE_HISTORY",
        "OMEGA_ENV_OMEGA_FULL_RES_REFLECTIONS",
        "OMEGA_ENV_OMEGA_THIN_PROBES",
        "OMEGA_ENV_OMEGA_SUN_SHADOWS",
    ];

    private static readonly string[] QualityTuningKeys =
    [
        .. ReflectionPresetKeys,
        "OMEGA_ENV_OMEGA_GI_MEDIUM", "OMEGA_ENV_OMEGA_SSR_SAMPLES",
        "OMEGA_ENV_LARP_PINGPONG_EXCHANGE", "OMEGA_ENV_LARP_RR_PRESET",
    ];

    private static List<QualityPreset> ReadQualityPresets() =>
        !File.Exists(QualityPresetFile) ? [] :
        JsonSerializer.Deserialize<List<QualityPreset>>(File.ReadAllText(QualityPresetFile)) ?? [];

    private string CurrentQualityProfile()
    {
        bool Disabled(string key) => fileValues.GetValueOrDefault(key)?.Trim() == "0";
        if (ReflectionPresetKeys.All(Disabled)) return "fps";
        return ReflectionPresetKeys.Any(Disabled) ? "custom" : "quality";
    }

    private static object QualityPresetList() =>
        ReadQualityPresets().Select(preset => new { preset.Id, preset.Name }).ToArray();

    private static bool PresetGraphicsKey(PreviewSetting row) =>
        row.Key is not ("discord_presence" or "stats_transparency" or "panel_scale" or "first_person_fov");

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
            name.Equals("Omega Quality", StringComparison.OrdinalIgnoreCase))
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
        var tuning = QualityTuningKeys.ToDictionary(key => key, key => fileValues.GetValueOrDefault(key, ""), StringComparer.Ordinal);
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

    private object ApplyQualityPreset(JsonObject args)
    {
        RequirePresetIdle();
        string id = Str(args, "id");
        string name;
        Dictionary<string, string> tuning;
        if (id is "fps" or "quality")
        {
            bool fps = id == "fps";
            name = fps ? "Omega FPS" : "Omega Quality";
            tuning = ReflectionPresetKeys.ToDictionary(key => key, _ => fps ? "0" : "", StringComparer.Ordinal);
            WriteFile(tuning);
        }
        else
        {
            var preset = ReadQualityPresets().Find(item => item.Id == id) ??
                throw new ArgumentException("That saved preset is unavailable.");
            name = preset.Name;
            tuning = QualityTuningKeys.Where(preset.Tuning.ContainsKey).ToDictionary(
                key => key, key => preset.Tuning[key], StringComparer.Ordinal);
            if (tuning.Values.Any(value => value.Length > 64 ||
                    !value.All(c => char.IsAsciiLetterOrDigit(c) || c is '_' or '-' or '.')))
                throw new ArgumentException("This preset contains an invalid graphics value.");
            ApplySavedGraphics(preset.Graphics, tuning);
        }
        window.Emit("values", Values());
        PushState();
        return new { toast = $"Applied {name} for the next launch." };
    }

    private void ApplySavedGraphics(Dictionary<string, string> graphics, Dictionary<string, string> tuning)
    {
        var catalog = PreviewCatalog(PreviewRunnerExe());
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
