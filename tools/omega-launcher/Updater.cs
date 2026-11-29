using System.Diagnostics;

namespace OmegaLauncher;

/// The launcher's version (commit count, commit, its date and when this copy
/// was last updated) in a small tag at the bottom left, and updates from the
/// checkout's upstream branch: checked at start, then pulled, rebuilt,
/// installed and the launcher reopened by a script that runs after the
/// launcher has closed (it cannot rebuild its own executable while running).
internal sealed partial class Launcher
{
    private readonly Label versionTag = new();
    private readonly LinkLabel updateLink = new();
    private int updatesWaiting;
    private static readonly string UpdatedFile = Path.Combine(StateDir, "updated.txt");

    /// The bottom strip; called once the rest of the window is made.
    private void InitializeUpdates()
    {
        var strip = new Panel { Dock = DockStyle.Bottom, Height = 24, Padding = new Padding(10, 4, 10, 2), BackColor = BackColor };
        versionTag.AutoSize = true;
        versionTag.Dock = DockStyle.Left;
        versionTag.Font = new Font("Segoe UI", 8);
        versionTag.ForeColor = Muted;
        versionTag.Text = VersionText();
        updateLink.AutoSize = true;
        updateLink.Dock = DockStyle.Right;
        updateLink.Font = new Font("Segoe UI", 8);
        updateLink.LinkColor = Accent;
        updateLink.ActiveLinkColor = Ink;
        updateLink.VisitedLinkColor = Accent;
        updateLink.Text = repo is null ? "" : "Check for updates";
        updateLink.LinkClicked += (_, _) =>
        {
            if (updatesWaiting > 0)
                StartUpdate();
            else
                CheckForUpdates();
        };
        strip.Controls.Add(versionTag);
        strip.Controls.Add(updateLink);
        Controls.Add(strip);
        // The page fills what the strip leaves.
        foreach (Control control in Controls)
            if (control.Dock == DockStyle.Fill)
                control.BringToFront();
        string? count = Git("rev-list", "--count", "HEAD");
        if (count is not null)
            Text = $"Omega Launcher v{count}";
        CheckForUpdates();
    }

    /// `v<commits> · <commit> · <commit date> · updated <date>`.
    private string VersionText()
    {
        string? sha = Git("rev-parse", "--short=7", "HEAD");
        if (sha is null)
            return "Omega Launcher · version unknown (not a git checkout)";
        string? count = Git("rev-list", "--count", "HEAD");
        string? date = Git("log", "-1", "--format=%cd", "--date=format:%d %b %Y %H:%M");
        string text = $"v{count} · {sha} · {date}";
        try
        {
            string[] lines = File.ReadAllLines(UpdatedFile);
            if (lines.Length > 0 && DateTime.TryParse(lines[0], null, System.Globalization.DateTimeStyles.RoundtripKind, out DateTime when))
                text += $" · updated {when.ToLocalTime():dd MMM yyyy HH:mm}";
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
        }
        return text;
    }

    /// Asks the upstream branch, in the background, how many commits it has
    /// that this checkout does not.
    private void CheckForUpdates()
    {
        if (repo is null)
            return;
        updateLink.Text = "Checking for updates…";
        Task.Run(() =>
        {
            bool fetched = Git(TimeSpan.FromSeconds(60), "fetch", "--quiet") is not null;
            string? behind = fetched ? Git("rev-list", "--count", "HEAD..@{u}") : null;
            return behind;
        }).ContinueWith(task =>
        {
            if (IsDisposed)
                return;
            string? behind = task.IsCompletedSuccessfully ? task.Result : null;
            if (behind is null || !int.TryParse(behind, out int n))
            {
                updatesWaiting = 0;
                updateLink.Text = "Could not check for updates · retry";
                return;
            }
            updatesWaiting = n;
            updateLink.Text = n > 0
                ? $"Update available: {n} new commit{(n == 1 ? "" : "s")} · update now"
                : "Up to date · check again";
        }, TaskScheduler.FromCurrentSynchronizationContext());
    }

    /// Pulls, rebuilds and reinstalls with a script that waits for this
    /// window to close, then reopens the launcher.
    private void StartUpdate()
    {
        if (repo is null)
            return;
        if (Process.GetProcessesByName("victory").Length > 0)
        {
            status.Text = "Close Victory before updating.";
            return;
        }
        string? changes = Git("status", "--porcelain", "--untracked-files=no");
        if (changes is null || changes.Length > 0)
        {
            status.Text = "The checkout has local changes, so the update was not started (nothing was changed).";
            return;
        }
        string shortcuts = new[] { Environment.CurrentDirectory, Directory.GetParent(repo)?.FullName, repo }
            .FirstOrDefault(dir => dir is not null && File.Exists(Path.Combine(dir, "Omega Launcher.lnk"))) ?? repo;
        string script = Path.Combine(Path.GetTempPath(), $"omega-update-{Guid.NewGuid():N}.ps1");
        try
        {
            File.WriteAllText(script, UpdateScript);
            var start = new ProcessStartInfo("powershell.exe") { UseShellExecute = true, WorkingDirectory = repo };
            foreach (string argument in new[]
            {
                "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", script,
                "-LauncherPid", Environment.ProcessId.ToString(), "-Repo", repo,
                "-ShortcutDir", shortcuts, "-StateDir", StateDir
            })
                start.ArgumentList.Add(argument);
            Process.Start(start)?.Dispose();
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            status.Text = "Could not start the update. " + e.Message;
            return;
        }
        Close();
    }

    private string? Git(params string[] args) => Git(TimeSpan.FromSeconds(15), args);

    /// `git <args>` in the checkout: its output, or `null` if it failed.
    private string? Git(TimeSpan timeout, params string[] args)
    {
        if (repo is null)
            return null;
        var start = new ProcessStartInfo("git")
        {
            WorkingDirectory = repo,
            UseShellExecute = false,
            RedirectStandardOutput = true,
            CreateNoWindow = true,
        };
        foreach (string arg in args)
            start.ArgumentList.Add(arg);
        try
        {
            using var git = Process.Start(start);
            if (git is null)
                return null;
            Task<string> output = git.StandardOutput.ReadToEndAsync();
            if (!git.WaitForExit(timeout))
            {
                git.Kill(true);
                return null;
            }
            return git.ExitCode == 0 ? output.Result.Trim() : null;
        }
        catch (Exception e) when (e is System.ComponentModel.Win32Exception or InvalidOperationException or IOException)
        {
            return null;
        }
    }

    /// Runs after the launcher closed: pull, build, install, record, reopen.
    private const string UpdateScript = """
        param([int]$LauncherPid, [string]$Repo, [string]$ShortcutDir, [string]$StateDir)
        $ErrorActionPreference = 'Stop'
        $Host.UI.RawUI.WindowTitle = 'Omega Launcher update'
        function Say([string]$Text) { Write-Host "[$(Get-Date -Format HH:mm:ss)] $Text" -ForegroundColor Cyan }
        $launcher = Join-Path $Repo 'target\omega-launcher\Omega Launcher.exe'
        $done = $false
        try {
            Say 'Waiting for the launcher to close...'
            try { Wait-Process -Id $LauncherPid -Timeout 60 } catch { }
            if (Get-Process victory -ErrorAction SilentlyContinue) { throw 'Victory is running. Close it and update again.' }
            $before = (git -C $Repo rev-parse --short=7 HEAD)
            Say "Pulling the newest commits (now at $before)..."
            git -C $Repo pull --ff-only
            if ($LASTEXITCODE) { throw 'git pull failed (local commits or changes?). Nothing was rebuilt.' }
            $after = (git -C $Repo rev-parse --short=7 HEAD)
            Say "Now at $after."
            if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
                # A toolchain kept beside the checkout (runtime\build\victory-tools, or
                # VICTORY_TOOLS), else rustup's own folder when it is not on PATH.
                $places = @()
                if ($env:VICTORY_TOOLS) { $places += $env:VICTORY_TOOLS }
                $dir = Split-Path $Repo -Parent
                while ($dir) { $places += (Join-Path $dir 'victory-tools'); $dir = Split-Path $dir -Parent }
                $tools = $places | Where-Object { Test-Path (Join-Path $_ 'cargo\bin\cargo.exe') } | Select-Object -First 1
                $rustup = Join-Path $env:USERPROFILE '.cargo\bin'
                if (-not $tools -and (Test-Path (Join-Path $rustup 'cargo.exe'))) {
                    $env:Path = $rustup + ';' + $env:Path
                }
                if (-not $tools -and -not (Get-Command cargo -ErrorAction SilentlyContinue)) { throw 'cargo was not found: install Rust with rustup.' }
            }
            if ($tools) {
                $env:RUSTUP_HOME = Join-Path $tools 'rustup'
                $env:CARGO_HOME = Join-Path $tools 'cargo'
                $env:Path = (Join-Path $tools 'cargo\bin') + ';' + $env:Path
                $lld = Get-ChildItem (Join-Path $tools 'rustup\toolchains') -Recurse -Filter rust-lld.exe -ErrorAction SilentlyContinue | Select-Object -First 1
                if ($lld) { $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER = $lld.FullName }
                $sdk = Join-Path $tools 'sdk'
                if (Test-Path $sdk) { $env:LIB = "$sdk\crt\lib\x86_64;$sdk\sdk\lib\um\x86_64;$sdk\sdk\lib\ucrt\x86_64" }
            }
            Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue
            Say 'Building Victory and the launcher...'
            & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $Repo 'Build-Victory.ps1') -ShortcutDirectory $ShortcutDir
            if ($LASTEXITCODE) { throw 'Build-Victory.ps1 failed.' }
            if (Test-Path (Join-Path $Repo 'target\diag\victory.exe')) {
                Say 'Building the diagnostics build...'
                Push-Location $Repo
                try { cargo build --locked --profile diag --features diagnostics -p victory; $code = $LASTEXITCODE } finally { Pop-Location }
                if ($code) { throw 'The diagnostics build failed.' }
            }
            if (Test-Path (Join-Path $env:LOCALAPPDATA 'victory\nvidia-runner\omega-options-v1\omega-branding-v1')) {
                Say 'Building and installing the NVIDIA runner...'
                & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $Repo 'scripts\Build-OmegaNvidia.ps1')
                if ($LASTEXITCODE) { throw 'Build-OmegaNvidia.ps1 failed.' }
            }
            New-Item -ItemType Directory -Force $StateDir | Out-Null
            [IO.File]::WriteAllText((Join-Path $StateDir 'updated.txt'), (Get-Date).ToUniversalTime().ToString('o') + "`n" + $after + "`n")
            Say "Updated from $before to $after. If the shaders changed, the first start prepares them again."
            $done = $true
        } catch {
            Write-Host $_ -ForegroundColor Red
        }
        if (Test-Path $launcher) {
            Say 'Opening the launcher...'
            Start-Process -FilePath $launcher -WorkingDirectory $ShortcutDir
        }
        if ($done) { Start-Sleep -Seconds 4 } else {
            Write-Host 'The update did not finish; the launcher was opened as it was.' -ForegroundColor Yellow
            Read-Host 'Press Enter to close this window'
        }
        Remove-Item -LiteralPath $MyInvocation.MyCommand.Path -ErrorAction SilentlyContinue
        """;
}
