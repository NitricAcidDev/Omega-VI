using System.Diagnostics;
using System.Security.Cryptography;
using System.Text.Json;
using System.Text.Json.Serialization;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// The System check (Launcher.CollectChecks), its
/// fixes, and updates: checking GitHub, Verify files, and the update script
/// that pulls, rebuilds and reopens the launcher after it has closed.
internal sealed partial class Backend
{
    private List<Check> checks = [];
    private bool checking;
    private string? fixing;
    private string checkProgress = "";

    private async Task RunChecksAsync()
    {
        if (checking) return;
        checking = true;
        PushState();
        try
        {
            var inputs = new CheckInputs(GamePath() is { } exe ? Path.GetDirectoryName(exe) : null, repo,
                settings.CacheFolder?.Trim() ?? "", settings.StreamlineFolder?.Trim() ?? "", settings.Trainer,
                PreviewMode, PreviewMode ? PreviewRunnerExe() : null);
            checks = await Task.Run(() => CollectChecks(inputs));
        }
        catch (Exception error) { checks = [new("System check", Level.Warning, "The check itself failed: " + error.Message)]; }
        checking = false;
        PushState();
    }

    private async Task<object?> FixAsync(string fix)
    {
        if (fixing is not null) return null;
        switch (fix)
        {
            case "game": return new { show = "home", then = "browseGame" };
            case "repair": VerifyFiles(); return null;
            case "pagefile": Process.Start(new ProcessStartInfo("SystemPropertiesPerformance.exe") { UseShellExecute = true })?.Dispose(); return null;
            case "dotnet": WebLauncher.OpenExternal("https://dotnet.microsoft.com/download/dotnet/10.0"); return null;
            case "rust": WebLauncher.OpenExternal("https://rustup.rs"); return null;
            case "git": WebLauncher.OpenExternal("https://git-scm.com/download/win"); return null;
            case "driver":
                WebLauncher.OpenExternal(BestAdapter()?.Vendor switch
                {
                    "AMD" => "https://www.amd.com/en/support/download/drivers.html",
                    "Intel" => "https://www.intel.com/content/www/us/en/download-center/home.html",
                    _ => "https://www.nvidia.com/en-us/drivers/",
                });
                return null;
            case "vcredist" or "dlss" or "nvheap": break;
            default: throw new ArgumentException("Unknown fix " + fix);
        }

        fixing = fix;
        checkProgress = "";
        PushState();
        object? result = null;
        try
        {
            if (fix == "vcredist") await InstallVcRuntime();
            else if (fix == "nvheap") await RaiseShaderHeap();
            else await DownloadDlss();
            result = new { toast = "Done. Checking again…" };
        }
        catch (Exception error) when (error is IOException or HttpRequestException or UnauthorizedAccessException
            or System.ComponentModel.Win32Exception or TaskCanceledException or InvalidOperationException)
        {
            checkProgress = "That did not work: " + error.Message;
        }
        finally
        {
            fixing = null;
            await RunChecksAsync();
        }
        return result;
    }

    private void Progress(string text)
    {
        checkProgress = text;
        PushState();
    }

    private async Task InstallVcRuntime()
    {
        string file = Path.Combine(Path.GetTempPath(), "omega-vc_redist.x64.exe");
        using (var http = new HttpClient { Timeout = TimeSpan.FromMinutes(5) })
        using (var response = await http.GetAsync(VcRedistUrl, HttpCompletionOption.ResponseHeadersRead))
        {
            response.EnsureSuccessStatusCode();
            long total = response.Content.Headers.ContentLength ?? 0;
            await using var source = await response.Content.ReadAsStreamAsync();
            await using var target = File.Create(file);
            var buffer = new byte[81920];
            long got = 0;
            int read, shown = -1;
            while ((read = await source.ReadAsync(buffer)) > 0)
            {
                await target.WriteAsync(buffer.AsMemory(0, read));
                got += read;
                int percent = total > 0 ? (int)(got * 100 / total) : (int)(got / 1048576);
                if (percent == shown) continue;
                shown = percent;
                Progress(total > 0 ? $"Downloading the Visual C++ runtime from Microsoft · {percent}%"
                    : $"Downloading the Visual C++ runtime from Microsoft · {percent} MB");
            }
        }
        Progress("Installing the Visual C++ runtime (Windows may ask for permission)…");
        using var installer = Process.Start(new ProcessStartInfo(file, "/install /passive /norestart") { UseShellExecute = true })
            ?? throw new IOException("Could not start the installer.");
        await installer.WaitForExitAsync();
        try { File.Delete(file); } catch (IOException) { }
        if (installer.ExitCode is not (0 or 1638 or 3010))
            throw new IOException($"The installer ended with code {installer.ExitCode}.");
        Progress(installer.ExitCode == 3010 ? "Installed. Restart Windows to finish." : "");
    }

    /// The runner's own `nv-profile --mb 2048`, as administrator (Windows asks first): a driver
    /// profile "Darner (shader heap)" for darner.exe and omega.exe with the shader heap at 2 GiB.
    /// `omega.exe nv-profile --remove` (as administrator) takes it away. Only on the button,
    /// after the page's own question.
    private async Task RaiseShaderHeap()
    {
        Progress("Raising the NVIDIA shader heap to 2 GB (Windows asks for permission)…");
        var start = new ProcessStartInfo(RunnerExe, "nv-profile --mb 2048")
        {
            UseShellExecute = true, Verb = "runas", WindowStyle = ProcessWindowStyle.Hidden, WorkingDirectory = RunnerDir,
        };
        Process? run;
        try { run = Process.Start(start); }
        catch (System.ComponentModel.Win32Exception error) when (error.NativeErrorCode == 1223)
        {
            throw new InvalidOperationException("Windows' permission was not given; nothing changed.");
        }
        using (run)
        {
            if (run is null) throw new IOException("Could not start the runner.");
            await run.WaitForExitAsync();
            if (run.ExitCode != 0)
                throw new IOException($"nv-profile ended with code {run.ExitCode}.");
        }
        Progress("Set to 2 GB. It applies from the next start of the game.");
    }

    /// The runner's own `get-dlss`, which downloads Streamline from NVIDIA into the
    /// runner's home, where it looks for them.
    private async Task DownloadDlss()
    {
        Progress("Downloading the DLSS files from NVIDIA (about 120 MB)…");
        var start = new ProcessStartInfo(RunnerExe)
        {
            UseShellExecute = false, CreateNoWindow = true, RedirectStandardOutput = true, RedirectStandardError = true,
            WorkingDirectory = RunnerDir,
        };
        start.ArgumentList.Add("get-dlss");
        using var run = Process.Start(start) ?? throw new IOException("Could not start the runner.");
        Directory.CreateDirectory(StateDir);
        var output = run.StandardOutput.ReadToEndAsync();
        var errors = run.StandardError.ReadToEndAsync();
        await Task.WhenAll(output, errors, run.WaitForExitAsync());
        await File.WriteAllTextAsync(Path.Combine(StateDir, "get-dlss.log"), output.Result + Environment.NewLine + errors.Result);
        if (run.ExitCode != 0)
            throw new IOException($"get-dlss ended with code {run.ExitCode}. See get-dlss.log in Launcher logs.");
        Progress("");
    }

    // ---- Version and updates ----

    private int updatesWaiting;
    private bool upToDate;
    private bool checkingUpdates;
    private bool fetching;
    private bool verifying;
    private string updateText = "";

    /// Release and build numbers, followed by source and update details.
    private string VersionText()
    {
        string? head = Git("rev-parse", "--short=7", "HEAD");
        string? sha = BuiltCommit ?? head;
        string? count = BuiltVersion ?? Git("rev-list", "--count", "HEAD");
        string text = VersionLabel(count);
        if (text.Length == 0) text = "Version unknown";
        if (sha is not null)
        {
            text += $" · {sha}";
            if (Git("log", "-1", "--format=%cd", "--date=format:%d %b %Y %H:%M", sha) is { } date)
                text += $" · {date}";
        }
        if (BuiltCommit is not null && head is not null && !head.Equals(BuiltCommit, StringComparison.OrdinalIgnoreCase))
            text += $" · checkout at v{Git("rev-list", "--count", "HEAD")}, rebuild to update";
        try
        {
            string[] lines = File.ReadAllLines(UpdatedFile);
            if (lines.Length > 0 && DateTime.TryParse(lines[0], null, System.Globalization.DateTimeStyles.RoundtripKind, out DateTime when))
                text += $" · updated {when.ToLocalTime():dd MMM yyyy HH:mm}";
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        return text;
    }

    /// `quiet` (the timer) keeps the current text and buttons while it fetches.
    private void CheckForUpdates(bool quiet = false)
    {
        if (verifying || installingRunner || (quiet && fetching)) return;
        if (!quiet)
        {
            checkingUpdates = true;
            updateText = "Checking for updates…";
            PushState();
        }
        if (fetching) return; // a background check is running; its result is shown
        fetching = true;
        bool source = repo is not null;
        Task.Run(async () =>
            {
                if (!source) return await ComparePublishedCommitsAsync();
                string? count = Git(TimeSpan.FromSeconds(60), "fetch", "--quiet") is not null
                    ? Git("rev-list", "--count", "HEAD..@{u}") : null;
                return int.TryParse(count, out int number) ? number : (int?)null;
            })
            .ContinueWith(task =>
            {
                bool shown = checkingUpdates;
                checkingUpdates = fetching = false;
                int? behind = task.IsCompletedSuccessfully ? task.Result : null;
                if (behind is not int n)
                {
                    if (!shown) return; // a failed background check leaves the last result
                    updatesWaiting = 0;
                    upToDate = false;
                    updateText = source ? "Could not check for updates." : "GitHub could not compare this build with Main.";
                }
                else
                {
                    updatesWaiting = n;
                    upToDate = n == 0;
                    updateText = (n > 0 ? $"Update available: {n} new commit{(n == 1 ? "" : "s")}" : "Up to date") + $" · checked {DateTime.Now:HH:mm}";
                }
                PushState();
            }, TaskScheduler.FromCurrentSynchronizationContext());
    }

    /// Resets the checkout to GitHub (local changes go to a git stash) and rebuilds
    /// everything, whether or not there are new commits.
    private object? ForceUpdate()
    {
        if (repo is null) return null;
        if (RunnerIsRunning())
            return new { toast = "Close the game before updating." };
        return new
        {
            confirm = new
            {
                title = "Force update", text = "Download the newest Omega VI from GitHub and rebuild the runner and the launcher, even if it is up to date. Local changes to the checkout are kept in a git stash first.",
                yes = "Force update", no = "Cancel", danger = true,
                cmd = "update", args = new { overwrite = true, confirmed = true },
            },
        };
    }

    /// Pulls, rebuilds and reinstalls in the update window (UpdateWindow.cs), which waits
    /// for this window to close, then reopens the launcher.
    private object? StartUpdate(bool overwrite, bool confirmed)
    {
        if (installingRunner) return new { toast = "Wait for runner setup to finish." };
        if (repo is null)
        {
            WebLauncher.OpenExternal(ReleasesUrl);
            return null;
        }
        if (RunnerIsRunning())
            return new { toast = "Close the game before updating." };
        if (updatesWaiting == 0 && !confirmed && !overwrite)
            return new
            {
                confirm = new
                {
                    title = "Check for updates", text = "Check GitHub again and refresh the launcher? Omega reuses the installed runner if its files match the current build.",
                    yes = "Check and refresh", no = "Cancel", cmd = "update", args = new { confirmed = true },
                },
            };
        string? changes = Git("status", "--porcelain", "--untracked-files=no");
        if (changes is null)
            return new { toast = "Could not read the checkout with git, so the update was not started." };
        if (changes.Length > 0 && !overwrite)
            return new
            {
                confirm = new
                {
                    title = "Local changes", text = "These files of the checkout have local changes. Overwrite them with the update? They are kept in a git stash first (git stash list), so nothing is lost.",
                    list = changes.Split('\n').Take(12).ToArray(), yes = "Overwrite and update", no = "Cancel", danger = true,
                    cmd = "update", args = new { overwrite = true, confirmed = true },
                },
            };
        string shortcuts = new[] { Environment.CurrentDirectory, Directory.GetParent(repo)?.FullName, repo }
            .FirstOrDefault(dir => dir is not null && (File.Exists(Path.Combine(dir, "Omega VI Launcher.lnk")) || File.Exists(Path.Combine(dir, "Omega Launcher.lnk")))) ?? repo;
        if (UpdateWindow.Start(repo, shortcuts, overwrite) is { } error)
            return new { toast = "Could not start the update. " + error };
        window.OnUi(window.Close);
        return new { toast = "Updating: the launcher reopens when it is done." };
    }

    /// Checks the checkout and the built files, then offers a repair (the update with
    /// local changes stashed, which rebuilds everything).
    private void VerifyFiles()
    {
        if (repo is null || verifying) return;
        if (RunnerIsRunning())
        {
            window.Emit("toast", "Close the game before verifying the files.");
            return;
        }
        verifying = true;
        bool verifyPreview = PreviewMode;
        string? customStreamline = settings.StreamlineFolder;
        PushState();
        Task.Run(() =>
        {
            var problems = new List<string>();
            DropBrokenRemoteHeads();
            if (Git(TimeSpan.FromMinutes(3), "fsck", "--no-progress", "--connectivity-only") is null)
                problems.Add("git reports damaged or missing objects in the checkout.");
            string? changes = Git("status", "--porcelain", "--untracked-files=no");
            if (changes is null)
                problems.Add("git could not read the checkout.");
            else if (changes.Length > 0)
            {
                string[] lines = changes.Split('\n', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);
                problems.Add($"{lines.Length} file{(lines.Length == 1 ? "" : "s")} of the checkout differ from the commit:");
                problems.AddRange(lines.Take(8).Select(line => "    " + line));
                if (lines.Length > 8) problems.Add($"    … and {lines.Length - 8} more");
            }
            if (verifyPreview)
            {
                try
                {
                    var exe = PreviewRunnerExe();
                    if (exe is null) problems.Add("The Omega runner is missing.");
                    else VerifyPreviewSlot(Path.GetDirectoryName(exe)!, problems);
                }
                catch (Exception e) when (e is IOException or UnauthorizedAccessException)
                {
                    problems.Add("Could not read the preview installation. " + e.Message);
                }
                if (customStreamline?.Trim() is { Length: > 0 } folder && !PreviewStreamlinePresent(folder))
                    problems.Add("The selected Streamline folder is missing required DLLs. Change it under Settings → Folders.");
            }
            else
            {
                if (!File.Exists(RunnerExe)) problems.Add("The runner (omega.exe) is missing.");
                if (!File.Exists(RunnerMark)) problems.Add("The runner's install mark is missing.");
            }
            string launcher = verifyPreview ? PrimaryExeName : LegacyExeName;
            if (!File.Exists(Path.Combine(repo, "target", "omega-launcher", launcher)))
                problems.Add($"The launcher is missing ({launcher}).");
            string? behind = Git("rev-list", "--count", "HEAD..@{u}");
            if (behind is not null && behind != "0")
                problems.Add($"{behind} newer commit{(behind == "1" ? " is" : "s are")} waiting on GitHub.");
            return problems;
        }).ContinueWith(task =>
        {
            verifying = false;
            List<string> problems = task.IsCompletedSuccessfully ? task.Result : ["The check itself failed."];
            int count = problems.Count(p => !p.StartsWith(' '));
            string title = count == 0 ? "Files verified" : $"Files verified: {count} problem{(count == 1 ? "" : "s")}";
            statusNote = count == 0 ? "Files verified: everything checks out." : title + ".";
            PushState();
            window.Emit("confirm", new
            {
                title,
                text = problems.Count == 0
                    ? "Everything checks out: the checkout matches its commit and the runner and the launcher are built. Rebuild and reinstall everything anyway?"
                    : "Repair? Local changes are kept in a git stash, then everything is downloaded, rebuilt and reinstalled.",
                list = problems,
                yes = problems.Count == 0 ? "Rebuild" : "Repair", no = "Close", danger = problems.Count > 0,
                cmd = "update", args = new { overwrite = true, confirmed = true },
            });
        }, TaskScheduler.FromCurrentSynchronizationContext());
    }

    private sealed record PreviewReceipt([property: JsonPropertyName("files")] PreviewFile?[]? Files);
    private sealed record PreviewFile([property: JsonPropertyName("name")] string? Name,
        [property: JsonPropertyName("hash")] string? Hash);

    private static void VerifyPreviewSlot(string slot, List<string> problems)
    {
        PreviewFile?[]? files;
        try
        {
            files = JsonSerializer.Deserialize<PreviewReceipt>(File.ReadAllText(Path.Combine(slot, "installed.json")))?.Files;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException)
        {
            files = null;
        }
        if (files is null || files.Length == 0)
        {
            problems.Add("The preview installation receipt is missing or unreadable.");
            return;
        }

        var names = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        var invalid = new List<string>();
        foreach (var file in files)
        {
            if (file?.Name is not { Length: > 0 } name || file.Hash is not { Length: 64 } hash ||
                !hash.All(Uri.IsHexDigit) || name.Split('\\').Any(part =>
                    part.Length == 0 || part.EndsWith('.') || part.EndsWith(' ') ||
                    part.IndexOfAny(Path.GetInvalidFileNameChars()) >= 0) || !names.Add(name))
            {
                problems.Add("The preview installation receipt contains an invalid file entry.");
                return;
            }
            try
            {
                using var stream = File.OpenRead(Path.Combine(slot, name));
                if (!Convert.ToHexString(SHA256.HashData(stream)).Equals(hash, StringComparison.OrdinalIgnoreCase))
                    invalid.Add(name);
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException)
            {
                invalid.Add(name);
            }
        }

        foreach (string name in new[] { "omega.exe", "graphics.tsv", "SDL3.dll" })
            if (!names.Contains(name)) invalid.Add(name);
        if (invalid.Count > 0)
        {
            problems.Add($"{invalid.Count} preview file{(invalid.Count == 1 ? " is" : "s are")} missing or damaged.");
            problems.AddRange(invalid.Take(8).Select(name => "    " + name));
        }
        else if (File.ReadLines(Path.Combine(slot, "graphics.tsv")).Count(line =>
            line.Split('\t').Length >= 8) != 109)
        {
            problems.Add("The preview graphics catalog is incomplete.");
        }
    }

    /// A remote's HEAD that points at a branch the remote no longer has (left behind
    /// when a remote is removed or renamed) makes `git fsck` fail on every check,
    /// and the repair could never clear it. It is only a pointer, so it is removed;
    /// `git remote set-head <remote> -a` makes it again.
    private void DropBrokenRemoteHeads()
    {
        // for-each-ref skips a broken ref, so the remotes' folders are read instead.
        if (Git("rev-parse", "--path-format=absolute", "--git-common-dir") is not { Length: > 0 } common) return;
        string remotes = Path.Combine(common, "refs", "remotes");
        if (!Directory.Exists(remotes)) return;
        foreach (string folder in Directory.GetDirectories(remotes))
        {
            string head = $"refs/remotes/{Path.GetFileName(folder)}/HEAD";
            if (File.Exists(Path.Combine(folder, "HEAD"))
                && Git("symbolic-ref", "-q", head) is { Length: > 0 } target && Git("rev-parse", "-q", "--verify", target) is null)
                Git("symbolic-ref", "--delete", head);
        }
    }

    private string? Git(params string[] args) => Git(TimeSpan.FromSeconds(15), args);

    /// `git <args>` in the checkout: its output, or `null` if it failed.
    private string? Git(TimeSpan timeout, params string[] args)
    {
        if (repo is null) return null;
        var start = new ProcessStartInfo("git") { WorkingDirectory = repo, UseShellExecute = false, RedirectStandardOutput = true, CreateNoWindow = true };
        foreach (string arg in args) start.ArgumentList.Add(arg);
        try
        {
            using var git = Process.Start(start);
            if (git is null) return null;
            Task<string> output = git.StandardOutput.ReadToEndAsync();
            if (!git.WaitForExit(timeout))
            {
                git.Kill(true);
                return null;
            }
            return git.ExitCode == 0 ? output.Result.Trim() : null;
        }
        catch (Exception e) when (e is System.ComponentModel.Win32Exception or InvalidOperationException or IOException) { return null; }
    }
}
