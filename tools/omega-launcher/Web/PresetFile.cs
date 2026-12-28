using System.Text;
using System.Text.Json;

namespace OmegaLauncher.Web;

/// A shared quality preset (<name>.omega-preset.json). A file from someone else is untrusted:
/// only settings the preset system saves, with values the launcher offers, are taken from it.
internal static class PresetFile
{
    internal const string Extension = ".omega-preset.json";
    internal const int FormatVersion = 1;
    internal const int MaxBytes = 64 * 1024;
    internal const int MaxName = 32;
    internal const string RayTracingKey = "preview_rt";
    private const int ListedLeftOut = 20;

    internal sealed record Row(string Label, IReadOnlyList<string> Choices);

    internal sealed record Imported(string Name, Dictionary<string, string> Graphics,
        Dictionary<string, string> Tuning, List<string> LeftOut);

    internal static readonly Row RayTracing = new("Ray tracing", ["off", "hardware"]);

    private static readonly string[] OnOff = ["0", ""];

    /// The tuning a preset holds (Backend.QualityTuningKeys), with the choices of each row in
    /// ui/catalog.js. A key or value missing here is left out of exported and imported files.
    internal static readonly IReadOnlyDictionary<string, Row> TuningRows = new Dictionary<string, Row>(StringComparer.Ordinal)
    {
        ["OMEGA_ENV_OMEGA_REFLECTION_DEFAULTS"] = new("Omega graphics defaults", OnOff),
        ["OMEGA_ENV_OMEGA_RT_DENOISE"] = new("Ray-traced reflection tuning", ["0", "1"]),
        ["OMEGA_ENV_OMEGA_RT_DENOISE_HISTORY"] = new("Longer reflection history", ["0", "1"]),
        ["OMEGA_ENV_OMEGA_RT_DENOISE_RAMP"] = new("Reflection history length", ["", "1", "2", "3", "5", "8"]),
        ["OMEGA_ENV_LARP_RR_MIRROR_BIAS"] = new("Sharper moving chrome", ["", "0.3", "0.6", "0.9"]),
        ["OMEGA_ENV_OMEGA_FULL_RES_REFLECTIONS"] = new("Default to Ultra global illumination", OnOff),
        ["OMEGA_ENV_OMEGA_THIN_PROBES"] = new("Thin Ultra GI probes", OnOff),
        ["OMEGA_ENV_OMEGA_SUN_SHADOWS"] = new("Default to Medium sun shadows", OnOff),
        ["OMEGA_ENV_OMEGA_GI_MEDIUM"] = new("Default to Medium global illumination", OnOff),
        ["OMEGA_ENV_OMEGA_SSR_SAMPLES"] = new("Default to two screen-space reflection samples", OnOff),
        ["OMEGA_ENV_LARP_PINGPONG_EXCHANGE"] = new("Wave32 shader exchange", ["", "1"]),
        ["OMEGA_ENV_LARP_RR_PRESET"] = new("Ray Reconstruction model preset", ["", "D", "E"]),
    };

    /// The file's text. `graphics` holds the rows that can be shared, ray tracing among them.
    internal static string Write(string name, string launcher, IReadOnlyDictionary<string, string> savedGraphics,
        IReadOnlyDictionary<string, string> savedTuning, IReadOnlyDictionary<string, Row> graphics)
    {
        var keptGraphics = graphics
            .Where(row => savedGraphics.TryGetValue(row.Key, out var value) && Offered(row.Key, value, row.Value))
            .ToDictionary(row => row.Key, row => savedGraphics[row.Key], StringComparer.Ordinal);
        var keptTuning = TuningRows
            .Where(row => savedTuning.TryGetValue(row.Key, out var value) && value is not null && row.Value.Choices.Contains(value))
            .ToDictionary(row => row.Key, row => savedTuning[row.Key], StringComparer.Ordinal);
        return JsonSerializer.Serialize(new
        {
            version = FormatVersion,
            name = ShareName(name),
            launcher,
            graphics = keptGraphics,
            tuning = keptTuning,
        }, new JsonSerializerOptions { WriteIndented = true });
    }

    /// An empty graphics value is the runner's own default; ray tracing has none.
    private static bool Offered(string key, string? value, Row row) =>
        value is not null && ((value.Length == 0 && key != RayTracingKey) || row.Choices.Contains(value));

    /// Reads no more than the size limit, whatever the file system says about the file.
    internal static Imported Read(string path, IReadOnlyDictionary<string, Row> graphics)
    {
        using var stream = File.OpenRead(path);
        var buffer = new byte[MaxBytes + 1];
        int length = stream.ReadAtLeast(buffer, buffer.Length, throwOnEndOfStream: false);
        return Parse(buffer.AsSpan(0, length).ToArray(), graphics);
    }

    internal static Imported Parse(byte[] bytes, IReadOnlyDictionary<string, Row> graphics)
    {
        if (bytes.Length > MaxBytes) throw Invalid("it is larger than 64 KB");
        int start = bytes.AsSpan().StartsWith(Encoding.UTF8.Preamble) ? Encoding.UTF8.Preamble.Length : 0;
        try
        {
            using var document = JsonDocument.Parse(bytes.AsMemory(start), new JsonDocumentOptions { MaxDepth = 4 });
            var root = Members(document.RootElement);
            if (!root.TryGetValue("version", out var version) || version.ValueKind != JsonValueKind.Number ||
                !version.TryGetInt32(out int format) || format != FormatVersion)
                throw Invalid("its format version is not one this launcher reads");

            string name = root.TryGetValue("name", out var given) ? Text(given).Trim() : "";
            if (name.Length is < 1 or > MaxName || name.Any(Hidden))
                throw Invalid("its name must be 1 to 32 visible characters");
            if (root.TryGetValue("launcher", out var launcher)) Text(launcher);

            var leftOut = new List<string>();
            foreach (string part in root.Keys)
                if (part is not ("version" or "name" or "launcher" or "graphics" or "tuning"))
                    leftOut.Add($"Unknown part {Shown(part)}");

            var keptGraphics = Values(root, "graphics", graphics, Offered, leftOut);
            var keptTuning = Values(root, "tuning", TuningRows, (_, value, row) => row.Choices.Contains(value), leftOut);
            if (keptGraphics.Count == 0 && keptTuning.Count == 0)
                throw Invalid("it holds no setting this launcher can use");
            return new(name, keptGraphics, keptTuning, leftOut);
        }
        // InvalidOperationException: a string that is not valid UTF-8 or holds half a surrogate pair.
        catch (Exception e) when (e is JsonException or InvalidOperationException)
        {
            throw Invalid("it is not a valid preset file");
        }
    }

    private static ArgumentException Invalid(string why) => new($"Could not import the preset: {why}.");

    private static Dictionary<string, JsonElement> Members(JsonElement element)
    {
        if (element.ValueKind != JsonValueKind.Object) throw Invalid("it is not a valid preset file");
        var members = new Dictionary<string, JsonElement>(StringComparer.Ordinal);
        foreach (var property in element.EnumerateObject())
            if (!members.TryAdd(property.Name, property.Value))
                throw Invalid($"{Shown(property.Name)} appears twice");
        return members;
    }

    private static string Text(JsonElement element) => element.ValueKind == JsonValueKind.String
        ? element.GetString()! : throw Invalid("a value is not text");

    private static Dictionary<string, string> Values(Dictionary<string, JsonElement> root, string part,
        IReadOnlyDictionary<string, Row> rows, Func<string, string, Row, bool> offered, List<string> leftOut)
    {
        var kept = new Dictionary<string, string>(StringComparer.Ordinal);
        if (!root.TryGetValue(part, out var element)) return kept;
        foreach (var (key, node) in Members(element))
        {
            string value = Text(node);
            if (!rows.TryGetValue(key, out var row)) leftOut.Add($"Unknown setting {Shown(key)}");
            else if (!offered(key, value, row)) leftOut.Add($"{row.Label}: {Shown(value)} is not offered");
            else kept[key] = value;
        }
        return kept;
    }

    /// What the preset sets and what was left out, as lines for the confirm box.
    /// A line that starts with a space belongs to the heading above it.
    internal static List<string> Describe(Imported preset, IReadOnlyDictionary<string, Row> graphics)
    {
        List<string> lines = ["Sets:"];
        foreach (var (key, value) in preset.Graphics) lines.Add($" {graphics[key].Label}: {Setting(value)}");
        foreach (var (key, value) in preset.Tuning) lines.Add($" {TuningRows[key].Label}: {Setting(value)}");
        if (preset.LeftOut.Count == 0) return lines;
        lines.Add("Left out:");
        lines.AddRange(preset.LeftOut.Take(ListedLeftOut).Select(line => " " + line));
        if (preset.LeftOut.Count > ListedLeftOut) lines.Add($" and {preset.LeftOut.Count - ListedLeftOut} more");
        return lines;

        static string Setting(string value) => value.Length == 0 ? "default" : value;
    }

    /// Control characters, line separators and the marks that reorder text on screen.
    private static bool Hidden(char c) =>
        char.IsControl(c) || c is '\u200E' or '\u200F' or '\u2028' or '\u2029' or (>= '\u202A' and <= '\u202E') or (>= '\u2066' and <= '\u2069');

    private static string Shown(string text)
    {
        string clean = new(text.Select(c => Hidden(c) ? '?' : c).ToArray());
        return clean.Length <= 60 ? clean : Cut(clean, 60) + "…";
    }

    private static string Cut(string text, int length) => text.Length <= length ? text :
        text[..(char.IsHighSurrogate(text[length - 1]) ? length - 1 : length)];

    /// A saved preset's name (up to 40 characters) as a shared file can hold it.
    internal static string ShareName(string name)
    {
        string clean = Cut(new string(name.Where(c => !Hidden(c)).ToArray()).Trim(), MaxName).Trim();
        return clean.Length == 0 ? "My preset" : clean;
    }

    internal static string UniqueName(string name, IEnumerable<string> taken)
    {
        var used = new HashSet<string>(taken, StringComparer.OrdinalIgnoreCase);
        string unique = name;
        for (int number = 2; used.Contains(unique); number++) unique = $"{name} ({number})";
        return unique;
    }

    internal static string FileName(string name)
    {
        var invalid = Path.GetInvalidFileNameChars();
        string clean = new string(ShareName(name).Select(c => invalid.Contains(c) ? '_' : c).ToArray()).Trim(' ', '.');
        return (clean.Length == 0 ? "preset" : clean) + Extension;
    }
}
