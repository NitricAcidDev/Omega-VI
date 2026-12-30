using System.IO.Compression;
using System.Text;
using System.Text.RegularExpressions;

namespace OmegaLauncher.Web;

/// Which of the launcher's mods are installed: only their logs go into a bug report.
internal sealed record BugReportMods(bool Kerosene = false, bool KeroseneMulti = false, bool ViMp = false,
    bool RevivedMp = false, bool Meritline = false, bool Vise = false);

/// The bug report ZIP. What may go in is the list here and nothing else: each file is named,
/// no folder is searched, and every text passes through LogRedactor.
internal static class BugReport
{
    internal const int HeadBytes = 256 * 1024;
    internal const int TailBytes = 2 * 1024 * 1024;
    internal const long TotalBytes = 12 * 1024 * 1024;
    internal const string CutMarker = "[... the middle of this log was left out ...]";

    /// Texts the launcher writes itself.
    internal const string Report = "report.txt", Description = "description.txt",
        Settings = "settings.txt", Warmup = "warmup.txt";

    private static readonly string[] LauncherLogs =
        ["game-window.log", "game-stderr.log", "game-stdout.log", "update.log", "runner-setup.log"];

    private static IEnumerable<string> ModLogs(BugReportMods mods)
    {
        if (mods.Kerosene) { yield return "kerosene.log"; yield return "kerosene-trailer-test.log"; }
        if (mods.KeroseneMulti) yield return "kerosene-multi.log";
        if (mods.ViMp) yield return "vi-mp.log";
        if (mods.RevivedMp) { yield return "revived-mp.log"; yield return "revived-watch.log"; }
        if (mods.Meritline) yield return "meritline.log";
        if (mods.Vise) yield return "vise.log";
    }

    /// The logs that are there now, by name. A link is not followed: it could point anywhere.
    internal static List<string> Logs(string stateDir, BugReportMods mods) => LauncherLogs.Concat(ModLogs(mods))
        .Where(name =>
        {
            var file = new FileInfo(Path.Combine(stateDir, name));
            return file.Exists && file.LinkTarget is null;
        })
        .ToList();

    /// The runner's settings.ini keys that describe the picture. Everything else stays out.
    private static readonly string[] RunnerKeys =
    [
        "vsync", "frame_rate", "desired_fps", "upscaler_mode", "ray_reconstruction", "raw_reflections",
        "auto_resolution", "auto_resolution_target", "auto_resolution_lowest",
        "neural_rendering", "frame_generation", "reflex", "texture_detail", "full_reflections", "draw_scale",
        "crowd_density", "traffic_density", "directional_shadow_quality", "global_illumination_quality",
        "lighting_quality", "local_shadow_quality", "mirror_quality", "particle_quality", "reflection_quality",
        "subsurface_scatter_quality", "tessellation", "texture_quality", "volumetrics_quality", "water_quality",
        "async_compute_enabled", "bvh_quality", "damage_models_enabled", "decal_quality",
        "decoration_resolution_shift", "deepsurface_quality", "directional_screen_space_shadow_quality",
        "fur_display_quality", "hair_gpu_memory_budget", "hair_simulation_quality", "texture_streaming_quality",
        "ped_max_texture_quality", "ped_prop_max_texture_quality", "pom_quality", "rt_directional_shadows",
        "rt_lod_light_shadows", "rt_dynamic_shadows", "shadow_alpha_shadow_quality",
        "shadow_alpha_tinted_shadows", "shadow_grass_shadows", "shadow_long_shadows", "shadow_particle_shadows",
        "shadow_soft_shadows", "tree_tessellation_enabled", "vehicle_max_texture_quality", "vehicle_hd_count",
        "volumetrics_lighting_quality", "volumetrics_raymarch_resolution_unclamped", "water_lighting_quality",
        "water_simulation_quality", "water_surface_wave_sim_quality", "weapon_max_texture_quality",
    ];

    /// The launcher's own settings.json fields that change the picture.
    private static readonly string[] LauncherKeys =
        ["SeriesX", "OriginalGraphics", "Diagnostics", "Dlss", "FrameGeneration", "FrameLimit", "CpuLimit", "RamLimit"];

    private static readonly Regex PlainValue = new(@"^[\w.%+ -]{0,32}$", RegexOptions.CultureInvariant);

    internal static string GraphicsSettings(IReadOnlyDictionary<string, string> launcher,
        IReadOnlyDictionary<string, string> runner)
    {
        var text = new StringBuilder();
        foreach (var (title, keys, values) in new[] { ("Launcher", LauncherKeys, launcher), ("Runner", RunnerKeys, runner) })
        {
            text.AppendLine($"[{title}]");
            foreach (string key in keys)
                if (values.TryGetValue(key, out string? value) && PlainValue.IsMatch(value))
                    text.AppendLine($"{key} = {value}");
        }
        return text.ToString();
    }

    /// A log's beginning and end. Lines cut by the limits are dropped whole, so half a name
    /// or half a secret never gets past the redaction.
    internal static string ReadCapped(string path, int headBytes = HeadBytes, int tailBytes = TailBytes)
    {
        // The game and the installers may still be writing.
        using var stream = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
        long length = stream.Length;
        var start = new byte[(int)Math.Min(2, length)];
        stream.ReadExactly(start);
        Encoding encoding = start is [0xFF, 0xFE] ? Encoding.Unicode
            : start is [0xFE, 0xFF] ? Encoding.BigEndianUnicode : Encoding.UTF8;

        string Read(long at, int count)
        {
            var bytes = new byte[count];
            stream.Position = at;
            int got = stream.ReadAtLeast(bytes, count, throwOnEndOfStream: false);
            return encoding.GetString(bytes, 0, got);
        }

        if (length <= (long)headBytes + tailBytes) return Read(0, (int)length).TrimStart('\uFEFF');
        string head = Read(0, headBytes).TrimStart('\uFEFF');
        head = head[..(head.LastIndexOf('\n') + 1)];
        long from = length - tailBytes;
        if (encoding != Encoding.UTF8) from &= ~1L;
        string tail = Read(from, (int)(length - from));
        int first = tail.IndexOf('\n');
        tail = first < 0 ? "" : tail[(first + 1)..];
        return head + CutMarker + "\n" + tail;
    }

    /// Writes the ZIP. `texts` may only hold the launcher's own entry names.
    internal static void Write(string zipPath, LogRedactor redactor, string stateDir, BugReportMods mods,
        IReadOnlyDictionary<string, string> texts, long totalBytes = TotalBytes)
    {
        if (texts.Keys.FirstOrDefault(name => name is not (Report or Description or Settings or Warmup)) is { } unknown)
            throw new ArgumentException("Not part of a bug report: " + unknown);

        var entries = new List<(string Name, byte[] Bytes)>();
        var left = new List<string>();
        long total = 0;
        bool Add(string name, string text)
        {
            byte[] bytes = Encoding.UTF8.GetBytes(redactor.Redact(text));
            if (total + bytes.Length > totalBytes) return false;
            total += bytes.Length;
            entries.Add((name, bytes));
            return true;
        }

        foreach (var (name, text) in texts.Where(entry => entry.Key != Report))
            if (!Add(name, text)) left.Add($"{name}: left out, the report was full");
        foreach (string name in Logs(stateDir, mods))
        {
            try
            {
                if (!Add(name, ReadCapped(Path.Combine(stateDir, name)))) left.Add($"{name}: left out, the report was full");
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException)
            {
                left.Add($"{name}: could not be read");
            }
        }
        string report = texts.GetValueOrDefault(Report, "");
        if (left.Count > 0) report += "\n" + string.Join('\n', left) + "\n";
        entries.Insert(0, (Report, Encoding.UTF8.GetBytes(redactor.Redact(report))));

        string staged = zipPath + ".partial";
        try
        {
            using (var file = new FileStream(staged, FileMode.Create, FileAccess.Write))
            using (var zip = new ZipArchive(file, ZipArchiveMode.Create))
                foreach (var (name, bytes) in entries)
                {
                    using var entry = zip.CreateEntry(EntryName(redactor, name), CompressionLevel.Optimal).Open();
                    entry.Write(bytes);
                }
            File.Move(staged, zipPath, overwrite: true);
        }
        finally { File.Delete(staged); }
    }

    // The names are fixed above; they are checked like every other text all the same.
    private static string EntryName(LogRedactor redactor, string name) =>
        redactor.Redact(name).Replace('<', '_').Replace('>', '_').Replace('\\', '_').Replace('/', '_');
}
