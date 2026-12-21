using System.Diagnostics;
using System.Text.RegularExpressions;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private static string RevivedMpRoot => Path.Combine(OmegaPaths.Root, "revived-mp");
    private static string RevivedMpProgram => Path.Combine(RevivedMpRoot, "program");
    private static string RevivedMpLauncher => Path.Combine(RevivedMpProgram, "ReVIved-Launcher.exe");
    private static string RevivedMpVersionFile => Path.Combine(RevivedMpProgram, "version.txt");
    private static string RevivedMpData => Path.Combine(RevivedMpRoot, "data");
    private static string RevivedMpRuntime => Path.Combine(RevivedMpData, "runtime");
    private static string RevivedMpLarp => Path.Combine(RevivedMpRuntime, "CNF-Larp");

    private static bool RevivedMpInstalled =>
        File.Exists(RevivedMpVersionFile) && File.Exists(RevivedMpLauncher) &&
        Directory.Exists(Path.Combine(RevivedMpProgram, "mods")) &&
        Directory.Exists(Path.Combine(RevivedMpProgram, "server"));

    private bool revivedMpPending;
    private string? revivedMpMessage;

    private object? RevivedMpState()
    {
        if (!PreviewMode) return null;
        bool installed = RevivedMpInstalled;
        string? version = null;
        try { if (installed) version = File.ReadAllText(RevivedMpVersionFile).Trim(); }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException) { }
        return new
        {
            pending = revivedMpPending,
            installed,
            version,
            on = settings.RevivedMpOn,
            canChange = repo is not null && LaunchIdle,
            canOpen = installed && settings.RevivedMpOn && !revivedMpPending && LaunchIdle && !RunnerIsRunning() && !RevivedLauncherRunning(),
            text = revivedMpPending ? (installed ? "Reinstalling ReVIvedMP…" : "Installing ReVIvedMP…")
                : revivedMpMessage ?? (installed
                    ? settings.RevivedMpOn
                        ? "Host or join from the ReVIvedMP launcher. Turn off Load ReVIvedMP to disable it without uninstalling."
                        : "ReVIvedMP is switched off. Turn on Load ReVIvedMP to use Host or Join again."
                    : "Install the official ReVIvedMP launcher and Windows server package. Host and join are managed in its own window."),
        };
    }

    private async Task ChangeRevivedMpAsync(bool remove, string? releaseVersion = null)
    {
        if (repo is null || revivedMpPending || launchPending) return;
        if (RunnerIsRunning() || RevivedLauncherRunning())
        {
            revivedMpMessage = "Close the game and ReVIvedMP launcher before changing its files.";
            PushState();
            return;
        }

        revivedMpPending = true;
        revivedMpMessage = null;
        PushState();
        try
        {
            Directory.CreateDirectory(StateDir);
            var start = new ProcessStartInfo("powershell.exe")
            {
                WorkingDirectory = repo,
                UseShellExecute = false,
                CreateNoWindow = true,
                RedirectStandardOutput = true,
                RedirectStandardError = true,
            };
            foreach (string argument in new[] { "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned",
                "-File", Path.Combine(repo, "scripts", "Install-ReVivedMP.ps1") })
                start.ArgumentList.Add(argument);
            if (remove) start.ArgumentList.Add("-Remove");
            else
            {
                releaseVersion ??= modUpdates?.FirstOrDefault(update => update.Id == "revivedMp")?.Target ?? "0.1.134";
                releaseVersion = releaseVersion.TrimStart('v', 'V');
                if (Regex.IsMatch(releaseVersion, @"\A[0-9]+\.[0-9]+\.[0-9]+\z"))
                {
                    start.ArgumentList.Add("-ReleaseVersion");
                    start.ArgumentList.Add(releaseVersion);
                }
            }
            using var installer = Process.Start(start) ?? throw new IOException("Could not start the ReVIvedMP installer.");
            Task output = installer.StandardOutput.ReadToEndAsync();
            Task errors = installer.StandardError.ReadToEndAsync();
            await Task.WhenAll(output, errors, installer.WaitForExitAsync());
            File.WriteAllText(Path.Combine(StateDir, "revived-mp.log"), ((Task<string>)output).Result + Environment.NewLine + ((Task<string>)errors).Result);
            revivedMpMessage = installer.ExitCode == 0
                ? (remove ? "ReVIvedMP launcher files removed. Its data and save backups were kept." : "ReVIvedMP installed and verified.")
                : "Could not change ReVIvedMP. See revived-mp.log in Open logs.";
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or InvalidOperationException or System.ComponentModel.Win32Exception)
        {
            revivedMpMessage = "Could not change ReVIvedMP. " + error.Message;
        }
        finally
        {
            revivedMpPending = false;
            PushState();
        }
    }

    private object? OpenRevivedMp()
    {
        if (!settings.RevivedMpOn) return new { toast = "Turn on Load ReVIvedMP in Mods first." };
        if (!RevivedMpInstalled) return new { toast = "Install ReVIvedMP from Mods first." };
        if (RevivedLauncherRunning()) return new { toast = "ReVIvedMP is already open." };
        if (launchPending || RunnerIsRunning()) return new { toast = "Close the game before opening ReVIvedMP." };
        try
        {
            if (GamePath() is not { } game || PreviewRunnerExe() is not { } runner)
                return new { toast = "Choose a game folder and install Omega Runner NG first." };
            Directory.CreateDirectory(RevivedMpData);
            string roaming = Path.Combine(RevivedMpData, "appdata");
            string local = Path.Combine(RevivedMpData, "localappdata");
            Directory.CreateDirectory(roaming);
            Directory.CreateDirectory(local);
            ConfigureRevivedRuntime(game, runner);
            SeedMultiplayerDefaultSave(Path.Combine(RevivedMpData, "saves"), game);
            SyncGameSettingsTo(Path.Combine(RevivedMpData, "saves"), game);
            ConnectRevivedLauncher(roaming);
            SeedRevivedKeys(roaming);
            var start = new ProcessStartInfo(RevivedMpLauncher)
            {
                WorkingDirectory = RevivedMpProgram,
                UseShellExecute = false,
            };
            start.Environment["APPDATA"] = roaming;
            start.Environment["LOCALAPPDATA"] = local;
            start.Environment["REVIVED_LAUNCHER_HOME"] = RevivedMpProgram;
            SetRevivedRunnerEnvironment(start, game, runner);
            var opened = Process.Start(start);
            if (opened is not null) _ = WatchRevivedLauncherAsync(opened);
            return new { toast = "ReVIvedMP is opening. Host or Join will use Omega Runner NG and its current settings." };
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or InvalidOperationException or System.ComponentModel.Win32Exception)
        {
            return new { toast = "Could not open ReVIvedMP. " + error.Message };
        }
    }

    // ReVIved checks <Layer>\data (the saves "larp has now") before it lets LAUNCH run, and the
    // game itself uses LARP_DATA_DIR = revived-mp\data\saves. Make the first a junction to the
    // second, so the launcher stays ready and both see the same saves. A real folder is left alone.
    private static void EnsureRevivedLarpData()
    {
        try
        {
            string link = Path.Combine(RevivedMpLarp, "data");
            if (Directory.Exists(link) || File.Exists(link)) return;
            if (new DirectoryInfo(link).LinkTarget is not null) Directory.Delete(link);
            string saves = Path.Combine(RevivedMpData, "saves");
            Directory.CreateDirectory(saves);
            var start = new ProcessStartInfo("cmd.exe") { UseShellExecute = false, CreateNoWindow = true };
            foreach (string argument in new[] { "/c", "mklink", "/J", link, saves }) start.ArgumentList.Add(argument);
            using var process = Process.Start(start);
            process?.WaitForExit(10000);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            Trace.TraceWarning("Could not link the ReVIvedMP Layer data folder: {0}", e.Message);
        }
    }

    // While the ReVIved launcher is open, keep its Layer folder as it needs it (the data link), so a
    // second Host/Join works without reopening Omega, and log the game's starts and exits
    // (logs\revived-watch.log) so a "second launch" report shows what really happened.
    private async Task WatchRevivedLauncherAsync(Process launcher)
    {
        string log = Path.Combine(StateDir, "revived-watch.log");
        void Log(string line)
        {
            try { File.AppendAllText(log, $"{DateTimeOffset.Now:O} {line}{Environment.NewLine}"); }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        }
        try
        {
            using (launcher)
            {
                Directory.CreateDirectory(StateDir);
                Log($"ReVIved launcher opened (pid {launcher.Id}).");
                var seen = new HashSet<int>();
                string? layerState = null;
                while (!launcher.HasExited)
                {
                    EnsureRevivedLarpData();
                    string state = string.Join(" ", new[]
                    {
                        Directory.Exists(Path.Combine(RevivedMpLarp, "data")) ? "data" : "NO-data",
                        File.Exists(Path.Combine(RevivedMpLarp, "bin", "larp.exe")) ? "larp.exe" : "NO-larp.exe",
                        File.Exists(Path.Combine(RevivedMpLarp, "game-dir.txt")) ? "game-dir" : "NO-game-dir",
                        Directory.Exists(Path.Combine(RevivedMpLarp, "mods")) && Directory.EnumerateFiles(Path.Combine(RevivedMpLarp, "mods"), "revived-*.dll").Any() ? "dll" : "NO-dll",
                    });
                    if (state != layerState) { layerState = state; Log("Layer: " + state); }
                    var now = new HashSet<int>();
                    foreach (var game in Process.GetProcessesByName("omega"))
                    {
                        using (game) { now.Add(game.Id); if (seen.Add(game.Id)) Log($"Game started (pid {game.Id})."); }
                    }
                    foreach (int gone in seen.Where(id => !now.Contains(id)).ToArray())
                    {
                        seen.Remove(gone);
                        Log($"Game exited (pid {gone}).");
                    }
                    await Task.Delay(TimeSpan.FromSeconds(2));
                }
                Log("ReVIved launcher closed.");
            }
        }
        catch (Exception e) when (e is InvalidOperationException or IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            Log("Watch stopped: " + e.Message);
        }
    }

    private void ConfigureRevivedRuntime(string game, string runner)
    {
        string bin = Path.Combine(RevivedMpLarp, "bin");
        Directory.CreateDirectory(bin);
        EnsureRevivedLarpData();
        File.WriteAllText(Path.Combine(RevivedMpLarp, "game-dir.txt"), Path.GetDirectoryName(game) + "\r\n");
        File.WriteAllText(Path.Combine(RevivedMpLarp, "options.ini"), "frame_rate = 60\r\nstream_budget = default\r\n");
        File.WriteAllText(Path.Combine(RevivedMpLarp, "series-s.cmd"), RevivedSeriesScript("series-s"));
        File.WriteAllText(Path.Combine(RevivedMpLarp, "series-x.cmd"), RevivedSeriesScript("series-x"));

        // ReVIved validates a Larp-shaped folder. Its host/join scripts below use the
        // selected Omega executable directly, so keep this link only as the launcher's
        // required marker. Recreate it after runner slot updates.
        string marker = Path.Combine(bin, "larp.exe");
        if (File.Exists(marker)) File.Delete(marker);
        if (!CreateHardLink(marker, runner, IntPtr.Zero))
            throw new System.ComponentModel.Win32Exception(System.Runtime.InteropServices.Marshal.GetLastWin32Error(),
                "Could not connect ReVIvedMP to Omega Runner NG.");
    }

    // ReVIvedMP keeps its Layer folder in launcher.toml (larp_root), so a folder chosen in its
    // Settings > Game (or found by Find it) wins over Omega's CNF-Larp folder and Host/Join then
    // start another layer. Point it back at Omega's folder on every open and drop a chosen Layer
    // exe, so Host/Join go through series-s.cmd / series-x.cmd and Omega Runner NG.
    // Off switch: OMEGA_REVIVED_LAYER=0 in the runner settings file keeps the user's own choice.
    private void ConnectRevivedLauncher(string roaming)
    {
        if (fileValues.GetValueOrDefault("OMEGA_REVIVED_LAYER") == "0") return;
        string folder = Path.Combine(roaming, "ReVIved");
        Directory.CreateDirectory(folder);
        string file = Path.Combine(folder, "launcher.toml");
        string? existing = File.Exists(file) ? File.ReadAllText(file) : null;
        string connected = RevivedLauncherToml.Connect(existing, RevivedMpLarp, settings.SeriesX);
        if (connected == existing) return;
        string temporary = file + ".omega-tmp";
        File.WriteAllText(temporary, connected);
        File.Move(temporary, file, overwrite: true);
    }

    // Omega's keybind defaults for ReVIvedMP (RevivedLauncherToml.SeedKeys): missing keys on
    // every open, ReVIvedMP's own defaults moved once (marker beside the file).
    // Off switch: OMEGA_REVIVED_KEYS=0 in the runner settings file.
    private void SeedRevivedKeys(string roaming)
    {
        if (fileValues.GetValueOrDefault("OMEGA_REVIVED_KEYS") == "0") return;
        try
        {
            string folder = Path.Combine(roaming, "ReVIved");
            Directory.CreateDirectory(folder);
            string file = Path.Combine(folder, "launcher.toml");
            string marker = file + ".omega-keys";
            string? existing = File.Exists(file) ? File.ReadAllText(file) : null;
            string seeded = RevivedLauncherToml.SeedKeys(existing, firstTime: !File.Exists(marker));
            if (seeded != existing)
            {
                string temporary = file + ".omega-tmp";
                File.WriteAllText(temporary, seeded);
                File.Move(temporary, file, overwrite: true);
            }
            if (!File.Exists(marker)) File.WriteAllText(marker, "1\r\n");
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            // Best effort; never block opening ReVIvedMP.
        }
    }

    private static string RevivedSeriesScript(string console) =>
        "@echo off\r\n" +
        "set /p LARP_GAME_DIR=<\"%~dp0game-dir.txt\"\r\n" +
        "set \"OMEGA_REVIVED_EXTRA_ARGS=\"\r\n" +
        "if defined OMEGA_VRAM_BUDGET_MB set \"OMEGA_REVIVED_EXTRA_ARGS=--card-budget %OMEGA_VRAM_BUDGET_MB%\"\r\n" +
        "set \"OMEGA_REVIVED_GAME_ARGS=\"\r\n" +
        "if \"%OMEGA_SKIP_BINK%\"==\"1\" set \"OMEGA_REVIVED_GAME_ARGS=-- -skipToIIS\"\r\n" +
        "\"%OMEGA_REVIVED_RUNNER%\" run \"%LARP_GAME_DIR%\\game_scarlett_master.exe\" --execute --console " + console +
        " %OMEGA_REVIVED_EXTRA_ARGS% %OMEGA_REVIVED_GAME_ARGS%\r\n";

    private void SetRevivedRunnerEnvironment(ProcessStartInfo start, string game, string runner)
    {
        SyncFile();
        string slot = Path.GetDirectoryName(runner)!;
        string gameFolder = Path.GetDirectoryName(game)!;
        start.Environment["OMEGA_REVIVED_RUNNER"] = runner;
        // Discord presence: ReVIved writes one folder per session with client.log (who is in).
        start.Environment["OMEGA_PRESENCE_MODE"] = "revived";
        start.Environment["OMEGA_OFFLINE_SESSION"] = "0";
        start.Environment["OMEGA_SESSION_MULTIPLAYER"] = "1";
        start.Environment["OMEGA_PRESENCE_LOG_DIR"] = Path.Combine(RevivedMpData, "appdata", "ReVIved", "sessions");
        start.Environment["LARP_GAME_DIR"] = gameFolder;
        start.Environment["LARP_LOG"] = "info";
        start.Environment["LARP_SHADER_REPLACE"] = Path.Combine(slot, "shader-replace");
        start.Environment["LARP_DLSS_PATH"] = Path.Combine(slot, "dlss");
        string streamline = settings.StreamlineFolder is { Length: > 0 } custom
            ? custom : Path.Combine(slot, "streamline");
        if (!PreviewStreamlinePresent(streamline))
            throw new InvalidOperationException("Choose a Streamline folder containing sl.interposer.dll and sl.common.dll, or clear the override to use the bundled SDK.");
        start.Environment["LARP_STREAMLINE_DIR"] = streamline;
        start.Environment["LARP_FSR_PATH"] = Path.Combine(slot, "fsr");
        start.Environment["LARP_XESS_PATH"] = Path.Combine(slot, "xess");
        // ReVIvedMP launches Omega Runner NG as a child process. Pass the runner's actual
        // binding-file setting so the multiplayer session gets the active profile's controls.
        start.Environment["LARP_MNK_BINDINGS"] = BindingsFile();
        start.Environment["DARNER_MNK_BINDINGS"] = BindingsFile();
        start.Environment["LARP_RT"] = PreviewRt;
        start.Environment["LARP_MODS_DIR"] = Path.Combine(RevivedMpProgram, "mods");
        if (settings.CustomModsOn) start.Environment["OMEGA_CUSTOM_MODS_DIR"] = CustomModsFolder;
        else start.Environment.Remove("OMEGA_CUSTOM_MODS_DIR");
        start.Environment["VICTORY_ACH_DIR"] = Path.Combine(PlayerProfiles.Root, "meritline");
        start.Environment["OMEGA_PREVIEW_VI_MP"] = "0";
        start.Environment["OMEGA_PREVIEW_KEROSENE_MP"] = "0";
        start.Environment["OMEGA_REVIVED_MP"] = "0";
        start.Environment["OMEGA_PREVIEW_TRAINER"] = "0";
        start.Environment["OMEGA_COOP_PADS"] = "0";
        start.Environment["OMEGA_START_MENU"] = "0";
        start.Environment["OMEGA_PLAYTIME"] = "1";
        start.Environment["LARP_LAZY_PIPELINES"] = "0";
        start.Environment["LARP_DATA_DIR"] = Path.Combine(RevivedMpData, "saves");
        start.Environment["LARP_CACHE_DIR"] = PreviewCacheDirectory();
        start.Environment["OMEGA_GRAPHICS_FILE"] = PreviewGraphics;
        start.Environment["OMEGA_RUNNER_VERSION"] = BuiltVersion ?? "";
        if (PreviewDefaultsPath(game, settings.SeriesX) is { } defaults)
            start.Environment["OMEGA_GRAPHICS_DEFAULTS"] = defaults;
        else
            start.Environment.Remove("OMEGA_GRAPHICS_DEFAULTS");
        start.Environment["OMEGA_PHOTOS_DIR"] = fileValues.GetValueOrDefault("OMEGA_PHOTOS_DIR", "");
        start.Environment["OMEGA_PICTURES_DIR"] = Environment.GetFolderPath(Environment.SpecialFolder.MyPictures);
        start.Environment["LARP_PERF_OVERLAY"] = settings.Diagnostics ? "1" :
            fileValues.GetValueOrDefault("OMEGA_FPS_LINE", "1") == "0" ? "0" : "simple";
        start.Environment["OMEGA_WINDOW_STATS"] = settings.WindowTitleStats ? "1" : "0";
        start.Environment["OMEGA_FG_FPS_CAP"] = fileValues.GetValueOrDefault("OMEGA_FG_FPS_CAP", "");
        start.Environment["OMEGA_SKIP_BINK"] = fileValues.GetValueOrDefault("OMEGA_SKIP_BINK", "");
        start.Environment["OMEGA_PANEL_SEE"] = fileValues.GetValueOrDefault("OMEGA_PANEL_SEE", "");
        start.Environment["OMEGA_HUD_SIDE"] = fileValues.GetValueOrDefault("OMEGA_HUD_SIDE", "left");
        foreach (string group in new[] { "FPS", "GAME", "PICTURE", "GPU", "MEMORY", "CPU", "SPECS", "GRAPHS" })
            start.Environment["OMEGA_PANEL_" + group] = fileValues.GetValueOrDefault("OMEGA_PANEL_" + group) == "0" ? "0" : "1";
        if (fileValues.GetValueOrDefault("OMEGA_PROMPTS") is ("keys" or "playstation" or "xbox" or "auto") and var prompt)
            start.Environment["LARP_PROMPTS"] = prompt;
        if (fileValues.GetValueOrDefault("OMEGA_DS_TRIGGERS") == "0") start.Environment["LARP_DS_TRIGGERS"] = "0";
        if (fileValues.GetValueOrDefault("OMEGA_DS_LIGHTBAR") is { Length: > 0 } color) start.Environment["LARP_DS_LIGHTBAR"] = color;
        if (fileValues.GetValueOrDefault("OMEGA_MOUSE_KEYBOARD") == "0") start.Environment["LARP_MNK"] = "0";
        if (fileValues.GetValueOrDefault("OMEGA_VRAM_BUDGET_MB", "") is "4096" or "6144" or "8192" or "10240" or "12288")
            start.Environment["OMEGA_VRAM_BUDGET_MB"] = fileValues["OMEGA_VRAM_BUDGET_MB"];
        else start.Environment.Remove("OMEGA_VRAM_BUDGET_MB");
        var catalog = PreviewCatalog(runner, PreviewDefaultsPath(game, settings.SeriesX));
        string? preset = fileValues.GetValueOrDefault("OMEGA_DLSS_PRESET", "");
        if (preset == "auto")
        {
            var mode = catalog.SingleOrDefault(row => row.Key == "upscaler_mode");
            preset = (mode is { Value.Length: > 0 } ? mode.Value : mode?.DefaultValue) switch
            {
                "performance" => "m",
                "ultra performance" => "l",
                _ => "k",
            };
        }
        start.Environment.Remove("LARP_DLSS_PRESET");
        if (preset is "j" or "k" or "l" or "m") start.Environment["LARP_DLSS_PRESET"] = preset;
        start.Environment.Remove("LARP_XESS_FG");
        string? frames = catalog.SingleOrDefault(row => row.Key == "frame_generation")?.Value;
        if (catalog.SingleOrDefault(row => row.Key == "frame_generator")?.Value == "xess" && frames is "2x" or "3x" or "4x")
            start.Environment["LARP_XESS_FG"] = frames[..1];
        var output = catalog.SingleOrDefault(row => row.AtLaunch);
        start.Environment.Remove("LARP_RESOLUTION");
        if (output is { Value.Length: > 0 }) start.Environment["LARP_RESOLUTION"] = output.Value;
        ApplyAdvancedEnvironment(start);
        Directory.CreateDirectory(start.Environment["LARP_CACHE_DIR"]!);
        Directory.CreateDirectory(start.Environment["LARP_DATA_DIR"]!);
    }

    [System.Runtime.InteropServices.DllImport("kernel32.dll", CharSet = System.Runtime.InteropServices.CharSet.Unicode, SetLastError = true)]
    private static extern bool CreateHardLink(string fileName, string existingFileName, IntPtr securityAttributes);

    private static bool RevivedLauncherRunning()
    {
        bool running = false;
        foreach (var process in Process.GetProcessesByName("ReVIved-Launcher"))
        {
            using (process) running = true;
        }
        return running;
    }
}
