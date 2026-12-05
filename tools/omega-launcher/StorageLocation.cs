using System.Diagnostics;

namespace OmegaLauncher;

/// Where Omega's files really are (Settings → Folders → Storage location). The default is the
/// folder itself, %LOCALAPPDATA%\Omega. A folder the player chooses (another drive, say) holds
/// them instead, and %LOCALAPPDATA%\Omega becomes a junction to it: the runner, play.ps1, the
/// runner build and the runner's home (DARNER_HOME) keep using %LOCALAPPDATA%\Omega unchanged.
///
/// A move runs at the launcher's start, before anything opens a file there: the setting writes
/// %LOCALAPPDATA%\Omega-move.txt (the destination, then the source once the move began) and
/// restarts the launcher. The same drive is a rename; another drive is robocopy /MOVE, which a
/// later start continues if it was cut short. The request file goes once the move is done.
internal static class StorageLocation
{
    internal static readonly string RequestFile = Path.Combine(OmegaPaths.Local, "Omega-move.txt");

    /// The junction's target, or null when %LOCALAPPDATA%\Omega is a plain folder (the default).
    internal static string? Custom
    {
        get
        {
            try { return new DirectoryInfo(OmegaPaths.Root).LinkTarget is { } target ? Path.GetFullPath(target) : null; }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return null; }
        }
    }

    /// Where the files are now.
    internal static string Current => Custom ?? OmegaPaths.Root;

    internal static long SizeOf(string folder)
    {
        try
        {
            return new DirectoryInfo(folder).EnumerateFiles("*", new EnumerationOptions
            { RecurseSubdirectories = true, IgnoreInaccessible = true, AttributesToSkip = FileAttributes.ReparsePoint }).Sum(f => f.Length);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return 0; }
    }

    internal static string Gb(long bytes) => (bytes / 1073741824.0).ToString("0.0") + " GB";

    /// Checks a destination the player picked ("" = the default). Returns the folder the files
    /// go to (a chosen folder that is not empty gets an Omega folder inside it), or throws with
    /// what to tell them.
    internal static string? Destination(string picked)
    {
        // null: the files are there already.
        string from = Current;
        if (picked.Trim().Length == 0)
            return Custom is null ? null : OmegaPaths.Root;
        string to = Path.GetFullPath(picked.Trim()).TrimEnd('\\');
        if (Same(to, OmegaPaths.Root))
            return Custom is null ? null : OmegaPaths.Root;
        if (Same(to, from)) return null;
        if (Directory.Exists(to) && Directory.EnumerateFileSystemEntries(to).Any())
            to = Path.Combine(to, "Omega");
        if (Same(to, from)) return null;
        if (Inside(to, from) || Inside(from, to) || Inside(to, OmegaPaths.Root))
            throw new InvalidOperationException("Choose a folder outside Omega's current folder.");
        var drive = new DriveInfo(Path.GetPathRoot(to)!);
        if (drive.DriveType != DriveType.Fixed)
            throw new InvalidOperationException("Choose a folder on a drive inside this PC (not a network or removable drive).");
        if (Directory.Exists(to) && Directory.EnumerateFileSystemEntries(to).Any())
            throw new InvalidOperationException($"{to} is not empty. Choose an empty folder.");
        bool sameDrive = string.Equals(Path.GetPathRoot(to), Path.GetPathRoot(from), StringComparison.OrdinalIgnoreCase);
        long size = SizeOf(from);
        if (!sameDrive && drive.AvailableFreeSpace < size + (2L << 30))
            throw new InvalidOperationException($"{drive.Name} has {Gb(drive.AvailableFreeSpace)} free; Omega's files take {Gb(size)}.");
        return to;
    }

    internal static bool Same(string a, string b) =>
        string.Equals(a.TrimEnd('\\'), b.TrimEnd('\\'), StringComparison.OrdinalIgnoreCase);

    private static bool Inside(string path, string folder) =>
        path.StartsWith(folder.TrimEnd('\\') + "\\", StringComparison.OrdinalIgnoreCase);

    /// Asks for a move at the next start, and starts that launcher once this one has closed.
    internal static void Request(string to)
    {
        File.WriteAllText(RequestFile, (Same(to, OmegaPaths.Root) ? "" : to) + "\n");
        if (Environment.ProcessPath is { } exe)
            Process.Start(new ProcessStartInfo(exe) { UseShellExecute = false, ArgumentList = { "--after", Environment.ProcessId.ToString() } })?.Dispose();
    }

    /// At the launcher's start: does a requested move. Returns false when the launcher should
    /// not go on (the game runs, or the move stopped; what to do was shown).
    internal static bool RunPending(string[] args)
    {
        if (!File.Exists(RequestFile) || Environment.GetEnvironmentVariable("OMEGA_LAUNCHER_STATE") is { Length: > 0 }) return true;
        // The launcher that asked for the move closes first: its files are in the folder.
        int at = Array.FindIndex(args, a => a.Equals("--after", StringComparison.OrdinalIgnoreCase));
        if (at >= 0 && at + 1 < args.Length && int.TryParse(args[at + 1], out int pid))
        {
            try { using var old = Process.GetProcessById(pid); old.WaitForExit(30000); }
            catch (ArgumentException) { }
        }
        foreach (var name in Launcher.RunnerProcessNames)
        {
            var running = Process.GetProcessesByName(name);
            foreach (var p in running) p.Dispose();
            if (running.Length != 0)
            {
                MessageBox.Show("Omega's files are being moved to a new storage location. Close the game, then open the launcher again.",
                    "Omega VI Launcher", MessageBoxButtons.OK, MessageBoxIcon.Information);
                return false;
            }
        }
        string[] lines = File.ReadAllLines(RequestFile);
        string to = lines.Length > 0 && lines[0].Trim().Length > 0 ? lines[0].Trim() : OmegaPaths.Root;
        string from = lines.Length > 1 && lines[1].Trim().Length > 0 ? lines[1].Trim() : Current;
        if (lines.Length < 2) File.WriteAllText(RequestFile, (Same(to, OmegaPaths.Root) ? "" : to) + "\n" + from + "\n");

        using var form = new MoveForm(from, to);
        Application.Run(form);
        if (form.Error is null)
        {
            File.Delete(RequestFile);
            return true;
        }
        var answer = MessageBox.Show(
            $"Moving Omega's files from {from} to {to} stopped:\n\n{form.Error}\n\nYes: try again the next time the launcher opens.\nNo: stay in {from} (what was moved already stays in {to}).",
            "Omega VI Launcher", MessageBoxButtons.YesNo, MessageBoxIcon.Warning);
        if (answer == DialogResult.No)
        {
            File.Delete(RequestFile);
            if (!Directory.Exists(OmegaPaths.Root) && Directory.Exists(from) && !Same(from, OmegaPaths.Root)) Junction(from);
            return true;
        }
        return false;
    }

    /// The move itself (on MoveForm's worker thread): from → to, then the junction.
    internal static void Move(string from, string to, Action<double, string> progress)
    {
        // %LOCALAPPDATA%\Omega as a junction is only the way in: removed (not what it points to).
        if (new DirectoryInfo(OmegaPaths.Root) is { Exists: true, LinkTarget: not null })
            Directory.Delete(OmegaPaths.Root);
        if (Directory.Exists(from))
        {
            bool sameDrive = string.Equals(Path.GetPathRoot(to), Path.GetPathRoot(from), StringComparison.OrdinalIgnoreCase);
            if (Directory.Exists(to) && !Directory.EnumerateFileSystemEntries(to).Any()) Directory.Delete(to);
            if (sameDrive && !Directory.Exists(to))
            {
                progress(0.5, "Moving (the same drive: a rename)");
                Directory.CreateDirectory(Path.GetDirectoryName(to)!);
                // A rename fails while anything in the folder is open (the closing launcher's
                // WebView2 for a few seconds): tried again for up to 30 s.
                for (int attempt = 0; ; attempt++)
                {
                    try { Directory.Move(from, to); break; }
                    catch (Exception e) when (attempt < 10 && e is IOException or UnauthorizedAccessException)
                    {
                        progress(0.5, "Waiting for files still in use…");
                        Thread.Sleep(3000);
                    }
                }
            }
            else
            {
                Robocopy(from, to, progress);
            }
        }
        if (!Same(to, OmegaPaths.Root))
        {
            if (Directory.Exists(OmegaPaths.Root) && !Directory.EnumerateFileSystemEntries(OmegaPaths.Root).Any())
                Directory.Delete(OmegaPaths.Root);
            Junction(to);
        }
    }

    private static void Robocopy(string from, string to, Action<double, string> progress)
    {
        long total = Math.Max(1, SizeOf(from));
        var start = new ProcessStartInfo("robocopy.exe")
        {
            UseShellExecute = false, CreateNoWindow = true,
            RedirectStandardOutput = true, RedirectStandardError = true,
        };
        foreach (var a in new[] { from, to, "/E", "/MOVE", "/COPY:DAT", "/DCOPY:DAT", "/XJ", "/R:2", "/W:1", "/MT:8", "/NP", "/NFL", "/NDL", "/NJH", "/NJS" })
            start.ArgumentList.Add(a);
        // The launcher that asked for the move has closed, but its WebView2 processes hold
        // launcher\WebView2 for a few seconds more: what they held is moved by another pass.
        int exitCode = 0;
        for (int pass = 0; pass < 8; pass++)
        {
            if (pass > 0)
            {
                progress((double)Math.Max(0, total - SizeOf(from)) / total, "Waiting for files still in use…");
                Thread.Sleep(3000);
            }
            using var robocopy = Process.Start(start)!;
            robocopy.OutputDataReceived += (_, _) => { };
            robocopy.ErrorDataReceived += (_, _) => { };
            robocopy.BeginOutputReadLine();
            robocopy.BeginErrorReadLine();
            while (!robocopy.WaitForExit(1000))
            {
                long left = Directory.Exists(from) ? SizeOf(from) : 0;
                long done = Math.Max(0, total - left);
                progress((double)done / total, $"{Gb(done)} of {Gb(total)}");
            }
            exitCode = robocopy.ExitCode;
            if (!Directory.Exists(from) || !Directory.EnumerateFiles(from, "*", SearchOption.AllDirectories).Any()) break;
        }
        // Robocopy: 0-7 is success (8 and above: some files could not be copied).
        if (Directory.Exists(from) && Directory.EnumerateFiles(from, "*", SearchOption.AllDirectories).Any())
            throw new IOException($"Some files could not be moved (robocopy {exitCode}); a program may be using them. They are still in {from}.");
        if (Directory.Exists(from)) Directory.Delete(from, recursive: true);
    }

    private static void Junction(string target)
    {
        var start = new ProcessStartInfo("cmd.exe") { UseShellExecute = false, CreateNoWindow = true };
        foreach (var a in new[] { "/d", "/c", "mklink", "/J", OmegaPaths.Root, target }) start.ArgumentList.Add(a);
        using var mklink = Process.Start(start)!;
        mklink.WaitForExit();
        if (mklink.ExitCode != 0 || Custom is null)
            throw new IOException($"Could not link {OmegaPaths.Root} to {target}.");
    }

    /// The progress window of a move.
    private sealed class MoveForm : Form
    {
        private readonly Label text = new() { Dock = DockStyle.Top, Height = 64, ForeColor = Color.FromArgb(241, 234, 246) };
        private readonly ProgressBar bar = new() { Dock = DockStyle.Top, Height = 14, Maximum = 1000 };
        internal string? Error { get; private set; }

        internal MoveForm(string from, string to)
        {
            Text = "Omega VI Launcher: moving Omega's files";
            FormBorderStyle = FormBorderStyle.FixedDialog;
            MaximizeBox = MinimizeBox = false;
            ControlBox = false;
            StartPosition = FormStartPosition.CenterScreen;
            ClientSize = new Size(560, 120);
            BackColor = Color.FromArgb(24, 18, 34);
            Padding = new Padding(18);
            Font = new Font("Segoe UI", 10f);
            text.Text = $"Moving Omega's files\nfrom {from}\nto {to}";
            Controls.Add(bar);
            Controls.Add(text);
            Shown += async (_, _) =>
            {
                try
                {
                    await Task.Run(() => StorageLocation.Move(from, to, (fraction, what) => BeginInvoke(() =>
                    {
                        bar.Value = (int)Math.Clamp(fraction * 1000, 0, 1000);
                        text.Text = $"Moving Omega's files to {to}\n{what}\nDon't start the game until this is done.";
                    })));
                }
                catch (Exception e) when (e is IOException or UnauthorizedAccessException or InvalidOperationException)
                {
                    Error = e.Message;
                }
                Close();
            };
        }
    }
}
