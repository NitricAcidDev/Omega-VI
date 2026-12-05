using System.Diagnostics;
using System.Drawing.Drawing2D;
using System.Text.Json;

namespace OmegaLauncher;

internal static class Program
{
    /// The launcher's page is drawn by Windows' WebView2 runtime (Web/). The
    /// classic window (this file and the others beside it) opens instead with
    /// `--classic`, or when WebView2 is missing or does not start.
    [STAThread]
    private static void Main(string[] args)
    {
        // One taskbar button for the launcher and its update window (a copy of this exe elsewhere).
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
        // Darner's home is Omega\darner, for every Darner this launcher starts (play.ps1 sets it too).
        if (Environment.GetEnvironmentVariable("DARNER_HOME") is not { Length: > 0 })
            Environment.SetEnvironmentVariable("DARNER_HOME", OmegaPaths.DarnerHome);
        // The shortcuts that start this launcher (target\omega-launcher in the checkout) carry the same ID.
        if (Environment.ProcessPath is { } exe && Directory.GetParent(exe)?.Parent?.Parent?.FullName is { } checkout)
        {
            string current = Environment.CurrentDirectory;
            Task.Run(() => Taskbar.TagShortcuts(exe, [checkout, Directory.GetParent(checkout)?.FullName, current]));
        }
        if (!args.Contains("--classic", StringComparer.OrdinalIgnoreCase) && Web.WebLauncher.RuntimeVersion() is not null)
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
    internal const string GameExe = "game_scarlett_master.exe";
    private static readonly Color Ink = Color.FromArgb(241, 234, 246);
    private static readonly Color Muted = Color.FromArgb(191, 177, 202);
    private static readonly Color Panel = Color.FromArgb(35, 29, 51);
    private static readonly Color Input = Color.FromArgb(24, 18, 34);
    private static readonly Color Selected = Color.FromArgb(67, 44, 82);
    private static readonly Color Accent = Color.FromArgb(140, 232, 225);
    // OMEGA_LAUNCHER_STATE moves the launcher's own files (settings, logs) elsewhere, for tests.
    internal static readonly string StateDir = Environment.GetEnvironmentVariable("OMEGA_LAUNCHER_STATE") is { Length: > 0 } state
        ? state : OmegaPaths.Launcher;
    internal static readonly string StateFile = Path.Combine(StateDir, "settings.json");
    internal static readonly string NvidiaRunnerDir = Path.Combine(OmegaPaths.Root, "nvidia-runner", "omega-options-v1");
    internal static bool NvidiaInstalled => File.Exists(Path.Combine(NvidiaRunnerDir, "victory.exe"))
        && File.Exists(Path.Combine(NvidiaRunnerDir, "omega-branding-v1"));
    /// Omega's Darner runner (Build-Victory.ps1 builds it with scripts/Build-OmegaDarner.ps1): the
    /// only runner the launcher starts. The classic NVIDIA runner is left to play.ps1 -Runner classic.
    internal static readonly string DarnerRunnerDir = Path.Combine(OmegaPaths.Root, "darner-runner", "omega-v1");
    internal static bool DarnerInstalled => File.Exists(Path.Combine(DarnerRunnerDir, "darner.exe"))
        && File.Exists(Path.Combine(DarnerRunnerDir, "omega-darner-v1"));
    internal static bool NvidiaRunnerAvailable => DarnerInstalled;
    internal static bool UsesDarner(Settings settings) => DarnerInstalled;
    /// Where the DLSS files are: the folder chosen, VICTORY_STREAMLINE_DIR, the classic runner's
    /// download, or Darner's own (`darner get-dlss`, nvidia-sdk in Darner's home, Omega\darner).
    internal static string StreamlineDir(string? chosen)
    {
        if (chosen?.Trim() is { Length: > 0 } folder) return folder;
        if (Environment.GetEnvironmentVariable("VICTORY_STREAMLINE_DIR") is { Length: > 0 } named) return named;
        string classic = Path.Combine(OmegaPaths.Root, "nvidia-sdk", "Streamline", "bin", "x64");
        string darner = Path.Combine(OmegaPaths.DarnerHome, "nvidia-sdk", "Streamline", "bin", "x64");
        return File.Exists(Path.Combine(classic, "sl.interposer.dll")) || !File.Exists(Path.Combine(darner, "sl.interposer.dll")) ? classic : darner;
    }
    private readonly string? repo;
    private readonly TextBox folder = new();
    private readonly DarkChoice profile = new();
    private readonly CheckBox rays = new DarkCheckBox();
    private readonly CheckBox original = new DarkCheckBox();
    private readonly CheckBox shadowBoost = new DarkCheckBox();
    private readonly CheckBox memory = new DarkCheckBox();
    private readonly CheckBox diagnostics = new DarkCheckBox();
    private readonly CheckBox audioTrace = new DarkCheckBox();
    private readonly CheckBox showPowerShell = new DarkCheckBox();
    private readonly CheckBox waterWave64 = new DarkCheckBox();
    private readonly CheckBox unifiedTuning = new DarkCheckBox();
    private readonly CheckBox trainer = new DarkCheckBox();
    private readonly CheckBox warmupRestart = new DarkCheckBox();
    private readonly Label trainerStatus = new();
    private readonly Button updateTrainer = new();
    private bool trainerUpdatePending;
    private string? trainerUpdateMessage;
    private readonly CheckBox nvidia = new DarkCheckBox();
    private readonly DarkChoice frameLimit = new();
    private readonly DarkChoice cpuLimit = new();
    private readonly DarkChoice ramLimit = new();
    private readonly TextBox cacheFolder = new();
    private readonly TextBox streamlineFolder = new();
    private readonly DarkChoice dlss = new();
    private readonly DarkChoice frameGeneration = new();
    private readonly Label status = new();
    private readonly Button play = new();
    private readonly Image logo;
    private Settings lastSaved;
    private bool launchPending;
    internal static readonly string?[] FrameLimits = [null, "15", "30", "40", "45", "50", "60", "120", "unlimited"];
    internal static readonly string[] CpuLimits = ["", "50", "60", "70", "75", "80", "85", "90", "95"];
    internal static readonly string[] RamLimits = ["", "12", "16", "20", "24", "28", "32", "40", "48", "56", "64"];
    internal static readonly string[] DlssModes = ["off", "dlaa", "quality", "balanced", "performance"];
    internal static readonly int[] FrameMultipliers = [0, 2, 3, 4, 5, 6];

    public Launcher()
    {
        using var art = typeof(Launcher).Assembly.GetManifestResourceStream("omega.png")!;
        using var decoded = Image.FromStream(art);
        logo = new Bitmap(decoded);
        Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        repo = FindCheckout();

        Text = "Omega VI Launcher";
        ClientSize = new Size(880, 760);
        MinimumSize = SizeFromClientSize(new Size(620, 400));
        StartPosition = FormStartPosition.CenterScreen;
        BackColor = Color.FromArgb(22, 16, 30);
        ForeColor = Ink;
        Font = new Font("Segoe UI", 10);

        var layout = PageStack();
        layout.Controls.Add(Hero());
        layout.Controls.Add(SystemCard());
        layout.Controls.Add(FolderCard());
        layout.Controls.Add(ProfileCard());
        layout.Controls.Add(OptionsCard());
        layout.Controls.Add(RunnerCard());
        layout.Controls.Add(Footer());
        // Glyphs from Segoe Fluent Icons / MDL2 Assets: home, display, puzzle piece, health check, info.
        Controls.Add(Shell(("Home", "", new DarkPage(layout)), ("NVIDIA", "", NvidiaPanel()),
            ("Mods", "", ModsPanel()), ("System", "", SystemPanel()), ("About", "", AboutPanel())));

        var saved = ReadSettings();
        cacheFolder.Text = saved.CacheFolder ?? "";
        streamlineFolder.Text = saved.StreamlineFolder ?? "";
        frameLimit.SelectedIndex = Math.Max(0, Array.IndexOf(FrameLimits, saved.FrameLimit));
        cpuLimit.SelectedIndex = Math.Max(0, Array.IndexOf(CpuLimits, saved.CpuLimit));
        ramLimit.SelectedIndex = Math.Max(0, Array.IndexOf(RamLimits, saved.RamLimit));
        audioTrace.Checked = saved.AudioTrace;
        showPowerShell.Checked = saved.ShowPowerShell;
        waterWave64.Checked = saved.WaterWave64;
        unifiedTuning.Checked = saved.UnifiedTuning;
        trainer.Checked = saved.Trainer;
        warmupRestart.Checked = saved.WarmupRestart;
        nvidia.Checked = NvidiaRunnerAvailable;
        dlss.SelectedIndex = Math.Max(0, Array.IndexOf(DlssModes, saved.Dlss ?? "quality"));
        frameGeneration.SelectedIndex = Math.Max(0, Array.IndexOf(FrameMultipliers, saved.FrameGeneration));
        folder.Text = saved.Folder ?? FindLocalGame() ?? "";
        profile.SelectedIndex = saved.SeriesX ? 1 : 0;
        rays.Checked = saved.RayTracing;
        original.Checked = saved.OriginalGraphics;
        shadowBoost.Checked = saved.ShadowBoost;
        shadowBoost.AccessibleDescription = "Lifts dark areas when ray tracing and Original graphics are off.";
        memory.AccessibleDescription = "Uses smaller memory windows for buffer copies.";
        memory.Checked = saved.LowMemory;
        diagnostics.Checked = saved.Diagnostics;
        InitializeRendererSync();
        lastSaved = saved;
        diagnostics.CheckedChanged += (_, _) => RefreshStatus();
        folder.TextChanged += (_, _) =>
        {
            trainerUpdateMessage = null;
            RefreshStatus();
        };
        profile.SelectedIndexChanged += (_, _) => RefreshStatus();
        rays.CheckedChanged += (_, _) => RefreshStatus();
        original.CheckedChanged += (_, _) => RefreshStatus();
        memory.CheckedChanged += (_, _) => RefreshStatus();
        nvidia.CheckedChanged += (_, _) => RefreshStatus();
        dlss.SelectedIndexChanged += (_, _) => RefreshStatus();
        RefreshStatus();
        InitializeUpdates();
        Shown += (_, _) => _ = RunChecksAsync();
    }

    private Control ModsPanel()
    {
        var panel = PageStack();
        panel.Controls.Add(LabelFor("ScriptHook VI", 18, Ink, bold: true));
        trainer.Text = "Enable trainer";
        trainer.Dock = DockStyle.Fill;
        panel.Controls.Add(trainer);
        trainerStatus.AutoSize = true;
        trainerStatus.ForeColor = Muted;
        WrapLabel(trainerStatus, panel);
        panel.Controls.Add(trainerStatus);

        StyleButton(updateTrainer, "Install / update ScriptHook VI", false);
        updateTrainer.Dock = DockStyle.None;
        updateTrainer.Anchor = AnchorStyles.Left;
        updateTrainer.AutoSize = true;
        updateTrainer.Padding = new Padding(12, 0, 12, 0);
        updateTrainer.Click += async (_, _) => await UpdateTrainerAsync();
        panel.Controls.Add(updateTrainer);
        return new DarkPage(panel);
    }

    private Control Hero()
    {
        var hero = new TableLayoutPanel { Dock = DockStyle.Top, AutoSize = true, MinimumSize = new Size(0, 92), ColumnCount = 2, RowCount = 1 };
        hero.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 96));
        hero.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        hero.Controls.Add(new PictureBox
        {
            Image = logo, SizeMode = PictureBoxSizeMode.Zoom,
            Dock = DockStyle.Fill, Margin = new Padding(0, 4, 16, 20)
        }, 0, 0);
        var copy = new FlowLayoutPanel
        {
            FlowDirection = FlowDirection.TopDown, WrapContents = false,
            Dock = DockStyle.Top, AutoSize = true, Padding = new Padding(0, 10, 0, 0)
        };
        var name = LabelFor("Omega VI Launcher", 28, Ink, bold: true);
        copy.Controls.Add(name);
        copy.Controls.Add(LabelFor("Configure your installed game and launch profile.", 10, Muted));
        if (ShortVersion() is { } version)
            copy.Controls.Add(LabelFor($"Version {version.TrimStart('v')}" + (BuiltCommit is null ? "" : $" · {BuiltCommit}"), 9, Muted));
        hero.Controls.Add(copy, 1, 0);
        return hero;
    }

    private Control FolderCard()
    {
        var card = Card();
        card.Controls.Add(LabelFor("Game library", 13, Ink, bold: true), 0, 0);
        card.SetColumnSpan(card.GetControlFromPosition(0, 0)!, 2);
        var help = LabelFor("Choose your own Xbox game folder containing " + GameExe + ".", 9, Muted);
        card.Controls.Add(help, 0, 1);
        card.SetColumnSpan(help, 2);
        WrapLabel(help, card);
        folder.PlaceholderText = @"D:\Games\MyDump";
        folder.Dock = DockStyle.Fill;
        folder.BackColor = Input;
        folder.ForeColor = Ink;
        folder.BorderStyle = BorderStyle.None;
        var field = new Panel { Dock = DockStyle.Fill, Padding = new Padding(7, 7, 7, 0), BackColor = Input,
            Margin = new Padding(3, 4, 10, 3) };
        void FitField(object? sender, EventArgs e)
        {
            var size = new Size(0, folder.PreferredHeight + field.Padding.Top * 2);
            field.MinimumSize = size;
            field.MaximumSize = size;
            field.Height = size.Height;
        }
        folder.FontChanged += FitField;
        folder.DpiChangedAfterParent += FitField;
        FitField(null, EventArgs.Empty);
        field.Controls.Add(folder);
        field.Paint += (_, e) =>
        {
            using var pen = new Pen(folder.Focused ? Accent : Outline);
            e.Graphics.DrawRectangle(pen, 0, 0, field.Width - 1, field.Height - 1);
        };
        folder.GotFocus += (_, _) => field.Invalidate();
        folder.LostFocus += (_, _) => field.Invalidate();
        card.Controls.Add(field, 0, 2);
        var browse = MakeButton("Browse…", false);
        browse.Click += (_, _) => BrowseForGame();
        card.Controls.Add(browse, 1, 2);
        return card;
    }

    private Control ProfileCard()
    {
        var card = Card();
        card.Controls.Add(LabelFor("Rendering profile", 13, Ink, bold: true), 0, 0);
        var help = LabelFor("Series S targets 1080p. Series X may render at a higher internal resolution.", 9, Muted);
        card.Controls.Add(help, 0, 1);
        card.SetColumnSpan(help, 2);
        WrapLabel(help, card);
        profile.Items.AddRange(["Series S · 1080p", "Series X"]);
        profile.Dock = DockStyle.Fill;
        profile.Margin = new Padding(3, 6, 10, 0);
        card.Controls.Add(profile, 0, 2);
        rays.Text = "Ray tracing";
        rays.AccessibleDescription = "Experimental. Leave off if you see rendering artifacts.";
        rays.Dock = DockStyle.Fill;
        card.Controls.Add(rays, 1, 2);
        return card;
    }

    private Control OptionsCard()
    {
        var card = Card();
        var title = LabelFor("Launch options", 13, Ink, bold: true);
        card.Controls.Add(title, 0, 0);
        card.SetColumnSpan(title, 2);
        var options = new FlowLayoutPanel
        {
            Dock = DockStyle.Top, WrapContents = true, Margin = Padding.Empty
        };
        var choices = new[] {
            (original, "Original graphics"), (shadowBoost, "Shadow boost"), (memory, "Low-memory mode"),
            (diagnostics, "FPS HUD and logs"), (audioTrace, "Audio tracing"),
            (showPowerShell, "Show PowerShell window"), (waterWave64, "Water Wave64") };
        waterWave64.AccessibleDescription = "Tests paired-wave translation for non-tiled water lighting.";
        foreach (var (check, label) in choices)
        {
            check.Text = label;
            check.Margin = new Padding(3, 2, 20, 2);
            options.Controls.Add(check);
        }
        card.Controls.Add(options, 0, 1);
        card.SetColumnSpan(options, 2);
        void FitOptions(object? sender, EventArgs e)
        {
            int width = Math.Max(1, card.ClientSize.Width - card.Padding.Horizontal);
            int height = options.GetPreferredSize(new Size(width, 0)).Height;
            if (options.Height != height)
                options.Height = height;
        }
        card.SizeChanged += FitOptions;
        options.VisibleChanged += FitOptions;
        waterWave64.VisibleChanged += FitOptions;
        FitOptions(null, EventArgs.Empty);
        AddLimit("CPU limit", cpuLimit, CpuLimits, "%", 2);
        AddLimit("RAM commit limit", ramLimit, RamLimits, " GiB", 3);
        var limitsHelp = LabelFor("Optional limits for the game and its child processes. A low RAM limit can prevent the game from allocating memory.", 9, Muted);
        card.Controls.Add(limitsHelp, 0, 4);
        card.SetColumnSpan(limitsHelp, 2);
        WrapLabel(limitsHelp, card);
        return card;

        void AddLimit(string label, DarkChoice choice, string[] values, string suffix, int row)
        {
            choice.AccessibleName = label;
            choice.Dock = DockStyle.Fill;
            choice.Items.AddRange(values.Select(value => value.Length == 0 ? "Off" : value + suffix).ToArray());
            card.Controls.Add(LabelFor(label, 10, Ink), 0, row);
            card.Controls.Add(choice, 1, row);
        }
    }

    private Control RunnerCard()
    {
        var card = Card();
        nvidia.Text = NvidiaRunnerAvailable ? "Darner runner (the only runner)" : "Darner runner is not built: run Build-Victory.ps1";
        nvidia.Enabled = false;
        nvidia.Dock = DockStyle.Fill;
        card.Controls.Add(nvidia, 0, 0);
        card.SetColumnSpan(nvidia, 2);
        var help = LabelFor("Set your frame limit and graphics options in the NVIDIA tab.", 9, Muted);
        card.Controls.Add(help, 0, 1);
        card.SetColumnSpan(help, 2);
        WrapLabel(help, card);
        warmupRestart.Text = "Restart once after a new runner build";
        warmupRestart.AccessibleDescription = "The first start of a new NVIDIA runner restarts by itself 10 seconds after it loads into the world, "
            + "since a new build's first run otherwise stays at about 14 FPS.";
        warmupRestart.Margin = new Padding(3, 6, 3, 2);
        card.Controls.Add(warmupRestart, 0, 2);
        card.SetColumnSpan(warmupRestart, 2);
        return card;
    }

    private sealed class DarkCheckBox : CheckBox
    {
        private const TextFormatFlags LabelFlags =
            TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine | TextFormatFlags.EndEllipsis;
        private int GlyphSize => 13 * DeviceDpi / 96;
        private int LabelLeft => 1 + GlyphSize + 5 * DeviceDpi / 96;

        public DarkCheckBox()
        {
            FlatStyle = FlatStyle.Flat;
            AutoSize = false;
        }

        protected override void OnFontChanged(EventArgs e)
        {
            base.OnFontChanged(e);
            FitLabel();
        }

        protected override void OnTextChanged(EventArgs e)
        {
            base.OnTextChanged(e);
            FitLabel();
        }

        protected override void OnDpiChangedAfterParent(EventArgs e)
        {
            base.OnDpiChangedAfterParent(e);
            FitLabel();
        }

        private void FitLabel()
        {
            MinimumSize = GetPreferredSize(Size.Empty);
            Size = MinimumSize;
        }

        public override Size GetPreferredSize(Size proposedSize)
        {
            var label = TextRenderer.MeasureText(Text, Font);
            return new Size(LabelLeft + label.Width, Math.Max(GlyphSize + 2, label.Height));
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            e.Graphics.Clear(BackColor);
            int glyph = GlyphSize;
            var box = new Rectangle(1, (ClientSize.Height - glyph) / 2, glyph, glyph);
            using var fill = new SolidBrush(Checked && Enabled ? Selected : Input);
            using var border = new Pen(Focused && Enabled ? Accent : Outline);
            e.Graphics.FillRectangle(fill, box);
            e.Graphics.DrawRectangle(border, box);
            if (Checked)
            {
                using var tick = new Pen(Enabled ? Accent : Muted, Math.Max(1f, DeviceDpi / 96f));
                e.Graphics.DrawLines(tick, new Point[] {
                    new(box.Left + glyph / 4, box.Top + glyph / 2),
                    new(box.Left + glyph * 2 / 5, box.Top + glyph * 3 / 4),
                    new(box.Left + glyph * 3 / 4, box.Top + glyph / 4)
                });
            }
            var label = new Rectangle(LabelLeft, 0, Math.Max(0, ClientSize.Width - LabelLeft), ClientSize.Height);
            TextRenderer.DrawText(e.Graphics, Text, Font, label, Enabled ? Ink : Muted, LabelFlags);

        }
    }

    private Control Footer()
    {
        var footer = new TableLayoutPanel { Dock = DockStyle.Top, AutoSize = true, ColumnCount = 3, RowCount = 2 };
        footer.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        footer.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 108));
        footer.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 142));
        status.AutoSize = true;
        WrapLabel(status, footer);
        status.ForeColor = Muted;
        status.TextAlign = ContentAlignment.MiddleLeft;
        footer.Controls.Add(status, 0, 0);
        footer.SetColumnSpan(status, 3);
        StyleButton(play, "Launch game", true);
        play.Click += (_, _) => Launch();
        var logs = MakeButton("Open logs", false);
        logs.Click += (_, _) =>
        {
            try
            {
                Directory.CreateDirectory(StateDir);
                Process.Start(new ProcessStartInfo(StateDir) { UseShellExecute = true })?.Dispose();
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
            {
                status.Text = "Could not open logs. " + e.Message;
            }
        };
        footer.Controls.Add(logs, 1, 1);
        footer.Controls.Add(play, 2, 1);
        AcceptButton = play;
        return footer;
    }

    private static TableLayoutPanel Card()
    {
        var card = new TableLayoutPanel
        {
            Dock = DockStyle.Top, AutoSize = true, Margin = new Padding(0, 0, 0, 12),
            Padding = new Padding(13, 8, 13, 8), ColumnCount = 2,
            RowCount = 3, BackColor = Panel
        };
        card.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        card.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 112));
        card.RowStyles.Add(new RowStyle(SizeType.AutoSize));
        card.RowStyles.Add(new RowStyle(SizeType.AutoSize));
        card.RowStyles.Add(new RowStyle(SizeType.AutoSize));
        RoundCorners(card, 16);
        return card;
    }

    private static Label LabelFor(string text, float size, Color color, bool bold = false) =>
        new() { Text = text, AutoSize = true, ForeColor = color, Font = new Font("Segoe UI", size, bold ? FontStyle.Bold : FontStyle.Regular) };

    private static Button MakeButton(string text, bool primary)
    {
        var button = new Button();
        StyleButton(button, text, primary);
        return button;
    }

    private static void StyleButton(Button button, string text, bool primary)
    {
        button.Text = text;
        button.FlatStyle = FlatStyle.Flat;
        button.FlatAppearance.BorderSize = 0;
        button.BackColor = primary ? Accent : Selected;
        button.ForeColor = primary ? Color.FromArgb(12, 39, 43) : Ink;
        // Lighter under the mouse and darker while pressed, so every button answers.
        button.FlatAppearance.MouseOverBackColor = primary ? Color.FromArgb(178, 244, 238) : Color.FromArgb(88, 60, 108);
        button.FlatAppearance.MouseDownBackColor = primary ? Color.FromArgb(104, 196, 190) : Color.FromArgb(54, 36, 68);
        button.Dock = DockStyle.Fill;
        button.MinimumSize = new Size(0, 36);
        button.Margin = new Padding(3, 3, 0, 3);
        button.Cursor = Cursors.Hand;
        RoundCorners(button, 10);
    }

    private static void RoundCorners(Control control, int radius)
    {
        void Update(object? sender, EventArgs e)
        {
            int diameter = Math.Min(radius * 2 * control.DeviceDpi / 96,
                Math.Min(control.ClientSize.Width, control.ClientSize.Height));
            if (diameter <= 0) return;
            int right = control.ClientSize.Width - diameter;
            int bottom = control.ClientSize.Height - diameter;
            using var path = new GraphicsPath();
            path.AddArc(0, 0, diameter, diameter, 180, 90);
            path.AddArc(right, 0, diameter, diameter, 270, 90);
            path.AddArc(right, bottom, diameter, diameter, 0, 90);
            path.AddArc(0, bottom, diameter, diameter, 90, 90);
            path.CloseFigure();
            var previous = control.Region;
            control.Region = new Region(path);
            previous?.Dispose();
        }
        control.SizeChanged += Update;
        Update(control, EventArgs.Empty);
    }

    private string? GamePath()
    {
        string value = folder.Text.Trim();
        if (value.Length == 0)
            return null;
        var exe = Path.Combine(value, GameExe);
        return File.Exists(exe) ? Path.GetFullPath(exe) : null;
    }

    internal static bool VictoryIsRunning()
    {
        foreach (var name in new[] { "victory", "darner" })
        {
            var active = Process.GetProcessesByName(name);
            foreach (var process in active)
                process.Dispose();
            if (active.Length != 0)
                return true;
        }
        return false;
    }

    private async Task UpdateTrainerAsync()
    {
        var game = GamePath();
        if (game is null || repo is null || trainerUpdatePending || launchPending)
            return;
        if (VictoryIsRunning())
        {
            trainerUpdateMessage = "Close Victory before updating ScriptHook VI.";
            RefreshStatus();
            return;
        }

        trainerUpdatePending = true;
        RefreshStatus();
        string log = Path.Combine(StateDir, "scripthook-update.log");
        try
        {
            Directory.CreateDirectory(StateDir);
            var start = new ProcessStartInfo("powershell.exe")
            {
                WorkingDirectory = repo, UseShellExecute = false, CreateNoWindow = true,
                RedirectStandardOutput = true, RedirectStandardError = true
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
            trainerUpdateMessage = installer.ExitCode == 0
                ? "ScriptHook VI is up to date. Press F4 in offline story mode."
                : "ScriptHook VI update failed. See scripthook-update.log in Open logs.";
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            trainerUpdateMessage = "Could not update ScriptHook VI. " + error.Message;
        }
        finally
        {
            trainerUpdatePending = false;
            if (!IsDisposed) RefreshStatus();
        }
    }

    private string? BuildProfile() => repo is null ? null :
        nvidia.Checked ? (NvidiaRunnerAvailable ? "release" : null) :
        (diagnostics.Checked ? new[] { "diag" } : new[] { "release", "diag" }).FirstOrDefault(p => File.Exists(Path.Combine(repo, "target", p, "victory.exe")));

    private void RefreshStatus()
    {
        foreach (var control in nvidiaOnlyControls)
            control.Enabled = nvidia.Checked;
        waterWave64.Visible = !nvidia.Checked;

        unifiedTuning.Enabled = nvidia.Checked && !memory.Checked;
        warmupRestart.Enabled = nvidia.Checked;
        string? game = GamePath();
        string? gameDirectory = game is null ? null : Path.GetDirectoryName(game);
        trainer.Enabled = !trainerUpdatePending && nvidia.Checked && gameDirectory is not null
            && File.Exists(Path.Combine(gameDirectory, "shvi", "shvi_core.dll"))
            && File.Exists(Path.Combine(gameDirectory, "shvi", "plugins", "trainer.asi"))
            && File.Exists(Path.Combine(gameDirectory, "shvi", "natives", "1794606036.json"));
        updateTrainer.Enabled = repo is not null && gameDirectory is not null && !trainerUpdatePending && !launchPending;
        trainerStatus.Text = trainerUpdatePending ? "Building the supported ScriptHook VI version…"
            : gameDirectory is null ? "Select your Xbox game folder on Home."
            : trainerUpdateMessage ?? (!nvidia.Checked ? "Build the Darner runner (Build-Victory.ps1) to use the trainer."
            : trainer.Enabled ? "Press F4 in offline story mode."
            : "Use Install / update ScriptHook VI to install the trainer.");
        shadowBoost.Enabled = !nvidia.Checked && !rays.Checked && !original.Checked;
        dlss.Enabled = nvidia.Checked && !original.Checked;
        frameGeneration.Enabled = dlss.Enabled && dlss.SelectedIndex > 0;
        bool ready = repo is not null && BuildProfile() is not null && GamePath() is not null;
        play.Enabled = ready && !launchPending && !trainerUpdatePending;
        prepareShaders.Enabled = shaderProcess is not null || (ready && nvidia.Checked && !launchPending && !trainerUpdatePending);
        if (launchPending)
            return;
        status.Text = repo is null ? "Place Omega VI Launcher inside the Omega VI checkout."
            : BuildProfile() is null ? diagnostics.Checked ? "Build the diagnostics executable to use the FPS HUD." : "Build Omega VI before launching."
            : GamePath() is null ? "Select the folder with the game executable."
            : nvidia.Checked ? "Darner runner ready. Press F1 in game."
            : rays.Checked ? "Ready. Ray tracing is experimental."
            : "Ready to launch.";
    }

    /// Processes of games or services with kernel anti-cheat (Easy Anti-Cheat,
    /// BattlEye, Riot Vanguard, FACEIT, Ricochet...). Victory maps a game's
    /// executable, patches it and feeds it input, which such anti-cheat can
    /// take for a cheat tool in another game: the owner was removed from
    /// Fortnite matches with "Easy Anti-Cheat error: Forbidden Tool" (30 Nov
    /// and 1 Dec 2026) while Victory test runs were open.
    internal static readonly string[] AntiCheatProcesses =
    [
        "FortniteClient-Win64-Shipping_EAC_EOS", "FortniteClient-Win64-Shipping_EAC", "FortniteClient-Win64-Shipping",
        "EasyAntiCheat", "EasyAntiCheat_EOS", "BEService", "BEService_x64", "vgc", "VALORANT-Win64-Shipping",
        "FACEIT", "faceitservice", "r5apex", "r5apex_dx12", "cod", "RainbowSix", "RainbowSix_BE",
    ];

    /// True when no anti-cheat protected game is running, or when the player
    /// chooses to start Victory anyway.
    private bool AntiCheatClear(bool shadersOnly)
    {
        string[] running = AntiCheatProcesses
            .Where(name => Process.GetProcessesByName(name).Length > 0)
            .ToArray();
        if (running.Length == 0)
            return true;
        string what = shadersOnly ? "Preparing shaders" : "Starting Victory";
        if (MessageBox.Show(this,
                $"An anti-cheat protected game or service is running ({string.Join(", ", running)}).\n\n" +
                $"{what} while it runs can get you removed from that game's matches " +
                "(\"Easy Anti-Cheat error: Forbidden Tool\"). Close that game first.\n\nStart anyway?",
                "Omega VI Launcher", MessageBoxButtons.YesNo, MessageBoxIcon.Warning, MessageBoxDefaultButton.Button2) == DialogResult.Yes)
            return true;
        (shadersOnly ? shaderStatus : status).Text = "Not started: close the anti-cheat protected game first.";
        return false;
    }

    private void Launch(bool shadersOnly = false)
    {
        var exe = GamePath();
        var build = BuildProfile();
        if (exe is null || build is null || repo is null || trainerUpdatePending || launchPending)
            return;

        if (VictoryIsRunning())
        {
            (shadersOnly ? shaderStatus : status).Text = "Victory is already running.";
            return;
        }

        if (!AntiCheatClear(shadersOnly))
            return;

        try
        {
            var selection = CurrentSettings() with { Folder = Path.GetDirectoryName(exe) };
            if (selection.Nvidia && selection.StreamlineFolder is { Length: > 0 } sdk
                && !File.Exists(Path.Combine(sdk, "sl.interposer.dll")))
            {
                (shadersOnly ? shaderStatus : status).Text = "Choose the Streamline folder containing sl.interposer.dll, or clear the field to use the default.";
                return;
            }
            SaveRendererSettings(forNvidiaLaunch: selection.Nvidia);
            SaveSettings(selection);
            bool showConsole = selection.ShowPowerShell && !shadersOnly;
            var start = new ProcessStartInfo("powershell.exe")
            {
                WorkingDirectory = repo, UseShellExecute = showConsole, CreateNoWindow = !showConsole,
                RedirectStandardOutput = !showConsole, RedirectStandardError = !showConsole
            };
            string[] arguments = ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned",
                "-File", Path.Combine(repo, "scripts", "play.ps1"), "-Exe", exe,
                "-Console", selection.SeriesX ? "series-x" : "series-s", "-Build", build];
            foreach (string argument in arguments)
                start.ArgumentList.Add(argument);
            if (selection.CacheFolder is { Length: > 0 } cache)
            {
                start.ArgumentList.Add("-CacheDirectory");
                start.ArgumentList.Add(cache);
            }
            if (selection.Nvidia)
            {
                if (selection.StreamlineFolder is { Length: > 0 } sdkPath)
                {
                    start.ArgumentList.Add("-StreamlineDirectory");
                    start.ArgumentList.Add(sdkPath);
                }
                start.ArgumentList.Add("-Nvidia");
                if (selection.UnifiedTuning && unifiedTuning.Enabled) start.ArgumentList.Add("-UnifiedTuning");
                if (selection.Trainer && trainer.Enabled) start.ArgumentList.Add("-Trainer");
                start.ArgumentList.Add("-Runner");
                start.ArgumentList.Add(UsesDarner(selection) ? "darner" : "classic");
                if (UsesDarner(selection) && selection.WindowTitleStats) start.ArgumentList.Add("-WindowTitleStats");
                if (!UsesDarner(selection) && selection.WarmupRestart && !shadersOnly) start.ArgumentList.Add("-WarmupRestart");
                start.ArgumentList.Add("-Dlss");
                start.ArgumentList.Add(selection.Dlss!);
                start.ArgumentList.Add("-FrameGeneration");
                start.ArgumentList.Add(selection.FrameGeneration.ToString(System.Globalization.CultureInfo.InvariantCulture));
            }
            else if (selection.WaterWave64)
                start.ArgumentList.Add("-WaterWave64");
            if (selection.RayTracing)
                start.ArgumentList.Add("-RayTracing");
            if (selection.OriginalGraphics) start.ArgumentList.Add("-OriginalGraphics");
            if (selection.ShadowBoost && shadowBoost.Enabled) start.ArgumentList.Add("-ShadowBoost");
            if (selection.LowMemory) start.ArgumentList.Add("-LowMemory");
            if (selection.Diagnostics) start.ArgumentList.Add("-PerformanceLog");
            if (selection.AudioTrace) start.ArgumentList.Add("-AudioTrace");
            if (selection.FrameLimit is not null)
            {
                start.ArgumentList.Add("-FrameLimit");
                start.ArgumentList.Add(selection.FrameLimit);
            }
            UseLocalData(start);
            if (shadersOnly)
            {
                start.ArgumentList.Add("-PrepareShadersOnly");
                _ = TrackShaderPreparation(start);
            }
            else
            {
                AddResourceLimits(start.ArgumentList, selection);
                string? warmup = UsesDarner(selection) ? NewRunnerNotice() : null;
                TrackRun(start);
                if (warmup is not null)
                {
                    status.Text = warmup;
                    ShowToast(warmup);
                }
            }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            (shadersOnly ? shaderStatus : status).Text = "Could not start Victory. " + e.Message;
        }
    }

    private async void TrackRun(ProcessStartInfo start)
    {
        launchPending = true;
        RefreshStatus();
        status.Text = "Starting Omega VI…";
        try
        {
            int exitCode;
            if (start.RedirectStandardOutput)
            {
                using var stdout = new FileStream(Path.Combine(StateDir, "game-stdout.log"), FileMode.Create, FileAccess.Write, FileShare.Read);
                using var stderr = new FileStream(Path.Combine(StateDir, "game-stderr.log"), FileMode.Create, FileAccess.Write, FileShare.Read);
                using var run = Process.Start(start) ?? throw new IOException("Could not start PowerShell.");
                await Task.WhenAll(run.StandardOutput.BaseStream.CopyToAsync(stdout),
                    run.StandardError.BaseStream.CopyToAsync(stderr), run.WaitForExitAsync());
                exitCode = run.ExitCode;
            }
            else
            {
                using var run = Process.Start(start) ?? throw new IOException("Could not start PowerShell.");
                await run.WaitForExitAsync();
                exitCode = run.ExitCode;
            }
            launchPending = false;
            RefreshStatus();
            status.Text = exitCode == 0 ? "Victory exited."
                : start.RedirectStandardError ? $"Victory exited with code {exitCode}. See game-stderr.log in Open logs."
                : $"Victory exited with code {exitCode}. NVIDIA session logs are in Local AppData under victory/logs.";
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            launchPending = false;
            RefreshStatus();
            status.Text = "Could not start Victory. " + e.Message;
        }
    }

    internal static string? FindCheckout()
    {
        for (var dir = new DirectoryInfo(AppContext.BaseDirectory); dir is not null; dir = dir.Parent)
            if (File.Exists(Path.Combine(dir.FullName, "scripts", "play.ps1")))
                return dir.FullName;
        return null;
    }

    private string? LocalRoot()
    {
        string? root = repo is null ? null : Directory.GetParent(repo)?.FullName;
        return new[] { Environment.CurrentDirectory, root }.FirstOrDefault(path =>
            path is not null && File.Exists(Path.Combine(path, "data", "last-game-executable.txt")));
    }

    private string? FindLocalGame()
    {
        var root = LocalRoot();
        try
        {
            var current = Path.Combine(OmegaPaths.Root, "data", "last-game-executable.txt");
            if (File.Exists(current))
                return Path.GetDirectoryName(File.ReadAllText(current).Trim());
            return root is null ? null : Path.GetDirectoryName(
                File.ReadAllText(Path.Combine(root, "data", "last-game-executable.txt")).Trim());
        }
        catch (IOException) { return null; }
    }

    private void UseLocalData(ProcessStartInfo start)
    {
        var root = LocalRoot();
        if (root is null)
            return;
        start.ArgumentList.Add("-LegacyRoot");
        start.ArgumentList.Add(root);
    }

    internal static Settings ReadSettings()
    {
        Settings defaults = new(Nvidia: DarnerInstalled);
        try
        {
            return File.Exists(StateFile)
                ? JsonSerializer.Deserialize<Settings>(File.ReadAllText(StateFile)) ?? defaults
                : defaults;
        }
        catch (IOException) { return defaults; }
        catch (UnauthorizedAccessException) { return defaults; }
        catch (JsonException) { return defaults; }
    }

    private Settings CurrentSettings() => new(
        folder.Text.Trim(), profile.SelectedIndex == 1, rays.Checked,
        original.Checked, memory.Checked, diagnostics.Checked, shadowBoost.Checked,
        FrameLimits[frameLimit.SelectedIndex], audioTrace.Checked, nvidia.Checked,
        DlssModes[dlss.SelectedIndex], FrameMultipliers[frameGeneration.SelectedIndex],
        unifiedTuning.Checked, trainer.Checked, waterWave64.Checked, showPowerShell.Checked,
        cacheFolder.Text.Trim(), streamlineFolder.Text.Trim(), warmupRestart.Checked, lastSaved.DarnerRunner,
        lastSaved.WindowTitleStats, CpuLimits[cpuLimit.SelectedIndex], RamLimits[ramLimit.SelectedIndex]);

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

    private void SaveSettings(Settings selection)
    {
        Directory.CreateDirectory(StateDir);
        var pending = Path.Combine(StateDir, $"settings.{Guid.NewGuid():N}.tmp");
        try
        {
            File.WriteAllText(pending, JsonSerializer.Serialize(selection));
            File.Move(pending, StateFile, overwrite: true);
            lastSaved = selection;
        }
        finally
        {
            if (File.Exists(pending))
                File.Delete(pending);
        }
    }

    protected override void OnFormClosing(FormClosingEventArgs e)
    {
        base.OnFormClosing(e);
        if (e.Cancel)
            return;

        var selection = CurrentSettings();
        try
        {
            SaveRendererSettings();
            if (selection != lastSaved)
                SaveSettings(selection);
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            MessageBox.Show(this, $"Could not save launcher settings. {error.Message}",
                Text, MessageBoxButtons.OK, MessageBoxIcon.Warning);
        }
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing)
        {
            rendererSync.Dispose();
            toastTimer.Dispose();
            logo.Dispose();
        }
        base.Dispose(disposing);
    }

    internal sealed record Settings(string? Folder = null, bool SeriesX = false, bool RayTracing = false,
        bool OriginalGraphics = false, bool LowMemory = false, bool Diagnostics = false, bool ShadowBoost = false,
        string? FrameLimit = null, bool AudioTrace = false, bool Nvidia = false, string? Dlss = null,
        int FrameGeneration = 0, bool UnifiedTuning = true, bool Trainer = false,
        bool WaterWave64 = false, bool ShowPowerShell = false, string? CacheFolder = null,
        string? StreamlineFolder = null, bool WarmupRestart = true, bool DarnerRunner = true,
        bool WindowTitleStats = false, string CpuLimit = "", string RamLimit = "");
}
