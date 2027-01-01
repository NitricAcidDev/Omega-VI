using System.Net;
using System.Net.Http;
using System.Text.Json;

using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private const string ReleasesUrl = "https://github.com/NitricAcidDev/Omega-VI/releases";
    private const string CommitsApi = "https://api.github.com/repos/NitricAcidDev/Omega-VI";
    private static readonly HttpClient UpdateClient = new() { Timeout = TimeSpan.FromSeconds(12) };
    private static string ManagedCheckout => Path.Combine(OmegaPaths.Root, "launcher-source");
    private static string BundledRunner => Path.Combine(AppContext.BaseDirectory, RunnerPackage.FileName);
    private static string RunnerSetupLog => Path.Combine(StateDir, "runner-setup.log");
    private bool installingRunner;
    private string? runnerInstallText;
    /// The launcher stays open until the runner is in its new folder.
    internal bool MovingRunner { get; private set; }

    private object SetupState(string? runner)
    {
        var folder = RunnerPackage.Folder;
        return new
        {
            installed = runner is not null,
            version = runner is null ? null : RunnerPackage.DisplayVersion(runner),
            bundled = File.Exists(BundledRunner),
            busy = installingRunner,
            canInstall = LaunchIdle && !RunnerIsRunning(),
            text = runnerInstallText,
            hasLog = File.Exists(RunnerSetupLog),
            folder = folder.Current,
            folderCustom = folder.Custom is not null,
            folderMissing = folder.Missing,
        };
    }

    /// Change folder / Use default folder on the runner card: checks the folder and asks first.
    private object? AskRunnerFolder(bool pick)
    {
        const string busy = "Close the game and wait for other installs to finish.";
        if (!LaunchIdle || RunnerIsRunning()) return new { toast = busy };
        var folder = RunnerPackage.Folder;
        string to = "";
        if (pick)
        {
            using var dialog = new FolderBrowserDialog
            {
                Description = "Choose where Omega Runner NG is installed", UseDescriptionForTitle = true,
                SelectedPath = folder.Missing ? "" : folder.Current,
            };
            if (dialog.ShowDialog(window) != DialogResult.OK) return null;
            to = dialog.SelectedPath;
        }
        try
        {
            if (folder.Destination(to) is not { } destination) return new { toast = "The runner folder is already there." };
            long size = folder.Size();
            string text = folder.Missing
                ? $"{folder.Current} is not available, so nothing is moved. The runner needs to be set up again in {destination}."
                : size == 0 ? $"The runner will be installed in {destination}."
                : $"The runner ({size >> 20} MB) moves from {folder.Current} to {destination}. Setup, updates and repair use the new folder. " +
                    "Saves, settings and shader caches stay where they are.";
            return new { confirm = new { title = "Change the runner folder?", text, yes = size == 0 ? "Use this folder" : "Move runner",
                cmd = "runnerFolderGo", args = new { to = destination } } };
        }
        catch (Exception e) when (e is IOException or InvalidOperationException or UnauthorizedAccessException or ArgumentException or NotSupportedException)
        {
            return new { toast = e.Message };
        }
    }

    private async Task<object?> MoveRunnerFolder(string to)
    {
        if (!LaunchIdle || RunnerIsRunning()) return new { toast = "Close the game and wait for other installs to finish." };
        installingRunner = MovingRunner = true;
        runnerInstallText = "Moving the runner…";
        PushState();
        try
        {
            var folder = RunnerPackage.Folder;
            // Checked again: the folder can have changed since the question.
            if (folder.Destination(to) is not { } destination) return new { toast = "The runner folder is already there." };
            int shown = 0;
            string? left = await Task.Run(() => folder.Move(destination, RunnerIsRunning, fraction =>
            {
                int percent = (int)(fraction * 100);
                if (percent < shown + 5) return;
                shown = percent;
                window.OnUi(() =>
                {
                    if (!installingRunner) return;
                    runnerInstallText = $"Moving the runner… {percent}%";
                    PushState();
                });
            }));
            runnerInstallText = left is null ? null
                : $"The runner folder was changed. Some old files are in use and stayed in {left}; you can delete that folder.";
            _ = RunChecksAsync();
            return new { toast = "Runner folder changed." };
        }
        catch (Exception e) when (e is IOException or InvalidOperationException or UnauthorizedAccessException or ArgumentException or
            NotSupportedException or System.ComponentModel.Win32Exception)
        {
            runnerInstallText = "The runner folder was not changed. " + e.Message;
            return new { toast = runnerInstallText };
        }
        finally
        {
            installingRunner = MovingRunner = false;
            PushState();
        }
    }

    private object? StartPortableUpdate(string? releaseTag, string? sourceRef, bool runnerOnly)
    {
        if (!LaunchIdle || RunnerIsRunning()) return new { toast = "Close the game and wait for other installs to finish." };
        if (Environment.ProcessPath is not { } executable)
            return new { toast = "Could not locate the standalone launcher." };
        try { RunnerPackage.Folder.Ensure(); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return new { toast = e.Message }; }
        string folder = Path.GetDirectoryName(executable)!;
        if (UpdateWindow.Start(ManagedCheckout, folder, overwrite: false, rebuildOnly: false,
            portableTarget: executable, releaseTag: releaseTag, sourceRef: sourceRef, runnerOnly: runnerOnly) is { } error)
            return new { toast = "Could not start standalone setup. " + error };
        installingRunner = true;
        window.OnUi(window.Close);
        return null;
    }

    private async Task<object?> StartStableSetup(string requested, bool runnerOnly, bool fromSource = false, bool automatic = false)
    {
        if (!LaunchIdle || RunnerIsRunning()) return new { toast = "Close the game and wait for other installs to finish." };
        installingRunner = true;
        runnerInstallText = "Finding the published Omega files…";
        PushState();
        StandaloneRelease.Release release;
        try
        {
            using var client = new HttpClient { Timeout = TimeSpan.FromSeconds(20) };
            client.DefaultRequestHeaders.UserAgent.ParseAdd("Omega-VI-Launcher");
            release = await StandaloneRelease.FindAsync(client, requested, CancellationToken.None);
        }
        catch (Exception error) when (error is HttpRequestException or JsonException or TaskCanceledException or
            KeyNotFoundException or InvalidDataException or InvalidOperationException)
        {
            runnerInstallText = "Could not find the Stable download. " + error.Message;
            return new { toast = runnerInstallText };
        }
        finally
        {
            installingRunner = false;
            PushState();
        }
        bool hasFiles = (release.Runner is not null && (runnerOnly || release.Launcher is not null)) || release.Bundle is not null;
        if (automatic)
        {
            runnerInstallText = null;
            PushState();
            // Building from source installs tools and takes long, so that stays a choice.
            if (!hasFiles) return null;
            // Written first: without it a failing update could start again at every opening.
            WritePreviewFile(AutoUpdateTryFile, [UpdateVersions.Try(release.Tag, DateTimeOffset.UtcNow)]);
        }
        return fromSource || !hasFiles
            ? StartPortableUpdate(null, release.Tag, runnerOnly)
            : StartPortableUpdate(release.Tag, null, runnerOnly);
    }

    private async Task<object?> SetUpRunner(bool fromSource, bool repair)
    {
        if (!LaunchIdle || RunnerIsRunning()) return new { toast = "Close the game and wait for other installs to finish." };
        if (nightlyUpdates) return await StartNightlySetup();
        if (!fromSource && !repair && File.Exists(BundledRunner))
            return await InstallRunnerPackage(bundled: true);
        return await StartStableSetup("latest", runnerOnly: true, fromSource: fromSource);
    }

    private async Task<object?> InstallRunnerPackage(bool bundled)
    {
        if (!LaunchIdle || RunnerIsRunning()) return new { toast = "Close the game and wait for other installs to finish." };
        string path = BundledRunner;
        if (!bundled)
        {
            using var dialog = new OpenFileDialog
            {
                Title = "Choose the Omega Runner NG package", Filter = "Runner packages (*.zip)|*.zip", CheckFileExists = true,
            };
            if (dialog.ShowDialog(window) != DialogResult.OK) return null;
            path = dialog.FileName;
        }
        if (!File.Exists(path)) return new { toast = "The runner package is missing. Download it from Releases." };
        installingRunner = true;
        runnerInstallText = "Installing the runner and checking its runtimes…";
        PushState();
        try
        {
            Directory.CreateDirectory(StateDir);
            if (File.Exists(RunnerSetupLog)) File.Delete(RunnerSetupLog);
            await Task.Run(() =>
            {
                RunnerPackage.Install(path, RunnerSetupLog, RunnerIsRunning);
                RunnerSlots.Tidy(RunnerPackage.Root, Launcher.ShowsRelease, RunnerIsRunning);
            });
            runnerInstallText = "Runner installed. Choose your game folder, then launch from Home.";
            _ = RunChecksAsync();
        }
        catch (Exception error) when (error is IOException or InvalidDataException or UnauthorizedAccessException or
            InvalidOperationException or JsonException or System.ComponentModel.Win32Exception)
        {
            runnerInstallText = error.Message;
            return new { toast = runnerInstallText };
        }
        finally
        {
            installingRunner = false;
            PushState();
        }
        return new { toast = "Omega Runner NG installed." };
    }

    private async Task<object?> RepairRunnerPackage()
    {
        if (!LaunchIdle || RunnerIsRunning()) return new { toast = "Close the game before repairing the runner." };
        if (PreviewRunnerExe() is not { } runner) return await SetUpRunner(fromSource: false, repair: true);

        installingRunner = true;
        runnerInstallText = "Checking installed runner files…";
        PushState();
        try
        {
            await Task.Run(() => RunnerPackage.Verify(runner));
            runnerInstallText = "The installed runner passed verification.";
            return new { toast = runnerInstallText };
        }
        catch (Exception error) when (error is IOException or InvalidDataException or UnauthorizedAccessException or
            JsonException or InvalidOperationException or KeyNotFoundException or ArgumentException)
        {
            runnerInstallText = "Repair needed. " + error.Message;
            return new { confirm = new { title = "Repair the runner", text = runnerInstallText +
                "\nDownload and reinstall the runner for this update channel? This replaces the installed runner " +
                "(" + Path.GetFileName(Path.GetDirectoryName(runner)) + "), including one built on this PC.",
                yes = "Repair", no = "Cancel", cmd = "setupRunner", args = new { repair = true } } };
        }
        finally
        {
            installingRunner = false;
            PushState();
        }
    }

    private static HttpRequestMessage UpdateRequest(string path)
    {
        var request = new HttpRequestMessage(HttpMethod.Get, CommitsApi + path);
        request.Headers.UserAgent.ParseAdd("Omega-VI-Launcher");
        request.Headers.Accept.ParseAdd("application/vnd.github+json");
        return request;
    }

    /// The last release asked about, so the five-minute check costs no API requests until a new one.
    private static (string? Tag, string? Commit) knownStable;
    private static (string Tag, string Commit)? knownReleaseCommit;

    private static async Task<(string? Tag, string? Commit)> LatestStableReleaseAsync()
    {
        string? newest = await StandaloneRelease.LatestStableTagOnWebAsync(UpdateClient, CancellationToken.None);
        if (newest is null) return (null, null);
        if (newest == knownStable.Tag) return knownStable;
        using var request = UpdateRequest("/releases/latest");
        using var response = await UpdateClient.SendAsync(request);
        if (response.StatusCode == HttpStatusCode.NotFound) return (null, null);
        if (StandaloneRelease.ApiLimited(response.StatusCode))
            return (await StandaloneRelease.LatestStableTagOnWebAsync(UpdateClient, CancellationToken.None), null);
        response.EnsureSuccessStatusCode();
        using var result = JsonDocument.Parse(await response.Content.ReadAsStreamAsync());
        var release = result.RootElement;
        if (release.GetProperty("draft").GetBoolean() || release.GetProperty("prerelease").GetBoolean())
            return (null, null);
        return knownStable = (release.GetProperty("tag_name").GetString(), release.GetProperty("target_commitish").GetString());
    }

    /// The commit a release tag points at, for a release that names a branch instead.
    private static async Task<string?> ReleaseCommitAsync(string tag)
    {
        if (knownReleaseCommit is { } known && known.Tag == tag) return known.Commit;
        using var request = UpdateRequest("/commits/" + Uri.EscapeDataString(tag));
        using var response = await UpdateClient.SendAsync(request);
        if (!response.IsSuccessStatusCode) return null;
        using var result = JsonDocument.Parse(await response.Content.ReadAsStreamAsync());
        string? sha = result.RootElement.GetProperty("sha").GetString();
        if (sha is not null) knownReleaseCommit = (tag, sha);
        return sha;
    }

    private static Task<string> LatestMainCommitAsync() =>
        StandaloneRelease.LatestMainCommitAsync(UpdateClient, CancellationToken.None);

    private static string LocalBuildFreeSpace()
    {
        try
        {
            var storage = new DirectoryInfo(OmegaPaths.Root);
            var target = storage.Exists ? storage.ResolveLinkTarget(returnFinalTarget: true) : null;
            string? omegaDrive = Path.GetPathRoot(target?.FullName ?? storage.FullName);
            string? systemDrive = Path.GetPathRoot(Environment.GetFolderPath(Environment.SpecialFolder.Windows));
            string[] free = new[] { omegaDrive, systemDrive }.OfType<string>()
                .Distinct(StringComparer.OrdinalIgnoreCase).Select(path =>
                    $"{new DriveInfo(path).AvailableFreeSpace / 1_000_000_000d:F0} GB on {Path.TrimEndingDirectorySeparator(path).TrimEnd('\\')}").ToArray();
            return free.Length == 0 ? "" : "\n\nFree now: " + string.Join(" and ", free) + ".";
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or ArgumentException) { return ""; }
    }

    private async Task<object?> StartNightlySetup(bool allowLocalBuild = false)
    {
        if (!LaunchIdle || RunnerIsRunning()) return new { toast = "Close the game and wait for other installs to finish." };
        installingRunner = true;
        runnerInstallText = "Checking for the latest Nightly package…";
        PushState();
        string commit;
        StandaloneRelease.Release? release;
        try
        {
            commit = await LatestMainCommitAsync();
            release = await StandaloneRelease.FindNightlyAsync(UpdateClient, commit, CancellationToken.None);
            runnerInstallText = null;
        }
        catch (Exception error) when (error is HttpRequestException or JsonException or TaskCanceledException or
            KeyNotFoundException or InvalidDataException or InvalidOperationException)
        {
            runnerInstallText = "Could not check the Nightly package. " + error.Message;
            return new { toast = runnerInstallText };
        }
        finally
        {
            installingRunner = false;
            PushState();
        }
        if (release is not null) return StartPortableUpdate(release.Tag, null, runnerOnly: false);
        if (allowLocalBuild) return StartPortableUpdate(null, commit, runnerOnly: false);

        return new
        {
            confirm = new
            {
                title = $"Nightly {commit[..7]} has no download yet",
                text = "You can wait for GitHub to publish it or build this update on this PC. " +
                    "Allow about 15 GB for checkout, dependencies, and temporary build files and another 15 GB on the Windows drive if the build tools are missing. " +
                    "That is about 30 GB free if they share a drive. These are planning estimates." + LocalBuildFreeSpace() + "\n\n" +
                    "Omega reuses existing tools and installs only missing components. Windows may ask for administrator approval.",
                yes = "Build locally", no = "Wait for GitHub", cmd = "nightlyLocalBuild",
            },
        };
    }
}
