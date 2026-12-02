using System.Diagnostics;
using System.Drawing.Drawing2D;

namespace OmegaLauncher;

/// The window's frame: a side rail of pages (Home, NVIDIA, Mods, System,
/// About) with a badge on System when a check fails, short notices at the
/// bottom, and the About page with the credits. The side rail and the
/// launcher-wide notices were inspired by the Leila launcher by tshado
/// (https://github.com/tshadofr/Leila); the code and look are Omega's own.
internal sealed partial class Launcher
{
    private const int HomePage = 0, NvidiaPage = 1, ModsPage = 2, SystemPage = 3, AboutPage = 4;
    internal const string LeilaUrl = "https://github.com/tshadofr/Leila";
    private Action<int>? showPage;
    private Panel? rail;
    private int systemBadge;
    private readonly Label toast = new();
    private readonly System.Windows.Forms.Timer toastTimer = new() { Interval = 3500 };

    private static readonly string IconFont =
        new System.Drawing.Text.InstalledFontCollection().Families.Any(f => f.Name == "Segoe Fluent Icons")
            ? "Segoe Fluent Icons" : "Segoe MDL2 Assets";

    private Control Shell(params (string Name, string Glyph, Control Page)[] tabs)
    {
        var pages = new Panel { Dock = DockStyle.Fill };
        var side = new Panel { Dock = DockStyle.Left, Width = 92, BackColor = Color.FromArgb(28, 21, 40), Padding = new Padding(8, 12, 8, 12) };
        rail = side;
        var buttons = new RailButton[tabs.Length];
        var mark = new PictureBox { Image = logo, SizeMode = PictureBoxSizeMode.Zoom, Dock = DockStyle.Top, Height = 54, Margin = Padding.Empty };
        mark.Cursor = Cursors.Hand;
        mark.Click += (_, _) => Select(AboutPage);
        var list = new FlowLayoutPanel { Dock = DockStyle.Fill, FlowDirection = FlowDirection.TopDown, WrapContents = false, Padding = new Padding(0, 14, 0, 0) };
        for (int index = 0; index < tabs.Length; index++)
        {
            int tab = index;
            var (name, glyph, page) = tabs[index];
            pages.Controls.Add(page);
            var button = buttons[index] = new RailButton(name, glyph) { Margin = new Padding(0, 0, 0, 6) };
            if (index == SystemPage) button.Badge = () => systemBadge;
            button.Click += (_, _) => Select(tab);
            list.Controls.Add(button);
        }
        side.Controls.Add(list);
        side.Controls.Add(mark);
        side.Paint += (_, e) =>
        {
            using var line = new Pen(Outline);
            e.Graphics.DrawLine(line, side.Width - 1, 0, side.Width - 1, side.Height);
        };

        void Select(int selected)
        {
            pages.SuspendLayout();
            for (int index = 0; index < tabs.Length; index++)
            {
                tabs[index].Page.Visible = index == selected;
                buttons[index].Active = index == selected;
            }
            pages.ResumeLayout();
            if (selected == SystemPage && lastChecks.Count == 0)
                _ = RunChecksAsync();
        }

        showPage = Select;
        Select(HomePage);

        toast.AutoSize = true;
        toast.Visible = false;
        toast.BackColor = Selected;
        toast.ForeColor = Ink;
        toast.Padding = new Padding(14, 8, 14, 8);
        toast.Font = new Font("Segoe UI", 9.5f);
        toastTimer.Tick += (_, _) => { toastTimer.Stop(); toast.Visible = false; };

        var frame = new Panel { Dock = DockStyle.Fill };
        frame.Controls.Add(toast);
        frame.Controls.Add(pages);
        frame.Controls.Add(side);
        frame.Resize += (_, _) => PlaceToast();
        return frame;
    }

    private void PlaceToast()
    {
        if (toast.Parent is not { } parent) return;
        int left = (rail?.Width ?? 0) + (parent.ClientSize.Width - (rail?.Width ?? 0) - toast.Width) / 2;
        toast.Location = new Point(Math.Max(0, left), parent.ClientSize.Height - toast.Height - 14);
    }

    /// A short notice at the bottom of the window that goes away by itself.
    private void ShowToast(string text)
    {
        if (IsDisposed) return;
        toast.Text = text;
        toast.Visible = true;
        PlaceToast();
        RoundCorners(toast, 10);
        toast.BringToFront();
        toastTimer.Stop();
        toastTimer.Start();
    }

    private Control AboutPanel()
    {
        var stack = PageStack();
        var hero = new TableLayoutPanel { Dock = DockStyle.Top, AutoSize = true, ColumnCount = 2 };
        hero.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 80));
        hero.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        hero.Controls.Add(new PictureBox { Image = logo, SizeMode = PictureBoxSizeMode.Zoom, Dock = DockStyle.Fill, Height = 68, Margin = new Padding(0, 4, 12, 8) }, 0, 0);
        var names = new FlowLayoutPanel { FlowDirection = FlowDirection.TopDown, WrapContents = false, AutoSize = true, Dock = DockStyle.Top, Padding = new Padding(0, 8, 0, 0) };
        names.Controls.Add(LabelFor("Omega VI Launcher", 20, Ink, bold: true));
        names.Controls.Add(LabelFor(VersionText(), 9, Muted));
        hero.Controls.Add(names, 1, 0);
        stack.Controls.Add(hero);

        var about = RendererCard(stack, "About");
        AddParagraph(about, "Omega VI runs your own copy of the game on a Windows PC. It does not include the game or any of its files. "
            + "Omega VI is free software under the GNU General Public License, version 3 or later.");

        var credits = RendererCard(stack, "Launcher credits");
        AddParagraph(credits, "The side rail, the System check with its one-click fixes, the Home status card and these credits were inspired by "
            + "Leila, the launcher by tshado (GPL-3.0). They were written for Omega after studying Leila v1.0.0; no Leila code is included.");
        AddLink(credits, "Leila on GitHub", LeilaUrl);
        AddParagraph(credits, "The game runner, the NVIDIA runner and the trainer stand on VIctory, Foxhound, ScriptHook VI, NVIDIA Streamline "
            + "and the other projects listed under Credits in the README.");
        AddLink(credits, "Full credits in the README", "https://github.com/NitricAcidDev/Omega-VI#credits");

        var help = RendererCard(stack, "Reporting a problem");
        AddParagraph(help, "Open System, select Copy system report, and paste it with the newest log from Game logs.");
        var system = MakeButton("Open System check", false);
        system.Dock = DockStyle.None;
        system.AutoSize = true;
        system.Padding = new Padding(10, 0, 10, 0);
        system.Anchor = AnchorStyles.Left;
        system.Click += (_, _) => showPage?.Invoke(SystemPage);
        help.Controls.Add(system, 0, help.RowCount++);
        return new DarkPage(stack);
    }

    private static void AddParagraph(TableLayoutPanel card, string text)
    {
        var label = LabelFor(text, 9.5f, Muted);
        label.Margin = new Padding(3, 4, 3, 4);
        card.Controls.Add(label, 0, card.RowCount++);
        card.SetColumnSpan(label, 2);
        WrapLabel(label, card);
    }

    private void AddLink(TableLayoutPanel card, string text, string url)
    {
        var link = new LinkLabel
        {
            Text = text, AutoSize = true, LinkColor = Accent, ActiveLinkColor = Ink, VisitedLinkColor = Accent,
            Font = new Font("Segoe UI", 9.5f), Margin = new Padding(3, 0, 3, 8)
        };
        link.LinkClicked += (_, _) => OpenUrl(url);
        card.Controls.Add(link, 0, card.RowCount++);
        card.SetColumnSpan(link, 2);
    }

    /// When the NVIDIA runner about to start is a build this launcher has not
    /// started before, a line saying the runner restarts once by itself (its
    /// warm-up: a new build's first run otherwise stays at about 14 FPS). The
    /// runner keeps its own mark per build, so this only explains what follows.
    internal static string? NewRunnerNotice(bool frameGeneration)
    {
        string exe = Path.Combine(NvidiaRunnerDir, "victory.exe");
        string record = Path.Combine(StateDir, "runner-launched.txt");
        try
        {
            string hash;
            using (var stream = File.OpenRead(exe))
                hash = Convert.ToHexString(System.Security.Cryptography.SHA256.HashData(stream));
            string? previous = File.Exists(record) ? File.ReadAllText(record).Trim() : null;
            if (previous == hash)
                return null;
            Directory.CreateDirectory(StateDir);
            File.WriteAllText(record, hash);
            if (previous is null)
                return null;
            return frameGeneration
                ? "New runner build: the game restarts once by itself 10 seconds after it loads into the world, so it runs at full speed."
                : "New runner build started. If it stays near 14 FPS, close the game and press Launch again.";
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return null; }
    }

    private void BrowseForGame()
    {
        using var dialog = new FolderBrowserDialog
        {
            Description = "Choose the folder containing " + GameExe,
            UseDescriptionForTitle = true,
            SelectedPath = Directory.Exists(folder.Text) ? folder.Text : ""
        };
        if (dialog.ShowDialog(this) == DialogResult.OK)
        {
            folder.Text = dialog.SelectedPath;
            ShowToast(GamePath() is null ? $"{GameExe} is not in that folder." : "Game folder set.");
            _ = RunChecksAsync();
        }
    }

    /// A page button of the side rail: an icon over its name, a bar at the left
    /// when its page is open, lighter under the mouse, and an optional count.
    private sealed class RailButton : Control
    {
        private readonly string glyph;
        private bool active, hover;
        [System.ComponentModel.DesignerSerializationVisibility(System.ComponentModel.DesignerSerializationVisibility.Hidden)]
        public Func<int>? Badge { get; set; }

        public RailButton(string name, string glyph)
        {
            this.glyph = glyph;
            Text = name;
            AccessibleName = name;
            AccessibleRole = AccessibleRole.PageTab;
            Size = new Size(76, 62);
            Cursor = Cursors.Hand;
            TabStop = true;
            SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.UserPaint | ControlStyles.Selectable, true);
        }

        [System.ComponentModel.DesignerSerializationVisibility(System.ComponentModel.DesignerSerializationVisibility.Hidden)]
        public bool Active
        {
            get => active;
            set { active = value; Invalidate(); }
        }

        protected override void OnMouseEnter(EventArgs e) { base.OnMouseEnter(e); hover = true; Invalidate(); }
        protected override void OnMouseLeave(EventArgs e) { base.OnMouseLeave(e); hover = false; Invalidate(); }
        protected override void OnGotFocus(EventArgs e) { base.OnGotFocus(e); Invalidate(); }
        protected override void OnLostFocus(EventArgs e) { base.OnLostFocus(e); Invalidate(); }

        protected override bool IsInputKey(Keys keyData) => keyData is Keys.Enter or Keys.Space || base.IsInputKey(keyData);

        protected override void OnKeyDown(KeyEventArgs e)
        {
            base.OnKeyDown(e);
            if (e.KeyCode is Keys.Enter or Keys.Space) OnClick(EventArgs.Empty);
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            var g = e.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.Clear(Parent?.BackColor ?? BackColor);
            float scale = DeviceDpi / 96f;
            var box = new Rectangle(0, 0, Width - 1, Height - 1);
            if (active || hover)
            {
                using var path = Rounded(box, (int)(12 * scale));
                using var fill = new SolidBrush(active ? Selected : Color.FromArgb(44, 34, 62));
                g.FillPath(fill, path);
            }
            if (active)
            {
                using var bar = new SolidBrush(Accent);
                g.FillRectangle(bar, 0, Height / 2 - 12 * scale, 3 * scale, 24 * scale);
            }
            if (Focused && ShowFocusCues)
            {
                using var path = Rounded(box, (int)(12 * scale));
                using var ring = new Pen(Accent);
                g.DrawPath(ring, path);
            }
            Color color = active ? Accent : hover ? Ink : Muted;
            using (var icon = new Font(IconFont, 15f))
                TextRenderer.DrawText(g, glyph, icon, new Rectangle(0, (int)(8 * scale), Width, (int)(28 * scale)), color,
                    TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPadding);
            using (var label = new Font("Segoe UI", 8.5f, active ? FontStyle.Bold : FontStyle.Regular))
                TextRenderer.DrawText(g, Text, label, new Rectangle(0, (int)(38 * scale), Width, (int)(18 * scale)), active ? Ink : Muted,
                    TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPrefix);
            int count = Badge?.Invoke() ?? 0;
            if (count > 0)
            {
                int d = (int)(17 * scale);
                var dot = new Rectangle(Width / 2 + (int)(6 * scale), (int)(5 * scale), d, d);
                using var fill = new SolidBrush(Bad);
                g.FillEllipse(fill, dot);
                using var small = new Font("Segoe UI", 7.5f, FontStyle.Bold);
                TextRenderer.DrawText(g, count > 9 ? "9+" : count.ToString(), small, dot, Color.White,
                    TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPadding);
            }
        }

        private static GraphicsPath Rounded(Rectangle r, int radius)
        {
            int d = Math.Max(1, radius * 2);
            var path = new GraphicsPath();
            path.AddArc(r.X, r.Y, d, d, 180, 90);
            path.AddArc(r.Right - d, r.Y, d, d, 270, 90);
            path.AddArc(r.Right - d, r.Bottom - d, d, d, 0, 90);
            path.AddArc(r.X, r.Bottom - d, d, d, 90, 90);
            path.CloseFigure();
            return path;
        }
    }
}
