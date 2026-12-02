using System.Diagnostics;
using System.Globalization;
using System.Runtime.Intrinsics.X86;
using System.Text;
using Microsoft.Win32;

namespace OmegaLauncher;

/// The System page: a check of this PC and the Omega install (Windows, CPU,
/// memory, graphics card and driver, runtimes, build tools, game files and the
/// runners), each with a detail line and a fix where one can be done from here,
/// plus helpers to open the folders a bug report needs. The idea of a
/// prerequisites check with one-click fixes comes from the Leila launcher by
/// tshado (https://github.com/tshadofr/Leila); this is Omega's own code.
internal sealed partial class Launcher
{
    private static readonly Color Good = Accent;
    private static readonly Color Warn = Color.FromArgb(244, 196, 108);
    private static readonly Color Bad = Color.FromArgb(240, 113, 133);
    internal const string VcRedistUrl = "https://aka.ms/vs/17/release/vc_redist.x64.exe";

    private readonly TableLayoutPanel checkList = new();
    private readonly Label checkSummary = new();
    private readonly Label checkProgress = new();
    private readonly Button checkAgain = new();
    private readonly StatusDot homeDot = new();
    private readonly Label homeSummary = new();
    private readonly Label homeDetail = new();
    private List<Check> lastChecks = [];
    private bool checking;
    private string? fixing;

    internal enum Level { Ok, Warning, Required }

    /// One line of the check. `Fix` names the action of the button, when there is one.
    internal sealed record Check(string Name, Level Level, string Detail, string? Fix = null, string? FixLabel = null);

    /// What the checks need from the window, read on the UI thread first.
    internal sealed record CheckInputs(string? GameDirectory, string? Repo, string CacheFolder, string StreamlineFolder, bool Trainer);

    private Control SystemPanel()
    {
        var stack = PageStack();
        stack.Controls.Add(LabelFor("System check", 20, Ink, bold: true));
        var intro = LabelFor("Your PC and your Omega install, checked. Red means Omega cannot run until it is fixed; amber is worth a look.", 10, Muted);
        stack.Controls.Add(intro);
        WrapLabel(intro, stack);

        var bar = new FlowLayoutPanel { Dock = DockStyle.Top, AutoSize = true, WrapContents = false, Margin = new Padding(0, 10, 0, 0) };
        StyleButton(checkAgain, "Check again", true);
        checkAgain.Dock = DockStyle.None;
        checkAgain.AutoSize = true;
        checkAgain.Padding = new Padding(12, 0, 12, 0);
        checkAgain.Click += (_, _) => _ = RunChecksAsync();
        bar.Controls.Add(checkAgain);
        var copy = MakeButton("Copy system report", false);
        copy.Dock = DockStyle.None;
        copy.AutoSize = true;
        copy.Padding = new Padding(12, 0, 12, 0);
        copy.Margin = new Padding(8, 3, 0, 3);
        copy.Click += (_, _) => CopyReport();
        bar.Controls.Add(copy);
        stack.Controls.Add(bar);

        checkSummary.AutoSize = true;
        checkSummary.Font = new Font("Segoe UI", 11, FontStyle.Bold);
        checkSummary.Margin = new Padding(3, 10, 3, 0);
        stack.Controls.Add(checkSummary);
        checkProgress.AutoSize = true;
        checkProgress.ForeColor = Muted;
        checkProgress.Visible = false;
        checkProgress.TextChanged += (_, _) => checkProgress.Visible = checkProgress.Text.Length > 0;
        stack.Controls.Add(checkProgress);
        WrapLabel(checkProgress, stack);

        checkList.Dock = DockStyle.Top;
        checkList.AutoSize = true;
        checkList.ColumnCount = 3;
        checkList.BackColor = Panel;
        checkList.Margin = new Padding(0, 10, 0, 0);
        checkList.Padding = new Padding(12, 8, 12, 8);
        checkList.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 34));
        checkList.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        checkList.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));
        RoundCorners(checkList, 16);
        stack.Controls.Add(checkList);

        var helpers = RendererCard(stack, "Helpers");
        var buttons = new FlowLayoutPanel { Dock = DockStyle.Top, AutoSize = true, WrapContents = true };
        string victory = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "victory");
        foreach (var (label, path) in new (string, Func<string?>)[]
        {
            ("Launcher logs", () => StateDir),
            ("Game logs", () => Path.Combine(victory, "logs")),
            ("Victory data", () => victory),
            ("Shader cache", () => cacheFolder.Text.Trim() is { Length: > 0 } cache ? cache : Path.Combine(victory, "cache")),
            ("Game folder", () => GamePath() is { } exe ? Path.GetDirectoryName(exe) : null),
            ("Omega checkout", () => repo),
        })
        {
            var open = MakeButton(label, false);
            open.Dock = DockStyle.None;
            open.AutoSize = true;
            open.Padding = new Padding(10, 0, 10, 0);
            open.Margin = new Padding(0, 4, 8, 4);
            open.Click += (_, _) => OpenFolder(path(), label);
            buttons.Controls.Add(open);
        }
        helpers.Controls.Add(buttons, 0, helpers.RowCount++);
        helpers.SetColumnSpan(buttons, 2);
        void FitButtons(object? sender, EventArgs e)
        {
            int width = Math.Max(1, helpers.ClientSize.Width - helpers.Padding.Horizontal);
            int height = buttons.GetPreferredSize(new Size(width, 0)).Height;
            if (buttons.Height != height) buttons.Height = height;
        }
        helpers.SizeChanged += FitButtons;
        FitButtons(null, EventArgs.Empty);
        return new DarkPage(stack);
    }

    /// The Home card that sums up the check and opens the System page.
    private Control SystemCard()
    {
        var card = Card();
        card.ColumnStyles[0] = new ColumnStyle(SizeType.Absolute, 34);
        card.ColumnStyles[1] = new ColumnStyle(SizeType.Percent, 100);
        card.ColumnCount = 3;
        card.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));
        homeDot.Anchor = AnchorStyles.None;
        card.Controls.Add(homeDot, 0, 0);
        card.SetRowSpan(homeDot, 2);
        homeSummary.AutoSize = true;
        homeSummary.ForeColor = Ink;
        homeSummary.Font = new Font("Segoe UI", 12, FontStyle.Bold);
        homeSummary.Text = "Checking your PC…";
        card.Controls.Add(homeSummary, 1, 0);
        homeDetail.AutoSize = true;
        homeDetail.ForeColor = Muted;
        homeDetail.Font = new Font("Segoe UI", 9);
        homeDetail.Text = "Drivers, runtimes, graphics card and game files";
        card.Controls.Add(homeDetail, 1, 1);
        WrapLabel(homeDetail, card);
        var open = MakeButton("System check", false);
        open.Dock = DockStyle.None;
        open.AutoSize = true;
        open.Padding = new Padding(10, 0, 10, 0);
        open.Anchor = AnchorStyles.Right;
        open.Click += (_, _) => showPage?.Invoke(SystemPage);
        card.Controls.Add(open, 2, 0);
        card.SetRowSpan(open, 2);
        card.Cursor = Cursors.Hand;
        return card;
    }

    private async Task RunChecksAsync()
    {
        if (checking || IsDisposed)
            return;
        checking = true;
        checkAgain.Enabled = false;
        checkSummary.ForeColor = Muted;
        checkSummary.Text = "Checking this PC…";
        var inputs = new CheckInputs(GamePath() is { } exe ? Path.GetDirectoryName(exe) : null, repo,
            cacheFolder.Text.Trim(), streamlineFolder.Text.Trim(), trainer.Checked);
        List<Check> checks;
        try { checks = await Task.Run(() => CollectChecks(inputs)); }
        catch (Exception error) { checks = [new("System check", Level.Warning, "The check itself failed: " + error.Message)]; }
        checking = false;
        if (IsDisposed)
            return;
        lastChecks = checks;
        ShowChecks();
        checkAgain.Enabled = fixing is null;
    }

    private void ShowChecks()
    {
        checkList.SuspendLayout();
        while (checkList.Controls.Count > 0)
            checkList.Controls[0].Dispose();
        checkList.RowStyles.Clear();
        checkList.RowCount = 0;
        foreach (var check in lastChecks)
        {
            int row = checkList.RowCount++;
            checkList.RowStyles.Add(new RowStyle(SizeType.AutoSize));
            var dot = new StatusDot { Level = check.Level, Anchor = AnchorStyles.None, Margin = new Padding(0, 8, 6, 8) };
            checkList.Controls.Add(dot, 0, row);
            var text = new FlowLayoutPanel { FlowDirection = FlowDirection.TopDown, WrapContents = false, AutoSize = true,
                Dock = DockStyle.Fill, Margin = new Padding(0, 6, 0, 6) };
            text.Controls.Add(LabelFor(check.Name, 10, Ink, bold: true));
            var detail = LabelFor(check.Detail, 9, check.Level == Level.Ok ? Muted : check.Level == Level.Warning ? Warn : Bad);
            detail.MaximumSize = new Size(Math.Max(200, checkList.ClientSize.Width - 230), 0);
            text.Controls.Add(detail);
            checkList.Controls.Add(text, 1, row);
            if (check.Fix is { } fix)
            {
                var button = MakeButton(fixing == fix ? "Working…" : check.FixLabel ?? "Fix", false);
                button.Dock = DockStyle.None;
                button.AutoSize = true;
                button.Padding = new Padding(10, 0, 10, 0);
                button.Anchor = AnchorStyles.Right;
                button.Enabled = fixing is null;
                button.Click += (_, _) => _ = FixAsync(fix);
                checkList.Controls.Add(button, 2, row);
            }
        }
        checkList.ResumeLayout();
        checkList.SizeChanged -= FitCheckDetails;
        checkList.SizeChanged += FitCheckDetails;

        int required = lastChecks.Count(c => c.Level == Level.Required);
        int warnings = lastChecks.Count(c => c.Level == Level.Warning);
        Level worst = required > 0 ? Level.Required : warnings > 0 ? Level.Warning : Level.Ok;
        string summary = required > 0 ? $"{required} problem{(required == 1 ? "" : "s")} to fix before you play"
            : warnings > 0 ? $"Ready, with {warnings} thing{(warnings == 1 ? "" : "s")} worth a look"
            : "Everything checks out";
        checkSummary.Text = summary;
        checkSummary.ForeColor = worst == Level.Ok ? Good : worst == Level.Warning ? Warn : Bad;
        homeSummary.Text = summary;
        homeDot.Level = worst;
        homeDetail.Text = worst == Level.Ok
            ? $"{lastChecks.Count} checks passed: drivers, runtimes, graphics card and game files."
            : string.Join(" · ", lastChecks.Where(c => c.Level != Level.Ok).Select(c => c.Name).Take(4));
        systemBadge = required > 0 ? required : 0;
        rail?.Invalidate(true);
    }

    private void FitCheckDetails(object? sender, EventArgs e)
    {
        int width = Math.Max(200, checkList.ClientSize.Width - 230);
        foreach (Control text in checkList.Controls)
            if (text is FlowLayoutPanel flow && flow.Controls.Count > 1)
                flow.Controls[1].MaximumSize = new Size(width, 0);
    }

    // ---- The checks (on a worker thread: no window controls here) ----

    internal static List<Check> CollectChecks(CheckInputs inputs)
    {
        var checks = new List<Check>();
        string victory = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "victory");

        // Windows
        int build = Environment.OSVersion.Version.Build;
        string windows = $"{(build >= 22000 ? "Windows 11" : "Windows 10")} {RegistryText(@"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "DisplayVersion")} (build {build})".Replace("  ", " ");
        checks.Add(new("Windows 10 2004 or newer, 64-bit", build >= 19041 && Environment.Is64BitOperatingSystem ? Level.Ok : Level.Required, windows));

        // CPU
        string cpu = RegistryText(@"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString")?.Trim() ?? "Unknown processor";
        checks.Add(new("Processor with AVX2", Avx2.IsSupported ? Level.Ok : Level.Required,
            $"{cpu} · {Environment.ProcessorCount} threads" + (Avx2.IsSupported ? "" : " · no AVX2, which the runner needs")));

        // Memory
        long ramMb = GC.GetGCMemoryInfo().TotalAvailableMemoryBytes / (1024 * 1024);
        checks.Add(new("16 GB of RAM", ramMb >= 15000 ? Level.Ok : Level.Warning,
            $"{(ramMb + 512) / 1024} GB" + (ramMb >= 15000 ? "" : " · less than 16 GB: expect stutter and low-memory mode helps")));
        var (pageOk, pageDetail) = PageFile();
        checks.Add(new("Page file", pageOk ? Level.Ok : Level.Warning, pageDetail, pageOk ? null : "pagefile", "Open settings"));

        // Graphics card and driver
        var gpu = BestAdapter();
        if (gpu is null)
            checks.Add(new("Direct3D 12 graphics card", Level.Required, "No graphics card found", "driver", "Get driver"));
        else
        {
            var g = gpu.Value;
            double gib = g.MemoryMb / 1024.0;
            checks.Add(new("Direct3D 12 graphics card", g.MemoryMb >= 6000 ? Level.Ok : g.MemoryMb >= 3500 ? Level.Warning : Level.Required,
                $"{g.Name} · {gib:0.#} GB" + (g.MemoryMb >= 6000 ? "" : " · under 6 GB of graphics memory")));
            string version = g.Vendor == "NVIDIA" && NvidiaDriverVersion(g.DriverVersion) is { } nv ? nv : g.DriverVersion;
            var age = g.DriverDate is { } date ? DateTime.Now - date : (TimeSpan?)null;
            bool old = age is { TotalDays: > 240 };
            checks.Add(new("Graphics driver", old ? Level.Warning : Level.Ok,
                $"{g.Vendor} {version}" + (g.DriverDate is { } d ? $" from {d:d MMM yyyy}" : "") + (old ? " · over eight months old, update it" : ""),
                old ? "driver" : null, "Get driver"));
        }

        // Runtimes and tools
        string? vc = VcRuntime();
        checks.Add(new("Microsoft Visual C++ runtime (x64)", vc is not null ? Level.Ok : Level.Required,
            vc is not null ? $"Version {vc}" : "Not installed. Victory needs it to start.", vc is null ? "vcredist" : null, "Install"));
        string? sdk = DotnetSdk();
        checks.Add(new(".NET 10 SDK", sdk is not null ? Level.Ok : Level.Warning,
            sdk is not null ? $"Version {sdk} · builds the launcher on update" : "Not found. Updates cannot rebuild the launcher without it.",
            sdk is null ? "dotnet" : null, "Get .NET"));
        string? cargo = FindCargo(inputs.Repo);
        checks.Add(new("Rust toolchain (cargo)", cargo is not null ? Level.Ok : Level.Warning,
            cargo ?? "Not found. Updates cannot rebuild Victory without it.", cargo is null ? "rust" : null, "Get Rust"));
        string? git = OnPath("git.exe");
        checks.Add(new("Git", git is not null ? Level.Ok : Level.Warning,
            git ?? "Not found. Updates and Verify files need it.", git is null ? "git" : null, "Get Git"));

        // Game and runners
        checks.Add(inputs.GameDirectory is { } game
            ? new("Game files", Level.Ok, game)
            : new("Game files", Level.Required, $"Choose your own Xbox game folder with {GameExe} on Home.", "game", "Choose folder"));
        string? runner = inputs.Repo is null ? null : new[] { "release", "diag" }
            .Select(p => Path.Combine(inputs.Repo, "target", p, "victory.exe")).FirstOrDefault(File.Exists);
        bool nvidiaRunner = NvidiaInstalled;
        checks.Add(new("Omega VI runner", runner is not null || nvidiaRunner ? Level.Ok : Level.Required,
            runner ?? (nvidiaRunner ? "Only the NVIDIA runner is built" : inputs.Repo is null
                ? "The launcher is not inside an Omega VI checkout" : "Not built. Run Build-Victory.ps1 or Verify files, Repair."),
            runner is null && !nvidiaRunner && inputs.Repo is not null ? "repair" : null, "Repair"));
        bool nvidiaCard = gpu?.Vendor == "NVIDIA";
        if (nvidiaCard || nvidiaRunner)
        {
            checks.Add(new("NVIDIA runner", nvidiaRunner ? Level.Ok : Level.Warning,
                nvidiaRunner ? NvidiaRunnerDir : "Not installed. Run scripts\\Build-OmegaNvidia.ps1 for DLSS and the F1 menu."));
            if (nvidiaRunner)
            {
                string slDir = inputs.StreamlineFolder.Length > 0 ? inputs.StreamlineFolder
                    : Environment.GetEnvironmentVariable("VICTORY_STREAMLINE_DIR") ?? Path.Combine(victory, "nvidia-sdk", "Streamline", "bin", "x64");
                bool sl = File.Exists(Path.Combine(slDir, "sl.interposer.dll"));
                checks.Add(new("NVIDIA DLSS files (Streamline)", sl ? Level.Ok : Level.Warning,
                    sl ? slDir : "Not downloaded. DLSS and Frame Generation stay off without them.", sl ? null : "dlss", "Download"));
            }
        }
        if (inputs.GameDirectory is { } dir && (nvidiaRunner || inputs.Trainer))
        {
            bool hook = File.Exists(Path.Combine(dir, "shvi", "shvi_core.dll")) && File.Exists(Path.Combine(dir, "shvi", "plugins", "trainer.asi"));
            checks.Add(new("ScriptHook VI trainer (optional)", hook || !inputs.Trainer ? Level.Ok : Level.Warning,
                hook ? "Installed · F4 in offline story mode" : "Not installed", hook ? null : "trainer", "Install"));
        }

        // Space for the shader cache
        string cacheRoot = inputs.CacheFolder.Length > 0 ? inputs.CacheFolder : victory;
        long? free = FreeGb(cacheRoot);
        checks.Add(new("20 GB free for shaders and data", free is null or >= 20 ? Level.Ok : Level.Warning,
            free is { } gb ? $"{gb} GB free on {Path.GetPathRoot(Path.GetFullPath(cacheRoot))}" : "Unknown"));

        // Anti-cheat
        string[] running = AntiCheatProcesses.Where(name => { var p = Process.GetProcessesByName(name); foreach (var x in p) x.Dispose(); return p.Length > 0; }).ToArray();
        checks.Add(new("No anti-cheat game running", running.Length == 0 ? Level.Ok : Level.Warning,
            running.Length == 0 ? "None found" : $"{string.Join(", ", running)} is running. Close it before you play."));
        return checks;
    }

    private static string? RegistryText(string key, string name)
    {
        try { return Registry.LocalMachine.OpenSubKey(key)?.GetValue(name)?.ToString(); }
        catch (Exception e) when (e is System.Security.SecurityException or UnauthorizedAccessException or IOException) { return null; }
    }

    private static string? VcRuntime()
    {
        foreach (var path in new[] { @"SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\X64", @"SOFTWARE\WOW6432Node\Microsoft\VisualStudio\14.0\VC\Runtimes\X64" })
        {
            try
            {
                using var key = Registry.LocalMachine.OpenSubKey(path);
                if (key?.GetValue("Installed") is int installed && installed == 1)
                    return key.GetValue("Version")?.ToString()?.TrimStart('v') ?? "installed";
            }
            catch (Exception e) when (e is System.Security.SecurityException or UnauthorizedAccessException or IOException) { }
        }
        return File.Exists(Path.Combine(Environment.SystemDirectory, "vcruntime140_1.dll")) ? "found in System32" : null;
    }

    private static (bool Ok, string Detail) PageFile()
    {
        try
        {
            using var key = Registry.LocalMachine.OpenSubKey(@"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management");
            if (key?.GetValue("PagingFiles") is not string[] files)
                return (true, "Could not read the page file setting");
            var entries = files.Where(f => !string.IsNullOrWhiteSpace(f)).ToArray();
            if (entries.Length == 0)
                return (false, "No page file. Set one of 16 GB or more.");
            long maxMb = 0;
            foreach (var entry in entries)
            {
                var parts = entry.Split(' ', StringSplitOptions.RemoveEmptyEntries);
                if (parts.Length < 3 || !long.TryParse(parts[2], out long max) || max == 0)
                    return (true, "Managed by Windows");
                maxMb += max;
            }
            return maxMb >= 16384 ? (true, $"Up to {maxMb / 1024} GB") : (false, $"Up to {maxMb / 1024} GB. 16 GB or more is recommended.");
        }
        catch (Exception e) when (e is System.Security.SecurityException or UnauthorizedAccessException or IOException)
        {
            return (true, "Could not read the page file setting");
        }
    }

    internal readonly record struct Adapter(string Name, string Vendor, long MemoryMb, string DriverVersion, DateTime? DriverDate);

    /// The display adapter with the most memory, from the driver's own registry entries.
    internal static Adapter? BestAdapter()
    {
        Adapter? best = null;
        try
        {
            using var classKey = Registry.LocalMachine.OpenSubKey(@"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}");
            if (classKey is null) return null;
            foreach (var sub in classKey.GetSubKeyNames().Where(n => n.Length == 4 && n.All(char.IsDigit)))
            {
                try
                {
                    using var key = classKey.OpenSubKey(sub);
                    if (key?.GetValue("DriverDesc") is not string name) continue;
                    long bytes = key.GetValue("HardwareInformation.qwMemorySize") switch
                    {
                        long q => q,
                        byte[] b when b.Length >= 8 => BitConverter.ToInt64(b, 0),
                        byte[] b when b.Length >= 4 => BitConverter.ToUInt32(b, 0),
                        int i => (uint)i,
                        _ => 0,
                    };
                    if (bytes == 0 && key.GetValue("HardwareInformation.MemorySize") is int small) bytes = (uint)small;
                    if (bytes == 0 && key.GetValue("HardwareInformation.MemorySize") is byte[] raw && raw.Length >= 4) bytes = BitConverter.ToUInt32(raw, 0);
                    string provider = (key.GetValue("ProviderName") as string ?? "") + " " + name;
                    string vendor = provider.Contains("NVIDIA", StringComparison.OrdinalIgnoreCase) ? "NVIDIA"
                        : provider.Contains("AMD", StringComparison.OrdinalIgnoreCase) || provider.Contains("Advanced Micro", StringComparison.OrdinalIgnoreCase) || provider.Contains("Radeon", StringComparison.OrdinalIgnoreCase) ? "AMD"
                        : provider.Contains("Intel", StringComparison.OrdinalIgnoreCase) ? "Intel" : (key.GetValue("ProviderName") as string ?? "Unknown");
                    if (name.Contains("Microsoft Basic", StringComparison.OrdinalIgnoreCase) || name.Contains("Remote", StringComparison.OrdinalIgnoreCase)) continue;
                    DateTime? date = DateTime.TryParseExact(key.GetValue("DriverDate") as string, ["M-d-yyyy", "MM-dd-yyyy"],
                        CultureInfo.InvariantCulture, DateTimeStyles.None, out var parsed) ? parsed : null;
                    var adapter = new Adapter(name, vendor, bytes / (1024 * 1024), key.GetValue("DriverVersion") as string ?? "unknown", date);
                    if (best is null || adapter.MemoryMb > best.Value.MemoryMb) best = adapter;
                }
                catch (Exception e) when (e is System.Security.SecurityException or UnauthorizedAccessException or IOException) { }
            }
        }
        catch (Exception e) when (e is System.Security.SecurityException or UnauthorizedAccessException or IOException) { }
        return best;
    }

    /// Windows' driver version 32.0.15.6094 is NVIDIA's 560.94: the last five digits.
    private static string? NvidiaDriverVersion(string windowsVersion)
    {
        var digits = new string(windowsVersion.Where(char.IsDigit).ToArray());
        return digits.Length >= 5 ? $"{int.Parse(digits[^5..^2], CultureInfo.InvariantCulture)}.{digits[^2..]}" : null;
    }

    private static string? RunText(string file, params string[] args)
    {
        var start = new ProcessStartInfo(file) { UseShellExecute = false, CreateNoWindow = true, RedirectStandardOutput = true, RedirectStandardError = true };
        foreach (var arg in args) start.ArgumentList.Add(arg);
        try
        {
            using var process = Process.Start(start);
            if (process is null) return null;
            var output = process.StandardOutput.ReadToEndAsync();
            _ = process.StandardError.ReadToEndAsync();
            if (!process.WaitForExit(8000)) { process.Kill(true); return null; }
            return process.ExitCode == 0 ? output.Result : null;
        }
        catch (Exception e) when (e is System.ComponentModel.Win32Exception or InvalidOperationException or IOException) { return null; }
    }

    private static string? DotnetSdk()
    {
        string? list = RunText("dotnet", "--list-sdks");
        return list?.Split('\n').Select(l => l.Trim().Split(' ')[0]).Where(v => v.StartsWith("10.", StringComparison.Ordinal)).LastOrDefault();
    }

    private static string? OnPath(string exe) =>
        (Environment.GetEnvironmentVariable("PATH") ?? "").Split(';', StringSplitOptions.RemoveEmptyEntries)
            .Select(dir => { try { return Path.Combine(dir.Trim('"'), exe); } catch (ArgumentException) { return ""; } })
            .FirstOrDefault(File.Exists);

    /// cargo on PATH, in rustup's folder, or in a victory-tools folder beside the
    /// checkout (the same places the update looks).
    private static string? FindCargo(string? repo)
    {
        if (OnPath("cargo.exe") is { } path) return path;
        string rustup = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), ".cargo", "bin", "cargo.exe");
        if (File.Exists(rustup)) return rustup;
        var places = new List<string>();
        if (Environment.GetEnvironmentVariable("VICTORY_TOOLS") is { Length: > 0 } tools) places.Add(tools);
        for (var dir = repo is null ? null : Directory.GetParent(repo); dir is not null; dir = dir.Parent)
            places.Add(Path.Combine(dir.FullName, "victory-tools"));
        return places.Select(p => Path.Combine(p, "cargo", "bin", "cargo.exe")).FirstOrDefault(File.Exists);
    }

    private static long? FreeGb(string path)
    {
        try
        {
            string? root = Path.GetPathRoot(Path.GetFullPath(path));
            return root is null ? null : new DriveInfo(root).AvailableFreeSpace / (1024L * 1024 * 1024);
        }
        catch (Exception e) when (e is IOException or ArgumentException or UnauthorizedAccessException) { return null; }
    }

    // ---- Fixes ----

    private async Task FixAsync(string fix)
    {
        if (fixing is not null) return;
        switch (fix)
        {
            case "game": showPage?.Invoke(HomePage); BrowseForGame(); return;
            case "repair": VerifyFiles(); return;
            case "trainer": showPage?.Invoke(ModsPage); await UpdateTrainerAsync(); await RunChecksAsync(); return;
            case "pagefile": Start("SystemPropertiesPerformance.exe"); return;
            case "dotnet": OpenUrl("https://dotnet.microsoft.com/download/dotnet/10.0"); return;
            case "rust": OpenUrl("https://rustup.rs"); return;
            case "git": OpenUrl("https://git-scm.com/download/win"); return;
            case "driver":
                OpenUrl(BestAdapter()?.Vendor switch
                {
                    "AMD" => "https://www.amd.com/en/support/download/drivers.html",
                    "Intel" => "https://www.intel.com/content/www/us/en/download-center/home.html",
                    _ => "https://www.nvidia.com/en-us/drivers/",
                });
                return;
        }

        fixing = fix;
        checkAgain.Enabled = false;
        ShowChecks();
        try
        {
            if (fix == "vcredist") await InstallVcRuntime();
            else if (fix == "dlss") await DownloadDlss();
            ShowToast("Done. Checking again…");
        }
        catch (Exception error) when (error is IOException or HttpRequestException or UnauthorizedAccessException
            or System.ComponentModel.Win32Exception or TaskCanceledException or InvalidOperationException)
        {
            checkProgress.Text = "That did not work: " + error.Message;
        }
        finally
        {
            fixing = null;
            if (!IsDisposed)
            {
                checkProgress.Text = checkProgress.Text.StartsWith("That did not work", StringComparison.Ordinal) ? checkProgress.Text : "";
                await RunChecksAsync();
            }
        }
    }

    private async Task InstallVcRuntime()
    {
        string file = Path.Combine(Path.GetTempPath(), "omega-vc_redist.x64.exe");
        using (var http = new HttpClient { Timeout = TimeSpan.FromMinutes(5) })
        using (var response = await http.GetAsync(VcRedistUrl, HttpCompletionOption.ResponseHeadersRead))
        {
            response.EnsureSuccessStatusCode();
            long total = response.Content.Headers.ContentLength ?? 0;
            await using var source = await response.Content.ReadAsStreamAsync();
            await using var target = File.Create(file);
            var buffer = new byte[81920];
            long got = 0;
            int read;
            while ((read = await source.ReadAsync(buffer)) > 0)
            {
                await target.WriteAsync(buffer.AsMemory(0, read));
                got += read;
                checkProgress.Text = total > 0 ? $"Downloading the Visual C++ runtime from Microsoft · {got * 100 / total}%"
                    : $"Downloading the Visual C++ runtime from Microsoft · {got / 1048576.0:0.0} MB";
            }
        }
        checkProgress.Text = "Installing the Visual C++ runtime (Windows may ask for permission)…";
        using var installer = Process.Start(new ProcessStartInfo(file, "/install /passive /norestart") { UseShellExecute = true })
            ?? throw new IOException("Could not start the installer.");
        await installer.WaitForExitAsync();
        try { File.Delete(file); } catch (IOException) { }
        if (installer.ExitCode is not (0 or 1638 or 3010))
            throw new IOException($"The installer ended with code {installer.ExitCode}.");
        checkProgress.Text = installer.ExitCode == 3010 ? "Installed. Restart Windows to finish." : "";
    }

    /// The NVIDIA runner's own `get-dlss`, which downloads Streamline from NVIDIA.
    private async Task DownloadDlss()
    {
        checkProgress.Text = "Downloading the DLSS files from NVIDIA (about 120 MB)…";
        var start = new ProcessStartInfo(Path.Combine(NvidiaRunnerDir, "victory.exe"))
        {
            UseShellExecute = false, CreateNoWindow = true, RedirectStandardOutput = true, RedirectStandardError = true,
            WorkingDirectory = NvidiaRunnerDir
        };
        start.ArgumentList.Add("get-dlss");
        using var run = Process.Start(start) ?? throw new IOException("Could not start the NVIDIA runner.");
        Directory.CreateDirectory(StateDir);
        var output = run.StandardOutput.ReadToEndAsync();
        var errors = run.StandardError.ReadToEndAsync();
        await Task.WhenAll(output, errors, run.WaitForExitAsync());
        await File.WriteAllTextAsync(Path.Combine(StateDir, "get-dlss.log"), output.Result + Environment.NewLine + errors.Result);
        if (run.ExitCode != 0)
            throw new IOException($"get-dlss ended with code {run.ExitCode}. See get-dlss.log in Launcher logs.");
        checkProgress.Text = "";
    }

    private void CopyReport()
    {
        var text = new StringBuilder();
        text.AppendLine($"Omega VI Launcher {VersionText()}");
        foreach (var check in lastChecks)
            text.AppendLine($"[{(check.Level == Level.Ok ? "ok" : check.Level == Level.Warning ? "warn" : "FAIL")}] {check.Name}: {check.Detail}");
        try
        {
            Clipboard.SetText(text.ToString());
            ShowToast("System report copied. Paste it into your bug report.");
        }
        catch (System.Runtime.InteropServices.ExternalException) { ShowToast("Could not reach the clipboard."); }
    }

    private void OpenFolder(string? path, string label)
    {
        if (path is null || !Directory.Exists(path))
        {
            ShowToast($"{label}: the folder does not exist yet.");
            return;
        }
        Start(path);
    }

    private void OpenUrl(string url) => Start(url);

    private void Start(string target)
    {
        try { Process.Start(new ProcessStartInfo(target) { UseShellExecute = true })?.Dispose(); }
        catch (Exception e) when (e is System.ComponentModel.Win32Exception or IOException or InvalidOperationException)
        {
            ShowToast("Could not open it. " + e.Message);
        }
    }

    /// A round mark coloured by a check's level: a tick, an exclamation or a cross.
    private sealed class StatusDot : Control
    {
        private Level level = Level.Ok;
        private bool pending = true;

        public StatusDot()
        {
            SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.UserPaint | ControlStyles.SupportsTransparentBackColor, true);
            BackColor = Color.Transparent;
            Size = new Size(22, 22);
            TabStop = false;
        }

        [System.ComponentModel.DesignerSerializationVisibility(System.ComponentModel.DesignerSerializationVisibility.Hidden)]
        public Level Level
        {
            get => level;
            set { level = value; pending = false; Invalidate(); }
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            var g = e.Graphics;
            g.SmoothingMode = System.Drawing.Drawing2D.SmoothingMode.AntiAlias;
            int size = Math.Min(Width, Height) - 2;
            var circle = new Rectangle((Width - size) / 2, (Height - size) / 2, size, size);
            Color color = pending ? Outline : level == Level.Ok ? Good : level == Level.Warning ? Warn : Bad;
            using var fill = new SolidBrush(Color.FromArgb(48, color));
            using var ring = new Pen(color, 1.6f * DeviceDpi / 96);
            g.FillEllipse(fill, circle);
            g.DrawEllipse(ring, circle);
            if (pending) return;
            using var mark = new Pen(color, 2f * DeviceDpi / 96) { StartCap = System.Drawing.Drawing2D.LineCap.Round, EndCap = System.Drawing.Drawing2D.LineCap.Round };
            float cx = circle.X + size / 2f, cy = circle.Y + size / 2f, r = size / 4.2f;
            if (level == Level.Ok)
                g.DrawLines(mark, [new PointF(cx - r, cy), new PointF(cx - r / 3, cy + r * 0.7f), new PointF(cx + r, cy - r * 0.7f)]);
            else if (level == Level.Warning)
            {
                g.DrawLine(mark, cx, cy - r, cx, cy + r * 0.25f);
                g.DrawLine(mark, cx, cy + r * 0.85f, cx, cy + r * 0.9f);
            }
            else
            {
                g.DrawLine(mark, cx - r * 0.8f, cy - r * 0.8f, cx + r * 0.8f, cy + r * 0.8f);
                g.DrawLine(mark, cx + r * 0.8f, cy - r * 0.8f, cx - r * 0.8f, cy + r * 0.8f);
            }
        }
    }
}
