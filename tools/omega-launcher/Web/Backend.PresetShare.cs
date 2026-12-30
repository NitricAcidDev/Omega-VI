using System.Text.Json;
using System.Text.Json.Nodes;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// Export and import of quality presets as files (PresetFile.cs checks what comes in).
internal sealed partial class Backend
{
    private const string PresetFileFilter =
        "Omega quality preset (*" + PresetFile.Extension + ")|*" + PresetFile.Extension + "|JSON files (*.json)|*.json";

    /// The imported preset that waits for the player's yes.
    private QualityPreset? pendingImport;

    private Dictionary<string, PresetFile.Row> ShareableGraphics(string action)
    {
        var rows = new Dictionary<string, PresetFile.Row>(StringComparer.Ordinal);
        foreach (var row in PreviewCatalog(PreviewRunnerExe()).Where(PresetGraphicsKey))
            rows[row.Key] = new(row.Label, row.Choices);
        if (rows.Count == 0)
            throw new InvalidOperationException($"Install the runner before {action} a graphics preset.");
        rows[PresetFile.RayTracingKey] = PresetFile.RayTracing;
        return rows;
    }

    /// An empty id is the current settings, under the name typed in the preset manager.
    private object? ExportQualityPreset(JsonObject args)
    {
        string id = Str(args, "id");
        if (id.Length == 0) RequirePresetIdle();
        var rows = ShareableGraphics("exporting");
        string name;
        Dictionary<string, string> graphics, tuning;
        if (id.Length == 0)
        {
            name = PresetFile.ShareName(Str(args, "name").Trim() is { Length: > 0 } typed ? typed : "My settings");
            (graphics, tuning) = CurrentPresetValues(PreviewCatalog(PreviewRunnerExe()));
        }
        else
        {
            var preset = ReadQualityPresets().Find(item => item.Id == id) ??
                throw new ArgumentException("That saved preset is unavailable.");
            name = preset.Name;
            graphics = preset.Graphics;
            tuning = preset.Tuning.ToDictionary(row => row.Key,
                row => ReflectionTuning.Saved(row.Key, row.Value), StringComparer.Ordinal);
        }

        string text = PresetFile.Write(name, VersionLabel(BuiltVersion ?? Git("rev-list", "--count", "HEAD")),
            graphics, tuning, rows);
        using var dialog = new SaveFileDialog
        {
            Title = "Export quality preset",
            Filter = PresetFileFilter,
            FileName = PresetFile.FileName(name),
        };
        if (dialog.ShowDialog(window) != DialogResult.OK) return null;
        WritePreviewFile(dialog.FileName, [text]);
        return new { toast = $"Exported {PresetFile.ShareName(name)}." };
    }

    /// Reads a file and asks before it is added. Nothing is applied.
    private object? ImportQualityPreset()
    {
        RequirePresetIdle();
        pendingImport = null;
        var saved = ReadQualityPresets();
        RequirePresetRoom(saved);
        var rows = ShareableGraphics("importing");
        using var dialog = new OpenFileDialog
        {
            Title = "Import quality preset",
            Filter = PresetFileFilter,
            CheckFileExists = true,
        };
        if (dialog.ShowDialog(window) != DialogResult.OK) return null;
        var imported = PresetFile.Read(dialog.FileName, rows);
        string name = UnusedPresetName(imported.Name, saved);
        pendingImport = new(Guid.NewGuid().ToString("N"), name, imported.Graphics, imported.Tuning);
        return new
        {
            confirm = new
            {
                title = "Import quality preset?",
                text = $"{name}\nIt is added to your saved presets and applied only when you choose it.",
                list = PresetFile.Describe(imported, rows),
                yes = "Add preset",
                cmd = "qualityPresetImportConfirm",
                args = new { id = pendingImport.Id },
            },
        };
    }

    private object ConfirmQualityPresetImport(JsonObject args)
    {
        RequirePresetIdle();
        if (pendingImport is not { } preset || preset.Id != Str(args, "id"))
            throw new InvalidOperationException("Choose the preset file again.");
        var presets = ReadQualityPresets();
        RequirePresetRoom(presets);
        preset = preset with { Name = UnusedPresetName(preset.Name, presets) };
        presets.Add(preset);
        WritePreviewFile(QualityPresetFile, [JsonSerializer.Serialize(presets)]);
        pendingImport = null;
        return new { toast = $"Added {preset.Name}.", qualityPresetsChanged = true };
    }

    private static string UnusedPresetName(string name, List<QualityPreset> presets) => PresetFile.UniqueName(name,
        PicturePresets.All.Select(preset => preset.Name).Concat(presets.Select(preset => preset.Name)));
}
