using System.Diagnostics;
using System.Globalization;
using System.Text.RegularExpressions;

namespace OmegaLauncher;

internal sealed partial class Launcher
{
    internal const string WaterLightKey = "VICTORY_WATER_LIGHT";
    internal const string DefaultWaterLight = "1";
    private const string DecalsKey = "VICTORY_LEAVE_OUT";
    private const string HeatHaze = "731a39171b568298";
    private const string DecalDefrag = "02384a60fda6f2d0";
    private const string SkipBoth = DecalDefrag + "," + HeatHaze;
    internal static readonly string RendererFile = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "victory", "victory-settings.txt");
    private readonly System.Windows.Forms.Timer rendererSync = new() { Interval = 1000 };
    private readonly List<Control> nvidiaOnlyControls = [];
    private readonly List<RendererBinding> rendererBindings = [];
    private Dictionary<string, string> rendererFileValues = new(StringComparer.Ordinal);

    private readonly Button prepareShaders = new();
    private readonly Label shaderStatus = new();
    private readonly Label shaderCounts = new();
    private readonly Panel shaderProgress = new() { Height = 8, Dock = DockStyle.Top, Visible = false, BackColor = Input };
    private double shaderFraction;
    private Process? shaderProcess;
    private bool shaderCancelled;

    private async Task TrackShaderPreparation(ProcessStartInfo start)
    {
        launchPending = true;
        shaderCancelled = false;
        RefreshStatus();
        shaderStatus.Text = "Starting shader preparation…";
        shaderCounts.Text = "";
        SetShaderProgress(0, 0);
        try
        {
            using var stdout = OpenShaderLog(Path.Combine(StateDir, "shader-stdout.log"));
            using var stderr = OpenShaderLog(Path.Combine(StateDir, "shader-stderr.log"));
            using var run = Process.Start(start) ?? throw new IOException("Could not start shader preparation.");
            shaderProcess = run;
            prepareShaders.Text = "Cancel shader preparation";
            RefreshStatus();
            await Task.WhenAll(ReadShaderOutput(run.StandardOutput, stdout, ShowShaderProgress),
                ReadShaderOutput(run.StandardError, stderr), run.WaitForExitAsync());
            if (run.ExitCode == 0 && !shaderCancelled)
                SetShaderProgress(1, 1);
            shaderStatus.Text = shaderCancelled ? "Shader preparation cancelled. Completed cache entries are kept."
                : run.ExitCode == 0 ? "Shader preparation finished. See shader-stdout.log for results."
                : $"Shader preparation exited with code {run.ExitCode}. See shader-stderr.log.";
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            shaderStatus.Text = "Shader preparation could not finish. " + e.Message;
        }
        finally
        {
            shaderProcess = null;
            launchPending = false;
            if (!IsDisposed)
            {
                prepareShaders.Text = "Prepare shaders";
                RefreshStatus();
            }
        }
    }

    private static StreamWriter OpenShaderLog(string path) =>
        new(new FileStream(path, FileMode.Create, FileAccess.Write, FileShare.ReadWrite,
            bufferSize: 4096, FileOptions.Asynchronous)) { AutoFlush = true };

    private static async Task ReadShaderOutput(StreamReader input, StreamWriter log, Action<string>? report = null)
    {
        while (await input.ReadLineAsync() is { } line)
        {
            await log.WriteLineAsync(line);
            report?.Invoke(line);
        }
    }

    private void ShowShaderProgress(string line)
    {
        if (IsDisposed) return;
        if (line.StartsWith("Preloading shaders:", StringComparison.Ordinal))
        {
            shaderStatus.Text = "Translating shaders…";
            return;
        }

        var shaders = Regex.Match(line, @"^(\d+) shaders in the cache, (?:([0-9]+) do not translate, )?");
        if (shaders.Success)
        {
            int cached = int.Parse(shaders.Groups[1].Value, CultureInfo.InvariantCulture);
            shaderCounts.Text = shaders.Groups[2].Success
                ? $"{cached:N0} shaders cached · {int.Parse(shaders.Groups[2].Value, CultureInfo.InvariantCulture):N0} could not translate"
                : $"{cached:N0} shaders cached";
            return;
        }

        var queued = Regex.Match(line, @"(?:; (\d+) to make, \d+ processes$|^into the pipeline library: (\d+) pipelines)");
        if (queued.Success)
        {
            bool library = queued.Groups[2].Success;
            int total = int.Parse(queued.Groups[library ? 2 : 1].Value, CultureInfo.InvariantCulture);
            SetShaderProgress(0, total);
            shaderStatus.Text = library ? $"Building pipeline library · 0 / {total:N0}" : $"Warming pipelines · 0 / {total:N0}";
            return;
        }

        var progress = Regex.Match(line, @"^(\d+) of (\d+)(,| in (?:the )?(?:pipeline )?library\b)");
        if (progress.Success)
        {
            int done = int.Parse(progress.Groups[1].Value, CultureInfo.InvariantCulture);
            int total = int.Parse(progress.Groups[2].Value, CultureInfo.InvariantCulture);
            string phase = progress.Groups[3].Value == "," ? "Warming pipelines" : "Building pipeline library";
            SetShaderProgress(done, total);
            shaderStatus.Text = $"{phase} · {done:N0} / {total:N0}";
        }
    }

    private void SetShaderProgress(int done, int total)
    {
        shaderFraction = total > 0 ? Math.Clamp((double)done / total, 0, 1) : 0;
        shaderProgress.Visible = total > 0;
        shaderProgress.Invalidate();
    }

    private void PrepareShaders()
    {
        if (shaderProcess is not { } run)
        {
            Launch(shadersOnly: true);
            return;
        }
        try
        {
            run.Kill(entireProcessTree: true);
            shaderCancelled = true;
        }
        catch (InvalidOperationException)
        {
            // The process finished while Cancel was clicked.
        }
        catch (System.ComponentModel.Win32Exception e)
        {
            shaderStatus.Text = "Could not cancel shader preparation. " + e.Message;
        }
    }

    private Control NvidiaPanel()
    {
        var stack = PageStack();
        stack.Controls.Add(LabelFor("NVIDIA renderer", 20, Ink, bold: true));
        stack.Controls.Add(LabelFor("Applies at launch. F1 changes appear here while you play.", 10, Muted));

        var recommend = MakeButton("Recommended settings", false);
        recommend.AutoSize = true;
        recommend.AutoSizeMode = AutoSizeMode.GrowAndShrink;
        recommend.Padding = new Padding(10, 0, 10, 0);
        recommend.Anchor = AnchorStyles.Left;
        recommend.Click += async (_, _) =>
        {
            recommend.Enabled = false;
            try { await RecommendRendererSettings(); }
            finally { if (!recommend.IsDisposed) recommend.Enabled = true; }
        };
        stack.Controls.Add(recommend);

        StyleButton(prepareShaders, "Prepare shaders", false);
        prepareShaders.AutoSize = true;
        prepareShaders.Anchor = AnchorStyles.Left;
        prepareShaders.Click += (_, _) => PrepareShaders();
        stack.Controls.Add(prepareShaders);
        shaderStatus.ForeColor = Muted;
        shaderStatus.AutoSize = true;
        stack.Controls.Add(shaderStatus);
        WrapLabel(shaderStatus, stack);
        shaderCounts.ForeColor = Muted;
        shaderCounts.AutoSize = true;
        stack.Controls.Add(shaderCounts);
        WrapLabel(shaderCounts, stack);
        shaderProgress.Paint += (_, e) =>
        {
            using var fill = new SolidBrush(Accent);
            e.Graphics.FillRectangle(fill, 0, 0, (int)(shaderProgress.ClientSize.Width * shaderFraction),
                shaderProgress.ClientSize.Height);
        };
        stack.Controls.Add(shaderProgress);

        var display = RendererCard(stack, "Display and upscaling");
        AddRendererChoice(display, "Frame limit", "VICTORY_MENU_FPS", frameLimit,
            FrameLimits.Select(rate => rate switch
            {
                null => ("", "Game default"),
                "unlimited" => ("1000", "Unlimited"),
                "15" or "30" => (rate, $"{rate} FPS"),
                _ => (rate, $"{rate} FPS (experimental)")
            }).ToArray(),
            nvidiaOnly: false);
        AddRendererChoice(display, "DLSS", "VICTORY_MENU_DLSS", dlss,
            [("off", "Off"), ("dlaa", "DLAA"), ("quality", "Quality"), ("balanced", "Balanced"), ("performance", "Performance")]);
        AddRendererChoice(display, "Frame generation", "VICTORY_MENU_FRAMEGEN", frameGeneration,
            [("0", "Off"), ("2", "2x"), ("3", "3x"), ("4", "4x"), ("5", "5x"), ("6", "6x")]);
        AddRendererChoice(display, "Frame generation type", "VICTORY_MENU_FG_TYPE", new DarkChoice(),
            [("dlss", "DLSS"), ("auto", "Auto"), ("fsr", "FSR 3")]);
        AddRendererChoice(display, "DLSS model", "VICTORY_DLSS_PRESET", new DarkChoice(),
            [("", "Default"), ("k", "K"), ("j", "J"), ("m", "M"), ("l", "L")], defaultIndex: 0);
        AddRendererChoice(display, "Series X resolution", "VICTORY_MENU_RES", new DarkChoice(),
            [("1440", "2560 x 1440"), ("1080to1440", "1080p upscaled to 1440p"), ("4k", "3840 x 2160"), ("1080", "1920 x 1080 (native)")], defaultIndex: 0);
        AddRendererToggle(display, "Borderless fullscreen", "VICTORY_FULLSCREEN");
        AddRendererToggle(display, "FPS counter", "VICTORY_FPS_LINE", defaultOn: true, off: "0");
        AddRendererToggle(display, "Game keyboard", "VICTORY_GAME_KEYBOARD", defaultOn: true, on: "", off: "0");
        AddRendererToggle(display, "Mouse capture", "VICTORY_MOUSE_CAPTURE");
        // Mouse look and GTA V's key layout, adapted from mandy (Leonida): scripts/omega-kbm.rs.
        AddRendererToggle(display, "Mouse look (click in game, Esc frees)", "VICTORY_OMEGA_MOUSE_LOOK");
        AddRendererChoice(display, "Mouse look speed", "VICTORY_OMEGA_MOUSE_SPEED", new DarkChoice(),
            [("0.5", "0.5"), ("0.75", "0.75"), ("", "1"), ("1.5", "1.5"), ("2", "2"), ("3", "3")], defaultIndex: 2);
        AddRendererToggle(display, "Mouse look invert Y", "VICTORY_OMEGA_MOUSE_INVERT_Y");
        AddRendererChoice(display, "Key layout", "VICTORY_OMEGA_KEYS", new DarkChoice(),
            [("", "GTA V (like mandy)"), ("classic", "Classic")], defaultIndex: 0);
        AddRendererToggle(display, "English keyboard layout", "VICTORY_IME_ENGLISH");

        var paths = RendererCard(stack, "Folders");
        AddFolderChoice(paths, "Cache folder", cacheFolder, "Default cache location");
        AddFolderChoice(paths, "Streamline folder", streamlineFolder, "Default NVIDIA SDK location");

        var graphics = RendererCard(stack, "Lighting and materials");
        AddRendererChoice(graphics, "Water Light", WaterLightKey, new DarkChoice(),
            [("", "Off"), ("base", "Transmission Only"), (DefaultWaterLight, "Both Passes")], defaultIndex: 2);
        AddRendererToggle(graphics, "Water Wave64", "VICTORY_OMEGA_WATER_WAVE64", defaultOn: true, off: "0");
        // The console GPU's pipes x packers for the XOR texture layouts (the ocean heights boats
        // float on). Unknown on the console: a guess, try the others if boats still bob wrong.
        AddRendererChoice(graphics, "Ocean tile layout (test)", "VICTORY_GPU_PIPES", new DarkChoice(),
            [("", "8x4 (Series S guess)"), ("8x8", "8x8"), ("16x8", "16x8 (Series X?)"), ("16x16", "16x16")],
            defaultIndex: 0);
        // Loops closed by each host wave together in every compute program, not only the console
        // wave64 ones: the fix for the water's dark tiles, for the blocky squares elsewhere.
        // Its own shader cache (prepared again once).
        AddRendererToggle(graphics, "Loop fix for all compute shaders", "VICTORY_LOOPS_WAVE", on: "2");
        // Phone camera test: logs the kind of each texture first drawn or written, so the
        // black photo's texture can be found (docs/performance-nvidia.md).
        AddRendererToggle(graphics, "Phone photo probe (test)", "VICTORY_TEXTURE_BACK_PROBE");
        AddRendererChoice(graphics, "Heat Haze and Decal Defrag", DecalsKey, new DarkChoice(),
            [(DecalDefrag, "Heat haze only (faster)"), (SkipBoth, "Left Out"), (HeatHaze, "Decals Only"), ("", "Run Both")], defaultIndex: 0);
        AddRendererChoice(graphics, "Light estimate", "VICTORY_AMBIENT", new DarkChoice(),
            [("0.8", "0.8"), ("1", "1.0"), ("0.5", "0.5"), ("", "Off")], defaultIndex: 0);
        AddRendererToggle(graphics, "Reflection estimate", "VICTORY_AMBIENT_SPECULAR");
        // Indoors the estimate is bounded by the room's own light, then scaled by this share.
        AddRendererChoice(graphics, "Indoor reflection strength", "VICTORY_ROOM_REFLECTION_LEVEL", new DarkChoice(),
            [("", "0.6"), ("0.3", "0.3"), ("1", "1.0")], defaultIndex: 0);
        // Test view: the reflection estimate shows the stencil's room flags (magenta indoors,
        // green outdoors, red indoors without indoor samples) instead of light.
        AddRendererToggle(graphics, "Room flags view (test)", "VICTORY_ROOM_DEBUG");
        AddRendererChoice(graphics, "Fog cap", "VICTORY_AMBIENT_AIR", new DarkChoice(),
            [("1.5", "1.5"), ("1", "1.0"), ("2", "2.0"), ("", "None")], defaultIndex: 0);

        var tuning = RendererCard(stack, "Performance tuning");
        unifiedTuning.Text = "Unified tuning";
        unifiedTuning.Dock = DockStyle.Fill;
        unifiedTuning.AccessibleDescription = "Uses six graphics recording workers and up to 1 GiB of Resizable BAR upload memory.";
        tuning.Controls.Add(unifiedTuning, 0, tuning.RowCount++);
        tuning.SetColumnSpan(unifiedTuning, 2);
        AddRendererChoice(tuning, "VRAM budget", "VICTORY_VRAM_BUDGET_MB", new DarkChoice(),
            [("", "Auto"), ("8192", "8 GiB"), ("10240", "10 GiB"), ("12288", "12 GiB"),
             ("14336", "14 GiB"), ("16384", "16 GiB"), ("20480", "20 GiB"), ("24576", "24 GiB")]);
        AddRendererChoice(tuning, "Texture loading", "VICTORY_LEVELS_ON_DEMAND", new DarkChoice(),
            [("0", "All detail levels"), ("1", "On demand")]);
        AddRendererToggle(tuning, "Use system RAM when VRAM is full", "VICTORY_TEXTURES_IN_PC", defaultOn: true, off: "0");
        AddRendererChoice(tuning, "Shader preparation threads", "VICTORY_PRELOAD_JOBS", new DarkChoice(),
            [("", "Auto"), ("2", "2"), ("4", "4"), ("8", "8")]);
        AddRendererToggle(tuning, "Early depth test", "VICTORY_EARLY_DEPTH", defaultOn: true);
        AddRendererToggle(tuning, "Skip big copy-backs", "VICTORY_WC_NO_BACK", defaultOn: true);
        AddRendererToggle(tuning, "Skip unshared copy-backs (test)", "VICTORY_WC_NO_BACK_ALONE_KB", on: "1024");
        AddRendererToggle(tuning, "Soft views", "VICTORY_SOFT_VIEWS", defaultOn: true, on: "copies");
        AddRendererToggle(tuning, "Texture no wait", "VICTORY_TEXTURE_NO_WAIT", defaultOn: true);
        AddRendererStages(tuning, "Relay", "VICTORY_RELAY");
        AddRendererStages(tuning, "Card steps", "VICTORY_CARD_STEPS");
        AddRendererStages(tuning, "Indirect batch", "VICTORY_INDIRECT_BATCH");
        AddRendererChoice(tuning, "Card compares from", "VICTORY_CARD_BUFFERS_MIN_KB", new DarkChoice(),
            [("64", "64 KiB"), ("1024", "1024 KiB")], defaultIndex: 0);
        AddRendererToggle(tuning, "Constants heap in place", "VICTORY_PORT_CONSTANTS");
        AddRendererToggle(tuning, "Thin lists", "VICTORY_THIN", defaultOn: true);
        AddRendererToggle(tuning, "Join submissions", "VICTORY_JOIN_PARTS", defaultOn: true, on: "16");
        AddRendererToggle(tuning, "Async submit", "VICTORY_ASYNC_SUBMIT");
        return new DarkPage(stack);
    }

    private async Task RecommendRendererSettings()
    {
        var adapter = NvidiaInstalled ? await ReadNvidiaAdapter() : null;
        if (IsDisposed || Disposing)
            return;

        bool useNvidia = NvidiaInstalled && (adapter.HasValue || nvidia.Checked);
        int memoryMb = adapter?.MemoryMb ?? 0;
        bool seriesX = useNvidia && profile.SelectedIndex == 1 && memoryMb >= 12 * 1024;
        var sdk = streamlineFolder.Text.Trim();
        if (sdk.Length == 0)
        {
            sdk = Environment.GetEnvironmentVariable("VICTORY_STREAMLINE_DIR")
                ?? Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                    "victory", "nvidia-sdk", "Streamline", "bin", "x64");
        }
        bool useDlss = useNvidia && File.Exists(Path.Combine(sdk, "sl.interposer.dll"));
        string mode = useDlss ? memoryMb is > 0 and < 10 * 1024 ? "balanced" : "quality" : "off";
        string resolution = seriesX ? "Series X at 1440p output" : "Series S at 1080p output";
        string hardware = adapter is { } gpu
            ? $"{gpu.Name} · {gpu.MemoryMb / 1024.0:0.#} GiB"
            : "Graphics memory unavailable";
        string details = $"{hardware}\n\n{resolution}\n30 FPS target\n"
            + (useDlss ? $"DLSS {CultureInfo.InvariantCulture.TextInfo.ToTitleCase(mode)}\n" : "Game upscaling\n")
            + "Frame Generation off\nRay tracing off\nAutomatic VRAM budget and all texture levels"
            + (useNvidia ? "\nWater Light set to Transmission Only" : "");
        if (MessageBox.Show(this, details, "Recommended settings", MessageBoxButtons.OKCancel,
                MessageBoxIcon.Information, MessageBoxDefaultButton.Button2) != DialogResult.OK)
            return;

        nvidia.Checked = useNvidia;
        profile.SelectedIndex = seriesX ? 1 : 0;
        original.Checked = false;
        rays.Checked = false;
        memory.Checked = false;
        unifiedTuning.Checked = useNvidia;
        frameLimit.SelectedIndex = Array.IndexOf(FrameLimits, "30");
        dlss.SelectedIndex = Array.IndexOf(DlssModes, mode);
        frameGeneration.SelectedIndex = 0;
        if (useNvidia)
        {
            rendererBindings.First(setting => setting.Key == "VICTORY_MENU_RES").Set("1440");
            rendererBindings.First(setting => setting.Key == "VICTORY_VRAM_BUDGET_MB").Set("");
            rendererBindings.First(setting => setting.Key == "VICTORY_LEVELS_ON_DEMAND").Set("0");
            rendererBindings.First(setting => setting.Key == WaterLightKey).Set("base");
        }
        RefreshStatus();
        status.Text = "Recommended settings applied.";
    }

    internal static async Task<(string Name, int MemoryMb)?> ReadNvidiaAdapter()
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

    private void AddFolderChoice(TableLayoutPanel card, string label, TextBox field, string placeholder)
    {
        int row = card.RowCount++;
        var caption = LabelFor(label, 10, Ink);
        caption.Anchor = AnchorStyles.Left;
        card.Controls.Add(caption, 0, row);
        var input = new TableLayoutPanel { Dock = DockStyle.Fill, AutoSize = true, ColumnCount = 2 };
        input.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        input.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));
        field.Dock = DockStyle.Fill;
        field.AccessibleName = label;
        field.PlaceholderText = placeholder;
        field.BackColor = Input;
        field.ForeColor = Ink;
        field.BorderStyle = BorderStyle.None;
        field.Anchor = AnchorStyles.Left | AnchorStyles.Right;
        input.Controls.Add(field, 0, 0);
        var browse = MakeButton("Browse…", false);
        browse.Click += (_, _) =>
        {
            using var dialog = new FolderBrowserDialog
            {
                Description = label,
                UseDescriptionForTitle = true,
                SelectedPath = Directory.Exists(field.Text) ? field.Text : ""
            };
            if (dialog.ShowDialog(this) == DialogResult.OK)
                field.Text = dialog.SelectedPath;
        };
        input.Controls.Add(browse, 1, 0);
        card.Controls.Add(input, 1, row);
    }

    private static TableLayoutPanel RendererCard(TableLayoutPanel stack, string title)
    {
        var card = new TableLayoutPanel
        {
            Dock = DockStyle.Top, AutoSize = true, ColumnCount = 2, RowCount = 1, BackColor = Panel,
            Margin = new Padding(0, 12, 0, 0), Padding = new Padding(14, 10, 14, 12)
        };
        card.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 52));
        card.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 48));
        var heading = LabelFor(title, 13, Ink, bold: true);
        card.Controls.Add(heading, 0, 0);
        card.SetColumnSpan(heading, 2);
        RoundCorners(card, 16);
        stack.Controls.Add(card);
        return card;
    }

    private void AddRendererToggle(TableLayoutPanel card, string label, string key, bool defaultOn = false,
        string on = "1", string off = "") =>
        AddRendererChoice(card, label, key, new DarkChoice(), [(off, "Off"), (on, "On")], defaultIndex: defaultOn ? 1 : 0);

    private void AddRendererStages(TableLayoutPanel card, string label, string key) =>
        AddRendererChoice(card, label, key, new DarkChoice(), [("2", "2"), ("1", "1"), ("0", "Off")], defaultIndex: 0);

    private void AddRendererChoice(TableLayoutPanel card, string label, string key, DarkChoice field,
        (string Value, string Label)[] choices, bool nvidiaOnly = true, int defaultIndex = -1)
    {
        int row = card.RowCount++;
        var caption = LabelFor(label, 10, Ink);
        caption.Anchor = AnchorStyles.Left;
        card.Controls.Add(caption, 0, row);
        field.AccessibleName = label;
        field.Dock = DockStyle.Fill;
        field.Items.AddRange(choices.Select(choice => choice.Label).ToArray());
        field.SelectedIndex = Math.Max(0, defaultIndex);
        card.Controls.Add(field, 1, row);
        if (nvidiaOnly) nvidiaOnlyControls.Add(field);
        rendererBindings.Add(new(key, () => choices[field.SelectedIndex].Value, value =>
        {
            if (key == "VICTORY_MENU_FRAMEGEN" && value == "1") value = "2";
            int index = Array.FindIndex(choices, choice => choice.Value == value);
            if (index >= 0) field.SelectedIndex = index;
        }));
    }

    private void InitializeRendererSync()
    {
        rendererBindings.Add(new("VICTORY_MENU_CONSOLE", () => profile.SelectedIndex == 1 ? "series-x" : "series-s",
            value => profile.SelectedIndex = value == "series-x" ? 1 : 0));
        rendererBindings.Add(new("VICTORY_BVH_BUILDER", () => rays.Checked ? "1" : "", value => rays.Checked = value == "1"));
        rendererBindings.Add(new("VICTORY_PANEL", () => diagnostics.Checked ? "1" : "0", value => diagnostics.Checked = value == "1"));
        foreach (var binding in rendererBindings)
            binding.Default = binding.Baseline = binding.Get();
        RefreshRendererSettings();

        rendererSync.Tick += (_, _) => RefreshRendererSettings();
        rendererSync.Start();
    }

    private void RefreshRendererSettings()
    {
        Dictionary<string, string> updated;
        try { updated = ReadRendererSettings(); }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException) { return; }
        foreach (var binding in rendererBindings)
        {
            var previous = rendererFileValues.GetValueOrDefault(binding.Key);
            var next = updated.GetValueOrDefault(binding.Key);
            if (previous == next || binding.Get() != binding.Baseline)
                continue;
            binding.Set(next ?? binding.Default);
            binding.Baseline = binding.Get();
        }
        rendererFileValues = updated;
    }

    internal static Dictionary<string, string> ReadRendererSettings()
    {
        var values = new Dictionary<string, string>(StringComparer.Ordinal);
        try
        {
            foreach (var line in File.ReadLines(RendererFile))
            {
                int split = line.IndexOf('=');
                if (split < 0) continue;
                string name = line[..split].Trim();
                if (name.StartsWith("VICTORY_", StringComparison.Ordinal))
                    values[name] = line[(split + 1)..].Trim();
            }
        }
        catch (FileNotFoundException) { }
        catch (DirectoryNotFoundException) { }
        return values;
    }

    private void SaveRendererSettings(bool forNvidiaLaunch = false)
    {
        var changes = rendererBindings.Where(binding => binding.Get() != binding.Baseline).ToArray();
        if (changes.Length == 0 && !forNvidiaLaunch)
            return;

        var values = ReadRendererSettings();
        // F1 uses this same file when restarting the runner.
        bool addedDefault = forNvidiaLaunch && values.TryAdd(WaterLightKey, DefaultWaterLight);
        if (changes.Length == 0 && !addedDefault)
            return;
        foreach (var binding in changes)
            values[binding.Key] = binding.Get();

        Directory.CreateDirectory(Path.GetDirectoryName(RendererFile)!);
        string pending = RendererFile + "." + Guid.NewGuid().ToString("N") + ".tmp";
        try
        {
            File.WriteAllLines(pending, values.Select(setting => $"{setting.Key}={setting.Value}")
                .Prepend("# Shared by Omega VI Launcher and the F1 menu."));
            File.Move(pending, RendererFile, overwrite: true);
        }
        finally { File.Delete(pending); }

        foreach (var binding in changes) binding.Baseline = binding.Get();
        RefreshRendererSettings();
    }

    private sealed record RendererBinding(string Key, Func<string> Get, Action<string> Set)
    {
        public string Default { get; set; } = "";
        public string Baseline { get; set; } = "";
    }
}
