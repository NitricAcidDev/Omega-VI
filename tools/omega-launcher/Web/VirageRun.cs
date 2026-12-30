using System.Diagnostics;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace OmegaLauncher.Web;

/// What a VIrage benchmark run is made of, apart from the launcher's window: the routes, the game's
/// environment, the graphics file it measures with and what its result files say. It follows
/// VIrage's launcher contract (docs/launcher.md in VIrage-bench/VIrage).
internal static class VirageRun
{
    /// Id, the route below VIrage's folder, and the name on the Benchmark page.
    internal static readonly (string Id, string Route, string Name)[] Routes =
    [
        ("city", "routes/city_60s.flight", "City flight"),
        ("street", "routes/city_brickell_50kmh_60s.flight", "City streets"),
        ("night", "routes/night_fog_60s.flight", "Night and fog"),
        ("fast", "tracks/zones/fast-drive.toml", "Fast drive"),
        ("reference", "tracks/virage-reference.toml", "Full reference"),
    ];

    /// The result of one pass of a route (a plain route has one).
    internal sealed record Pass(string Name, double Fps, double Low1, double P99Ms, int Valid, int Runs);

    /// omega-run.json: everything the history shows, kept beside VIrage's own files.
    internal sealed record Result(string Route, DateTimeOffset Started, int Repeats, bool WarmUp, bool Uncapped,
        string Console, string Runner, string Virage, string Status, string Message, Pass[] Passes, bool PortWatch = false)
    {
        internal double Mean(Func<Pass, double> value) => Passes.Length == 0 ? 0 : Passes.Average(value);
    }

    /// Turns a prepared single player start into a benchmark start: VIrage is the only mod, and the
    /// run has its own data folder and graphics file, so the player's saves and settings stay as they are.
    internal static void Apply(ProcessStartInfo start, string route, int repeats, bool warmUp, string label,
        string mods, string data, string graphics, string run)
    {
        var env = start.Environment;
        foreach (string name in env.Keys.Where(name =>
            name.StartsWith("VIRAGE_", StringComparison.OrdinalIgnoreCase) ||
            name.StartsWith("BENCHFLIGHT_", StringComparison.OrdinalIgnoreCase) ||
            name.StartsWith("BENCHMARK_", StringComparison.OrdinalIgnoreCase)).ToArray())
            env.Remove(name);
        foreach (string name in new[]
        {
            "LARP_NO_MODS", "OMEGA_STORY_MODS_DIR", "OMEGA_CUSTOM_MODS_DIR", "OMEGA_NATIVE_BINDS",
            "OMEGA_PREVIEW_RESTART_REQUEST", "VICTORY_ACH_DIR", "OMEGA_FG_FPS_CAP",
            // These would win over the run's own graphics file.
            "LARP_FRAME_GENERATION", "LARP_FRAME_RATE", "LARP_FRAME_PACING", "LARP_VSYNC", "LARP_XESS_FG",
        }) env.Remove(name);
        // A fixed mods folder: the runner's list of pipelines to prepare depends on its path.
        env["LARP_MODS_DIR"] = mods;
        env["LARP_MODS_DIR_ONLY"] = "1";
        env["OMEGA_EXCLUSIVE_MODS"] = "1";
        env["OMEGA_SAFE_EXIT"] = "0";
        env["OMEGA_SIMULATION_STEP"] = "0";
        env["OMEGA_PREVIEW_VI_MP"] = "0";
        env["OMEGA_REVIVED_MP"] = "0";
        env["OMEGA_START_MENU"] = "0";
        env["OMEGA_SINGLE_DIRECT"] = "0";
        env["LARP_DATA_DIR"] = data;
        env["OMEGA_GRAPHICS_FILE"] = graphics;
        env["VIRAGE_AUTO"] = "1";
        env["VIRAGE_EXIT"] = "1";
        env["VIRAGE_ROUTE"] = route;
        env["VIRAGE_SERIES_DIR"] = Path.Combine(run, "series");
        env["VIRAGE_RUNS"] = repeats.ToString(System.Globalization.CultureInfo.InvariantCulture);
        env["VIRAGE_WARMUP_RUNS"] = warmUp ? "1" : "0";
        env["VIRAGE_LABEL"] = label;
        env["BENCHMARK_RUN_DIR"] = run;
        env["BENCHMARK_PORT_MANIFEST"] = Path.Combine(run, "port.json");
    }

    /// The graphics choices a run changes. Generated frames are never measured.
    internal static IEnumerable<(string Key, string Value)> GraphicsChanges(bool uncapped)
    {
        yield return ("frame_generation", "off");
        if (!uncapped) yield break;
        yield return ("vsync", "off");
        yield return ("frame_pacing", "off");
        yield return ("frame_rate", "uncapped");
    }

    /// PortWatch Lab's rule (portwatch-vi.xyz/lab, checked 30 December 2026): Series X, rendered at
    /// 2560x1440 and upscaled to 3840x2160, ray tracing on, DLSS or FSR on Quality or XeSS on Ultra
    /// Quality, no frame generation.
    internal const string PortWatchOutput = "3840x2160";

    /// The graphics choices the PortWatch preset pins; "" is the title's own default. On NVIDIA it
    /// runs DLSS with Ray Reconstruction and raw reflections, which the rule allows and Omega is
    /// tuned with. The title's quality settings go back to Series X's own.
    internal static IEnumerable<(string Key, string Value)> PortWatchChanges(bool nvidia, string upscaler,
        IEnumerable<string> titleKeys)
    {
        string family = nvidia ? "dlss" : upscaler is "fsr" or "xess" ? upscaler : "fsr";
        yield return ("upscaler", family);
        yield return ("upscaler_mode", family == "xess" ? "ultra quality" : "quality");
        yield return ("ray_reconstruction", nvidia ? "on" : "off");
        yield return ("raw_reflections", nvidia ? "on" : "off");
        foreach (string key in new[] { "texture_detail", "full_reflections", "draw_scale", "crowd_density", "traffic_density" })
            yield return (key, "");
        foreach (string key in titleKeys) yield return (key, "");
    }

    /// Removes what would win over the PortWatch graphics file and sets what is not in it.
    internal static void ApplyPortWatch(ProcessStartInfo start)
    {
        var env = start.Environment;
        foreach (string name in new[] { "LARP_UPSCALER", "LARP_UPSCALER_SCALE", "LARP_RR", "LARP_RR_RAW",
            "LARP_TEXTURE_DETAIL", "LARP_FULL_REFLECTIONS" }) env.Remove(name);
        env["LARP_RESOLUTION"] = PortWatchOutput;
        env["LARP_RT"] = "hardware";
        if (env.ContainsKey("LARP_DLSS_PRESET")) env["LARP_DLSS_PRESET"] = "k";
    }

    /// port.json: the runner build and the settings two runs must share to be compared.
    internal static string Manifest(string version, IEnumerable<KeyValuePair<string, string>> settings) => new JsonObject
    {
        ["schema_version"] = 1,
        ["port"] = "omega",
        ["version"] = version,
        ["settings"] = new JsonObject(settings.Where(s => s.Value.Length > 0)
            .OrderBy(s => s.Key, StringComparer.Ordinal)
            .Select(s => KeyValuePair.Create(s.Key, (JsonNode?)s.Value))),
    }.ToJsonString(new JsonSerializerOptions { WriteIndented = true });

    /// The folders with VIrage's documents: the series itself, or one for each pass of a track.
    internal static string[] SeriesFolders(string series) => !Directory.Exists(series) ? []
        : [.. Directory.EnumerateFiles(series, "run_*.json", SearchOption.AllDirectories)
            .Select(file => Path.GetDirectoryName(file)!).Distinct(StringComparer.OrdinalIgnoreCase)
            .Order(StringComparer.OrdinalIgnoreCase)];

    /// The averages of one series_summary.json, or null when it has none.
    internal static Pass? ReadPass(string json)
    {
        try
        {
            using var document = JsonDocument.Parse(json);
            var root = document.RootElement;
            var metrics = root.GetProperty("metrics");
            double Mean(string name) => metrics.GetProperty(name).GetProperty("mean").GetDouble();
            return new(root.GetProperty("route").GetProperty("name").GetString() ?? "",
                Mean("avg_fps"), Mean("low_1pct_avg_fps"), Mean("p99_ms"),
                root.GetProperty("runs_valid").GetInt32(), root.GetProperty("runs_planned").GetInt32());
        }
        catch (Exception e) when (e is JsonException or KeyNotFoundException or InvalidOperationException or FormatException)
        {
            return null;
        }
    }

    /// Whether VIrage saw other programs load the PC during a measured run.
    internal static bool Disturbed(string json)
    {
        try
        {
            return JsonNode.Parse(json)?["comparability"]?["system_cleanliness"]?.GetValue<string>() == "ELEVATED_BACKGROUND_LOAD";
        }
        catch (Exception e) when (e is JsonException or InvalidOperationException) { return false; }
    }

    /// Whether a run document names the track that was asked for.
    internal static bool NamesTrack(string json, string trackSha256)
    {
        try
        {
            return JsonNode.Parse(json)?["notes"] is JsonArray notes && notes.Any(note =>
                note is JsonValue value && value.TryGetValue(out string? text) &&
                text.Contains($"(track_sha256 {trackSha256})", StringComparison.OrdinalIgnoreCase));
        }
        catch (JsonException) { return false; }
    }

    /// Why a run gave no result, from the game's exit code (VIrage's docs/failures.md), or null.
    internal static string? Failure(bool loaded, int exitCode) =>
        exitCode == 0 && loaded ? null
        : !loaded ? "The game closed before VIrage loaded."
        : exitCode switch
        {
            21 => "VIrage rejected a run. Its report has the reason.",
            22 => "VIrage could not start in this game build. VIrage.log has the reason.",
            _ => $"The game closed before the benchmark finished (0x{exitCode:X8}).",
        };
}
