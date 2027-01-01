using System.Diagnostics;
using System.IO.Compression;
using System.Net.Http;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace OmegaLauncher.Web;

/// What a VIrage benchmark run is made of, apart from the launcher's window: the routes, the game's
/// environment, the graphics file it measures with and what its result files say. It follows
/// VIrage's launcher contract (docs/launcher.md in VIrage-bench/VIrage).
internal static class VirageRun
{
    // Earlier versions ignore the short presets and require different Series X shadows.
    internal const string MinimumVersion = "1.1.2";
    internal const string ShortTrack = "tracks/portwatch-short.toml";

    internal static bool Supported(string? version) =>
        Version.TryParse(version?.TrimStart('v'), out var number) && number.Major == 1 && number >= Version.Parse(MinimumVersion);

    private const string ReleasesPage = "https://github.com/VIrage-bench/VIrage/releases";

    /// The newest VIrage tag, kept for a few hours in <paramref name="cache"/>. It comes from where
    /// releases/latest redirects, not from the API, so it does not use GitHub's hourly allowance.
    /// <paramref name="client"/> must not follow redirects. A failed look keeps the last answer.
    internal static async Task<string?> LatestAsync(HttpClient client, string cache, DateTimeOffset now)
    {
        string? known = null;
        try
        {
            if (File.Exists(cache) && File.ReadAllText(cache).Split(' ') is [var tag, var at] &&
                DateTimeOffset.TryParse(at, System.Globalization.CultureInfo.InvariantCulture,
                    System.Globalization.DateTimeStyles.RoundtripKind, out var when))
            {
                known = tag;
                if (when <= now && now - when < ModReleaseCheck.Fresh) return tag;
            }
            using var request = new HttpRequestMessage(HttpMethod.Head, ReleasesPage + "/latest");
            request.Headers.UserAgent.ParseAdd("OmegaLauncher/1.0");
            using var response = await client.SendAsync(request);
            string location = response.Headers.Location?.OriginalString ?? "";
            if (!location.StartsWith(ReleasesPage + "/tag/v", StringComparison.Ordinal)) return known;
            string latest = location[(ReleasesPage + "/tag/").Length..];
            if (!Version.TryParse(latest.TrimStart('v'), out _)) return known;
            Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(cache))!);
            File.WriteAllText(cache, latest + " " + now.ToString("O", System.Globalization.CultureInfo.InvariantCulture));
            return latest;
        }
        catch (Exception e) when (e is HttpRequestException or TaskCanceledException or IOException or UnauthorizedAccessException)
        {
            return known;
        }
    }

    internal sealed record Scene(string Id, string Route, string Name, BenchSpots.Spot? Spot = null)
    {
        internal bool PortWatch => Id == "portwatch";
        internal bool Short => Route == ShortTrack;
    }

    /// Id, the route below VIrage's folder, and the name on the Benchmark page.
    internal static readonly Scene[] Routes =
    [
        new("city", "routes/city_60s.flight", "City flight"),
        new("street", "routes/city_brickell_50kmh_60s.flight", "City streets"),
        new("night", "routes/night_fog_60s.flight", "Night and fog"),
        new("fast", "tracks/zones/fast-drive.toml", "Fast drive"),
        new("reference", "tracks/virage-reference.toml", "Full reference"),
    ];

    // Only the launcher's own copy is replaced. The player's benchmarks\spots stays separate.
    internal static void UnpackScenes(string defaults)
    {
        var assembly = typeof(VirageRun).Assembly;
        if (Directory.Exists(defaults)) Directory.Delete(defaults, recursive: true);
        foreach (string name in assembly.GetManifestResourceNames())
        {
            if (name.Replace('\\', '/').Split('/') is not ["bench-custom", var id, var file] ||
                id is "" or "." or ".." || (file != "spot.txt" && file != id + ".toml" && file != id + ".json")) continue;
            string folder = Directory.CreateDirectory(Path.Combine(defaults, "spots", id)).FullName;
            using var source = assembly.GetManifestResourceStream(name)!;
            using var target = File.Create(Path.Combine(folder, file));
            source.CopyTo(target);
        }
    }

    internal static Scene[] Scenes(string mods, string benchmarks, string defaults)
    {
        List<Scene> scenes = [new("portwatch", Routes.Single(r => r.Id == "reference").Route, "PortWatch run"), .. Routes];
        void AddFiles(string directory, string pattern, string prefix)
        {
            string folder = Path.Combine(mods, directory);
            if (!Directory.Exists(folder)) return;
            foreach (string file in Directory.EnumerateFiles(folder, pattern).Order(StringComparer.OrdinalIgnoreCase))
            {
                string route = directory + "/" + Path.GetFileName(file);
                if (Routes.Any(r => r.Route.Equals(route, StringComparison.OrdinalIgnoreCase))) continue;
                string stem = Path.GetFileNameWithoutExtension(file);
                string label = stem.Replace('-', ' ').Replace('_', ' ').Trim();
                if (label.Length > 0) label = char.ToUpperInvariant(label[0]) + label[1..];
                scenes.Add(new(prefix + stem, route, label.Length > 0 ? label : stem));
            }
        }
        AddFiles("tracks/zones", "*.toml", "zone-");
        AddFiles("routes", "*.flight", "flight-");
        foreach (var spot in BenchSpots.List(benchmarks).Concat(BenchSpots.List(defaults))
            .DistinctBy(s => s.Name).OrderBy(s => s.Name, StringComparer.Ordinal))
            scenes.Add(new("spot-" + spot.Name, "", spot.Name + " (Custom)", spot));
        return [.. scenes];
    }

    // Resolve a page id against a fresh list. No page value becomes a file name.
    internal static Scene ChooseScene(Scene[] scenes, string id, Board? board, string length)
    {
        var scene = scenes.SingleOrDefault(s => s.Id == id && (!s.PortWatch || board is not null))
            ?? throw new ArgumentException("Unknown benchmark scene.");
        if (scene.PortWatch) return length switch
        {
            "short" => scene with { Route = ShortTrack, Name = "Downtown" },
            "full" => scene with { Name = "Full reference" },
            _ => throw new ArgumentException("Unknown benchmark length."),
        };
        if (scene.Spot is not null) scene = scene with { Route = $"tracks/omega-spot-{Guid.NewGuid():N}.toml" };
        return scene;
    }

    /// The result of one pass of a route (a plain route has one).
    internal sealed record Pass(string Name, double Fps, double Low1, double P99Ms, int Valid, int Runs);

    /// omega-run.json: everything the history shows, kept beside VIrage's own files.
    internal sealed record Result(string Route, DateTimeOffset Started, int Repeats, bool WarmUp, bool Uncapped,
        string Console, string Runner, string Virage, string Status, string Message, Pass[] Passes, bool PortWatch = false,
        bool Short = false, string? Preset = null)
    {
        internal double Mean(Func<Pass, double> value) => Passes.Length == 0 ? 0 : Passes.Average(value);
    }

    /// Both VIrage tracks and Sandbox scenes start with the same benchmark overrides.
    internal static void PrepareBenchmark(ProcessStartInfo start)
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
            "LARP_FRAME_GENERATION", "LARP_FRAME_RATE", "LARP_FRAME_PACING", "LARP_VSYNC", "LARP_XESS_FG", "LARP_MFG_UNLOCKER",
        }) env.Remove(name);
        // Test builds turn switches off and on while the game runs, which a benchmark must not see.
        env["OMEGA_PLAY_TEST"] = "0";
        env["LARP_MODS_DIR_ONLY"] = "1";
        env["OMEGA_EXCLUSIVE_MODS"] = "1";
        env["OMEGA_SAFE_EXIT"] = "0";
        env["OMEGA_SIMULATION_STEP"] = "0";
        env["OMEGA_PREVIEW_VI_MP"] = "0";
        env["OMEGA_REVIVED_MP"] = "0";
        env["OMEGA_START_MENU"] = "0";
    }

    /// Turns a prepared single player start into a benchmark start: VIrage is the only mod, and the
    /// run has its own data folder and graphics file, so the player's saves and settings stay as they are.
    internal static void Apply(ProcessStartInfo start, string route, int repeats, bool warmUp, string label,
        string mods, string data, string graphics, string run)
    {
        PrepareBenchmark(start);
        var env = start.Environment;
        // A fixed mods folder: the runner's list of pipelines to prepare depends on its path.
        env["LARP_MODS_DIR"] = mods;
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

    /// VIrage 1.1.2 (docs/portwatch.md) uses Low for both ray-traced shadow levels on both
    /// consoles. Short and full runs use the same picture but have separate boards.
    internal sealed record Board(string Id, string Name, bool SeriesX, string Preset, string ShortPreset, string Output, string Shadows);

    internal static readonly Board[] Boards =
    [
        new("x", "Series X", true, "portwatch-series-x", "portwatch-short-series-x", "3840x2160", "low"),
        new("s", "Series S", false, "portwatch-series-s", "portwatch-short-series-s", "1920x1080", "low"),
    ];

    /// The graphics choices a PortWatch preset pins; "" is the title's own default. On NVIDIA it
    /// runs DLSS with Ray Reconstruction and raw reflections: VIrage's seal does not read those and
    /// Omega is tuned with them. The other quality settings go back to the console's own.
    internal static IEnumerable<(string Key, string Value)> PortWatchChanges(Board board, bool nvidia, string upscaler,
        IEnumerable<string> titleKeys)
    {
        string family = nvidia ? "dlss" : upscaler is "fsr" or "xess" ? upscaler : "fsr";
        yield return ("upscaler", family);
        yield return ("upscaler_mode", family == "xess" ? "ultra quality" : "quality");
        yield return ("ray_reconstruction", nvidia ? "on" : "off");
        yield return ("raw_reflections", nvidia ? "on" : "off");
        yield return ("motion_blur", "off");
        foreach (string key in new[] { "texture_detail", "full_reflections", "draw_scale", "crowd_density", "traffic_density" })
            yield return (key, "");
        foreach (string key in titleKeys.Where(key => key is not ("rt_directional_shadows" or "rt_local_shadows")))
            yield return (key, "");
        yield return ("rt_directional_shadows", board.Shadows);
        yield return ("rt_local_shadows", board.Shadows);
    }

    /// Removes what would win over the PortWatch graphics file and sets what is not in it. Called
    /// after <see cref="Apply"/>, which clears any VIrage variables.
    internal static void ApplyPortWatch(ProcessStartInfo start, Board board, bool portWatch, bool shortRun)
    {
        var env = start.Environment;
        foreach (string name in new[] { "LARP_UPSCALER", "LARP_UPSCALER_SCALE", "LARP_RR", "LARP_RR_RAW",
            "LARP_TEXTURE_DETAIL", "LARP_FULL_REFLECTIONS" }) env.Remove(name);
        env["LARP_RESOLUTION"] = board.Output;
        env["LARP_RT"] = "hardware";
        if (env.ContainsKey("LARP_DLSS_PRESET")) env["LARP_DLSS_PRESET"] = "k";
        // Omega would raise Low sun shadows to Medium on either console.
        env["OMEGA_SUN_SHADOWS"] = "0";
        env["OMEGA_SUN_LOW_UP"] = "0";
        // A switch turned by hand in an earlier run must not change this one.
        env["OMEGA_LIVE_SWITCHES"] = "0";
        if (portWatch) env["VIRAGE_PRESET"] = shortRun ? board.ShortPreset : board.Preset;
    }

    /// Downtown is first in a short run and second in full runs and older short runs. A track with
    /// only one pass has no pass folders: VIrage writes it straight into the series folder.
    internal static string? DowntownPass(string series)
    {
        if (!Directory.Exists(series)) return null;
        static bool Finished(string folder) => new[] { "run_01.json", "run_01.csv", "series_summary.json" }
            .All(file => File.Exists(Path.Combine(folder, file)));
        return Directory.EnumerateDirectories(series, "pass_01_vice-city-downtown*")
            .Concat(Directory.EnumerateDirectories(series, "pass_02_vice-city-downtown*"))
            .FirstOrDefault(Finished)
            ?? (Finished(series) && File.ReadAllText(Path.Combine(series, "series_summary.json"))
                .Contains("vice-city-downtown", StringComparison.Ordinal) ? series : null);
    }

    /// The results folder as PortWatch's report page takes it: every finished pass, in its own folder.
    internal static void ZipPasses(string series, string zip)
    {
        string part = zip + ".part";
        File.Delete(part);
        using (var archive = ZipFile.Open(part, ZipArchiveMode.Create))
            foreach (string folder in SeriesFolders(series))
                foreach (string file in Directory.EnumerateFiles(folder))
                    archive.CreateEntryFromFile(file, Path.GetRelativePath(series, file).Replace('\\', '/'));
        File.Move(part, zip, overwrite: true);
    }

    /// The preset a run recorded. Older files only say so for PortWatch runs: never a guess.
    internal static string? PresetOf(Result result) =>
        result.Preset ?? (result.PortWatch ? "PortWatch " + result.Console : null);

    internal static string PresetName(Board? board) => board is null ? "Current settings" : "PortWatch " + board.Name;

    /// "4K, from 1440p, DLSS Quality", from the first measured run's own document, or null.
    internal static string? ResolutionOfRun(string series)
    {
        try
        {
            return SeriesFolders(series) is [var first, ..]
                ? Directory.EnumerateFiles(first, "run_*.json").Order(StringComparer.OrdinalIgnoreCase)
                    .Select(file => Resolution(File.ReadAllText(file))).FirstOrDefault()
                : null;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return null; }
    }

    internal static string? Resolution(string json)
    {
        try
        {
            var document = JsonNode.Parse(json);
            var applied = document?["settings"]?["start"]?["applied"];
            if (Size(applied?["output"]) is not { } output) return null;
            string text = output;
            if (Size(applied?["render"]) is { } render && render != output) text += ", from " + render;
            var settings = document?["port_settings"]?["settings"];
            string upscaler = (string?)settings?["upscaler"] ?? "", mode = (string?)settings?["upscaler_mode"] ?? "";
            string name = upscaler switch { "dlss" => "DLSS", "fsr" => "FSR", "xess" => "XeSS", _ => "" };
            // "default" is the title's own upscaler, whose mode still counts.
            if (name.Length == 0 && upscaler != "default") return text;
            if (mode is "" or "default" or "off") return name.Length == 0 ? text : text + ", " + name;
            string label = char.ToUpperInvariant(mode[0]) + mode[1..];
            return text + ", " + (name.Length == 0 ? label : name + " " + label);
        }
        catch (Exception e) when (e is JsonException or InvalidOperationException or FormatException or ArgumentException)
        {
            return null;
        }

        static string? Size(JsonNode? size) => size is JsonArray { Count: 2 } pair &&
            (int?)pair[0] is int width and > 0 && (int?)pair[1] is int height and > 0
            ? (width, height) switch
            {
                (3840, 2160) => "4K", (2560, 1440) => "1440p", (1920, 1080) => "1080p", (1280, 720) => "720p",
                _ => $"{width}x{height}",
            }
            : null;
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
