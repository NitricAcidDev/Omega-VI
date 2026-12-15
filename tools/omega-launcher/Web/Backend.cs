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

/// What the page asks for: the launcher settings (settings.json beside the launcher's
/// logs), the runner's settings file that the F1 menu also writes, play.ps1's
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
        fileValues = [];
        if (!PreviewMode)
        {
            MigrateControls();
            MigrateLeaveOut();
        }
        if (TryReadFile(out var file)) Reconcile(file);
        sync.Tick += (_, _) =>
        {
            SyncFile();
            // Speed, time left and free memory move on the Warm-up page between lines.
            if (shaderProcess is not null)
            {
                ReadRunnerProgress();
                PushState();
            }
        };
        sync.Start();
        updateTimer.Tick += (sender, args) =>
        {
            CheckForUpdates(quiet: true);
            _ = RefreshAndApplyModUpdatesAsync();
        };
        updateTimer.Start();
    }

    /// Values a hand edit or an older launcher left that play.ps1 would refuse, made valid.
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
        if (updatingMods && cmd is ("launch" or "shaders" or "viMpBrowse" or "trainer" or "trainerRemove" or
            "viMpInstall" or "viMpRemove" or "keroseneInstall" or "keroseneRemove" or
            "keroseneMultiStart" or "keroseneMultiInstall" or "keroseneMultiRemove" or
            "revivedMpOpen" or "revivedMpInstall" or "revivedMpRemove" or "meritlineInstall" or "meritlineRemove"))
            return new { toast = "Wait for the mod updates to finish." };
        switch (cmd)
        {
            case "ready":
                if (string.IsNullOrEmpty(updateText)) CheckForUpdates();
                if (checks.Count == 0) _ = RunChecksAsync();
                _ = RefreshAndApplyModUpdatesAsync();
                return Init();
            case "set": Set(Str(args, "key"), args["value"]); return null;
            case "setMany": SetMany(args["values"] as JsonObject ?? []); return null;
            case "preset": return ApplyPreset(Str(args, "key"), args["rayTracing"]?.GetValue<bool>());
            case "browseGame": return BrowseGame();
            case "renamePlayerProfile" when PreviewMode:
                PlayerProfiles.Rename(Str(args, "name")); PushState(); return null;
            case "switchPlayerProfile" when PreviewMode:
                return SwitchPlayerProfile(args["id"]?.GetValue<int>() ?? -1);
            case "browseFolder": return BrowseFolder(Str(args, "key"), Str(args, "title"));
            case "storage": return AskStorage(Bool(args, "pick"), args["to"]?.GetValue<string>() ?? "");
            case "storageGo": return MoveStorage(Str(args, "to"));
            case "openVodkaPreview": return OpenVodkaPreview();
            case "openLegacyLauncher" when PreviewMode: return OpenLegacyLauncher();
            case "vodkaCatalog" when PreviewMode: return VodkaState();
            case "vodkaQuality" when PreviewMode: return SetVodkaQuality(args);
            case "vodkaSet" when PreviewMode: return SetVodkaGraphics(args);
            case "launch": return Launch(shadersOnly: false, Bool(args, "confirmed"));
            case "shaders": return shaderProcess is null ? Launch(shadersOnly: true, Bool(args, "confirmed")) : CancelShaders();
            case "checkModUpdates": return await CheckModUpdates();
            case "updateAllMods": return await ApplyModUpdates(null);
            case "updateMod": return await ApplyModUpdates(Str(args, "id"));
            case "trainer": await ChangeTrainerAsync(remove: false); return null;
            case "trainerRemove": await ChangeTrainerAsync(remove: true); return null;
            case "viMpInstall" when PreviewMode: await ChangeViMpAsync(remove: false); return null;
            case "viMpBrowse" when PreviewMode: return LaunchVodka(shadersOnly: false, viMpBrowser: true);
            case "viMpRemove" when PreviewMode: await ChangeViMpAsync(remove: true); return null;
            case "revivedMpInstall" when PreviewMode:
                // Reinstall keeps the installed version; moving to a newer one is the Updates card's job.
                await ChangeRevivedMpAsync(remove: false, releaseVersion: RevivedMpInstalled ? ReadPinMarker(RevivedMpVersionFile) : null);
                return null;
            case "revivedMpRemove" when PreviewMode: await ChangeRevivedMpAsync(remove: true); return null;
            case "revivedMpOpen" when PreviewMode: return OpenRevivedMp();
            case "keroseneInstall": await ChangeKeroseneAsync(remove: false); return null;
            case "keroseneRemove": await ChangeKeroseneAsync(remove: true); return null;
            case "keroseneMultiStart" when PreviewMode:
                return LaunchVodka(shadersOnly: false, keroseneSave: Str(args, "save"), openKeroseneLobby: true);
            case "keroseneMultiInstall": await ChangeKeroseneMultiAsync(remove: false); return null;
            case "keroseneMultiRemove": await ChangeKeroseneMultiAsync(remove: true); return null;
            case "meritlineInstall": await ChangeMeritlineAsync(remove: false); return null;
            case "meritlineRemove": await ChangeMeritlineAsync(remove: true); return null;
            case "neuralPick": return NeuralPick();
            case "neuralFile": return NeuralFile(Str(args, "path"));
            case "neuralClear": return NeuralClear();
            case "checks": await RunChecksAsync(); return null;
            case "fix": return await FixAsync(Str(args, "fix"));
            case "report": return CopyReport();
            case "open": return Open(Str(args, "what"));
            case "url": WebLauncher.OpenExternal(Str(args, "url")); return null;
            case "openFluxer": WebLauncher.OpenExternal(FluxerInvite); return null;
            case "debugModeSet": return SetDebugMode(Bool(args, "enabled"));
            case "menuArtSet": return SetMenuArtEnabled(Bool(args, "enabled"));
            case "menuArtImport": return ImportMenuArtPack();
            case "checkUpdates": CheckForUpdates(); return null;
            case "openReleases": WebLauncher.OpenExternal(ReleasesUrl); return null;
            case "installRunnerPackage" when PreviewMode: return await InstallRunnerPackage(Bool(args, "bundled"));
            case "repairRunnerPackage" when PreviewMode: return await RepairRunnerPackage();
            case "openRunnerSetupLog" when PreviewMode:
                if (File.Exists(RunnerSetupLog)) Process.Start(new ProcessStartInfo(RunnerSetupLog) { UseShellExecute = true })?.Dispose();
                return null;
            case "update": return StartUpdate(Bool(args, "overwrite"), Bool(args, "confirmed"));
            case "forceUpdate": return ForceUpdate();
            case "verify": VerifyFiles(); return null;
            case "recommend": return await Recommend(Bool(args, "apply"));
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
        runnerInstalled = RunnerInstalled,
        adapters = GraphicsCards(),
        values = Values(),
        state = State(),
    };

    /// The PC's graphics cards with 2 GB of their own memory or more, by the names Windows gives
    /// them: the values of F1's GPU row (`DARNER_ADAPTER`, a part of the card's name), which lists
    /// them the same way through DXGI.
    private static string[] GraphicsCards()
    {
        var names = new List<string>();
        try
        {
            using var display = Microsoft.Win32.Registry.LocalMachine.OpenSubKey(@"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}");
            foreach (string sub in display?.GetSubKeyNames() ?? [])
            {
                if (sub.Length != 4 || !sub.All(char.IsDigit)) continue;
                using var card = display!.OpenSubKey(sub);
                if (card?.GetValue("DriverDesc") is not string name || name.Trim().Length == 0) continue;
                long memory = card.GetValue("HardwareInformation.qwMemorySize") switch
                {
                    long l => l,
                    byte[] b when b.Length >= 8 => BitConverter.ToInt64(b, 0),
                    byte[] b when b.Length >= 4 => BitConverter.ToUInt32(b, 0),
                    int i => (uint)i,
                    _ => 0,
                };
                if (memory < 2L << 30 || names.Contains(name.Trim())) continue;
                names.Add(name.Trim());
            }
        }
        catch (Exception e) when (e is System.Security.SecurityException or UnauthorizedAccessException or IOException) { }
        return [.. names];
    }

    /// Several settings in one write of the runner's file, for a choice that sets more than one
    /// (Mouse and keyboard, F1's presets): the file never holds half of it.
    private void SetMany(JsonObject values)
    {
        Settings before = settings;
        var changes = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (var (key, node) in values)
        {
            if (!DirectRunnerKey(key) && !key.StartsWith("OMEGA_", StringComparison.Ordinal))
                throw new ArgumentException("Not a runner setting: " + key);
            string text = node is JsonValue v && v.TryGetValue(out string? str) ? str ?? "" : node?.ToJsonString() ?? "";
            if (text.Contains('\n') || text.Contains('\r')) throw new ArgumentException("A setting cannot hold a line break.");
            if (key == RayTracingKey && text is not ("off" or "software" or "hardware")) throw new ArgumentException("Unknown ray tracing mode.");
            changes[key] = text;
        }
        if (changes.Count == 0) return;
        try
        {
            WriteFile(changes);
            if (settings != before) SaveSettings();
            if (!launchPending) statusNote = null;
        }
        catch
        {
            RefreshAfterFailure(before);
            throw;
        }
        window.Emit("values", Values());
        PushState();
    }

    // ---- Settings ----

    private const string RayTracingKey = "DARNER_MENU_RT";

    private static bool DirectRunnerKey(string key) => key is RayTracingKey or "DARNER_MOUSE_SENS" or "DARNER_MOUSE_INVERT_Y";

    /// Keys the launcher keeps in settings.json (they become play.ps1 arguments)
    /// and that the F1 menu also saves: one value shown for both.
    private void ApplyMirror(string key, string? value)
    {
        settings = key switch
        {
            "OMEGA_MENU_CONSOLE" => settings with { SeriesX = value == "series-x" },
            "OMEGA_PANEL" => settings with { Diagnostics = value == "1" },
            // F1's Ultra performance: play.ps1 has no such mode; the saved menu value wins in the runner.
            "OMEGA_MENU_DLSS" when value == "ultraperformance" => settings with { Dlss = "performance" },
            "OMEGA_MENU_DLSS" when value is null || DlssModes.Contains(value) => settings with { Dlss = value ?? "quality" },
            "OMEGA_MENU_FRAMEGEN" when value is null or "0" or "1" or "2" or "3" or "4" or "5" or "6"
                => settings with { FrameGeneration = value == "1" ? 2 : int.Parse(value ?? "0", CultureInfo.InvariantCulture) },
            "OMEGA_MENU_FPS" when value is null or "" or "1000" || (value != "unlimited" && FrameLimits.Contains(value))
                => settings with { FrameLimit = value switch { "" => null, "1000" => "unlimited", _ => value } },
            _ => settings,
        };
    }

    private string? Mirrored(string key) => key switch
    {
        "OMEGA_MENU_CONSOLE" => settings.SeriesX ? "series-x" : "series-s",
        "OMEGA_PANEL" => settings.Diagnostics ? "1" : "0",
        "OMEGA_MENU_DLSS" => fileValues.GetValueOrDefault("OMEGA_MENU_DLSS") == "ultraperformance" ? "ultraperformance" : settings.Dlss ?? "quality",
        "OMEGA_MENU_FRAMEGEN" => settings.FrameGeneration.ToString(CultureInfo.InvariantCulture),
        "OMEGA_MENU_FPS" => settings.FrameLimit switch { null or "unlimited" => "1000", var f => f },
        _ => null,
    };

    private static readonly string[] MirroredKeys =
        ["OMEGA_MENU_CONSOLE", "OMEGA_PANEL", "OMEGA_MENU_DLSS", "OMEGA_MENU_FRAMEGEN", "OMEGA_MENU_FPS"];

    private static string RayTracingMode(Dictionary<string, string> values) => values.GetValueOrDefault(RayTracingKey) switch
    {
        "off" => "off",
        "software" => "software",
        "hardware" => "hardware",
        _ when values.GetValueOrDefault("OMEGA_HW_RT") == "1" => "hardware",
        _ when values.GetValueOrDefault("OMEGA_BVH_BUILDER") == "1" => "software",
        _ => "off",
    };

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
        values[RayTracingKey] = RayTracingMode(fileValues);
        // Where Omega's files are: "" while they are in %LOCALAPPDATA%\Omega itself.
        values["StorageRoot"] = StorageLocation.Custom ?? "";
        return values;
    }

    /// One change from the page, saved before it is taken: when a file cannot be written
    /// the page gets the error and the values as they still are.
    private void Set(string key, JsonNode? value)
    {
        Settings before = settings;
        try
        {
            if (F1FileKey(key))
            {
                SetF1File(key, value is JsonValue fv && fv.TryGetValue(out string? fs) ? fs ?? "" : "");
                if (TryReadFile(out var now)) Reconcile(now);
            }
            else if (DirectRunnerKey(key) || key.StartsWith("OMEGA_", StringComparison.Ordinal))
            {
                string text = value is JsonValue v && v.TryGetValue(out string? s) ? s ?? "" : value?.ToJsonString() ?? "";
                if (text.Contains('\n') || text.Contains('\r')) throw new ArgumentException("A setting cannot hold a line break.");
                if (key == RayTracingKey && text is not ("off" or "software" or "hardware"))
                    throw new ArgumentException("Unknown ray tracing mode.");
                if (key == RayResolveKey)
                {
                    if (!TryReadFile(out var active)) throw new IOException("Could not read the current lighting settings.");
                    WriteFile(RayResolveChanges(active, text));
                }
                else WriteFile(new() { [key] = text });
                if (settings != before) SaveSettings();
            }
            else
            {
                if (JsonSerializer.SerializeToNode(settings) is not JsonObject node || !node.ContainsKey(key))
                    throw new KeyNotFoundException("Unknown setting " + key);
                node[key] = value?.DeepClone();
                settings = Normalize(node.Deserialize<Settings>() ?? settings);
                SaveSettings();
                if (key == "Folder") trainerMessage = null;
                // A mod's files follow its switch now with the game closed, else at the next start.
                if (ModSwitchKey(key) || key == "Folder") TryApplyModSwitches();
            }
            if (!launchPending) statusNote = null;
        }
        catch
        {
            RefreshAfterFailure(before);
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

    private const string RayResolveKey = "OMEGA_RT_RESOLVE";
    private const string SavedEstimatePrefix = "OMEGA_OMEGA_SAVED_ESTIMATE_";
    private static readonly (string Key, string Default)[] LightingEstimates =
        [("OMEGA_AMBIENT", "0.8"), ("OMEGA_AMBIENT_AIR", "1.5"), ("OMEGA_AMBIENT_SPECULAR", "")];

    internal static Dictionary<string, string> RayResolveChanges(IReadOnlyDictionary<string, string> active, string value)
    {
        var changes = new Dictionary<string, string>(StringComparer.Ordinal) { [RayResolveKey] = value };
        bool before = active.GetValueOrDefault(RayResolveKey) == "1";
        bool after = value == "1";
        if (before == after) return changes;

        foreach (var (key, defaultValue) in LightingEstimates)
        {
            string snapshot = SavedEstimatePrefix + key["OMEGA_".Length..];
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

    /// The runner keeps folders.txt in its default home even after F1 moves its settings.
    private static (string File, string? Previous) SettingsPaths()
    {
        if (PreviewMode) return (Path.Combine(StateDir, "runner-preferences.txt"), null);
        if (Environment.GetEnvironmentVariable("OMEGA_LAUNCHER_DARNER_FILE") is { Length: > 0 } test)
            return (test, null);
        const string name = "darner-settings.txt";
        string home = OmegaPaths.RunnerHome;
        var folders = ReadKeys(ReadLinesIfPresent(Path.Combine(home, "folders.txt")) ?? []);
        if (folders.GetValueOrDefault("DARNER_HOME") is { Length: > 0 } picked) home = picked;
        // Before the runner's first start after a move, it still has to copy the old settings.
        string? previous = folders.GetValueOrDefault("MOVE_HOME_FROM") is { Length: > 0 } from ? Path.Combine(from, name) : null;
        return (Path.Combine(home, name), previous);
    }

    private static string[]? ReadLinesIfPresent(string file)
    {
        // Share writing and deleting: this runs every second, and a plain read blocked the
        // runner's F1 save from replacing settings.ini ("being used by another process").
        try
        {
            using var stream = new FileStream(file, FileMode.Open, FileAccess.Read,
                FileShare.ReadWrite | FileShare.Delete);
            using var reader = new StreamReader(stream);
            var lines = new List<string>();
            while (reader.ReadLine() is { } line) lines.Add(line);
            return [.. lines];
        }
        catch (Exception e) when (e is FileNotFoundException or DirectoryNotFoundException) { return null; }
    }

    private static string[]? ReadSettingsLines(string file, string? previous) =>
        ReadLinesIfPresent(file) ?? (previous is null ? null : ReadLinesIfPresent(previous));

    private static Dictionary<string, string> ReadKeys(IEnumerable<string> lines)
    {
        var values = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (var line in lines)
        {
            int split = line.IndexOf('=');
            if (split < 0) continue;
            string name = line[..split].Trim();
            if (!name.StartsWith('#')) values[name] = line[(split + 1)..].Trim();
        }
        return values;
    }

    private static Dictionary<string, string> ReadLauncherValues(IEnumerable<string> lines) => ReadKeys(lines)
        .Where(pair => pair.Key.StartsWith("DARNER_", StringComparison.Ordinal))
        .ToDictionary(pair => DirectRunnerKey(pair.Key) ? pair.Key : "OMEGA_" + pair.Key["DARNER_".Length..],
            pair => pair.Key == "DARNER_MOUSE_INVERT_Y" && pair.Value != "1" ? "" : pair.Value,
            StringComparer.Ordinal);

    /// A missing file is empty. A failed read leaves the last known values on screen.
    private static bool TryReadFile(out Dictionary<string, string> values)
    {
        try
        {
            var (file, previous) = SettingsPaths();
            values = ReadLauncherValues(ReadSettingsLines(file, previous) ?? []);
            AddF1Files(values);
            return true;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or ArgumentException)
        {
            values = [];
            return false;
        }
    }

    private void WriteFile(Dictionary<string, string> changes)
    {
        try
        {
            var (file, previous) = SettingsPaths();
            var runner = changes.ToDictionary(pair => DirectRunnerKey(pair.Key) ? pair.Key : "DARNER_" + pair.Key["OMEGA_".Length..],
                pair => pair.Value, StringComparer.Ordinal);
            List<string> lines = [.. (ReadSettingsLines(file, previous) ?? ["# Shared by Omega VI Launcher and the F1 menu."])];
            WriteLines(file, lines, runner);
            var now = ReadLauncherValues(lines);
            AddF1Files(now);
            Reconcile(now);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or ArgumentException)
        {
            throw new IOException("Could not save the runner settings. " + e.Message, e);
        }
    }

    /// The runner's input switches before runner-63, now all in DARNER_CONTROLS.
    private static readonly string[] OldInputKeys = ["DARNER_MNK", "DARNER_MOUSE_CAPTURE", "DARNER_GAME_KEYBOARD"];

    /// Once, when the file still has the old input switches: Controls takes what they meant and
    /// they are removed. Controller only or Keyboard stay; Controller only with Mouse and
    /// keyboard on (a controller and the keys together) becomes Auto.
    private static void MigrateControls()
    {
        try
        {
            var (file, previous) = SettingsPaths();
            if (ReadSettingsLines(file, previous) is not { } read) return;
            List<string> lines = [.. read];
            var keys = ReadKeys(lines);
            if (!OldInputKeys.Any(keys.ContainsKey)) return;
            string controls = keys.GetValueOrDefault("DARNER_CONTROLS", "");
            if (controls == "gamepad" && keys.GetValueOrDefault("DARNER_MNK") == "1") controls = "";
            lines.RemoveAll(line => line.IndexOf('=') is int split and > 0 && OldInputKeys.Contains(line[..split].Trim()));
            WriteLines(file, lines, new(StringComparer.Ordinal) { ["DARNER_CONTROLS"] = controls });
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
    }

    /// The decal heap's defrag (CS_DefragHeap_ComputeRelocations), left out by default since
    /// runner-76; the heat haze runs, as on the console.
    private const string DecalTidyUp = "02384a60fda6f2d0";

    /// Once (6 December 2026, NitricAcidDev): a file that runs both passes (DARNER_LEAVE_OUT empty, the
    /// old "Run") leaves out the decal tidy-up, the new default. A marker beside the file keeps
    /// a later choice of "Run both" as it is.
    private static void MigrateLeaveOut()
    {
        try
        {
            var (file, previous) = SettingsPaths();
            string marker = Path.Combine(Path.GetDirectoryName(Path.GetFullPath(file))!, "omega-leave-out-v2");
            if (File.Exists(marker)) return;
            if (ReadSettingsLines(file, previous) is { } read)
            {
                List<string> lines = [.. read];
                if (ReadKeys(lines).TryGetValue("DARNER_LEAVE_OUT", out var value) && value.Trim().Length == 0)
                    WriteLines(file, lines, new(StringComparer.Ordinal) { ["DARNER_LEAVE_OUT"] = DecalTidyUp });
            }
            Directory.CreateDirectory(Path.GetDirectoryName(marker)!);
            File.WriteAllText(marker, "DARNER_LEAVE_OUT: an empty value became " + DecalTidyUp + Environment.NewLine);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
    }

    /// Replace the settings file after updating the given keys and keeping the other lines.
    private static void WriteLines(string file, List<string> lines, Dictionary<string, string> changes)
    {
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
        Reconcile(now);
        if (settings != lastSaved)
        {
            try { SaveSettings(); }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        }
        window.Emit("values", Values());
        PushState();
    }

    private void RefreshAfterFailure(Settings before)
    {
        settings = before;
        if (TryReadFile(out var now)) Reconcile(now);
        window.Emit("values", Values());
        PushState();
    }

    private void Reconcile(Dictionary<string, string> now)
    {
        foreach (string key in MirroredKeys)
            if (now.TryGetValue(key, out var value) || fileValues.ContainsKey(key))
                ApplyMirror(key, value);
        settings = settings with { RayTracing = RayTracingMode(now) != "off" };
        fileValues = now;
    }

    // ---- Resolution presets ----

    /// A preset's (console, picture, dlss, output, scale), null for an unknown one.
    private (string Console, string Res, string Dlss, string Output, string Scale)? PresetChanges(string key)
    {
        // (console, picture, dlss, output, scale)
        return key switch
        {
            "1440p-4k" => ("series-x", "4k", "quality", "3840x2160", ""),
            "720p-1080p" => ("series-s", "", "quality", "1920x1080", ""),
            "540p-1080p" => ("series-s", "", "performance", "1920x1080", ""),
            "960p-1440p" => ("series-x", "1440", "quality", "2560x1440", ""),
            "1080p-1440p" => ("series-x", "1080to1440", "off", "", ""),
            "1080p-native" => ("series-s", "", "dlaa", "1920x1080", "1.0"),
            "1440p-native" => ("series-x", "1440", "dlaa", "2560x1440", "1.0"),
            "1080p-native-x" => ("series-x", "1080", "dlaa", "1920x1080", "1.0"),
            "4k-native" => ("series-x", "4k", "dlaa", "3840x2160", "1.0"),
            "720p-1080p-x" => ("series-x", "1080", "quality", "1920x1080", ""),
            "540p-1080p-x" => ("series-x", "1080", "performance", "1920x1080", ""),
            "720p-1440p" => ("series-x", "1440", "performance", "2560x1440", ""),
            "1080p-4k" => ("series-x", "4k", "performance", "3840x2160", ""),
            _ => null,
        };
    }

    /// The settings file lines a preset sets.
    private Dictionary<string, string> PictureChanges((string Console, string Res, string Dlss, string Output, string Scale) p)
    {
        var changes = new Dictionary<string, string>
        {
            ["OMEGA_MENU_CONSOLE"] = p.Console, ["OMEGA_MENU_DLSS"] = p.Dlss,
        };
        // Series S has one picture size: the Series X picture is left as it was.
        if (p.Res.Length > 0) changes["OMEGA_MENU_RES"] = p.Res;
        // F1's Series S scene size picks the DLSS mode when it is saved (the runner's play.rs), so it
        // follows the preset's mode; otherwise a size F1 saved earlier undid the preset at launch.
        // A preset is the 1920 × 1080 Series S picture too.
        if (p.Console == "series-s")
        {
            changes["OMEGA_MENU_S_RES"] = p.Dlss switch { "balanced" => "626", "performance" => "540", "ultraperformance" => "360", _ => "720" };
            changes["OMEGA_MENU_S_OUT"] = "";
        }
        // A row changed by hand: F1's own preset shows CUSTOM (and ULTRA PERFORMANCE stops forcing its rows).
        changes["OMEGA_MENU_PRESET"] = "custom";
        return changes;
    }

    /// The presets the page offers (ui/catalog.js names them): each sets the console,
    /// the Series X picture and the DLSS mode.
    private object? ApplyPreset(string key, bool? rayTracing)
    {
        if (PresetChanges(key) is not { } p) throw new ArgumentException("Unknown preset " + key);
        var changes = PictureChanges(p);
        Settings before = settings;
        try
        {
            if (rayTracing is { } enabled)
            {
                if (!TryReadFile(out var active)) throw new IOException("Could not read the runner's ray tracing setting.");
                string mode = RayTracingMode(active);
                if (enabled && mode == "off") changes[RayTracingKey] = "hardware";
                if (!enabled && mode == "software") changes[RayTracingKey] = "off";
            }
            WriteFile(changes);
            SaveSettings();
        }
        catch
        {
            RefreshAfterFailure(before);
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
            var current = Path.Combine(OmegaPaths.Root, "data", "last-game-executable.txt");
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

    private object? SwitchPlayerProfile(int id)
    {
        if (id == PlayerProfiles.Active) return null;
        if (!LaunchIdle || updatingMods || checkingModUpdates || RunnerIsRunning())
            return new { toast = "Close the game and wait for any mod updates before switching profiles." };
        string executable = Environment.ProcessPath ?? throw new InvalidOperationException("Could not locate Omega Launcher.");
        SaveSettings();
        PlayerProfiles.Select(id);
        try
        {
            using var next = Process.Start(new ProcessStartInfo(executable)
            {
                UseShellExecute = false,
                WorkingDirectory = Environment.CurrentDirectory,
            }) ?? throw new IOException("Could not reopen the launcher.");
        }
        catch
        {
            PlayerProfiles.Select(PlayerProfiles.Active);
            throw;
        }
        window.BeginInvoke(new Action(window.Close));
        return null;
    }

    private object BrowseFolder(string key, string title)
    {
        if (key is not ("CacheFolder" or "StreamlineFolder" or "F1_HOME" or "F1_CACHE") && !key.StartsWith("OMEGA_", StringComparison.Ordinal))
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

    /// Whether the runner can start: inside a checkout (play.ps1) with the runner installed.
    private bool RunnerReady => repo is not null && RunnerInstalled;

    private bool TrainerInstalled(string? gameDirectory) => gameDirectory is not null
        && File.Exists(Path.Combine(gameDirectory, "shvi", "shvi_core.dll"))
        && ModFilePresent(TrainerPlugin(gameDirectory))
        && File.Exists(Path.Combine(gameDirectory, "shvi", "natives", "1794606036.json"));

    private bool launchPending;
    private string? statusNote;

    private void PushState() => window.Emit("state", State());

    private object State()
    {
        string? game = GamePath();
        string? gameDirectory = game is null ? null : Path.GetDirectoryName(game);
        string? previewRunner = VodkaRunner();
        bool hasPreview = previewRunner is not null;
        bool preview = PreviewMode;
        bool ready = (preview ? hasPreview : RunnerReady) && game is not null;
        bool trainerInstalled = TrainerInstalled(gameDirectory);
        bool trainerReady = !trainerPending && trainerInstalled;
        string status = launchPending && statusNote is not null ? statusNote
            : installingRunner ? runnerInstallText ?? "Installing runner…"
            : preview && !hasPreview ? "Install the runner in Setup & Updates."
            : !preview && repo is null ? "The Legacy launcher needs the Omega VI checkout."
            : !preview && !RunnerInstalled ? "Build Legacy from Setup & Updates."
            : game is null ? "Select the folder with the game executable."
            : statusNote ?? "Ready. Press F1 in game for settings.";
        int required = checks.Count(c => c.Level == Level.Required);
        int warnings = checks.Count(c => c.Level == Level.Warning);
        return new
        {
            status,
            ready,
            launching = launchPending && shaderProcess is null,
            running = launchPending,
            canLaunch = ready && LaunchIdle,
            vodkaAvailable = preview && hasPreview,
            setup = SetupState(previewRunner),
            legacyLauncherAvailable = preview && File.Exists(Path.Combine(AppContext.BaseDirectory, LegacyExeName)),
            vodkaLauncherAvailable = !preview && File.Exists(Path.Combine(AppContext.BaseDirectory, PrimaryExeName)),
            vodkaSelected = preview,
            gameValid = game is not null,
            gameDirectory,
            playerProfiles = preview ? new { active = PlayerProfiles.Active, entries = PlayerProfiles.Entries(),
                canSwitch = LaunchIdle && !updatingMods && !checkingModUpdates } : null,
            enabled = new
            {
                dlss = !settings.OriginalGraphics,
                frameGeneration = !settings.OriginalGraphics && (settings.Dlss ?? "quality") != "off",
                runner = RunnerInstalled,
                trainer = trainerReady,
                neural = NeuralReady(),
                kerosene = KeroseneInstalled,
                keroseneMulti = KeroseneMultiInstalled,
                viMp = PreviewMode && ViMpInstalled && !viMpPending,
                revivedMp = PreviewMode && RevivedMpInstalled && !revivedMpPending,
                vodkaBindings = PreviewMode && File.Exists(BindingsFile()),
                meritline = MeritlineInstalled,
            },
            shaders = new
            {
                running = shaderProcess is not null,
                preview = shaderPreview,
                canStart = shaderProcess is not null || (ready && LaunchIdle),
                text = shaderText,
                counts = shaderCounts,
                fraction = shaderFraction,
                bar = shaderBar,
            },
            warmup = WarmupState(),
            playtime = PlaytimeState(),
            menuArt = MenuArtState(),
            neural = NeuralState(),
            customMods = CustomModsState(),
            modUpdates = new { checkedVersions = modUpdates is not null, entries = modUpdates, busy = updatingMods, checking = checkingModUpdates, canCheck = repo is not null },
            viMp = ViMpState(),
            revivedMp = RevivedMpState(),
            kerosene = KeroseneState(),
            keroseneMulti = KeroseneMultiState(),
            meritline = MeritlineState(),
            achievements = AchievementsState(),
            trainer = new
            {
                pending = trainerPending,
                installed = trainerInstalled,
                on = settings.Trainer,
                version = trainerInstalled ? TrainerVersion(gameDirectory) : null,
                canChange = repo is not null && gameDirectory is not null && !trainerPending && !launchPending,
                text = trainerPending ? "Changing the ScriptHook VI installation…"
                    : gameDirectory is null ? "Select your Xbox game folder on Home."
                    : trainerMessage ?? ModSwitchText(trainerInstalled, settings.Trainer, "ScriptHook VI trainer") ??
                        (trainerInstalled ? "Press F4 in offline story mode." : "Install ScriptHook VI to use the trainer."),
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
        if (PreviewMode) return LaunchVodka(shadersOnly);
        var exe = GamePath();
        if (exe is null || repo is null || trainerPending || launchPending)
            return null;
        if (RunnerIsRunning())
            return Note(shadersOnly, "The game is already running.");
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
                            + $"{(shadersOnly ? "Preparing shaders" : "Starting the game")} while it runs can get you removed from that game's matches "
                            + "(\"Easy Anti-Cheat error: Forbidden Tool\"). Close that game first.",
                        yes = "Start anyway", no = "Cancel", danger = true,
                        cmd = shadersOnly ? "shaders" : "launch", args = new { confirmed = true },
                    },
                };
        }

        if (!RunnerInstalled)
            return Note(shadersOnly, "Build the runner first from Setup & Updates.");
        if (settings.StreamlineFolder is { Length: > 0 } sdk && !File.Exists(Path.Combine(sdk, "sl.interposer.dll")))
            return Note(shadersOnly, "Choose the Streamline folder containing sl.interposer.dll, or clear the field to use the default.");
        SyncFile();
        if (!fileValues.ContainsKey(WaterLightKey))
            WriteFile(new() { [WaterLightKey] = DefaultWaterLight });
        var selection = settings = settings with { Folder = Path.GetDirectoryName(exe) };
        SaveSettings();
        // Mods switched off on the Mods page load nothing at this start.
        if (!TryApplyModSwitches())
        {
            PushState();
            return Note(shadersOnly, modSwitchError ?? "Could not switch a mod's files.");
        }

        bool showConsole = selection.ShowPowerShell && !shadersOnly;
        var start = new ProcessStartInfo("powershell.exe")
        {
            WorkingDirectory = repo, UseShellExecute = showConsole, CreateNoWindow = !showConsole,
            RedirectStandardOutput = !showConsole, RedirectStandardError = !showConsole,
        };
        foreach (string argument in PlayArguments(selection, exe, shadersOnly))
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
        string? warmup = NewRunnerNotice();
        TrackRun(start);
        if (warmup is not null)
        {
            statusNote = warmup;
            PushState();
            return new { toast = warmup };
        }
        return null;
    }

    /// play.ps1's arguments for these settings.
    internal List<string> PlayArguments(Settings s, string exe, bool shadersOnly)
    {
        string? gameDirectory = Path.GetDirectoryName(exe);
        var list = new List<string> { "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned",
            "-File", Path.Combine(repo!, "scripts", "play.ps1"), "-Exe", exe,
            "-Console", s.SeriesX ? "series-x" : "series-s" };
        if (s.CacheFolder is { Length: > 0 } cache) list.AddRange(["-CacheDirectory", cache]);
        if (s.StreamlineFolder is { Length: > 0 } sdk) list.AddRange(["-StreamlineDirectory", sdk]);
        if (s.WindowTitleStats) list.Add("-WindowTitleStats");
        if (s.Trainer && TrainerInstalled(gameDirectory)) list.Add("-Trainer");
        // The runner's start menu shows MULTIPLAYER only with a multiplayer mod installed and
        // switched on (runner-220).
        var multiplayer = new List<string>();
        if (s.KeroseneMultiOn && s.KeroseneOn && KeroseneMultiInstalled && KeroseneInstalled) multiplayer.Add("kerosene");
        if (!shadersOnly && multiplayer.Count > 0) list.AddRange(["-Multiplayer", string.Join(",", multiplayer)]);
        list.AddRange(["-Dlss", DlssModes.Contains(s.Dlss) ? s.Dlss! : "quality"]);
        list.AddRange(["-FrameGeneration", s.FrameGeneration.ToString(CultureInfo.InvariantCulture)]);
        if (s.OriginalGraphics) list.Add("-OriginalGraphics");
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

    private async void TrackRun(ProcessStartInfo start, TemporaryKeroseneSession? temporarySession = null, string? lobbyCode = null,
        string? keroseneSave = null)
    {
        launchPending = true;
        bool soloSandbox = start.Environment.TryGetValue("OMEGA_SINGLE_MODE", out var singleMode) && singleMode == "sandbox";
        bool keroseneSession = start.Environment.ContainsKey("OMEGA_COOP_SAVE_DIR") && !soloSandbox;
        bool sandbox = start.Environment.TryGetValue("OMEGA_SANDBOX", out var sandboxMode) && sandboxMode == "1";
        bool multiplayer = keroseneSession || sandbox;
        string mode = sandbox ? "Kerosene MP Sandbox" : keroseneSession ? "Kerosene MP Co-op" : "Omega VI";
        bool openKeroseneLobby = start.Environment.TryGetValue("OMEGA_KEROSENE_OPEN_LOBBY", out var openLobby) && openLobby == "1";
        statusNote = multiplayer ? $"Opening {mode}…" : soloSandbox ? "Starting Omega VI Sandbox…" : "Starting Omega VI…";
        PushState();
        string done;
        string? nextAction = null;
        string? restartRequest = PreviewMode && start.Environment.TryGetValue("OMEGA_PREVIEW_RESTART_REQUEST", out var request)
            ? request : null;
        try
        {
            // The logs open first: a locked log must not leave the game running unwatched.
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
                using var run = Process.Start(start) ?? throw new IOException("Could not start Omega.");
                Task handoff = restartRequest is not null &&
                    start.Environment.TryGetValue("OMEGA_PREVIEW_VI_MP", out var viMp) && viMp == "1"
                    ? WatchViMpHandoff(start, run, restartRequest) : Task.CompletedTask;
                Task windowHealth = PreviewMode ? WatchGameWindowAsync(run.Id) : Task.CompletedTask;
                if (!multiplayer)
                {
                    statusNote = soloSandbox ? "Omega VI Sandbox is running." : "Omega VI is running.";
                    PushState();
                }
                Task opening = multiplayer ? WatchKeroseneWindowAsync(run, mode) : Task.CompletedTask;
                if (stdout is not null && stderr is not null)
                    await Task.WhenAll(run.StandardOutput.BaseStream.CopyToAsync(stdout),
                        run.StandardError.BaseStream.CopyToAsync(stderr), run.WaitForExitAsync());
                else
                    await run.WaitForExitAsync();
                await Task.WhenAll(handoff, windowHealth, opening);
                int exitCode = run.ExitCode;
                if (restartRequest is not null) File.Delete(restartRequest + ".ready");
                if (restartRequest is not null && File.Exists(restartRequest))
                {
                    nextAction = File.ReadAllText(restartRequest).Trim();
                    File.Delete(restartRequest);
                }
                done = exitCode == 0 ? "The game exited."
                    : start.RedirectStandardError ? $"The game exited with code {exitCode}. See game-stderr.log in Open logs."
                    : $"The game exited with code {exitCode}. The runner's logs are in Local AppData under Omega\\darner\\logs.";
            }
        }
        catch (Exception e)
        {
            // async void: nothing may escape, or the whole launcher closes.
            done = "Could not start the game. " + e.Message;
        }
        finally
        {
            if (multiplayer && start.Environment.TryGetValue("LARP_MODS_DIR", out string? mods) && mods is not null)
            {
                try { CopyNewerKeroseneMenuSettings(KeroseneMenuSettings(mods), KeroseneMenuSettings(KeroseneMods)); }
                catch (Exception e) when (e is IOException or UnauthorizedAccessException)
                {
                    Trace.TraceWarning("Could not keep Kerosene menu settings: {0}", e.Message);
                }
            }
            if (temporarySession is { } session)
            {
                try
                {
                    CopyKerosenePlayerProfiles(session.Saves, session.Profile);
                    RemoveTemporaryGameSession(session.Directory);
                }
                catch (Exception e) when (e is IOException or UnauthorizedAccessException)
                {
                    Trace.TraceWarning("Kept temporary Kerosene files for profile recovery: {0}", e.Message);
                }
            }
            launchPending = false;
        }
        statusNote = done;
        PushState();
        bool startLobby = TryReadKeroseneLobbyAction(nextAction, out bool sandboxLobby, out string? requestedCode);
        if (startLobby || nextAction == "restart")
        {
            bool launchSandbox = startLobby ? sandboxLobby : sandbox;
            bool launchCoOp = startLobby ? !sandboxLobby : keroseneSession;
            string nextMode = launchSandbox ? "Kerosene MP Sandbox" : launchCoOp ? "Kerosene MP Co-op" : "Omega VI";
            try
            {
                if (LaunchVodka(shadersOnly: false, keroseneSession: launchCoOp, keroseneSave: keroseneSave,
                    lobbyCode: startLobby ? requestedCode : lobbyCode, sandbox: launchSandbox,
                    openKeroseneLobby: !startLobby && openKeroseneLobby) is not null)
                    window.Emit("toast", $"Could not open {nextMode}. Start Omega again from the launcher.");
            }
            catch (Exception e)
            {
                window.Emit("toast", $"Could not open {nextMode}. " + e.Message);
            }
        }
        else if (nextAction is "single-story" or "single-sandbox")
        {
            // The start menu's Single Player page closed the game to play the other mode.
            for (int wait = 0; wait < 50 && RunnerIsRunning(); wait++) await Task.Delay(100);
            string nextMode = nextAction == "single-sandbox" ? "Sandbox" : "Story";
            try
            {
                // Like a normal start, compile the pipelines first (the Warm-up page); with
                // everything cached this ends within moments.
                if (PreviewMode && LaunchVodka(shadersOnly: true) is { } notPrepared)
                {
                    window.Emit("toast", notPrepared.GetType().GetProperty("toast")?.GetValue(notPrepared) as string
                        ?? $"Could not prepare the shaders for {nextMode}.");
                    return;
                }
                if (shaderTask is { } preparing) await preparing;
                if (shaderCancelled)
                {
                    window.Emit("toast", $"Shader preparation was cancelled, so {nextMode} did not start.");
                    return;
                }
                object? failed = LaunchVodka(shadersOnly: false, soloSandbox: nextAction == "single-sandbox", singleDirect: true);
                string? toast = failed?.GetType().GetProperty("toast")?.GetValue(failed) as string;
                if (failed is not null) window.Emit("toast", toast ?? $"Could not open {nextMode}. Start Omega again from the launcher.");
            }
            catch (Exception e)
            {
                window.Emit("toast", $"Could not open {nextMode}. " + e.Message);
            }
        }
        else if (nextAction == "revived-mp")
        {
            // The start menu's ReVIvedMP tile closed the game to open Host or Join.
            for (int wait = 0; wait < 50 && RunnerIsRunning(); wait++) await Task.Delay(100);
            object? opened = OpenRevivedMp();
            string? toast = opened?.GetType().GetProperty("toast")?.GetValue(opened) as string;
            if (toast is not null) window.Emit("toast", toast);
        }
        else
        {
            _ = RefreshAndApplyModUpdatesAsync();
        }
    }

    private async Task WatchKeroseneWindowAsync(Process run, string mode)
    {
        while (!run.HasExited)
        {
            run.Refresh();
            if (run.MainWindowHandle != IntPtr.Zero)
            {
                statusNote = $"{mode} is running.";
                PushState();
                return;
            }
            await Task.Delay(200);
        }
    }

    // ---- Shader preparation ----

    private Process? shaderProcess;
    private Task? shaderTask;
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
            ReadRunnerProgress();
            shaderCancelled |= runnerProgressState == "cancelled";
            WarmupFinished(shaderCancelled ? "Cancelled" : run.ExitCode == 0 ? "Done" : $"Failed ({run.ExitCode})");
            shaderText = shaderCancelled ? "Shader preparation cancelled. Completed cache entries are kept."
                : run.ExitCode == 0 ? (shaderPreview && shaderTotal == 0 ? "No shader containers found." : "Shader preparation finished.")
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

    /// The preloader's lines as progress.
    private void ShaderLine(string line)
    {
        if (shaderPreview && line.StartsWith("containers   scanning for shaders", StringComparison.Ordinal))
        {
            shaderText = "Scanning for shaders…";
            var scan = Regex.Match(line, @"files scanned: (\d+), unique shaders: (\d+)");
            if (scan.Success)
                shaderCounts = $"{Number(scan.Groups[1].Value):N0} files scanned · {Number(scan.Groups[2].Value):N0} shaders found";
        }
        else if (shaderPreview && Regex.Match(line, @"^PROGRESS (\d+)/(\d+)$") is { Success: true } preview)
        {
            int done = Number(preview.Groups[1].Value);
            int total = Number(preview.Groups[2].Value);
            if (total == shaderTotal && done < shaderDone) return;
            SetShaderProgress(done, total);
            WarmupCounted(done, total);
            shaderCounts = "";
            shaderText = $"Preparing shaders · {done:N0} / {total:N0}";
        }
        else if (line.StartsWith("Preloading shaders:", StringComparison.Ordinal))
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
        if (!shaderPreview && RunnerCancel())
        {
            shaderCancelled = true;
            shaderText = "Cancelling: the runner keeps what it has built…";
            PushState();
            // The runner stops within a moment; if it doesn't, it is ended.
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

    private static string? TrainerVersion(string? gameDirectory) => gameDirectory is null ? null
        : ReadPinMarker(Path.Combine(gameDirectory, "shvi", "omega-version.txt"));

    private async Task ChangeTrainerAsync(bool remove, string? releaseVersion = null)
    {
        var game = GamePath();
        if (game is null || repo is null || trainerPending || launchPending) return;
        if (RunnerIsRunning())
        {
            trainerMessage = "Close the game before changing ScriptHook VI.";
            PushState();
            return;
        }
        trainerPending = true;
        trainerMessage = null;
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
            releaseVersion ??= modUpdates?.FirstOrDefault(update => update.Id == "trainer" && update.Available)?.Target
                ?? TrainerVersion(Path.GetDirectoryName(game));
            if (remove) start.ArgumentList.Add("-Remove");
            else if (!CoopInstalled(Path.GetDirectoryName(game)) && releaseVersion is not null &&
                System.Text.RegularExpressions.Regex.IsMatch(releaseVersion, @"^v0\.[0-9]+\.[0-9]+$"))
            {
                start.ArgumentList.Add("-ReleaseVersion");
                start.ArgumentList.Add(releaseVersion);
            }
            using var installer = Process.Start(start) ?? throw new IOException("Could not start the installer.");
            var output = installer.StandardOutput.ReadToEndAsync();
            var errors = installer.StandardError.ReadToEndAsync();
            await Task.WhenAll(output, errors, installer.WaitForExitAsync());
            File.WriteAllText(log, output.Result + Environment.NewLine + errors.Result);
            trainerMessage = installer.ExitCode != 0
                ? "Could not change ScriptHook VI. See scripthook-update.log in Open logs."
                : remove ? "ScriptHook VI trainer removed. Shared runtime files were kept."
                : settings.Trainer ? "ScriptHook VI trainer installed. Press F4 in offline story mode."
                : "ScriptHook VI trainer installed. Turn it on here to use it.";
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            trainerMessage = "Could not change ScriptHook VI. " + error.Message;
        }
        finally
        {
            TryApplyModSwitches();
            trainerPending = false;
            if (modUpdates is not null) modUpdates = ReadModUpdates(ModPins());
            PushState();
        }
    }

    // ---- Recommended settings ----

    /// What the last Recommended settings box showed, so Apply applies exactly that.
    private (string Preset, string Aspect)? pendingRecommendation;

    private async Task<object?> Recommend(bool apply)
    {
        if (apply && pendingRecommendation is { } shown)
            return ApplyRecommendation(shown.Preset, shown.Aspect);
        var adapter = await ReadGraphicsCard();
        int memoryMb = adapter?.MemoryMb ?? 0;
        var sdk = StreamlineDir(settings.StreamlineFolder);
        bool useDlss = File.Exists(Path.Combine(sdk, "sl.interposer.dll"));
        var monitor = PrimaryMonitor();
        var (preset, aspect) = RecommendedPicture(monitor, memoryMb, useDlss);
        if (!apply)
        {
            pendingRecommendation = (preset, aspect);
            string hardware = adapter is { } gpu ? $"{gpu.Name} · {gpu.MemoryMb / 1024.0:0.#} GiB" : "Graphics memory unavailable";
            if (monitor is { } m) hardware += $" · Monitor {m.Width} × {m.Height}";
            var p = PresetChanges(preset)!.Value;
            string console = p.Console == "series-x" ? "Series X" : "Series S";
            var lines = new List<string>
            {
                $"{console} · {PresetLabels[preset]}" + (aspect.Length > 0 ? $" · {aspect}" : ""),
                "30 FPS target",
                useDlss ? $"DLSS {CultureInfo.InvariantCulture.TextInfo.ToTitleCase(p.Dlss == "dlaa" ? "DLAA" : p.Dlss)}" : "Game upscaling",
                "Frame Generation off", "Automatic VRAM budget and all texture levels",
            };
            return new
            {
                confirm = new
                {
                    title = "Recommended settings", text = hardware, list = lines, yes = "Apply", no = "Cancel",
                    cmd = "recommend", args = new { apply = true },
                },
            };
        }
        return ApplyRecommendation(preset, aspect);
    }

    private static readonly Dictionary<string, string> PresetLabels = new()
    {
        ["1440p-4k"] = "1440p → 4K", ["1080p-4k"] = "1080p → 4K", ["960p-1440p"] = "960p → 1440p", ["720p-1440p"] = "720p → 1440p",
        ["720p-1080p"] = "720p → 1080p", ["540p-1080p"] = "540p → 1080p",
    };

    /// The resolution preset (render size → output size) for the primary monitor and the card's
    /// memory: the output follows the monitor's height (4K, 1440p, else 1080p), the render size
    /// what the memory holds. Without DLSS: Series S's own 1080p. 0 MB (unknown) counts as 8 GB.
    /// A 1440-line picture also gets the monitor's shape (F1's ASPECT RATIO: 16:10, 21:9, 32:9).
    internal static (string Preset, string Aspect) RecommendedPicture((int Width, int Height)? monitor, int memoryMb, bool dlss)
    {
        if (!dlss) return ("720p-1080p", "");
        int gb = memoryMb > 0 ? memoryMb / 1024 : 8;
        int height = monitor?.Height ?? 1080;
        string preset = height >= 2160 ? gb >= 12 ? "1440p-4k" : gb >= 8 ? "1080p-4k" : "540p-1080p"
            : height >= 1440 ? gb >= 10 ? "960p-1440p" : gb >= 6 ? "720p-1440p" : "540p-1080p"
            : gb >= 6 ? "720p-1080p" : "540p-1080p";
        string aspect = "";
        if (monitor is { } m && preset is "960p-1440p" or "720p-1440p")
        {
            double ratio = (double)m.Width / m.Height;
            aspect = ratio >= 3.4 ? "32:9" : ratio >= 2.3 ? "21:9" : ratio is >= 1.55 and < 1.7 ? "16:10" : ratio < 1.45 ? "4:3" : "";
        }
        return (preset, aspect);
    }

    [System.Runtime.InteropServices.StructLayout(System.Runtime.InteropServices.LayoutKind.Sequential, CharSet = System.Runtime.InteropServices.CharSet.Unicode)]
    private struct DevMode
    {
        [System.Runtime.InteropServices.MarshalAs(System.Runtime.InteropServices.UnmanagedType.ByValTStr, SizeConst = 32)] public string DeviceName;
        public short SpecVersion, DriverVersion, Size, DriverExtra;
        public int Fields, PositionX, PositionY, DisplayOrientation, DisplayFixedOutput;
        public short Color, Duplex, YResolution, TTOption, Collate;
        [System.Runtime.InteropServices.MarshalAs(System.Runtime.InteropServices.UnmanagedType.ByValTStr, SizeConst = 32)] public string FormName;
        public short LogPixels;
        public int BitsPerPel, PelsWidth, PelsHeight, DisplayFlags, DisplayFrequency;
        public int IcmMethod, IcmIntent, MediaType, DitherType, Reserved1, Reserved2, PanningWidth, PanningHeight;
    }

    [System.Runtime.InteropServices.DllImport("user32.dll", CharSet = System.Runtime.InteropServices.CharSet.Unicode)]
    private static extern bool EnumDisplaySettingsW(string? device, int mode, ref DevMode devMode);

    /// The primary monitor's mode in real pixels (not scaled by Windows' display scaling).
    private static (int Width, int Height)? PrimaryMonitor()
    {
        try
        {
            var mode = new DevMode { Size = (short)System.Runtime.InteropServices.Marshal.SizeOf<DevMode>() };
            if (EnumDisplaySettingsW(Screen.PrimaryScreen?.DeviceName, -1, ref mode) && mode.PelsWidth > 0 && mode.PelsHeight > 0)
                return (mode.PelsWidth, mode.PelsHeight);
            return Screen.PrimaryScreen?.Bounds is { Width: > 0 } b ? (b.Width, b.Height) : null;
        }
        catch (Exception e) when (e is DllNotFoundException or EntryPointNotFoundException) { return null; }
    }

    private object? ApplyRecommendation(string preset, string aspect)
    {
        pendingRecommendation = null;
        var p = PresetChanges(preset)!.Value;
        Settings before = settings;
        settings = settings with
        {
            SeriesX = p.Console == "series-x", OriginalGraphics = false,
            FrameLimit = "30", Dlss = p.Dlss, FrameGeneration = 0,
        };
        var changes = MirroredKeys.ToDictionary(key => key, key => Mirrored(key)!);
        foreach (var (key, value) in PictureChanges(p)) changes[key] = value;
        changes["OMEGA_ASPECT"] = aspect;
        changes["OMEGA_VRAM_BUDGET_MB"] = "";
        changes["OMEGA_LEVELS_ON_DEMAND"] = "0";
        try
        {
            WriteFile(changes);
            SaveSettings();
        }
        catch
        {
            RefreshAfterFailure(before);
            throw;
        }
        statusNote = "Recommended settings applied.";
        window.Emit("values", Values());
        PushState();
        return new { toast = "Recommended settings applied." };
    }

    // ---- Small helpers ----

    private const string FluxerInvite = "https://fluxer.gg/q8FDrM1F";

    private object? Open(string what)
    {
        if (what == "shaderLog")
        {
            string log = File.Exists(RunnerWarmupLog) ? RunnerWarmupLog : Path.Combine(StateDir, "shader-stdout.log");
            if (shaderPreview || (shaderProcess is null && ReadWarmupRuns().FirstOrDefault()?.Preview == true))
                log = PreviewWarmupLog;
            if (!File.Exists(log)) return new { toast = "No warm-up has written a log yet." };
            Process.Start(new ProcessStartInfo(log) { UseShellExecute = true })?.Dispose();
            return null;
        }
        if (what == "profile")
        {
            string? report = NewestProfile();
            if (report is null) return new { toast = "No profile yet. Turn on Profiling in Settings > Runner and launch, then play for 20 seconds." };
            Process.Start(new ProcessStartInfo(report) { UseShellExecute = true })?.Dispose();
            return null;
        }
        string root = OmegaPaths.Root;
        string? path = what switch
        {
            "logs" => StateDir,
            "gameLogs" => Path.Combine(OmegaPaths.RunnerHome, "logs"),
            "data" => root,
            "customMods" when PreviewMode => CustomModsFolder,
            "cache" when PreviewMode => VodkaCacheDirectory(),
            "cache" => settings.CacheFolder is { Length: > 0 } cache ? Path.Combine(cache, "cache-runner") : Path.Combine(OmegaPaths.RunnerHome, "cache"),
            "game" => GamePath() is { } exe ? Path.GetDirectoryName(exe) : null,
            "repo" => repo,
            "settingsFile" => Path.GetDirectoryName(SettingsPaths().File),
            _ => throw new ArgumentException("Unknown folder " + what),
        };
        if (what is "logs" or "customMods" && path is not null) Directory.CreateDirectory(path);
        if (path is null || !Directory.Exists(path))
            return new { toast = "That folder does not exist yet." };
        Process.Start(new ProcessStartInfo(path) { UseShellExecute = true })?.Dispose();
        return null;
    }

    /// The newest profile-top.txt (DARNER_PROFILE=1, runner-147): written beside the play log, in the
    /// logs folder of the runner's home (F1 can move it) or of its default home.
    private static string? NewestProfile()
    {
        var dirs = new List<string> { Path.Combine(OmegaPaths.RunnerHome, "logs") };
        try
        {
            if (Path.GetDirectoryName(SettingsPaths().File) is { } home) dirs.Add(Path.Combine(home, "logs"));
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or ArgumentException) { }
        return dirs.Distinct(StringComparer.OrdinalIgnoreCase).Where(Directory.Exists)
            .SelectMany(dir =>
            {
                try { return Directory.EnumerateFiles(dir, "profile-top.txt", SearchOption.AllDirectories); }
                catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return Enumerable.Empty<string>(); }
            })
            .OrderByDescending(File.GetLastWriteTimeUtc).FirstOrDefault();
    }

    /// Settings → Folders → Storage location: checks the folder and asks before moving.
    private object? AskStorage(bool pick, string to)
    {
        if (pick)
        {
            using var dialog = new FolderBrowserDialog
            {
                Description = "Choose where Omega keeps its files (runners, saves, caches)",
                UseDescriptionForTitle = true,
                SelectedPath = StorageLocation.Custom ?? "",
            };
            if (dialog.ShowDialog(window) != DialogResult.OK) return null;
            to = dialog.SelectedPath;
        }
        string? destination;
        try { destination = StorageLocation.Destination(to); }
        catch (Exception e) when (e is InvalidOperationException or IOException or ArgumentException or UnauthorizedAccessException)
        {
            return new { toast = e.Message };
        }
        if (destination is null) return new { toast = "Omega's files are already there." };
        if (RunnerIsRunning()) return new { toast = "Close the game before moving Omega's files." };
        string from = StorageLocation.Current;
        bool back = StorageLocation.Same(destination, OmegaPaths.Root);
        return new
        {
            confirm = new
            {
                title = back ? "Move Omega's files back to the default?" : "Move Omega's files?",
                text = $"Everything in {from} ({StorageLocation.Gb(StorageLocation.SizeOf(from))}: runners, saves, shader caches, settings) moves to {destination}. "
                    + "The launcher restarts and shows the progress; another drive takes a few minutes."
                    + (back ? "" : $" {OmegaPaths.Root} stays as a link to the new folder."),
                yes = "Move and restart",
                cmd = "storageGo",
                args = new { to = destination },
            },
        };
    }

    private object MoveStorage(string to)
    {
        if (RunnerIsRunning()) return new { toast = "Close the game before moving Omega's files." };
        StorageLocation.Request(to);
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
