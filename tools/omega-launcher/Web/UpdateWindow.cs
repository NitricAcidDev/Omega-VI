using System.Diagnostics;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Microsoft.Web.WebView2.Core;
using Microsoft.Web.WebView2.WinForms;

namespace OmegaLauncher.Web;

/// The update's own window, in the launcher's look (ui/update.html): an
/// overall bar, the step running and its detail, the steps done and to come,
/// the time taken, the log as it is printed, then success or failure with
/// Retry. It runs from a copy of the launcher in a folder of its own under
/// %TEMP%, so the launcher in target\omega-launcher can be rebuilt and
/// replaced while it is open; it runs the update script (Launcher.UpdateScript)
/// hidden, with no console window, and reopens the launcher when it is done.
/// Without WebView2 the script runs in its own console window as before.
internal sealed partial class UpdateWindow : Form
{
    private const string Origin = "https://omega.local/";
    private static readonly Color Background = Color.FromArgb(18, 13, 26);

    /// The script's steps and their share of the bar; keep them in step with $steps and $weights.
    internal static readonly (string Name, double Weight)[] Steps =
    [
        ("Get ready", 0.02),
        ("Download the update", 0.06),
        ("Build the runner", 0.80),
        ("Build the launcher", 0.12),
    ];

    private readonly WebView2 view = new() { Dock = DockStyle.Fill, DefaultBackgroundColor = Background };
    private readonly System.Windows.Forms.Timer pump = new() { Interval = 100 };
    private readonly object gate = new();
    private readonly List<string> pendingLog = [];
    private readonly List<string> allLog = [];
    private readonly string repo;
    private readonly string shortcutDir;
    private readonly bool overwrite;
    private readonly bool rebuildOnly;
    private readonly string? portableTarget;
    private readonly string? releaseTag;
    private readonly string? sourceRef;
    private readonly bool runnerOnly;
    private bool installingRelease;
    private CancellationTokenSource? releaseCancel;
    private readonly string? demo;
    private readonly string? screenshot;
    private int launcherPid;
    private Process? script;
    private bool pageReady;
    private bool dirty = true;
    private bool closingConfirmed;
    private bool handedBack;

    // What the page shows: written by the script's reader thread, read on the window's.
    private string status = "running";
    private int step;
    private double part;
    private string detail = "Starting…";
    private readonly string[] notes = new string[Steps.Length];
    private readonly long[] stepMs = new long[Steps.Length];
    private readonly Stopwatch clock = new();
    private readonly Stopwatch stepClock = new();
    private string message = "";
    private string version = "";
    private string versionLabel = "";
    private string commit = "";
    private string fromCommit = "";

    private static string LauncherExe(string repo) => Path.Combine(repo, "target", "omega-launcher", Launcher.PreviewMode ? Launcher.PrimaryExeName : Launcher.LegacyExeName);
    private static string LogFile => Path.Combine(Launcher.StateDir, "update.log");

    /// Starts the update for the launcher that calls it, which closes next: the update
    /// window from a copy of this launcher, or (no WebView2) the script in a console.
    /// Returns why it could not start, or null.
    internal static string? Start(string repo, string shortcutDir, bool overwrite, bool rebuildOnly,
        string? portableTarget = null, string? releaseTag = null, string? sourceRef = null, bool runnerOnly = false)
    {
        try
        {
            CleanOldCopies();
            if (WebLauncher.RuntimeVersion() is null || Environment.ProcessPath is not { } self)
                return portableTarget is null ? StartConsole(repo, shortcutDir, overwrite, rebuildOnly, Environment.ProcessId)
                    : "WebView2 is required to open standalone setup.";
            string folder = Path.Combine(Path.GetTempPath(), $"omega-update-{Guid.NewGuid():N}");
            Directory.CreateDirectory(folder);
            string source = Path.GetDirectoryName(self)!;
            string name = Path.GetFileNameWithoutExtension(self);
            if (File.Exists(Path.Combine(source, name + ".dll")))
            {
                // A framework-dependent build that is not a single file (dotnet build): all of it.
                foreach (string file in Directory.EnumerateFiles(source, "*", SearchOption.AllDirectories))
                {
                    string target = Path.Combine(folder, Path.GetRelativePath(source, file));
                    Directory.CreateDirectory(Path.GetDirectoryName(target)!);
                    File.Copy(file, target);
                }
            }
            else
                File.Copy(self, Path.Combine(folder, Path.GetFileName(self)));
            var start = new ProcessStartInfo(Path.Combine(folder, Path.GetFileName(self))) { UseShellExecute = false, WorkingDirectory = folder };
            foreach (string argument in new[]
            {
                "--update", "--launcher-pid", Environment.ProcessId.ToString(CultureInfo.InvariantCulture),
                "--repo", repo, "--shortcut-dir", shortcutDir, "--overwrite", overwrite ? "1" : "0",
                "--rebuild-only", rebuildOnly ? "1" : "0",
            })
                start.ArgumentList.Add(argument);
            foreach (var (option, value) in new[] { ("--portable-target", portableTarget), ("--release-tag", releaseTag), ("--source-ref", sourceRef) })
            {
                if (value is null) continue;
                start.ArgumentList.Add(option);
                start.ArgumentList.Add(value);
            }
            if (runnerOnly) start.ArgumentList.Add("--runner-only");
            using var launched = Process.Start(start) ?? throw new IOException("The updater could not start.");
            return null;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            return e.Message;
        }
    }

    /// The script in its own console window, which reopens the launcher and closes by itself.
    private static string? StartConsole(string repo, string shortcutDir, bool overwrite, bool rebuildOnly, int waitFor)
    {
        string file = Path.Combine(Path.GetTempPath(), $"omega-update-{Guid.NewGuid():N}.ps1");
        File.WriteAllText(file, Launcher.UpdateScript, new UTF8Encoding(true));
        var start = new ProcessStartInfo("powershell.exe") { UseShellExecute = true, WorkingDirectory = repo };
        foreach (string argument in new[]
        {
            "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", file,
            "-LauncherPid", waitFor.ToString(CultureInfo.InvariantCulture), "-Repo", repo,
            "-ShortcutDir", shortcutDir, "-StateDir", Launcher.StateDir, "-Overwrite", overwrite ? "1" : "0",
            "-RebuildOnly", rebuildOnly ? "1" : "0",
        })
            start.ArgumentList.Add(argument);
        Process.Start(start)?.Dispose();
        return null;
    }

    /// Earlier updates' copies of the launcher (a running one is locked and stays).
    internal static void CleanOldCopies()
    {
        try
        {
            string own = Path.GetDirectoryName(Environment.ProcessPath ?? "") ?? "";
            foreach (string dir in Directory.EnumerateDirectories(Path.GetTempPath(), "omega-update-*"))
            {
                if (string.Equals(Path.GetFullPath(dir).TrimEnd('\\'), Path.GetFullPath(own).TrimEnd('\\'), StringComparison.OrdinalIgnoreCase))
                    continue;
                try { Directory.Delete(dir, true); }
                catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
            }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or ArgumentException) { }
    }

    private static string? Arg(string[] args, string name)
    {
        int at = Array.FindIndex(args, a => a.Equals(name, StringComparison.OrdinalIgnoreCase));
        return at >= 0 && at + 1 < args.Length ? args[at + 1] : null;
    }

    public UpdateWindow(string[] args)
    {
        repo = Arg(args, "--repo") ?? Environment.CurrentDirectory;
        shortcutDir = Arg(args, "--shortcut-dir") ?? repo;
        overwrite = Arg(args, "--overwrite") == "1";
        rebuildOnly = Arg(args, "--rebuild-only") == "1";
        portableTarget = Arg(args, "--portable-target");
        releaseTag = Arg(args, "--release-tag");
        sourceRef = Arg(args, "--source-ref");
        runnerOnly = args.Contains("--runner-only", StringComparer.OrdinalIgnoreCase);
        launcherPid = int.TryParse(Arg(args, "--launcher-pid"), out int pid) ? pid : 0;
        // `--demo running|ok|failed`: made-up progress, nothing run (for checking the look).
        demo = Arg(args, "--demo");
        // `--screenshot <png>`: saves the page after a few seconds (and with --demo, closes).
        screenshot = Arg(args, "--screenshot");
        Text = "Updating Omega VI";
        Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        BackColor = Background;
        ClientSize = new Size(760, 700);
        MinimumSize = SizeFromClientSize(new Size(600, 520));
        StartPosition = FormStartPosition.CenterScreen;
        Controls.Add(view);
        pump.Tick += (_, _) => Pump();
        Shown += async (_, _) => await StartPage();
    }

    protected override void OnHandleCreated(EventArgs e)
    {
        base.OnHandleCreated(e);
        WebLauncher.DarkTitle(Handle, Background);
    }

    private async Task StartPage()
    {
        try
        {
            Directory.CreateDirectory(Launcher.StateDir);
            // Its own browser data: the launcher that started this may still be closing with its own.
            var environment = await CoreWebView2Environment.CreateAsync(null, Path.Combine(Launcher.StateDir, "WebView2-update"));
            if (IsDisposed) return;
            await view.EnsureCoreWebView2Async(environment);
        }
        catch (Exception e) when (e is WebView2RuntimeNotFoundException or COMException or InvalidOperationException
            or UnauthorizedAccessException or IOException or ArgumentException)
        {
            if (portableTarget is not null)
            {
                MessageBox.Show(this, "Could not open standalone setup. " + e.Message, Text, MessageBoxButtons.OK, MessageBoxIcon.Error);
                HandBack();
                return;
            }
            // No page: the checkout update runs in its own console window instead.
            if (demo is null)
                StartConsole(repo, shortcutDir, overwrite, rebuildOnly, launcherPid);
            handedBack = closingConfirmed = true;
            Close();
            return;
        }
        var core = view.CoreWebView2;
        bool devtools = Environment.GetCommandLineArgs().Contains("--devtools", StringComparer.OrdinalIgnoreCase);
        core.Settings.AreDevToolsEnabled = devtools;
        core.Settings.AreDefaultContextMenusEnabled = devtools;
        core.Settings.IsZoomControlEnabled = false;
        core.Settings.IsStatusBarEnabled = false;
        core.Settings.AreBrowserAcceleratorKeysEnabled = devtools;
        core.AddWebResourceRequestedFilter(Origin + "*", CoreWebView2WebResourceContext.All);
        core.WebResourceRequested += (_, e) => e.Response = WebLauncher.Serve(core, e.Request.Uri);
        core.NavigationStarting += (_, e) => { if (!e.Uri.StartsWith(Origin, StringComparison.OrdinalIgnoreCase)) e.Cancel = true; };
        core.NewWindowRequested += (_, e) => e.Handled = true;
        core.WebMessageReceived += (_, e) => Receive(e.WebMessageAsJson);
        core.Navigate(Origin + "update.html");
        pump.Start();
        RunScript();
        if (screenshot is not null)
        {
            // `--screenshot-after <seconds>` for a real update, which goes on after the picture.
            int after = int.TryParse(Arg(Environment.GetCommandLineArgs(), "--screenshot-after"), out int seconds) ? seconds * 1000
                : demo == "running" ? 4500 : demo == "ok" ? 13000 : 9000;
            await Task.Delay(after);
            await using (var file = File.Create(screenshot))
                await core.CapturePreviewAsync(CoreWebView2CapturePreviewImageFormat.Png, file);
            if (demo is not null)
            {
                closingConfirmed = true;
                Close();
            }
        }
    }

    private void Receive(string json)
    {
        string cmd = "";
        try { cmd = JsonNode.Parse(json)?["cmd"]?.GetValue<string>() ?? ""; }
        catch (Exception e) when (e is JsonException or InvalidOperationException or FormatException) { return; }
        switch (cmd)
        {
            case "ready":
                pageReady = true;
                lock (gate) { pendingLog.Clear(); pendingLog.Add(""); pendingLog.AddRange(allLog); dirty = true; }
                break;
            case "retry":
                if (status == "failed") RunScript();
                break;
            case "open":
                HandBack();
                break;
            case "openLog":
                try { Process.Start(new ProcessStartInfo(LogFile) { UseShellExecute = true })?.Dispose(); }
                catch (Exception e) when (e is System.ComponentModel.Win32Exception or IOException or InvalidOperationException) { }
                break;
            case "cancel":
                Close();
                break;
        }
    }

    /// Starts (or after a failure, starts again) the update script, hidden.
    private void RunScript()
    {
        lock (gate)
        {
            status = "running";
            step = 0;
            part = 0;
            detail = "Starting…";
            message = "";
            Array.Clear(notes);
            Array.Clear(stepMs);
            allLog.Clear();
            pendingLog.Clear();
            pendingLog.Add("\f");
            dirty = true;
        }
        clock.Restart();
        stepClock.Restart();
        if (demo is not null)
        {
            _ = Demo();
            return;
        }
        if (releaseTag is not null)
        {
            _ = RunRelease();
            return;
        }
        string file = Path.Combine(AppContext.BaseDirectory, "update.ps1");
        try
        {
            File.WriteAllText(file, Launcher.UpdateScript, new UTF8Encoding(true));
            var start = new ProcessStartInfo("powershell.exe")
            {
                UseShellExecute = false,
                CreateNoWindow = true,
                RedirectStandardOutput = true,
                RedirectStandardError = true,
                StandardOutputEncoding = new UTF8Encoding(false),
                StandardErrorEncoding = new UTF8Encoding(false),
                WorkingDirectory = sourceRef is null ? repo : AppContext.BaseDirectory,
            };
            // Windows PowerShell must load its own modules even if Omega was opened from PowerShell 7.
            start.Environment.Remove("PSModulePath");
            foreach (string argument in new[]
            {
                "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", file,
                "-LauncherPid", launcherPid.ToString(CultureInfo.InvariantCulture), "-Repo", repo,
                "-ShortcutDir", shortcutDir, "-StateDir", Launcher.StateDir, "-Overwrite", overwrite ? "1" : "0",
                "-RebuildOnly", rebuildOnly ? "1" : "0", "-Ui",
            })
                start.ArgumentList.Add(argument);
            if (sourceRef is not null && portableTarget is not null)
            {
                string helper = Path.Combine(AppContext.BaseDirectory, "managed-source.ps1");
                using (var embedded = typeof(UpdateWindow).Assembly.GetManifestResourceStream("managed-source.ps1")
                    ?? throw new IOException("Managed source setup is missing from the launcher."))
                using (var output = File.Create(helper))
                    embedded.CopyTo(output);
                foreach (string argument in new[] { "-SourceRef", sourceRef, "-PortableTarget", portableTarget, "-ManagedScript", helper })
                    start.ArgumentList.Add(argument);
                if (runnerOnly) start.ArgumentList.Add("-RunnerOnly");
            }
            // A retry has no launcher to wait for.
            launcherPid = 0;
            var process = new Process { StartInfo = start, EnableRaisingEvents = true };
            process.OutputDataReceived += (_, e) => { if (e.Data is not null) Line(e.Data); };
            process.ErrorDataReceived += (_, e) => { if (e.Data is not null) Log(e.Data); };
            process.Exited += (_, _) => Ended(process);
            process.Start();
            process.BeginOutputReadLine();
            process.BeginErrorReadLine();
            script = process;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception or InvalidOperationException)
        {
            Fail("Could not start the update script. " + e.Message);
        }
    }

    /// One line of the script's output: a `@@` progress mark, or something to log.
    private void Line(string line)
    {
        if (!line.StartsWith("@@", StringComparison.Ordinal))
        {
            Log(line);
            return;
        }
        string[] f = line[2..].Split('|');
        lock (gate)
        {
            dirty = true;
            switch (f[0])
            {
                case "step" when f.Length > 1 && int.TryParse(f[1], out int n):
                    if (step >= 1 && step <= Steps.Length && stepMs[step - 1] == 0) stepMs[step - 1] = stepClock.ElapsedMilliseconds;
                    step = n;
                    part = 0;
                    detail = "Starting…";
                    stepClock.Restart();
                    break;
                case "progress" when f.Length > 1:
                    if (double.TryParse(f[1], NumberStyles.Float, CultureInfo.InvariantCulture, out double p)) part = Math.Clamp(p, 0, 1);
                    if (f.Length > 2) detail = string.Join("|", f[2..]);
                    break;
                case "finish":
                    part = 1;
                    if (step >= 1 && step <= Steps.Length)
                    {
                        notes[step - 1] = f.Length > 1 ? string.Join("|", f[1..]) : "";
                        stepMs[step - 1] = Math.Max(1, stepClock.ElapsedMilliseconds);
                    }
                    break;
                case "log":
                    string text = f.Length > 1 ? string.Join("|", f[1..]) : "";
                    allLog.Add(text);
                    pendingLog.Add(text);
                    break;
                case "ok":
                    status = "ok";
                    version = f.Length > 1 ? f[1] : "";
                    versionLabel = f.Length > 5 ? f[5] : "";
                    commit = f.Length > 2 ? f[2] : "";
                    fromCommit = f.Length > 3 ? f[3] : "";
                    break;
                case "fail":
                    status = "failed";
                    message = f.Length > 1 ? string.Join("|", f[1..]) : "The update failed.";
                    break;
            }
        }
    }

    private void Log(string text)
    {
        lock (gate) { allLog.Add(text); pendingLog.Add(text); dirty = true; }
    }

    private void Fail(string why)
    {
        lock (gate)
        {
            status = "failed";
            message = why;
            dirty = true;
        }
        clock.Stop();
        OnUi(() => { Activate(); FlashTaskbar(); });
    }

    private void Ended(Process process)
    {
        int code = -1;
        try { code = process.ExitCode; } catch (InvalidOperationException) { }
        // Lets the last lines of output arrive before the end is shown.
        try { process.WaitForExit(); } catch (InvalidOperationException) { }
        lock (gate)
        {
            if (status == "running")
            {
                status = code == 0 ? "ok" : "failed";
                if (status == "failed") message = $"The update script stopped (exit code {code}).";
            }
            if (step >= 1 && step <= Steps.Length && stepMs[step - 1] == 0 && status == "ok") stepMs[step - 1] = stepClock.ElapsedMilliseconds;
            dirty = true;
        }
        clock.Stop();
        OnUi(() =>
        {
            if (portableTarget is not null && status == "ok") HandBack();
            else { Activate(); if (status == "failed") FlashTaskbar(); }
        });
    }

    /// Sends the page what changed, at most ten times a second.
    private void Pump()
    {
        if (!pageReady) return;
        string[] lines;
        object state;
        lock (gate)
        {
            lines = [.. pendingLog];
            pendingLog.Clear();
            if (!dirty && lines.Length == 0 && status != "running") return;
            dirty = false;
            state = new
            {
                status, step, part, detail, message, version, versionLabel, commit, from = fromCommit,
                elapsedMs = clock.ElapsedMilliseconds,
                stepElapsedMs = stepClock.ElapsedMilliseconds,
                steps = Steps.Select((s, i) => new
                {
                    name = releaseTag is not null && i == 2 ? "Install the runner" :
                        portableTarget is not null && i == 3 ? (runnerOnly ? "Finish setup" : "Update the launcher") : s.Name,
                    weight = s.Weight, note = notes[i], ms = stepMs[i],
                }).ToArray(),
                log = LogFile,
            };
        }
        Post(new { @event = "state", data = state });
        if (lines.Length > 0) Post(new { @event = "log", data = lines });
    }

    private void Post(object message)
    {
        if (IsDisposed || view.CoreWebView2 is null) return;
        try { view.CoreWebView2.PostWebMessageAsJson(JsonSerializer.Serialize(message, WebLauncher.Json)); }
        catch (Exception e) when (e is InvalidOperationException or COMException or ObjectDisposedException) { }
    }

    private void OnUi(Action action)
    {
        if (IsDisposed || !IsHandleCreated) return;
        try { BeginInvoke(() => { if (!IsDisposed) action(); }); }
        catch (InvalidOperationException) { }
    }

    /// Opens the launcher (the new one after an update, the old one after a failure) and closes.
    private void HandBack()
    {
        OpenLauncher();
        closingConfirmed = true;
        Close();
    }

    private void OpenLauncher()
    {
        if (handedBack || demo is not null) return;
        handedBack = true;
        string exe = portableTarget ?? LauncherExe(repo);
        if (!File.Exists(exe)) return;
        try
        {
            var start = new ProcessStartInfo(exe) { UseShellExecute = false, WorkingDirectory = Directory.Exists(shortcutDir) ? shortcutDir : repo };
            Process.Start(start)?.Dispose();
        }
        catch (Exception e) when (e is System.ComponentModel.Win32Exception or IOException or InvalidOperationException) { }
    }

    protected override void OnFormClosing(FormClosingEventArgs e)
    {
        if (installingRelease && e.CloseReason == CloseReason.UserClosing)
        {
            releaseCancel?.Cancel();
            e.Cancel = true;
            return;
        }
        bool running = status == "running" && (script is { HasExited: false } || demo is not null);
        if (running && !closingConfirmed && e.CloseReason == CloseReason.UserClosing)
        {
            if (MessageBox.Show(this, "Stop the update? The build stops where it is; the launcher opens as it was, and the next update starts the build again.",
                    "Updating Omega VI", MessageBoxButtons.YesNo, MessageBoxIcon.Warning, MessageBoxDefaultButton.Button2) != DialogResult.Yes)
            {
                e.Cancel = true;
                return;
            }
        }
        if (script is { HasExited: false })
        {
            // Why the build stopped, for the log (a window closed by Windows asks nothing).
            if (demo is null)
            {
                try { File.AppendAllText(LogFile, $"{Environment.NewLine}STOPPED: the update window was closed ({e.CloseReason}) at {DateTime.Now:HH:mm:ss}, step {step}.{Environment.NewLine}"); }
                catch (Exception error) when (error is IOException or UnauthorizedAccessException) { }
            }
            try { script.Kill(true); } catch (Exception error) when (error is InvalidOperationException or System.ComponentModel.Win32Exception) { }
        }
        // Closing the window hands back to the launcher, whatever the outcome.
        OpenLauncher();
        pump.Stop();
        base.OnFormClosing(e);
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct FlashInfo { public uint Size; public IntPtr Window; public uint Flags; public uint Count; public uint Timeout; }

    [DllImport("user32.dll")]
    private static extern bool FlashWindowEx(ref FlashInfo info);

    private void FlashTaskbar()
    {
        var info = new FlashInfo { Size = (uint)Marshal.SizeOf<FlashInfo>(), Window = Handle, Flags = 3 | 12, Count = 0, Timeout = 0 };
        _ = FlashWindowEx(ref info);
    }

    /// Made-up progress through the steps, for `--demo`.
    private async Task Demo()
    {
        string[] crates = ["proc-macro2", "syn", "serde", "ash", "wgpu-types", "naga", "windows-sys", "runner-gpu", "omega"];
        for (int s = 1; s <= Steps.Length; s++)
        {
            Line("@@step|" + s);
            int ticks = s == 3 ? 60 : 12;
            for (int t = 1; t <= ticks; t++)
            {
                await Task.Delay(120);
                if (demo == "running" && s == 3 && t == 30) { await Task.Delay(TimeSpan.FromHours(1)); return; }
                if (demo == "failed" && s == 3 && t == 24)
                {
                    Line("@@log|error[E0425]: cannot find value `queue` in this scope");
                    Line("@@log|  --> src/gpu/submit.rs:212:9");
                    Line("@@fail|Build the runner failed (exit code 101).");
                    Fail(message);
                    return;
                }
                string d = s == 3 ? $"Compiling {crates[t % crates.Length]} ({t * 9} of about 540 crates)" : "Working";
                Line($"@@progress|{(t / (double)ticks).ToString(CultureInfo.InvariantCulture)}|{d}");
                if (s == 3) Line($"@@log|   Compiling {crates[t % crates.Length]} v1.0.{t}");
            }
            Line("@@finish|" + (s == 2 ? "3 new commits, 7535f0c -> 1a2b3c4" : ""));
        }
        Line("@@ok|412|1a2b3c4|7535f0c|3");
        lock (gate) { status = "ok"; dirty = true; }
        clock.Stop();
    }
}
