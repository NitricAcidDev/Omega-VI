using System.ComponentModel;
using System.Runtime.InteropServices;

namespace OmegaLauncher;

internal sealed partial class Launcher
{
    private static readonly Color Outline = Color.FromArgb(89, 70, 109);

    protected override CreateParams CreateParams
    {
        get
        {
            const int WsExComposited = 0x02000000;
            var parameters = base.CreateParams;
            // Paint child windows together so the new tab never shows partially drawn controls.
            parameters.ExStyle |= WsExComposited;
            return parameters;
        }
    }

    protected override void OnHandleCreated(EventArgs e)
    {
        base.OnHandleCreated(e);
        SetCaptionAttribute(20, 1); // Immersive dark mode
        SetCaptionAttribute(34, ColorTranslator.ToWin32(Outline));
        SetCaptionAttribute(35, ColorTranslator.ToWin32(Selected));
        SetCaptionAttribute(36, ColorTranslator.ToWin32(Ink));
    }

    private void SetCaptionAttribute(int attribute, int value) =>
        DwmSetWindowAttribute(Handle, attribute, ref value, sizeof(int));

    [DllImport("dwmapi.dll")]
    private static extern int DwmSetWindowAttribute(IntPtr window, int attribute, ref int value, int size);

    private static TableLayoutPanel PageStack()
    {
        var stack = new TableLayoutPanel
        {
            AutoSize = true, AutoSizeMode = AutoSizeMode.GrowAndShrink,
            ColumnCount = 1, Padding = new Padding(28, 16, 28, 20)
        };
        stack.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        return stack;
    }

    private static void WrapLabel(Label label, Control parent)
    {
        void Fit(object? sender, EventArgs e) =>
            label.MaximumSize = new Size(Math.Max(1, parent.ClientSize.Width - parent.Padding.Horizontal - label.Margin.Horizontal), 0);
        parent.SizeChanged += Fit;
        Fit(null, EventArgs.Empty);
    }

    private sealed class DarkChoice : Button
    {
        private readonly ContextMenuStrip menu = new()
        {
            ShowImageMargin = false, ShowCheckMargin = false,
            BackColor = Input, ForeColor = Ink,
            Renderer = new ToolStripProfessionalRenderer(new ChoiceColors()) { RoundedEdges = false }
        };
        private int selectedIndex = -1;
        public List<string> Items { get; } = [];
        public event EventHandler? SelectedIndexChanged;

        public DarkChoice()
        {
            FlatStyle = FlatStyle.Flat;
            AccessibleRole = AccessibleRole.ComboBox;
            Cursor = Cursors.Hand;
            FitHeight();
        }

        [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
        public int SelectedIndex
        {
            get => selectedIndex;
            set
            {
                if (value == selectedIndex) return;
                if (value < 0 || value >= Items.Count) throw new ArgumentOutOfRangeException(nameof(value));
                selectedIndex = value;
                Text = Items[value];
                Invalidate();
                SelectedIndexChanged?.Invoke(this, EventArgs.Empty);
            }
        }

        protected override void OnFontChanged(EventArgs e)
        {
            base.OnFontChanged(e);
            FitHeight();
        }

        protected override void OnDpiChangedAfterParent(EventArgs e)
        {
            base.OnDpiChangedAfterParent(e);
            FitHeight();
        }

        private void FitHeight()
        {
            int height = Font.Height + 10 * DeviceDpi / 96;
            MinimumSize = new Size(0, height);
            MaximumSize = new Size(0, height);
            Height = height;
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            int scale = DeviceDpi;
            int inset = 8 * scale / 96;
            int arrowArea = 24 * scale / 96;
            var bounds = ClientRectangle;
            if (bounds.Width <= 1 || bounds.Height <= 1) return;
            e.Graphics.Clear(Input);
            using var outline = new Pen(Focused ? Accent : Outline);
            using var arrow = new Pen(Enabled ? Muted : Outline, Math.Max(1f, 1.2f * scale / 96));
            e.Graphics.DrawRectangle(outline, 0, 0, bounds.Width - 1, bounds.Height - 1);
            int x = bounds.Right - arrowArea / 2;
            int y = bounds.Height / 2;
            int half = 4 * scale / 96;
            e.Graphics.DrawLines(arrow, [new Point(x - half, y - 2), new Point(x, y + 2), new Point(x + half, y - 2)]);
            TextRenderer.DrawText(e.Graphics, Text, Font,
                new Rectangle(inset, 0, Math.Max(0, bounds.Width - arrowArea - inset), bounds.Height),
                Enabled ? Ink : Muted, TextFormatFlags.SingleLine | TextFormatFlags.VerticalCenter |
                TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix);
        }

        protected override void OnGotFocus(EventArgs e)
        {
            base.OnGotFocus(e);
            Invalidate();
        }

        protected override void OnLostFocus(EventArgs e)
        {
            base.OnLostFocus(e);
            Invalidate();
        }

        protected override void OnClick(EventArgs e)
        {
            base.OnClick(e);
            if (!Enabled || Items.Count == 0 || menu.Visible) return;
            while (menu.Items.Count != 0)
                menu.Items[0].Dispose();
            menu.Font = Font;
            menu.MinimumSize = new Size(Width, 0);
            for (int i = 0; i < Items.Count; i++)
            {
                int index = i;
                var item = new ToolStripMenuItem(Items[i])
                {
                    ForeColor = Ink, AutoToolTip = false, AutoSize = false,
                    Size = new Size(Math.Max(Width - 4, TextRenderer.MeasureText(Items[i], Font).Width + 24), Font.Height + 8)
                };
                item.Click += (_, _) => SelectedIndex = index;
                menu.Items.Add(item);
            }
            menu.Show(this, new Point(0, Height));
            if (selectedIndex >= 0) menu.Items[selectedIndex].Select();
        }

        protected override bool ProcessCmdKey(ref Message msg, Keys keyData)
        {
            if (Items.Count == 0) return base.ProcessCmdKey(ref msg, keyData);
            switch (keyData)
            {
                case Keys.Down: SelectedIndex = Math.Min(Items.Count - 1, selectedIndex + 1); return true;
                case Keys.Up: SelectedIndex = Math.Max(0, selectedIndex - 1); return true;
                case Keys.Home: SelectedIndex = 0; return true;
                case Keys.End: SelectedIndex = Items.Count - 1; return true;
                case Keys.Enter:
                case Keys.F4:
                case Keys.Alt | Keys.Down: OnClick(EventArgs.Empty); return true;
                default: return base.ProcessCmdKey(ref msg, keyData);
            }
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing) menu.Dispose();
            base.Dispose(disposing);
        }

        private sealed class ChoiceColors : ProfessionalColorTable
        {
            public ChoiceColors() => UseSystemColors = false;
            public override Color ToolStripDropDownBackground => Input;
            public override Color MenuBorder => Outline;
            public override Color MenuItemBorder => Outline;
            public override Color MenuItemSelected => Selected;
            public override Color MenuItemSelectedGradientBegin => Selected;
            public override Color MenuItemSelectedGradientEnd => Selected;
        }
    }

    private sealed class DarkPage : Panel
    {
        private readonly Panel viewport = new() { TabStop = false };
        private readonly TableLayoutPanel content;
        private int offset;
        private int dragOrigin;
        private bool reflowing;
        private int BarWidth => 11 * DeviceDpi / 96;
        private int Overflow => Math.Max(0, content.Height - viewport.Height);
        private Rectangle Track => new(ClientSize.Width - BarWidth - 4, 4, BarWidth, Math.Max(0, ClientSize.Height - 8));

        public DarkPage(TableLayoutPanel content)
        {
            this.content = content;
            Dock = DockStyle.Fill;
            DoubleBuffered = true;
            TabStop = false;
            viewport.Controls.Add(content);
            Controls.Add(viewport);
            content.SizeChanged += (_, _) => { if (!reflowing) PerformLayout(); };
            FollowFocus(content);
        }

        private void FollowFocus(Control parent)
        {
            foreach (Control child in parent.Controls)
            {
                if (child.HasChildren) FollowFocus(child);
                else if (child.TabStop) child.Enter += (_, _) => Reveal(child);
            }
        }

        private void Reveal(Control child)
        {
            if (!Visible) return;
            var bounds = viewport.RectangleToClient(child.RectangleToScreen(child.ClientRectangle));
            if (bounds.Top < 0) SetOffset(offset + bounds.Top);
            else if (bounds.Bottom > viewport.Height) SetOffset(offset + bounds.Bottom - viewport.Height);
        }

        protected override void OnLayout(LayoutEventArgs e)
        {
            base.OnLayout(e);
            if (content is null || reflowing || ClientSize.Width == 0) return;
            reflowing = true;
            try
            {
                FitContent(ClientSize.Width);
                bool needsScroll = content.Height > ClientSize.Height;
                int width = Math.Max(1, ClientSize.Width - (needsScroll ? BarWidth + 8 : 0));
                if (needsScroll) FitContent(width);
                viewport.Bounds = new Rectangle(0, 0, width, ClientSize.Height);
                SetOffset(offset);
            }
            finally { reflowing = false; }
        }

        private void FitContent(int width)
        {
            content.MinimumSize = Size.Empty;
            content.MaximumSize = new Size(width, 0);
            content.MinimumSize = new Size(width, 0);
            content.PerformLayout();
            content.Size = new Size(width, content.GetPreferredSize(new Size(width, 0)).Height);
        }

        private void SetOffset(int value)
        {
            offset = Math.Clamp(value, 0, Overflow);
            content.Location = new Point(0, -offset);
            Invalidate();
        }

        private Rectangle Thumb
        {
            get
            {
                var track = Track;
                int height = Math.Min(track.Height, Math.Max(24 * DeviceDpi / 96,
                    (int)((long)track.Height * viewport.Height / Math.Max(1, content.Height))));
                int y = track.Top + (int)((long)(track.Height - height) * offset / Math.Max(1, Overflow));
                return new Rectangle(track.X + 2, y, Math.Max(1, track.Width - 4), height);
            }
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            base.OnPaint(e);
            if (Overflow == 0) return;
            using var track = new SolidBrush(Input);
            using var thumb = new SolidBrush(Capture ? Accent : Outline);
            e.Graphics.FillRectangle(track, Track);
            e.Graphics.FillRectangle(thumb, Thumb);
        }

        protected override void OnMouseWheel(MouseEventArgs e)
        {
            SetOffset(offset - e.Delta * Math.Max(20, Font.Height * 3) / 120);
            if (e is HandledMouseEventArgs handled && Overflow != 0) handled.Handled = true;
            base.OnMouseWheel(e);
        }

        protected override void OnMouseDown(MouseEventArgs e)
        {
            base.OnMouseDown(e);
            if (e.Button != MouseButtons.Left || Overflow == 0 || !Track.Contains(e.Location)) return;
            var thumb = Thumb;
            dragOrigin = thumb.Contains(e.Location) ? e.Y - thumb.Top : thumb.Height / 2;
            Capture = true;
            MoveThumb(e.Y);
        }

        protected override void OnMouseMove(MouseEventArgs e)
        {
            base.OnMouseMove(e);
            if (Capture) MoveThumb(e.Y);
        }

        protected override void OnMouseUp(MouseEventArgs e)
        {
            base.OnMouseUp(e);
            if (e.Button == MouseButtons.Left && Capture)
            {
                Capture = false;
                Invalidate();
            }
        }

        private void MoveThumb(int y)
        {
            int travel = Track.Height - Thumb.Height;
            if (travel > 0) SetOffset((int)((long)(y - Track.Top - dragOrigin) * Overflow / travel));
        }
    }
}
