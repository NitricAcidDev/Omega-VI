using System.Diagnostics;
using System.Security.Cryptography;
using System.Text;
using System.Globalization;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using System.Xml.Linq;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private static readonly string PreviewRoot = OmegaPaths.Root;
    private static string ProfileRunnerSettings => TestFolder() ?? PlayerProfiles.Root;
    private static readonly string PreviewGraphics = Path.Combine(ProfileRunnerSettings, "settings.ini");
    private static readonly string PreviewRayTracing = Path.Combine(ProfileRunnerSettings, "ray-tracing.txt");
    private static string PreviewRt => File.Exists(PreviewRayTracing) &&
        File.ReadAllText(PreviewRayTracing).Trim() == "off" ? "off" : "hardware";
    private static readonly string PreviewResolution = Path.Combine(ProfileRunnerSettings, "output.txt");

    private sealed record PreviewSetting(string Key, string Page, string Label, string Help,
        string When, string Reason, bool AtLaunch, string[] Choices, string Value, string? DefaultValue);

    private static string? PreviewRunnerExe()
    {
        var root = RunnerPackage.Root;
        var selection = Path.Combine(root, "current.txt");
        if (!File.Exists(selection)) return null;
        var slot = File.ReadAllText(selection).Trim();
        if (!Regex.IsMatch(slot, RunnerPackage.SlotNamePattern)) return null;
        var exe = Path.Combine(root, slot, "omega.exe");
        return File.Exists(exe) ? exe : null;
    }

    private static (string Key, string Value)? PreviewEntry(string line)
    {
        line = line.Trim();
        if (line.Length == 0 || line[0] is ';' or '#' or '[') return null;
        int equals = line.IndexOf('=');
        if (equals <= 0) return null;
        string value = line[(equals + 1)..];
        int comment = value.IndexOfAny([';', '#']);
        if (comment >= 0) value = value[..comment];
        return (line[..equals].Trim(), value.Trim());
    }

    private static PreviewSetting[] PreviewCatalog(string? exe, string? snapshot = null)
    {
        if (exe is null) return [];
        var path = Path.Combine(Path.GetDirectoryName(exe)!, "graphics.tsv");
        if (!File.Exists(path)) return [];
        Dictionary<string, string> values = new(StringComparer.Ordinal);
        if (File.Exists(PreviewGraphics))
        {
            foreach (string line in File.ReadLines(PreviewGraphics))
                if (PreviewEntry(line) is { } entry) values[entry.Key] = entry.Value;
        }
        string output = File.Exists(PreviewResolution) ? File.ReadAllText(PreviewResolution).Trim() : "";
        var titleDefaults = new Dictionary<string, string>(StringComparer.Ordinal);
        if (snapshot is not null && File.Exists(snapshot))
        {
            foreach (var line in File.ReadLines(snapshot))
            {
                int split = line.IndexOf('\t');
                if (split > 0 && split < line.Length - 1)
                    titleDefaults[line[..split]] = line[(split + 1)..];
            }
        }
        List<PreviewSetting> settings = [];
        foreach (string line in File.ReadLines(path))
        {
            string[] fields = line.Split('\t');
            if (fields.Length < 8 || !Regex.IsMatch(fields[0], @"\A[a-z][a-z0-9_]*\z") ||
                fields[1] is not ("picture" or "untested") ||
                fields[6] is not ("" or "LARP_RESOLUTION")) continue;
            if (fields[0] == "desired_fps") continue;
            bool atLaunch = fields[6] == "LARP_RESOLUTION";
            const string prefix = "@default=";
            bool hasDefault = fields[7].StartsWith(prefix, StringComparison.Ordinal);
            string? fallback = hasDefault ? fields[7][prefix.Length..] : titleDefaults.GetValueOrDefault(fields[0]);
            string[] choices = fields[(hasDefault ? 8 : 7)..];
            if (choices.Length == 0) continue;
            string value = atLaunch ? output : values.GetValueOrDefault(fields[0], "");
            // Saved when the row was a switch between 16x and the game's own level. The runner
            // reads these the same way.
            if (fields[0] == "anisotropic_filtering" && !choices.Contains(value, StringComparer.Ordinal))
                value = value switch { "on" => "16x", "off" => "game", _ => value };
            if (!choices.Contains(value, StringComparer.Ordinal)) value = "";
            settings.Add(new(fields[0], fields[1], fields[2], fields[3], fields[4], fields[5],
                atLaunch, choices, value, fallback));
        }
        return [.. settings];
    }

    private static string? PreviewDefaultsPath(string? game, bool seriesX)
    {
        if (game is null) return null;
        var exe = new FileInfo(game);
        if (!exe.Exists) return null;
        string identity = $"{exe.FullName}|{exe.Length}|{exe.LastWriteTimeUtc.Ticks}|{seriesX}";
        string key = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(identity)));
        return Path.Combine(PreviewRoot, $"title-defaults-{key}.tsv");
    }

    private static readonly string[] QualityLevels = ["low", "medium", "high", "ultra"];

    private static bool CanApplyQuality(PreviewSetting row) =>
        row.Page == "untested" && QualityLevels.All(level => row.Choices.Contains(level, StringComparer.Ordinal));

    private static object SetPreviewQuality(JsonObject args)
    {
        if (RunnerIsRunning()) throw new InvalidOperationException("Close the game before applying a quality preset.");
        string value = Str(args, "value");
        if (value.Length != 0 && !QualityLevels.Contains(value, StringComparer.Ordinal))
            throw new ArgumentException("Unknown quality level.");
        var rows = PreviewCatalog(PreviewRunnerExe()).Where(CanApplyQuality).ToArray();
        if (rows.Length == 0) throw new InvalidOperationException("The runner has no quality settings to update.");
        List<string> lines = File.Exists(PreviewGraphics) ? [.. File.ReadAllLines(PreviewGraphics)] : [];
        foreach (var row in rows) EditPreviewEntry(lines, row, value);
        Directory.CreateDirectory(PreviewRoot);
        WritePreviewFile(PreviewGraphics, lines);
        return new { toast = $"Updated {rows.Length} advanced quality settings." };
    }

    private object PreviewState()
    {
        var rows = PreviewCatalog(PreviewRunnerExe(), PreviewDefaultsPath(GamePath(), settings.SeriesX));
        var output = rows.SingleOrDefault(row => row.AtLaunch);
        // With the switch off, still let players pin the title's usual 16:9 size.
        string wide = output is null ? "" :
            RunnerEnvironment.OutputResolution("", output.Choices, fillWideScreens: true, GameMonitor);
        var mode = Array.FindIndex(rows, row => row.Key == "upscaler_mode");
        if (mode >= 0)
            rows[mode] = rows[mode] with { DefaultValue = "quality" };
        var transparency = Array.FindIndex(rows, row => row.Key == "stats_transparency");
        if (transparency >= 0 && byte.TryParse(fileValues.GetValueOrDefault("OMEGA_PANEL_SEE"), out byte previous))
            rows[transparency] = rows[transparency] with { DefaultValue = $"{Math.Min((int)previous, 100)}%" };
        var quality = rows.Where(CanApplyQuality).Select(row => row.Value).Distinct(StringComparer.Ordinal).ToArray();

        return new { installed = rows.Length > 0, playing = RunnerIsRunning(), rt = PreviewRt, rows,
            wideAvailable = wide.Length > 0, autoOutput = settings.FillWideScreens ? wide : "",
            qualityAvailable = quality.Length != 0, quality = quality.Length == 1 ? quality[0] : null };
    }

    private void SetOutputResolution(ProcessStartInfo start, PreviewSetting[] catalog, bool benchmark = false)
    {
        start.Environment.Remove("LARP_RESOLUTION");
        if (catalog.SingleOrDefault(row => row.AtLaunch) is not { } output) return;
        string resolution = RunnerEnvironment.OutputResolution(output.Value, output.Choices,
            settings.FillWideScreens, GameMonitor, benchmark);
        if (resolution.Length > 0) start.Environment["LARP_RESOLUTION"] = resolution;
    }

    private string PreviewCacheDirectory() => settings.CacheFolder is { Length: > 0 } custom
        ? LegacyNames.CacheDirectory(custom) : Path.Combine(PreviewRoot, "cache");

    /// Apply launcher-selected environment switches to the next runner launch.
    private void ApplyAdvancedEnvironment(ProcessStartInfo start)
    {
        if (!testing) InitializeDefaultSettings();
        if (GamePath() is { } launched && GameFolder.IsThisTitle(launched, GameExe))
            RunnerEnvironment.Apply(start, GameDlc.ForLaunch(fileValues, DlcScan()));
        else
            RunnerEnvironment.Apply(start, fileValues);
        // The owner's own builds measure their switches while the game is played, unless turned off.
        if (Launcher.IsDeveloper && !fileValues.ContainsKey("OMEGA_ENV_OMEGA_PLAY_TEST"))
            start.Environment.TryAdd("OMEGA_PLAY_TEST", "1");
        // The runner gives LARP_RR precedence over its settings file. On the first-run
        // defaults, or a choice saved as Omega FPS, let the explicit Off reach the runner.
        if (fileValues.GetValueOrDefault(QualitySelectionKey) is DefaultSelection or "fps" &&
            ReadLinesIfPresent(PreviewGraphics)?.Select(PreviewEntry)
                .LastOrDefault(entry => entry?.Key == "ray_reconstruction")?.Value.Equals("off", StringComparison.OrdinalIgnoreCase) == true)
            start.Environment.Remove("LARP_RR");
    }

    private ProcessStartInfo WithPreviewLimits(ProcessStartInfo start)
    {
        if (string.IsNullOrEmpty(settings.CpuLimit) && string.IsNullOrEmpty(settings.RamLimit))
            return start;
        var worker = new ProcessStartInfo(Environment.ProcessPath ?? throw new IOException("Could not find Omega Launcher."))
        {
            WorkingDirectory = start.WorkingDirectory,
            UseShellExecute = false,
            CreateNoWindow = true,
            RedirectStandardOutput = true,
            RedirectStandardError = true,
        };
        worker.Environment.Clear();
        foreach (var pair in start.Environment) worker.Environment[pair.Key] = pair.Value;
        foreach (var arg in new[] { "--limited-preview", settings.CpuLimit, settings.RamLimit, start.FileName })
            worker.ArgumentList.Add(arg);
        foreach (var arg in start.ArgumentList) worker.ArgumentList.Add(arg);
        return worker;
    }

    internal static int RunLimitedPreview(string[] args)
    {
        try
        {
            if (!CpuLimits.Contains(args[1]) || !RamLimits.Contains(args[2]) ||
                PreviewRunnerExe() is not { } runner || !string.Equals(runner, args[3], StringComparison.OrdinalIgnoreCase) ||
                args.Length < 5 || args[4] != "run")
                throw new ArgumentException("Invalid resource-limited launch.");
            return OmegaProcessLimits.Run(runner, args[4..], Path.GetDirectoryName(runner)!,
                args[1].Length == 0 ? 0 : int.Parse(args[1], CultureInfo.InvariantCulture),
                args[2].Length == 0 ? 0 : int.Parse(args[2], CultureInfo.InvariantCulture));
        }
        catch (Exception error) when (error is ArgumentException or IOException or System.ComponentModel.Win32Exception)
        {
            Console.Error.WriteLine(error.Message);
            return 1;
        }
    }

    private bool LaunchIdle => !launchPending && !installingRunner && !kerosenePending && !viMpPending &&
        !keroseneMultiPending && !meritlinePending && !revivedMpPending && !viragePending && !RestoringSaves;

    private static object? SetPreviewGraphics(JsonObject args)
    {
        string key = Str(args, "key");
        // Omega: the Discord switch is read by the running game from settings.ini.
        if (RunnerIsRunning() && key != "discord_presence") throw new InvalidOperationException("Use F1 while the game is running.");
        string value = Str(args, "value");
        if (key == "preview_rt" && value is "off" or "hardware")
        {
            Directory.CreateDirectory(PreviewRoot);
            WritePreviewFile(PreviewRayTracing, [value]);
            return null;
        }
        var setting = PreviewCatalog(PreviewRunnerExe()).SingleOrDefault(row => row.Key == key);
        if (setting is null || (value.Length > 0 && !setting.Choices.Contains(value, StringComparer.Ordinal)))
            throw new ArgumentException("That graphics value is unavailable.");
        Directory.CreateDirectory(PreviewRoot);
        if (setting.AtLaunch)
        {
            WritePreviewFile(PreviewResolution, [value]);
            return null;
        }

        List<string> lines = File.Exists(PreviewGraphics) ? [.. File.ReadAllLines(PreviewGraphics)] : [];
        EditPreviewEntry(lines, setting, value);
        WritePreviewFile(PreviewGraphics, lines);
        return null;
    }

    private static void EditPreviewEntry(List<string> lines, PreviewSetting setting, string value)
    {
        string key = setting.Key;
        int existing = lines.FindLastIndex(line => PreviewEntry(line)?.Key == key);
        string entry = $"{key} = {(value.Length > 0 ? value : "default")}";
        if (existing >= 0)
        {
            string previous = lines[existing];
            int comment = previous.IndexOfAny([';', '#']);
            lines[existing] = comment >= 0 ? $"{entry} {previous[comment..]}" : entry;
        }
        else
        {
            string header = $"[{setting.Page}]";
            int section = lines.FindIndex(line => line.Trim() == header);
            if (section < 0) lines.AddRange([header, entry]);
            else lines.Insert(section + 1, entry);
        }
    }

    private static void WritePreviewFile(string path, IEnumerable<string> lines)
    {
        string directory = Path.GetDirectoryName(path)!;
        Directory.CreateDirectory(directory);
        var temp = Path.Combine(directory, $"{Guid.NewGuid():N}.tmp");
        try
        {
            File.WriteAllLines(temp, lines);
            File.Move(temp, path, overwrite: true);
        }
        finally { File.Delete(temp); }
    }

    private object? LaunchPreview(bool shadersOnly, bool viMpBrowser = false, bool keroseneSession = false,
        string? keroseneSave = null, string? lobbyCode = null, bool sandbox = false, bool openKeroseneLobby = false,
        bool soloSandbox = false, bool singleDirect = false, BenchmarkPlan? benchmark = null, ScenePlan? testScene = null)
    {
        // A PortWatch benchmark runs as its own console whatever the player has chosen.
        bool seriesX = benchmark?.Board?.SeriesX ?? settings.SeriesX;
        string? exe = GamePath();
        string? runner = PreviewRunnerExe();
        if (exe is null || runner is null || !LaunchIdle || RunnerIsRunning())
            return new { toast = "Choose a game folder and close any running game before starting Omega." };
        bool antiCheatActive = AntiCheatProcesses.Any(name =>
        {
            var processes = Process.GetProcessesByName(name);
            foreach (var process in processes) process.Dispose();
            return processes.Length > 0;
        });
        if (antiCheatActive)
            return new { toast = "Close the running anti-cheat game before starting Omega." };

        if (keroseneSession || sandbox || openKeroseneLobby)
            return new { toast = "Kerosene Multiplayer is retired in Omega Runner NG. Use Mods → ReVIvedMP for multiplayer." };
        const bool coOpReady = false;
        bool thisTitle = GameFolder.IsThisTitle(exe, GameExe);
        if (!thisTitle && (sandbox || soloSandbox || viMpBrowser || benchmark is not null || testScene is not null))
            return new { toast = "Sandbox, multiplayer, benchmarks and test scenes stay on this title." };
        bool storyStart = !shadersOnly && !keroseneSession && !sandbox;
        bool viMp = thisTitle && storyStart && settings.ViMpOn && ViMpInstalled && ViMpGameSupported(exe);

        if (viMpBrowser && !viMp) return new { toast = "Enable VI-MP and select game build 1.0.2.1." };
        var start = new ProcessStartInfo(runner)
        {
            WorkingDirectory = Path.GetDirectoryName(runner)!,
            UseShellExecute = false,
            CreateNoWindow = true,
            RedirectStandardOutput = true,
            RedirectStandardError = true,
        };
        string[] arguments = shadersOnly
            ? ["prepare-shaders", Path.GetDirectoryName(exe)!, "--pipelines"]
            : ["run", exe, "--execute", "--console", seriesX ? "series-x" : "series-s"];
        foreach (string argument in arguments) start.ArgumentList.Add(argument);
        var slot = start.WorkingDirectory;
        start.Environment["LARP_GAME_DIR"] = Path.GetDirectoryName(exe)!;
        start.Environment["LARP_LOG"] = "info";
        start.Environment["NO_COLOR"] = "1";
        SetRunnerVersion(start);
        start.Environment["LARP_SHADER_REPLACE"] = Path.Combine(slot, "shader-replace");
        start.Environment["LARP_DLSS_PATH"] = Path.Combine(slot, "dlss");
        string streamline = settings.StreamlineFolder is { Length: > 0 } custom
            ? custom : Path.Combine(slot, "streamline");
        if (!PreviewStreamlinePresent(streamline))
            return new { toast = "Choose a Streamline folder containing sl.interposer.dll and sl.common.dll, or clear the override to use the bundled SDK." };
        start.Environment["LARP_STREAMLINE_DIR"] = streamline;
        start.Environment["LARP_FSR_PATH"] = Path.Combine(slot, "fsr");
        start.Environment["LARP_XESS_PATH"] = Path.Combine(slot, "xess");
        // Omega Runner NG reads LARP_MNK_BINDINGS; without it the runner made a default
        // bindings.ini beside its exe and ignored the profile's keys. Runner patch 74 also
        // accepts DARNER_MNK_BINDINGS, which older launchers sent.
        start.Environment["LARP_MNK_BINDINGS"] = BindingsFile();
        start.Environment["DARNER_MNK_BINDINGS"] = BindingsFile();
        start.Environment["LARP_RT"] = PreviewRt;
        // F1 saves the launcher's own settings there, for the next start.
        start.Environment["OMEGA_LAUNCHER_PREFS"] = SettingsFile();
        start.Environment["OMEGA_PREVIEW_VI_MP"] = viMp ? "1" : "0";
        start.Environment["OMEGA_PREVIEW_KEROSENE_MP"] = coOpReady ? "1" : "0";
        start.Environment["OMEGA_SANDBOX_AVAILABLE"] = "0";
        start.Environment["OMEGA_OFFLINE_SESSION"] = storyStart && !viMpBrowser ? "1" : "0";
        start.Environment["OMEGA_SESSION_MULTIPLAYER"] = viMpBrowser ? "1" : "0";
        // ReVIvedMP opens Host or Join after the runner closes.
        start.Environment["OMEGA_REVIVED_MP"] = !RevivedMpInstalled ? "0" : settings.RevivedMpOn ? "1" : "off";
        start.Environment["OMEGA_KEROSENE_OPEN_LOBBY"] = openKeroseneLobby ? "1" : "0";
        // The start menu's Single Player page: which mode this run plays, and whether Sandbox
        // can start (its saves, or the chapter one save that makes them, exist).
        soloSandbox &= storyStart;
        start.Environment["OMEGA_SINGLE_MODE"] = soloSandbox ? "sandbox" : "story";
        // What the Discord presence says (story, sandbox, vimp, revived, kerosene), and the folder
        // of the multiplayer mod's log it reads the server and player count from (none here).
        start.Environment["OMEGA_PRESENCE_MODE"] = soloSandbox ? "sandbox" : "story";
        start.Environment.Remove("OMEGA_PRESENCE_LOG_DIR");
        // Picked on the Single Player page: the runner goes straight into the game once ready.
        start.Environment["OMEGA_SINGLE_DIRECT"] = storyStart && singleDirect ? "1" : "0";
        start.Environment["OMEGA_SOLO_SANDBOX"] = thisTitle && storyStart && SoloSandboxReady(exe, repo) ? "1" : "0";
        start.Environment.Remove("OMEGA_SANDBOX");
        start.Environment.Remove("OMEGA_MODE_PLAYTIME_DIR");
        start.Environment.Remove("OMEGA_COOP_SAVE_DIR");
        start.Environment.Remove("OMEGA_SHARED_TITLE_STORAGE");
        start.Environment.Remove("OMEGA_STORY_MODS_DIR");
        start.Environment.Remove("VIMP_SERVER");
        start.Environment.Remove("VIMP_FREEROAM");
        start.Environment.Remove("VIMP_NUI_HOST");
        start.Environment.Remove("VIMP_LOG_UPLOAD");
        start.Environment.Remove("OMEGA_CUSTOM_MODS_DIR");
        if (!shadersOnly && thisTitle)
        {
            start.Environment["LARP_MODS_DIR"] = KeroseneMods;
            if (settings.CustomModsOn) start.Environment["OMEGA_CUSTOM_MODS_DIR"] = CustomModsFolder;
            start.Environment["VICTORY_ACH_DIR"] = Path.Combine(PlayerProfiles.Root, "meritline");
        }
        else if (!shadersOnly)
        {
            start.Environment["LARP_NO_MODS"] = "1";
        }
        start.Environment["OMEGA_COOP_PADS"] = "0";
        start.Environment["OMEGA_PREVIEW_TRAINER"] = "0";
        // Only the pipelines used before load at startup; the full list only when preparing shaders. A value set outside wins.
        start.Environment["LARP_LAZY_PIPELINES"] = shadersOnly ? "0" : Environment.GetEnvironmentVariable("LARP_LAZY_PIPELINES") ?? "1";
        start.Environment["LARP_DATA_DIR"] = PlayerProfiles.Data;
        start.Environment["LARP_CACHE_DIR"] = PreviewCacheDirectory();
        start.Environment["OMEGA_GRAPHICS_FILE"] = PreviewGraphics;
        if (thisTitle && !shadersOnly && PreviewDefaultsPath(exe, seriesX) is { } defaults)
            start.Environment["OMEGA_GRAPHICS_DEFAULTS"] = defaults;
        if (!testing) SyncFile();
        if (!shadersOnly)
        {
            start.Environment["OMEGA_PHOTOS_DIR"] = fileValues.GetValueOrDefault("OMEGA_PHOTOS_DIR", "");
            start.Environment["OMEGA_PICTURES_DIR"] = Environment.GetFolderPath(Environment.SpecialFolder.MyPictures);
        }
        if (shadersOnly && int.TryParse(fileValues.GetValueOrDefault("OMEGA_PRELOAD_JOBS"),
            NumberStyles.None, CultureInfo.InvariantCulture, out int workers) && workers is >= 1 and <= 256)
        {
            start.ArgumentList.Add("--jobs");
            start.ArgumentList.Add(workers.ToString(CultureInfo.InvariantCulture));
        }
        start.Environment["OMEGA_START_MENU"] =
            !thisTitle || !storyStart || (!openKeroseneLobby && fileValues.GetValueOrDefault("OMEGA_OMEGA_START_MENU", "") == "0") ? "0" : "1";
        if (keroseneSession)
        {
            start.Environment["LARP_MODS_DIR"] = KeroseneSessionMods;
            start.Environment["LARP_NO_MODS"] = "0";
            // Keep the isolated data root as a fallback for older runners.
            // Current runners share title storage and change only the save path.
            string titleId = SaveTitleDirectory(exe);
            start.Environment["OMEGA_SHARED_TITLE_STORAGE"] = Path.Combine(start.Environment["LARP_DATA_DIR"]!, titleId, "storage");
            start.Environment["LARP_DATA_DIR"] = KeroseneSessionSaves;
            start.Environment["OMEGA_COOP_SAVE_DIR"] = Path.Combine(KeroseneSessionSaves, titleId, "saves");
            start.Environment["OMEGA_STORY_MODS_DIR"] = KeroseneMods;
        }
        start.Environment["OMEGA_FLUXER_URL"] = FluxerInvite;
        // The start menu always draws its built-in tiles.
        start.Environment.Remove("OMEGA_MENU_ART_DIR");
        if (fileValues.GetValueOrDefault("OMEGA_PROMPTS") is ("keys" or "playstation" or "xbox" or "auto") and var prompt)
            start.Environment["LARP_PROMPTS"] = prompt;
        if (fileValues.GetValueOrDefault("OMEGA_DS_TRIGGERS") == "0")
            start.Environment["LARP_DS_TRIGGERS"] = "0";
        if (fileValues.GetValueOrDefault("OMEGA_DS_LIGHTBAR") is { Length: > 0 } color)
            start.Environment["LARP_DS_LIGHTBAR"] = color;
        if (fileValues.GetValueOrDefault("OMEGA_MOUSE_KEYBOARD") == "0")
            start.Environment["LARP_MNK"] = "0";
        start.Environment["LARP_PERF_OVERLAY"] = settings.Diagnostics ? "1" :
            fileValues.GetValueOrDefault("OMEGA_FPS_LINE", "1") switch { "0" => "0", "compact" => "compact", _ => "simple" };
        start.Environment["OMEGA_WINDOW_STATS"] = settings.WindowTitleStats ? "1" : "0";
        start.Environment["OMEGA_FG_FPS_CAP"] = fileValues.GetValueOrDefault("OMEGA_FG_FPS_CAP", "");
        start.Environment["OMEGA_PANEL_SEE"] = fileValues.GetValueOrDefault("OMEGA_PANEL_SEE", "");
        start.Environment["OMEGA_HUD_SIDE"] = fileValues.GetValueOrDefault("OMEGA_HUD_SIDE", "left");
        foreach (string group in new[] { "FPS", "GAME", "PICTURE", "GPU", "MEMORY", "CPU", "SPECS", "GRAPHS" })
        {
            string key = "OMEGA_PANEL_" + group;
            start.Environment[key] = fileValues.GetValueOrDefault(key) == "0" ? "0" : "1";
        }
        if (!shadersOnly && fileValues.GetValueOrDefault("OMEGA_VRAM_BUDGET_MB", "") is
            "4096" or "6144" or "8192" or "10240" or "12288")
        {
            start.ArgumentList.Add("--card-budget");
            start.ArgumentList.Add(fileValues["OMEGA_VRAM_BUDGET_MB"]);
        }
        var catalog = PreviewCatalog(runner, PreviewDefaultsPath(exe, seriesX));
        start.Environment.Remove("LARP_DLSS_PRESET");
        var dlssPreset = fileValues.GetValueOrDefault("OMEGA_DLSS_PRESET", "");
        if (dlssPreset == "auto")
        {
            var mode = catalog.SingleOrDefault(row => row.Key == "upscaler_mode");
            dlssPreset = (mode is { Value.Length: > 0 } ? mode.Value : mode?.DefaultValue) switch
            {
                "performance" => "m",
                "ultra performance" => "l",
                _ => "k",
            };
        }
        if (dlssPreset is "j" or "k" or "l" or "m") start.Environment["LARP_DLSS_PRESET"] = dlssPreset;
        MfgUnlock.Apply(start, slot, fileValues);
        start.Environment.Remove("LARP_XESS_FG");
        var frames = catalog.SingleOrDefault(row => row.Key == "frame_generation")?.Value;
        if (catalog.SingleOrDefault(row => row.Key == "frame_generator")?.Value == "xess" &&
            frames is "2x" or "3x" or "4x")
            start.Environment["LARP_XESS_FG"] = frames[..1];
        SetOutputResolution(start, catalog, benchmark: benchmark is not null);
        // The preview uses its own runner's cache and SDK layout.
        if (!shadersOnly)
        {
            start.Environment["OMEGA_PREVIEW_RESTART_REQUEST"] =
                Path.Combine(StateDir, $"restart-{Guid.NewGuid():N}.request");
            Directory.CreateDirectory(StateDir);

        }
        Directory.CreateDirectory(PreviewRoot);
        if (!shadersOnly)
        {
            var titleArguments = GameArguments.Split(settings.LaunchArgs);
            if (fileValues.GetValueOrDefault("OMEGA_SKIP_BINK") == "1") titleArguments.Insert(0, "-skipToIIS");
            if (titleArguments.Count > 0)
            {
                start.ArgumentList.Add("--");
                foreach (string argument in titleArguments) start.ArgumentList.Add(argument);
            }
        }
        ApplyAdvancedEnvironment(start);
        // The picker and automatic close need the runner's window, not the limits helper's process.
        if (!shadersOnly && !viMpBrowser && testScene?.Folder is null) start = WithPreviewLimits(start);
        if (Environment.GetEnvironmentVariable("OMEGA_LAUNCHER_DRY_RUN") == "1")
        {
            Directory.CreateDirectory(StateDir);
            File.WriteAllLines(Path.Combine(StateDir, "dry-run.txt"), [start.FileName, .. start.ArgumentList]);
            return new { toast = "Launch arguments written to dry-run.txt." };
        }
        Directory.CreateDirectory(start.Environment["LARP_CACHE_DIR"]!);
        if (shadersOnly)
        {
            WarmupStarted(ShaderCacheNotice(exe));
            _ = TrackShaders(start);
            return null;
        }
        // Single player only: a multiplayer session or a benchmark never has VISE beside the runner.
        if (PrepareVise(slot, storyStart && !viMp && benchmark is null && testScene is null) is { } viseError) return new { toast = viseError };
        if (testScene is not null)
        {
            try
            {
                PrepareTestScene(start, slot, exe, testScene, catalog);
                LockSandboxAchievements(start);
                if (testScene.Folder is { } run) sceneRun = RunSceneGame(start, run, testScene);
                else TrackRun(start);
                return null;
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException or InvalidDataException)
            {
                return new { toast = "Could not open the test scene. " + e.Message };
            }
        }
        if (benchmark is not null)
        {
            benchmarkRun = TrackBenchmark(start, benchmark, exe, catalog);
            return null;
        }
        // Omega's own native keys (runner\native-input, built beside the runner): Story only.
        if (thisTitle && storyStart && !viMp && HasNativeKeys(slot))
        {
            start.Environment["OMEGA_NATIVE_BINDS"] = "1";
            start.Environment["OMEGA_NATIVE_BINDS_DATA"] = ModFolders.Resolve("native-binds");
        }
        else start.Environment.Remove("OMEGA_NATIVE_BINDS");
        if (viMpBrowser)
        {
            using var browser = OpenViMpBrowser(start);
            return null;
        }
        if (thisTitle && storyStart) ImportMeritline();
        if (thisTitle && !TryApplyModSwitches(soloSandbox)) return new { toast = modSwitchError };
        string storySaves = PlayerProfiles.Data;
        if (PlayerProfiles.Active == 0)
            CopyPreviewSaves(exe, Path.Combine(OmegaPaths.Root, LegacyNames.OldStorageFolder, "data"), storySaves);
        if (thisTitle) SetModFile(CoopPlugin(Path.GetDirectoryName(exe)!), false);
        TemporaryKeroseneSession? temporarySession = null;
        if (keroseneSession)
        {
            string titleId = SaveTitleDirectory(exe);
            PrepareKeroseneSessionMods(KeroseneSessionMods, lobbyCode);
            if (string.IsNullOrEmpty(lobbyCode))
            {
                SeedKeroseneChapterOne(exe, storySaves, keroseneSave);
                CopyKeroseneProfileSettings(titleId, storySaves);
                CopyKerosenePlayerProfiles(Path.Combine(storySaves, titleId, "saves"),
                    Path.Combine(KeroseneSessionSaves, titleId, "saves"), onlyIfMissing: true);
                SeedKeroseneAutosave(titleId);
            }
            else
            {
                temporarySession = PrepareKeroseneGuest(start, titleId, storySaves, keroseneSave);
            }
        }
        else if (sandbox)
        {
            temporarySession = PrepareSandbox(start, exe, storySaves, lobbyCode);
        }
        else if (soloSandbox)
        {
            try
            {
                PrepareSoloSandbox(start, exe, storySaves, repo);
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException or InvalidDataException)
            {
                return new { toast = "Could not open Sandbox. " + e.Message };
            }
        }
        if (sandbox || soloSandbox) LockSandboxAchievements(start);
        // Settings changed in Sandbox come back to Story too.
        if (storyStart && !soloSandbox) SyncSoloSandboxProfile(SaveTitleDirectory(exe), storySaves);
        TrackRun(start, temporarySession, lobbyCode, keroseneSave);
        return null;
    }

    private static string SaveTitleDirectory(string game)
    {
        string manifest = Path.Combine(Path.GetDirectoryName(game)!, "MicrosoftGame.config");
        uint titleId = 0;
        if (File.Exists(manifest))
        {
            var root = XDocument.Load(manifest).Root;
            string? id = root?.Elements().FirstOrDefault(child => child.Name.LocalName == "TitleId")?.Value;
            if (id is not null && !uint.TryParse(id, NumberStyles.HexNumber, CultureInfo.InvariantCulture, out titleId))
                throw new InvalidDataException("The game manifest has an invalid title ID.");
        }
        return titleId.ToString("X8", CultureInfo.InvariantCulture);
    }

    private static void CopyPreviewSaves(string game, string sourceRoot, string data, string[]? folders = null)
    {
        string directory = SaveTitleDirectory(game);
        string source = Path.Combine(sourceRoot, directory);
        string target = Path.Combine(data, directory);
        if (Directory.Exists(target) || !Directory.Exists(source)) return;
        string[] copy = folders ?? ["saves", "storage"];
        if (!copy.Any(name => Directory.Exists(Path.Combine(source, name)))) return;
        Directory.CreateDirectory(data);
        string pending = Path.Combine(data, $".import-{Guid.NewGuid():N}");
        Directory.CreateDirectory(pending);
        try
        {
            foreach (string name in copy)
            {
                string from = Path.Combine(source, name);
                if (Directory.Exists(from)) CopyPreviewDirectory(from, Path.Combine(pending, name));
            }
            foreach (string name in new[] { PlaytimeFile, "omega-playtime-estimate.txt" })
            {
                string meter = Path.Combine(source, name);
                if (folders is null && File.Exists(meter) && (File.GetAttributes(meter) & FileAttributes.ReparsePoint) == 0)
                    File.Copy(meter, Path.Combine(pending, name));
            }
            Directory.Move(pending, target);
        }
        finally
        {
            if (Directory.Exists(pending)) Directory.Delete(pending, recursive: true);
        }
    }

    private static void CopyPreviewDirectory(string source, string target)
    {
        if ((File.GetAttributes(source) & FileAttributes.ReparsePoint) != 0)
            throw new IOException("The save directory contains a link. Choose a regular save directory.");
        Directory.CreateDirectory(target);
        foreach (string file in Directory.EnumerateFiles(source))
        {
            if ((File.GetAttributes(file) & FileAttributes.ReparsePoint) != 0)
                throw new IOException("The save directory contains a linked file.");
            File.Copy(file, Path.Combine(target, Path.GetFileName(file)));
        }
        foreach (string directory in Directory.EnumerateDirectories(source))
            CopyPreviewDirectory(directory, Path.Combine(target, Path.GetFileName(directory)));
    }

    /// Whether the runner in `slot` has Omega's native keys beside it. A runner installed from a release
    /// package has none yet: the released launcher carries them and puts them there.
    private static bool HasNativeKeys(string slot) =>
        EnsureSlotFile(Path.Combine(slot, "native-binds", "omega_input.dll"), "native-keys.dll");

    private static bool EnsureSlotFile(string dll, string resource)
    {
        if (File.Exists(dll)) return true;
        using var carried = typeof(Backend).Assembly.GetManifestResourceStream(resource);
        if (carried is null) return false;
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(dll)!);
            string pending = dll + ".pending";
            using (var file = File.Create(pending)) carried.CopyTo(file);
            File.Move(pending, dll);
            return true;
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException) { return false; }
    }
}
