using System.Diagnostics;
using System.Globalization;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

internal sealed partial class WebLauncher
{
    private readonly Backend backend;
}

/// What the page asks for, done the way the classic window does it: the same
/// settings files (settings.json beside the launcher's logs, and the runner's
/// victory-settings.txt that the F1 menu also writes), the same play.ps1
/// arguments, shader preparation, ScriptHook VI, the System check and its
/// fixes, and updates. The page holds no state of its own: it shows `Values()`
/// and `State()`, and sends changes back with `set`.
internal sealed partial class Backend
{
    private readonly WebLauncher window;
    private readonly string? repo = FindCheckout();
    private readonly System.Windows.Forms.Timer sync = new() { Interval = 1000 };
    /// Checks GitHub for updates while the launcher is open, not only at start.
    private readonly System.Windows.Forms.Timer updateTimer = new() { Interval = 5 * 60 * 1000 };
    private Settings settings;
    private Settings lastSaved;
    private Dictionary<string, string> fileValues;

    public Backend(WebLauncher window)
    {
        this.window = window;
        settings = lastSaved = Normalize(ReadSettings());
        if (string.IsNullOrWhiteSpace(settings.Folder) && FindLocalGame() is { } found)
            settings = settings with { Folder = found };
        if (!NvidiaRunnerAvailable)
            settings = settings with { Nvidia = false };
        fileValues = TryReadFile(out var file) ? file : [];
        // The F1 menu's saved values win over the launcher's own, as in the classic window.
        foreach (var (key, value) in fileValues)
            ApplyMirror(key, value);
        sync.Tick += (_, _) =>
        {
            SyncFile();
            // Speed, time left and free memory move on the Warm-up page between lines.
            if (shaderProcess is not null)
            {
                if (shaderDarner) ReadDarnerProgress();
                PushState();
            }
        };
        sync.Start();
        updateTimer.Tick += (_, _) => CheckForUpdates(quiet: true);
        updateTimer.Start();
        _ = Task.Run(DetectRunnerFeatures);
    }

    /// Values a hand edit or an older launcher left that play.ps1 would refuse, made valid
    /// the way the classic window reads them.
    private static Settings Normalize(Settings s) => s with
    {
        FrameLimit = FrameLimits.Contains(s.FrameLimit) ? s.FrameLimit : null,
        CpuLimit = CpuLimits.Contains(s.CpuLimit) ? s.CpuLimit : "",
        RamLimit = RamLimits.Contains(s.RamLimit) ? s.RamLimit : "",
        FrameGeneration = FrameMultipliers.Contains(s.FrameGeneration) ? s.FrameGeneration : 0,
        Dlss = s.Dlss is null ? "quality" : DlssModes.Contains(s.Dlss) ? s.Dlss : "off",
        CacheFolder = s.CacheFolder?.Trim(),
        StreamlineFolder = s.StreamlineFolder?.Trim(),
        Folder = s.Folder?.Trim(),
    };

    /// On close: settings.json only when something changed (another launcher window may
    /// have saved newer ones), and a message when it cannot be written.
    public void Closing(bool fellBack)
    {
        sync.Stop();
        updateTimer.Stop();
        if (fellBack || settings == lastSaved) return;
        try { SaveSettings(); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            MessageBox.Show(window, "Could not save launcher settings. " + e.Message, "Omega VI Launcher", MessageBoxButtons.OK, MessageBoxIcon.Warning);
        }
    }

    public async Task<object?> Handle(string cmd, JsonObject args)
    {
        switch (cmd)
        {
            case "ready":
                if (string.IsNullOrEmpty(updateText)) CheckForUpdates();
                if (checks.Count == 0) _ = RunChecksAsync();
                return Init();
            case "set": Set(Str(args, "key"), args["value"]); return null;
            case "preset": return ApplyPreset(Str(args, "key"));
            case "browseGame": return BrowseGame();
            case "browseFolder": return BrowseFolder(Str(args, "key"), Str(args, "title"));
            case "launch": return Launch(shadersOnly: false, Bool(args, "confirmed"));
            case "shaders": return shaderProcess is null ? Launch(shadersOnly: true, Bool(args, "confirmed")) : CancelShaders();
            case "trainer": await UpdateTrainerAsync(); return null;
            case "checks": await RunChecksAsync(); return null;
            case "fix": return await FixAsync(Str(args, "fix"));
            case "report": return CopyReport();
            case "open": return Open(Str(args, "what"));
            case "url": WebLauncher.OpenExternal(Str(args, "url")); return null;
            case "checkUpdates": CheckForUpdates(); return null;
            case "update": return StartUpdate(Bool(args, "overwrite"), Bool(args, "confirmed"));
            case "forceUpdate": return ForceUpdate();
            case "verify": VerifyFiles(); return null;
            case "recommend": return await Recommend(Bool(args, "apply"));
            case "classic": return OpenClassic();
            case "state": return State();
            case "values": return Values();
            default: throw new NotSupportedException("Unknown command " + cmd);
        }
    }

    private static string Str(JsonObject args, string name) => args[name]?.GetValue<string>() ?? "";
    private static bool Bool(JsonObject args, string name) => args[name] is JsonValue v && v.TryGetValue(out bool b) && b;

    private object Init() => new
    {
        version = BuiltVersion ?? Git("rev-list", "--count", "HEAD"),
        commit = BuiltCommit ?? Git("rev-parse", "--short=7", "HEAD"),
        versionText = VersionText(),
        repo,
        nvidiaInstalled = NvidiaRunnerAvailable,
        runnerOutput,
        runner1080p,
        runnerHas,
        settingsFile = SettingsFile,
        values = Values(),
        state = State(),
    };

    // ---- Settings ----

    /// The runner's settings file (the F1 menu's): the one play.ps1's runner reads
    /// (play.ps1 clears VICTORY_HOME). OMEGA_LAUNCHER_RENDERER_FILE points it elsewhere for tests.
    private static string SettingsFile =>
        Environment.GetEnvironmentVariable("OMEGA_LAUNCHER_RENDERER_FILE") is { Length: > 0 } test ? test : RendererFile;

    /// Keys the launcher keeps in settings.json (they become play.ps1 arguments)
    /// and that the F1 menu also saves: one value shown for both.
    private void ApplyMirror(string key, string? value)
    {
        settings = key switch
        {
            "VICTORY_MENU_CONSOLE" => settings with { SeriesX = value == "series-x" },
            "VICTORY_BVH_BUILDER" => settings with { RayTracing = value == "1" },
            "VICTORY_PANEL" => settings with { Diagnostics = value == "1" },
            "VICTORY_MENU_DLSS" when DlssModes.Contains(value) => settings with { Dlss = value },
            "VICTORY_MENU_FRAMEGEN" when value is "0" or "1" or "2" or "3" or "4" or "5" or "6"
                => settings with { FrameGeneration = value == "1" ? 2 : int.Parse(value, CultureInfo.InvariantCulture) },
            "VICTORY_MENU_FPS" when value is "" or "1000" || (value != "unlimited" && FrameLimits.Contains(value))
                => settings with { FrameLimit = value switch { "" => null, "1000" => "unlimited", _ => value } },
            _ => settings,
        };
    }

    private string? Mirrored(string key) => key switch
    {
        "VICTORY_MENU_CONSOLE" => settings.SeriesX ? "series-x" : "series-s",
        "VICTORY_BVH_BUILDER" => settings.RayTracing ? "1" : "",
        "VICTORY_PANEL" => settings.Diagnostics ? "1" : "0",
        "VICTORY_MENU_DLSS" => settings.Dlss ?? "quality",
        "VICTORY_MENU_FRAMEGEN" => settings.FrameGeneration.ToString(CultureInfo.InvariantCulture),
        "VICTORY_MENU_FPS" => settings.FrameLimit switch { null => "", "unlimited" => "1000", var f => f },
        _ => null,
    };

    private static readonly string[] MirroredKeys =
        ["VICTORY_MENU_CONSOLE", "VICTORY_BVH_BUILDER", "VICTORY_PANEL", "VICTORY_MENU_DLSS", "VICTORY_MENU_FRAMEGEN", "VICTORY_MENU_FPS"];

    /// Every value the page shows: settings.json's fields by name, and the runner's keys
    /// (absent when unset: the page then shows the runner's default).
    private Dictionary<string, JsonNode?> Values()
    {
        var values = new Dictionary<string, JsonNode?>(StringComparer.Ordinal);
        if (JsonSerializer.SerializeToNode(settings) is JsonObject launcher)
            foreach (var (name, value) in launcher)
                values[name] = value?.DeepClone();
        foreach (var (key, value) in fileValues)
            values[key] = value;
        foreach (string key in MirroredKeys)
            values[key] = Mirrored(key);
        return values;
    }

    /// One change from the page, saved before it is taken: when a file cannot be written
    /// the page gets the error and the values as they still are.
    private void Set(string key, JsonNode? value)
    {
        Settings before = settings;
        try
        {
            if (key.StartsWith("VICTORY_", StringComparison.Ordinal))
            {
                string text = value is JsonValue v && v.TryGetValue(out string? s) ? s ?? "" : value?.ToJsonString() ?? "";
                if (text.Contains('\n') || text.Contains('\r')) throw new ArgumentException("A setting cannot hold a line break.");
                if (key == RayResolveKey)
                {
                    if (!TryReadFile(out var active)) throw new IOException("Could not read the current lighting settings.");
                    WriteFile(RayResolveChanges(active, text));
                }
                else WriteFile(new() { [key] = text });
                ApplyMirror(key, text);
                if (settings != before) SaveSettings();
            }
            else
            {
                if (JsonSerializer.SerializeToNode(settings) is not JsonObject node || !node.ContainsKey(key))
                    throw new KeyNotFoundException("Unknown setting " + key);
                node[key] = value?.DeepClone();
                settings = Normalize(node.Deserialize<Settings>() ?? settings);
                if (key == "Nvidia" && !NvidiaRunnerAvailable) settings = settings with { Nvidia = false };
                SaveSettings();
                // Switching to Darner hands it every picture setting the launcher holds.
                if (key is "DarnerRunner" or "Nvidia" && UsesDarner(settings)) MirrorToDarner(ReadFile());
                if (key == "Folder") trainerMessage = null;
            }
            if (!launchPending) statusNote = null;
        }
        catch
        {
            settings = before;
            window.Emit("values", Values());
            throw;
        }
        window.Emit("values", Values());
        PushState();
    }

    private void SaveSettings()
    {
        Directory.CreateDirectory(StateDir);
        var pending = Path.Combine(StateDir, $"settings.{Guid.NewGuid():N}.tmp");
        try
        {
            File.WriteAllText(pending, JsonSerializer.Serialize(settings));
            File.Move(pending, StateFile, overwrite: true);
            lastSaved = settings;
        }
        finally
        {
            if (File.Exists(pending)) File.Delete(pending);
        }
    }

    private const string RayResolveKey = "VICTORY_RT_RESOLVE";
    private const string SavedEstimatePrefix = "VICTORY_OMEGA_SAVED_ESTIMATE_";
    private static readonly (string Key, string Default)[] LightingEstimates =
        [("VICTORY_AMBIENT", "0.8"), ("VICTORY_AMBIENT_AIR", "1.5"), ("VICTORY_AMBIENT_SPECULAR", "")];

    internal static Dictionary<string, string> RayResolveChanges(IReadOnlyDictionary<string, string> active, string value)
    {
        var changes = new Dictionary<string, string>(StringComparer.Ordinal) { [RayResolveKey] = value };
        bool before = active.GetValueOrDefault(RayResolveKey) == "1";
        bool after = value == "1";
        if (before == after) return changes;

        foreach (var (key, defaultValue) in LightingEstimates)
        {
            string snapshot = SavedEstimatePrefix + key["VICTORY_".Length..];
            if (after)
            {
                // The prefix distinguishes a deliberately empty estimate from an absent snapshot.
                changes[snapshot] = ":" + active.GetValueOrDefault(key, defaultValue);
                changes[key] = "";
            }
            else
            {
                string saved = active.GetValueOrDefault(snapshot, "");
                changes[key] = saved.StartsWith(':') ? saved[1..] : defaultValue;
                changes[snapshot] = "";
            }
        }
        return changes;
    }

    private static Dictionary<string, string> ReadFile() => TryReadFile(out var values) ? values : [];

    /// The file's VICTORY_ lines; false when it could not be read just now (a missing
    /// file is read fine: it has no lines).
    private static bool TryReadFile(out Dictionary<string, string> values)
    {
        values = new Dictionary<string, string>(StringComparer.Ordinal);
        try
        {
            foreach (var line in File.ReadLines(SettingsFile))
            {
                int split = line.IndexOf('=');
                if (split < 0) continue;
                string name = line[..split].Trim();
                if (name.StartsWith("VICTORY_", StringComparison.Ordinal))
                    values[name] = line[(split + 1)..].Trim();
            }
            return true;
        }
        catch (Exception e) when (e is FileNotFoundException or DirectoryNotFoundException) { return true; }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return false; }
    }

    /// Writes the given keys into victory-settings.txt: each in its own line where the file has
    /// one, new ones at the end, and every other line (the F1 menu's comments too) as it was.
    private void WriteFile(Dictionary<string, string> changes)
    {
        WriteLines(SettingsFile, changes);
        if (UsesDarner(settings)) MirrorToDarner(changes);
        // A change F1 made since the last look is taken in too, not passed over.
        if (TryReadFile(out var now))
            Reconcile(now, changes.Keys);
    }

    /// Darner reads its picture settings from %LOCALAPPDATA%\darner\darner-settings.txt under
    /// DARNER_ names (the same suffixes), not from victory-settings.txt.
    /// OMEGA_LAUNCHER_DARNER_FILE replaces it for tests.
    internal static readonly string DarnerSettingsFile = Environment.GetEnvironmentVariable("OMEGA_LAUNCHER_DARNER_FILE") is { Length: > 0 } test ? test
        : Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "darner", "darner-settings.txt");

    private static void MirrorToDarner(Dictionary<string, string> changes)
    {
        var darner = changes.Where(pair => pair.Key.StartsWith("VICTORY_", StringComparison.Ordinal)
                && !pair.Key.StartsWith(SavedEstimatePrefix, StringComparison.Ordinal))
            .ToDictionary(pair => "DARNER_" + pair.Key["VICTORY_".Length..], pair => pair.Value, StringComparer.Ordinal);
        if (darner.Count == 0) return;
        // Darner's F1 keeps one ray-tracing row, DARNER_MENU_RT (off, software, hardware), and
        // that row wins over DARNER_BVH_BUILDER at the start: the launcher's toggle sets it too.
        if (darner.TryGetValue("DARNER_BVH_BUILDER", out var rays))
            darner["DARNER_MENU_RT"] = rays == "1" ? DarnerRayTracingOn() : "off";
        try { WriteLines(DarnerSettingsFile, darner); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
    }

    /// The kind of ray tracing F1 last picked (software or hardware), else hardware.
    private static string DarnerRayTracingOn()
    {
        try
        {
            foreach (var line in File.ReadLines(DarnerSettingsFile))
            {
                int split = line.IndexOf('=');
                if (split < 0 || line[..split].Trim() != "DARNER_MENU_RT") continue;
                string kind = line[(split + 1)..].Trim();
                if (kind is "software" or "hardware") return kind;
            }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        return "hardware";
    }

    /// Writes the given keys into a settings file: each in its own line where the file has
    /// one, new ones at the end, and every other line (the F1 menu's comments too) as it was.
    private static void WriteLines(string file, Dictionary<string, string> changes)
    {
        List<string> lines;
        try { lines = [.. File.ReadAllLines(file)]; }
        catch (Exception e) when (e is FileNotFoundException or DirectoryNotFoundException) { lines = ["# Shared by Omega VI Launcher and the F1 menu."]; }
        var left = new Dictionary<string, string>(changes, StringComparer.Ordinal);
        for (int i = 0; i < lines.Count; i++)
        {
            int split = lines[i].IndexOf('=');
            if (split < 0) continue;
            string name = lines[i][..split].Trim();
            // Every line of the key (a later duplicate would win when read).
            if (!changes.TryGetValue(name, out var value)) continue;
            lines[i] = $"{name}={value}";
            left.Remove(name);
        }
        lines.AddRange(left.Select(pair => $"{pair.Key}={pair.Value}"));
        Directory.CreateDirectory(Path.GetDirectoryName(file)!);
        string pending = file + "." + Guid.NewGuid().ToString("N") + ".tmp";
        try
        {
            File.WriteAllLines(pending, lines);
            File.Move(pending, file, overwrite: true);
        }
        finally { File.Delete(pending); }
    }

    /// F1 changes while the launcher is open: shown at once.
    private void SyncFile()
    {
        if (!TryReadFile(out var now)) return;
        if (now.Count == fileValues.Count && now.All(pair => fileValues.TryGetValue(pair.Key, out var old) && old == pair.Value))
            return;
        Reconcile(now, []);
        if (settings != lastSaved)
        {
            try { SaveSettings(); }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        }
        window.Emit("values", Values());
        PushState();
    }

    /// Takes the file's values as the ones known, with the mirrored settings of keys that
    /// changed there (other than the ones just written by this window).
    private void Reconcile(Dictionary<string, string> now, IEnumerable<string> written)
    {
        var mine = written.ToHashSet(StringComparer.Ordinal);
        foreach (var (key, value) in now)
            if (!mine.Contains(key) && (!fileValues.TryGetValue(key, out var old) || old != value))
                ApplyMirror(key, value);
        fileValues = now;
    }

    // ---- Resolution presets ----

    /// Whether the installed NVIDIA runner reads VICTORY_OUTPUT and VICTORY_RENDER_SCALE
    /// (Whiplash's output size and render scale): its exe names the switches it reads.
    private volatile bool runnerOutput;
    /// Whether the installed NVIDIA runner has Omega's Series X 1080p output (VICTORY_MENU_RES=1080).
    private volatile bool runner1080p;
    /// The settings of ui/catalog.js marked `probe` that the installed runner reads
    /// (docs/nvidia-settings.md "Settings file"): only those are shown.
    private static readonly string[] ProbeKeys = ["VICTORY_MFG_UNLOCKER", "VICTORY_RT_RESOLVE", "VICTORY_ACTIVATE_RAYS", "VICTORY_BVH_QUARANTINE",
        "VICTORY_OMEGA_MOUSE_DEADZONE", "VICTORY_OMEGA_MOUSE_CURVE", "VICTORY_DATA_DIR", "VICTORY_SHADER_CACHE_DIR"];
    private volatile string[] runnerHas = [];

    private void DetectRunnerFeatures()
    {
        try
        {
            string exe = Path.Combine(NvidiaRunnerDir, "victory.exe");
            if (!File.Exists(exe)) return;
            byte[] bytes = File.ReadAllBytes(exe);
            bool found = bytes.AsSpan().IndexOf("VICTORY_RENDER_SCALE"u8) >= 0 && bytes.AsSpan().IndexOf("VICTORY_OUTPUT"u8) >= 0;
            bool found1080p = bytes.AsSpan().IndexOf("VICTORY_NATIVE_1080P"u8) >= 0;
            string[] has = ProbeKeys.Where(key => bytes.AsSpan().IndexOf(System.Text.Encoding.ASCII.GetBytes(key)) >= 0).ToArray();
            if (found != runnerOutput || found1080p != runner1080p || !has.SequenceEqual(runnerHas))
            {
                runnerOutput = found;
                runner1080p = found1080p;
                runnerHas = has;
                window.OnUi(() => window.Emit("caps", new { runnerOutput, runner1080p, runnerHas = has }));
            }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or OutOfMemoryException or InvalidOperationException) { }
    }

    /// The presets the page offers (ui/catalog.js names them): each sets the console,
    /// the Series X picture and the DLSS mode, plus the output size and render scale
    /// when the runner reads them.
    private object? ApplyPreset(string key)
    {
        // (console, picture, dlss, output, scale)
        (string Console, string Res, string Dlss, string Output, string Scale)? preset = key switch
        {
            "1440p-4k" => ("series-x", "4k", "quality", "3840x2160", ""),
            "720p-1080p" => ("series-s", "", "quality", "1920x1080", ""),
            "540p-1080p" => ("series-s", "", "performance", "1920x1080", ""),
            "960p-1440p" => ("series-x", "1440", "quality", "2560x1440", ""),
            "1080p-1440p" => ("series-x", "1080to1440", "off", "", ""),
            "1080p-native" => ("series-s", "", "dlaa", "1920x1080", "1.0"),
            "1440p-native" => ("series-x", "1440", "dlaa", "2560x1440", "1.0"),
            "1080p-native-x" when runner1080p || UsesDarner(settings) => ("series-x", "1080", "dlaa", "1920x1080", "1.0"),
            "4k-native" => ("series-x", "4k", "dlaa", "3840x2160", "1.0"),
            "720p-1080p-x" when runner1080p || UsesDarner(settings) => ("series-x", "1080", "quality", "1920x1080", ""),
            "540p-1080p-x" when runner1080p || UsesDarner(settings) => ("series-x", "1080", "performance", "1920x1080", ""),
            "720p-1440p" => ("series-x", "1440", "performance", "2560x1440", ""),
            "1080p-4k" => ("series-x", "4k", "performance", "3840x2160", ""),
            _ => null,
        };
        if (preset is not { } p) throw new ArgumentException("Unknown preset " + key);
        var changes = new Dictionary<string, string>
        {
            ["VICTORY_MENU_CONSOLE"] = p.Console, ["VICTORY_MENU_DLSS"] = p.Dlss,
        };
        // Series S has one picture size: the Series X picture is left as it was.
        if (p.Res.Length > 0) changes["VICTORY_MENU_RES"] = p.Res;
        if (runnerOutput && !UsesDarner(settings))
        {
            changes["VICTORY_OUTPUT"] = p.Output;
            changes["VICTORY_RENDER_SCALE"] = p.Scale;
        }
        Settings before = settings;
        try
        {
            WriteFile(changes);
            foreach (var (k, v) in changes) ApplyMirror(k, v);
            SaveSettings();
        }
        catch
        {
            settings = before;
            window.Emit("values", Values());
            throw;
        }
        window.Emit("values", Values());
        PushState();
        return null;
    }

    // ---- Game folder ----

    private string? GamePath()
    {
        string value = settings.Folder?.Trim() ?? "";
        if (value.Length == 0) return null;
        try
        {
            var exe = Path.Combine(value, GameExe);
            return File.Exists(exe) ? Path.GetFullPath(exe) : null;
        }
        catch (ArgumentException) { return null; }
    }

    private string? LocalRoot()
    {
        string? root = repo is null ? null : Directory.GetParent(repo)?.FullName;
        return new[] { Environment.CurrentDirectory, root }.FirstOrDefault(path =>
            path is not null && File.Exists(Path.Combine(path, "data", "last-game-executable.txt")));
    }

    private string? FindLocalGame()
    {
        try
        {
            var current = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                "victory", "data", "last-game-executable.txt");
            if (File.Exists(current))
                return Path.GetDirectoryName(File.ReadAllText(current).Trim());
            var root = LocalRoot();
            return root is null ? null : Path.GetDirectoryName(
                File.ReadAllText(Path.Combine(root, "data", "last-game-executable.txt")).Trim());
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or ArgumentException) { return null; }
    }

    private object BrowseGame()
    {
        using var dialog = new FolderBrowserDialog
        {
            Description = "Choose the folder containing " + GameExe,
            UseDescriptionForTitle = true,
            SelectedPath = Directory.Exists(settings.Folder) ? settings.Folder : "",
        };
        if (dialog.ShowDialog(window) != DialogResult.OK) return new { changed = false };
        Set("Folder", dialog.SelectedPath);
        _ = RunChecksAsync();
        return new { changed = true, valid = GamePath() is not null,
            message = GamePath() is null ? $"{GameExe} is not in that folder." : "Game folder set." };
    }

    private object BrowseFolder(string key, string title)
    {
        if (key is not ("CacheFolder" or "StreamlineFolder") && !key.StartsWith("VICTORY_", StringComparison.Ordinal))
            throw new ArgumentException("Not a folder setting: " + key);
        string current = Values().GetValueOrDefault(key)?.ToString() ?? "";
        using var dialog = new FolderBrowserDialog
        {
            Description = title.Length > 0 ? title : key,
            UseDescriptionForTitle = true,
            SelectedPath = Directory.Exists(current) ? current : "",
        };
        if (dialog.ShowDialog(window) != DialogResult.OK) return new { changed = false };
        Set(key, dialog.SelectedPath);
        return new { changed = true };
    }

    // ---- What can run now ----

    private string? BuildProfile() => repo is null ? null :
        settings.Nvidia ? (NvidiaRunnerAvailable ? "release" : null) :
        (settings.Diagnostics ? new[] { "diag" } : new[] { "release", "diag" })
            .FirstOrDefault(p => File.Exists(Path.Combine(repo, "target", p, "victory.exe")));

    private bool TrainerInstalled(string? gameDirectory) => gameDirectory is not null
        && File.Exists(Path.Combine(gameDirectory, "shvi", "shvi_core.dll"))
        && File.Exists(Path.Combine(gameDirectory, "shvi", "plugins", "trainer.asi"))
        && File.Exists(Path.Combine(gameDirectory, "shvi", "natives", "1794606036.json"));

    private bool launchPending;
    private string? statusNote;

    private void PushState() => window.Emit("state", State());

    private object State()
    {
        string? game = GamePath();
        string? gameDirectory = game is null ? null : Path.GetDirectoryName(game);
        string? build = BuildProfile();
        bool ready = repo is not null && build is not null && game is not null;
        bool trainerReady = !trainerPending && settings.Nvidia && TrainerInstalled(gameDirectory);
        string status = launchPending && statusNote is not null ? statusNote
            : repo is null ? "Place Omega VI Launcher inside the Omega VI checkout."
            : build is null ? settings.Diagnostics && !settings.Nvidia ? "Build the diagnostics executable to use the FPS HUD." : "Build Omega VI before launching."
            : game is null ? "Select the folder with the game executable."
            : statusNote ?? (settings.Nvidia ? "NVIDIA runner ready. Press F1 in game." : settings.RayTracing ? "Ready. Ray tracing is experimental." : "Ready to launch.");
        int required = checks.Count(c => c.Level == Level.Required);
        int warnings = checks.Count(c => c.Level == Level.Warning);
        return new
        {
            status,
            ready,
            launching = launchPending && shaderProcess is null,
            running = launchPending,
            canLaunch = ready && !launchPending && !trainerPending,
            gameValid = game is not null,
            gameDirectory,
            build,
            enabled = new
            {
                dlss = settings.Nvidia && !settings.OriginalGraphics,
                usingNvidia = settings.Nvidia,
                usingDarner = UsesDarner(settings),
                frameGeneration = settings.Nvidia && !settings.OriginalGraphics && (settings.Dlss ?? "quality") != "off",
                unifiedTuning = settings.Nvidia && !settings.LowMemory,
                shadowBoost = !settings.Nvidia && !settings.RayTracing && !settings.OriginalGraphics,
                waterWave64 = !settings.Nvidia,
                warmupRestart = settings.Nvidia,
                darnerRunner = settings.Nvidia && DarnerInstalled,
                windowTitleStats = UsesDarner(settings),
                nvidia = NvidiaRunnerAvailable,
                trainer = trainerReady,
            },
            shaders = new
            {
                running = shaderProcess is not null,
                canStart = shaderProcess is not null || (ready && settings.Nvidia && !launchPending && !trainerPending),
                text = shaderText,
                counts = shaderCounts,
                fraction = shaderFraction,
                bar = shaderBar,
            },
            warmup = WarmupState(),
            trainer = new
            {
                pending = trainerPending,
                installed = TrainerInstalled(gameDirectory),
                canInstall = repo is not null && gameDirectory is not null && !trainerPending && !launchPending,
                text = trainerPending ? "Building the supported ScriptHook VI version…"
                    : gameDirectory is null ? "Select your Xbox game folder on Home."
                    : trainerMessage ?? (!settings.Nvidia ? "Turn on the NVIDIA runner to use the trainer."
                    : trainerReady ? "Press F4 in offline story mode." : "Use Install / update ScriptHook VI to install the trainer."),
            },
            checks = new
            {
                checking,
                fixing,
                progress = checkProgress,
                list = checks.Select(c => new { name = c.Name, level = c.Level.ToString().ToLowerInvariant(), detail = c.Detail, fix = c.Fix, fixLabel = c.FixLabel }),
                required,
                warnings,
                summary = checking ? "Checking this PC…" : checks.Count == 0 ? "Checking your PC…"
                    : required > 0 ? $"{required} problem{(required == 1 ? "" : "s")} to fix before you play"
                    : warnings > 0 ? $"Ready, with {warnings} thing{(warnings == 1 ? "" : "s")} worth a look"
                    : "Everything checks out",
                detail = checks.Count == 0 ? "Drivers, runtimes, graphics card and game files"
                    : required + warnings == 0 ? $"{checks.Count} checks passed: drivers, runtimes, graphics card and game files."
                    : string.Join(" · ", checks.Where(c => c.Level != Level.Ok).Select(c => c.Name).Take(4)),
            },
            update = new { text = updateText, waiting = updatesWaiting, upToDate, busy = checkingUpdates || verifying, verifying, hasRepo = repo is not null },
        };
    }

    // ---- Launch ----

    private object? Launch(bool shadersOnly, bool confirmed)
    {
        var exe = GamePath();
        var build = BuildProfile();
        if (exe is null || build is null || repo is null || trainerPending || launchPending)
            return null;
        if (VictoryIsRunning())
            return Note(shadersOnly, "An Omega VI runner is already running.");
        if (shadersOnly && !settings.Nvidia)
            return Note(true, "Shader preparation uses the NVIDIA runner. Turn it on in Settings first.");
        if (!confirmed)
        {
            string[] running = AntiCheatProcesses.Where(name => { var p = Process.GetProcessesByName(name); foreach (var x in p) x.Dispose(); return p.Length > 0; }).ToArray();
            if (running.Length > 0)
                return new
                {
                    confirm = new
                    {
                        title = "Anti-cheat game running",
                        text = $"An anti-cheat protected game or service is running ({string.Join(", ", running)}).\n\n"
                            + $"{(shadersOnly ? "Preparing shaders" : "Starting Victory")} while it runs can get you removed from that game's matches "
                            + "(\"Easy Anti-Cheat error: Forbidden Tool\"). Close that game first.",
                        yes = "Start anyway", no = "Cancel", danger = true,
                        cmd = shadersOnly ? "shaders" : "launch", args = new { confirmed = true },
                    },
                };
        }

        var selection = settings with { Folder = Path.GetDirectoryName(exe) };
        if (selection.Nvidia && !UsesDarner(selection) && !NvidiaInstalled)
            return Note(shadersOnly, "Enable the Darner runner in Settings or build the classic runner.");
        if (selection.Nvidia && selection.StreamlineFolder is { Length: > 0 } sdk && !File.Exists(Path.Combine(sdk, "sl.interposer.dll")))
            return Note(shadersOnly, "Choose the Streamline folder containing sl.interposer.dll, or clear the field to use the default.");
        if (selection.Nvidia && !ReadFile().ContainsKey(WaterLightKey))
            WriteFile(new() { [WaterLightKey] = DefaultWaterLight });
        // The launcher's ray-tracing toggle is what this start uses: an older or F1-written
        // DARNER_MENU_RT would otherwise turn ray tracing on while the toggle shows it off.
        if (UsesDarner(selection))
            MirrorToDarner(new() { ["VICTORY_BVH_BUILDER"] = selection.RayTracing ? "1" : "" });
        settings = selection;
        SaveSettings();

        bool showConsole = selection.ShowPowerShell && !shadersOnly;
        var start = new ProcessStartInfo("powershell.exe")
        {
            WorkingDirectory = repo, UseShellExecute = showConsole, CreateNoWindow = !showConsole,
            RedirectStandardOutput = !showConsole, RedirectStandardError = !showConsole,
        };
        foreach (string argument in PlayArguments(selection, exe, build, shadersOnly))
            start.ArgumentList.Add(argument);
        // OMEGA_LAUNCHER_DRY_RUN=1: writes what would run instead of running it (for tests).
        if (Environment.GetEnvironmentVariable("OMEGA_LAUNCHER_DRY_RUN") == "1")
        {
            File.WriteAllLines(Path.Combine(StateDir, "dry-run.txt"), start.ArgumentList);
            return new { toast = "Dry run: arguments written to dry-run.txt." };
        }
        if (shadersOnly)
        {
            WarmupStarted(selection);
            _ = TrackShaders(start);
            return null;
        }
        string? warmup = selection.Nvidia && !UsesDarner(selection) && selection.WarmupRestart
            ? NewRunnerNotice(selection.FrameGeneration > 0) : null;
        TrackRun(start);
        if (warmup is not null)
        {
            statusNote = warmup;
            PushState();
            return new { toast = warmup };
        }
        return null;
    }

    /// play.ps1's arguments for these settings (the classic window's Launch, the same rules).
    internal List<string> PlayArguments(Settings s, string exe, string build, bool shadersOnly)
    {
        string? gameDirectory = Path.GetDirectoryName(exe);
        var list = new List<string> { "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned",
            "-File", Path.Combine(repo!, "scripts", "play.ps1"), "-Exe", exe,
            "-Console", s.SeriesX ? "series-x" : "series-s", "-Build", build };
        if (s.CacheFolder is { Length: > 0 } cache) list.AddRange(["-CacheDirectory", cache]);
        if (s.Nvidia)
        {
            if (s.StreamlineFolder is { Length: > 0 } sdk) list.AddRange(["-StreamlineDirectory", sdk]);
            list.Add("-Nvidia");
            list.AddRange(["-Runner", UsesDarner(s) ? "darner" : "classic"]);
            if (UsesDarner(s) && s.WindowTitleStats) list.Add("-WindowTitleStats");
            if (s.UnifiedTuning && !s.LowMemory) list.Add("-UnifiedTuning");
            if (s.Trainer && TrainerInstalled(gameDirectory)) list.Add("-Trainer");
            if (!UsesDarner(s) && s.WarmupRestart && !shadersOnly) list.Add("-WarmupRestart");
            list.AddRange(["-Dlss", DlssModes.Contains(s.Dlss) ? s.Dlss! : "quality"]);
            list.AddRange(["-FrameGeneration", s.FrameGeneration.ToString(CultureInfo.InvariantCulture)]);
        }
        else if (s.WaterWave64)
            list.Add("-WaterWave64");
        if (s.RayTracing) list.Add("-RayTracing");
        if (s.OriginalGraphics) list.Add("-OriginalGraphics");
        if (s.ShadowBoost && !s.Nvidia && !s.RayTracing && !s.OriginalGraphics) list.Add("-ShadowBoost");
        if (s.LowMemory) list.Add("-LowMemory");
        if (s.Diagnostics) list.Add("-PerformanceLog");
        if (s.AudioTrace) list.Add("-AudioTrace");
        if (s.FrameLimit is not null) list.AddRange(["-FrameLimit", s.FrameLimit]);
        if (LocalRoot() is { } root) list.AddRange(["-LegacyRoot", root]);
        if (shadersOnly) list.Add("-PrepareShadersOnly");
        else AddResourceLimits(list, s);
        return list;
    }

    private object? Note(bool shaders, string text)
    {
        if (shaders) shaderText = text; else statusNote = text;
        PushState();
        return new { toast = text };
    }

    private async void TrackRun(ProcessStartInfo start)
    {
        launchPending = true;
        statusNote = "Starting Omega VI…";
        PushState();
        string done;
        try
        {
            // The logs open first: a locked log must not leave Victory running unwatched.
            FileStream? stdout = null, stderr = null;
            if (start.RedirectStandardOutput)
            {
                Directory.CreateDirectory(StateDir);
                stdout = new FileStream(Path.Combine(StateDir, "game-stdout.log"), FileMode.Create, FileAccess.Write, FileShare.Read);
                stderr = new FileStream(Path.Combine(StateDir, "game-stderr.log"), FileMode.Create, FileAccess.Write, FileShare.Read);
            }
            using (stdout)
            using (stderr)
            {
                using var run = Process.Start(start) ?? throw new IOException("Could not start PowerShell.");
                statusNote = "Omega VI is running.";
                PushState();
                if (stdout is not null && stderr is not null)
                    await Task.WhenAll(run.StandardOutput.BaseStream.CopyToAsync(stdout),
                        run.StandardError.BaseStream.CopyToAsync(stderr), run.WaitForExitAsync());
                else
                    await run.WaitForExitAsync();
                int exitCode = run.ExitCode;
                done = exitCode == 0 ? "Victory exited."
                    : start.RedirectStandardError ? $"Victory exited with code {exitCode}. See game-stderr.log in Open logs."
                    : $"Victory exited with code {exitCode}. NVIDIA session logs are in Local AppData under victory/logs.";
            }
        }
        catch (Exception e)
        {
            // async void: nothing may escape, or the whole launcher closes.
            done = "Could not start Victory. " + e.Message;
        }
        finally
        {
            launchPending = false;
        }
        statusNote = done;
        PushState();
    }

    // ---- Shader preparation ----

    private Process? shaderProcess;
    private bool shaderCancelled;
    private string shaderText = "";
    private string shaderCounts = "";
    private double shaderFraction;
    private bool shaderBar;

    private async Task TrackShaders(ProcessStartInfo start)
    {
        launchPending = true;
        shaderCancelled = false;
        shaderText = "Starting shader preparation…";
        shaderCounts = "";
        SetShaderProgress(0, 0);
        try
        {
            Directory.CreateDirectory(StateDir);
            using var stdout = OpenLog(Path.Combine(StateDir, "shader-stdout.log"));
            using var stderr = OpenLog(Path.Combine(StateDir, "shader-stderr.log"));
            using var run = Process.Start(start) ?? throw new IOException("Could not start shader preparation.");
            shaderProcess = run;
            PushState();
            await Task.WhenAll(ReadLines(run.StandardOutput, stdout, ShaderLine), ReadLines(run.StandardError, stderr, null), run.WaitForExitAsync());
            // The last progress update may arrive after the last timer tick.
            if (shaderDarner) ReadDarnerProgress();
            shaderCancelled |= darnerProgressState == "cancelled";
            WarmupFinished(shaderCancelled ? "Cancelled" : run.ExitCode == 0 ? "Done" : $"Failed ({run.ExitCode})");
            shaderText = shaderCancelled ? "Shader preparation cancelled. Completed cache entries are kept."
                : run.ExitCode == 0 ? "Shader preparation finished."
                : $"Shader preparation exited with code {run.ExitCode}. See shader-stderr.log.";
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception or InvalidOperationException)
        {
            shaderText = "Shader preparation could not finish. " + e.Message;
            WarmupFinished("Failed");
        }
        finally
        {
            shaderProcess = null;
            launchPending = false;
            PushState();
        }
    }

    private static StreamWriter OpenLog(string path) =>
        new(new FileStream(path, FileMode.Create, FileAccess.Write, FileShare.ReadWrite, 4096, FileOptions.Asynchronous)) { AutoFlush = true };

    private async Task ReadLines(StreamReader input, StreamWriter log, Action<string>? report)
    {
        while (await input.ReadLineAsync() is { } line)
        {
            await log.WriteLineAsync(line);
            if (report is not null) window.OnUi(() => report(line));
        }
    }

    private DateTime lastShaderPush;

    /// The preloader's lines as progress (the same patterns as the classic window).
    private void ShaderLine(string line)
    {
        if (line.StartsWith("Preloading shaders:", StringComparison.Ordinal))
            shaderText = "Translating shaders…";
        else if (Regex.Match(line, @"^(\d+) shaders in the cache, (?:([0-9]+) do not translate, )?") is { Success: true } shaders)
        {
            int cached = Number(shaders.Groups[1].Value);
            shaderCounts = shaders.Groups[2].Success
                ? $"{cached:N0} shaders cached · {Number(shaders.Groups[2].Value):N0} could not translate"
                : $"{cached:N0} shaders cached";
        }
        else if (Regex.Match(line, @"(?:; (\d+) to make, \d+ processes$|^into the pipeline library: (\d+) pipelines)") is { Success: true } queued)
        {
            bool library = queued.Groups[2].Success;
            int total = Number(queued.Groups[library ? 2 : 1].Value);
            SetShaderProgress(0, total);
            WarmupCounted(0, total);
            shaderText = library ? $"Building pipeline library · 0 / {total:N0}" : $"Warming pipelines · 0 / {total:N0}";
        }
        else if (Regex.Match(line, @"^(\d+) of (\d+)(,| in (?:the )?(?:pipeline )?library\b)") is { Success: true } progress)
        {
            int done = Number(progress.Groups[1].Value);
            int total = Number(progress.Groups[2].Value);
            string phase = progress.Groups[3].Value == "," ? "Warming pipelines" : "Building pipeline library";
            SetShaderProgress(done, total);
            WarmupCounted(done, total);
            shaderText = $"{phase} · {done:N0} / {total:N0}";
        }
        else return;
        // At most ten updates a second reach the page.
        if (DateTime.UtcNow - lastShaderPush < TimeSpan.FromMilliseconds(100)) return;
        lastShaderPush = DateTime.UtcNow;
        PushState();
    }

    private static int Number(string digits) =>
        int.TryParse(digits, NumberStyles.None, CultureInfo.InvariantCulture, out int n) ? n : int.MaxValue;

    private void SetShaderProgress(int done, int total)
    {
        shaderFraction = total > 0 ? Math.Clamp((double)done / total, 0, 1) : 0;
        shaderBar = total > 0;
    }

    private object? CancelShaders()
    {
        if (shaderProcess is not { } run) return null;
        if (shaderDarner && DarnerCancel())
        {
            shaderCancelled = true;
            shaderText = "Cancelling: the runner keeps what it has built…";
            PushState();
            // Darner stops within a moment; if it doesn't, it is ended.
            _ = Task.Delay(TimeSpan.FromSeconds(6)).ContinueWith(_ =>
            {
                try { if (!run.HasExited) run.Kill(entireProcessTree: true); }
                catch (Exception e) when (e is InvalidOperationException or System.ComponentModel.Win32Exception) { }
            });
            return null;
        }
        try
        {
            run.Kill(entireProcessTree: true);
            shaderCancelled = true;
        }
        catch (InvalidOperationException) { }
        catch (System.ComponentModel.Win32Exception e) { shaderText = "Could not cancel shader preparation. " + e.Message; }
        PushState();
        return null;
    }

    // ---- ScriptHook VI ----

    private bool trainerPending;
    private string? trainerMessage;

    private async Task UpdateTrainerAsync()
    {
        var game = GamePath();
        if (game is null || repo is null || trainerPending || launchPending) return;
        if (VictoryIsRunning())
        {
            trainerMessage = "Close Victory before updating ScriptHook VI.";
            PushState();
            return;
        }
        trainerPending = true;
        PushState();
        string log = Path.Combine(StateDir, "scripthook-update.log");
        try
        {
            Directory.CreateDirectory(StateDir);
            var start = new ProcessStartInfo("powershell.exe")
            {
                WorkingDirectory = repo, UseShellExecute = false, CreateNoWindow = true,
                RedirectStandardOutput = true, RedirectStandardError = true,
            };
            foreach (var argument in new[] { "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned",
                "-File", Path.Combine(repo, "scripts", "Install-ScriptHookVI.ps1"),
                "-GameDirectory", Path.GetDirectoryName(game)!, "-RequireClosed" })
                start.ArgumentList.Add(argument);
            using var installer = Process.Start(start) ?? throw new IOException("Could not start the installer.");
            var output = installer.StandardOutput.ReadToEndAsync();
            var errors = installer.StandardError.ReadToEndAsync();
            await Task.WhenAll(output, errors, installer.WaitForExitAsync());
            File.WriteAllText(log, output.Result + Environment.NewLine + errors.Result);
            trainerMessage = installer.ExitCode == 0
                ? "ScriptHook VI is up to date. Press F4 in offline story mode."
                : "ScriptHook VI update failed. See scripthook-update.log in Open logs.";
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            trainerMessage = "Could not update ScriptHook VI. " + error.Message;
        }
        finally
        {
            trainerPending = false;
            PushState();
        }
    }

    // ---- Recommended settings ----

    /// What the last Recommended settings box showed, so Apply applies exactly that.
    private (bool Nvidia, bool SeriesX, string Mode)? pendingRecommendation;

    private async Task<object?> Recommend(bool apply)
    {
        if (apply && pendingRecommendation is { } shown)
            return ApplyRecommendation(shown.Nvidia, shown.SeriesX, shown.Mode);
        var adapter = NvidiaInstalled ? await ReadNvidiaAdapter() : null;
        bool useNvidia = NvidiaRunnerAvailable && (adapter.HasValue || settings.Nvidia || DarnerInstalled);
        int memoryMb = adapter?.MemoryMb ?? 0;
        bool seriesX = useNvidia && settings.SeriesX && memoryMb >= 12 * 1024;
        var sdk = settings.StreamlineFolder?.Trim() ?? "";
        if (sdk.Length == 0)
            sdk = Environment.GetEnvironmentVariable("VICTORY_STREAMLINE_DIR")
                ?? Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "victory", "nvidia-sdk", "Streamline", "bin", "x64");
        bool useDlss = useNvidia && File.Exists(Path.Combine(sdk, "sl.interposer.dll"));
        string mode = useDlss ? memoryMb is > 0 and < 10 * 1024 ? "balanced" : "quality" : "off";
        if (!apply)
        {
            pendingRecommendation = (useNvidia, seriesX, mode);
            string hardware = adapter is { } gpu ? $"{gpu.Name} · {gpu.MemoryMb / 1024.0:0.#} GiB" : "Graphics memory unavailable";
            var lines = new List<string> { seriesX ? "Series X at 1440p output" : "Series S at 1080p output", "30 FPS target",
                useDlss ? $"DLSS {CultureInfo.InvariantCulture.TextInfo.ToTitleCase(mode)}" : "Game upscaling",
                "Frame Generation off", "Ray tracing off", "Automatic VRAM budget and all texture levels" };
            if (useNvidia) lines.Add("Water Light set to Transmission Only");
            return new
            {
                confirm = new
                {
                    title = "Recommended settings", text = hardware, list = lines, yes = "Apply", no = "Cancel",
                    cmd = "recommend", args = new { apply = true },
                },
            };
        }
        return ApplyRecommendation(useNvidia, seriesX, mode);
    }

    private object? ApplyRecommendation(bool useNvidia, bool seriesX, string mode)
    {
        pendingRecommendation = null;
        settings = settings with
        {
            Nvidia = useNvidia, SeriesX = seriesX, OriginalGraphics = false, RayTracing = false, LowMemory = false,
            UnifiedTuning = useNvidia, FrameLimit = "30", Dlss = mode, FrameGeneration = 0,
        };
        var changes = MirroredKeys.ToDictionary(key => key, key => Mirrored(key)!);
        if (useNvidia)
        {
            changes["VICTORY_MENU_RES"] = "1440";
            changes["VICTORY_VRAM_BUDGET_MB"] = "";
            changes["VICTORY_LEVELS_ON_DEMAND"] = "0";
            changes[WaterLightKey] = "base";
        }
        WriteFile(changes);
        SaveSettings();
        statusNote = "Recommended settings applied.";
        window.Emit("values", Values());
        PushState();
        return new { toast = "Recommended settings applied." };
    }

    // ---- Small helpers ----

    private object? Open(string what)
    {
        if (what == "shaderLog")
        {
            string log = UsesDarner(settings) && File.Exists(DarnerWarmupLog) ? DarnerWarmupLog : Path.Combine(StateDir, "shader-stdout.log");
            if (!File.Exists(log)) return new { toast = "No warm-up has written a log yet." };
            Process.Start(new ProcessStartInfo(log) { UseShellExecute = true })?.Dispose();
            return null;
        }
        string victory = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "victory");
        string? path = what switch
        {
            "logs" => StateDir,
            "gameLogs" => Path.Combine(victory, "logs"),
            "data" => victory,
            "cache" => settings.CacheFolder is { Length: > 0 } cache ? cache : Path.Combine(victory, settings.Nvidia ? "cache-nvidia" : "cache"),
            "game" => GamePath() is { } exe ? Path.GetDirectoryName(exe) : null,
            "repo" => repo,
            "settingsFile" => Path.GetDirectoryName(SettingsFile),
            _ => throw new ArgumentException("Unknown folder " + what),
        };
        if (what == "logs") Directory.CreateDirectory(StateDir);
        if (path is null || !Directory.Exists(path))
            return new { toast = "That folder does not exist yet." };
        Process.Start(new ProcessStartInfo(path) { UseShellExecute = true })?.Dispose();
        return null;
    }

    private object OpenClassic()
    {
        Process.Start(new ProcessStartInfo(Application.ExecutablePath, "--classic") { UseShellExecute = false, WorkingDirectory = Environment.CurrentDirectory })?.Dispose();
        window.OnUi(window.Close);
        return new { };
    }

    private object CopyReport()
    {
        var text = new StringBuilder();
        text.AppendLine($"Omega VI Launcher {VersionText()}");
        foreach (var check in checks)
            text.AppendLine($"[{(check.Level == Level.Ok ? "ok" : check.Level == Level.Warning ? "warn" : "FAIL")}] {check.Name}: {check.Detail}");
        try
        {
            Clipboard.SetText(text.ToString());
            return new { toast = "System report copied. Paste it into your bug report." };
        }
        catch (System.Runtime.InteropServices.ExternalException) { return new { toast = "Could not reach the clipboard." }; }
    }
}
