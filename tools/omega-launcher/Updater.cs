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
    private readonly LinkLabel verifyLink = new();
    private int updatesWaiting;
    private bool upToDate;
    internal static readonly string UpdatedFile = Path.Combine(StateDir, "updated.txt");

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
            else if (upToDate)
            {
                // Nothing new on GitHub (or this checkout is ahead of it): the click
                // used to only check again, which looked like a button that did nothing.
                if (MessageBox.Show(this, "Omega VI is up to date with GitHub.\n\nRebuild and reinstall the Darner runner and the launcher anyway?",
                        "Omega VI Launcher update", MessageBoxButtons.YesNo, MessageBoxIcon.Question) == DialogResult.Yes)
                    StartUpdate();
                else
                    CheckForUpdates();
            }
            else
                CheckForUpdates();
        };
        verifyLink.AutoSize = true;
        verifyLink.Dock = DockStyle.Right;
        verifyLink.Font = updateLink.Font;
        verifyLink.LinkColor = Accent;
        verifyLink.ActiveLinkColor = Ink;
        verifyLink.VisitedLinkColor = Accent;
        verifyLink.Padding = new Padding(0, 0, 14, 0);
        verifyLink.Text = repo is null ? "" : "Verify files";
        verifyLink.LinkClicked += (_, _) => VerifyFiles();
        strip.Controls.Add(versionTag);
        strip.Controls.Add(verifyLink);
        strip.Controls.Add(updateLink);
        Controls.Add(strip);
        // The page fills what the strip leaves.
        foreach (Control control in Controls)
            if (control.Dock == DockStyle.Fill)
                control.BringToFront();
        if (ShortVersion() is { } version)
            Text = $"Omega VI Launcher {version}";
        CheckForUpdates();
    }

    /// What build.ps1 baked in: the checkout's commit count and short commit
    /// when this launcher was built (`null` for a build without them).
    internal static string? BuiltMetadata(string key) =>
        typeof(Launcher).Assembly.GetCustomAttributes(typeof(System.Reflection.AssemblyMetadataAttribute), false)
            .OfType<System.Reflection.AssemblyMetadataAttribute>()
            .FirstOrDefault(a => a.Key == key)?.Value is { Length: > 0 } value ? value : null;

    internal static readonly string? BuiltVersion = BuiltMetadata("OmegaVersion");
    internal static readonly string? BuiltCommit = BuiltMetadata("OmegaCommit");

    /// `v<commits>`: the version this launcher was built from, else the checkout's.
    private string? ShortVersion() =>
        (BuiltVersion ?? Git("rev-list", "--count", "HEAD")) is { } count ? $"v{count}" : null;

    /// `v<commits> · <commit> · <commit date> · updated <date>`, for the
    /// commit this launcher was built from; a checkout that has moved on
    /// since (pulled but not rebuilt) is named after it.
    private string VersionText()
    {
        string? head = Git("rev-parse", "--short=7", "HEAD");
        string? sha = BuiltCommit ?? head;
        if (sha is null)
            return "Omega VI Launcher · version unknown (not a git checkout)";
        string? count = BuiltVersion ?? Git("rev-list", "--count", "HEAD");
        string? date = Git("log", "-1", "--format=%cd", "--date=format:%d %b %Y %H:%M", sha);
        string text = $"v{count} · {sha}" + (date is null ? "" : $" · {date}");
        if (BuiltCommit is not null && head is not null && !head.Equals(BuiltCommit, StringComparison.OrdinalIgnoreCase))
            text += $" · checkout at v{Git("rev-list", "--count", "HEAD")}, rebuild to update";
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
                upToDate = false;
                updateLink.Text = "Could not check for updates · retry";
                return;
            }
            updatesWaiting = n;
            upToDate = n == 0;
            updateLink.Text = n > 0
                ? $"Update available: {n} new commit{(n == 1 ? "" : "s")} · update now"
                : "Up to date · check again";
        }, TaskScheduler.FromCurrentSynchronizationContext());
    }

    /// Pulls, rebuilds and reinstalls in the update window (Web/UpdateWindow.cs),
    /// which waits for this window to close, then reopens the launcher.
    private void StartUpdate(bool overwrite = false)
    {
        if (repo is null)
            return;
        if (VictoryIsRunning())
        {
            MessageBox.Show(this, "Close the game before updating.", "Omega VI Launcher update", MessageBoxButtons.OK, MessageBoxIcon.Information);
            return;
        }
        string? changes = Git("status", "--porcelain", "--untracked-files=no");
        if (changes is null)
        {
            MessageBox.Show(this, "Could not read the checkout with git, so the update was not started.", "Omega VI Launcher update", MessageBoxButtons.OK, MessageBoxIcon.Warning);
            return;
        }
        if (changes.Length > 0 && !overwrite)
        {
            string list = string.Join("\n", changes.Split('\n').Take(12));
            if (MessageBox.Show(this,
                    "These files of the checkout have local changes:\n\n" + list +
                    "\n\nOverwrite them with the update? They are kept in a git stash first (git stash list), so nothing is lost.",
                    "Omega VI Launcher update", MessageBoxButtons.YesNo, MessageBoxIcon.Question) != DialogResult.Yes)
            {
                status.Text = "The update was not started (nothing was changed).";
                return;
            }
            overwrite = true;
        }
        string shortcuts = new[] { Environment.CurrentDirectory, Directory.GetParent(repo)?.FullName, repo }
            .FirstOrDefault(dir => dir is not null && (File.Exists(Path.Combine(dir, "Omega VI Launcher.lnk")) || File.Exists(Path.Combine(dir, "Omega Launcher.lnk")))) ?? repo;
        if (Web.UpdateWindow.Start(repo, shortcuts, overwrite) is { } error)
        {
            MessageBox.Show(this, "Could not start the update. " + error, "Omega VI Launcher update", MessageBoxButtons.OK, MessageBoxIcon.Error);
            return;
        }
        Close();
    }

    /// Checks the checkout (git's objects, local changes to tracked files,
    /// commits waiting upstream) and the built files, and offers a repair: the
    /// update with local changes overwritten (stashed first), which rebuilds
    /// and reinstalls everything even when nothing new was downloaded.
    private void VerifyFiles()
    {
        if (repo is null)
            return;
        if (VictoryIsRunning())
        {
            status.Text = "Close the game before verifying the files.";
            return;
        }
        verifyLink.Text = "Verifying…";
        verifyLink.Enabled = false;
        Task.Run(() =>
        {
            var problems = new List<string>();
            if (Git(TimeSpan.FromMinutes(3), "fsck", "--no-progress", "--connectivity-only") is null)
                problems.Add("git reports damaged or missing objects in the checkout.");
            string? changes = Git("status", "--porcelain", "--untracked-files=no");
            if (changes is null)
                problems.Add("git could not read the checkout.");
            else if (changes.Length > 0)
            {
                string[] lines = changes.Split('\n');
                problems.Add($"{lines.Length} file{(lines.Length == 1 ? "" : "s")} of the checkout differ from the commit:\n  "
                    + string.Join("\n  ", lines.Take(8)) + (lines.Length > 8 ? "\n  …" : ""));
            }
            foreach ((string path, string name) in new[]
            {
                (Path.Combine(DarnerRunnerDir, "darner.exe"), "the Darner runner (darner.exe)"),
                (Path.Combine(DarnerRunnerDir, "omega-darner-v1"), "the Darner runner's install mark"),
                (Path.Combine(repo, "target", "omega-launcher", "Omega Launcher.exe"), "the launcher"),
            })
                if (!File.Exists(path))
                    problems.Add($"{name} is missing.");
            string? behind = Git("rev-list", "--count", "HEAD..@{u}");
            if (behind is not null && behind != "0")
                problems.Add($"{behind} newer commit{(behind == "1" ? " is" : "s are")} waiting on GitHub.");
            return problems;
        }).ContinueWith(task =>
        {
            if (IsDisposed)
                return;
            verifyLink.Text = "Verify files";
            verifyLink.Enabled = true;
            List<string> problems = task.IsCompletedSuccessfully ? task.Result : ["The check itself failed."];
            string text = problems.Count == 0
                ? "Everything checks out: the checkout matches its commit and the Darner runner and the launcher are built.\n\nRebuild and reinstall everything anyway?"
                : "Found:\n\n• " + string.Join("\n• ", problems)
                  + "\n\nRepair? Local changes are kept in a git stash (and NVIDIA source changes in backups beside the files), then everything is downloaded, rebuilt and reinstalled.";
            status.Text = problems.Count == 0 ? "Files verified: no problems found." : $"Files verified: {problems.Count} problem{(problems.Count == 1 ? "" : "s")} found.";
            if (MessageBox.Show(this, text, "Omega VI Launcher: verify files", MessageBoxButtons.YesNo,
                    problems.Count == 0 ? MessageBoxIcon.Information : MessageBoxIcon.Warning) == DialogResult.Yes)
                StartUpdate(overwrite: true);
        }, TaskScheduler.FromCurrentSynchronizationContext());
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

    /// Runs after the launcher closed: pull, build, install, record. With -Ui
    /// the update window (UpdateWindow, a copy of this launcher outside the
    /// folder being rebuilt) runs it hidden and reads its progress from lines
    /// starting `@@` (step, progress, finish, log, ok, fail), then reopens the
    /// launcher itself. Without -Ui (no WebView2) it shows the same steps in
    /// its own console window with Write-Progress, reopens the launcher and
    /// closes by itself. What git, cargo and dotnet print goes to `update.log`
    /// beside the settings either way.
    internal const string UpdateScript = """
        param([int]$LauncherPid, [string]$Repo, [string]$ShortcutDir, [string]$StateDir, [string]$Overwrite = '0', [switch]$Ui)
        $ErrorActionPreference = 'Stop'
        # UTF-8 for this window and the builds run in it: Build-OmegaNvidia.ps1
        # compares files with what `git show` prints, and decoded with the
        # console's own code page (437) a non-ASCII character of the source
        # (gameinput.rs has one) made it refuse ("Preserving local modifications").
        try { [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false) } catch { }
        if (-not $Ui) { $Host.UI.RawUI.WindowTitle = 'Omega VI Launcher update' }
        New-Item -ItemType Directory -Force $StateDir | Out-Null
        $log = Join-Path $StateDir 'update.log'
        # The log is for reading later: a file held open elsewhere (an editor, a log viewer)
        # is retried for a few seconds and then skipped, never the reason an update fails.
        function Log([string[]]$Lines, [switch]$New) {
            $text = ($Lines -join "`r`n") + "`r`n"
            for ($i = 0; $i -lt 20; $i++) {
                try { if ($New) { [IO.File]::WriteAllText($log, $text) } else { [IO.File]::AppendAllText($log, $text) }; return }
                catch { Start-Sleep -Milliseconds 250 }
            }
        }
        Log -New "Omega VI Launcher update, $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')"
        $launcher = Join-Path $Repo 'target\omega-launcher\Omega Launcher.exe'
        # The update window shows these names; keep them in step with UpdateWindow.Steps.
        # The weights are each step's share of the overall bar (the runner build is most of the time).
        $steps = @('Get ready', 'Download the update', 'Build the Darner runner', 'Build the launcher')
        $weights = @(0.02, 0.06, 0.80, 0.12)
        $step = 0
        $failed = $null
        $ok = $false

        function Mark([string]$Text) { [Console]::Out.WriteLine('@@' + ($Text -replace '[\r\n]+', ' ')); [Console]::Out.Flush() }

        function Bar([double]$Fraction) {
            $f = [math]::Max(0.0, [math]::Min(1.0, $Fraction))
            $n = [int][math]::Round($f * 30)
            '[' + ('#' * $n) + ('.' * (30 - $n)) + ']' + (' {0,3}%' -f [int]($f * 100))
        }

        function Show([double]$Part, [string]$Detail) {
            $Part = [math]::Max(0.0, [math]::Min(1.0, $Part))
            if ($Ui) { Mark ('progress|{0}|{1}' -f $Part.ToString([Globalization.CultureInfo]::InvariantCulture), $Detail); return }
            $overall = $weights[$step - 1] * $Part
            for ($i = 0; $i -lt $step - 1; $i++) { $overall += $weights[$i] }
            Write-Progress -Id 1 -Activity 'Updating Omega VI' -Status ('{0,3}%  Step {1} of {2}: {3}' -f [int]($overall * 100), $step, $steps.Count, $steps[$step - 1]) -PercentComplete ([int]($overall * 100))
            Write-Progress -Id 2 -ParentId 1 -Activity $steps[$step - 1] -Status ('{0,3}%  {1}' -f [int]($Part * 100), $Detail) -PercentComplete ([int]($Part * 100))
        }

        function Next {
            $script:step++
            if ($Ui) { Mark ('step|' + $script:step) }
            Show 0 'Starting...'
        }

        function Finish([string]$Note) {
            if ($Ui) { Mark ('finish|' + $Note); return }
            Write-Host ('  {0}  {1}' -f (Bar 1), $steps[$step - 1]) -ForegroundColor Green -NoNewline
            if ($Note) { Write-Host "  ($Note)" -ForegroundColor DarkGray } else { Write-Host '' }
        }

        function Note([string]$Text) {
            Log $Text
            if ($Ui) { Mark ('log|' + $Text) }
        }

        # Runs a program with its output kept in the log; $Watch turns what it
        # has printed so far into this step's progress (a fraction and a line).
        # The update window also gets each new line as it is printed.
        function Run([string]$File, [string[]]$Arguments, [string]$Directory, [scriptblock]$Watch) {
            $exe = Get-Command $File -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
            if (-not $exe) { throw "'$File' was not found." }
            Note ("---- " + $steps[$step - 1] + ": " + $exe.Source + ' ' + ($Arguments -join ' '))
            $out = [IO.Path]::GetTempFileName()
            $err = [IO.Path]::GetTempFileName()
            $quoted = $Arguments | ForEach-Object { if ($_ -match '[\s"]') { '"' + ($_ -replace '"', '\"') + '"' } else { $_ } }
            $p = Start-Process -FilePath $exe.Source -ArgumentList $quoted -WorkingDirectory $Directory -NoNewWindow -PassThru -RedirectStandardOutput $out -RedirectStandardError $err
            $null = $p.Handle
            $seen = @{ $out = 0; $err = 0 }
            # New lines of both files, the last (perhaps half-written) one only once the program has ended.
            $flush = {
                param([bool]$All)
                foreach ($f in @($out, $err)) {
                    $got = @(Get-Content -LiteralPath $f -ErrorAction SilentlyContinue)
                    $end = if ($All) { $got.Count } else { $got.Count - 1 }
                    for ($i = $seen[$f]; $i -lt $end; $i++) { Mark ('log|' + $got[$i]) }
                    if ($end -gt $seen[$f]) { $seen[$f] = $end }
                }
            }
            while (-not $p.HasExited) {
                Start-Sleep -Milliseconds 250
                $lines = @(Get-Content -LiteralPath $out, $err -ErrorAction SilentlyContinue)
                $state = & $Watch $lines
                Show $state[0] $state[1]
                if ($Ui) { & $flush $false }
            }
            $p.WaitForExit()
            if ($Ui) { & $flush $true }
            $lines = @(Get-Content -LiteralPath $out, $err -ErrorAction SilentlyContinue)
            if ($lines.Count) { Log $lines }
            Remove-Item -LiteralPath $out, $err -ErrorAction SilentlyContinue
            if ($p.ExitCode -ne 0) { $script:failed = $lines; throw ('{0} failed (exit code {1}).' -f $steps[$step - 1], $p.ExitCode) }
        }

        # The Darner build's progress as a fraction of its step. Since the shared build cache
        # (%LOCALAPPDATA%ictory\darner-target) an update compiles only Darner's own crates
        # (the lock's path packages, without a `source =` line), so those are what it counts
        # unless crates from crates.io compile too (an empty cache). The last crate, the darner
        # binary, then optimises and links with fat LTO on one core for minutes without a word:
        # a stage of its own from 85 % that creeps on toward 96 %, so it never looks stuck.
        function CargoProgress([string]$Lock) {
            $text = Get-Content -Raw -LiteralPath $Lock -ErrorAction SilentlyContinue
            $local = @{}
            $all = 0
            foreach ($block in @(($text -split '\[\[package\]\]') | Select-Object -Skip 1)) {
                $all++
                if ($block -notmatch '(?m)^source = ' -and $block -match 'name = "([^"]+)"' -and $Matches[1] -ne 'xtask') { $local[$Matches[1]] = $true }
            }
            $all = [math]::Max(1, $all)
            $own = [math]::Max(1, $local.Count)
            $memo = @{ LinkAt = $null }
            {
                param($lines)
                if ($lines | Where-Object { $_ -match '^\s*Finished ' }) { return @(1.0, 'Done') }
                $names = @($lines | Where-Object { $_ -match '^\s*Compiling ' } | ForEach-Object { $_ -replace '^\s*Compiling\s+(\S+).*$', '$1' })
                if (-not $names.Count) { return @(0.05, 'Checking what changed') }
                if ($names -contains 'darner') {
                    if (-not $memo.LinkAt) { $memo.LinkAt = [DateTime]::UtcNow }
                    $seconds = ([DateTime]::UtcNow - $memo.LinkAt).TotalSeconds
                    return @((0.85 + 0.11 * (1 - [math]::Exp(-$seconds / 240))), 'Optimising and linking the runner (takes a few minutes)')
                }
                $theirs = @($names | Where-Object { -not $local.ContainsKey($_) }).Count
                $total = if ($theirs -gt 0) { $all } else { $own }
                @((0.05 + 0.80 * [math]::Min(1.0, $names.Count / $total)), ('Compiling {0} ({1} of about {2} crates)' -f $names[-1], $names.Count, $total))
            }.GetNewClosure()
        }

        try {
            if (-not $Ui) {
                Write-Host ''
                Write-Host '  Omega VI Launcher update' -ForegroundColor Cyan
                Write-Host ''
            }
            Next
            if ($LauncherPid -gt 0) {
                Show 0.2 'Waiting for the launcher to close'
                try { Wait-Process -Id $LauncherPid -Timeout 60 } catch { }
            }
            # Any other launcher window of this checkout (a second one, or the one a failed
            # update reopened) keeps its executable locked and the launcher build failed
            # ("Access to the path is denied"): closed, given 10 s, then ended. The update
            # window runs from its own copy elsewhere, so it is not among them.
            Show 0.5 'Closing other launcher windows'
            $others = @(Get-Process 'Omega Launcher' -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $launcher })
            foreach ($o in $others) { [void]$o.CloseMainWindow() }
            foreach ($o in $others) { if (-not $o.WaitForExit(10000)) { Stop-Process -Id $o.Id -Force -ErrorAction SilentlyContinue } }
            # Darner (darner.exe) is the runner; victory.exe is a diagnostics build of the checkout's own.
            Show 0.8 'Checking that the game is closed'
            if (Get-Process victory, darner -ErrorAction SilentlyContinue) { throw 'The game is running. Close it and update again.' }
            $before = (git -C $Repo rev-parse --short=7 HEAD)
            Finish ''

            Next
            if ($Overwrite -eq '1' -and (git -C $Repo status --porcelain --untracked-files=no)) {
                Run 'git' @('-C', $Repo, 'stash', 'push', '-m', ('Omega update ' + (Get-Date -Format 'yyyy-MM-dd HH:mm'))) $Repo { param($lines) @(0.2, 'Keeping the local changes in a git stash') }
            }
            Run 'git' @('-C', $Repo, 'pull', '--ff-only') $Repo { param($lines) @(0.5, 'Downloading the new commits from GitHub') }
            $after = (git -C $Repo rev-parse --short=7 HEAD)
            $count = (git -C $Repo rev-list --count "$before..$after")
            if ($count -eq '0') { Finish ('Already up to date ({0})' -f $after) }
            else { Finish ('{0} new commit{1}, {2} -> {3}' -f $count, $(if ($count -eq '1') { '' } else { 's' }), $before, $after) }

            Next
            Show 0.01 'Finding the Rust toolchain'
            if (-not (Get-Command cargo -CommandType Application -ErrorAction SilentlyContinue)) {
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
                if (-not $tools -and -not (Get-Command cargo -CommandType Application -ErrorAction SilentlyContinue)) { throw 'cargo was not found: install Rust with rustup.' }
            }
            if ($tools) {
                $env:RUSTUP_HOME = Join-Path $tools 'rustup'
                $env:CARGO_HOME = Join-Path $tools 'cargo'
                $env:Path = (Join-Path $tools 'cargo\bin') + ';' + $env:Path
                $lld = Get-ChildItem (Join-Path $tools 'rustup\toolchains') -Recurse -Filter rust-lld.exe -ErrorAction SilentlyContinue | Select-Object -First 1
                if ($lld) { $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER = $lld.FullName }
                $sdk = Join-Path $tools 'sdk'
                if (Test-Path $sdk) { $env:LIB = "$sdk\crt\lib\x86_64;$sdk\sdk\lib\um\x86_64;$sdk\sdk\lib\ucrt\x86_64" }
                Note "Rust toolchain: $tools"
            }
            Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue
            Note ("cargo: " + (Get-Command cargo -CommandType Application -ErrorAction SilentlyContinue).Source + "; RUSTUP_HOME: " + $env:RUSTUP_HOME)
            $lock = Join-Path $Repo 'Cargo.lock'
            # The managed Darner source is the vendored release (third_party\darner) and Omega's
            # patches, reset at every build: its crates are the vendored Cargo.lock's.
            $vendoredLock = Join-Path $Repo 'third_party\darner\Cargo.lock'
            $cargo = CargoProgress $(if (Test-Path $vendoredLock) { $vendoredLock } else { $lock })
            Run 'powershell.exe' @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $Repo 'scripts\Build-OmegaDarner.ps1')) $Repo {
                param($lines)
                $state = & $cargo $lines
                if ($lines | Where-Object { $_ -match '^Installed ' }) { @(0.99, 'Installed') }
                elseif ($state[0] -ge 1) { @(0.97, 'Installing the runner') }
                elseif (-not ($lines | Where-Object { $_ -match '^\s*Compiling ' })) { @(0.04, 'Applying Omega''s Darner patches') }
                else { $state }
            }.GetNewClosure()
            Finish ''

            Next
            Run 'powershell.exe' @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $Repo 'Build-Victory.ps1'), '-LauncherOnly', '-ShortcutDirectory', $ShortcutDir) $Repo {
                param($lines)
                $text = $lines -join "`n"
                if ($text -match 'Omega (VI )?Launcher\.lnk') { @(0.98, 'Updating the shortcut') }
                elseif ($text -match 'target[\\/]omega-launcher') { @(0.9, 'Publishing the launcher') }
                elseif ($text -match 'Omega Launcher\.dll') { @(0.75, 'Compiling the launcher') }
                elseif ($text -match 'Restored') { @(0.5, 'Compiling the launcher') }
                elseif ($text -match 'Determining projects') { @(0.3, 'Restoring the launcher''s packages') }
                else { @(0.1, 'Building the launcher') }
            }
            Finish ''

            [IO.File]::WriteAllText((Join-Path $StateDir 'updated.txt'), (Get-Date).ToUniversalTime().ToString('o') + "`n" + $after + "`n")
            $version = (git -C $Repo rev-list --count HEAD)
            Log ('', ('Up to date: v{0} ({1})' -f $version, $after))
            if ($Ui) { Mark ('ok|{0}|{1}|{2}|{3}' -f $version, $after, $before, $count) } else {
                Write-Progress -Id 2 -Activity 'Done' -Completed
                Write-Progress -Id 1 -Activity 'Updating Omega VI' -Completed
                Write-Host ''
                Write-Host ('  Omega VI is up to date: v{0} ({1}).' -f $version, $after) -ForegroundColor Green
                Write-Host '  If the shaders changed, the first start prepares them again.' -ForegroundColor DarkGray
            }
            $ok = $true
        } catch {
            $why = $_.Exception.Message
            if ($Ui) { Mark ('fail|' + $why) }
            Log ('', ('FAILED: ' + $why))
            if (-not $Ui) {
                Write-Progress -Id 2 -Activity 'Stopped' -Completed
                Write-Progress -Id 1 -Activity 'Updating Omega VI' -Completed
                Write-Host ''
                if ($step -ge 1 -and $step -le $steps.Count) { Write-Host ('  {0}  {1}' -f (Bar 0), $steps[$step - 1]) -ForegroundColor Red }
                Write-Host ('  ' + $_.Exception.Message) -ForegroundColor Red
                if ($failed) {
                    Write-Host '  Its last lines:' -ForegroundColor DarkGray
                    $failed | Select-Object -Last 20 | ForEach-Object { Write-Host ('    ' + $_) -ForegroundColor DarkGray }
                }
                Write-Host ('  Full log: ' + $log) -ForegroundColor DarkGray
            }
        }
        # The update window reopens the launcher itself (and offers Retry after a failure).
        if ($Ui) { if ($ok) { exit 0 } else { exit 1 } }
        Write-Host ''
        if (Test-Path $launcher) {
            Write-Host '  Opening the launcher...' -ForegroundColor Cyan
            Start-Process -FilePath $launcher -WorkingDirectory $ShortcutDir
        }
        if ($ok) { Start-Sleep -Seconds 4 } else {
            Write-Host '  The update did not finish; the launcher was opened as it was.' -ForegroundColor Yellow
            # Closes by itself (a window left waiting for Enter piled up behind the game).
            Write-Host '  This window closes in 60 seconds. The full log stays in Open logs.' -ForegroundColor DarkGray
            Start-Sleep -Seconds 60
        }
        Remove-Item -LiteralPath $MyInvocation.MyCommand.Path -ErrorAction SilentlyContinue
        """;
}
