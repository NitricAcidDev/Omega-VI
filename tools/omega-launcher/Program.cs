using System.Diagnostics;
using System.Globalization;
using System.Text.Json;

namespace OmegaLauncher;

internal static class Program
{
    /// The launcher's page is drawn by Windows' WebView2 runtime (Web/). The simple
    /// window (below) opens instead when WebView2 is missing or does not start.
    [STAThread]
    private static void Main(string[] args)
    {
        if (args is ["--migrate-runner-ng"])
        {
            if (NextGenStorage.Migrate() is { } error)
            {
                Console.Error.WriteLine(error);
                Environment.ExitCode = 1;
            }
            return;
        }
        if (args.Length >= 4 && args[0] == "--limited-preview")
        {
            Environment.ExitCode = Web.Backend.RunLimitedPreview(args);
            return;
        }
        // One taskbar button for the launcher and its update window (a copy of this exe elsewhere).
        if (!args.Contains("--update", StringComparer.OrdinalIgnoreCase))
            Environment.SetEnvironmentVariable("OMEGA_LAUNCHER_PREVIEW",
                Launcher.UsesCurrentRunner(Path.GetFileName(Environment.ProcessPath)) ? "1" : null);
        Taskbar.ClaimAppId();
        ApplicationConfiguration.Initialize();
        // The update window, run from a copy of this launcher (Web/UpdateWindow.cs).
        if (args.Contains("--update", StringComparer.OrdinalIgnoreCase))
        {
            Application.Run(new Web.UpdateWindow(args));
            return;
        }
        // Copies earlier updates left in %TEMP%.
        Web.UpdateWindow.CleanOldCopies();
        // Omega's files are in %LOCALAPPDATA%\Omega: the first start brings them over from the
        // folders they were in (victory, darner, Omega Launcher), before anything reads them.
        if (StorageMove.Run() is { } moveProblem)
        {
            MessageBox.Show(moveProblem, "Omega VI Launcher", MessageBoxButtons.OK, MessageBoxIcon.Information);
            return;
        }
        // A storage location chosen in Settings → Folders: the files move before anything opens them.
        if (!StorageLocation.RunPending(args))
            return;
        if (Launcher.PreviewMode && NextGenStorage.Migrate() is { } nextGenError)
        {
            MessageBox.Show(nextGenError, "Omega VI Launcher", MessageBoxButtons.OK, MessageBoxIcon.Information);
            return;
        }
        // The mods' own folders (kerosene, custom-mods, mods-off ...) move into Omega\mod-data;
        // an old install keeps working from the old place until this has worked.
        if (Environment.GetEnvironmentVariable("OMEGA_LAUNCHER_STATE") is not { Length: > 0 } && !Launcher.RunnerIsRunning())
            ModFolders.Migrate();
        // The runner's home is Omega\darner (its upstream name for it), for every runner this
        // launcher starts (play.ps1 sets it too).
        if (Environment.GetEnvironmentVariable("DARNER_HOME") is not { Length: > 0 })
            Environment.SetEnvironmentVariable("DARNER_HOME", OmegaPaths.RunnerHome);
        // The shortcuts that start this launcher (target\omega-launcher in the checkout) carry the same ID.
        if (Launcher.PreviewMode && Environment.ProcessPath is { } exe && Directory.GetParent(exe)?.Parent?.Parent?.FullName is { } checkout)
        {
            string current = Environment.CurrentDirectory;
            Task.Run(() => Taskbar.TagShortcuts(exe, [checkout, Directory.GetParent(checkout)?.FullName, current]));
        }
        if (Web.WebLauncher.RuntimeVersion() is not null)
        {
            var web = new Web.WebLauncher(args);
            Application.Run(web);
            if (!web.FellBack)
                return;
        }
        Application.Run(new Launcher());
    }
}

internal sealed partial class Launcher : Form
{
    internal const string PrimaryExeName = "Omega Launcher.exe";
    internal const string LegacyExeName = "Omega Legacy Launcher.exe";
    internal const string PreviousPreviewExeName = LegacyNames.OldExeName;
    internal static bool UsesCurrentRunner(string? exe) =>
        !string.Equals(exe, LegacyExeName, StringComparison.OrdinalIgnoreCase);
    internal static bool PreviewMode => Environment.GetEnvironmentVariable("OMEGA_LAUNCHER_PREVIEW") == "1";
    internal const string GameExe = "game_scarlett_master.exe";
    // OMEGA_LAUNCHER_STATE moves the launcher's own files (settings, logs) elsewhere, for tests.
    internal static string StateDir => Environment.GetEnvironmentVariable("OMEGA_LAUNCHER_STATE") is { Length: > 0 } state
        ? state : PreviewMode ? Path.Combine(PlayerProfiles.Root, "launcher-ng") : OmegaPaths.Launcher;
    internal static string StateFile => Path.Combine(StateDir, "settings.json");

    /// Omega's runner (Build-Omega.ps1 builds and installs it with scripts\Build-OmegaRunner.ps1),
    /// with its build marker (two lines: upstream commit, build name) beside it.
    private static readonly string NewRunnerDir = Path.Combine(OmegaPaths.Root, "runner");
    /// The game is always omega.exe (NitricAcidDev, 6 December 2026): an older install's darner.exe
    /// (darner-runner\omega-v1) is never run; without omega.exe the launcher offers the build.
    internal static string RunnerDir => NewRunnerDir;
    internal static string RunnerExe => Path.Combine(NewRunnerDir, "omega.exe");
    internal static string RunnerMark => Path.Combine(NewRunnerDir, "omega-runner-v1");
    internal static bool RunnerInstalled => File.Exists(RunnerExe) && File.Exists(RunnerMark);
    /// Process names a game may still run under: omega.exe, and darner.exe of an older copy (only looked for, never started).
    internal static readonly string[] RunnerProcessNames = ["omega", "darner", LegacyNames.OldProcessName, "larp", "sixmoon"];

    /// Where the DLSS files are: the folder chosen, OMEGA_STREAMLINE_DIR, the runner's own
    /// download (`omega.exe get-dlss`, nvidia-sdk in the runner's home), or an older download.
    internal static string StreamlineDir(string? chosen)
    {
        if (chosen?.Trim() is { Length: > 0 } folder) return folder;
        foreach (string name in new[] { "OMEGA_STREAMLINE_DIR", "VICTORY_STREAMLINE_DIR" })
            if (Environment.GetEnvironmentVariable(name) is { Length: > 0 } named) return named;
        string runner = Path.Combine(OmegaPaths.RunnerHome, "nvidia-sdk", "Streamline", "bin", "x64");
        string older = Path.Combine(OmegaPaths.Root, "nvidia-sdk", "Streamline", "bin", "x64");
        return File.Exists(Path.Combine(runner, "sl.interposer.dll")) || !File.Exists(Path.Combine(older, "sl.interposer.dll")) ? runner : older;
    }

    internal static readonly string?[] FrameLimits = [null, "15", "30", "40", "45", "50", "60", "120", "unlimited"];
    internal static readonly string[] CpuLimits = ["", "50", "60", "70", "75", "80", "85", "90", "95"];
    internal static readonly string[] RamLimits = ["", "12", "16", "20", "24", "28", "32", "40", "48", "56", "64"];
    internal static readonly string[] DlssModes = ["off", "dlaa", "quality", "balanced", "performance"];
    internal static readonly int[] FrameMultipliers = [0, 2, 3, 4, 5, 6];

    /// The settings file lines the launcher writes itself.
    internal const string WaterLightKey = "OMEGA_WATER_LIGHT";
    internal const string DefaultWaterLight = "1";

    private const string WebViewUrl = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";

    /// The simple window: the launcher's page needs WebView2, so this says so and offers it.
    public Launcher()
    {
        Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        Text = "Omega VI Launcher";
        StartPosition = FormStartPosition.CenterScreen;
        FormBorderStyle = FormBorderStyle.FixedDialog;
        MaximizeBox = false;
        BackColor = Color.FromArgb(22, 16, 30);
        ForeColor = Color.FromArgb(241, 234, 246);
        Font = new Font("Segoe UI", 10);
        ClientSize = new Size(560, 300);

        using var art = typeof(Launcher).Assembly.GetManifestResourceStream("omega.png")!;
        using var decoded = Image.FromStream(art);
        var logo = new PictureBox { Image = new Bitmap(decoded), SizeMode = PictureBoxSizeMode.Zoom, Bounds = new Rectangle(28, 28, 72, 72) };
        var title = new Label { Text = "Omega VI", Font = new Font("Segoe UI Semibold", 20), AutoSize = true, Location = new Point(116, 36) };
        var text = new Label
        {
            Text = "The launcher's page needs Microsoft Edge WebView2, which is missing or did not start. "
                + "Install it, then open the launcher again. Its log is web-startup.log in the launcher's folder.",
            Bounds = new Rectangle(28, 118, 504, 80), ForeColor = Color.FromArgb(191, 177, 202),
        };
        var install = Button("Install WebView2", new Point(28, 230), () => Open(WebViewUrl));
        var again = Button("Try again", new Point(212, 230), () =>
        {
            Process.Start(new ProcessStartInfo(Application.ExecutablePath) { UseShellExecute = false, WorkingDirectory = Environment.CurrentDirectory })?.Dispose();
            Close();
        });
        var logs = Button("Open logs", new Point(376, 230), () => { Directory.CreateDirectory(StateDir); Open(StateDir); });
        Controls.AddRange([logo, title, text, install, again, logs]);
        AcceptButton = install;
    }

    private static Button Button(string text, Point at, Action click)
    {
        var b = new Button
        {
            Text = text, Location = at, Size = new Size(text.Length > 12 ? 168 : 150, 38), FlatStyle = FlatStyle.Flat,
            BackColor = Color.FromArgb(35, 29, 51), ForeColor = Color.FromArgb(241, 234, 246), Cursor = Cursors.Hand,
        };
        b.FlatAppearance.BorderColor = Color.FromArgb(67, 44, 82);
        b.Click += (_, _) => click();
        return b;
    }

    private static void Open(string target)
    {
        try { Process.Start(new ProcessStartInfo(target) { UseShellExecute = true })?.Dispose(); }
        catch (Exception e) when (e is System.ComponentModel.Win32Exception or InvalidOperationException) { }
    }

    /// The NVIDIA RTX card with the most memory (nvidia-smi), for Recommended settings.
    internal static async Task<(string Name, int MemoryMb)?> ReadGraphicsCard()
    {
        var start = new ProcessStartInfo(Path.Combine(Environment.SystemDirectory, "nvidia-smi.exe"))
        {
            UseShellExecute = false, CreateNoWindow = true, RedirectStandardOutput = true
        };
        start.ArgumentList.Add("--query-gpu=name,memory.total");
        start.ArgumentList.Add("--format=csv,noheader,nounits");
        try
        {
            using var process = Process.Start(start);
            if (process is null)
                return null;
            using var timeout = new CancellationTokenSource(TimeSpan.FromSeconds(3));
            string output = await process.StandardOutput.ReadToEndAsync(timeout.Token);
            await process.WaitForExitAsync(timeout.Token);
            if (process.ExitCode != 0)
                return null;

            (string Name, int MemoryMb)? best = null;
            foreach (string line in output.Split('\n', StringSplitOptions.RemoveEmptyEntries))
            {
                int comma = line.LastIndexOf(',');
                if (comma <= 0 || !line[..comma].Contains("RTX", StringComparison.OrdinalIgnoreCase)
                    || !int.TryParse(line[(comma + 1)..].Trim(), NumberStyles.None, CultureInfo.InvariantCulture, out int mb))
                    continue;
                if (mb > (best?.MemoryMb ?? 0))
                    best = (line[..comma].Trim(), mb);
            }
            return best;
        }
        catch (Exception error) when (error is System.ComponentModel.Win32Exception or IOException or OperationCanceledException)
        {
            return null;
        }
    }

    /// Whether the runner (or an older install's) is running.
    internal static bool RunnerIsRunning()
    {
        foreach (var name in RunnerProcessNames)
        {
            var active = Process.GetProcessesByName(name);
            foreach (var process in active)
                process.Dispose();
            if (active.Length != 0)
                return true;
        }
        return false;
    }

    /// Processes of games or services with kernel anti-cheat (Easy Anti-Cheat,
    /// BattlEye, Riot Vanguard, FACEIT, Ricochet...). The runner maps a game's
    /// executable, patches it and feeds it input, which such anti-cheat can
    /// take for a cheat tool in another game: the owner was removed from
    /// Fortnite matches with "Easy Anti-Cheat error: Forbidden Tool" (30 Nov
    /// and 1 Dec 2026) while test runs were open.
    internal static readonly string[] AntiCheatProcesses =
    [
        "FortniteClient-Win64-Shipping_EAC_EOS", "FortniteClient-Win64-Shipping_EAC", "FortniteClient-Win64-Shipping",
        "EasyAntiCheat", "EasyAntiCheat_EOS", "BEService", "BEService_x64", "vgc", "VALORANT-Win64-Shipping",
        "FACEIT", "faceitservice", "r5apex", "r5apex_dx12", "cod", "RainbowSix", "RainbowSix_BE",
    ];

    internal static readonly bool IsDeveloper = DeveloperLauncher.RunsFrom(FindCheckout());

    internal static string? FindCheckout()
    {
        for (var dir = new DirectoryInfo(AppContext.BaseDirectory); dir is not null; dir = dir.Parent)
            if (File.Exists(Path.Combine(dir.FullName, "scripts", "play.ps1")))
                return dir.FullName;
        return null;
    }

    internal static Settings ReadSettings()
    {
        Settings defaults = new();
        try
        {
            return File.Exists(StateFile)
                ? JsonSerializer.Deserialize<Settings>(File.ReadAllText(StateFile)) ?? defaults
                : PreviewMode && PlayerProfiles.Active != 0
                    ? DefaultPlayerSettings(defaults)
                    : PreviewMode && File.Exists(Path.Combine(OmegaPaths.Launcher, "settings.json"))
                        ? ImportPreviewSettings(Path.Combine(OmegaPaths.Launcher, "settings.json"))
                        : defaults;
        }
        catch (IOException) { return defaults; }
        catch (UnauthorizedAccessException) { return defaults; }
        catch (JsonException) { return defaults; }
    }

    private static Settings DefaultPlayerSettings(Settings defaults)
    {
        string first = Path.Combine(PlayerProfiles.FirstLauncherState, "settings.json");
        if (!File.Exists(first)) return defaults;
        var original = JsonSerializer.Deserialize<Settings>(File.ReadAllText(first));
        return defaults with { Folder = original?.Folder ?? defaults.Folder };
    }

    private static Settings ImportPreviewSettings(string path)
    {
        var regular = JsonSerializer.Deserialize<Settings>(File.ReadAllText(path)) ?? new();
        return new Settings(Folder: regular.Folder, SeriesX: regular.SeriesX,
            Diagnostics: regular.Diagnostics, WindowTitleStats: regular.WindowTitleStats);
    }

    internal static void AddResourceLimits(ICollection<string> arguments, Settings selection)
    {
        if (selection.CpuLimit is { Length: > 0 } cpu && CpuLimits.Contains(cpu))
        {
            arguments.Add("-CpuLimitPercent");
            arguments.Add(cpu);
        }
        if (selection.RamLimit is { Length: > 0 } ram && RamLimits.Contains(ram))
        {
            arguments.Add("-RamLimitGiB");
            arguments.Add(ram);
        }
    }

    /// The launcher's own settings (settings.json). Fields of older launchers (the runner
    /// choice and the old runner's switches) are read and dropped.
    internal sealed record Settings(string? Folder = null, bool SeriesX = false, bool RayTracing = false,
        bool OriginalGraphics = false, bool Diagnostics = false,
        string? FrameLimit = null, bool AudioTrace = false, string? Dlss = null,
        int FrameGeneration = 0, bool Trainer = false, bool ShowPowerShell = false, string? CacheFolder = null,
        string? StreamlineFolder = null, bool WindowTitleStats = false, string CpuLimit = "", string RamLimit = "",
        // The Mods page's switches (Web/Backend.ModSwitches.cs): an installed mod loads only when on.
        bool KeroseneOn = false, bool KeroseneMultiOn = false, bool MeritlineOn = false, bool CoopOn = false,
        bool ViMpOn = false, bool RevivedMpOn = false,
        // The Kerosene Trailer Editor PR Test card's switch: off by default (experimental).
        bool TrailerTestOn = false, bool SkipSixMKeysWarning = false, bool? KeroseneSandboxOn = true, bool CustomModsOn = false, bool ViseOn = false,
        // Extra arguments for the game, one per row of the Settings list.
        string[]? LaunchArgs = null);
}
