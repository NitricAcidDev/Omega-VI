using System.Diagnostics;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Text.Json;
using System.Text.Json.Nodes;
using Microsoft.Web.WebView2.Core;
using Microsoft.Web.WebView2.WinForms;

namespace OmegaLauncher.Web;

/// The launcher window: a WebView2 page (ui/, embedded in the exe and served
/// from https://omega.local/) over the launcher's C# work
/// (Backend.cs). The page and this host talk in JSON messages: the page sends
/// `{id, cmd, args}` and gets `{id, ok, result | error}` back; this host also
/// sends `{event, data}` when something changes on its side.
///
/// The idea of a launcher drawn as a web page by the system's WebView2 comes
/// from Leila (tshado, a Tauri app); this is Omega's own code. The motion
/// timings, the resolution presets and turning animations off with Windows'
/// own setting follow the Whiplash launcher (JordanFromIT, MIT licence).
internal sealed partial class WebLauncher : Form
{
    private const string Origin = "https://omega.local/";
    private static readonly Color Background = Color.FromArgb(18, 13, 26);
    private readonly WebView2 view = new() { Dock = DockStyle.Fill, DefaultBackgroundColor = Background };
    private readonly TableLayoutPanel loading = new() { Dock = DockStyle.Fill, BackColor = Background, ColumnCount = 1, RowCount = 4 };
    private readonly System.Windows.Forms.Timer loadTimeout = new() { Interval = 30000 };
    private readonly string[] args;
    private bool pageReady;
    private bool reloadAttempted;
    private bool screenshotsTaken;

    /// True when WebView2 could not start, so Program opens the simple window.
    public bool FellBack { get; private set; }

    internal void ShowVersionInTitle() =>
        Text = (Launcher.IsDeveloper ? "Omega VI Developer Launcher" : "Omega VI Launcher")
            + $" {Launcher.FullVersionLabel(Launcher.BuiltVersion, Launcher.BuiltCommit)}";

    /// The installed WebView2 runtime's version, or null when there is none.
    public static string? RuntimeVersion()
    {
        try { return CoreWebView2Environment.GetAvailableBrowserVersionString(); }
        catch (Exception e) when (e is WebView2RuntimeNotFoundException or COMException or DllNotFoundException or BadImageFormatException) { return null; }
    }

    public WebLauncher(string[] args)
    {
        this.args = args;
        if (IsTest(args))
        {
            backend = new Backend(this, testing: true);
            ShowInTaskbar = false;
            Shown += async (_, _) =>
            {
                Hide();
                try { Environment.ExitCode = await RunTest(); }
                catch (Exception error)
                {
                    Console.Error.WriteLine(error.Message);
                    Environment.ExitCode = 1;
                }
                finally { Close(); }
            };
            return;
        }
        ShowVersionInTitle();
        Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        BackColor = Background;
        ClientSize = new Size(1120, 780);
        MinimumSize = SizeFromClientSize(new Size(860, 580));
        StartPosition = FormStartPosition.CenterScreen;
        Controls.Add(view);
        AddLoadingScreen();
        if (ScreenshotMode)
        {
            // Off screen and never in front, so taking pictures does not disturb whoever is at the PC.
            StartPosition = FormStartPosition.Manual;
            Location = new Point(-6000, -6000);
            ShowInTaskbar = false;
            int size = Array.FindIndex(args, a => a.Equals("--size", StringComparison.OrdinalIgnoreCase));
            if (size >= 0 && size + 1 < args.Length && args[size + 1].Split('x') is [var w, var h]
                && int.TryParse(w, out int width) && int.TryParse(h, out int height))
                ClientSize = new Size(width, height);
        }
        backend = new Backend(this);
        loadTimeout.Tick += (_, _) => OpenSimpleWindow();
        Shown += async (_, _) =>
        {
            loadTimeout.Start();
            await StartPage();
        };
    }

    private void AddLoadingScreen()
    {
        loading.RowStyles.Add(new RowStyle(SizeType.Percent, 50));
        loading.RowStyles.Add(new RowStyle(SizeType.AutoSize));
        loading.RowStyles.Add(new RowStyle(SizeType.AutoSize));
        loading.RowStyles.Add(new RowStyle(SizeType.Percent, 50));
        using var stream = Resource("launcher.png");
        using var image = stream is null ? Icon?.ToBitmap() : Image.FromStream(stream);
        var logo = new PictureBox
        {
            Anchor = AnchorStyles.None, Size = new Size(64, 64), SizeMode = PictureBoxSizeMode.Zoom,
            Margin = new Padding(0, 0, 0, 14), Image = image is null ? null : new Bitmap(image),
        };
        var font = new Font("Segoe UI", 15, FontStyle.Bold);
        var status = new Label
        {
            Anchor = AnchorStyles.None, AutoSize = true, Font = font,
            ForeColor = Color.FromArgb(241, 234, 246), Text = "Opening Omega VI…",
        };
        loading.Controls.Add(logo, 0, 1);
        loading.Controls.Add(status, 0, 2);
        loading.Disposed += (_, _) => { logo.Image?.Dispose(); font.Dispose(); };
        Controls.Add(loading);
        loading.BringToFront();
    }

    protected override void OnHandleCreated(EventArgs e)
    {
        base.OnHandleCreated(e);
        DarkTitle(Handle, Background);
    }

    /// A dark title bar (Windows 10 2004+ and 11), and on Windows 11 the caption in the page's colour.
    internal static void DarkTitle(IntPtr handle, Color background)
    {
        int on = 1;
        _ = DwmSetWindowAttribute(handle, 20, ref on, sizeof(int));
        int caption = background.R | background.G << 8 | background.B << 16;
        _ = DwmSetWindowAttribute(handle, 35, ref caption, sizeof(int));
    }

    [DllImport("dwmapi.dll")]
    private static extern int DwmSetWindowAttribute(IntPtr window, int attribute, ref int value, int size);

    private async Task StartPage()
    {
        try
        {
            Directory.CreateDirectory(Launcher.StateDir);
            var environment = await CoreWebView2Environment.CreateAsync(null, Path.Combine(Launcher.StateDir, "WebView2"));
            if (IsDisposed) return;
            await view.EnsureCoreWebView2Async(environment);
            if (!IsDisposed) ConfigurePage();
        }
        catch (Exception e) when (e is WebView2RuntimeNotFoundException or COMException or InvalidOperationException
            or UnauthorizedAccessException or IOException or ArgumentException)
        {
            OpenSimpleWindow();
        }
    }

    /// The page's own inspector. The shortcuts and the context menu stay off without `--devtools`.
    internal void OpenDevTools() => view.CoreWebView2?.OpenDevToolsWindow();

    private void ConfigurePage()
    {
        var core = view.CoreWebView2;
        bool devtools = args.Contains("--devtools", StringComparer.OrdinalIgnoreCase);
        core.Settings.AreDevToolsEnabled = devtools;
        core.Settings.AreDefaultContextMenusEnabled = devtools;
        core.Settings.IsZoomControlEnabled = false;
        core.Settings.IsStatusBarEnabled = false;
        core.Settings.AreBrowserAcceleratorKeysEnabled = devtools;
        core.Settings.IsPasswordAutosaveEnabled = false;
        core.Settings.IsGeneralAutofillEnabled = false;
        core.AddWebResourceRequestedFilter(Origin + "*", CoreWebView2WebResourceContext.All);
        core.WebResourceRequested += ServePage;
        core.WebMessageReceived += (_, e) => _ = Receive(WithDroppedFile(e));
        // Links leave the window for the default browser; only the launcher's own page loads here.
        core.NavigationStarting += (_, e) =>
        {
            if (e.Uri.StartsWith(Origin, StringComparison.OrdinalIgnoreCase)) return;
            e.Cancel = true;
            OpenExternal(e.Uri);
        };
        core.NewWindowRequested += (_, e) =>
        {
            e.Handled = true;
            OpenExternal(e.Uri);
        };
        core.ProcessFailed += (_, e) =>
        {
            if (e.ProcessFailedKind == CoreWebView2ProcessFailedKind.BrowserProcessExited)
                OnUi(OpenSimpleWindow);
            else if (e.ProcessFailedKind == CoreWebView2ProcessFailedKind.RenderProcessExited)
                OnUi(ReloadPage);
        };
        core.NavigationCompleted += (_, e) =>
        {
            if (loading.Visible && !e.IsSuccess && e.WebErrorStatus != CoreWebView2WebErrorStatus.OperationCanceled)
                OnUi(OpenSimpleWindow);
        };
        core.Navigate(Origin + "index.html");
    }

    private void ReloadPage()
    {
        if (reloadAttempted)
        {
            OpenSimpleWindow();
            return;
        }
        reloadAttempted = true;
        pageReady = false;
        loading.Show();
        loading.BringToFront();
        loadTimeout.Stop();
        loadTimeout.Start();
        try { view.CoreWebView2.Reload(); }
        catch (Exception e) when (e is COMException or InvalidOperationException) { OpenSimpleWindow(); }
    }

    private void OpenSimpleWindow()
    {
        if (IsDisposed) return;
        FellBack = true;
        Close();
    }

    /// Why the page could not start, in web-startup.log beside settings.json, for a report.
    private static void LogStartupFailure(string? error)
    {
        try
        {
            File.WriteAllText(Path.Combine(Launcher.StateDir, "web-startup.log"),
                $"Omega VI Launcher {Launcher.FullVersionLabel(Launcher.BuiltVersion, Launcher.BuiltCommit)}, {DateTime.Now:yyyy-MM-dd HH:mm:ss}{Environment.NewLine}"
                + "The launcher page could not start, so the simple window opened instead." + Environment.NewLine
                + (string.IsNullOrWhiteSpace(error) ? "(no reason given)" : error) + Environment.NewLine);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
    }

    internal static void OpenExternal(string url)
    {
        if (!Uri.TryCreate(url, UriKind.Absolute, out var uri) || uri.Scheme is not ("https" or "http"))
            return;
        try { Process.Start(new ProcessStartInfo(uri.AbsoluteUri) { UseShellExecute = true })?.Dispose(); }
        catch (Exception e) when (e is System.ComponentModel.Win32Exception or IOException or InvalidOperationException) { }
    }

    /// The page's files, from the exe's embedded resources.
    private void ServePage(object? sender, CoreWebView2WebResourceRequestedEventArgs e)
    {
        var core = view.CoreWebView2;
        string path = new Uri(e.Request.Uri).AbsolutePath;
        if (path.StartsWith("/photo-preview/", StringComparison.Ordinal))
        {
            var image = backend.PhotoImage(path["/photo-preview/".Length..]);
            e.Response = image is { } photo
                ? core.Environment.CreateWebResourceResponse(photo.Stream, 200, "OK", $"Content-Type: {photo.Mime}\r\nCache-Control: no-store")
                : core.Environment.CreateWebResourceResponse(null, 404, "Not Found", "");
            return;
        }
        e.Response = Serve(core, e.Request.Uri);
    }

    /// One of the page's files (also the update window's), or a 404.
    internal static CoreWebView2WebResourceResponse Serve(CoreWebView2 core, string uri)
    {
        string path = new Uri(uri).AbsolutePath.TrimStart('/');
        if (path.Length == 0) path = "index.html";
        if (path is "omega.png" or "launcher.png")
            return core.Environment.CreateWebResourceResponse(Resource(path), 200, "OK", "Content-Type: image/png");
        // Meritline's icons for the Achievements page, from the user's storage (Install-Meritline.ps1).
        if (path.StartsWith("meritline-icons/", StringComparison.Ordinal)
            && int.TryParse(Path.GetFileNameWithoutExtension(path["meritline-icons/".Length..]), NumberStyles.None, CultureInfo.InvariantCulture, out int icon)
            && icon is >= 1 and <= 54 && path.EndsWith(".png", StringComparison.Ordinal))
        {
            string file = Path.Combine(Backend.MeritlineData, "icons", $"{icon}.png");
            if (File.Exists(file))
                return core.Environment.CreateWebResourceResponse(new MemoryStream(File.ReadAllBytes(file)), 200, "OK", "Content-Type: image/png\r\nCache-Control: max-age=3600");
        }
        var stream = Resource("ui/" + path);
        if (stream is null)
            return core.Environment.CreateWebResourceResponse(null, 404, "Not Found", "");
        string type = Path.GetExtension(path).ToLowerInvariant() switch
        {
            ".html" => "text/html; charset=utf-8",
            ".css" => "text/css; charset=utf-8",
            ".js" => "text/javascript; charset=utf-8",
            ".svg" => "image/svg+xml",
            ".png" => "image/png",
            ".jpg" or ".jpeg" => "image/jpeg",
            ".woff2" => "font/woff2",
            _ => "application/octet-stream",
        };
        return core.Environment.CreateWebResourceResponse(stream, 200, "OK",
            $"Content-Type: {type}\r\nCache-Control: no-store\r\nContent-Security-Policy: default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'");
    }

    private static Stream? Resource(string name)
    {
        var assembly = typeof(WebLauncher).Assembly;
        // MSBuild names embedded files in subfolders with a backslash.
        return assembly.GetManifestResourceStream(name) ?? assembly.GetManifestResourceStream(name.Replace('/', '\\'));
    }

    /// A file dropped on the page comes with the message as a WebView2 file object
    /// (`postMessageWithAdditionalObjects`): its path goes into the message's args.path.
    private static string WithDroppedFile(CoreWebView2WebMessageReceivedEventArgs e)
    {
        string json = e.WebMessageAsJson;
        if (e.AdditionalObjects is not { Count: > 0 } objects || objects[0] is not CoreWebView2File file) return json;
        if (JsonNode.Parse(json) is not JsonObject message) return json;
        if (message["args"] is not JsonObject args)
        {
            args = [];
            message["args"] = args;
        }
        args["path"] = file.Path;
        return message.ToJsonString();
    }

    private async Task Receive(string json)
    {
        // Off WebView2's own callback first: a folder picker's modal loop inside it would
        // hold up the browser's other callbacks (WebView2's reentrancy rule).
        await Task.Yield();
        int? id = null;
        try
        {
            var message = JsonNode.Parse(json);
            if (message is null) return;
            id = message["id"] is JsonValue idValue && idValue.TryGetValue(out int n) ? n : null;
            string cmd = message["cmd"] is JsonValue cmdValue && cmdValue.TryGetValue(out string? c) ? c ?? "" : "";
            var args = message["args"] as JsonObject ?? [];
            if (cmd == "ready")
                pageReady = true;
            if (cmd == "rendered" && pageReady)
            {
                loadTimeout.Stop();
                loading.Hide();
                reloadAttempted = false;
                Screenshots();
                return;
            }
            if (cmd == "startupFailed")
            {
                LogStartupFailure(args["error"] is JsonValue errorValue && errorValue.TryGetValue(out string? error) ? error : null);
                OpenSimpleWindow();
                return;
            }
            object? result = await backend.Handle(cmd, args);
            if (id is not null)
                Post(new { id, ok = true, result });
        }
        catch (Exception error)
        {
            // Whatever went wrong goes back to the page as a message; the window stays open.
            if (id is not null)
                Post(new { id, ok = false, error = error.Message });
        }
    }

    internal static readonly JsonSerializerOptions Json = new(JsonSerializerDefaults.Web);

    private void Post(object message)
    {
        string json = JsonSerializer.Serialize(message, Json);
        if (InvokeRequired)
        {
            if (!IsDisposed && IsHandleCreated)
            {
                try { BeginInvoke(() => PostNow(json)); }
                catch (InvalidOperationException) { }
            }
            return;
        }
        PostNow(json);
    }

    private void PostNow(string json)
    {
        if (IsDisposed || view.IsDisposed || view.CoreWebView2 is null) return;
        try { view.CoreWebView2.PostWebMessageAsJson(json); }
        catch (Exception e) when (e is InvalidOperationException or COMException or ObjectDisposedException) { }
    }

    /// Runs on the window's thread, later; nothing once the window has gone.
    internal void OnUi(Action action)
    {
        if (IsDisposed || !IsHandleCreated) return;
        try { BeginInvoke(() => { if (!IsDisposed) action(); }); }
        catch (InvalidOperationException) { }
    }

    /// Tells the page something changed on this side.
    internal void Emit(string name, object? data)
    {
        if (pageReady) Post(new { @event = name, data });
    }

    internal static bool IsTest(string[] args) => args.Contains("--ab-test", StringComparer.OrdinalIgnoreCase)
        || args.Contains("--test-scene", StringComparer.OrdinalIgnoreCase);

    /// --test-scene opens one Sandbox copy. --ab-test runs the variants in a test file.
    private async Task<int> RunTest()
    {
        string? Option(string name)
        {
            int i = Array.FindIndex(args, a => a.Equals(name, StringComparison.OrdinalIgnoreCase));
            return i >= 0 && i + 1 < args.Length ? args[i + 1] : null;
        }
        if (Option("--test-scene") is { } scene)
            return await backend.RunTestScene(scene, Option("--out")) is null ? 0 : 1;
        return Option("--ab-test") is { } file ? await backend.RunAbTest(file, Option("--variants"), Option("--out")) : 2;
    }

    internal bool ScreenshotMode => args.Contains("--screenshot", StringComparer.OrdinalIgnoreCase);
    protected override bool ShowWithoutActivation => ScreenshotMode;

    /// `--screenshot <folder>`: saves each page as a PNG, then closes (for checking the look).
    private async void Screenshots()
    {
        int at = Array.FindIndex(args, a => a.Equals("--screenshot", StringComparison.OrdinalIgnoreCase));
        if (at < 0 || at + 1 >= args.Length || screenshotsTaken) return;
        screenshotsTaken = true;
        string folder = args[at + 1];
        string[] pages = at + 2 < args.Length && !args[at + 2].StartsWith("--", StringComparison.Ordinal)
            ? args[at + 2].Split(',') : ["home", "settings", "mods", "system", "about"];
        try
        {
            Directory.CreateDirectory(folder);
            await TakeScreenshots(folder, pages);
        }
        catch (Exception) { }
        Close();
    }

    private async Task TakeScreenshots(string folder, string[] pages)
    {
        await Task.Delay(1500);
        // `--eval <script>`: runs in the page first (clicks, changes), for testing a flow.
        int script = Array.FindIndex(args, a => a.Equals("--eval", StringComparison.OrdinalIgnoreCase));
        if (script >= 0 && script + 1 < args.Length)
        {
            await view.CoreWebView2.ExecuteScriptAsync(args[script + 1]);
            await Task.Delay(2500);
        }
        foreach (string page in pages)
        {
            await view.CoreWebView2.ExecuteScriptAsync($"window.omega && omega.show({JsonSerializer.Serialize(page)})");
            await Task.Delay(1200);
            await using var file = File.Create(Path.Combine(folder, page + ".png"));
            await view.CoreWebView2.CapturePreviewAsync(CoreWebView2CapturePreviewImageFormat.Png, file);
        }
    }

    protected override void OnFormClosing(FormClosingEventArgs e)
    {
        if (backend.MovingRunner && e.CloseReason == CloseReason.UserClosing && !ScreenshotMode)
        {
            e.Cancel = true;
            Emit("toast", "The runner is being moved. Close the launcher when it is done.");
            return;
        }
        if (backend.RestoringSaves && e.CloseReason == CloseReason.UserClosing && !ScreenshotMode)
        {
            e.Cancel = true;
            Emit("toast", "Saves are being restored. Close the launcher when it is done.");
            return;
        }
        loadTimeout.Dispose();
        backend.Closing(FellBack);
        base.OnFormClosing(e);
    }
}
