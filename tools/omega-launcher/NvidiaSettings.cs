namespace OmegaLauncher;

internal sealed partial class Launcher
{
    private const string WaterLightKey = "VICTORY_WATER_LIGHT";
    private const string DecalsKey = "VICTORY_LEAVE_OUT";
    private const string HeatHaze = "731a39171b568298";
    private const string SkipBoth = "02384a60fda6f2d0," + HeatHaze;
    private static readonly string RendererFile = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "victory", "victory-settings.txt");
    private readonly System.Windows.Forms.Timer rendererSync = new() { Interval = 1000 };
    private readonly List<Control> nvidiaOnlyControls = [];
    private readonly List<RendererBinding> rendererBindings = [];
    private Dictionary<string, string> rendererFileValues = new(StringComparer.Ordinal);
    private bool migrateWaterLight;

    private Control NvidiaPanel()
    {
        var scroll = new Panel { Dock = DockStyle.Fill, AutoScroll = true, Padding = new Padding(28, 16, 28, 20) };
        var stack = new TableLayoutPanel
        {
            Dock = DockStyle.Top, AutoSize = true, AutoSizeMode = AutoSizeMode.GrowAndShrink, ColumnCount = 1
        };
        stack.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        scroll.Controls.Add(stack);
        stack.Controls.Add(LabelFor("NVIDIA renderer", 20, Ink, bold: true));
        stack.Controls.Add(LabelFor("Applies at launch. F1 changes appear here while you play.", 10, Muted));

        var display = RendererCard(stack, "Display and upscaling");
        AddRendererChoice(display, "Frame limit", "VICTORY_MENU_FPS", frameLimit,
            [("", "Game default"), ("15", "15 FPS"), ("30", "30 FPS"), ("60", "60 FPS"), ("120", "120 FPS"), ("1000", "Unlimited")],
            nvidiaOnly: false);
        AddRendererChoice(display, "DLSS", "VICTORY_MENU_DLSS", dlss,
            [("off", "Off"), ("dlaa", "DLAA"), ("quality", "Quality"), ("balanced", "Balanced"), ("performance", "Performance")]);
        AddRendererChoice(display, "Frame generation", "VICTORY_MENU_FRAMEGEN", frameGeneration,
            [("0", "Off"), ("2", "2x"), ("3", "3x"), ("4", "4x"), ("5", "5x"), ("6", "6x")]);
        AddRendererChoice(display, "Frame generation type", "VICTORY_MENU_FG_TYPE", new ComboBox(),
            [("dlss", "DLSS"), ("auto", "Auto"), ("fsr", "FSR 3")]);
        AddRendererChoice(display, "DLSS model", "VICTORY_DLSS_PRESET", new ComboBox(),
            [("", "Default"), ("k", "K"), ("j", "J"), ("m", "M"), ("l", "L")], defaultIndex: 0);
        AddRendererChoice(display, "Series X resolution", "VICTORY_MENU_RES", new ComboBox(),
            [("1440", "2560 x 1440"), ("1080to1440", "1080p upscaled to 1440p"), ("4k", "3840 x 2160")], defaultIndex: 0);
        AddRendererToggle(display, "Borderless fullscreen", "VICTORY_FULLSCREEN");
        AddRendererToggle(display, "FPS counter", "VICTORY_FPS_LINE", defaultOn: true, off: "0");
        AddRendererToggle(display, "Game keyboard", "VICTORY_GAME_KEYBOARD", defaultOn: true, on: "", off: "0");
        AddRendererToggle(display, "Mouse capture", "VICTORY_MOUSE_CAPTURE");
        AddRendererToggle(display, "English keyboard layout", "VICTORY_IME_ENGLISH");

        var graphics = RendererCard(stack, "Lighting and materials");
        AddRendererChoice(graphics, "Water Light", WaterLightKey, new ComboBox(),
            [("", "Off"), ("base", "Transmission Only"), ("1", "Both Passes")], defaultIndex: 0);
        AddRendererToggle(graphics, "Water Wave64", "VICTORY_OMEGA_WATER_WAVE64", defaultOn: true, off: "0");
        AddRendererChoice(graphics, "Heat Haze and Decal Defrag", DecalsKey, new ComboBox(),
            [(SkipBoth, "Left Out"), (HeatHaze, "Decals Only"), ("", "Run Both")], defaultIndex: 0);
        AddRendererChoice(graphics, "Light estimate", "VICTORY_AMBIENT", new ComboBox(),
            [("0.8", "0.8"), ("1", "1.0"), ("0.5", "0.5"), ("", "Off")], defaultIndex: 0);
        AddRendererToggle(graphics, "Reflection estimate", "VICTORY_AMBIENT_SPECULAR", defaultOn: true);
        AddRendererChoice(graphics, "Fog cap", "VICTORY_AMBIENT_AIR", new ComboBox(),
            [("1.5", "1.5"), ("1", "1.0"), ("2", "2.0"), ("", "None")], defaultIndex: 0);

        var tuning = RendererCard(stack, "Performance tuning");
        unifiedTuning.Text = "Unified tuning";
        unifiedTuning.AutoSize = true;
        unifiedTuning.AccessibleDescription = "Uses six graphics recording workers and up to 1 GiB of Resizable BAR upload memory.";
        tuning.Controls.Add(unifiedTuning, 0, tuning.RowCount++);
        tuning.SetColumnSpan(unifiedTuning, 2);
        AddRendererToggle(tuning, "Early depth test", "VICTORY_EARLY_DEPTH", defaultOn: true);
        AddRendererToggle(tuning, "Skip big copy-backs", "VICTORY_WC_NO_BACK", defaultOn: true);
        AddRendererToggle(tuning, "Soft views", "VICTORY_SOFT_VIEWS", defaultOn: true, on: "copies");
        AddRendererToggle(tuning, "Texture no wait", "VICTORY_TEXTURE_NO_WAIT", defaultOn: true);
        AddRendererStages(tuning, "Relay", "VICTORY_RELAY");
        AddRendererStages(tuning, "Card steps", "VICTORY_CARD_STEPS");
        AddRendererStages(tuning, "Indirect batch", "VICTORY_INDIRECT_BATCH");
        AddRendererChoice(tuning, "Card compares from", "VICTORY_CARD_BUFFERS_MIN_KB", new ComboBox(),
            [("64", "64 KiB"), ("1024", "1024 KiB")], defaultIndex: 0);
        AddRendererToggle(tuning, "Constants heap in place", "VICTORY_PORT_CONSTANTS");
        AddRendererToggle(tuning, "Thin lists", "VICTORY_THIN", defaultOn: true);
        AddRendererToggle(tuning, "Join submissions", "VICTORY_JOIN_PARTS", defaultOn: true, on: "8");
        AddRendererToggle(tuning, "Async submit", "VICTORY_ASYNC_SUBMIT");
        return scroll;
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
        AddRendererChoice(card, label, key, new ComboBox(), [(off, "Off"), (on, "On")], defaultIndex: defaultOn ? 1 : 0);

    private void AddRendererStages(TableLayoutPanel card, string label, string key) =>
        AddRendererChoice(card, label, key, new ComboBox(), [("2", "2"), ("1", "1"), ("0", "Off")], defaultIndex: 0);

    private void AddRendererChoice(TableLayoutPanel card, string label, string key, ComboBox field,
        (string Value, string Label)[] choices, bool nvidiaOnly = true, int defaultIndex = -1)
    {
        int row = card.RowCount++;
        var caption = LabelFor(label, 10, Ink);
        caption.Anchor = AnchorStyles.Left;
        card.Controls.Add(caption, 0, row);
        field.AccessibleName = label;
        StyleChoice(field);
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

    private void InitializeRendererSync(bool oldWaterLight)
    {
        rendererBindings.Add(new("VICTORY_MENU_CONSOLE", () => profile.SelectedIndex == 1 ? "series-x" : "series-s",
            value => profile.SelectedIndex = value == "series-x" ? 1 : 0));
        rendererBindings.Add(new("VICTORY_BVH_BUILDER", () => rays.Checked ? "1" : "", value => rays.Checked = value == "1"));
        rendererBindings.Add(new("VICTORY_PANEL", () => diagnostics.Checked ? "1" : "0", value => diagnostics.Checked = value == "1"));
        foreach (var binding in rendererBindings)
            binding.Default = binding.Baseline = binding.Get();
        RefreshRendererSettings();

        if (oldWaterLight && !rendererFileValues.ContainsKey(WaterLightKey))
        {
            rendererBindings.Single(binding => binding.Key == WaterLightKey).Set("1");
            migrateWaterLight = true;
        }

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

    private static Dictionary<string, string> ReadRendererSettings()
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

    private void SaveRendererSettings()
    {
        var changes = rendererBindings.Where(binding => binding.Get() != binding.Baseline).ToArray();
        if (changes.Length == 0 && !migrateWaterLight)
            return;

        var values = ReadRendererSettings();
        foreach (var binding in changes)
            values[binding.Key] = binding.Get();

        Directory.CreateDirectory(Path.GetDirectoryName(RendererFile)!);
        string pending = RendererFile + "." + Guid.NewGuid().ToString("N") + ".tmp";
        try
        {
            File.WriteAllLines(pending, values.Select(setting => $"{setting.Key}={setting.Value}")
                .Prepend("# Shared by Omega Launcher and the F1 menu."));
            File.Move(pending, RendererFile, overwrite: true);
        }
        finally { File.Delete(pending); }

        foreach (var binding in changes) binding.Baseline = binding.Get();
        migrateWaterLight = false;
        RefreshRendererSettings();
    }

    private sealed record RendererBinding(string Key, Func<string> Get, Action<string> Set)
    {
        public string Default { get; set; } = "";
        public string Baseline { get; set; } = "";
    }
}
